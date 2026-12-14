//! The joust (v48, under Nobody dies): hold Peck to lower the beak, and a
//! committed pass throws whoever it reaches.
//!
//! - A tap still pecks. Held for [`COUCH_TICKS`], the beak goes down: no
//!   shooting or pecking until it is raised, and rivals see it.
//! - A rider with the beak down at [`JOUST_SPEED`] or faster throws a
//!   mounted rival who comes within [`JOUST_REACH`] of the beak, in front of
//!   it. The victim is open from the side and from behind.
//! - Two lowered beaks meeting head-on: the faster rider wins. Within
//!   [`JOUST_MARGIN`] of each other, both are thrown.
//! - A joust pays the victim's whole run under Furthest run, and is marked
//!   in the feed with [`crate::kill_flags::JOUST`].
//! - After a pass the beak comes up; lowering it again needs a fresh hold.
use super::*;

/// The first rules version with the joust.
pub const JOUST_VERSION: u8 = 48;
/// From this version a lowered beak slows the bird's turning.
pub const COUCHED_TURN_VERSION: u8 = 50;
/// How long Peck is held before the beak goes down: a quarter second.
pub const COUCH_TICKS: u16 = HZ as u16 / 4;
/// From v68 the joust is charged: this long to get the head down, and only
/// past [`CHARGE_FULL_TICKS`] does a pass take the rival out.
pub const CHARGE_DOWN_TICKS: u16 = HZ as u16;
/// The hold that reaches full power.
pub const CHARGE_FULL_TICKS: u16 = 2 * HZ as u16;
/// The least speed for a lowered beak to throw anyone: a trot.
pub const JOUST_SPEED: f32 = SpeedBand::TROT;
/// Under kills (v58): the least speed for a joust to kill, a gallop. Below
/// it a pass only throws the rival.
pub const JOUST_KILL_SPEED: f32 = SpeedBand::GALLOP;
/// How far ahead the beak reaches, from the rider's centre: the bird's
/// neck and beak, and the rival bird's breast.
pub const JOUST_REACH: f32 = 4.;
/// The most height between two riders a beak still reaches across: a
/// bird's height, so a rider mid-hop can joust or be jousted.
pub const JOUST_HEIGHT: f32 = 2.2;
/// Speeds this close (m/s) in a head-on joust throw both riders.
pub const JOUST_MARGIN: f32 = 1.5;
/// The beak's front: cosine of the widest angle off the nose it reaches.
const FRONT: f32 = 0.5;

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Joust {
    /// Ticks Peck has been held without a break.
    pub held: u16,
    /// The beak is down.
    pub down: bool,
    /// The beak came up after a pass: Peck must be released first.
    spent: bool,
    /// Times this rider lowered the beak this match.
    pub attempts: u16,
    /// Riders this rider has jousted off this match.
    pub wins: u16,
}

/// Rules v68: with no gadget, right click pecks and charges the joust; with
/// one, the Peck key throws it away. Rewrites this tick's `input` for the
/// rider in `seat`, and reports a gadget dropped.
pub(super) fn claws(seat: &mut Seat, input: &mut Input) -> bool {
    if seat.r.kit.foot_ticks > 0 || seat.r.hp <= 0 {
        return false;
    }
    let holding = seat.gear.is_some_and(|g| g.gadget != crate::Gadget::None);
    if !holding {
        // A press that began on a gadget stays a gadget press to its end.
        if input.buttons & USE != 0 && seat.last.buttons & USE == 0 {
            input.buttons = input.buttons & !USE | MELEE;
        }
        return false;
    }
    // A right click that began as a peck, before the crate was picked up,
    // stays one until released: it must not spend what it just collected.
    if input.buttons & (USE | MELEE) == USE
        && seat.last.buttons & (USE | MELEE) == MELEE
        && let Some(gear) = &mut seat.gear
    {
        gear.using = true;
    }
    let pressed = input.buttons & MELEE != 0 && seat.last.buttons & MELEE == 0;
    if pressed && let Some(gear) = &mut seat.gear {
        gear.gadget = crate::Gadget::None;
        gear.uses = 0;
        gear.hook = None;
    }
    pressed
}

impl Game {
    /// Whether the joust is on: always under Nobody dies (v48), and from
    /// v58 under kills with [`Twists::JOUST`], where a joust kills.
    pub fn joust_on(&self) -> bool {
        !self.rules.practice && self.twists.is_some_and(|t| t.joust_at(self.schema))
    }

    /// Whether `id` has the beak down.
    pub fn couched(&self, id: u64) -> bool {
        self.seats
            .get(&id)
            .and_then(|s| s.joust)
            .is_some_and(|j| j.down)
    }

    /// Times `id` lowered the beak, and riders `id` jousted off, this match.
    pub fn joust_record(&self, id: u64) -> (u16, u16) {
        self.seats
            .get(&id)
            .and_then(|s| s.joust)
            .map_or((0, 0), |j| (j.attempts, j.wins))
    }

    /// Raise or lower each beak from this tick's input, before the triggers.
    pub(super) fn couch(&mut self) {
        if !self.joust_on() {
            return;
        }
        let charged = self.schema >= WEAPONS_VERSION;
        let down_after = if charged {
            CHARGE_DOWN_TICKS
        } else {
            COUCH_TICKS
        };
        for seat in self.seats.values_mut() {
            let Some(mut j) = seat.joust else { continue };
            let laden =
                charged && !seat.bot && seat.gear.is_some_and(|g| g.gadget != crate::Gadget::None);
            let held = seat.last.buttons & MELEE != 0 && !laden;
            let able = seat.r.hp > 0 && seat.r.dead == 0 && seat.r.kit.foot_ticks == 0;
            if !held || !able {
                j.held = 0;
                j.down = false;
                j.spent = j.spent && held;
            } else if !j.spent {
                j.held = j.held.saturating_add(1);
                if !j.down && j.held >= down_after {
                    j.down = true;
                    j.attempts = j.attempts.saturating_add(1);
                }
            }
            seat.joust = Some(j);
        }
    }

