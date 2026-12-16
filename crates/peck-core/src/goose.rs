//! Rules v71 ([`GOOSE_VERSION`]): the Golden Goose, the rare super weapon.
//!
//! - Once a match, at a seeded time between minute 3 and 6 of play, a big
//!   golden egg parachutes in ([`GOOSE_FALL_TICKS`]) onto the most exposed
//!   crate site: far from every rider, and high. The feed calls "THE GOLDEN
//!   GOOSE HAS LANDED".
//! - Ride over it to take it: it fills a pickup slot as the Golden Goose. A
//!   carrier unseated, fragged or off the bird drops it where they were, for
//!   anyone to take.
//! - Fire with it in hand and the bird lays a stream of [`GOOSE_EGGS`]
//!   golden eggs behind it, one every [`GOOSE_LAY_EVERY`] ticks, along the
//!   line it was running when it began. Each rolls and wobbles, then cracks
//!   after [`GOOSE_HATCH_TICKS`], and a golden chick tumbles out.
//! - A chick runs about the layer's trail for [`CHICK_LIFE_TICKS`], turning
//!   its laser eyes on the nearest rival within [`CHICK_REACH`] (never its
//!   owner or the owner's team): [`CHICK_BITE`] every [`CHICK_EVERY`] ticks.
//!   Frags are the owner's, with [`Weapon::Goose`].
//! - Any shot, pellet, blast or rival stamping through one pops it.
//! - Then they scatter, running off for [`CHICK_SCATTER_TICKS`], harmless.
//!
//! The whole brood is a pure function of a compact [`Brood`]: where and
//! which way the laying began, the trail's length, the tick it began, its
//! id and owner, and which chicks have popped. That is all the wire carries
//! (one object, [`ObjectKind::Brood`]); clients derive every egg and chick
//! with the same code the authority uses.
//!
//! Rules v72 ([`GOOSE_TRAIL_VERSION`]) put two things right:
//! - Each egg falls where the bird is as it lays it, so a turning bird's
//!   eggs follow its own path: the brood keeps a compact [`Trail`] of the
//!   drop points, sent as two more objects ([`ObjectKind::BroodTrail`]), and
//!   the chicks run about that path.
//! - A chick's laser is stopped by whatever stops a rider's: walls and
//!   cover such as bales, what moves, and a standing sign.
use super::*;

/// The earliest tick of play the golden egg starts to fall, and the span of
/// the seeded window after it.
pub const GOOSE_DROP_FROM: u32 = 3 * 60 * HZ;
pub const GOOSE_DROP_SPAN: u32 = 3 * 60 * HZ;
/// The parachute's descent, from [`GOOSE_DROP_HEIGHT`] metres up.
pub const GOOSE_FALL_TICKS: u32 = 4 * HZ;
pub const GOOSE_DROP_HEIGHT: f32 = 40.;
/// How close a mounted rider rides to the golden egg to take it.
pub const GOOSE_REACH: f32 = 2.4;
/// Eggs in a laying, and the ticks between two of them: 12 over 3 s.
pub const GOOSE_EGGS: usize = 12;
pub const GOOSE_LAY_EVERY: u32 = 15;
/// From laid to cracked.
pub const GOOSE_HATCH_TICKS: u32 = HZ;
/// A chick's time on the hunt, then its run for the hills.
pub const CHICK_LIFE_TICKS: u32 = 10 * HZ;
pub const CHICK_SCATTER_TICKS: u32 = 3 * HZ;
/// A brood's whole life, from the first egg to the last chick gone.
pub const BROOD_TICKS: u32 = (GOOSE_EGGS as u32 - 1) * GOOSE_LAY_EVERY
    + GOOSE_HATCH_TICKS
    + CHICK_LIFE_TICKS
    + CHICK_SCATTER_TICKS;
/// A chick's mini laser: its reach, its bite and how often it bites
/// (5 damage a second a chick).
pub const CHICK_REACH: f32 = 10.;
/// From v72, a little further: cover now stops more of their lines, and each
/// chick keeps to the stretch of trail laid by the time it hatched.
pub const CHICK_REACH_TRAIL: f32 = 12.;
pub const CHICK_BITE: i16 = 1;
pub const CHICK_EVERY: u32 = 12;
/// The longest trail a laying leaves, in metres: v71's straight trail, and
/// from v72 the wire's length byte only.
pub const GOOSE_TRAIL_MAX: f32 = 40.;
/// How far a shot's line, a blast's edge or a rival's feet reach to pop a
/// chick, and how fast a scattering chick runs.
const CHICK_BODY: f32 = 0.55;
const TRAMPLE: f32 = 1.3;
const SCATTER_SPEED: f32 = 9.;
/// The height of a chick's eyes, and of the point it aims at on a rider.
pub const CHICK_EYE: f32 = 0.45;
pub const CHICK_AIM: f32 = 1.1;

fn mix(mut x: u64) -> u64 {
    x = x.wrapping_add(0x9E37_79B9_7F4A_7C15);
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^ (x >> 31)
}

