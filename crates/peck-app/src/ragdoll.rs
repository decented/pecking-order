//! Render-only ragdoll for a fragged jockey.
//!
//! A sixteen-particle verlet skeleton is thrown by the killing blow, collides with the
//! arena through the client's own `map.trace`, and settles. The run is a pure function of
//! its inputs and a seed taken from `(rider id, death tick)`, stored one frame per
//! simulation tick, so the replay viewer can seek in either direction and every client
//! that sees the same blow draws the same tumble. Nothing here feeds back into the
//! simulation.
use super::graphics;
use glam::{Mat3, Mat4, Quat, Vec3};
use peck_session::{ArenaId, Weapon};

pub const N: usize = 16;
pub const PELVIS: usize = 0;
pub const CHEST: usize = 1;
pub const SHOULDER: [usize; 2] = [2, 3];
pub const HIP: [usize; 2] = [4, 5];
pub const ELBOW: [usize; 2] = [6, 7];
pub const WRIST: [usize; 2] = [8, 9];
pub const KNEE: [usize; 2] = [10, 11];
pub const ANKLE: [usize; 2] = [12, 13];
pub const HEAD: usize = 14;
pub const CROWN: usize = 15;
/// Positions in graphics space, metres. Index 0 of each pair is the left side (+X when
/// the jockey faces +Z).
pub type Joints = [Vec3; N];

/// The simulation keeps a dead rider for 120 ticks.
pub const FRAMES: usize = 120;
/// Everything is at rest by this tick, whatever the solver says.
const SLEEP_TICK: usize = 100;
const DT: f32 = 1. / 60.;
const GRAVITY: f32 = 16.;

fn standing() -> Joints {
    let v = Vec3::new;
    [
        v(0., 0.80, 0.),
        v(0., 1.28, 0.),
        v(0.20, 1.28, 0.),
        v(-0.20, 1.28, 0.),
        v(0.12, 0.80, 0.),
        v(-0.12, 0.80, 0.),
        v(0.25, 0.98, 0.),
        v(-0.25, 0.98, 0.),
        v(0.27, 0.69, 0.02),
        v(-0.27, 0.69, 0.02),
        v(0.12, 0.43, 0.02),
        v(-0.12, 0.43, 0.02),
        v(0.12, 0.06, 0.),
        v(-0.12, 0.06, 0.),
        v(0., 1.36, 0.02),
        v(0., 1.58, 0.02),
    ]
}

type Scalars = [f32; N];
const RADIUS: Scalars = [
    0.13, 0.12, 0.09, 0.09, 0.10, 0.10, 0.07, 0.07, 0.06, 0.06, 0.08, 0.08, 0.07, 0.07, 0.09, 0.11,
];
/// Inverse masses: the trunk is heavy, the extremities whip.
const INV_MASS: Scalars = [
    0.6, 0.6, 0.7, 0.7, 0.7, 0.7, 1., 1., 1.3, 1.3, 1., 1., 1.3, 1.3, 0.8, 1.1,
];

/// The blow that finished the rider.
#[derive(Clone, Copy, Debug)]
pub struct Blow {
    /// `None` when the killer was not visible; treated as a medium hit.
    pub weapon: Option<Weapon>,
    /// Horizontal unit vector, graphics space, the way the body is pushed.
    pub dir: Vec3,
    /// A charged joust: straight up, not away.
    pub skyward: bool,
}

/// Horizontal speed, vertical speed and tumble rate for a weapon.
pub fn launch(weapon: Option<Weapon>) -> (f32, f32, f32) {
    match weapon {
        Some(Weapon::Egg) => (11.5, 9.5, 8.5),
        Some(Weapon::Zap) => (12.0, 8.5, 9.5),
        Some(Weapon::Laser | Weapon::Goose) => (6.5, 6.0, 6.0),
        Some(Weapon::Peck) => (7.0, 5.0, 5.0),
        Some(Weapon::Seed) => (6.0, 5.5, 6.0),
        Some(Weapon::Sling) => (3.0, 3.5, 3.0),
        Some(Weapon::Lasso | Weapon::Hook) => (8.0, 6.0, 7.0),
        Some(Weapon::HotEgg) => (10.0, 9.5, 8.5),
        Some(Weapon::Rod | Weapon::Hazard) => (12.5, 10.0, 9.5),
        None => (5.5, 5.5, 5.0),
    }
}

