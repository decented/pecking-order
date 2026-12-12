//! Basic training: a short guided session against one cooperative Rookie on
//! The Coop, on the standard rules, speed kills.
//!
//! The session runs on ordinary rules, so nothing here touches the
//! simulation. This module only watches the rider's own snapshots and the kill
//! records, one sim tick at a time, and decides when each of the five steps has
//! really happened:
//!
//! 1. Steer the oval: [`STEER_DISTANCE`] metres ridden at a trot or faster
//!    on the racing surface (the service lane outside the bank doesn't count).
//! 2. Run to fire: a Laser Eyes hit, which under speed kills needs a trot.
//! 3. Charge an egg: the egg launcher collected, then an egg fired with at
//!    least [`EGG_CHARGED`] of its charge.
//! 4. Joust: a pass with the beak down that throws or kills the Rookie.
//! 5. A frag on the Rookie.
//!
//! Every event counts only if it happened after the step became active, so a
//! hit thrown during step 2 never completes a later step. A step that stalls
//! shows a hint, and after a longer wait the pause menu offers to skip it.
//! A rider who has been out in The Coop's service lane for
//! [`LANE_TICKS`] is told to follow SPRING TO ARENA back, whatever the step.
use glam::Vec3;
use peck_session::{
    ArenaId, KillRecord, Mode, Rules, Slot, Snapshot, SpeedBand, TRAINER, Twists, Weapon,
    kill_flags,
};
use serde::{Deserialize, Serialize};

/// Ground speed, in metres per second, that Laser Eyes need under speed
/// kills: a trot. Step 2's note quotes it.
pub const LASER_SPEED: f32 = SpeedBand::TROT;
/// Metres ridden at a trot or faster that clear step 1: about half a lap
/// of The Coop's oval.
pub const STEER_DISTANCE: f32 = 220.;
/// The egg charge, out of 100, an egg needs to clear step 3.
pub const EGG_CHARGED: u8 = 60;
/// A step with no progress shows a hint after this many ticks.
pub const HINT_TICKS: u32 = 25 * 60;
/// The pause menu offers to skip a step after this many ticks without progress.
pub const SKIP_TICKS: u32 = 75 * 60;
/// How long the "step cleared" confirmation stays up.
pub const CLEARED_TICKS: u32 = 150;
/// How long the note about a weak egg stays up.
const NOTE_TICKS: u32 = 8 * 60;
/// A rider this long in the service lane outside The Coop's bank, mounted
/// or on foot, is told the way back: follow SPRING TO ARENA.
pub const LANE_TICKS: u32 = 2 * 60;

/// The rider is out in The Coop's service lane, beyond the oval's outer lip.
pub fn in_service_lane(pos: Vec3) -> bool {
    peck_session::coop_return::return_deck(pos).is_some()
}

/// The rules every training session uses, whatever the skirmish settings
/// say: the standard rules with the joust, against Basic training's
/// cooperative Rookie ([`TRAINER`]) on The Coop.
pub fn rules() -> Rules {
    Rules {
        map: ArenaId::Coop,
        difficulty: TRAINER,
        practice: false,
        bots: 1,
        seats: 16,
        mode: Mode::FreeForAll,
        twists: Twists(Twists::STANDARD.0 | Twists::JOUST),
    }
}

/// What the profile remembers about training.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Record {
    /// The offer has been answered, by starting training or skipping it.
    pub offered: bool,
    /// All five steps were finished once.
    pub completed: bool,
}
impl Record {
    /// Whether the offer should appear before the next heat or skirmish.
    pub fn should_offer(&self) -> bool {
        !self.offered && !self.completed
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Step {
    Steer,
    RunToFire,
    Egg,
    Joust,
    Frag,
}
impl Step {
    pub const ALL: [Self; 5] = [
        Self::Steer,
        Self::RunToFire,
        Self::Egg,
        Self::Joust,
        Self::Frag,
    ];
    pub fn number(self) -> usize {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(0) + 1
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Steer => "Steer the oval",
            Self::RunToFire => "Run to fire",
            Self::Egg => "Charge an egg",
            Self::Joust => "Joust",
            Self::Frag => "Frag the Rookie",
        }
    }
}

/// Where a step with two halves has got to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    /// The step's first (or only) half.
    Main,
    /// Step 3: the egg launcher is collected and its egg not yet fired.
    Fire(Weapon),
}

/// Why a hint is showing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hint {
    /// An egg left with this much charge, out of 100: too little.
    Weak(u8),
    /// The step has stalled.
    Stalled,
    /// Out in the service lane for [`LANE_TICKS`]: the card points the way
    /// back instead of at the step.
    Lane,
}

/// Where a collected weapon sits and whether the rider needs to select it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Equip {
    /// The control action that selects this pickup slot.
    pub action: usize,
    /// It is already in hand.
    pub selected: bool,
}

const PICKUP_ACTIONS: [usize; 3] = [13, 14, crate::controls::THIRD_PICKUP];

/// What the HUD needs to draw this tick.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Objective {
    pub step: Step,
    pub phase: Phase,
    pub hint: Option<Hint>,
    /// A step finished in the last [`CLEARED_TICKS`], and how long ago.
    pub cleared: Option<(Step, u32)>,
    /// The pause menu offers to skip this step.
    pub can_skip: bool,
    /// A world position to mark: the egg launcher's crate in step 3, the
    /// Rookie in steps 2, 4 and 5 ([`Objective::marker_label`]).
    pub marker: Option<Vec3>,
    /// Step 3, once the launcher is collected: how to bring it into hand.
    pub equip: Option<Equip>,
    /// Step 1: metres ridden so far, of [`STEER_DISTANCE`]. Step 3 with the
    /// egg in hand: its charge, out of 100.
    pub progress: Option<u8>,
}

impl Objective {
    /// What the HUD calls [`Objective::marker`].
    pub fn marker_label(&self) -> &'static str {
        if self.step == Step::Egg {
            "EGG CRATE"
        } else {
            "ROOKIE"
        }
    }
}

