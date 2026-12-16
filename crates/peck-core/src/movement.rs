use crate::ArenaId;
use glam::Vec3;
use serde::{Deserialize, Serialize};
pub const HZ: u32 = 60;
pub const DT: f32 = 1. / HZ as f32;
pub const JUMP: u8 = 1;
pub const SLIDE: u8 = 2;
pub const FIRE: u8 = 4;
pub const EGG_JUMP: u8 = 8;
/// Input slot flag in v35. Equipment uses three low bits from v63.
pub const ANALOG_MOVEMENT: u8 = 128;
/// Camera-relative mounted drive in Breakaway from rules 62.
pub const ARENA_MOVEMENT: u8 = 64;
/// Set by the authority and by prediction, never trusted from a client: the
/// rider's head is down for a charged joust (v68).
pub const CHARGING_MOVEMENT: u8 = 32;
/// The top speed of a charging bird, a quarter past a gallop.
pub const CHARGE_TOP: f32 = 30.;
/// Extra forward pull while charging, m/s².
pub const CHARGE_PULL: f32 = 8.;
#[path = "arena_drive.rs"]
mod arena_drive;
pub const RADIUS: f32 = 0.48;
pub const HEIGHT: f32 = 2.1;
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize, PartialEq)]
pub struct Input {
    pub seq: u32,
    pub view: u32,
    pub forward: i8,
    pub side: i8,
    pub yaw: i16,
    pub pitch: i16,
    pub buttons: u8,
    pub slot: u8,
    pub livery: u64,
}
impl Input {
    pub fn equipment_slot(self) -> u8 {
        self.slot & !(ANALOG_MOVEMENT | ARENA_MOVEMENT | CHARGING_MOVEMENT)
    }
    pub fn analog_movement(self) -> bool {
        self.slot & ANALOG_MOVEMENT != 0
    }
    pub fn yaw_rad(self) -> f32 {
        self.yaw as f32 * std::f32::consts::PI / 32768.
    }
    pub fn direction(self) -> Vec3 {
        let a = self.yaw_rad();
        let b = self.pitch as f32 * std::f32::consts::FRAC_PI_2 / 32768.;
        Vec3::new(
            libm::sinf(a) * libm::cosf(b),
            libm::sinf(b),
            libm::cosf(a) * libm::cosf(b),
        )
    }
}
/// Laser and Zap power at a horizontal `speed`: nothing at a walk, full at 20 m/s.
pub fn laser_power_at(speed: f32) -> f32 {
    ((speed - 8.) / 12.).clamp(0., 1.)
}
/// Stance, wing state and on-foot recovery share one byte in a rival's snapshot.
#[derive(Debug, Clone, Copy, Default, Serialize, Deserialize)]
pub struct RideMotion(u8);
impl RideMotion {
    pub fn new(crouched: bool, grounded: bool, flapped: bool) -> Self {
        Self(u8::from(crouched) | (u8::from(grounded) << 1) | (u8::from(flapped) << 2))
    }
    pub fn crouched(self) -> bool {
        self.0 & 1 != 0
    }
    pub fn eye_height(self, mounted: bool) -> f32 {
        if self.crouched() {
            0.85
        } else if mounted {
            1.8
        } else {
            1.25
        }
    }
    pub fn grounded(self) -> bool {
        self.0 & 2 != 0
    }
    pub fn recovering_on_foot(self) -> bool {
        self.0 & 8 != 0
    }
    pub fn flapped(self) -> bool {
        self.0 & 4 != 0
    }
    /// Spawn protection, set only on riders sent to clients from v39.
    pub fn shielded(self) -> bool {
        self.0 & 16 != 0
    }
    pub fn with_shield(self) -> Self {
        Self(self.0 | 16)
    }
    /// Honked or whistled just now, set from v45.
    pub fn honking(self) -> bool {
        self.0 & 32 != 0
    }
    pub fn with_honk(self) -> Self {
        Self(self.0 | 32)
    }
    /// The beak is down for a joust, set from v48.
    pub fn couched(self) -> bool {
        self.0 & 64 != 0
    }
    pub fn with_couch(self) -> Self {
        Self(self.0 | 64)
    }
}
#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq)]
pub struct Rider {
    pub kit: crate::Loadout,
    pub livery: u64,
    pub pos: Vec3,
    pub vel: Vec3,
    pub yaw: i16,
    pub pitch: i16,
    pub prev: u8,
    pub grounded: bool,
    pub flapped: bool,
    pub slide: u8,
    pub crouched: bool,
    pub hp: i16,
    pub heat: f32,
    pub recharge: u8,
    pub overheat: u8,
    pub dead: u8,
    pub score: i16,
    pub shot: u32,
    pub confirmed_hit: u32,
    pub hurt_tick: u32,
    pub hurt_side: i8,
    pub hurt_bearing: i16,
    pub hit_by: crate::Weapon,
    pub attacker_rider: Option<u8>,
    pub spawn_tick: u32,
    pub spawn_yaw: i16,
    pub beam: Vec3,
    pub ack: u32,
}
impl Rider {
    pub fn motion(&self) -> RideMotion {
        let mut motion = RideMotion::new(self.crouched, self.grounded, self.flapped);
        if self.hp > 0 && self.kit.recovering_on_foot() {
            motion.0 |= 8;
        }
        motion
    }

