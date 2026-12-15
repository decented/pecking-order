//! King of the Cake (v40): one cake, held for points.
//!
//! One cake waits at a spawn point. A rider takes it by touching it, mounted
//! or on foot, and scores one point for every second held, counted in ticks.
//! The first to [`cake_target_points`] wins (90 in v40, scaled by field
//! size from v41); otherwise the ten-minute limit
//! decides. Unseating or fragging the carrier drops the cake where they fell.
//! A loose cake can be taken by anyone except the rider who dropped it, for
//! [`CAKE_IMMUNITY_TICKS`]. Left alone for [`cake_reset_ticks`] it returns to
//! the next spawn point.
//!
//! Balance. The carrier is the target of the whole field, so the cake must be
//! catchable or one fast rider would ride out the clock:
//! - The carrier's horizontal speed is capped at 85% of the 42 m/s ride
//!   limit ([`CAKE_SPEED_CAP`], 35.7 m/s), checked inside the move and again
//!   at the end of the tick, so surf banks, air strafes, springs and egg
//!   blasts can't carry them past it. A carrier still gallops (24 m/s) and
//!   can surf well above that, but the last 6 m/s of every momentum line
//!   belongs to the chasers, who can run a fleeing carrier down. (A cap at
//!   85% of the gallop, 20.4 m/s, was also tried: it shortens holds further
//!   and fewer matches reach 90 points.)
//! - The carrier fires only the starter: laser eyes mounted, the sling on foot,
//!   and the peck. A loaded pickup stays in its slot but can't be selected, so
//!   the leader can't also hold the Zap Cannon or splash eggs at a crowd.
//! - Frags score nothing towards the cake. They still count for the feed,
//!   medals and XP, and fragging or unseating the carrier earns Cake Thief.
//! - Spawn protection (two seconds from v39) blocks a pickup: a rider can't
//!   respawn into a free cake and ride away untouchable.
use super::*;

/// The first rules version with King of the Cake.
pub const CAKE_VERSION: u8 = 40;
/// The first rules version whose cake target follows the field size and
/// whose loose cake resets sooner (v41). Before it, 90 points and 8 s.
pub const CAKE_PACING_VERSION: u8 = 41;
/// Points that won a v40 cake match. One point per second held.
pub const CAKE_TARGET_POINTS: u32 = 90;
/// Held ticks that won a v40 cake match.
pub const CAKE_TARGET_TICKS: u32 = CAKE_TARGET_POINTS * HZ;
/// A loose v40 cake returned to the next spawn point after eight seconds.
pub const CAKE_RESET_TICKS: u32 = 8 * HZ;

/// Points that win a cake match of rules `version` for a field of `riders`.
///
/// From v41 a crowded field contests the cake more, so every hold is
/// shorter: 45 points for up to four riders, 5 fewer for every two more,
/// never below 25. At 90 points only 4 of 18 eight-bot matches reached the
/// target before the ten-minute clock.
pub fn cake_target_points(version: u8, riders: usize) -> u32 {
    if version < CAKE_PACING_VERSION {
        return CAKE_TARGET_POINTS;
    }
    let extra = riders.saturating_sub(4).div_ceil(2) as u32;
    45u32.saturating_sub(5 * extra).max(25)
}
/// Held ticks that win, as [`cake_target_points`].
pub fn cake_target_ticks(version: u8, riders: usize) -> u32 {
    cake_target_points(version, riders) * HZ
}
/// Ticks a loose cake waits before it resets: 8 s before v41, then 5 s.
pub fn cake_reset_ticks(version: u8) -> u32 {
    if version < CAKE_PACING_VERSION {
        CAKE_RESET_TICKS
    } else {
        5 * HZ
    }
}
/// The rider who dropped the cake can't take it back for 1.5 seconds.
pub const CAKE_IMMUNITY_TICKS: u32 = 90;
/// The carrier's top horizontal speed: 85% of [`MAX_RIDE_SPEED`].
pub const CAKE_SPEED_CAP: f32 = 0.85 * MAX_RIDE_SPEED;
/// Horizontal reach from a rider's centre that touches the cake: a body
/// radius plus the cake, with room for a riderless bird standing over it.
pub const CAKE_TOUCH: f32 = 2.;
/// Recent cake events kept for the feed.
const EVENT_WINDOW: usize = 16;