/// The parts of one snapshot that a step compares tick against tick.
#[derive(Clone, Copy, Debug)]
struct Mark {
    tick: u32,
    pos: Vec3,
    speed: f32,
    mounted: bool,
    egg_charge: u8,
    slots: [Slot; 3],
}
impl Mark {
    fn of(s: &Snapshot) -> Self {
        Self {
            tick: s.tick,
            pos: s.own.pos,
            speed: s.own.speed(),
            mounted: s.own.kit.foot_ticks == 0 && s.own.hp > 0 && s.own.dead == 0,
            egg_charge: if s.own.kit.handheld() == Weapon::Egg {
                s.own.kit.charge
            } else {
                0
            },
            slots: s.own.kit.slots,
        }
    }
}

/// Whether the rider gained a loaded Egg Launcher or refilled one they held.
fn collected_egg(before: &[Slot; 3], after: &[Slot; 3]) -> bool {
    before.iter().zip(after).any(|(old, new)| {
        new.weapon == Weapon::Egg
            && new.ammo > 0
            && (old.weapon != new.weapon || new.ammo > old.ammo)
    })
}

/// Nearest collectible Egg crate, or the legacy stand in earlier matches.
pub fn pad_marker(s: &Snapshot) -> Option<Vec3> {
    if crate::pickups::weapon_crate_rules(s) {
        return s
            .arena
            .objects
            .iter()
            .filter(|o| o.crate_weapon() == Some(Weapon::Egg) && o.velocity[1] == 0)
            .map(|o| peck_session::unpack(o.xyz))
            .min_by(|a, b| {
                a.distance_squared(s.own.pos)
                    .total_cmp(&b.distance_squared(s.own.pos))
            });
    }
    s.arena
        .map
        .pads()
        .iter()
        .zip(s.arena.timers)
        .filter(|((item, _), timer)| {
            *timer == 0
                && item.weapon() == Some(Weapon::Egg)
                && crate::pickups::pad_collectible(s, *item)
        })
        .map(|((_, at), _)| *at)
        .min_by(|a, b| {
            a.distance_squared(s.own.pos)
                .total_cmp(&b.distance_squared(s.own.pos))
        })
}

/// Where the Rookie is: the one other rider in the session, while it is
/// alive. Steps 2, 4 and 5 point at it.
pub fn rookie_marker(s: &Snapshot) -> Option<Vec3> {
    s.others
        .iter()
        .find(|rider| rider.id != s.id && rider.hp > 0)
        .map(|rider| peck_session::unpack(rider.xyz))
}

#[derive(Clone, Debug)]
pub struct Training {
    step: usize,
    phase: Phase,
    /// The tick the current step (or its second half) began. Only later events count.
    since: u32,
    /// The tick the current step began, for its hint and skip timers.
    began: u32,
    prev: Option<Mark>,
    /// Step 1: metres ridden at a trot or faster.
    ridden: f32,
    /// Step 3: an egg fired with too little charge, and when.
    weak: Option<(u8, u32)>,
    cleared: Option<(Step, u32)>,
    /// Ticks in a row the rider has spent in the service lane.
    lane: u32,
}
impl Default for Training {
    fn default() -> Self {
        Self::new()
    }
}
impl Training {
    pub fn new() -> Self {
        Self {
            step: 0,
            phase: Phase::Main,
            since: 0,
            began: 0,
            prev: None,
            ridden: 0.,
            weak: None,
            cleared: None,
            lane: 0,
        }
    }
    pub fn step(&self) -> Option<Step> {
        Step::ALL.get(self.step).copied()
    }
    pub fn is_complete(&self) -> bool {
        self.step >= Step::ALL.len()
    }
    /// Move to the next step. `now` is the snapshot that finished this one, so
    /// state the rider is already in can be credited to the step after.
    fn advance(&mut self, now: &Snapshot) -> Option<Step> {
        let done = self.step()?;
        self.step += 1;
        self.begin(now);
        self.cleared = Some((done, now.tick));
        Some(done)
    }
    fn begin(&mut self, now: &Snapshot) {
        self.phase = Phase::Main;
        self.since = now.tick;
        self.began = now.tick;
        self.ridden = 0.;
        self.weak = None;
        // Already holding the egg launcher: the pickup has happened, so only
        // the charged shot is left.
        if self.step() == Some(Step::Egg) && holds(&now.own.kit.slots, Weapon::Egg) {
            self.phase = Phase::Fire(Weapon::Egg);
        }
    }
    /// Skip the current step. The pause menu offers this only after a long stall.
    pub fn skip(&mut self, now: &Snapshot) -> bool {
        if self.is_complete() || now.tick.saturating_sub(self.began) < SKIP_TICKS {
            return false;
        }
        self.advance(now);
        self.cleared = None;
        true
    }