    pub fn spawn_for(map: ArenaId, id: u64, life: u32) -> Self {
        let mut r = Self::grid_start(map, id, life);
        // Keep the intended eight-metre-per-second rolling start, even on a narrow shelf.
        let radius = 12.;
        let runway = |direction: Vec3| {
            map.trace(r.pos + Vec3::Y * 0.015, direction * radius, RADIUS, HEIGHT)
                .map_or(radius, |(t, _)| radius * t)
        };
        let original = r.vel.normalize();
        let mut best = runway(original);
        if best < radius {
            let angle = libm::atan2f(original.x, original.z);
            for step in [1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6, 7, -7, 8] {
                let heading = angle + step as f32 * std::f32::consts::FRAC_PI_8;
                let travel = Vec3::new(libm::sinf(heading), 0., libm::cosf(heading));
                let clear = runway(travel);
                if clear > best {
                    r.vel = travel * 8.;
                    r.yaw = (heading * 10430.378) as i32 as i16;
                    best = clear;
                    if best >= radius {
                        break;
                    }
                }
            }
        }
        r
    }
    /// Rules v59, under Breakaway: start down the longest straight. Of the
    /// sixteen compass headings, take the one with the longest clear run up
    /// to [`STRAIGHT`], keeping the current heading while it has nine tenths
    /// of that, at the usual eight-metre-per-second roll.
    pub(crate) fn straighten(&mut self, map: ArenaId) {
        let runway = |direction: Vec3| {
            map.trace(
                self.pos + Vec3::Y * 0.015,
                direction * STRAIGHT,
                RADIUS,
                HEIGHT,
            )
            .map_or(STRAIGHT, |(t, _)| STRAIGHT * t)
        };
        let current = libm::atan2f(self.vel.x, self.vel.z);
        let here = runway(Vec3::new(libm::sinf(current), 0., libm::cosf(current)));
        let mut best = (here, current);
        for step in 1..16 {
            let heading = current + step as f32 * std::f32::consts::FRAC_PI_8;
            let clear = runway(Vec3::new(libm::sinf(heading), 0., libm::cosf(heading)));
            if clear > best.0 {
                best = (clear, heading);
            }
        }
        if here >= best.0 * 0.9 {
            return;
        }
        let heading = best.1;
        self.vel = Vec3::new(libm::sinf(heading), 0., libm::cosf(heading)) * 8.;
        self.yaw = (heading * 10430.378) as i32 as i16;
    }
    /// The v43 opening heading: square to the line from the arena's centre and the
    /// same way round as everyone else, like The Coop's grid, turned in eighths
    /// until there's a 12 m runway, at the usual eight-metre-per-second roll.
    pub(crate) fn face_around(&mut self, map: ArenaId) {
        let radial = self.pos.with_y(0.);
        let Some(around) = Vec3::new(-radial.z, 0., radial.x).try_normalize() else {
            return;
        };
        let radius = 12.;
        let runway = |direction: Vec3| {
            map.trace(
                self.pos + Vec3::Y * 0.015,
                direction * radius,
                RADIUS,
                HEIGHT,
            )
            .map_or(radius, |(t, _)| radius * t)
        };
        let angle = libm::atan2f(around.x, around.z);
        let mut best = (runway(around), angle);
        if best.0 < radius {
            for step in [1, -1, 2, -2, 3, -3, 4, -4, 5, -5, 6, -6, 7, -7, 8] {
                let heading = angle + step as f32 * std::f32::consts::FRAC_PI_8;
                let clear = runway(Vec3::new(libm::sinf(heading), 0., libm::cosf(heading)));
                if clear > best.0 {
                    best = (clear, heading);
                    if clear >= radius {
                        break;
                    }
                }
            }
        }
        let heading = best.1;
        self.vel = Vec3::new(libm::sinf(heading), 0., libm::cosf(heading)) * 8.;
        self.yaw = (heading * 10430.378) as i32 as i16;
    }
    pub(crate) fn grid_start(map: ArenaId, id: u64, life: u32) -> Self {
        let mut r = Self::spawn(id, life);
        if let Some(spec) = map.spec() {
            // A data arena says which way each start faces.
            let turn = id.wrapping_sub(1).wrapping_add(life as u64) as usize;
            let start = &spec.starts[turn % spec.starts.len()];
            r.pos = start.at + Vec3::Y * 0.01;
            r.yaw = (start.yaw * 10430.378) as i32 as i16;
            r.vel = Vec3::new(libm::sinf(start.yaw), 0., libm::cosf(start.yaw)) * 8.;
            return r;
        }
        let locations = match map {
            ArenaId::RedGorge => [
                (-11., 0., -57.),
                (18., 0., 51.),
                (-43., 0., -29.),
                (32.7, 9., -17.),
                (-3., 0., -84.),
                (15., 0., 84.),
                (9., 0., -46.),
                (-16., 0., 37.),
                (41., 0., -56.),
                (-37., 0., 68.),
                (-28., 9., 23.),
                (-6., 0., 36.),
                (11., 0., -88.),
                (-45., 0., 42.),
                (38., 0., 72.),
                (-4., 0., -9.),
            ],
            ArenaId::Coop | ArenaId::CoopXl => {
                r.pos = map.scale_xz(r.pos);
                return r;
            }
            // The Gallery places its own rider and targets. A data arena
            // was placed above.
            ArenaId::Gallery
            | ArenaId::GorgeRun
            | ArenaId::Narrows
            | ArenaId::Clover
            | ArenaId::Serpent
            | ArenaId::Quarry
            | ArenaId::Polder
            | ArenaId::Cinder
            | ArenaId::CoopOval
            | ArenaId::Glacier
            | ArenaId::Flyover
            | ArenaId::Mesa => return r,
            ArenaId::Thornwatch => [
                (-12., 0., -51.),
                (9., 0., 48.),
                (-37., 0., -22.),
                (25., 5.9, 16.),
                (-1., 0., -86.),
                (17., 0., 80.),
                (23., 0., -53.),
                (-12., 0., 33.),
                (50., 0., -54.),
                (-29., 0., 75.),
                (-25., 5.9, 0.),
                (-7., 0., 22.),
                (22., 0., -84.),
                (-55., 0., 46.),
                (33., 0., 78.),
                (-12., 0., -8.),
            ],
        };
        let (x, y, z) =
            locations[(id.wrapping_sub(1).wrapping_add(life as u64) as usize) % locations.len()];
        r.pos = Vec3::new(x, y + 0.01, z);
        let facing = (Vec3::ZERO - r.pos.with_y(0.)).normalize();
        r.yaw = (libm::atan2f(facing.x, facing.z) * 10430.378) as i16;
        r.vel = facing * 8.;
        r
    }
    pub fn spawn(id: u64, life: u32) -> Self {
        let spots = [
            (-3., -39.),
            (3., 39.),
            (-18., 12.),
            (18., -12.),
            (-44., -51.),
            (41., 55.),
            (-12., 75.),
            (14., -77.),
            (39., 42.),
            (-39., -42.),
            (33., -65.),
            (-33., 65.),
            (22., 76.),
            (-22., -76.),
            (3., 82.),
            (-3., -82.),
        ];
        let (x, z) = spots[(id.wrapping_sub(1).wrapping_add(life as u64) as usize) % spots.len()];
        let dir = if z < 0. { 1. } else { -1. };
        Self {
            kit: Default::default(),
            livery: 0,
            pos: Vec3::new(x, 0.004, z),
            vel: Vec3::Z * (8. * dir),
            yaw: if dir > 0. { 0 } else { i16::MIN },
            pitch: 0,
            prev: 0,
            grounded: true,
            flapped: false,
            slide: 0,
            crouched: false,
            hp: 100,
            heat: 0.,
            recharge: 0,
            overheat: 0,
            dead: 0,
            score: 0,
            shot: 0,
            confirmed_hit: 0,
            hurt_tick: 0,
            hurt_side: 1,
            hurt_bearing: 0,
            hit_by: crate::Weapon::Laser,
            attacker_rider: None,
            spawn_tick: 0,
            spawn_yaw: 0,
            beam: Vec3::ZERO,
            ack: 0,
        }
    }
    /// Commands aimed in a previous life can still be in flight when the new bird arrives.
    pub fn spawn_input(&self, mut input: Input) -> Input {
        if input.view < self.spawn_tick {
            input.yaw = self.spawn_yaw;
            input.pitch = 0;
            input.buttons &= !(FIRE | crate::MELEE);
        }
        input
    }
    pub fn speed(&self) -> f32 {
        libm::sqrtf(self.vel.x * self.vel.x + self.vel.z * self.vel.z)
    }
    pub fn laser_power(&self) -> f32 {
        laser_power_at(self.speed())
    }
    pub fn laser_damage(&self) -> i16 {
        libm::roundf(25. + 10. * self.laser_power()) as i16
    }
    pub fn belly_sliding(&self) -> bool {
        self.hp > 0 && self.kit.foot_ticks == 0 && self.grounded && self.crouched && self.slide > 0
    }
    pub fn eye(&self) -> Vec3 {
        self.pos + Vec3::Y * self.motion().eye_height(self.kit.foot_ticks == 0)
    }
}
pub const GALLOP_SPEED: f32 = 24.;
pub const MAX_RIDE_SPEED: f32 = 42.;
/// How fast a mounted rider is going, as rivals read it from the bird's
/// eyes, beam and sound (v47).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum SpeedBand {
    /// Below a trot: no glow, and no metres under Furthest run.
    Walk,
    /// Eyes amber.
    Trot,
    /// Eyes bright: holding forward on open ground gets here.
    Gallop,
    /// Eyes white, with a rising whine: only movement technique gets here.
    Redline,
}
impl SpeedBand {
    pub const TROT: f32 = 10.;
    pub const GALLOP: f32 = 20.;
    pub const REDLINE: f32 = 30.;
    pub fn of(speed: f32) -> Self {
        if speed >= Self::REDLINE {
            Self::Redline
        } else if speed >= Self::GALLOP {
            Self::Gallop
        } else if speed >= Self::TROT {
            Self::Trot
        } else {
            Self::Walk
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Walk => "WALK",
            Self::Trot => "TROT",
            Self::Gallop => "GALLOP",
            Self::Redline => "REDLINE",
        }
    }
}
/// From v47 under Nobody dies, how much harder a rider riding at `speed`
/// hits: 0.8 at a walk, 1 at the gallop line, 1.2 at the redline and 1.4
/// flat out, rising evenly between.
pub fn hit_scale(speed: f32) -> f32 {
    let points = [
        (SpeedBand::TROT, 0.8),
        (SpeedBand::GALLOP, 1.),
        (SpeedBand::REDLINE, 1.2),
        (MAX_RIDE_SPEED, 1.4),
    ];
    if speed <= points[0].0 {
        return points[0].1;
    }
    for pair in points.windows(2) {
        let ((a, x), (b, y)) = (pair[0], pair[1]);
        if speed <= b {
            return x + (y - x) * (speed - a) / (b - a);
        }
    }
    points[3].1
}
fn accelerate(v: &mut Vec3, wish: Vec3, target: f32, accel: f32, factor: f32) {
    let add = (target - v.dot(wish)).clamp(0., accel * DT * factor);
    *v += wish * add;
}
pub fn move_tick(r: &mut Rider, i: Input, practice: bool) {
    move_on(ArenaId::Coop, r, i, practice)
}
pub fn move_on(map: ArenaId, r: &mut Rider, i: Input, practice: bool) {
    move_with_rules(map, r, i, practice, crate::VERSION);
}