/// A laying: everything every client needs to draw the brood.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Brood {
    /// The object id it travels under.
    pub id: u32,
    /// The rider who laid it, never a chick's target.
    pub owner: u64,
    /// The tick the first egg was laid.
    pub start: u32,
    /// Where the first egg was laid, on the wire's grid.
    pub origin: Vec3,
    /// Which way the trail runs, as a rider's yaw.
    pub yaw: i16,
    /// The trail's length in whole metres.
    pub length: u8,
    /// One bit a chick, set once it has popped.
    pub popped: u16,
    /// From v72: where the bird ran while it laid. Older broods run along
    /// `yaw` for `length` metres.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub trail: Option<Trail>,
}

/// v72: where a laying's eggs fall. Egg 0 falls at the brood's origin and
/// each one after it a step on from the one before, in tenths of a metre
/// (east, up, north), recorded as the bird passes. Steps not yet laid are 0.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Trail {
    pub steps: [[i8; 3]; GOOSE_EGGS - 1],
}
/// A trail step's unit, in metres.
const TRAIL_STEP: f32 = 0.1;
/// Steps in each of the two [`ObjectKind::BroodTrail`] objects.
const TRAIL_PART: usize = 6;
/// The bytes of an object a trail part rides in: all but its id, kind and
/// life byte (which says which part it is).
fn part_bytes(o: &ObjectView) -> [u8; 19] {
    let mut b = [0; 19];
    for (k, v) in o.velocity.iter().enumerate() {
        b[k] = *v as u8;
    }
    b[3..11].copy_from_slice(&o.livery.to_le_bytes());
    for (k, v) in o.xyz.iter().enumerate() {
        b[11 + 2 * k..13 + 2 * k].copy_from_slice(&v.to_le_bytes());
    }
    b[17..19].copy_from_slice(&o.yaw.to_le_bytes());
    b
}

/// v72: the first drop points of a trail, the ground covered to each and
/// which way the path runs there, level.
struct Path {
    at: [Vec3; GOOSE_EGGS],
    arc: [f32; GOOSE_EGGS],
    ahead: [Vec3; GOOSE_EGGS],
    /// How many of the points it holds: 1 to [`GOOSE_EGGS`].
    n: usize,
}
impl Path {
    /// The point `s` metres along, which way the path runs there, and the
    /// last drop point before it. Before the first point and past the last
    /// it carries straight on.
    fn place(&self, s: f32) -> (Vec3, Vec3, Vec3) {
        let end = self.n - 1;
        if s <= 0. || end == 0 {
            return (self.at[0] + self.ahead[0] * s, self.ahead[0], self.at[0]);
        }
        if s >= self.arc[end] {
            return (
                self.at[end] + self.ahead[end] * (s - self.arc[end]),
                self.ahead[end],
                self.at[end],
            );
        }
        let k = (1..=end).find(|&k| self.arc[k] >= s).unwrap_or(end);
        let span = self.arc[k] - self.arc[k - 1];
        let f = if span > 1e-6 {
            (s - self.arc[k - 1]) / span
        } else {
            1.
        };
        let ahead = self.ahead[k - 1].lerp(self.ahead[k], f).normalize_or_zero();
        let ahead = if ahead == Vec3::ZERO {
            self.ahead[k]
        } else {
            ahead
        };
        (self.at[k - 1].lerp(self.at[k], f), ahead, self.at[k - 1])
    }
}
/// Across a level heading, to the right.
fn right_of(ahead: Vec3) -> Vec3 {
    Vec3::new(ahead.z, 0., -ahead.x)
}

/// A golden egg rolling after it was laid, until it cracks.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EggView {
    pub index: u8,
    pub pos: Vec3,
    /// Rocking about the trail, in radians.
    pub wobble: f32,
    /// 0 when laid, 1 as it cracks open.
    pub crack: f32,
    /// Which way it rolls, level: the bird's way as it was laid.
    pub ahead: Vec3,
}

/// One chick of a brood on one tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChickView {
    pub index: u8,
    /// Its feet.
    pub pos: Vec3,
    /// Which way it runs, in radians as a rider's yaw: 0 along +Z.
    pub heading: f32,
    /// Ticks since it hatched.
    pub age: u32,
    /// Its time is up: it runs off and is harmless.
    pub scattering: bool,
}

/// A chick's laser on one tick.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ChickLaser {
    pub index: u8,
    pub from: Vec3,
    pub target: u64,
    pub to: Vec3,
}

/// The big golden egg: falling under its parachute, waiting to be taken, or
/// carried (its place is then the carrier's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GoldenEggView {
    pub id: u32,
    pub pos: Vec3,
    /// Ticks until it lands: the parachute is open while this is above 0.
    pub falling: u8,
    /// Who carries it, if anyone.
    pub carrier: Option<u64>,
}
impl GoldenEggView {
    pub fn from_object(o: &ObjectView) -> Option<Self> {
        (o.kind == ObjectKind::GoldenEgg).then(|| Self {
            id: o.id,
            pos: unpack(o.xyz),
            falling: o.life_left,
            carrier: (o.yaw != 0).then_some(o.livery),
        })
    }
    /// The parachute's open: it has not landed yet.
    pub fn parachute(&self) -> bool {
        self.falling > 0
    }
}