/// Spawn points per arena, in rotation order: open, level floor that every
/// rider can reach, at least six metres from any wall.
pub fn cake_spawns(map: ArenaId) -> [Vec3; 3] {
    match map {
        // The south infield, the north infield and the gap beside the bridge.
        ArenaId::Coop | ArenaId::CoopXl => [
            Vec3::new(0., 0., -42.),
            Vec3::new(0., 0., 34.),
            Vec3::new(0., 0., -8.),
        ]
        .map(|pos| map.scale_xz(pos)),
        // The wash below the rock span, the river bend and the north flats.
        ArenaId::RedGorge => [
            Vec3::new(8., 0., 6.),
            Vec3::new(0., 0., -30.),
            Vec3::new(-12., 0., 46.),
        ],
        // The relay base, the south yard and the hangar apron.
        ArenaId::Thornwatch => [
            Vec3::new(-2., 0., 18.),
            Vec3::new(2., 0., -20.),
            Vec3::new(4., 0., 52.),
        ],
        // Never a cake match; the infields of the eight, or the canyon floor.
        ArenaId::GorgeRun | ArenaId::Narrows => {
            let (x, y, z, _) = crate::gallery::layout(map).spawn;
            [Vec3::new(x, y, z); 3]
        }
        ArenaId::Clover
        | ArenaId::Serpent
        | ArenaId::Quarry
        | ArenaId::Polder
        | ArenaId::Cinder
        | ArenaId::CoopOval
        | ArenaId::Glacier
        | ArenaId::Flyover
        | ArenaId::Mesa => map.data().cake,
        ArenaId::Gallery => [
            Vec3::new(0., 0., 58.),
            Vec3::new(0., 0., -58.),
            Vec3::new(0., 0., 0.),
        ],
    }
}

/// The floor under `at`, or `None` over a drop with no floor in reach.
fn floor_below(map: ArenaId, at: Vec3) -> Option<Vec3> {
    map.trace(at + Vec3::Y * 0.5, Vec3::NEG_Y * 48., 0., 0.)
        .map(|(t, _)| at + Vec3::Y * (0.5 - 48. * t + 0.02))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CakeEventKind {
    /// Taken from its spawn point.
    Take,
    /// Taken while loose after someone else dropped it.
    Steal,
    /// Taken back by the rider who dropped it.
    Recover,
    /// Knocked loose: the carrier was unseated, fragged or left.
    Drop,
    /// Left alone too long: back to a spawn point.
    Reset,
}
impl CakeEventKind {
    /// Whether the cake changed hands.
    pub fn taken(self) -> bool {
        matches!(self, Self::Take | Self::Steal | Self::Recover)
    }
}

/// One line for the feed. Presentation only: never hashed.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CakeEvent {
    pub seq: u32,
    pub tick: u32,
    pub kind: CakeEventKind,
    /// The rider who took or dropped the cake; 0 for a reset.
    pub rider: u64,
    /// Their character index, so a name survives them leaving.
    pub character: u8,
    pub pos: Vec3,
}

/// The cake as the client draws it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct CakeView {
    pub pos: Vec3,
    pub carrier: Option<u64>,
    pub on_spawn: bool,
    /// Ticks until a loose cake resets. 0 while carried or on its spawn.
    pub reset_in: u32,
    /// The rider who may not take it back yet.
    pub immune: Option<u64>,
    /// Ticks the current carrier has held it since taking it.
    pub streak: u32,
    /// Held ticks for every seated rider, by id.
    pub held: Vec<(u64, u32)>,
    pub changes: u32,
    pub events: Vec<CakeEvent>,
    /// Held ticks that win this match.
    pub target: u32,
    /// Ticks a loose cake waits before it resets.
    pub reset_ticks: u32,
}
impl CakeView {
    /// Points that win this match.
    pub fn target_points(&self) -> u32 {
        self.target / HZ
    }
    /// Held ticks for `id`.
    pub fn held_by(&self, id: u64) -> u32 {
        self.held
            .iter()
            .find(|(rider, _)| *rider == id)
            .map_or(0, |(_, ticks)| *ticks)
    }
    /// Points (whole seconds held) for `id`.
    pub fn points(&self, id: u64) -> u32 {
        self.held_by(id) / HZ
    }
    /// The rider with the most held ticks, ties to the lower id.
    pub fn leader(&self) -> Option<(u64, u32)> {
        self.held
            .iter()
            .copied()
            .max_by_key(|(id, ticks)| (*ticks, std::cmp::Reverse(*id)))
    }
}