/// How fast a rider with the beak down can swing their line of travel
/// (v50): about 115 degrees a second.
pub const COUCHED_TURN: f32 = 2.;

/// The same for a charging rider (v68), who can barely steer at all.
pub const CHARGED_TURN: f32 = 0.7;

/// The most a charging rider can turn into a steep banking (v69).
pub const BANKED_CHARGE_TURN: f32 = 2.2;

/// How far below a charging bird a banking still steers it. Diving into the
/// corner it drops off the slope faster than it falls, and skims.
const BANK_GRIP: f32 = 1.;

/// How fast a charging rider can swing their line towards `side` (+1 is
/// left, -1 right), in radians a second. On the flat they barely steer; from
/// v69 a banking lets them carve hard into its corner, but not out of it.
pub fn charge_turn(map: ArenaId, r: &Rider, side: f32, schema: u8) -> f32 {
    let line = r.vel.with_y(0.).normalize_or_zero();
    if schema < crate::BEAM_VERSION || line == Vec3::ZERO {
        return CHARGED_TURN;
    }
    let Some((_, n)) = map.trace(
        r.pos + Vec3::Y * 0.05,
        Vec3::NEG_Y * BANK_GRIP,
        RADIUS,
        HEIGHT,
    ) else {
        return CHARGED_TURN;
    };
    let toward = Vec3::new(line.z, 0., -line.x) * side;
    if toward.dot(n) <= 0. {
        return CHARGED_TURN;
    }
    let bank = (arena_drive::banked(n, line) * 1.6).min(1.);
    CHARGED_TURN + (BANKED_CHARGE_TURN - CHARGED_TURN) * bank
}