/// Where the floor is under `p`, searching down from a little above the
/// trail's own height `level`.
fn floor_at(map: ArenaId, p: Vec3, level: f32) -> Vec3 {
    let top = Vec3::new(p.x, level + 3., p.z);
    map.trace(top, Vec3::NEG_Y * 8., 0., 0.)
        .map_or(p.with_y(level), |(t, _)| top + Vec3::Y * (0.02 - 8. * t))
}

/// Folds `x` back and forth into `lo..=hi`.
fn fold(x: f32, lo: f32, hi: f32) -> f32 {
    let span = hi - lo;
    if span <= 0. {
        return lo;
    }
    let m = (x - lo).rem_euclid(2. * span);
    lo + if m > span { 2. * span - m } else { m }
}

impl Brood {
    /// The wire form: the start tick (to 2048) and the popped chicks ride in
    /// the velocity bytes, the length in the life byte.
    pub fn object(&self) -> ObjectView {
        let packed = u32::from(self.popped & 0xfff) | (self.start % 2048) << 12;
        ObjectView {
            velocity: [
                packed as u8 as i8,
                (packed >> 8) as u8 as i8,
                (packed >> 16) as u8 as i8,
            ],
            life_left: self.length,
            id: self.id,
            kind: ObjectKind::Brood,
            livery: self.owner,
            xyz: pack(self.origin),
            yaw: self.yaw,
        }
    }
    /// A brood as a snapshot of `tick` carries it.
    pub fn from_object(o: &ObjectView, tick: u32) -> Option<Self> {
        if o.kind != ObjectKind::Brood {
            return None;
        }
        let [a, b, c] = o.velocity.map(|v| u32::from(v as u8));
        let packed = a | b << 8 | c << 16;
        let age = tick.wrapping_sub(packed >> 12) & 2047;
        Some(Self {
            id: o.id,
            owner: o.livery,
            start: tick.wrapping_sub(age),
            origin: unpack(o.xyz),
            yaw: o.yaw,
            length: o.life_left,
            popped: (packed & 0xfff) as u16,
            trail: None,
        })
    }
    /// From v72, the trail's two halves as the wire carries them, under the
    /// brood's own id.
    pub fn trail_objects(&self) -> Vec<ObjectView> {
        let Some(trail) = self.trail else {
            return Vec::new();
        };
        trail
            .steps
            .chunks(TRAIL_PART)
            .enumerate()
            .map(|(part, steps)| {
                let mut b = [0u8; 19];
                for (k, step) in steps.iter().enumerate() {
                    for (a, v) in step.iter().enumerate() {
                        b[3 * k + a] = *v as u8;
                    }
                }
                let pair = |at: usize| i16::from_le_bytes([b[at], b[at + 1]]);
                let mut livery = [0; 8];
                livery.copy_from_slice(&b[3..11]);
                ObjectView {
                    velocity: [b[0] as i8, b[1] as i8, b[2] as i8],
                    life_left: part as u8,
                    id: self.id,
                    kind: ObjectKind::BroodTrail,
                    livery: u64::from_le_bytes(livery),
                    xyz: [pair(11), pair(13), pair(15)],
                    yaw: pair(17),
                }
            })
            .collect()
    }
    /// The brood `o` among the objects `all` of a snapshot of `tick` under
    /// rules `version`: from v72 with its trail.
    pub fn from_objects(
        o: &ObjectView,
        all: &[ObjectView],
        tick: u32,
        version: u8,
    ) -> Option<Self> {
        let mut brood = Self::from_object(o, tick)?;
        if version >= GOOSE_TRAIL_VERSION {
            let mut trail = Trail::default();
            for part in all
                .iter()
                .filter(|p| p.kind == ObjectKind::BroodTrail && p.id == o.id)
            {
                let b = part_bytes(part);
                let first = usize::from(part.life_left) * TRAIL_PART;
                for (k, step) in trail
                    .steps
                    .iter_mut()
                    .skip(first)
                    .take(TRAIL_PART)
                    .enumerate()
                {
                    *step = [b[3 * k] as i8, b[3 * k + 1] as i8, b[3 * k + 2] as i8];
                }
            }
            brood.trail = Some(trail);
        }
        Some(brood)
    }
    /// v72: where every egg of `trail` falls, laid or not.
    fn drops(&self, trail: &Trail) -> [Vec3; GOOSE_EGGS] {
        let mut at = [self.origin; GOOSE_EGGS];
        for k in 1..GOOSE_EGGS {
            let [x, y, z] = trail.steps[k - 1];
            at[k] = at[k - 1] + Vec3::new(f32::from(x), f32::from(y), f32::from(z)) * TRAIL_STEP;
        }
        at
    }
    /// v72: the trail's first `n` drop points.
    fn path(&self, trail: &Trail, n: usize) -> Path {
        let n = n.clamp(1, GOOSE_EGGS);
        let at = self.drops(trail);
        let (start, _) = self.axes();
        let mut arc = [0.; GOOSE_EGGS];
        let mut chord = [start; GOOSE_EGGS];
        let mut way = start;
        for k in 1..n {
            let step = (at[k] - at[k - 1]).with_y(0.);
            let length = step.length();
            arc[k] = arc[k - 1] + length;
            if length > 1e-3 {
                way = step / length;
            }
            chord[k - 1] = way;
        }
        let mut ahead = [start; GOOSE_EGGS];
        for k in 1..n {
            ahead[k] = if k + 1 < n {
                let mean = (chord[k - 1] + chord[k]).normalize_or_zero();
                if mean == Vec3::ZERO { chord[k] } else { mean }
            } else {
                chord[k - 1]
            };
        }
        Path { at, arc, ahead, n }
    }
    /// v72: the part of the trail chick `index` runs about, all of it laid
    /// by the time it hatches.
    fn chick_path(&self, trail: &Trail, index: usize) -> Path {
        let hatch = (GOOSE_HATCH_TICKS / GOOSE_LAY_EVERY) as usize;
        self.path(trail, index + hatch + 1)
    }
    /// v72: the step to egg `index` of the bird now at `bird`, from where
    /// the egg before it fell.
    fn record(&mut self, index: usize, bird: Vec3) {
        let Some(mut trail) = self.trail else {
            return;
        };
        if !(1..GOOSE_EGGS).contains(&index) {
            return;
        }
        let step = (bird - self.drops(&trail)[index - 1]) / TRAIL_STEP;
        let unit = |v: f32| v.round().clamp(-127., 127.) as i8;
        trail.steps[index - 1] = [unit(step.x), unit(step.y), unit(step.z)];
        self.trail = Some(trail);
    }
    /// Along the trail, and across it to the right.
    pub fn axes(&self) -> (Vec3, Vec3) {
        let a = f32::from(self.yaw) / 10430.378;
        let (sin, cos) = (libm::sinf(a), libm::cosf(a));
        (Vec3::new(sin, 0., cos), Vec3::new(cos, 0., -sin))
    }
    fn unit(&self, index: usize, n: u64) -> f32 {
        let seed = mix(u64::from(self.id) << 32 ^ self.owner);
        let h = mix(seed ^ ((index as u64) << 8 | n));
        (h >> 40) as f32 / (1u64 << 24) as f32
    }
    pub fn laid(&self, index: usize) -> u32 {
        self.start + index as u32 * GOOSE_LAY_EVERY
    }
    pub fn hatched(&self, index: usize) -> u32 {
        self.laid(index) + GOOSE_HATCH_TICKS
    }
    pub fn scatters(&self, index: usize) -> u32 {
        self.hatched(index) + CHICK_LIFE_TICKS
    }
    pub fn gone(&self, index: usize) -> u32 {
        self.scatters(index) + CHICK_SCATTER_TICKS
    }
    /// Every chick has run off.
    pub fn over(&self, tick: u32) -> bool {
        tick >= self.start + BROOD_TICKS
    }
    pub fn is_popped(&self, index: usize) -> bool {
        self.popped & 1 << index != 0
    }
    fn length(&self) -> f32 {
        f32::from(self.length)
    }
    /// Where along the trail egg `index` is laid.
    fn laid_at(&self, index: usize) -> f32 {
        self.length() * index as f32 / (GOOSE_EGGS - 1) as f32
    }
    /// An egg's sideways set, out of 1.
    fn egg_side(&self, index: usize) -> f32 {
        2. * self.unit(index, 4) - 1.
    }
    /// Egg `index` on `tick`, from laid until it cracks.
    pub fn egg(&self, map: ArenaId, index: usize, tick: u32) -> Option<EggView> {
        if index >= GOOSE_EGGS || tick < self.laid(index) || tick >= self.hatched(index) {
            return None;
        }
        let t = (tick - self.laid(index)) as f32 / GOOSE_HATCH_TICKS as f32;
        // Out with the bird's way, slowing to a stop as it cracks.
        let roll = 2. * (t - t * t / 2.);
        let d = 0.6 * self.egg_side(index) * t + 0.15 * libm::sinf(12. * t) * (1. - t);
        let (pos, ahead) = if let Some(trail) = &self.trail {
            // v72: from where the bird was as it laid, its way then.
            let path = self.path(trail, index + 1);
            let (at, ahead) = (path.at[index], path.ahead[index]);
            let flat = at + ahead * roll + right_of(ahead) * d;
            (floor_at(map, flat, at.y), ahead)
        } else {
            let (along, across) = self.axes();
            let flat = self.origin + along * (self.laid_at(index) + roll) + across * d;
            (floor_at(map, flat, self.origin.y), along)
        };
        Some(EggView {
            index: index as u8,
            pos,
            wobble: 0.35 * libm::sinf(14. * t) * (1. - 0.5 * t),
            crack: t,
            ahead,
        })
    }
    /// Every egg rolling on `tick`.
    pub fn eggs(&self, map: ArenaId, tick: u32) -> Vec<EggView> {
        (0..GOOSE_EGGS)
            .filter_map(|i| self.egg(map, i, tick))
            .collect()
    }
    /// The chick's place on the trail `u` seconds after hatching: along it
    /// (unfolded) and across it.
    fn run(&self, index: usize, u: f32) -> (f32, f32) {
        self.run_from(index, u, self.laid_at(index), self.length())
    }
    /// [`Self::run`] for a chick hatched `laid_at` metres along a trail
    /// `length` metres long.
    fn run_from(&self, index: usize, u: f32, laid_at: f32, length: f32) -> (f32, f32) {
        let r = |n| self.unit(index, n);
        let tau = std::f32::consts::TAU;
        let wave = |a: f32, w: f32, p: f32| a * (libm::sinf(w * u + p) - libm::sinf(p));
        let s = laid_at
            + 1.
            + wave((length * 0.35).clamp(2., 6.), 0.5 + 0.5 * r(0), tau * r(1))
            + wave(1.5, 1.5 + r(2), tau * r(3));
        let d = 0.6 * self.egg_side(index)
            + wave(2.5, 0.6 + 0.6 * r(5), tau * r(6))
            + wave(0.8, 2. + 1.5 * r(7), tau * r(8));
        (s, d)
    }
    /// v72: chick `index` on `trail` `u` seconds after hatching, before the
    /// walls have their say: the drop point it runs out from, where the bird
    /// was and so clear of walls, and where it would be.
    fn spot(&self, trail: &Trail, index: usize, u: f32) -> (Vec3, Vec3) {
        let path = self.chick_path(trail, index);
        let length = path.arc[path.n - 1];
        let (s, d) = self.run_from(index, u, path.arc[index], length);
        let s = fold(s, -2., length + 2.);
        let d = fold(d, -4.5, 4.5);
        let on = s.clamp(0., length);
        let (base, ahead, from) = path.place(on);
        (from, base + ahead * (s - on) + right_of(ahead) * d)
    }
    fn running(&self, map: ArenaId, index: usize, u: f32) -> Vec3 {
        let lift = Vec3::Y * CHICK_EYE;
        if let Some(trail) = &self.trail {
            let (from, want) = self.spot(trail, index, u);
            let reach = want - from;
            let flat = match map.trace(from + lift, reach, 0., 0.) {
                Some((t, _)) => from + reach * (t * 0.9),
                None => want,
            };
            return floor_at(map, flat, from.y);
        }
        let (along, across) = self.axes();
        let (s, d) = self.run(index, u);
        let length = self.length();
        let s = fold(s, -2., length + 2.);
        let d = fold(d, -4.5, 4.5);
        let base = self.origin + along * s.clamp(0., length);
        let want = self.origin + along * s + across * d;
        let reach = want - base;
        let flat = match map.trace(base + lift, reach, 0., 0.) {
            Some((t, _)) => base + reach * (t * 0.9),
            None => want,
        };
        floor_at(map, flat, self.origin.y)
    }
    /// Chick `index` on `tick`: hatched, not popped and not yet gone.
    pub fn chick(&self, map: ArenaId, index: usize, tick: u32) -> Option<ChickView> {
        if index >= GOOSE_EGGS
            || self.is_popped(index)
            || tick < self.hatched(index)
            || tick >= self.gone(index)
        {
            return None;
        }
        let age = tick - self.hatched(index);
        if tick < self.scatters(index) {
            let u = age as f32 / HZ as f32;
            let step = if let Some(trail) = &self.trail {
                let ahead = self.spot(trail, index, u + 0.05).1 - self.spot(trail, index, u).1;
                ahead.with_y(0.)
            } else {
                let (along, across) = self.axes();
                let (s0, d0) = self.run(index, u);
                let (s1, d1) = self.run(index, u + 0.05);
                along * (s1 - s0) + across * (d1 - d0)
            };
            return Some(ChickView {
                index: index as u8,
                pos: self.running(map, index, u),
                heading: libm::atan2f(step.x, step.z),
                age,
                scattering: false,
            });
        }
        let end = self.running(map, index, CHICK_LIFE_TICKS as f32 / HZ as f32);
        let heading = std::f32::consts::TAU * self.unit(index, 9);
        let out = Vec3::new(libm::sinf(heading), 0., libm::cosf(heading));
        let run = (tick - self.scatters(index)) as f32 / HZ as f32;
        Some(ChickView {
            index: index as u8,
            pos: end + out * SCATTER_SPEED * run,
            heading,
            age,
            scattering: true,
        })
    }
    /// Every chick about on `tick`.
    pub fn chicks(&self, map: ArenaId, tick: u32) -> Vec<ChickView> {
        (0..GOOSE_EGGS)
            .filter_map(|i| self.chick(map, i, tick))
            .collect()
    }
    /// The lasers of the hunting chicks on `tick` at the nearest of `riders`
    /// (id and feet) within [`CHICK_REACH`] ([`CHICK_REACH_TRAIL`] from v72)
    /// in clear sight. The owner is left
    /// out here; leave the owner's teammates out of `riders`. From v72 clear
    /// sight is a clear shot, as for a rider's laser: `signs` is the arena's
    /// sign damage.
    pub fn lasers(
        &self,
        map: ArenaId,
        signs: &[u8; 6],
        tick: u32,
        riders: impl IntoIterator<Item = (u64, Vec3)>,
    ) -> Vec<ChickLaser> {
        let reach = if self.trail.is_some() {
            CHICK_REACH_TRAIL
        } else {
            CHICK_REACH
        };
        let riders: Vec<(u64, Vec3)> = riders
            .into_iter()
            .filter(|&(id, _)| id != self.owner)
            .map(|(id, at)| (id, at + Vec3::Y * CHICK_AIM))
            .collect();
        self.chicks(map, tick)
            .into_iter()
            .filter(|c| !c.scattering)
            .filter_map(|c| {
                let from = c.pos + Vec3::Y * CHICK_EYE;
                riders
                    .iter()
                    .map(|&(id, to)| (id, to, from.distance(to)))
                    .filter(|&(_, to, d)| {
                        d <= reach
                            && if self.trail.is_some() {
                                super::weapons::clear_shot((map, tick), signs, from, to)
                            } else {
                                !map.occluded(from, to)
                            }
                    })
                    .min_by(|a, b| a.2.total_cmp(&b.2))
                    .map(|(target, to, _)| ChickLaser {
                        index: c.index,
                        from,
                        target,
                        to,
                    })
            })
            .collect()
    }
}