#[derive(Clone, Copy, Debug)]
pub struct Impact {
    pub tick: u8,
    pub at: Vec3,
    /// Speed into the surface, m/s.
    pub speed: f32,
}

pub struct Trajectory {
    frames: Vec<Joints>,
    pub impacts: Vec<Impact>,
    pub blow: Blow,
    pub seed: u64,
    /// The tick from which the body is still.
    #[cfg(test)]
    pub rest: usize,
}
impl Trajectory {
    pub fn at(&self, age: usize) -> &Joints {
        &self.frames[age.min(self.frames.len() - 1)]
    }
    #[cfg(test)]
    pub fn settled(&self) -> &Joints {
        self.frames.last().unwrap()
    }
}

pub struct Rng(u64);
impl Rng {
    pub fn new(a: u64, b: u64) -> Self {
        let mut r = Rng(a ^ b.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ 0xD1B5_4A32_D192_ED03);
        r.next();
        r
    }
    pub fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9E37_79B9_7F4A_7C15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        z ^ (z >> 31)
    }
    /// Uniform in [0, 1).
    pub fn f(&mut self) -> f32 {
        (self.next() >> 40) as f32 / (1u64 << 24) as f32
    }
    /// Uniform in [-1, 1).
    pub fn s(&mut self) -> f32 {
        self.f() * 2. - 1.
    }
}

struct Pair(usize, usize, f32);

fn trunk() -> [usize; 6] {
    [PELVIS, CHEST, SHOULDER[0], SHOULDER[1], HIP[0], HIP[1]]
}

fn pairs(rest: &Joints) -> Vec<Pair> {
    let d = |a: usize, b: usize| Pair(a, b, rest[a].distance(rest[b]));
    let mut out = Vec::new();
    let t = trunk();
    for i in 0..t.len() {
        for j in i + 1..t.len() {
            out.push(d(t[i], t[j]));
        }
    }
    out.extend([
        d(HEAD, CHEST),
        d(HEAD, SHOULDER[0]),
        d(HEAD, SHOULDER[1]),
        d(HEAD, PELVIS),
        d(CROWN, HEAD),
    ]);
    for s in 0..2 {
        out.extend([
            d(SHOULDER[s], ELBOW[s]),
            d(ELBOW[s], WRIST[s]),
            d(HIP[s], KNEE[s]),
            d(KNEE[s], ANKLE[s]),
        ]);
    }
    out
}

/// The torso axes: up, the jockey's left, and forward.
pub fn frame(p: &Joints) -> (Vec3, Vec3, Vec3) {
    let up = (p[CHEST] - p[PELVIS]).try_normalize().unwrap_or(Vec3::Y);
    let side = p[SHOULDER[0]] - p[SHOULDER[1]];
    let left = (side - up * side.dot(up))
        .try_normalize()
        .unwrap_or_else(|| up.any_orthonormal_vector());
    (up, left, left.cross(up))
}

/// Keep `(p[b] - p[a]) . n >= floor * length`, moving both ends by their inverse mass.
fn half_space(p: &mut Joints, a: usize, b: usize, n: Vec3, floor: f32, length: f32) {
    let gap = (p[b] - p[a]).dot(n) - floor * length;
    if gap < 0. {
        let (wa, wb) = (INV_MASS[a], INV_MASS[b]);
        let push = n * (-gap) / (wa + wb);
        p[b] += push * wb;
        p[a] -= push * wa;
    }
}

fn keep_apart(p: &mut Joints, a: usize, b: usize, least: f32) {
    let d = p[b] - p[a];
    let len = d.length();
    if len < least {
        let n = d.try_normalize().unwrap_or(Vec3::X);
        let (wa, wb) = (INV_MASS[a], INV_MASS[b]);
        let push = n * (least - len) / (wa + wb);
        p[b] += push * wb;
        p[a] -= push * wa;
    }
}