/// The joust's cost (v50): with the beak down, the bird's line of travel
/// swings no faster than [`COUCHED_TURN`], or [`charge_turn`] when
/// `charging`. The view turns freely.
pub fn couched_carve(map: ArenaId, r: &mut Rider, before: Vec3, charging: bool, schema: u8) {
    let (old, new) = (before.with_y(0.), r.vel.with_y(0.));
    if old.length_squared() < 4. || new.length_squared() < 4. {
        return;
    }
    let angle = old.angle_between(new);
    let side = if old.x * new.z - old.z * new.x > 0. {
        -1.
    } else {
        1.
    };
    let limit = if charging {
        charge_turn(map, r, side, schema)
    } else {
        COUCHED_TURN
    } * DT;
    if angle <= limit {
        return;
    }
    let turned = glam::Quat::from_rotation_y(side * limit) * old.normalize();
    let swung = turned * new.length();
    r.vel.x = swung.x;
    r.vel.z = swung.z;
}

/// Returns whether the rider jumped from a supporting surface this tick.
pub(crate) fn move_with_rules(
    map: ArenaId,
    r: &mut Rider,
    i: Input,
    practice: bool,
    schema: u8,
) -> bool {
    move_capped(map, r, i, practice, schema, None)
}

/// [`move_with_rules`] with an optional lower horizontal speed `cap`, held
/// both while the rider moves and after contact (the cake carrier, v40).
pub(crate) fn move_capped(
    map: ArenaId,
    r: &mut Rider,
    i: Input,
    practice: bool,
    schema: u8,
    cap: Option<f32>,
) -> bool {
    move_drafting(map, r, i, practice, schema, cap, false, false, false, false)
}

/// Rules v58 under Breakaway, holding forward: speed above the drive fades
/// at this rate a second (about half of it in a second), not at the ground
/// drag's 6.8, so a bird that reached the redline in a wake holds it for a
/// moment after leaving it.
pub const CARRY_FADE: f32 = 0.8;

/// The slipstream (rules v58, under Breakaway): running straight at a
/// rival who is running away, close behind them, lifts the bird's top speed
/// from a gallop to [`SLIPSTREAM_TOP`], past the redline, and pulls it there
/// harder. Out of the wake the bird drops back to a gallop within a second.
pub const SLIPSTREAM_TOP: f32 = 34.;
/// How far behind a rival their wake reaches.
pub const SLIPSTREAM_BEHIND: f32 = 45.;
/// The rider's line must point at the rival within this cosine (about 30
/// degrees), and the rival must be running away within [`WAKE_AWAY`]
/// (about 60 degrees): a chase, curving or straight.
pub const WAKE_AT: f32 = 0.7;
pub const WAKE_AWAY: f32 = 0.3;
/// Extra forward pull in the wake, m/s².
pub const SLIPSTREAM_PULL: f32 = 28.;
/// The least speed, for the rider and for the rival ahead, that makes or
/// rides a wake: a trot.
pub const SLIPSTREAM_FROM: f32 = SpeedBand::TROT;

/// A rival's wake: where they are, their line of travel and their speed.
#[derive(Debug, Clone, Copy)]
pub struct Wake {
    pub pos: Vec3,
    pub dir: Vec3,
    pub speed: f32,
}
impl Wake {
    /// A rival's wake as a snapshot carries it, so the authority and a
    /// client predicting its own bird see the same wake.
    pub fn of(remote: &crate::Remote) -> Option<Self> {
        if !remote.mounted || f32::from(remote.speed) / 7. < SLIPSTREAM_FROM {
            return None;
        }
        let (dir, speed) = remote.travel()?;
        Some(Self {
            pos: remote.position(),
            dir,
            speed,
        })
    }
}

/// Whether `r` rides in one of `wakes`: mounted, running at a trot or
/// faster straight at a rival within [`SLIPSTREAM_BEHIND`] who is running
/// away from them.
pub fn in_slipstream(r: &Rider, wakes: impl IntoIterator<Item = Wake>) -> bool {
    if r.kit.foot_ticks > 0 || r.hp <= 0 || r.dead > 0 {
        return false;
    }
    let speed = r.speed();
    if speed < SLIPSTREAM_FROM {
        return false;
    }
    let line = r.vel.with_y(0.) / speed;
    wakes.into_iter().any(|w| {
        let off = (w.pos - r.pos).with_y(0.);
        let distance = off.length();
        if !(1.5..SLIPSTREAM_BEHIND).contains(&distance) || (w.pos.y - r.pos.y).abs() > 3. {
            return false;
        }
        let toward = off / distance;
        line.dot(toward) > WAKE_AT && w.dir.dot(toward) > WAKE_AWAY
    })
}

