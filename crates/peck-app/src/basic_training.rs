//! Basic training: a short guided session against one Rookie on The Coop.
//!
//! The session runs on ordinary rules, so nothing here touches the
//! simulation. This module only watches the rider's own snapshots and the kill
//! records, one sim tick at a time, and decides when each of the five steps has
//! really happened:
//!
//! 1. A laser hit while riding at 12 m/s or more.
//! 2. A peck that lands.
//! 3. A weapon collected from a pad, then fired.
//! 4. Knocked off the ostrich, then back in the saddle.
//! 5. A frag on the Rookie.
//!
//! Every event counts only if it happened after the step became active, so a
//! hit thrown during step 1 never completes step 2. A step that stalls shows
//! a hint, and after a longer wait the pause menu offers to skip it.
use glam::Vec3;
use peck_session::{ArenaId, KillRecord, Mode, Rules, Slot, Snapshot, Weapon};
use serde::{Deserialize, Serialize};

/// Ground speed, in metres per second, a laser hit needs to count for step 1.
pub const LASER_SPEED: f32 = 12.;
/// A step with no progress shows a hint after this many ticks.
pub const HINT_TICKS: u32 = 25 * 60;
/// The pause menu offers to skip a step after this many ticks without progress.
pub const SKIP_TICKS: u32 = 75 * 60;
/// How long the "step cleared" confirmation stays up.
pub const CLEARED_TICKS: u32 = 150;
/// How long the note about a too-slow hit stays up.
const SLOW_TICKS: u32 = 8 * 60;

/// The rules every training session uses, whatever the skirmish settings say:
/// one Rookie on The Coop, free-for-all, a live match.
pub fn rules() -> Rules {
    Rules {
        map: ArenaId::Coop,
        difficulty: 0,
        practice: false,
        bots: 1,
        seats: 16,
        mode: Mode::FreeForAll,
        twists: Default::default(),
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
    Laser,
    Peck,
    Weapon,
    Remount,
    Frag,
}
impl Step {
    pub const ALL: [Self; 5] = [
        Self::Laser,
        Self::Peck,
        Self::Weapon,
        Self::Remount,
        Self::Frag,
    ];
    pub fn number(self) -> usize {
        Self::ALL.iter().position(|&s| s == self).unwrap_or(0) + 1
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Laser => "Hit at speed",
            Self::Peck => "Peck up close",
            Self::Weapon => "Grab a weapon",
            Self::Remount => "Remount",
            Self::Frag => "Frag the Rookie",
        }
    }
}

/// Where a step with two halves has got to.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Phase {
    /// The step's first (or only) half.
    Main,
    /// Step 3: a weapon is in hand and has not been fired yet.
    Fire(Weapon),
    /// Step 4: knocked off, waiting for the rider to climb back on.
    Climb,
}

/// Why a hint is showing.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hint {
    /// A laser hit landed below the speed threshold, at this many m/s.
    Slow(u8),
    /// The Rookie finished the rider on foot instead of leaving it to remount.
    Fragged,
    /// The step has stalled.
    Stalled,
}

/// Where a collected weapon sits: pickups are not equipped on their own, so the
/// rider has to select them before firing.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Equip {
    /// The control action that selects it: 13 for the first pickup slot, 14 for the second.
    pub action: usize,
    /// It is already in hand.
    pub selected: bool,
}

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
    /// A world position to mark, such as the weapon pad.
    pub marker: Option<Vec3>,
    /// Step 3, once a weapon is collected: how to bring it into hand.
    pub equip: Option<Equip>,
}

/// The parts of one snapshot that a step compares tick against tick.
#[derive(Clone, Copy, Debug)]
struct Mark {
    tick: u32,
    hit: u32,
    on_foot: bool,
    alive: bool,
    spawn: u32,
    slots: [Slot; 2],
}
impl Mark {
    fn of(s: &Snapshot) -> Self {
        Self {
            tick: s.tick,
            hit: s.own.confirmed_hit,
            on_foot: s.own.kit.foot_ticks > 0,
            alive: s.own.hp > 0 && s.own.dead == 0,
            spawn: s.own.spawn_tick,
            slots: s.own.kit.slots,
        }
    }
}