fn limits(p: &mut Joints, rest: &Joints) {
    let (up, left, fwd) = frame(p);
    for s in 0..2 {
        let out = if s == 0 { left } else { -left };
        let thigh = rest[HIP[s]].distance(rest[KNEE[s]]);
        let upper = rest[SHOULDER[s]].distance(rest[ELBOW[s]]);
        // Hip: little extension behind the body, no more than a high kick, some spread.
        half_space(p, HIP[s], KNEE[s], fwd, -0.55, thigh);
        half_space(p, HIP[s], KNEE[s], -up, -0.70, thigh);
        half_space(p, HIP[s], KNEE[s], out, -0.35, thigh);
        half_space(p, HIP[s], KNEE[s], -out, -0.80, thigh);
        // Knees fold forward-out only; elbows fold back-out only.
        let mid = (p[HIP[s]] + p[ANKLE[s]]) * 0.5;
        let off = (p[KNEE[s]] - mid).dot(fwd);
        if off < 0. {
            p[KNEE[s]] -= fwd * off;
        }
        let mid = (p[SHOULDER[s]] + p[WRIST[s]]) * 0.5;
        let off = (p[ELBOW[s]] - mid).dot(fwd);
        if off > 0. {
            p[ELBOW[s]] -= fwd * off;
        }
        keep_apart(p, HIP[s], ANKLE[s], 0.17);
        keep_apart(p, SHOULDER[s], WRIST[s], 0.15);
        // Shoulder: the arm may swing freely but not through the chest.
        half_space(p, SHOULDER[s], ELBOW[s], out, -0.30, upper);
        half_space(p, SHOULDER[s], ELBOW[s], fwd, -0.75, upper);
    }
    keep_apart(p, KNEE[0], KNEE[1], 0.14);
    keep_apart(p, ANKLE[0], ANKLE[1], 0.12);
    // Neck: the head cannot fold into the chest.
    half_space(p, HEAD, CROWN, up, -0.25, 0.22);
}

fn sweep(map: ArenaId, from: Vec3, delta: Vec3, r: f32) -> Option<(f32, Vec3)> {
    let bottom = graphics(from) - Vec3::Y * r;
    map.trace(bottom, graphics(delta), r, 2. * r)
        .map(|(t, n)| (t, graphics(n)))
}

fn lift_out(map: ArenaId, at: &mut Vec3, r: f32) {
    let mut bottom = graphics(*at) - Vec3::Y * r;
    let mut velocity = Vec3::ZERO;
    map.separate(&mut bottom, &mut velocity, r, 2. * r);
    *at = graphics(bottom) + Vec3::Y * r;
}