/// [`move_capped`], with the bird in a slipstream when `drafting`, and
/// carrying speed above the drive when `carry`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn move_drafting(
    map: ArenaId,
    r: &mut Rider,
    i: Input,
    practice: bool,
    schema: u8,
    cap: Option<f32>,
    drafting: bool,
    carry: bool,
    glance: bool,
    fps: bool,
) -> bool {
    let hold = |r: &mut Rider| {
        if let Some(cap) = cap {
            let speed = r.speed();
            if speed > cap {
                r.vel.x *= cap / speed;
                r.vel.z *= cap / speed;
            }
        }
    };
    let modern = schema >= 14;
    let bevel = schema >= crate::HULL_BEVEL_VERSION;
    let limit_speed = if modern { MAX_RIDE_SPEED } else { 30. };
    let taper_range = if modern {
        MAX_RIDE_SPEED - GALLOP_SPEED
    } else {
        10.
    };
    let taper = |speed: f32| ((limit_speed - speed) / taper_range).clamp(0., 1.);
    let start = r.pos;
    // Rules v60: a glance from a trot keeps a trot, and on The Coop the
    // outer lip turns a mounted bird back along the bank.
    let arena = glance && schema >= crate::ARENA_VERSION;
    let a = i.yaw_rad();
    let (s, c) = (libm::sinf(a), libm::cosf(a));
    let forward = Vec3::new(s, 0., c);
    let right = Vec3::new(c, 0., -s);
    let wish = forward * i.forward as f32 + right * i.side as f32;
    let magnitude = libm::sqrtf(wish.length_squared());
    let wish = if magnitude > 0. {
        wish / magnitude
    } else {
        wish
    };
    let throttle = if schema >= 35 && i.analog_movement() {
        (magnitude / 127.).min(1.)
    } else {
        1.
    };
    let pushing = if fps { magnitude > 0. } else { i.forward > 0 };
    let turn = i.yaw.wrapping_sub(r.yaw);
    let edge = i.buttons & !r.prev;
    let speed = r.speed();
    r.yaw = i.yaw;
    r.pitch = i.pitch;
    r.ack = i.seq;
    r.livery = crate::Appearance::unpack(i.livery).pack();
    if edge & SLIDE != 0 && r.grounded && speed > 2. {
        r.slide = 60;
    }
    r.slide = if i.buttons & SLIDE == 0 {
        0
    } else {
        r.slide.saturating_sub(1)
    };
    r.crouched = i.buttons & SLIDE != 0
        || (r.crouched
            && map
                .sweep(bevel, r.pos, Vec3::Y * (HEIGHT - 1.1), RADIUS, 1.1)
                .is_some());
    let height = if r.crouched {
        1.1
    } else if r.kit.foot_ticks > 0 {
        1.5
    } else {
        HEIGHT
    };
    let support = map
        .sweep(bevel, r.pos, Vec3::NEG_Y * 0.035, RADIUS, height)
        .map(|(_, n)| n);
    r.grounded = support.is_some_and(|n| n.y > 0.68) && r.vel.y <= 0.5;
    // What the ground is made of (v69, arenas built from data).
    let surface = if support.is_some() {
        crate::Surface::under(map, r.pos, schema)
    } else {
        crate::Surface::Firm
    };
    let mut jumped = false;
    // A jump can carry the feet across a spring edge before the end-of-tick contact test.
    let spring_takeoff =
        (schema >= 23 && crate::coop_return::has_oval(map) && r.grounded && i.buttons & JUMP != 0)
            .then_some(r.pos);
    if r.kit.foot_ticks > 0 {
        r.slide = 0;
        if r.grounded {
            r.vel.x *= 0.82;
            r.vel.z *= 0.82;
            if edge & JUMP != 0 {
                jumped = true;
                r.vel.y = 5.4;
                r.grounded = false;
            }
        }
        accelerate(
            &mut r.vel,
            wish,
            5. * throttle,
            if r.grounded { 75. } else { 8. },
            1.,
        );
        let afoot = 5. * surface.feel(0.).foot;
        if r.grounded && r.speed() > afoot {
            let scale = afoot / r.speed();
            r.vel.x *= scale;
            r.vel.z *= scale;
        }
    } else if fps {
        if r.grounded {
            r.flapped = false;
            if i.buttons & JUMP != 0 {
                jumped = true;
                r.vel.y = 8.4;
                r.grounded = false;
            } else {
                r.vel.y = r.vel.y.min(0.);
            }
        } else if edge & JUMP != 0 && !r.flapped {
            r.vel.y = r.vel.y.max(0.) + 5.3;
            r.flapped = true;
        }
        if !jumped {
            let direction = if r.grounded && !practice {
                arena_drive::along_wall(map, r, wish, height)
            } else {
                wish
            };
            let charging = i.slot & CHARGING_MOVEMENT != 0;
            // Into a banking a charging rider carves harder than a run (v69).
            let carve = if charging && schema >= crate::BEAM_VERSION {
                let cross = r.vel.z * direction.x - r.vel.x * direction.z;
                // Skimming just off the banking still counts as riding it.
                let turn = charge_turn(map, r, cross.signum(), schema);
                if turn > CHARGED_TURN { turn } else { 0. }
            } else {
                0.
            };
            arena_drive::drive_on(
                r,
                direction,
                throttle,
                drafting,
                charging,
                support,
                practice,
                map.spec().is_some(),
                carve,
                surface,
            );
        }
    } else if r.grounded {
        r.flapped = false;
        if i.buttons & JUMP != 0 {
            jumped = true;
            r.vel.y = 8.4;
            if i.side != 0 && turn.signum() == (i.side as i16).signum() {
                r.vel += wish * (1.15 * taper(speed) * throttle);
            }
            r.grounded = false;
        } else {
            // Keep braking and sideways grip strong. Forward thrust builds over several footfalls.
            // Side steps and reversing stay controlled. A forward run has room to open up.
            let drafting = drafting && modern && i.forward > 0;
            let charging = i.slot & CHARGING_MOVEMENT != 0 && i.forward > 0;
            // An arena built for speed: its bankings and descents (v68).
            let ground = support.filter(|_| map.spec().is_some() && i.forward > 0);
            let bank = ground.map_or(0., |n| arena_drive::banked(n, wish));
            let fall = ground.map_or(0., |n| arena_drive::descent(n, wish));
            // The ground underfoot (v69): its pace, as the arena controls
            // feel it, so mud bogs a bot's gallop down too. Grip and the
            // pull away are left as they were: a bot's search pattern, all
            // short swings of the head, never gets going in mud on them.
            let feel = {
                let line = r.vel.with_y(0.);
                let angle = if line.length_squared() > 1. && wish != Vec3::ZERO {
                    libm::atan2f(line.cross(wish).y, line.dot(wish))
                } else {
                    0.
                };
                surface.feel(angle)
            };
            let base = if drafting {
                SLIPSTREAM_TOP
            } else if charging {
                CHARGE_TOP
            } else if modern && i.forward > 0 {
                GALLOP_SPEED
            } else {
                8.
            };
            // The ground's change to the top speed is a gallop's: a walk
            // in mud loses its share of it, not all of it.
            let ground_top = feel.top * (base / GALLOP_SPEED).min(1.);
            let drive = (base + arena_drive::BANK_GAIN * bank + ground_top)
                .clamp(0., MAX_RIDE_SPEED - 2.)
                * throttle;
            let drag = if r.slide > 0 { 0.26 } else { 6.8 };
            let current = r.vel.dot(wish);
            let along = if carry && current > drive && r.slide == 0 {
                // The excess over the drive fades at CARRY_FADE, not at the
                // drag: solve for the share the drag step gives back.
                let fade = CARRY_FADE * feel.fade * (1. - fall / 2.).max(0.);
                let excess = (current - drive) * (1. - fade * DT) + fall * DT;
                (drive + excess - current * (1. - drag * DT)) / (drag * DT)
            } else {
                current.clamp(0., drive)
            };
            r.vel.x *= 1. - drag * DT;
            r.vel.z *= 1. - drag * DT;
            if r.slide == 0 && wish != Vec3::ZERO {
                r.vel += wish * along * drag * DT;
                // Drive into a walkable incline against the projected gravity.
                let grade = support.map_or(0., |n| (-wish.dot(n) / n.y.max(0.68)).clamp(0., 1.));
                let thrust = if drafting {
                    4.5 + SLIPSTREAM_PULL
                } else if charging {
                    4.5 + CHARGE_PULL
                } else if modern && i.forward > 0 {
                    4.5
                } else {
                    10.
                };
                let thrust = thrust + arena_drive::BANK_PULL * bank;
                accelerate(&mut r.vel, wish, drive, thrust + 35. * grade, 1.);
                if current <= drive {
                    r.vel += wish * (fall * DT);
                }
            }
            r.vel.y = r.vel.y.min(0.);
        }
    } else if edge & JUMP != 0 && !r.flapped {
        r.vel.y = r.vel.y.max(0.) + 5.3;
        r.flapped = true;
    }
    if !fps && !r.grounded && r.kit.foot_ticks == 0 {
        let matching = i.side != 0 && turn.signum() == (i.side as i16).signum();
        accelerate(
            &mut r.vel,
            wish,
            (if matching {
                13.
            } else if i.side == 0 {
                8.
            } else {
                3.
            }) * throttle,
            if matching { 36. } else { 12. },
            taper(speed),
        );
    }
    if practice && edge & EGG_JUMP != 0 && r.hp > 20 && support.is_some() {
        r.vel.y = 13.;
        r.vel += forward * (4. * taper(speed));
        r.hp -= 20;
        r.grounded = false;
    }
    // Speed holds a mounted rider up on a banking (v68, arenas built for it).
    if let Some(n) = support.filter(|_| map.spec().is_some())
        && r.grounded
        && r.kit.foot_ticks == 0
        && r.speed() > 10.
    {
        let pace = r.speed();
        let grip = arena_drive::banked(n, r.vel.with_y(0.) / pace) * ((pace - 10.) / 10.).min(1.);
        let slope = libm::sqrtf((1. - n.y * n.y).max(0.));
        r.vel += (Vec3::Y - n * n.y).normalize_or_zero() * (23. * DT * slope * grip);
    }
    r.vel.y -= 23. * DT;
    hold(r);
    let speed_before_contact = r.speed();
    let mut struck = None;
    let mut remaining = DT;
    for _ in 0..4 {
        let delta = r.vel * remaining;
        if let Some((t, n)) = map.sweep(bevel, r.pos, delta, RADIUS, height) {
            // Adjacent convex pieces meet at an edge. A rounded foot can clear a
            // low lip at walking height, including the top of an access ramp.
            if n.y.abs() < 0.05
                && support.is_some_and(|ground| ground.y > 0.68)
                && i.buttons & JUMP == 0
                && let Some(landing) = step_up(map, bevel, r.pos, delta, height)
            {
                r.pos = landing;
                r.vel.y = 0.;
                r.grounded = true;
                break;
            }
            r.pos += delta * t + n * 0.001;
            let before = r.vel;
            r.vel -= n * r.vel.dot(n).min(0.);
            if glance && r.kit.foot_ticks == 0 && n.y < 0.68 && n.y > -0.5 {
                glance_off(
                    r,
                    before,
                    n,
                    wish,
                    pushing,
                    struck,
                    arena.then_some(speed_before_contact),
                );
                struck = Some(n);
            }
            if n.y > 0.68 {
                r.grounded = true;
                r.flapped = false;
            }
            remaining *= 1. - t;
        } else {
            r.pos += delta;
            break;
        }
    }
    let unseparated = r.vel;
    map.separate_with(bevel, &mut r.pos, &mut r.vel, RADIUS, height);
    if glance && r.kit.foot_ticks == 0 {
        // A wall met by pushing out of it rather than by the sweep.
        let lost = (unseparated - r.vel).with_y(0.);
        if lost.length_squared() > 0.25 {
            let n = -lost.normalize();
            glance_off(
                r,
                unseparated,
                n,
                wish,
                pushing,
                struck,
                arena.then_some(speed_before_contact),
            );
        }
    }
    if arena && crate::coop_return::has_oval(map) && r.kit.foot_ticks == 0 {
        hold_to_oval(
            map,
            bevel,
            r,
            start,
            wish,
            pushing,
            height,
            speed_before_contact,
        );
    }
    let horizontal = r.speed();
    let limit = if horizontal > speed_before_contact {
        speed_before_contact + (horizontal - speed_before_contact) * taper(speed_before_contact)
    } else {
        horizontal
    }
    .min(limit_speed);
    if horizontal > limit {
        r.vel.x *= limit / horizontal;
        r.vel.z *= limit / horizontal;
    }
    if schema >= 17 && crate::coop_return::has_oval(map) {
        let along_oval = arena && r.kit.foot_ticks == 0;
        crate::coop_return::move_rider(map, r, spring_takeoff, schema, along_oval);
    }
    hold(r);
    r.prev = i.buttons;
    jumped
}