/// The authority's Golden Goose. Present in every v71 match; it stays idle
/// where there is no goose (practice and the Gallery).
#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(crate) struct Goose {
    /// The tick the egg starts to fall: 0 until play begins.
    due: u32,
    /// The egg has dropped: it never comes again this match.
    dropped: bool,
    /// The feed has called its landing.
    called: bool,
    egg: Option<GoldenEgg>,
    brood: Option<Brood>,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
struct GoldenEgg {
    id: u32,
    /// Where it lies, or will land, or its carrier was last.
    at: Vec3,
    lands: u32,
    /// 0 when nobody has it.
    carrier: u64,
}

impl Game {
    /// Whether this match has a Golden Goose.
    pub(super) fn goose_on(&self) -> bool {
        self.schema >= GOOSE_VERSION && !self.rules.practice && !self.gallery()
    }

    fn next_object_id(&mut self) -> u32 {
        self.field.serial = self.field.serial.wrapping_add(1);
        self.field.serial
    }

    /// The golden egg and the brood as the wire carries them.
    pub(super) fn goose_objects(&self) -> Vec<ObjectView> {
        let Some(goose) = self.goose.filter(|_| self.goose_on()) else {
            return Vec::new();
        };
        let tick = self.tick_no;
        let mut views = Vec::new();
        if let Some(egg) = goose.egg {
            let falling = egg.lands.saturating_sub(tick);
            let height = GOOSE_DROP_HEIGHT * falling as f32 / GOOSE_FALL_TICKS as f32;
            let speed = GOOSE_DROP_HEIGHT * HZ as f32 / GOOSE_FALL_TICKS as f32;
            views.push(ObjectView {
                velocity: [0, if falling > 0 { -(speed as i8) } else { 0 }, 0],
                life_left: falling.min(255) as u8,
                id: egg.id,
                kind: ObjectKind::GoldenEgg,
                livery: egg.carrier,
                xyz: pack(egg.at + Vec3::Y * height),
                yaw: i16::from(egg.carrier != 0),
            });
        }
        if let Some(brood) = goose.brood {
            views.push(brood.object());
            views.extend(brood.trail_objects());
        }
        views
    }