/// Run the whole fall. `feet` is where the jockey stood and `heading` the yaw that turns the
/// model's +Z onto the way the jockey faced; `carry` is the velocity they had at the hit.
pub fn simulate(
    map: ArenaId,
    feet: Vec3,
    heading: f32,
    carry: Vec3,
    blow: Blow,
    seed: u64,
) -> Trajectory {
    let mut rng = Rng::new(seed, 0x51ED);
    let turn = Quat::from_rotation_y(heading);
    let rest = standing();
    let rest_pairs = pairs(&rest);
    let mut pos: Joints = rest.map(|p| feet + turn * p);
    // A body hit mid-stride is not floating; clear any geometry it starts inside.
    for (p, r) in pos.iter_mut().zip(RADIUS) {
        lift_out(map, p, r);
    }
    let (push, up, spin) = if blow.skyward {
        (0.6, 12., 3.)
    } else {
        launch(blow.weapon)
    };
    let power = push / 4.;
    let dir = blow.dir.with_y(0.).try_normalize().unwrap_or(Vec3::Z);
    let carry = if blow.skyward { Vec3::ZERO } else { carry };
    let base = carry * 0.5 + dir * push + Vec3::Y * up;
    let pivot = pos[PELVIS] + Vec3::Y * 0.25;
    // Mostly an over-the-head tumble away from the shot, sometimes the other way.
    let flip = if rng.f() < 0.8 { 1. } else { -0.7 };
    let omega = Vec3::Y.cross(dir) * spin * (0.45 + rng.f() * 0.9) * flip
        + Vec3::Y * rng.s() * 3.5
        + dir * rng.s() * 2.5;
    let mut velocity = [Vec3::ZERO; N];
    for (i, v) in velocity.iter_mut().enumerate() {
        let free = matches!(i, 6..=13 | 15);
        let flail = if free {
            Vec3::new(rng.s(), rng.s() * 0.6, rng.s()) * (2.0 + 2.5 * power)
        } else {
            Vec3::ZERO
        };
        *v = base + omega.cross(pos[i] - pivot) + flail;
    }
    let mut prev: Joints = std::array::from_fn(|i| pos[i] - velocity[i] * DT);
    let mut frames = vec![pos];
    let mut impacts: Vec<Impact> = Vec::new();
    let mut still = 0;
    let mut rest_tick = FRAMES - 1;
    for tick in 1..FRAMES {
        if tick >= rest_tick {
            frames.push(pos);
            continue;
        }
        let damp = if tick < 50 {
            0.996
        } else {
            0.996 - (tick - 50) as f32 * 0.0019
        };
        let start = pos;
        for i in 0..N {
            let v = (pos[i] - prev[i]) * damp;
            prev[i] = pos[i];
            pos[i] += v + Vec3::NEG_Y * (GRAVITY * DT * DT);
        }
        let mut contact: [Option<(Vec3, f32)>; N] = [None; N];
        for pass in 0..8 {
            for Pair(a, b, length) in &rest_pairs {
                let d = pos[*b] - pos[*a];
                let len = d.length().max(1e-5);
                let (wa, wb) = (INV_MASS[*a], INV_MASS[*b]);
                let k = (len - length) / len / (wa + wb);
                pos[*a] += d * (k * wa);
                pos[*b] -= d * (k * wb);
            }
            limits(&mut pos, &rest);
            if pass % 2 == 1 {
                for i in 0..N {
                    collide(map, i, start[i], &mut pos[i], &mut contact[i], false);
                }
            }
        }
        for i in 0..N {
            collide(map, i, start[i], &mut pos[i], &mut contact[i], true);
        }
        limits(&mut pos, &rest);
        for (p, r) in pos.iter_mut().zip(RADIUS) {
            lift_out(map, p, r);
        }
        // Convert contacts into bounce and friction through the implied velocity.
        for (i, hit) in contact.iter().enumerate() {
            let Some((n, into)) = *hit else { continue };
            let v = pos[i] - start[i];
            let normal = n * v.dot(n).max(0.);
            let slide = (v - n * v.dot(n)) * if n.y > 0.5 { 0.82 } else { 0.95 };
            let bounce = if into > 2.5 { 0.30 * into * DT } else { 0. };
            prev[i] = pos[i] - (slide + normal + n * bounce);
            if into > 2.0
                && n.y > 0.4
                && impacts
                    .last()
                    .is_none_or(|last| tick - usize::from(last.tick) >= 6)
            {
                impacts.push(Impact {
                    tick: tick as u8,
                    at: pos[i] - n * RADIUS[i],
                    speed: into,
                });
            }
        }
        let moved = (0..N).map(|i| pos[i].distance(start[i])).fold(0., f32::max);
        still = if moved < 0.004 { still + 1 } else { 0 };
        // The top of a flight straight up is not rest, and it lands late.
        let settled = still >= 6 && tick > if blow.skyward { 70 } else { 12 };
        if settled || tick >= if blow.skyward { FRAMES - 1 } else { SLEEP_TICK } {
            rest_tick = tick;
            prev = pos;
        }
        frames.push(pos);
    }
    Trajectory {
        frames,
        impacts,
        blow,
        seed,
        #[cfg(test)]
        rest: rest_tick,
    }
}

fn collide(
    map: ArenaId,
    i: usize,
    from: Vec3,
    at: &mut Vec3,
    contact: &mut Option<(Vec3, f32)>,
    settle: bool,
) {
    let r = RADIUS[i];
    let delta = *at - from;
    if let Some((t, n)) = sweep(map, from, delta, r) {
        let travel = delta * t;
        let rest = delta - travel;
        let into = -(delta.dot(n)) / DT;
        let tangent = rest - n * rest.dot(n);
        *at = from + travel + n * 0.003 + tangent * 0.5;
        if contact.is_none() {
            *contact = Some((n, into.max(0.)));
        }
    }
    if settle {
        lift_out(map, at, r);
    }
}

/// The ground under a point: a downward sweep in sim space.
pub fn floor_at(map: ArenaId, p: Vec3) -> Option<f32> {
    let from = graphics(p) + Vec3::Y * 0.4;
    map.trace(from, Vec3::NEG_Y * 40., 0., 0.)
        .map(|(t, _)| from.y - 40. * t)
}