/// Rules v59: how far ahead a Breakaway start looks for its straight.
pub const STRAIGHT: f32 = 48.;

/// Rules v59: a mounted match bird that meets a wall keeps at least this
/// share of its speed, turned along the wall.
pub const GLANCE_KEEP: f32 = 0.4;
/// ... and never less than this while it was running at least as fast, or
/// is driven into the wall: enough to hold its own line (see [`STEER_FROM`]).
pub const GLANCE_FLOOR: f32 = 4.;

/// Rules v59: turn a wall contact into a glance. `before` is the velocity
/// that met the wall with normal `n`; the usual slide has already taken
/// away the part into the wall. A head-on hit used to stop the bird dead,
/// and a stopped bird can't fire under Breakaway: it now runs on along the
/// wall, towards the side it was already sliding, else where it was driven.
/// In a corner, where `struck` is the wall met earlier this tick, it runs
/// out away from that wall rather than back into it.
/// From v60 (`trot`, the speed the bird had this tick before any contact)
/// the glance keeps up to a trot ([`SpeedBand::TROT`]) of the speed it met
/// the wall with, so a rider who was firing still can, but never more than
/// it had: sliding down a steep face must not turn the fall into speed.
fn glance_off(
    r: &mut Rider,
    before: Vec3,
    n: Vec3,
    wish: Vec3,
    driving: bool,
    struck: Option<Vec3>,
    trot: Option<f32>,
) {
    let Some(wall) = Vec3::new(n.x, 0., n.z).try_normalize() else {
        return;
    };
    let incoming = Vec3::new(before.x, 0., before.z).length();
    let pushing = driving && wish.dot(wall) < -0.5;
    // A sloping face (the infield mound) keeps the v59 floor: a bird on it is
    // pulled along by its fall, not stopped.
    let floor = if trot.is_some() && n.y.abs() < 0.3 {
        SpeedBand::TROT
    } else {
        GLANCE_FLOOR
    };
    let mut keep = (incoming * GLANCE_KEEP).max(incoming.min(floor));
    if let Some(was) = trot {
        keep = keep.min(was);
    }
    if pushing {
        keep = keep.max(GLANCE_FLOOR);
    }
    let along = Vec3::new(r.vel.x, 0., r.vel.z);
    if keep < 1. || along.length() >= keep {
        return;
    }
    let mut tangent = Vec3::new(-wall.z, 0., wall.x);
    let away = struck.map_or(0., |first| tangent.dot(first));
    let side = if away.abs() > 0.2 {
        away
    } else if along.length_squared() > 0.0001 {
        along.dot(tangent)
    } else {
        wish.dot(tangent)
    };
    if side < 0. {
        tangent = -tangent;
    }
    r.vel.x = tangent.x * keep;
    r.vel.z = tangent.z * keep;
}