    /// The landed brood, if one is about.
    pub(super) fn brood(&self) -> Option<Brood> {
        self.goose.and_then(|g| g.brood)
    }

    /// Where a bot goes for the golden egg: lying loose within `near`.
    pub(super) fn golden_egg_near(&self, at: Vec3, near: f32) -> Option<Vec3> {
        let egg = self.goose?.egg?;
        (egg.carrier == 0 && egg.at.distance(at) <= near).then_some(egg.at)
    }

    /// The most exposed crate site: far from every rider, and high.
    fn goose_site(&self) -> Vec3 {
        let mut sites = self.drop_sites();
        if sites.is_empty() {
            sites.push(Vec3::ZERO);
        }
        let riders: Vec<Vec3> = self
            .seats
            .values()
            .filter(|s| s.r.hp > 0 && s.r.dead == 0)
            .map(|s| s.r.pos)
            .collect();
        let jitter = mix(self.seed ^ 0x6005E);
        sites
            .iter()
            .enumerate()
            .map(|(n, &site)| {
                let far = riders
                    .iter()
                    .map(|r| r.with_y(0.).distance(site.with_y(0.)))
                    .fold(60., f32::min);
                let luck = (mix(jitter ^ n as u64) >> 40) as f32 / (1u64 << 24) as f32;
                (far + 1.5 * site.y.max(0.) + 3. * luck, site)
            })
            .max_by(|a, b| a.0.total_cmp(&b.0))
            .map_or(Vec3::ZERO, |(_, site)| site)
    }