/// How different two poses are, in radians: how far each limb bone has turned in the
/// trunk's own frame, and how the trunk lies against the ground. Facing does not count.
#[cfg(test)]
pub fn pose_distance(a: &Joints, b: &Joints) -> f32 {
    let bones = |p: &Joints| -> Vec<Vec3> {
        let (up, left, fwd) = frame(p);
        let local = |v: Vec3| Vec3::new(v.dot(left), v.dot(up), v.dot(fwd)).normalize_or_zero();
        let mut out = vec![local(p[CROWN] - p[HEAD])];
        for s in 0..2 {
            for (x, y) in [
                (SHOULDER[s], ELBOW[s]),
                (ELBOW[s], WRIST[s]),
                (HIP[s], KNEE[s]),
                (KNEE[s], ANKLE[s]),
            ] {
                out.push(local(p[y] - p[x]));
            }
        }
        out
    };
    let lie = |p: &Joints| {
        let (up, _, fwd) = frame(p);
        [up.y.clamp(-1., 1.).asin(), fwd.y.clamp(-1., 1.).asin()]
    };
    let limbs: f32 = bones(a)
        .iter()
        .zip(bones(b))
        .map(|(x, y)| x.dot(y).clamp(-1., 1.).acos().powi(2))
        .sum();
    let trunk: f32 = lie(a)
        .iter()
        .zip(lie(b))
        .map(|(x, y)| (x - y).powi(2))
        .sum();
    (limbs + trunk).sqrt()
}

/// The shortest turn from `from` to the unit vector `to`; no turn for a zero-length bone.
fn arc(from: Vec3, to: Vec3) -> Quat {
    from.try_normalize()
        .filter(|_| to.is_normalized())
        .map_or(Quat::IDENTITY, |from| Quat::from_rotation_arc(from, to))
}

/// How a rig reads a skeleton: bones are found by name, and any may be missing.
pub struct Rig {
    nodes: Vec<Mat4>,
    parent: Vec<Option<usize>>,
    hips: usize,
    chest: Option<usize>,
    head: Option<usize>,
    /// Upper, lower and optional tip node for each arm, then each leg.
    limbs: [Option<(usize, usize, Option<usize>)>; 4],
    to_model: Mat4,
}

impl Rig {
    /// `nodes` is the model-space pose of every node in the stance the rider held at the
    /// hit; `to_model` takes world metres back into the asset's own space.
    pub fn new(
        asset: &character_render::CharacterAsset,
        nodes: Vec<Mat4>,
        to_model: Mat4,
    ) -> Option<Self> {
        let find = |name: &str| asset.node_index(name);
        let pair = |upper: &str, lower: &str, tip: Option<&str>| {
            Some((find(upper)?, find(lower)?, tip.and_then(find)))
        };
        Some(Self {
            hips: find("hips")?,
            chest: find("chest"),
            head: find("head"),
            limbs: [
                pair("arm.L", "forearm.L", Some("hand.L")),
                pair("arm.R", "forearm.R", Some("hand.R")),
                pair("thigh.L", "shin.L", None),
                pair("thigh.R", "shin.R", None),
            ],
            parent: (0..asset.node_count())
                .map(|n| asset.node_parent(n))
                .collect(),
            nodes,
            to_model,
        })
    }