/// Rules v60: a mounted bird that would cross The Coop's outer lip this tick,
/// from `start` inside it, is put back on the lip and glances along it like
/// any wall. The service lane stays for riders on foot and for the springs
/// that throw a mounted bird back in.
#[allow(clippy::too_many_arguments)]
fn hold_to_oval(
    map: ArenaId,
    bevel: bool,
    r: &mut Rider,
    start: Vec3,
    wish: Vec3,
    driving: bool,
    height: f32,
    speed: f32,
) {
    use crate::coop_return::{LIP, local, radial};
    let was = radial(local(map, start));
    let now = radial(local(map, r.pos));
    if r.pos.y > 12. || was.length_squared() > LIP * LIP || now.length_squared() <= LIP * LIP {
        return;
    }
    let out = now.normalize();
    r.pos -= map.scale_xz(out * (now.length() - (LIP - 0.01)));
    // The normal of the stretched bend transforms by the inverse scale.
    let n = if map == ArenaId::CoopXl {
        -local(map, out).normalize()
    } else {
        -out
    };
    let before = r.vel;
    r.vel -= n * r.vel.dot(n).min(0.);
    glance_off(r, before, n, wish, driving, None, Some(speed));
    // Pinned between the lip and something on the bank (the glance keeps
    // its speed but the bird hasn't moved): turn it in, down the bank,
    // instead of running on the spot.
    let flat = r.vel.with_y(0.);
    let moved = (r.pos - start).with_y(0.).length();
    if driving && flat.length() > 1. && moved < flat.length() * crate::DT * 0.25 {
        // Something on the bank blocks the way along the lip too, so the
        // only clear way is in.
        let turned = n * flat.length();
        r.vel.x = turned.x;
        r.vel.z = turned.z;
    }
    // Back on the bank, which falls away inward: keep a bird that was
    // running on it on the ground, so it can still drive along the lip.
    let lift = Vec3::Y * 0.6;
    if r.vel.y <= 0.5
        && let Some((t, ground)) = map.sweep(bevel, r.pos + lift, -lift * 2., RADIUS, height)
        && ground.y > 0.68
    {
        r.pos.y += 0.6 - 1.2 * t + 0.001;
        r.vel.y = r.vel.y.min(0.);
        r.grounded = true;
    }
}

fn step_up(map: ArenaId, bevel: bool, origin: Vec3, delta: Vec3, height: f32) -> Option<Vec3> {
    const STEP: f32 = 0.34;
    let lift = Vec3::Y * STEP;
    let across = Vec3::new(delta.x, 0., delta.z);
    if across.length_squared() < 0.00000001
        || map.sweep(bevel, origin, lift, RADIUS, height).is_some()
        || map
            .sweep(bevel, origin + lift, across, RADIUS, height)
            .is_some()
    {
        return None;
    }
    let high = origin + lift + across;
    let (t, n) = map.sweep(bevel, high, -lift * 1.1, RADIUS, height)?;
    let landed = high - lift * (1.1 * t) + n * 0.001;
    (n.y > 0.68 && landed.y > origin.y + 0.002).then_some(landed)
}

/// Breakaway (v52): below this speed the bird runs where the rider looks,
/// as it always has; above it, it holds its own line and is steered.
pub const STEER_FROM: f32 = 2.5;
/// From rules v53, Breakaway coasting eases off and needs a trot.
pub const COAST_VERSION: u8 = 53;
/// The slowest speed a Breakaway bird coasts at with no forward input.
pub const COAST_FROM: f32 = 10.;
/// How far short of the speed a coasting drive falls.
const COAST_SHORT: f32 = 0.035;

/// How fast a Breakaway bird can swing its line, in radians a second: about
/// 180 degrees at a walk, 90 at 20 m/s and 50 from 30 m/s.
pub fn breakaway_turn_rate(speed: f32) -> f32 {
    let points = [
        (8., std::f32::consts::PI),
        (20., std::f32::consts::FRAC_PI_2),
        (30., 0.87),
    ];
    if speed <= points[0].0 {
        return points[0].1;
    }
    for pair in points.windows(2) {
        let ((a, x), (b, y)) = (pair[0], pair[1]);
        if speed <= b {
            return x + (y - x) * (speed - a) / (b - a);
        }
    }
    points[2].1
}

fn heading_of(v: Vec3) -> f32 {
    libm::atan2f(v.x, v.z)
}

fn wrap_angle(a: f32) -> f32 {
    let tau = std::f32::consts::TAU;
    let a = a % tau;
    if a > std::f32::consts::PI {
        a - tau
    } else if a < -std::f32::consts::PI {
        a + tau
    } else {
        a
    }
}

