//! Furthest run (v46, a free-for-all under Nobody dies): the score is metres
//! ridden.
//!
//! - A mounted rider scores the ground they cover at a trot or faster
//!   ([`TROT_SPEED`]). Nothing scores on foot.
//! - **The run** is the metres since the rider last mounted. Knocking a rider
//!   off earns half their run as a bonus. The victim keeps their score, and
//!   their run starts again from zero.
//! - **The crown** goes to the leader. Knocking the crown off pays their
//!   whole run.
//! - **The final furlong**: once the leader is into the last eighth of the
//!   target, or in the last minute on the clock, every metre and every bonus
//!   counts double.
use super::*;

/// The first rules version with [`Twists::FURTHEST_RUN`].
pub const FURTHEST_VERSION: u8 = 46;
/// Below this speed a mounted rider isn't riding for metres.
pub const TROT_SPEED: f32 = SpeedBand::TROT;
/// The final furlong starts at this share of the target (7/8), or at
/// [`FURLONG_CLOCK_TICKS`] before time.
pub const FURLONG_SHARE: (i32, i32) = (7, 8);
pub const FURLONG_CLOCK_TICKS: u32 = 60 * HZ;
/// How often the standings go out while riders score metres.
const STANDINGS_TICKS: u32 = HZ / 2;

/// A rider's Furthest run record. Kept from v46 in every mode so the
/// checkpoint layout doesn't depend on the twist.
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Run {
    /// Metres ridden since the rider last mounted.
    pub metres: f32,
    /// The part of a metre not yet on the scoreboard.
    carry: f32,
    /// The longest run this match.
    pub longest: f32,
    /// Ticks in the saddle this match.
    pub ridden: u32,
    /// Where the rider left the saddle, until they land.
    thrown_from: Option<Vec3>,
    /// The furthest this rider has been thrown this match.
    pub flight: f32,
    /// Metres scored from knock-off bonuses this match.
    pub bonus: f32,
}

/// What a client shows of Furthest run.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RunView {
    /// The rider's run, in whole metres.
    pub run: u16,
    /// The leader, 0 before anyone has scored.
    pub crown: u64,
    /// Where the leader is, packed: the crown is marked for everyone, even
    /// out of sight.
    pub crown_at: [i16; 3],
    /// The leader is mounted.
    pub crown_mounted: bool,
    pub furlong: bool,
    /// This rider's longest run, furthest throw and seconds in the saddle,
    /// for the results card.
    pub longest: u16,
    pub flight: u16,
    pub ridden: u16,
}

/// Metres that win a Furthest run match for `riders` riders.
///
/// Eight Club bots score about 360 m a minute each, and the leader reaches
/// 3,100 m in five to eight minutes. Three or four ride about as far but
/// knock fewer riders off, so they play to 2,400 m. In a duel the rival is
/// always the crown, whose whole run a knock-off pays, so a duel plays to
/// 3,000 m.
pub fn distance_target(riders: usize) -> i16 {
    match riders {
        0..=2 => 3000,
        3..=4 => 2400,
        _ => 3100,
    }
}

impl Game {
    pub(crate) fn furthest_on(&self) -> bool {
        self.schema >= FURTHEST_VERSION
            && !self.rules.practice
            && self.mode() == Mode::FreeForAll
            && self.twists.is_some_and(Twists::furthest_run)
    }

    fn run_of(&self, id: u64) -> Run {
        self.seats.get(&id).and_then(|s| s.run).unwrap_or_default()
    }

    /// `id`'s run in metres: what knocking them off is worth, doubled.
    pub fn run_metres(&self, id: u64) -> f32 {
        self.run_of(id).metres
    }
    /// `id`'s longest run this match, in metres.
    pub fn longest_run(&self, id: u64) -> f32 {
        let run = self.run_of(id);
        run.longest.max(run.metres)
    }
    /// The furthest `id` has been thrown this match, in metres.
    pub fn longest_flight(&self, id: u64) -> f32 {
        self.run_of(id).flight
    }
    /// Metres `id` has scored from knock-off bonuses this match.
    pub fn bonus_metres(&self, id: u64) -> f32 {
        self.run_of(id).bonus
    }
    /// Seconds `id` has spent in the saddle this match.
    pub fn time_on_bird(&self, id: u64) -> f32 {
        self.run_of(id).ridden as f32 / HZ as f32
    }