    /// Takes the Golden Goose out of `id`'s slots.
    fn goose_out_of_hand(&mut self, id: u64) {
        if let Some(seat) = self.seats.get_mut(&id) {
            let kit = &mut seat.r.kit;
            for (i, slot) in kit.slots.iter_mut().enumerate() {
                if slot.weapon == Weapon::Goose {
                    *slot = Slot::default();
                    if usize::from(kit.selected) == i + 1 {
                        kit.selected = 0;
                        kit.charge = 0;
                    }
                }
            }
        }
    }

    /// v71, once a tick of play: the golden egg's drop, landing, carrying
    /// and taking, the laying of whoever in `layers` fired it, and the
    /// brood's chicks.
    pub(super) fn goose_upkeep(&mut self, layers: &[u64]) {
        if !self.goose_on() {
            return;
        }
        let Some(mut goose) = self.goose else {
            return;
        };
        let tick = self.tick_no;
        let map = self.rules.map;
        if goose.due == 0
            && let Some(start) = self.started
        {
            goose.due =
                start + GOOSE_DROP_FROM + (mix(self.seed) % u64::from(GOOSE_DROP_SPAN)) as u32;
        }
        if !goose.dropped && goose.due != 0 && tick >= goose.due {
            goose.dropped = true;
            goose.egg = Some(GoldenEgg {
                id: self.next_object_id(),
                at: self.goose_site(),
                lands: tick + GOOSE_FALL_TICKS,
                carrier: 0,
            });
        }
        if let Some(mut egg) = goose.egg {
            if !goose.called && tick >= egg.lands {
                goose.called = true;
                self.feed.push(crate::KillRecord::goose_landed(tick));
            }
            if egg.carrier != 0 {
                let carrier = egg.carrier;
                let held = self.seats.get(&carrier).map(|s| s.r).filter(|r| {
                    r.hp > 0
                        && r.dead == 0
                        && r.kit.foot_ticks == 0
                        && r.kit.slots.iter().any(|s| s.weapon == Weapon::Goose)
                });
                match held {
                    Some(r) if layers.contains(&carrier) && r.kit.handheld() == Weapon::Goose => {
                        self.goose_out_of_hand(carrier);
                        goose.egg = None;
                        goose.brood = Some(self.lay(carrier, &r));
                    }
                    Some(r) => {
                        egg.at = r.pos;
                        goose.egg = Some(egg);
                    }
                    None => {
                        // Knocked loose: it falls where the carrier was.
                        self.goose_out_of_hand(carrier);
                        egg.at = floor_at(map, egg.at, egg.at.y);
                        egg.carrier = 0;
                        egg.lands = tick;
                        goose.egg = Some(egg);
                    }
                }
            } else if tick >= egg.lands {
                let schema = self.schema;
                let taker = self.seats.iter_mut().find(|(_, s)| {
                    let r = &s.r;
                    r.hp > 0
                        && r.dead == 0
                        && r.kit.foot_ticks == 0
                        && r.pos.with_y(0.).distance(egg.at.with_y(0.)) <= GOOSE_REACH
                        && (r.pos.y - egg.at.y).abs() < 2.5
                });
                if let Some((&id, seat)) = taker {
                    let kit = &mut seat.r.kit;
                    let slots = Balance::at(schema).pickup_slots();
                    let index = kit.slots[..slots]
                        .iter()
                        .position(|s| s.ammo == 0 || s.weapon == Weapon::Laser)
                        .or_else(|| {
                            let held = usize::from(kit.selected);
                            (1..=slots).contains(&held).then(|| held - 1)
                        })
                        .unwrap_or(0);
                    kit.slots[index] = Slot {
                        weapon: Weapon::Goose,
                        ammo: 1,
                    };
                    kit.selected = index as u8 + 1;
                    kit.charge = 0;
                    egg.carrier = id;
                    egg.at = seat.r.pos;
                    goose.egg = Some(egg);
                }
            }
        }
        // v72: each egg falls where the bird is as it is laid.
        if let Some(brood) = &mut goose.brood
            && brood.trail.is_some()
        {
            let since = tick.wrapping_sub(brood.start);
            if since > 0 && since.is_multiple_of(GOOSE_LAY_EVERY) {
                let index = (since / GOOSE_LAY_EVERY) as usize;
                // Unseated or down, the bird lays the rest where it laid the
                // last: the step stays 0.
                if let Some(r) = self
                    .seats
                    .get(&brood.owner)
                    .map(|s| s.r)
                    .filter(|r| r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0)
                {
                    brood.record(index, floor_at(map, r.pos, r.pos.y));
                }
            }
        }
        self.goose = Some(goose);
        if goose.brood.is_some_and(|b| b.over(tick)) {
            if let Some(g) = &mut self.goose {
                g.brood = None;
            }
            return;
        }
        if let Some(brood) = goose.brood {
            self.brood_upkeep(brood);
        }
    }