    /// Model-space transforms of every node with the skeleton `p` imposed on the stance.
    pub fn pose(&self, p: &Joints) -> Vec<Mat4> {
        let at = |n: usize| self.nodes[n].w_axis.truncate();
        let hips = at(self.hips);
        let pelvis = self.to_model.transform_point3(p[PELVIS]);
        // Torso: one rigid turn from the stance's own axes to the skeleton's.
        let clip_up = [self.chest, self.head]
            .into_iter()
            .flatten()
            .map(|n| at(n) - hips)
            .find(|v| v.length() > 1e-4)
            .unwrap_or(Vec3::Y);
        let side = match (self.limbs[0], self.limbs[1]) {
            (Some(l), Some(r)) => at(l.0) - at(r.0),
            _ => Vec3::X,
        };
        let axes = |up: Vec3, side: Vec3| {
            let up = up.try_normalize().unwrap_or(Vec3::Y);
            let left = (side - up * side.dot(up))
                .try_normalize()
                .unwrap_or_else(|| up.any_orthonormal_vector());
            Mat3::from_cols(left, up, left.cross(up))
        };
        let (up, left, fwd) = frame(p);
        let turn =
            Quat::from_mat3(&(Mat3::from_cols(left, up, fwd) * axes(clip_up, side).transpose()));
        let place = |n: usize, rotation: Quat, position: Vec3| {
            let (scale, clip, _) = self.nodes[n].to_scale_rotation_translation();
            Mat4::from_scale_rotation_translation(scale, rotation * clip, position)
        };
        let carried = |n: usize| pelvis + turn * (at(n) - hips);
        let mut posed: Vec<Option<Mat4>> = vec![None; self.nodes.len()];
        posed[self.hips] = Some(place(self.hips, turn, pelvis));
        if let Some(c) = self.chest {
            posed[c] = Some(place(c, turn, carried(c)));
        }
        if let Some(h) = self.head {
            let pivot = carried(h);
            let (_, clip, _) = self.nodes[h].to_scale_rotation_translation();
            let along = turn * (clip * Vec3::Y);
            let want = (p[CROWN] - p[HEAD]).try_normalize().unwrap_or(Vec3::Y);
            posed[h] = Some(place(h, arc(along, want) * turn, pivot));
        }
        for (k, limb) in self.limbs.iter().enumerate() {
            let Some((upper, lower, tip)) = *limb else {
                continue;
            };
            let s = k % 2;
            let (a, b, c) = if k < 2 {
                (SHOULDER[s], ELBOW[s], WRIST[s])
            } else {
                (HIP[s], KNEE[s], ANKLE[s])
            };
            let root = carried(upper);
            let first = at(lower) - at(upper);
            let end = tip.map_or(at(lower) + first, at);
            let second = end - at(lower);
            let d1 = (p[b] - p[a]).try_normalize().unwrap_or(Vec3::NEG_Y);
            let d2 = (p[c] - p[b]).try_normalize().unwrap_or(Vec3::NEG_Y);
            let turn1 = arc(turn * first, d1) * turn;
            let elbow = root + d1 * first.length();
            let turn2 = arc(turn1 * second, d2) * turn1;
            posed[upper] = Some(place(upper, turn1, root));
            posed[lower] = Some(place(lower, turn2, elbow));
            if let Some(t) = tip {
                posed[t] = Some(place(t, turn2, elbow + d2 * second.length()));
            }
        }
        // Whatever hangs from a posed node, and anything the skeleton does not name, follows
        // the nearest posed ancestor.
        let mut delta: Vec<Option<Mat4>> = vec![None; self.nodes.len()];
        fn resolve(
            rig: &Rig,
            n: usize,
            posed: &[Option<Mat4>],
            delta: &mut Vec<Option<Mat4>>,
        ) -> Mat4 {
            if let Some(d) = delta[n] {
                return d;
            }
            let d = match (posed[n], rig.parent[n]) {
                (Some(m), _) => m * rig.nodes[n].inverse(),
                (None, Some(parent)) => resolve(rig, parent, posed, delta),
                (None, None) => Mat4::IDENTITY,
            };
            delta[n] = Some(d);
            d
        }
        (0..self.nodes.len())
            .map(|n| {
                posed[n].unwrap_or_else(|| resolve(self, n, &posed, &mut delta) * self.nodes[n])
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(weapon: Weapon, speed: f32, seed: u64) -> Trajectory {
        run_toward(weapon, speed, seed, 1.0, 0.6_f32.atan2(0.8))
    }
    /// A fall on open ground: the jockey faces `heading` and the blow pushes toward `angle`.
    fn run_toward(weapon: Weapon, speed: f32, seed: u64, heading: f32, angle: f32) -> Trajectory {
        simulate(
            ArenaId::Coop,
            graphics(Vec3::new(0., 0.001, -39.)),
            heading,
            Vec3::new(heading.sin(), 0., heading.cos()) * speed,
            Blow {
                weapon: Some(weapon),
                dir: Vec3::new(angle.sin(), 0., angle.cos()),
                skyward: false,
            },
            seed,
        )
    }
    #[test]
    fn a_charged_joust_throws_the_rider_straight_up_and_back_down() {
        let blow = Blow {
            weapon: Some(Weapon::Peck),
            dir: Vec3::X,
            skyward: true,
        };
        let feet = Vec3::new(0., 0., -18.);
        let t = simulate(ArenaId::Coop, feet, 0., Vec3::Z * 20., blow, 3);
        let high = (0..FRAMES)
            .map(|age| t.at(age)[PELVIS].y)
            .fold(0_f32, f32::max);
        let last = t.at(FRAMES - 1)[PELVIS];
        assert!(high > 3.8, "{high}");
        let before = t.at(FRAMES - 8)[PELVIS];
        assert!(
            last.y < 1.3 && (last - feet).with_y(0.).length() < 3.,
            "{before} {last} {high}"
        );
    }

    fn travel(t: &Trajectory) -> f32 {
        t.at(0)[PELVIS]
            .with_y(0.)
            .distance(t.settled()[PELVIS].with_y(0.))
    }

    #[test]
    fn the_same_seed_gives_the_same_pose() {
        let a = run(Weapon::Egg, 3., 77);
        let b = run(Weapon::Egg, 3., 77);
        assert_eq!(a.settled(), b.settled());
        for age in [0, 9, 31, 60] {
            assert_eq!(a.at(age), b.at(age));
        }
        let started = std::time::Instant::now();
        let c = run(Weapon::Egg, 3., 78);
        println!(
            "one fall: {:?}, rest tick {}, {} impacts",
            started.elapsed(),
            c.rest,
            c.impacts.len()
        );
        assert!(pose_distance(a.settled(), c.settled()) > 0.1);
    }

    #[test]
    fn thirty_two_deaths_settle_into_eight_distinct_poses() {
        let weapons = [Weapon::Egg, Weapon::Laser, Weapon::Zap, Weapon::Sling];
        let mut clusters: Vec<Joints> = Vec::new();
        for (k, weapon) in weapons.into_iter().enumerate() {
            for s in 0..8 {
                let (k, s) = (k as f32, s as f32);
                let t = run_toward(
                    weapon,
                    1. + s * 0.8,
                    1000 * k as u64 + s as u64,
                    0.9 * s + k,
                    1.3 * s + 2. * k,
                );
                assert!(t.rest < 105);
                let pose = *t.settled();
                if clusters.iter().all(|c| pose_distance(c, &pose) > 0.5) {
                    clusters.push(pose);
                }
            }
        }
        println!("{} distinct poses of 32", clusters.len());
        assert!(
            clusters.len() >= 8,
            "only {} distinct poses",
            clusters.len()
        );
    }

    #[test]
    fn eggs_and_zaps_throw_three_times_further_than_the_slingshot() {
        for speed in [0., 3., 6.] {
            let mean = |weapons: &[Weapon]| {
                let mut total = 0.;
                let mut count = 0.;
                for &w in weapons {
                    for s in 0..8 {
                        total += travel(&run(w, speed, 40 + s));
                        count += 1.;
                    }
                }
                total / count
            };
            let big = mean(&[Weapon::Egg, Weapon::Zap]);
            let small = mean(&[Weapon::Sling]);
            println!("speed {speed}: big {big:.2} small {small:.2}");
            assert!(
                big >= 3. * small,
                "{speed} m/s: {big:.2} m against {small:.2} m"
            );
        }
    }

    #[test]
    fn nothing_sinks_through_the_floor_and_the_body_comes_to_rest() {
        for map in ArenaId::ALL {
            for (k, w) in [Weapon::Egg, Weapon::Laser, Weapon::Peck, Weapon::Sling]
                .into_iter()
                .enumerate()
            {
                for s in 0..6 {
                    let start = match map {
                        ArenaId::Coop | ArenaId::CoopXl => map.scale_xz(Vec3::new(0., 0.001, -39.)),
                        ArenaId::RedGorge => Vec3::new(27.71, 0.782, -39.568),
                        ArenaId::Thornwatch => Vec3::new(-25.481, 0.001, -28.519),
                        ArenaId::Clover => Vec3::new(72., 0.001, 22.),
                        ArenaId::Serpent => Vec3::new(20., 0.001, 90.),
                        ArenaId::Quarry => Vec3::new(0., 0.001, 50.),
                        ArenaId::Polder => Vec3::new(60., 0.001, 30.),
                        ArenaId::Cinder => Vec3::new(24., 0.001, -6.),
                        ArenaId::CoopOval | ArenaId::Glacier | ArenaId::Flyover | ArenaId::Mesa => {
                            map.spec().unwrap().starts[0].at + Vec3::Y * 0.001
                        }
                        ArenaId::Gallery | ArenaId::GorgeRun | ArenaId::Narrows => unreachable!(),
                    };
                    let t = simulate(
                        map,
                        graphics(start),
                        s as f32,
                        Vec3::ZERO,
                        Blow {
                            skyward: false,
                            weapon: Some(w),
                            dir: Vec3::new(1., 0., 0.3 * s as f32).normalize(),
                        },
                        7 * s + k as u64,
                    );
                    assert!(t.rest < 105);
                    for age in 0..FRAMES {
                        for (i, p) in t.at(age).iter().enumerate() {
                            let floor = floor_at(map, *p).expect("a floor under every joint");
                            assert!(
                                p.y >= floor - 0.05,
                                "{map:?} {w:?} {s}: {} at {age}",
                                p.y - floor
                            );
                            // Nor does any joint end up inside cover.
                            let mut bottom = graphics(*p) - Vec3::Y * RADIUS[i];
                            let before = bottom;
                            let mut scratch = Vec3::ZERO;
                            map.separate(&mut bottom, &mut scratch, RADIUS[i], 2. * RADIUS[i]);
                            assert!(
                                bottom.distance(before) < 0.05,
                                "{map:?} {w:?} {s}: joint {i} inside cover at {age}"
                            );
                        }
                    }
                    assert_eq!(t.at(t.rest), t.settled());
                }
            }
        }
    }

    #[test]
    fn every_rig_keeps_its_bone_lengths_whatever_the_pose() {
        use character_render::CharacterAsset;
        // The open checkout has only the club rig. A separately supplied rider pack adds its own.
        let mut rigs: Vec<(String, Vec<u8>)> = vec![(
            "club".into(),
            include_bytes!("../../../assets/club-rider/club.glb").to_vec(),
        )];
        if let Some(pack) = std::env::var_os("PECK_RIDER_PACK") {
            for entry in std::fs::read_dir(std::path::Path::new(&pack).join("riders")).unwrap() {
                let path = entry.unwrap().path();
                if path.extension().is_some_and(|e| e == "glb") {
                    let name = path.file_stem().unwrap().to_string_lossy().into_owned();
                    rigs.push((name, std::fs::read(&path).unwrap()));
                }
            }
        }
        for (name, bytes) in &rigs {
            let (asset, _) = CharacterAsset::load_bytes(bytes, 32).unwrap();
            let mut nodes = Vec::new();
            asset.model_space(&asset.rest_pose(), &mut nodes);
            let to_world = Mat4::from_scale(Vec3::splat(1.56)) * asset.fit;
            let rig = Rig::new(&asset, nodes.clone(), to_world.inverse()).unwrap();
            for seed in 0..6 {
                let t = run(Weapon::Egg, 2., seed);
                for age in [0, 20, 45, 119] {
                    let posed = rig.pose(t.at(age));
                    assert_eq!(posed.len(), nodes.len());
                    for (n, m) in posed.iter().enumerate() {
                        assert!(m.is_finite(), "{name} node {n}");
                        let Some(parent) = asset.node_parent(n).filter(|_| n != rig.hips) else {
                            continue;
                        };
                        // Joints that were joined stay joined at the same distance.
                        let was = nodes[n]
                            .w_axis
                            .truncate()
                            .distance(nodes[parent].w_axis.truncate());
                        let now = m
                            .w_axis
                            .truncate()
                            .distance(posed[parent].w_axis.truncate());
                        assert!(
                            (was - now).abs() < 1e-3,
                            "{name} node {n}: {was} against {now}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn limbs_never_fold_the_wrong_way() {
        for s in 0..16 {
            let t = run(
                if s % 2 == 0 {
                    Weapon::Egg
                } else {
                    Weapon::Laser
                },
                4.,
                s,
            );
            for age in 0..FRAMES {
                let p = t.at(age);
                let (_, _, fwd) = frame(p);
                for side in 0..2 {
                    let knee = p[KNEE[side]] - (p[HIP[side]] + p[ANKLE[side]]) * 0.5;
                    let elbow = p[ELBOW[side]] - (p[SHOULDER[side]] + p[WRIST[side]]) * 0.5;
                    assert!(
                        knee.dot(fwd) > -0.05,
                        "knee inverted at {age}: {} seed {s}",
                        knee.dot(fwd)
                    );
                    assert!(
                        elbow.dot(fwd) < 0.05,
                        "elbow inverted at {age}: {} seed {s}",
                        elbow.dot(fwd)
                    );
                }
            }
        }
    }
}