    /// Watch one sim tick. Returns the step this tick finished, if any.
    pub fn observe(&mut self, now: &Snapshot, kills: &[KillRecord]) -> Option<Step> {
        let mark = Mark::of(now);
        let prev = self.prev.replace(mark);
        if self.is_complete() {
            return None;
        }
        // A new match starts its clock again: begin the current step afresh.
        if prev.is_none_or(|prev| mark.tick < prev.tick) {
            self.begin(now);
            return None;
        }
        let prev = prev?;
        let lane = now.own.hp > 0 && now.own.dead == 0 && in_service_lane(mark.pos);
        self.lane = if lane { self.lane.saturating_add(1) } else { 0 };
        if self
            .cleared
            .is_some_and(|(_, at)| now.tick.saturating_sub(at) > CLEARED_TICKS)
        {
            self.cleared = None;
        }
        let step = self.step()?;
        let own = &now.own;
        let fresh_shot = own.shot > self.since;
        let mine = |flag: Option<u8>| {
            kills.iter().any(|r| {
                r.killer == now.id
                    && r.victim != now.id
                    && r.tick > self.since
                    && flag.is_none_or(|flag| r.has(flag))
                    && (flag.is_some() || r.is_frag())
            })
        };
        let done = match step {
            Step::Steer => {
                // Only the racing surface: a lap of the service lane is not
                // the oval.
                if prev.mounted && mark.mounted && mark.speed >= SpeedBand::TROT && !lane {
                    // A respawn's jump across the arena is not riding.
                    let step = (mark.pos - prev.pos).with_y(0.).length();
                    if step < 2. {
                        self.ridden += step;
                    }
                }
                self.ridden >= STEER_DISTANCE
            }
            Step::RunToFire => {
                own.confirmed_hit > self.since
                    && own.confirmed_hit == own.shot
                    && own.kit.last_weapon == Weapon::Laser
            }
            Step::Egg => match self.phase {
                Phase::Fire(weapon) => {
                    if fresh_shot && own.kit.last_weapon == weapon {
                        // The shot leaves with the charge it had a tick before.
                        let charge = prev.egg_charge;
                        if charge >= EGG_CHARGED {
                            true
                        } else {
                            self.weak = Some((charge, now.tick));
                            self.since = now.tick;
                            if !holds(&own.kit.slots, weapon) {
                                self.phase = Phase::Main;
                            }
                            false
                        }
                    } else {
                        if !holds(&own.kit.slots, weapon) {
                            // Lost it: knocked off, or out of eggs.
                            self.phase = Phase::Main;
                        }
                        false
                    }
                }
                Phase::Main => {
                    if collected_egg(&prev.slots, &mark.slots) {
                        self.phase = Phase::Fire(Weapon::Egg);
                        self.since = now.tick;
                        self.began = now.tick;
                    }
                    false
                }
            },
            Step::Joust => mine(Some(kill_flags::JOUST)),
            Step::Frag => mine(None),
        };
        if done {
            return self.advance(now);
        }
        None
    }

    /// What to draw now, or `None` once all five steps are done.
    pub fn objective(&self, now: &Snapshot) -> Option<Objective> {
        let step = self.step()?;
        let age = now.tick.saturating_sub(self.began);
        let hint = if self.lane >= LANE_TICKS {
            Some(Hint::Lane)
        } else if let Some((charge, at)) = self.weak
            && now.tick.saturating_sub(at) < NOTE_TICKS
        {
            Some(Hint::Weak(charge))
        } else if age >= HINT_TICKS {
            Some(Hint::Stalled)
        } else {
            None
        };
        let equip = match (step, self.phase) {
            (Step::Egg, Phase::Fire(weapon)) => now
                .own
                .kit
                .slots
                .iter()
                .position(|slot| slot.weapon == weapon && slot.ammo > 0)
                .map(|i| Equip {
                    action: PICKUP_ACTIONS[i],
                    selected: usize::from(now.own.kit.selected) == i + 1,
                }),
            _ => None,
        };
        let progress = match (step, self.phase) {
            (Step::Steer, _) => {
                Some((self.ridden.min(STEER_DISTANCE) / STEER_DISTANCE * 100.) as u8)
            }
            (Step::Egg, Phase::Fire(_)) if equip.is_some_and(|e| e.selected) => {
                Some(now.own.kit.charge.min(100))
            }
            _ => None,
        };
        Some(Objective {
            step,
            phase: self.phase,
            hint,
            cleared: self
                .cleared
                .map(|(done, at)| (done, now.tick.saturating_sub(at)))
                .filter(|(_, age)| *age <= CLEARED_TICKS),
            can_skip: age >= SKIP_TICKS,
            marker: match (step, self.phase) {
                (Step::Egg, Phase::Main) => pad_marker(now),
                (Step::RunToFire | Step::Joust | Step::Frag, _) => rookie_marker(now),
                _ => None,
            },
            equip,
            progress,
        })
    }
}