/// Per-seat cake state, from v40 in every match.
#[derive(Clone, Copy, Debug, Default, Serialize, Deserialize)]
pub(super) struct SeatCake {
    /// Ticks this rider has held the cake.
    pub held: u32,
    /// A bot's last look at the carrier: position, velocity and tick.
    pub sighting: Option<(Vec3, Vec3, u32)>,
}

/// The cake in a King of the Cake match.
#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub(super) struct Cake {
    pub pos: Vec3,
    /// Carrier id, or 0 while loose or on a spawn point.
    pub carrier: u64,
    /// The carrier was mounted at the end of the last tick.
    pub mounted: bool,
    /// Index into [`cake_spawns`] of the current or last spawn point.
    pub spawn: u8,
    pub on_spawn: bool,
    pub dropped_by: u64,
    pub dropped_at: u32,
    pub taken_at: u32,
    pub last_carrier: u64,
    /// Changes of hands: takes by a rider other than the previous carrier.
    pub changes: u32,
    /// A carrying bot's current escape point and the tick it is replanned.
    pub flee: Vec3,
    pub flee_until: u32,
    #[serde(skip)]
    pub events: VecDeque<CakeEvent>,
    #[serde(skip)]
    pub next_event: u32,
}
impl Cake {
    pub(super) fn new(map: ArenaId, seed: u64) -> Self {
        let spawn = (seed % 3) as u8;
        Self {
            pos: Self::spawn_point(map, spawn),
            spawn,
            on_spawn: true,
            ..Self::default()
        }
    }
    fn spawn_point(map: ArenaId, index: u8) -> Vec3 {
        let at = cake_spawns(map)[usize::from(index) % 3];
        floor_below(map, at + Vec3::Y * 2.).unwrap_or(at)
    }
    fn note(&mut self, tick: u32, kind: CakeEventKind, rider: u64, character: u8) {
        if self.events.len() == EVENT_WINDOW {
            self.events.pop_front();
        }
        self.events.push_back(CakeEvent {
            seq: self.next_event,
            tick,
            kind,
            rider,
            character,
            pos: self.pos,
        });
        self.next_event += 1;
    }
}

fn character(r: &Rider) -> u8 {
    Appearance::unpack(r.livery).rider as u8
}