    /// The leader under Furthest run, once anyone has scored.
    pub fn crown(&self) -> Option<u64> {
        if !self.furthest_on() {
            return None;
        }
        self.seats
            .iter()
            .filter(|(_, s)| s.r.score > 0)
            .max_by_key(|(id, s)| (s.r.score, std::cmp::Reverse(**id)))
            .map(|(&id, _)| id)
    }

    /// Whether everything counts double now.
    pub fn final_furlong(&self) -> bool {
        if !self.furthest_on() || self.outcome.is_some() {
            return false;
        }
        let target = i32::from(self.frag_target());
        let lead = self.seats.values().map(|s| i32::from(s.r.score)).max();
        let close = lead.is_some_and(|lead| lead * FURLONG_SHARE.1 >= target * FURLONG_SHARE.0);
        let late = self
            .started
            .is_some_and(|t| self.tick_no - t + FURLONG_CLOCK_TICKS >= MATCH_TICKS);
        close || late
    }

    pub(crate) fn run_view(&self, id: u64) -> Option<RunView> {
        self.furthest_on().then(|| {
            let crown = self.crown();
            let leader = crown.and_then(|c| self.seats.get(&c)).map(|s| s.r);
            RunView {
                run: self.run_metres(id) as u16,
                crown: crown.unwrap_or(0),
                crown_at: leader.map_or([0; 3], |r| pack(r.pos)),
                crown_mounted: leader.is_some_and(|r| r.kit.foot_ticks == 0),
                furlong: self.final_furlong(),
                longest: self.longest_run(id) as u16,
                flight: self.longest_flight(id) as u16,
                ridden: self.time_on_bird(id) as u16,
            }
        })
    }

    /// Score this tick's riding. After movement and remounts.
    pub(super) fn ride_for_metres(&mut self) {
        if !self.furthest_on() {
            return;
        }
        let double = self.final_furlong();
        let mut scored = false;
        for seat in self.seats.values_mut() {
            let Some(mut run) = seat.run else { continue };
            let r = &mut seat.r;
            if r.hp <= 0 || r.dead > 0 {
                continue;
            }
            if r.kit.foot_ticks > 0 {
                run.end();
                if let Some(from) = run.thrown_from
                    && r.grounded
                {
                    run.flight = run.flight.max((r.pos - from).with_y(0.).length());
                    run.thrown_from = None;
                }
            } else {
                run.thrown_from = None;
                run.ridden += 1;
                let speed = r.speed();
                if speed >= TROT_SPEED {
                    let metres = speed * DT;
                    run.metres += metres;
                    scored |= run.credit(r, if double { 2. * metres } else { metres });
                }
            }
            seat.run = Some(run);
        }
        // Scores change every tick: refresh the standings twice a second.
        if scored && self.tick_no.is_multiple_of(STANDINGS_TICKS) {
            self.standings_changed = true;
        }
    }

    /// `owner` knocked `victim` off: half the victim's run goes on the
    /// owner's score, or all of it from the crown, and twice that in the
    /// final furlong. The victim's run ends. Called before the victim's rider
    /// is ejected.
    pub(super) fn run_bonus(&mut self, owner: u64, victim: u64) {
        if !self.furthest_on() {
            return;
        }
        let double = self.final_furlong();
        // The crown and a joust pay the whole run.
        let crowned = self.crown() == Some(victim) || self.jousting;
        let Some(seat) = self.seats.get_mut(&victim) else {
            return;
        };
        let Some(mut run) = seat.run else { return };
        let share = if crowned { 1. } else { 0.5 };
        let bonus = run.metres * if double { 2. * share } else { share };
        run.end();
        run.thrown_from = Some(seat.r.pos);
        seat.run = Some(run);
        if owner == victim {
            return;
        }
        if let Some(s) = self.seats.get_mut(&owner)
            && let Some(mut run) = s.run
        {
            self.standings_changed |= run.credit(&mut s.r, bonus);
            run.bonus += bonus;
            s.run = Some(run);
        }
    }
}

impl Run {
    fn end(&mut self) {
        self.longest = self.longest.max(self.metres);
        self.metres = 0.;
    }
    /// Whether the score moved.
    fn credit(&mut self, r: &mut Rider, metres: f32) -> bool {
        self.carry += metres;
        let whole = libm::floorf(self.carry);
        self.carry -= whole;
        let before = r.score;
        r.score = (i32::from(r.score) + whole as i32).min(i32::from(i16::MAX)) as i16;
        r.score != before
    }
}