/// Whether a slot holds `weapon` with ammunition.
fn holds(slots: &[Slot; 3], weapon: Weapon) -> bool {
    slots
        .iter()
        .any(|slot| slot.weapon == weapon && slot.ammo > 0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::Exhibition;

    /// A snapshot the tests edit: a mounted, healthy rider, id 1, at tick 100.
    fn frame(tick: u32) -> Snapshot {
        let mut s = Exhibition::new().frame().expect("frame");
        s.tick = tick;
        s.id = 1;
        s.arena.map = ArenaId::Coop;
        s.own.hp = 100;
        s.own.dead = 0;
        s.own.kit.foot_ticks = 0;
        s.own.kit.slots = [Slot::default(); 3];
        s.own.kit.selected = 0;
        s.own.kit.last_weapon = Weapon::Laser;
        s.own.kit.charge = 0;
        s.own.shot = 0;
        s.own.confirmed_hit = 0;
        s.own.spawn_tick = 10;
        s.own.vel = Vec3::ZERO;
        s.own.pos = Vec3::ZERO;
        s.confirmed_peck = false;
        s
    }
    fn record(killer: u64, victim: u64, tick: u32, flags: u8) -> KillRecord {
        KillRecord {
            seq: 0,
            tick,
            killer,
            victim,
            killer_rider: 0,
            victim_rider: 1,
            weapon: Weapon::Laser,
            flags,
            speed: 0,
            distance: 0,
        }
    }
    /// A training session already begun at step `n` on a quiet frame.
    fn at(step: usize) -> Training {
        let mut t = Training::new();
        let s = frame(100);
        t.observe(&s, &[]);
        for _ in 0..step {
            t.advance(&s);
        }
        t.observe(&s, &[]);
        t
    }
    /// A laser hit on tick `tick` at `speed` m/s.
    fn laser_hit(tick: u32, speed: f32) -> Snapshot {
        let mut s = frame(tick);
        s.own.vel = Vec3::new(speed, 0., 0.);
        s.own.shot = tick;
        s.own.confirmed_hit = tick;
        s.own.kit.last_weapon = Weapon::Laser;
        s
    }
    /// Riding at `speed` m/s, `x` metres along, on tick `tick`: up and down
    /// the infield (each 80 m wraps, a jump that doesn't count), never out
    /// in the service lane.
    fn riding(tick: u32, x: f32, speed: f32) -> Snapshot {
        let mut s = frame(tick);
        s.own.vel = Vec3::new(0., 0., speed);
        s.own.pos = Vec3::new(0., 0., x.rem_euclid(80.) - 40.);
        s
    }

    #[test]
    fn the_service_lane_is_not_the_oval_and_the_card_points_the_way_back() {
        let mut t = at(0);
        // Lapping the lane behind the east spring, at a gallop: no metres,
        // and after LANE_TICKS the card says how to get back.
        let lane = |tick: u32, z: f32| {
            let mut s = frame(tick);
            s.own.vel = Vec3::new(0., 0., 18.);
            s.own.pos = Vec3::new(65., 0.01, z);
            s
        };
        assert!(in_service_lane(lane(0, 0.).own.pos));
        let mut z = -20.;
        for tick in 101..100 + LANE_TICKS {
            z += 0.3;
            t.observe(&lane(tick, z), &[]);
            assert_ne!(t.objective(&lane(tick, z)).unwrap().hint, Some(Hint::Lane));
        }
        t.observe(&lane(100 + LANE_TICKS, z), &[]);
        let o = t.objective(&lane(100 + LANE_TICKS, z)).unwrap();
        assert_eq!(o.hint, Some(Hint::Lane));
        assert_eq!(o.progress, Some(0));
        // Back on the oval, the hint goes and the metres count again.
        let back = 102 + LANE_TICKS;
        t.observe(&riding(back, 0., 15.), &[]);
        let mut x = 0.;
        for tick in back + 1..back + 200 {
            x += 0.25;
            t.observe(&riding(tick, x, 15.), &[]);
        }
        let o = t.objective(&riding(back + 200, x, 15.)).unwrap();
        assert_eq!(o.hint, None);
        assert!(o.progress.unwrap() > 15, "{:?}", o.progress);
    }

    #[test]
    fn a_fresh_run_starts_at_the_steering_step() {
        let t = at(0);
        assert_eq!(t.step(), Some(Step::Steer));
        assert!(!t.is_complete());
    }

    #[test]
    fn step_one_counts_only_ground_ridden_at_a_trot_or_faster() {
        let mut t = at(0);
        // Ambling below a trot: nothing counts.
        let mut x = 0.;
        for tick in 101..400 {
            x += 0.1;
            assert_eq!(t.observe(&riding(tick, x, 6.), &[]), None);
        }
        assert_eq!(t.objective(&riding(400, x, 6.)).unwrap().progress, Some(0));
        // A respawn's jump is not riding either.
        x += 80.;
        t.observe(&riding(400, x, 15.), &[]);
        assert_eq!(t.objective(&riding(401, x, 15.)).unwrap().progress, Some(0));
        // At a trot, 0.25 m a tick: 880 ticks to ride 220 m.
        let mut cleared = None;
        for tick in 401..2000 {
            x += 0.25;
            if let Some(step) = t.observe(&riding(tick, x, 15.), &[]) {
                cleared = Some((step, tick));
                break;
            }
        }
        let (step, tick) = cleared.expect("cleared");
        assert_eq!(step, Step::Steer);
        assert!((1270..=1290).contains(&tick), "{tick}");
        assert_eq!(t.step(), Some(Step::RunToFire));
    }

    #[test]
    fn step_two_needs_a_laser_hit_and_ignores_a_peck_a_miss_and_an_old_hit() {
        let mut t = at(1);
        // A fast peck hit is not a laser hit.
        let mut peck = laser_hit(110, 20.);
        peck.own.kit.last_weapon = Weapon::Peck;
        peck.confirmed_peck = true;
        assert_eq!(t.observe(&peck, &[]), None);
        // A laser shot with no hit.
        let mut miss = frame(120);
        miss.own.vel = Vec3::new(20., 0., 0.);
        miss.own.shot = 120;
        assert_eq!(t.observe(&miss, &[]), None);
        // A hit from an earlier, different shot.
        let mut stale = laser_hit(130, 20.);
        stale.own.shot = 131;
        assert_eq!(t.observe(&stale, &[]), None);
        assert_eq!(t.step(), Some(Step::RunToFire));
        assert_eq!(t.observe(&laser_hit(140, 12.), &[]), Some(Step::RunToFire));
        assert_eq!(t.step(), Some(Step::Egg));
    }

    #[test]
    fn a_hit_confirmed_before_the_step_began_does_not_count() {
        let mut t = Training::new();
        let old = laser_hit(100, 20.);
        assert_eq!(t.observe(&old, &[]), None);
        t.advance(&old);
        let mut later = old.clone();
        later.tick = 101;
        assert_eq!(t.observe(&later, &[]), None);
        assert_eq!(t.step(), Some(Step::RunToFire));
    }

    fn holding(tick: u32, weapon: Weapon, ammo: u8, charge: u8) -> Snapshot {
        let mut s = frame(tick);
        s.own.kit.slots[0] = Slot { weapon, ammo };
        s.own.kit.selected = 1;
        s.own.kit.charge = charge;
        s
    }
    fn egg_shot(tick: u32, ammo: u8) -> Snapshot {
        let mut s = holding(tick, Weapon::Egg, ammo, 0);
        s.own.shot = tick;
        s.own.kit.last_weapon = Weapon::Egg;
        s
    }

    #[test]
    fn step_three_needs_the_egg_then_a_charged_shot() {
        let mut t = at(2);
        assert_eq!(t.step(), Some(Step::Egg));
        // Firing the laser is not it.
        assert_eq!(t.observe(&laser_hit(105, 20.), &[]), None);
        // Collect the egg launcher.
        assert_eq!(t.observe(&holding(110, Weapon::Egg, 3, 0), &[]), None);
        let o = t.objective(&holding(110, Weapon::Egg, 3, 0)).unwrap();
        assert_eq!(o.phase, Phase::Fire(Weapon::Egg));
        assert_eq!(o.progress, Some(0));
        // A weak egg: noted, not cleared.
        t.observe(&holding(114, Weapon::Egg, 3, 30), &[]);
        assert_eq!(t.observe(&egg_shot(115, 2), &[]), None);
        assert_eq!(
            t.objective(&holding(116, Weapon::Egg, 2, 0)).unwrap().hint,
            Some(Hint::Weak(30))
        );
        // Run until it glows, then fire.
        t.observe(&holding(150, Weapon::Egg, 2, 85), &[]);
        assert_eq!(t.observe(&egg_shot(151, 1), &[]), Some(Step::Egg));
        assert_eq!(t.step(), Some(Step::Joust));
    }

    #[test]
    fn losing_the_egg_goes_back_to_fetching_it() {
        let mut t = at(2);
        t.observe(&holding(110, Weapon::Egg, 1, 10), &[]);
        assert_eq!(t.observe(&egg_shot(111, 0), &[]), None);
        assert_eq!(t.objective(&frame(112)).unwrap().phase, Phase::Main);
        assert!(t.objective(&frame(112)).unwrap().marker.is_some());
    }

    #[test]
    fn the_egg_lesson_finds_the_third_slot_when_multiple_pickups_arrive_together() {
        let mut t = at(2);
        let mut s = frame(110);
        s.own.kit.slots = [
            Slot {
                weapon: Weapon::Seed,
                ammo: 4,
            },
            Slot {
                weapon: Weapon::Zap,
                ammo: 2,
            },
            Slot {
                weapon: Weapon::Egg,
                ammo: 3,
            },
        ];
        s.own.kit.selected = 2;
        s.own.kit.charge = 100;
        assert_eq!(t.observe(&s, &[]), None);
        let o = t.objective(&s).unwrap();
        assert_eq!(o.phase, Phase::Fire(Weapon::Egg));
        assert_eq!(
            o.equip,
            Some(Equip {
                action: crate::controls::THIRD_PICKUP,
                selected: false,
            })
        );
        assert_eq!(o.progress, None);

        s.tick += 1;
        s.own.kit.selected = 3;
        s.own.kit.charge = 0;
        s.own.kit.slots[2].ammo -= 1;
        s.own.kit.last_weapon = Weapon::Egg;
        s.own.shot = s.tick;
        assert_eq!(t.observe(&s, &[]), None);
        assert_eq!(t.objective(&s).unwrap().hint, Some(Hint::Weak(0)));

        s.tick += 1;
        s.own.kit.charge = EGG_CHARGED;
        t.observe(&s, &[]);
        assert_eq!(t.objective(&s).unwrap().progress, Some(EGG_CHARGED));
        s.tick += 1;
        s.own.kit.charge = 0;
        s.own.kit.slots[2].ammo -= 1;
        s.own.shot = s.tick;
        assert_eq!(t.observe(&s, &[]), Some(Step::Egg));
    }

    /// Steps 2, 4 and 5 need the Rookie, so the objective marks it, named
    /// ROOKIE; step 1 marks nothing and step 3 marks the egg launcher's crate.
    #[test]
    fn the_rookie_is_marked_in_the_steps_that_need_it() {
        let rookie = Vec3::new(30., 0., -12.);
        let with_rookie = |tick: u32| {
            let mut s = frame(tick);
            let mut rider = s.own;
            rider.pos = rookie;
            s.others = vec![peck_session::Remote::from_rider(2, rider, tick)];
            s
        };
        let at_rookie = peck_session::unpack(peck_session::pack(rookie));
        let steer = at(0).objective(&with_rookie(112)).unwrap();
        assert_eq!(steer.step, Step::Steer);
        assert_eq!(steer.marker, None);
        let egg = at(2).objective(&with_rookie(112)).unwrap();
        assert_eq!(egg.marker_label(), "EGG CRATE");
        assert_ne!(egg.marker, Some(at_rookie));
        for (index, step) in [(1, Step::RunToFire), (3, Step::Joust), (4, Step::Frag)] {
            let objective = at(index).objective(&with_rookie(112)).unwrap();
            assert_eq!(objective.step, step);
            assert_eq!(objective.marker, Some(at_rookie), "{step:?}");
            assert_eq!(objective.marker_label(), "ROOKIE");
        }
        // A Rookie waiting to respawn has nowhere to point at.
        let mut down = with_rookie(112);
        down.others[0].hp = 0;
        assert_eq!(at(4).objective(&down).unwrap().marker, None);
    }

    #[test]
    fn a_rider_already_holding_the_egg_only_has_the_shot_left() {
        let mut t = Training::new();
        let s = holding(100, Weapon::Egg, 3, 0);
        t.observe(&s, &[]);
        for _ in 0..2 {
            t.advance(&s);
        }
        assert_eq!(t.step(), Some(Step::Egg));
        assert_eq!(t.objective(&s).unwrap().phase, Phase::Fire(Weapon::Egg));
        t.observe(&holding(101, Weapon::Egg, 3, 100), &[]);
        assert_eq!(t.observe(&egg_shot(130, 2), &[]), Some(Step::Egg));
    }

    #[test]
    fn only_the_riders_own_joust_completes_step_four() {
        let mut t = at(3);
        assert_eq!(t.step(), Some(Step::Joust));
        // A laser frag is not a joust; nor is the Rookie's joust on the rider.
        let frag = record(1, 1001, 110, 0);
        let jousted = record(1001, 1, 115, kill_flags::JOUST);
        assert_eq!(t.observe(&frame(115), &[frag, jousted]), None);
        // A joust from before the step began.
        let old = record(1, 1001, 90, kill_flags::JOUST | kill_flags::UNSEAT);
        assert_eq!(t.observe(&frame(116), &[old]), None);
        // A pass that only throws the Rookie counts.
        let throw = record(1, 1001, 120, kill_flags::JOUST | kill_flags::UNSEAT);
        assert_eq!(t.observe(&frame(120), &[throw]), Some(Step::Joust));
        assert_eq!(t.step(), Some(Step::Frag));
    }

    #[test]
    fn only_a_frag_by_the_rider_completes_step_five() {
        let mut t = at(4);
        assert_eq!(t.step(), Some(Step::Frag));
        // The Rookie frags the rider.
        let rookie = record(1001, 1, 110, 0);
        assert_eq!(t.observe(&frame(110), &[rookie]), None);
        // The rider only unseats the Rookie.
        let unseat = record(1, 1001, 120, kill_flags::UNSEAT);
        assert_eq!(t.observe(&frame(120), &[rookie, unseat]), None);
        // A frag from before the step began.
        let old = record(1, 1001, 90, 0);
        assert_eq!(t.observe(&frame(125), &[old]), None);
        // A joust kill is a frag too.
        let frag = record(1, 1001, 130, kill_flags::JOUST);
        assert_eq!(
            t.observe(&frame(130), &[rookie, unseat, frag]),
            Some(Step::Frag)
        );
        assert!(t.is_complete());
        assert_eq!(t.observe(&frame(131), &[frag]), None);
        assert!(t.objective(&frame(131)).is_none());
    }

    #[test]
    fn a_stalled_step_hints_then_offers_a_skip_and_a_skip_moves_on_without_a_sting() {
        let mut t = at(1);
        let early = t.objective(&frame(100 + HINT_TICKS - 1)).unwrap();
        assert_eq!(early.hint, None);
        assert!(!early.can_skip);
        let late = t.objective(&frame(100 + HINT_TICKS)).unwrap();
        assert_eq!(late.hint, Some(Hint::Stalled));
        assert!(!t.skip(&frame(100 + HINT_TICKS)));
        let skip_at = frame(100 + SKIP_TICKS);
        assert!(t.objective(&skip_at).unwrap().can_skip);
        assert!(t.skip(&skip_at));
        assert_eq!(t.step(), Some(Step::Egg));
        assert!(t.objective(&skip_at).unwrap().cleared.is_none());
    }

    #[test]
    fn a_clear_shows_a_confirmation_that_fades() {
        let mut t = at(1);
        assert_eq!(t.observe(&laser_hit(110, 15.), &[]), Some(Step::RunToFire));
        let during = t.objective(&frame(120)).unwrap();
        assert_eq!(during.cleared, Some((Step::RunToFire, 10)));
        let after = t.objective(&frame(110 + CLEARED_TICKS + 1)).unwrap();
        assert_eq!(after.cleared, None);
    }

    #[test]
    fn a_restarted_match_keeps_the_step_and_ignores_the_old_clock() {
        let mut t = at(1);
        let mut late = frame(5000);
        late.own.confirmed_hit = 4990;
        t.observe(&late, &[]);
        // A new match: ticks start over; a hit confirmed on the old clock means nothing.
        let mut fresh = laser_hit(3, 15.);
        fresh.own.shot = 2;
        fresh.own.confirmed_hit = 2;
        assert_eq!(t.observe(&fresh, &[]), None);
        assert_eq!(t.step(), Some(Step::RunToFire));
        assert_eq!(t.observe(&laser_hit(40, 15.), &[]), Some(Step::RunToFire));
    }

    #[test]
    fn the_egg_step_marks_a_ready_egg_launcher() {
        let mut s = frame(100);
        s.version = peck_session::INVENTORY_VERSION;
        let marker = pad_marker(&s).expect("an egg launcher");
        assert!(
            s.arena
                .map
                .pads()
                .iter()
                .any(|(item, at)| *at == marker && item.weapon() == Some(Weapon::Egg))
        );
        // One on cooldown is not offered.
        s.arena.timers = [60; 9];
        assert!(pad_marker(&s).is_none());
    }

    #[test]
    fn the_session_rules_are_the_standard_against_the_trainer_on_the_coop() {
        let rules = rules();
        assert_eq!(
            (rules.map, rules.difficulty, rules.practice, rules.bots),
            (ArenaId::Coop, TRAINER, false, 1)
        );
        assert_eq!(rules.mode, Mode::FreeForAll);
        assert!(rules.twists.speed_kills());
        assert!(rules.twists.breakaway());
        assert!(rules.twists.joust_at(peck_session::VERSION));
        assert!(!rules.twists.nobody_dies());
    }

    #[test]
    fn the_offer_shows_once_on_a_fresh_profile() {
        let mut record = Record::default();
        assert!(record.should_offer());
        record.offered = true;
        assert!(!record.should_offer());
        let done = Record {
            completed: true,
            ..Default::default()
        };
        assert!(!done.should_offer());
    }

    /// Where a scripted rider should look to face `to` from `from`.
    fn aim(from: Vec3, to: Vec3) -> (i16, i16) {
        let d = to - from;
        let yaw = d.x.atan2(d.z);
        let pitch = (d.y / d.length().max(0.001)).asin();
        (
            (yaw * 32768. / std::f32::consts::PI) as i32 as i16,
            (pitch * 32768. / std::f32::consts::FRAC_PI_2) as i16,
        )
    }

    /// A scripted rider on the real simulation, playing each step the way
    /// the panel says: it chases the Rookie at full speed (steering the way
    /// a bot does), fires, fetches the egg and runs until it glows, and
    /// holds the beak down for the joust. Returns the steps the detector
    /// cleared, in order, and the tick of each.
    fn play(seed: u64, ticks: u32, start: usize, scripted: bool) -> Vec<(Step, u32)> {
        use peck_session::{
            Action, ClientView, FIRE, Input, JUMP, MELEE, Offline, Runner, USE, bot_breakaway_input,
        };
        let dir =
            std::env::temp_dir().join(format!("peck-train-play-{}-{seed}", std::process::id()));
        let mut o = Offline {
            runner: Runner::new_optional(&dir, rules(), seed).unwrap(),
            view: ClientView::default(),
            locals: Vec::new(),
            mail: Vec::new(),
        };
        o.runner.events.push(Action::Join(1));
        let mut t = Training::new();
        let mut cleared = Vec::new();
        let mut input = Input::default();
        let mut trail = std::collections::VecDeque::new();
        let (mut stalled, mut backing) = (0u32, 0u32);
        for _ in 0..ticks {
            o.step(input).unwrap();
            let Some(s) = o.view.latest.clone() else {
                continue;
            };
            if t.prev.is_none() {
                t.observe(&s, &[]);
                for _ in 0..start {
                    t.advance(&s);
                }
            }
            if let Some(step) = t.observe(&s, o.view.kills.records()) {
                cleared.push((step, s.tick));
            }
            if t.is_complete() {
                break;
            }
            let game = &o.runner.game;
            let rookie = game
                .scores()
                .map(|row| row.id)
                .find(|&id| id != 1)
                .and_then(|id| game.rider(id));
            input = Input::default();
            input.livery = s.own.livery;
            if !scripted {
                continue;
            }
            // Follow the Rookie's own line round the oval, a second behind
            // it, so the chase never cuts across the infield wall.
            if let Some(r) = rookie {
                trail.push_back(r.pos);
                if trail.len() > 60 {
                    trail.pop_front();
                }
            }
            // On foot: back to the bird and climb on.
            if s.own.kit.foot_ticks > 0 {
                let bird = s
                    .arena
                    .objects
                    .iter()
                    .filter(|object| object.kind.is_bird())
                    .map(|object| peck_session::unpack(object.xyz))
                    .min_by(|a, b| {
                        a.distance_squared(s.own.pos)
                            .total_cmp(&b.distance_squared(s.own.pos))
                    });
                if let Some(bird) = bird {
                    (input.yaw, input.pitch) = aim(s.own.eye(), bird + Vec3::Y);
                    input.forward = 127;
                    input.buttons = USE | JUMP;
                }
                continue;
            }
            // Wedged nose-first: back off, as the HUD's cue says, then go on.
            if s.own.speed() < 2. {
                stalled += 1;
            } else {
                stalled = 0;
            }
            if stalled > 45 {
                backing = 50;
                stalled = 0;
            }
            let objective = t.objective(&s);
            let fetching = objective
                .filter(|o| o.step == Step::Egg)
                .and_then(|o| o.marker);
            let near = rookie.is_some_and(|r| r.pos.distance(s.own.pos) < 18.);
            let chase = if near {
                rookie.map(|r| r.pos + r.vel * 0.3)
            } else {
                trail.front().copied()
            };
            let goal = fetching.or(chase);
            let Some(goal) = goal else { continue };
            (input.yaw, input.pitch) = aim(s.own.eye(), goal + Vec3::Y * 1.2);
            if backing > 0 {
                backing -= 1;
                input.forward = -127;
                input.side = 127;
                continue;
            }
            input.forward = 127;
            let shielded = s.others.iter().any(|r| r.id != s.id && r.motion.shielded());
            match t.step() {
                Some(Step::Egg) => {
                    if let Some(equip) = objective.and_then(|o| o.equip) {
                        input.slot = crate::controls::ride_input(
                            1 << equip.action,
                            glam::Vec2::ZERO,
                            false,
                            input,
                        )
                        .slot;
                        if equip.selected && s.own.kit.charge >= 90 && !shielded {
                            input.buttons = FIRE;
                        }
                    }
                }
                Some(Step::Joust) => input.buttons = MELEE,
                Some(Step::Steer) => {}
                _ => {
                    if t.step() == Some(Step::RunToFire) && s.own.kit.selected != 0 {
                        input.slot = 1;
                    }
                    if !shielded {
                        input.buttons = FIRE;
                    }
                }
            }
            // Steer the bird towards the goal the way a bot does; keep the aim.
            let steered = bot_breakaway_input(&s.own, input);
            input.side = steered.side;
            input.forward = steered.forward;
            input.slot |= steered.slot;
        }
        let _ = std::fs::remove_dir_all(dir);
        cleared
    }

    /// An unguided newcomer on the real simulation: holds forward, taps the
    /// steering keys at random, looks at the Rookie and fires once the card
    /// asks for a hit, and follows SPRING TO ARENA when the card says so.
    /// Returns the steps cleared with their ticks, the mounted ticks spent in
    /// the service lane, and the ticks played.
    /// One unguided run: the steps cleared (and when), ticks mounted in the
    /// service lane, ticks played, and the HUD audit taken every two
    /// seconds: (world labels left on a panel or card, labels hidden).
    fn newcomer(seed: u64, ticks: u32) -> (Vec<(Step, u32)>, u32, u32, (u32, u32)) {
        use peck_session::{
            Action, ClientView, FIRE, Input, JUMP, Offline, Runner, USE, bot_breakaway_input,
            coop_return,
        };
        let dir =
            std::env::temp_dir().join(format!("peck-train-newcomer-{}-{seed}", std::process::id()));
        let mut o = Offline {
            runner: Runner::new_optional(&dir, rules(), seed).unwrap(),
            view: ClientView::default(),
            locals: Vec::new(),
            mail: Vec::new(),
        };
        o.runner.events.push(Action::Join(1));
        let mut t = Training::new();
        let mut cleared = Vec::new();
        let mut input = Input::default();
        // A small xorshift: the same taps for the same seed.
        let mut rng = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1;
        let mut next = || {
            rng ^= rng << 13;
            rng ^= rng >> 7;
            rng ^= rng << 17;
            rng
        };
        let (mut side, mut hold) = (0i8, 0u32);
        let (mut lane, mut played) = (0u32, 0u32);
        let mut audit = (0u32, 0u32);
        let settings = crate::ui::Settings::default();
        for _ in 0..ticks {
            o.step(input).unwrap();
            let Some(s) = o.view.latest.clone() else {
                continue;
            };
            played += 1;
            if let Some(step) = t.observe(&s, o.view.kills.records()) {
                cleared.push((step, s.tick));
            }
            if cleared.len() >= 2 {
                break;
            }
            if played % 120 == 0 {
                let view = crate::ui::training::View {
                    active: true,
                    objective: t.objective(&s),
                    ..Default::default()
                };
                let drawn = crate::ui::hud_audit::draw_with(
                    &s,
                    &[],
                    o.view.kills.records(),
                    &settings,
                    view,
                );
                audit.0 += drawn.load.overlaps;
                audit.1 += drawn.load.hidden;
            }
            let mounted = s.own.kit.foot_ticks == 0 && s.own.hp > 0;
            lane += u32::from(mounted && in_service_lane(s.own.pos));
            input = Input::default();
            input.livery = s.own.livery;
            if !mounted {
                // Back to the bird and climb on, as the HUD says.
                if let Some(bird) = s
                    .arena
                    .objects
                    .iter()
                    .filter(|object| object.kind.is_bird())
                    .map(|object| peck_session::unpack(object.xyz))
                    .min_by(|a, b| {
                        a.distance_squared(s.own.pos)
                            .total_cmp(&b.distance_squared(s.own.pos))
                    })
                {
                    (input.yaw, input.pitch) = aim(s.own.eye(), bird + Vec3::Y);
                    input.forward = 127;
                    input.buttons = USE | JUMP;
                }
                continue;
            }
            let objective = t.objective(&s);
            if objective.is_some_and(|o| o.hint == Some(Hint::Lane)) {
                // Follow SPRING TO ARENA: the HUD's waypoint, then the deck.
                if let Some(deck) = coop_return::guided_return_deck(&s.own) {
                    let goal = coop_return::approach_waypoint(s.own.pos, deck).unwrap_or(deck);
                    (input.yaw, input.pitch) = aim(s.own.eye(), goal + Vec3::Y);
                    input.forward = 127;
                    let steered = bot_breakaway_input(&s.own, input);
                    input.side = steered.side;
                    input.forward = steered.forward;
                    input.slot |= steered.slot;
                    continue;
                }
            }
            // Hold W, and tap A or D now and then.
            if hold == 0 {
                side = [-127, 0, 0, 127][(next() % 4) as usize];
                hold = 30 + (next() % 60) as u32;
            }
            hold -= 1;
            input.forward = 127;
            input.side = side;
            let game = &o.runner.game;
            if let Some(rookie) = game
                .scores()
                .map(|row| row.id)
                .find(|&id| id != 1)
                .and_then(|id| game.rider(id))
            {
                (input.yaw, input.pitch) = aim(s.own.eye(), rookie.pos + Vec3::Y * 1.2);
                if t.step() == Some(Step::RunToFire) {
                    if s.own.kit.selected != 0 {
                        input.slot = 1;
                    }
                    input.buttons = FIRE;
                }
            }
        }
        let _ = std::fs::remove_dir_all(dir);
        (cleared, lane, played, audit)
    }

    /// Round 13: an unguided newcomer clears steps 1 and 2 within 90 s in at
    /// least 9 seeds of 10, spends at most a tenth of the time out in the
    /// service lane, and never has a world label painted over a HUD card.
    #[test]
    fn an_unguided_newcomer_clears_the_first_two_steps_in_ninety_seconds() {
        let (mut ok, mut lane, mut played) = (0, 0, 0);
        let (mut overlaps, mut hidden) = (0, 0);
        let mut report = Vec::new();
        for seed in 1..=10 {
            let (cleared, in_lane, ticks, audit) = newcomer(seed, 90 * 60);
            overlaps += audit.0;
            hidden += audit.1;
            let both = cleared.len() >= 2;
            ok += u32::from(both);
            lane += in_lane;
            played += ticks;
            report.push(format!(
                "seed {seed}: {:?} lane {:.0}%",
                cleared,
                100. * in_lane as f32 / ticks.max(1) as f32
            ));
        }
        let share = lane as f32 / played as f32;
        eprintln!(
            "{}\nlane {:.1}%; labels hidden off cards {hidden}",
            report.join("\n"),
            share * 100.
        );
        assert_eq!(overlaps, 0, "world labels painted over a HUD card");
        assert!(ok >= 9, "{ok} of 10 cleared both\n{}", report.join("\n"));
        // Under v59 a glance along The Coop's outer wall carries riders over
        // the lip again and again (12-21% of the time here even with the card's
        // prompt); from v60 the lip turns a mounted rider back.
        if peck_session::VERSION >= 60 {
            assert!(share <= 0.10, "lane {:.1}%", share * 100.);
        }
    }

    #[test]
    fn the_scripted_rider_clears_each_step_on_the_real_simulation() {
        // Each step is run from its own start, over a few seeds, so one lucky or
        // unlucky Rookie does not decide the result.
        let clears = |start: usize, step: Step| {
            (1..=6).any(|seed| {
                let run = play(seed, 8_000, start, true);
                run.first().map(|(s, _)| *s) == Some(step)
            })
        };
        assert!(clears(0, Step::Steer), "220 m at a trot or faster");
        assert!(clears(1, Step::RunToFire), "a laser hit");
        assert!(clears(2, Step::Egg), "the egg, charged, then fired");
        assert!(clears(3, Step::Joust), "a joust on the Rookie");
        assert!(clears(4, Step::Frag), "a frag on the Rookie");
        // The whole course in one run, on at least one seed.
        assert!(
            (1..=6).any(|seed| play(seed, 30_000, 0, true).len() == Step::ALL.len()),
            "all five steps in one session"
        );
    }

    #[test]
    fn a_rider_who_only_sits_there_clears_nothing_however_the_rookie_plays() {
        // The Rookie shoots an idle rider now and then, and none of the steps
        // is credited: no riding, no hit, no egg, no joust, and its own frags
        // are not ours.
        for start in 0..5 {
            for seed in 1..=3 {
                assert_eq!(
                    play(seed, 6_000, start, false),
                    vec![],
                    "start {start} seed {seed}"
                );
            }
        }
    }
}