    /// A rider with the beak down neither shoots nor pecks.
    pub(super) fn beak_input(&self, id: u64, mut input: Input) -> Input {
        if self.couched(id) {
            input.buttons &= !(FIRE | MELEE);
        }
        input
    }

    /// Resolve this tick's passes. After movement and remounts.
    pub(super) fn joust(&mut self) {
        if !self.joust_on() {
            return;
        }
        let charged = self.schema >= WEAPONS_VERSION;
        let riders: Vec<(u64, Rider, bool)> = self
            .seats
            .iter()
            .filter(|(_, s)| s.r.hp > 0 && s.r.dead == 0 && s.r.kit.foot_ticks == 0)
            .map(|(&id, s)| (id, s.r, s.joust.is_some_and(|j| j.down)))
            .collect();
        // Who is at full power. Before v68 every lowered beak was.
        let full: std::collections::BTreeSet<u64> = self
            .seats
            .iter()
            .filter(|(_, s)| {
                s.joust
                    .is_some_and(|j| j.down && (!charged || j.held >= CHARGE_FULL_TICKS))
            })
            .map(|(&id, _)| id)
            .collect();
        let nose = |r: &Rider| {
            Input {
                yaw: r.yaw,
                ..Default::default()
            }
            .direction()
            .with_y(0.)
            .normalize_or_zero()
        };
        // (winner, thrown) pairs, decided before anyone is thrown.
        let mut throws: Vec<(u64, u64)> = Vec::new();
        for &(a, ra, down) in &riders {
            if !down || ra.speed() < JOUST_SPEED || self.shielded(&ra) {
                continue;
            }
            for &(b, rb, b_down) in &riders {
                if a == b || self.allies(a, b) || self.shielded(&rb) {
                    continue;
                }
                let gap = rb.pos - ra.pos;
                let flat = gap.with_y(0.);
                if flat.length_squared() > JOUST_REACH * JOUST_REACH
                    // Mid-hop counts: within a bird's height.
                    || gap.y.abs() > JOUST_HEIGHT
                    || nose(&ra).dot(flat.normalize_or_zero()) < FRONT
                    || self.rules.map.occluded(ra.eye(), rb.eye())
                {
                    continue;
                }
                let head_on = b_down && nose(&rb).dot(-flat.normalize_or_zero()) >= FRONT;
                // A fully charged beak beats one that is not (v68).
                if head_on && full.contains(&a) != full.contains(&b) {
                    if full.contains(&a) {
                        throws.push((a, b));
                    }
                } else if !head_on {
                    throws.push((a, b));
                } else if a < b {
                    // Each head-on pair is settled once.
                    let (sa, sb) = (ra.speed(), rb.speed());
                    if (sa - sb).abs() <= JOUST_MARGIN {
                        throws.push((a, b));
                        throws.push((b, a));
                    } else if sa > sb {
                        throws.push((a, b));
                    } else if sb >= JOUST_SPEED {
                        throws.push((b, a));
                    }
                }
            }
        }
        let mut thrown = Vec::new();
        for (winner, loser) in throws {
            if thrown.contains(&(winner, loser)) {
                continue;
            }
            thrown.push((winner, loser));
            let Some(r) = self.rider(loser) else { continue };
            if r.kit.foot_ticks > 0 || r.hp <= 0 {
                // Already thrown this tick by someone else.
                continue;
            }
            let from = self.rider(winner).map_or(r.pos, |w| w.pos);
            // Short of full power it is only a peck (v68).
            if !full.contains(&winner) {
                self.damage(
                    winner,
                    loser,
                    weapons::PECK_DAMAGE,
                    false,
                    Weapon::Peck,
                    from,
                    false,
                );
                continue;
            }
            self.jousting = true;
            self.damage(
                winner,
                loser,
                i16::MAX / 2,
                false,
                Weapon::Peck,
                from,
                false,
            );
            // Under kills (v58, Twists::JOUST) a pass at a gallop kills: the
            // rider is thrown, then finished where they land, as one blow.
            // Slower, it only throws them.
            let kills = !self.twists.is_some_and(Twists::nobody_dies)
                && (charged
                    || self
                        .rider(winner)
                        .is_some_and(|w| w.speed() >= JOUST_KILL_SPEED));
            if kills
                && let Some(seat) = self.seats.get_mut(&loser)
                && seat.r.kit.foot_ticks > 0
                && seat.r.hp > 0
            {
                seat.r.kit.foot_ticks = seat.r.kit.foot_ticks.max(19);
                self.damage(
                    winner,
                    loser,
                    i16::MAX / 2,
                    false,
                    Weapon::Peck,
                    from,
                    false,
                );
            }
            self.jousting = false;
            if let Some(j) = self.seats.get_mut(&winner).and_then(|s| s.joust.as_mut()) {
                j.wins = j.wins.saturating_add(1);
            }
        }
        // A pass raises every beak that took part.
        for (winner, loser) in thrown {
            for id in [winner, loser] {
                if let Some(j) = self.seats.get_mut(&id).and_then(|s| s.joust.as_mut())
                    && j.down
                {
                    j.down = false;
                    j.held = 0;
                    j.spent = true;
                }
            }
        }
    }
}