impl Game {
    /// The cake, in a King of the Cake match.
    pub(super) fn cake_state(&self) -> Option<&Cake> {
        self.cake.as_ref()?.as_ref()
    }
    /// The current carrier, in a King of the Cake match.
    pub fn cake_carrier(&self) -> Option<u64> {
        self.cake_state()
            .map(|c| c.carrier)
            .filter(|&carrier| carrier != 0)
    }
    /// Held ticks for `id`. Zero outside a cake match.
    pub fn cake_ticks(&self, id: u64) -> u32 {
        self.seats
            .get(&id)
            .and_then(|s| s.cake)
            .map_or(0, |c| c.held)
    }
    /// The cake as drawn, in a King of the Cake match.
    pub fn cake_view(&self) -> Option<CakeView> {
        let cake = self.cake_state()?;
        let tick = self.tick_no;
        let loose = cake.carrier == 0 && !cake.on_spawn;
        Some(CakeView {
            pos: cake.pos,
            carrier: (cake.carrier != 0).then_some(cake.carrier),
            on_spawn: cake.on_spawn,
            reset_in: if loose {
                (cake.dropped_at + self.cake_reset_ticks()).saturating_sub(tick)
            } else {
                0
            },
            immune: (loose && tick < cake.dropped_at + CAKE_IMMUNITY_TICKS)
                .then_some(cake.dropped_by),
            streak: if cake.carrier != 0 {
                tick.saturating_sub(cake.taken_at) + 1
            } else {
                0
            },
            held: self
                .seats
                .iter()
                .map(|(&id, s)| (id, s.cake.map_or(0, |c| c.held)))
                .collect(),
            changes: cake.changes,
            events: cake.events.iter().copied().collect(),
            target: self.cake_target_ticks(),
            reset_ticks: self.cake_reset_ticks(),
        })
    }
    /// Held ticks that win this cake match, for the riders seated now.
    pub fn cake_target_ticks(&self) -> u32 {
        cake_target_ticks(self.schema, self.seats.len())
    }
    fn cake_reset_ticks(&self) -> u32 {
        cake_reset_ticks(self.schema)
    }
    /// Whether rider `id` may take a loose cake now.
    pub(super) fn may_take_cake(&self, id: u64, r: &Rider) -> bool {
        let Some(cake) = self.cake_state() else {
            return false;
        };
        cake.carrier == 0
            && r.hp > 0
            && r.dead == 0
            && !self.shielded(r)
            && !(id == cake.dropped_by
                && !cake.on_spawn
                && self.tick_no < cake.dropped_at + CAKE_IMMUNITY_TICKS)
    }
    /// The carrier fires only the starter: force its selection before the
    /// trigger, keeping the movement flags on the input.
    pub(super) fn restrain_carrier(&mut self, id: u64, mut input: Input, edge: u8) -> (Input, u8) {
        if self.cake_carrier() != Some(id) {
            return (input, edge);
        }
        if let Some(seat) = self.seats.get_mut(&id) {
            seat.r.kit.selected = 0;
            seat.r.kit.charge = 0;
        }
        input.slot = (input.slot & (ANALOG_MOVEMENT | ARENA_MOVEMENT)) | 1;
        (input, edge & !CYCLE)
    }
    /// Bots look for the carrier on their own perception ticks, and a carrying
    /// bot plans its escape. Runs before the brains each tick.
    pub(super) fn perceive_cake(&mut self) {
        let Some(cake) = self.cake_state() else {
            return;
        };
        let tick = self.tick_no;
        let carrier = cake.carrier;
        let target = self.seats.get(&carrier).map(|s| (s.r.pos, s.r.vel));
        let replan = carrier != 0
            && tick >= cake.flee_until
            && self.seats.get(&carrier).is_some_and(|s| s.bot);
        let ids: Vec<u64> = self
            .seats
            .iter()
            .filter(|(_, s)| s.bot)
            .map(|(&id, _)| id)
            .collect();
        for id in ids {
            let (phase, interval) = self.perception(id);
            if !(tick + phase).is_multiple_of(interval) {
                continue;
            }
            let sighting = target
                .filter(|_| id != carrier)
                .map(|(pos, vel)| (pos, vel, tick));
            if let Some(seat_cake) = self.seats.get_mut(&id).and_then(|s| s.cake.as_mut()) {
                seat_cake.sighting = sighting;
            }
        }
        if replan {
            let (flee, interval) = self.plan_escape(carrier);
            if let Some(Some(cake)) = &mut self.cake {
                cake.flee = flee;
                cake.flee_until = tick + interval;
            }
        }
    }
    /// The open heading away from rivals that keeps the carrier's speed.
    fn plan_escape(&self, id: u64) -> (Vec3, u32) {
        let (_, interval) = self.perception(id);
        let Some(seat) = self.seats.get(&id) else {
            return (Vec3::ZERO, interval);
        };
        let r = seat.r;
        let map = self.rules.map;
        let mut away = Vec3::ZERO;
        for (&other, s) in &self.seats {
            if other == id || s.r.hp <= 0 || s.r.dead > 0 {
                continue;
            }
            let delta = horizontal_of(r.pos - s.r.pos);
            let distance = delta.length().max(1.);
            if distance < 70. {
                away += delta / distance * (1. - distance / 70.);
            }
        }
        let away = away.normalize_or_zero();
        let travel = horizontal_of(r.vel).normalize_or_zero();
        let centre = horizontal_of(-r.pos);
        let inward = centre.normalize_or_zero() * (centre.length() / 80.).min(1.);
        let origin = r.pos + Vec3::Y * 0.5;
        let mut best = (f32::MIN, Vec3::ZERO);
        for k in 0..16 {
            let angle = k as f32 * std::f32::consts::FRAC_PI_8;
            let dir = Vec3::new(libm::sinf(angle), 0., libm::cosf(angle));
            let open = map
                .trace(origin, dir * 24., RADIUS, 1.4)
                .map_or(1., |(t, _)| t);
            let score =
                1.2 * open + 1.1 * dir.dot(away) + 0.5 * dir.dot(travel) + 0.6 * dir.dot(inward);
            if score > best.0 {
                best = (score, r.pos + dir * (6. + 22. * open));
            }
        }
        (best.1, interval)
    }
    /// Drops, resets, pickups, scoring and the carrier's speed cap. Runs at
    /// the end of every tick, after movement, weapons and contacts.
    pub(super) fn advance_cake(&mut self) {
        let mut cake = match self.cake.take() {
            Some(Some(cake)) => cake,
            other => {
                self.cake = other;
                return;
            }
        };
        let tick = self.tick_no;
        let map = self.rules.map;
        if cake.carrier != 0 {
            let id = cake.carrier;
            let fallen = match self.seats.get(&id) {
                None => Some((cake.pos, 0)),
                Some(s)
                    if s.r.hp <= 0 || s.r.dead > 0 || (cake.mounted && s.r.kit.foot_ticks > 0) =>
                {
                    Some((s.r.pos, character(&s.r)))
                }
                Some(s) => {
                    cake.pos = s.r.pos;
                    cake.mounted = s.r.kit.foot_ticks == 0;
                    None
                }
            };
            if let Some((at, who)) = fallen {
                cake.carrier = 0;
                cake.dropped_by = id;
                cake.dropped_at = tick;
                match floor_below(map, at) {
                    Some(floor) => {
                        cake.pos = floor;
                        cake.note(tick, CakeEventKind::Drop, id, who);
                    }
                    None => {
                        cake.note(tick, CakeEventKind::Drop, id, who);
                        self.reset_cake(&mut cake, tick);
                    }
                }
            }
        }
        if cake.carrier == 0 && !cake.on_spawn && tick >= cake.dropped_at + self.cake_reset_ticks()
        {
            self.reset_cake(&mut cake, tick);
        }
        if cake.carrier == 0 {
            self.cake = Some(Some(cake));
            let taker = self
                .seats
                .iter()
                .filter(|(id, s)| self.may_take_cake(**id, &s.r))
                .filter_map(|(&id, s)| {
                    let pos = self.cake_state()?.pos;
                    let rise = s.r.pos.y - pos.y;
                    let reach = horizontal_of(s.r.pos - pos).length();
                    ((-1.2..=1.2).contains(&rise) && reach <= CAKE_TOUCH).then_some((reach, id))
                })
                .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
                .map(|(_, id)| id);
            cake = self
                .cake
                .take()
                .flatten()
                .expect("the cake was just stored");
            if let Some(id) = taker
                && let Some(s) = self.seats.get_mut(&id)
            {
                let kind = if cake.on_spawn {
                    CakeEventKind::Take
                } else if cake.dropped_by == id {
                    CakeEventKind::Recover
                } else {
                    CakeEventKind::Steal
                };
                if id != cake.last_carrier {
                    cake.changes += 1;
                }
                cake.carrier = id;
                cake.last_carrier = id;
                cake.mounted = s.r.kit.foot_ticks == 0;
                cake.on_spawn = false;
                cake.taken_at = tick;
                cake.flee_until = tick;
                cake.pos = s.r.pos;
                s.r.kit.selected = 0;
                s.r.kit.charge = 0;
                cake.note(tick, kind, id, character(&s.r));
            }
        }
        if cake.carrier != 0
            && let Some(s) = self.seats.get_mut(&cake.carrier)
        {
            s.r.kit.selected = 0;
            cap_speed(&mut s.r);
            if let Some(c) = &mut s.cake {
                c.held += 1;
            }
        }
        self.cake = Some(Some(cake));
    }
    fn reset_cake(&self, cake: &mut Cake, tick: u32) {
        cake.spawn = (cake.spawn + 1) % 3;
        cake.pos = Cake::spawn_point(self.rules.map, cake.spawn);
        cake.on_spawn = true;
        cake.carrier = 0;
        cake.dropped_by = 0;
        cake.note(tick, CakeEventKind::Reset, 0, 0);
    }
    /// The cake match result, if this tick ends it: the most held ticks,
    /// then frags, then the lower id. A draw on held ticks still names one.
    pub(super) fn cake_outcome(&self) -> Option<u64> {
        self.cake_state()?;
        let leader = self
            .seats
            .iter()
            .max_by_key(|(id, s)| {
                (
                    s.cake.map_or(0, |c| c.held),
                    s.r.score,
                    std::cmp::Reverse(**id),
                )
            })
            .map(|(&id, _)| id)?;
        let timed_out = self
            .started
            .is_some_and(|t| self.tick_no - t >= MATCH_TICKS);
        (timed_out || self.cake_ticks(leader) >= self.cake_target_ticks()).then_some(leader)
    }
}

pub(super) fn horizontal_of(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0., v.z)
}

/// Hold a carrier's horizontal speed to [`CAKE_SPEED_CAP`].
pub(super) fn cap_speed(r: &mut Rider) {
    let speed = r.speed();
    if speed > CAKE_SPEED_CAP {
        let scale = CAKE_SPEED_CAP / speed;
        r.vel.x *= scale;
        r.vel.z *= scale;
    }
}