    /// `id` fires the Golden Goose: the laying begins where it is, along the
    /// way it runs.
    fn lay(&mut self, id: u64, r: &Rider) -> Brood {
        let map = self.rules.map;
        let facing = if r.speed() > 2. {
            libm::atan2f(r.vel.x, r.vel.z)
        } else {
            f32::from(r.yaw) / 10430.378
        };
        let yaw = (facing * 10430.378) as i32 as i16;
        let origin = unpack(pack(floor_at(map, r.pos, r.pos.y)));
        let mut brood = Brood {
            id: self.next_object_id(),
            owner: id,
            start: self.tick_no,
            origin,
            yaw,
            length: 0,
            popped: 0,
            trail: (self.schema >= GOOSE_TRAIL_VERSION).then(Trail::default),
        };
        let (along, _) = brood.axes();
        let run = (r.speed() * (GOOSE_EGGS as u32 - 1) as f32 * GOOSE_LAY_EVERY as f32 / HZ as f32)
            .min(GOOSE_TRAIL_MAX);
        let room = map
            .trace(origin + Vec3::Y * CHICK_EYE, along * run, 0., 0.)
            .map_or(run, |(t, _)| run * t - 2.);
        brood.length = room.clamp(0., GOOSE_TRAIL_MAX) as u8;
        brood
    }