/// A weapon the rider collected between two marks: a new weapon in a slot, or
/// more ammunition for one already held.
fn collected(before: &[Slot; 2], after: &[Slot; 2]) -> Option<Weapon> {
    before
        .iter()
        .zip(after)
        .find(|(old, new)| {
            new.ammo > 0 && (old.weapon != new.weapon || old.ammo == 0 || new.ammo > old.ammo)
        })
        .map(|(_, new)| new.weapon)
}

/// A weapon pad that is ready to use, nearest to `from`. The Zap Cannon needs
/// a charge, so an Egg Launcher or Seed Shotgun pad is preferred.
pub fn pad_marker(s: &Snapshot) -> Option<Vec3> {
    let ready = s
        .arena
        .map
        .pads()
        .iter()
        .zip(s.arena.timers)
        .filter(|((item, _), timer)| *timer == 0 && item.weapon().is_some())
        .map(|((item, at), _)| (item.weapon() == Some(Weapon::Zap), *at));
    ready
        .min_by(|a, b| {
            a.0.cmp(&b.0).then_with(|| {
                a.1.distance_squared(s.own.pos)
                    .total_cmp(&b.1.distance_squared(s.own.pos))
            })
        })
        .map(|(_, at)| at)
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
    slow: Option<(u8, u32)>,
    fragged: bool,
    cleared: Option<(Step, u32)>,
    /// The `spawn_tick` of the life that was knocked off, in step 4.
    unseated_life: u32,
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
            slow: None,
            fragged: false,
            cleared: None,
            unseated_life: 0,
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
        self.slow = None;
        self.fragged = false;
        match self.step() {
            // Already holding a weapon: the pickup has happened, so only the shot is left.
            Some(Step::Weapon) => {
                if let Some(slot) = now
                    .own
                    .kit
                    .slots
                    .iter()
                    .find(|slot| slot.ammo > 0 && slot.weapon != Weapon::Laser)
                {
                    self.phase = Phase::Fire(slot.weapon);
                }
            }
            // Already on foot after a real knock-off: only the climb back is left.
            Some(Step::Remount) => {
                if now.own.kit.foot_ticks > 0 && now.own.hp > 0 && now.own.dead == 0 {
                    self.phase = Phase::Climb;
                    self.unseated_life = now.own.spawn_tick;
                }
            }
            _ => {}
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
        if self
            .cleared
            .is_some_and(|(_, at)| now.tick.saturating_sub(at) > CLEARED_TICKS)
        {
            self.cleared = None;
        }
        let step = self.step()?;
        let own = &now.own;
        let fresh_shot = own.shot > self.since;
        let done = match step {
            Step::Laser => {
                let landed = own.confirmed_hit > self.since
                    && own.confirmed_hit == own.shot
                    && own.kit.last_weapon == Weapon::Laser;
                if landed && own.confirmed_hit != prev.hit {
                    let speed = own.speed();
                    if speed >= LASER_SPEED {
                        true
                    } else {
                        self.slow = Some((speed.round().clamp(0., 255.) as u8, now.tick));
                        false
                    }
                } else {
                    false
                }
            }
            Step::Peck => now.confirmed_peck && fresh_shot && own.confirmed_hit == own.shot,
            Step::Weapon => match self.phase {
                Phase::Fire(weapon) => fresh_shot && own.kit.last_weapon == weapon,
                _ => {
                    if let Some(weapon) = collected(&prev.slots, &mark.slots)
                        && weapon != Weapon::Laser
                    {
                        self.phase = Phase::Fire(weapon);
                        self.since = now.tick;
                        self.began = now.tick;
                    }
                    false
                }
            },
            Step::Remount => {
                let alive = mark.alive;
                match self.phase {
                    Phase::Climb => {
                        if !alive || mark.spawn != self.unseated_life {
                            // Finished on foot: back to waiting for a knock-off.
                            self.phase = Phase::Main;
                            self.fragged = true;
                            self.began = now.tick;
                            false
                        } else {
                            prev.on_foot && !mark.on_foot
                        }
                    }
                    _ => {
                        if !prev.on_foot && mark.on_foot && alive && mark.spawn == prev.spawn {
                            self.phase = Phase::Climb;
                            self.unseated_life = mark.spawn;
                            self.fragged = false;
                            self.began = now.tick;
                        }
                        false
                    }
                }
            }
            Step::Frag => kills
                .iter()
                .any(|r| r.killer == now.id && r.is_frag() && r.tick > self.since),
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
        let hint = if self.fragged {
            Some(Hint::Fragged)
        } else if let Some((speed, at)) = self.slow
            && now.tick.saturating_sub(at) < SLOW_TICKS
        {
            Some(Hint::Slow(speed))
        } else if age >= HINT_TICKS {
            Some(Hint::Stalled)
        } else {
            None
        };
        let equip = match (step, self.phase) {
            (Step::Weapon, Phase::Fire(weapon)) => now
                .own
                .kit
                .slots
                .iter()
                .position(|slot| slot.weapon == weapon && slot.ammo > 0)
                .map(|i| Equip {
                    action: 13 + i,
                    selected: usize::from(now.own.kit.selected) == i + 1,
                }),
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
            marker: (step == Step::Weapon && self.phase == Phase::Main)
                .then(|| pad_marker(now))
                .flatten(),
            equip,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Exhibition, kill_flags};

    /// A snapshot the tests edit: a mounted, healthy rider, id 1, at tick 100.
    fn frame(tick: u32) -> Snapshot {
        let mut s = Exhibition::new().frame().expect("frame");
        s.tick = tick;
        s.id = 1;
        s.arena.map = ArenaId::Coop;
        s.own.hp = 100;
        s.own.dead = 0;
        s.own.kit.foot_ticks = 0;
        s.own.kit.slots = [Slot::default(); 2];
        s.own.kit.selected = 0;
        s.own.kit.last_weapon = Weapon::Laser;
        s.own.shot = 0;
        s.own.confirmed_hit = 0;
        s.own.spawn_tick = 10;
        s.own.vel = Vec3::ZERO;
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

    #[test]
    fn a_fresh_run_starts_at_the_laser_step() {
        let t = at(0);
        assert_eq!(t.step(), Some(Step::Laser));
        assert!(!t.is_complete());
    }

    #[test]
    fn a_laser_hit_below_twelve_metres_a_second_does_not_clear_step_one() {
        let mut t = at(0);
        assert_eq!(t.observe(&laser_hit(110, 11.9), &[]), None);
        assert_eq!(t.step(), Some(Step::Laser));
        // The rider is told how fast the hit was.
        let hint = t.objective(&laser_hit(111, 11.9)).unwrap().hint;
        assert_eq!(hint, Some(Hint::Slow(12)));
        assert_eq!(t.observe(&laser_hit(130, 12.0), &[]), Some(Step::Laser));
        assert_eq!(t.step(), Some(Step::Peck));
    }

    #[test]
    fn step_one_ignores_a_peck_and_a_miss() {
        let mut t = at(0);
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
        // A hit from an earlier, different shot (confirmation older than the shot).
        let mut stale = laser_hit(130, 20.);
        stale.own.shot = 131;
        assert_eq!(t.observe(&stale, &[]), None);
        assert_eq!(t.step(), Some(Step::Laser));
    }

    #[test]
    fn a_hit_confirmed_before_the_step_began_does_not_count() {
        let mut t = Training::new();
        // The first look at the match already shows an old confirmed hit.
        let old = laser_hit(100, 20.);
        assert_eq!(t.observe(&old, &[]), None);
        let mut later = old.clone();
        later.tick = 101;
        assert_eq!(t.observe(&later, &[]), None);
        assert_eq!(t.step(), Some(Step::Laser));
    }

    #[test]
    fn a_peck_thrown_in_step_one_does_not_complete_step_two() {
        let mut t = at(0);
        let mut peck = laser_hit(110, 20.);
        peck.own.kit.last_weapon = Weapon::Peck;
        peck.confirmed_peck = true;
        t.observe(&peck, &[]);
        t.observe(&laser_hit(120, 14.), &[]);
        assert_eq!(t.step(), Some(Step::Peck));
        // The old peck is still "confirmed" on the snapshot; it must not count.
        let mut again = peck.clone();
        again.tick = 121;
        assert_eq!(t.observe(&again, &[]), None);
        assert_eq!(t.step(), Some(Step::Peck));
    }

    #[test]
    fn a_peck_hit_after_step_two_began_completes_it_and_a_laser_hit_does_not() {
        let mut t = at(1);
        assert_eq!(t.step(), Some(Step::Peck));
        assert_eq!(t.observe(&laser_hit(110, 20.), &[]), None);
        let mut peck = laser_hit(120, 3.);
        peck.own.kit.last_weapon = Weapon::Peck;
        peck.confirmed_peck = true;
        assert_eq!(t.observe(&peck, &[]), Some(Step::Peck));
        assert_eq!(t.step(), Some(Step::Weapon));
    }

    fn holding(tick: u32, weapon: Weapon, ammo: u8) -> Snapshot {
        let mut s = frame(tick);
        s.own.kit.slots[0] = Slot { weapon, ammo };
        s.own.kit.selected = 1;
        s
    }

    #[test]
    fn step_three_needs_a_pickup_and_then_a_shot_with_that_weapon() {
        let mut t = at(2);
        assert_eq!(t.step(), Some(Step::Weapon));
        // Firing the laser is not it.
        assert_eq!(t.observe(&laser_hit(105, 20.), &[]), None);
        // Collect an egg launcher.
        assert_eq!(t.observe(&holding(110, Weapon::Egg, 10), &[]), None);
        assert_eq!(
            t.objective(&holding(110, Weapon::Egg, 10)).unwrap().phase,
            Phase::Fire(Weapon::Egg)
        );
        // A peck is not firing the egg.
        let mut peck = holding(115, Weapon::Egg, 10);
        peck.own.shot = 115;
        peck.own.kit.last_weapon = Weapon::Peck;
        assert_eq!(t.observe(&peck, &[]), None);
        // The egg itself.
        let mut egg = holding(120, Weapon::Egg, 9);
        egg.own.shot = 120;
        egg.own.kit.last_weapon = Weapon::Egg;
        assert_eq!(t.observe(&egg, &[]), Some(Step::Weapon));
        assert_eq!(t.step(), Some(Step::Remount));
    }

    #[test]
    fn topping_up_a_held_weapon_counts_as_collecting_it() {
        let mut t = at(2);
        t.observe(&holding(110, Weapon::Seed, 4), &[]);
        assert_eq!(
            t.objective(&holding(111, Weapon::Seed, 4)).unwrap().phase,
            Phase::Fire(Weapon::Seed)
        );
        let mut t = at(2);
        t.observe(&holding(110, Weapon::Seed, 4), &[]);
        // Re-grab a different pad: stays on the weapon in hand.
        assert_eq!(t.observe(&holding(120, Weapon::Seed, 12), &[]), None);
    }

    #[test]
    fn a_rider_already_holding_a_weapon_only_has_the_shot_left() {
        let mut t = Training::new();
        let mut s = holding(100, Weapon::Egg, 10);
        s.own.confirmed_hit = 0;
        t.observe(&s, &[]);
        // Finish step one and two with the egg in hand.
        for _ in 0..2 {
            t.advance(&s);
        }
        assert_eq!(t.step(), Some(Step::Weapon));
        assert_eq!(t.objective(&s).unwrap().phase, Phase::Fire(Weapon::Egg));
        let mut shot = holding(130, Weapon::Egg, 9);
        shot.own.shot = 130;
        shot.own.kit.last_weapon = Weapon::Egg;
        t.observe(&frame(101), &[]);
        assert_eq!(t.observe(&shot, &[]), Some(Step::Weapon));
    }

    fn on_foot(tick: u32, life: u32) -> Snapshot {
        let mut s = frame(tick);
        s.own.kit.foot_ticks = 5;
        s.own.spawn_tick = life;
        s
    }

    #[test]
    fn step_four_needs_the_knock_off_and_then_the_remount() {
        let mut t = at(3);
        assert_eq!(t.step(), Some(Step::Remount));
        // Still riding: nothing.
        assert_eq!(t.observe(&frame(110), &[]), None);
        // Knocked off.
        assert_eq!(t.observe(&on_foot(120, 10), &[]), None);
        assert_eq!(t.objective(&on_foot(121, 10)).unwrap().phase, Phase::Climb);
        // Still on foot.
        assert_eq!(t.observe(&on_foot(130, 10), &[]), None);
        // Back in the saddle.
        assert_eq!(t.observe(&frame(140), &[]), Some(Step::Remount));
        assert_eq!(t.step(), Some(Step::Frag));
    }

    #[test]
    fn dying_on_foot_and_respawning_mounted_is_not_a_remount() {
        let mut t = at(3);
        t.observe(&on_foot(120, 10), &[]);
        // Fragged on foot: down, then a new life in the saddle (v39 respawn).
        let mut dead = on_foot(130, 10);
        dead.own.hp = 0;
        dead.own.dead = 100;
        assert_eq!(t.observe(&dead, &[]), None);
        assert_eq!(t.objective(&dead).unwrap().hint, Some(Hint::Fragged));
        let mut respawn = frame(240);
        respawn.own.spawn_tick = 230;
        assert_eq!(t.observe(&respawn, &[]), None);
        assert_eq!(t.step(), Some(Step::Remount));
        assert_eq!(t.objective(&respawn).unwrap().phase, Phase::Main);
        // A real knock-off in the new life, then a remount, finishes it.
        assert_eq!(t.observe(&on_foot(300, 230), &[]), None);
        assert_eq!(t.objective(&on_foot(301, 230)).unwrap().phase, Phase::Climb);
        let mut back = frame(330);
        back.own.spawn_tick = 230;
        assert_eq!(t.observe(&back, &[]), Some(Step::Remount));
    }

    #[test]
    fn a_rider_already_on_foot_when_step_four_begins_only_has_the_climb_left() {
        let mut t = Training::new();
        let s = on_foot(100, 10);
        t.observe(&s, &[]);
        for _ in 0..3 {
            t.advance(&s);
        }
        assert_eq!(t.objective(&s).unwrap().phase, Phase::Climb);
        t.observe(&on_foot(101, 10), &[]);
        assert_eq!(t.observe(&frame(110), &[]), Some(Step::Remount));
    }

    #[test]
    fn only_a_frag_by_the_rider_completes_step_five() {
        let mut t = at(4);
        assert_eq!(t.step(), Some(Step::Frag));
        // The Rookie frags someone else, or the rider.
        let rookie = record(1002, 1, 110, 0);
        assert_eq!(t.observe(&frame(110), &[rookie]), None);
        // The rider only unseats the Rookie.
        let unseat = record(1, 1002, 120, kill_flags::UNSEAT);
        assert_eq!(t.observe(&frame(120), &[rookie, unseat]), None);
        // A frag from before the step began.
        let old = record(1, 1002, 90, 0);
        assert_eq!(t.observe(&frame(125), &[old]), None);
        // The real thing.
        let frag = record(1, 1002, 130, 0);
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
        assert_eq!(t.step(), Some(Step::Weapon));
        assert!(t.objective(&skip_at).unwrap().cleared.is_none());
    }

    #[test]
    fn a_clear_shows_a_confirmation_that_fades() {
        let mut t = at(0);
        assert_eq!(t.observe(&laser_hit(110, 15.), &[]), Some(Step::Laser));
        let during = t.objective(&frame(120)).unwrap();
        assert_eq!(during.cleared, Some((Step::Laser, 10)));
        let after = t.objective(&frame(110 + CLEARED_TICKS + 1)).unwrap();
        assert_eq!(after.cleared, None);
    }

    #[test]
    fn a_restarted_match_keeps_the_step_and_ignores_the_old_clock() {
        let mut t = at(1);
        let mut late = frame(5000);
        late.own.confirmed_hit = 4990;
        t.observe(&late, &[]);
        // A new match: ticks start over, a peck confirmed on the old clock is meaningless.
        let mut fresh = frame(3);
        fresh.own.shot = 2;
        fresh.own.confirmed_hit = 2;
        fresh.confirmed_peck = true;
        assert_eq!(t.observe(&fresh, &[]), None);
        assert_eq!(t.step(), Some(Step::Peck));
        let mut peck = frame(40);
        peck.own.shot = 40;
        peck.own.confirmed_hit = 40;
        peck.confirmed_peck = true;
        assert_eq!(t.observe(&peck, &[]), Some(Step::Peck));
    }

    #[test]
    fn the_weapon_step_marks_a_ready_weapon_pad() {
        let mut s = frame(100);
        s.arena.map = ArenaId::Coop;
        let marker = pad_marker(&s).expect("a pad");
        assert!(s.arena.map.pads().iter().any(|(_, at)| *at == marker));
        // A pad on cooldown is not offered.
        s.arena.timers = [60; 9];
        assert!(pad_marker(&s).is_none());
    }

    #[test]
    fn the_session_rules_are_a_rookie_on_the_coop_and_nothing_else() {
        let rules = rules();
        assert_eq!(
            (rules.map, rules.difficulty, rules.practice, rules.bots),
            (ArenaId::Coop, 0, false, 1)
        );
        assert_eq!(rules.mode, Mode::FreeForAll);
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

    /// A scripted rider on the real simulation: charges the Rookie and fires,
    /// sits still to be knocked off, then runs to the loose ostrich and climbs
    /// on. Returns the steps the detector cleared, in order, and the tick of each.
    fn play(seed: u64, ticks: u32, start: usize, scripted: bool) -> Vec<(Step, u32)> {
        use peck_session::{Action, ClientView, Input, Offline, Runner, USE};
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
            let sitting = t.step() == Some(Step::Remount) && t.phase == Phase::Main;
            if t.step() == Some(Step::Remount) && t.phase == Phase::Climb {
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
                    input.buttons = USE | peck_session::JUMP;
                }
            } else if t.step() == Some(Step::Weapon)
                && let Some(pad) = pad_marker(&s)
                && t.phase == Phase::Main
            {
                (input.yaw, input.pitch) = aim(s.own.eye(), pad);
                input.forward = 127;
                input.buttons = peck_session::JUMP;
            } else if t.step() == Some(Step::Weapon) {
                (input.yaw, input.pitch) =
                    aim(s.own.eye(), rookie.map_or(Vec3::Z, |r| r.pos + Vec3::Y));
                if let Some(equip) = t.objective(&s).and_then(|o| o.equip) {
                    input.slot = (equip.action - 12 + 1) as u8;
                    // Fire only once the weapon is in hand.
                    if equip.selected {
                        input.buttons = peck_session::FIRE;
                    }
                }
            } else if !sitting && let Some(rookie) = rookie {
                (input.yaw, input.pitch) = aim(s.own.eye(), rookie.pos + Vec3::Y * 1.2);
                // Like a player, hold fire and keep building speed while the Rookie
                // shows its v43 opening shield.
                let shielded = s.others.iter().any(|r| r.id != s.id && r.motion.shielded());
                let far = shielded || rookie.pos.distance(s.own.pos) > 14.;
                // Gallop at the Rookie to build speed, then circle it while firing.
                input.forward = if far { 127 } else { 60 };
                input.side = if far { 0 } else { 127 };
                input.buttons = if shielded { 0 } else { peck_session::FIRE }
                    | if s.own.grounded {
                        peck_session::JUMP
                    } else {
                        0
                    };
            }
        }
        let _ = std::fs::remove_dir_all(dir);
        cleared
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
        assert!(clears(0, Step::Laser), "a laser hit at 12 m/s or more");
        assert!(clears(2, Step::Weapon), "a pad pickup then a shot");
        assert!(clears(3, Step::Remount), "knocked off, then back on");
        assert!(clears(4, Step::Frag), "a frag on the Rookie");
        // A peck follows the laser hit in the same run. The scripted rider is crude,
        // so only a few seeds manage it: about one in four, as before the v43 opening.
        assert!((1..=12).any(|seed| {
            play(seed, 8_000, 0, true)
                .iter()
                .map(|(s, _)| *s)
                .take(2)
                .eq([Step::Laser, Step::Peck])
        }));
    }

    #[test]
    fn a_rider_who_only_sits_there_clears_nothing_however_the_rookie_plays() {
        // The Rookie unseats and frags an idle rider, and gets none of the steps
        // credited: no hit, no pickup, no remount, and its own frags are not ours.
        for start in [0, 1, 2, 4] {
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