/// How far, in radians, a Breakaway bird's line turns this tick for the
/// side input in `i`: zero when it is too slow to steer, on foot or down.
/// The client turns its camera by the same amount, so the view follows
/// the bird the way a driver's view follows the car.
pub fn breakaway_steer(r: &Rider, i: Input) -> f32 {
    let speed = r.speed();
    if r.kit.foot_ticks > 0 || r.hp <= 0 || speed < STEER_FROM {
        return 0.;
    }
    let side = if i.analog_movement() {
        (f32::from(i.side) / 127.).clamp(-1., 1.)
    } else {
        f32::from(i.side.signum())
    };
    let air = if r.grounded { 1. } else { 0.6 };
    side * breakaway_turn_rate(speed) * DT * air
}

/// Breakaway steering: turn the bird's line by the side input, at the rate
/// its speed allows, without losing speed, and return the input the usual
/// riding rules should see: straight along the new line. Forward drives,
/// back brakes and neither coasts. The aim in `i` is untouched by the
/// caller, who restores it after the move.
pub fn breakaway_input(r: &mut Rider, mut i: Input, schema: u8) -> Input {
    if schema >= crate::ARENA_CONTROL_VERSION && i.slot & ARENA_MOVEMENT != 0 {
        return i;
    }
    if r.kit.foot_ticks > 0 || r.hp <= 0 {
        return i;
    }
    let speed = r.speed();
    if speed < STEER_FROM {
        return i;
    }
    let turn = breakaway_steer(r, i);
    let heading = heading_of(r.vel) + turn;
    let (s, c) = (libm::sinf(turn), libm::cosf(turn));
    let (x, z) = (r.vel.x, r.vel.z);
    r.vel.x = x * c + z * s;
    r.vel.z = z * c - x * s;
    i.yaw = (heading * 10430.378) as i32 as i16;
    i.side = 0;
    if i.forward == 0 && schema >= COAST_VERSION {
        // Coast from a trot: ground drag only takes the gap between the
        // speed and the drive, so a drive a few percent short eases the
        // bird off evenly, about a fifth of its speed a second, until it
        // drops below a trot and stops as usual. Slower, it just stops: a
        // grid start or a nudge never sets a bird rolling.
        if speed >= COAST_FROM {
            let keep = (speed.min(GALLOP_SPEED) * (1. - COAST_SHORT) / GALLOP_SPEED * 127.).floor();
            i.forward = keep.clamp(1., 127.) as i8;
            i.slot |= ANALOG_MOVEMENT;
        }
    } else if i.forward == 0 {
        // Rules v52: hold most of the speed, whatever it is.
        let keep = (speed.min(GALLOP_SPEED) / GALLOP_SPEED * 0.985 * 127.).round();
        i.forward = keep.clamp(1., 127.) as i8;
        i.slot |= ANALOG_MOVEMENT;
    }
    i
}

/// Move a Breakaway rider: steer, ride, and keep the rider's aim.
pub(crate) fn move_breakaway(
    map: ArenaId,
    r: &mut Rider,
    i: Input,
    practice: bool,
    schema: u8,
    cap: Option<f32>,
) -> bool {
    move_breakaway_drafting(map, r, i, practice, schema, cap, false)
}

/// [`move_breakaway`] in a slipstream when `drafting` (v58): only while
/// the rider holds forward, not while coasting.
pub(crate) fn move_breakaway_drafting(
    map: ArenaId,
    r: &mut Rider,
    i: Input,
    practice: bool,
    schema: u8,
    cap: Option<f32>,
    drafting: bool,
) -> bool {
    // From v58 a match bird held to the gallop carries speed it gained
    // above it ([`CARRY_FADE`]); the courses keep the old feel.
    let fps = schema >= crate::ARENA_CONTROL_VERSION && i.slot & ARENA_MOVEMENT != 0;
    let driving = i.forward > 0 || (fps && (i.forward != 0 || i.side != 0));
    let carry = schema >= crate::ROUND_11_VERSION && !practice && driving;
    let drafting = drafting && carry;
    let glance = schema >= crate::GLANCE_VERSION && !practice;
    let steered = breakaway_input(r, i, schema);
    let jumped = move_drafting(
        map, r, steered, practice, schema, cap, drafting, carry, glance, fps,
    );
    r.yaw = i.yaw;
    r.pitch = i.pitch;
    jumped
}

/// The client's [`move_breakaway`] for prediction.
pub fn move_breakaway_on(map: ArenaId, r: &mut Rider, i: Input, practice: bool) -> bool {
    move_breakaway(map, r, i, practice, crate::VERSION, None)
}

/// The client's [`move_breakaway`] for prediction, with the rivals' wakes
/// from its latest snapshot (the slipstream, v58).
pub fn move_breakaway_among(
    map: ArenaId,
    r: &mut Rider,
    i: Input,
    practice: bool,
    others: &[crate::Remote],
) -> bool {
    let drafting = !practice && in_slipstream(r, others.iter().filter_map(Wake::of));
    move_breakaway_drafting(map, r, i, practice, crate::VERSION, None, drafting)
}

/// A bot rides as if the bird went where it pointed. Under Breakaway turn
/// that wish into steering: side to swing towards it, and a brake for a
/// line far behind.
pub fn bot_breakaway_input(r: &Rider, mut i: Input) -> Input {
    if r.kit.foot_ticks > 0 || r.hp <= 0 || r.speed() < STEER_FROM {
        return i;
    }
    let a = i.yaw_rad();
    let (s, c) = (libm::sinf(a), libm::cosf(a));
    let forward = Vec3::new(s, 0., c);
    let right = Vec3::new(c, 0., -s);
    let wish = forward * f32::from(i.forward) + right * f32::from(i.side);
    // Keep running: a bot circles back at speed rather than stopping.
    let diff = if wish.length_squared() < 1. {
        0.
    } else {
        wrap_angle(heading_of(wish) - heading_of(r.vel))
    };
    i.side = ((diff / 0.3).clamp(-1., 1.) * 127.) as i8;
    i.forward = 127;
    i.slot |= ANALOG_MOVEMENT;
    i
}