    /// Chicks `brood` loses on this tick to `popped`.
    fn pop(&mut self, popped: u16) {
        if popped != 0
            && let Some(Some(brood)) = self.goose.as_mut().map(|g| g.brood.as_mut())
        {
            brood.popped |= popped;
        }
    }

    /// The chicks a hit by `shooter` along `from`..`to` pops: any but the
    /// shooter's own.
    pub(super) fn goose_pop_line(&mut self, shooter: u64, from: Vec3, to: Vec3) {
        let Some(brood) = self.brood().filter(|b| b.owner != shooter) else {
            return;
        };
        let mut popped = 0;
        for c in brood.chicks(self.rules.map, self.tick_no) {
            let body = c.pos + Vec3::Y * CHICK_EYE;
            let line = to - from;
            let t = ((body - from).dot(line) / line.length_squared().max(1e-6)).clamp(0., 1.);
            if (from + line * t).distance(body) <= CHICK_BODY {
                popped |= 1 << c.index;
            }
        }
        self.pop(popped);
    }

    /// The chicks a blast by `owner` at `centre` pops.
    pub(super) fn goose_pop_blast(&mut self, owner: u64, centre: Vec3, radius: f32) {
        let Some(brood) = self.brood().filter(|b| b.owner != owner) else {
            return;
        };
        let popped = brood
            .chicks(self.rules.map, self.tick_no)
            .iter()
            .filter(|c| c.pos.distance(centre) <= radius + CHICK_BODY)
            .fold(0, |m, c| m | 1 << c.index);
        self.pop(popped);
    }

    /// One tick of a brood: rivals stamp chicks flat, and the rest bite.
    fn brood_upkeep(&mut self, brood: Brood) {
        let tick = self.tick_no;
        let map = self.rules.map;
        let owner = brood.owner;
        let rivals: Vec<(u64, Rider)> = self
            .seats
            .iter()
            .filter(|&(&id, s)| {
                id != owner
                    && !self.allies(owner, id)
                    && s.r.hp > 0
                    && s.r.dead == 0
                    && !self.shielded(&s.r)
            })
            .map(|(&id, s)| (id, s.r))
            .collect();
        let chicks = brood.chicks(map, tick);
        let trampled = chicks
            .iter()
            .filter(|c| {
                rivals.iter().any(|(_, r)| {
                    r.kit.foot_ticks == 0
                        && r.pos.with_y(0.).distance(c.pos.with_y(0.)) <= TRAMPLE
                        && (r.pos.y - c.pos.y).abs() < 1.5
                })
            })
            .fold(0, |m, c| m | 1 << c.index);
        self.pop(trampled);
        let Some(brood) = self.brood() else {
            return;
        };
        let biting: Vec<ChickLaser> = brood
            .lasers(
                map,
                &self.field.sign_damage,
                tick,
                rivals.iter().map(|(id, r)| (*id, r.pos)),
            )
            .into_iter()
            .filter(|l| (tick - brood.hatched(usize::from(l.index))).is_multiple_of(CHICK_EVERY))
            .collect();
        for laser in biting {
            self.damage(
                owner,
                laser.target,
                CHICK_BITE,
                false,
                Weapon::Goose,
                laser.from,
                false,
            );
        }
    }
}

#[cfg(test)]
#[path = "goose_tests.rs"]
mod tests;
