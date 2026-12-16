//! The Zap Cannon of rules v71 in the arena: the chain it throws from rider
//! to rider, the barrel heating blue to orange to white with sparks and
//! smoke, the knocks it takes with wear (soot and dents, then tape, then
//! loose sparking wires, then a smoking wreck), and the wreck itself, thrown
//! away, sputtered out or blown up.
//!
//! It is all a picture of the snapshot: the heat and wear ride in the
//! charge byte ([`ZapGauge`]), the chain follows from where the riders are
//! ([`peck_session::zap_chain`]) and a wreck is an object of its own.
use super::super::{Vertex, graphics};
use super::{Flash, Ray};
use glam::{Mat4, Vec3};
use peck_session::{ArenaId, ObjectView, Snapshot, Weapon, ZapGauge, ZapWreck};
use std::f32::consts::TAU;

/// Where the barrel runs in the cannon model's own space: its axis height,
/// from the breech to the forks, and its radius.
const BARREL_Y: f32 = 0.42;
const BREECH_Z: f32 = -0.12;
const MUZZLE_Z: f32 = 0.84;
const BARREL_R: f32 = 0.075;

const SOOT: [f32; 3] = [0.1, 0.09, 0.08];
const DENT: [f32; 3] = [0.32, 0.33, 0.36];
const TAPE: [f32; 3] = [0.66, 0.67, 0.7];
const TAPE_EDGE: [f32; 3] = [0.5, 0.5, 0.53];
const WIRES: [[f32; 3]; 2] = [[0.85, 0.12, 0.08], [0.95, 0.78, 0.1]];
const SMOKE: [f32; 3] = [0.24, 0.23, 0.22];
const SMOKE_PALE: [f32; 3] = [0.46, 0.45, 0.44];
const ARC: [f32; 3] = [0.44, 0.20, 1.];
const ARC_SPARK: [f32; 3] = [0.30, 0.62, 1.];

/// A small integer hash in [0, 1).
fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 13;
    (h & 0xff_ffff) as f32 / 16_777_216.
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}

/// Sun-lit paint, double sided so a thin strip reads from either face.
fn paint(out: &mut Vec<Vertex>, [a, b, c, d]: [Vec3; 4], rgb: [f32; 3]) {
    for [p, q, r] in [[a, b, c], [c, d, a], [c, b, a], [a, d, c]] {
        let n = (q - p).cross(r - p).normalize_or_zero().to_array();
        for v in [p, q, r] {
            out.push(Vertex {
                crease: [255, 255, 255, 0],
                p: v.to_array(),
                n,
                rgb,
                kind: 4.,
            });
        }
    }
}

/// The barrel's colour at `heat` from 0 to 1: a cold blue, then orange,
/// then white hot.
pub(crate) fn heat_colour(heat: f32) -> [f32; 3] {
    let blue = [0.3, 0.45, 1.];
    let orange = [1., 0.45, 0.08];
    let white = [1., 0.95, 0.85];
    if heat < 0.5 {
        mix(blue, orange, heat / 0.5)
    } else {
        mix(orange, white, (heat - 0.5) / 0.5)
    }
}

/// A point on the barrel's skin, in model space: `z` along it, `turn`
/// radians round it from the top, `lift` out from the skin.
fn skin(z: f32, turn: f32, lift: f32) -> Vec3 {
    let r = BARREL_R + lift;
    Vec3::new(turn.sin() * r, BARREL_Y + turn.cos() * r, z)
}

/// A patch on the barrel from `z0` to `z1` and `t0` to `t1` round it, a
/// hair off the skin.
fn band(
    out: &mut Vec<Vertex>,
    gun: Mat4,
    (z0, z1): (f32, f32),
    (t0, t1): (f32, f32),
    rgb: [f32; 3],
) {
    const STEPS: u32 = 3;
    for k in 0..STEPS {
        let a = t0 + (t1 - t0) * k as f32 / STEPS as f32;
        let b = t0 + (t1 - t0) * (k + 1) as f32 / STEPS as f32;
        let p = |z, t| gun.transform_point3(skin(z, t, 0.006));
        paint(out, [p(z0, a), p(z0, b), p(z1, b), p(z1, a)], rgb);
    }
}

/// The knocks of `wear` on a held cannon placed by `gun`: soot and dents
/// from the first use, tape from the second, loose wires that spark from
/// the third, and a blackened, smoking wreck at the last.
pub(in crate::scene) fn wear(
    out: &mut Vec<Vertex>,
    flashes: &mut Vec<Flash>,
    gun: Mat4,
    wear: u8,
    tick: u32,
) {
    if wear == 0 {
        return;
    }
    // Soot round the muzzle and along the top, more of it as it wears.
    let soot = (0.12 + 0.08 * f32::from(wear)).min(0.5);
    band(out, gun, (MUZZLE_Z - soot, MUZZLE_Z), (-1.2, 1.2), SOOT);
    for k in 0..u32::from(wear) * 2 {
        let z = BREECH_Z + (MUZZLE_Z - BREECH_Z) * hash(k, 3);
        let t = (hash(k, 7) - 0.5) * 3.6;
        band(
            out,
            gun,
            (z, z + 0.05),
            (t, t + 0.35),
            if k % 2 == 0 { DENT } else { SOOT },
        );
    }
    if wear >= 2 {
        // Silver tape wound round where it split.
        for (k, z) in [0.22_f32, 0.5].into_iter().enumerate() {
            if k == 1 && wear < 3 {
                break;
            }
            band(out, gun, (z, z + 0.07), (0., TAU), TAPE);
            band(out, gun, (z + 0.03, z + 0.035), (0., TAU), TAPE_EDGE);
        }
    }
    if wear >= 3 {
        // Two wires hanging loose under the barrel, swinging, spitting.
        for (k, colour) in WIRES.into_iter().enumerate() {
            let root = skin(0.32 + 0.14 * k as f32, std::f32::consts::PI, 0.);
            let sway = (tick as f32 * 0.21 + k as f32 * 2.).sin() * 0.03;
            let mut last = root;
            for step in 1..=4 {
                let s = step as f32 / 4.;
                let next = root
                    + Vec3::new(
                        sway * s + 0.02 * k as f32,
                        -0.13 * s - 0.03 * s * s,
                        0.05 * s,
                    );
                let side = Vec3::X * 0.006;
                let [a, b] = [last, next].map(|p| gun.transform_point3(p));
                let w = gun.transform_vector3(side);
                paint(out, [a - w, a + w, b + w, b - w], colour);
                last = next;
            }
            if (tick / 5 + k as u32 * 3).is_multiple_of(4) {
                flashes.push(Flash::flare(
                    gun.transform_point3(last),
                    [0.6, 0.8, 1.],
                    3.,
                    0.04,
                    0.9,
                ));
            }
        }
    }
    if wear >= 4 {
        band(out, gun, (BREECH_Z, MUZZLE_Z), (1.6, 2.6), SOOT);
        band(out, gun, (BREECH_Z, MUZZLE_Z), (-2.6, -1.6), SOOT);
    }
}

/// Puffs of smoke rising from `at`, `count` of them, `size` across.
fn smoke(out: &mut Vec<Vertex>, at: Vec3, count: u32, size: f32, tick: u32, seed: u32) {
    for k in 0..count {
        let life = 48;
        let age = (tick + k * 13 + seed) % life;
        let t = age as f32 / life as f32;
        let drift = Vec3::new(hash(k, seed) - 0.5, 0., hash(seed, k) - 0.5) * 0.5 * t;
        let centre = at + Vec3::Y * (0.05 + 0.9 * t) + drift;
        let r = size * (0.4 + 1.2 * t) * (1. - t * t);
        let colour = mix(SMOKE, SMOKE_PALE, t);
        let turn = hash(k, 31) * TAU + t;
        let (s, c) = turn.sin_cos();
        let x = Vec3::new(c, 0., s) * r;
        let z = Vec3::new(-s, 0., c) * r;
        let y = Vec3::Y * r;
        paint(
            out,
            [
                centre - x - y,
                centre + x - y,
                centre + x + y,
                centre - x + y,
            ],
            colour,
        );
        paint(
            out,
            [
                centre - z - y,
                centre + z - y,
                centre + z + y,
                centre - z + y,
            ],
            colour,
        );
    }
}

/// How brightly the barrel's metal itself glows at `heat`: nothing while
/// cool, then rising steeply to white-hot.
pub(crate) fn glow_strength(heat: f32) -> f32 {
    let h = ((heat - 0.15) / 0.85).clamp(0., 1.);
    h * (0.5 + 2.6 * h)
}

/// The barrel's metal glowing in its heat colour, hottest toward the
/// muzzle, just over the skin and under any tape.
fn glow_sleeve(out: &mut Vec<Vertex>, gun: Mat4, heat: f32) {
    const RINGS: u32 = 5;
    const SIDES: u32 = 8;
    let strength = glow_strength(heat);
    let colour = heat_colour(heat);
    for k in 0..RINGS {
        let z0 = BREECH_Z + (MUZZLE_Z - BREECH_Z) * (0.25 + 0.75 * k as f32 / RINGS as f32);
        let z1 = BREECH_Z + (MUZZLE_Z - BREECH_Z) * (0.25 + 0.75 * (k + 1) as f32 / RINGS as f32);
        let hot = strength * (0.6 + 0.4 * (k + 1) as f32 / RINGS as f32);
        let rgb = colour.map(|c| c * hot);
        for j in 0..SIDES {
            let a = TAU * j as f32 / SIDES as f32;
            let b = TAU * (j + 1) as f32 / SIDES as f32;
            let p = |z, t| gun.transform_point3(skin(z, t, 0.003));
            paint(out, [p(z0, a), p(z0, b), p(z1, b), p(z1, a)], rgb);
        }
    }
}

/// A held cannon's heat, placed by `gun`: the barrel glowing blue to orange
/// to white, sparks off it once hot, and smoke when hotter or worn.
pub(in crate::scene) fn heat(
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    out: &mut Vec<Vertex>,
    gun: Mat4,
    gauge: ZapGauge,
    tick: u32,
) {
    let h = gauge.heat();
    let scale = gun.x_axis.truncate().length();
    if h > 0.15 {
        glow_sleeve(out, gun, h);
    }
    if h > 0. {
        let colour = heat_colour(h);
        for k in 0..4 {
            let z = BREECH_Z + (MUZZLE_Z - BREECH_Z) * (0.2 + 0.25 * k as f32);
            flashes.push(Flash {
                centre: gun.transform_point3(Vec3::new(0., BARREL_Y, z)),
                radius: (0.07 + 0.08 * h) * scale,
                strength: 0.25 + 0.75 * h,
                color: colour,
                glow: 0.8 + 3. * h * h,
                flare: false,
            });
        }
    }
    if h > 0.55 {
        let count = ((h - 0.55) / 0.45 * 7.).ceil() as u32;
        for k in 0..count {
            let seed = tick / 3 + k * 17;
            let z = BREECH_Z + (MUZZLE_Z - BREECH_Z) * hash(seed, 1);
            let turn = (hash(seed, 2) - 0.5) * 2.4;
            let from = skin(z, turn, 0.);
            let out_dir = (from - Vec3::new(0., BARREL_Y, z)).normalize_or_zero()
                + Vec3::Y * 0.6
                + Vec3::Z * (hash(seed, 3) - 0.5);
            let length = 0.08 + 0.12 * hash(seed, 4);
            rays.push(
                Ray::new(
                    gun.transform_point3(from),
                    gun.transform_point3(from + out_dir * length),
                    [1., 0.7, 0.3],
                    0.008,
                    0.9,
                )
                .glow(2.6),
            );
        }
    }
    let smoking = (h > 0.72) as u32 * 3 + if gauge.wear >= 4 { 2 } else { 0 };
    if smoking > 0 {
        smoke(
            out,
            gun.transform_point3(skin(MUZZLE_Z - 0.2, 0., 0.02)),
            smoking,
            0.05 * scale / 0.62,
            tick,
            7,
        );
    }
}

/// The chain of every arcing Zap Cannon (v71) this tick, game space: the
/// shooter's mark first, then each rider the arc jumps on to. An arc that
/// found nobody comes back to its shooter: a chain of one at the shooter.
pub(crate) fn chains(s: &Snapshot, map: ArenaId) -> Vec<Vec<Vec3>> {
    if !peck_session::Balance::at(s.version).zap_heats() {
        return Vec::new();
    }
    let me = peck_session::Remote::from_rider(s.id, s.own, s.tick);
    let riders: Vec<_> = s
        .others
        .iter()
        .filter(|r| r.id != s.id)
        .chain([&me])
        .collect();
    let chest = |r: &peck_session::Remote| r.position() + Vec3::Y * 1.3;
    riders
        .iter()
        .filter(|r| {
            r.weapon == Weapon::Zap
                && r.held == Weapon::Zap
                && r.last_shot != 0
                && s.tick.saturating_sub(r.last_shot) < 8
        })
        .filter_map(|shooter| {
            let end = peck_session::unpack(shooter.end);
            if end.distance(shooter.position()) < 2.2 {
                return Some(vec![chest(shooter)]);
            }
            // The beam's mark may be on foot; the chain jumps on only to
            // riders in the saddle.
            let first = riders
                .iter()
                .filter(|v| v.id != shooter.id && v.hp > 0)
                .map(|v| (v.id, chest(v)))
                .find(|v| v.1.distance(end) < 2.2)?;
            let mounted: Vec<(u64, Vec3)> = riders
                .iter()
                .filter(|v| v.id != shooter.id && v.id != first.0 && v.mounted && v.hp > 0)
                .map(|v| (v.id, chest(v)))
                .collect();
            let chain = peck_session::zap_chain(first, &mounted, |a, b| !map.occluded(a, b));
            Some(chain.into_iter().map(|(_, at)| at).collect())
        })
        .collect()
}

/// The crackling links of a chain (graphics space) from its first rider on.
pub(in crate::scene) fn links(
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    chain: &[Vec3],
    tick: u32,
) {
    for (n, pair) in chain.windows(2).enumerate() {
        let (start, end) = (pair[0], pair[1]);
        let axis = end - start;
        let reach = axis.length();
        if reach < 0.05 {
            continue;
        }
        // Each link fainter than the one before, as it bites less.
        let power = peck_session::ZAP_CHAIN[(n + 1).min(3)];
        let side = axis.normalize().any_orthonormal_vector();
        let up = axis.normalize().cross(side);
        let count = ((reach / 1.2).ceil() as u32).clamp(4, 14);
        let mut last = start;
        for k in 1..=count {
            let t = k as f32 / count as f32;
            let phase = k as f32 * 7.13 + (tick / 2) as f32 * 5.3 + n as f32;
            let bend = (std::f32::consts::PI * t).sin() * reach.min(12.) * 0.06;
            let next = start
                + axis * t
                + Vec3::Y * (std::f32::consts::PI * t).sin() * 0.6
                + (side * phase.sin() + up * (phase * 1.61).cos()) * bend;
            rays.push(Ray::new(last, next, ARC, 0.04, power).glow(3.2));
            if k % 2 == 0 && k < count {
                let fork = next + (next - last) * 0.5 + up * bend;
                rays.push(Ray::new(next, fork, ARC_SPARK, 0.012, 0.6 * power).glow(2.4));
            }
            last = next;
        }
        flashes.push(Flash::flare(end, [0.45, 0.6, 1.], 3. * power, 0.25, power));
    }
}

/// How far through its toss a thrown wreck is, 0 to 1, and how long it
/// takes, ticks.
const TOSS_TICKS: f32 = 24.;
pub(crate) fn toss(o: &ObjectView) -> f32 {
    let age = peck_session::ZAP_WRECK_TICKS.saturating_sub(u32::from(o.life_left)) as f32;
    (age / TOSS_TICKS).min(1.)
}

/// Where a wreck is drawn (graphics space), and how far it has tumbled:
/// a thrown one arcs from the rider's hand to where it lands.
pub(crate) fn wreck_place(o: &ObjectView) -> (Vec3, f32) {
    let at = graphics(peck_session::unpack(o.xyz));
    let (how, _) = ZapWreck::from_yaw(o.yaw);
    if how != ZapWreck::Thrown {
        return (at, 1.6);
    }
    let t = toss(o);
    let flight = graphics(Vec3::from(o.velocity.map(f32::from))).with_y(0.) * 0.4;
    let from = at - flight + Vec3::Y * 1.2;
    let arc = Vec3::Y * (std::f32::consts::PI * t).sin() * 0.6;
    (from.lerp(at, t) + arc, 1.6 * t + 4. * t * (1. - t))
}

/// The fire, sparks and smoke of a wreck: a flash and a shower of debris
/// for one that blew up, a fizzle for one that sputtered out, a puff of
/// dust as a thrown one lands; then it smokes where it lies.
pub(in crate::scene) fn wreck(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    o: &ObjectView,
    tick: u32,
) {
    let (at, _) = wreck_place(o);
    let (how, worn) = ZapWreck::from_yaw(o.yaw);
    let age = peck_session::ZAP_WRECK_TICKS.saturating_sub(u32::from(o.life_left));
    let fade = f32::from(o.life_left) / peck_session::ZAP_WRECK_TICKS as f32;
    if how == ZapWreck::Exploded {
        bang(out, at + Vec3::Y * 1.2, age, o.id);
        smoke_ring(out, at + Vec3::Y * 1.2, age, o.id);
    }
    match how {
        ZapWreck::Exploded if age < 30 => {
            let t = age as f32 / 30.;
            flashes.push(Flash::flare(
                at + Vec3::Y * 1.2,
                heat_colour(1. - t * 0.6),
                6. * (1. - t),
                0.5 + 2.2 * t.sqrt(),
                1. - t,
            ));
            for k in 0..14 {
                let a = hash(o.id, k) * TAU;
                let up = 0.4 + hash(k, o.id) * 1.2;
                let dir = Vec3::new(a.cos(), up, a.sin()).normalize();
                let speed = 7. + 6. * hash(o.id ^ 9, k);
                let s = age as f32 / 60.;
                let head = at + Vec3::Y * 1.2 + dir * speed * s - Vec3::Y * 4.9 * s * s;
                let tail = head - dir * 0.25;
                rays.push(Ray::new(tail, head, [1., 0.6, 0.2], 0.02, 1. - t).glow(3.));
            }
        }
        ZapWreck::Sputtered if age < 40 => {
            for k in 0..(4 - age / 10) {
                let seed = age / 3 + k * 5;
                let from = at + Vec3::Y * 0.2;
                let to = from
                    + Vec3::new(
                        hash(seed, 1) - 0.5,
                        0.5 + hash(seed, 2),
                        hash(seed, 3) - 0.5,
                    ) * 0.35;
                rays.push(Ray::new(from, to, ARC_SPARK, 0.01, 0.8).glow(2.5));
            }
        }
        ZapWreck::Thrown => {
            let landed = age as f32 >= TOSS_TICKS;
            if landed && (age as f32) < TOSS_TICKS + 20. {
                smoke(out, at, 4, 0.12, age * 3, o.id);
            }
        }
        _ => {}
    }
    let puffs = match how {
        ZapWreck::Exploded => 5,
        ZapWreck::Sputtered => 3,
        ZapWreck::Thrown => u32::from(worn.min(4)) / 2 + 1,
    };
    smoke(
        out,
        at + Vec3::Y * 0.15,
        puffs,
        0.09 * (0.4 + 0.6 * fade),
        tick,
        o.id,
    );
}

/// How big a cartoon bang is `age` ticks after it went off, 0 to 1: it
/// pops out at once, holds a beat and snaps away.
pub(crate) fn bang_size(age: u32) -> f32 {
    match age {
        0..3 => 0.45 + 0.25 * age as f32,
        3..10 => 1.2 - 0.03 * (age - 3) as f32,
        10..16 => 1. - (age - 10) as f32 / 6.,
        _ => 0.,
    }
}

/// A cartoon BANG: a jagged burst of spikes, white-hot in the middle and
/// orange at the tips.
fn bang(out: &mut Vec<Vertex>, at: Vec3, age: u32, seed: u32) {
    let size = bang_size(age);
    if size <= 0. {
        return;
    }
    const CORE: [f32; 3] = [3., 2.8, 1.8];
    const TIP: [f32; 3] = [2.6, 1.0, 0.15];
    for k in 0..18 {
        // Spread over the sphere, jittered, long and short in turn.
        let y = 1. - 2. * (k as f32 + 0.5) / 18.;
        let a = k as f32 * 2.399 + hash(seed, k) * 0.5;
        let r = (1. - y * y).sqrt();
        let dir = Vec3::new(a.cos() * r, y * 0.8, a.sin() * r).normalize();
        let long = if k % 2 == 0 { 1.5 } else { 0.95 } * (0.85 + 0.3 * hash(k, seed));
        let tip = at + dir * long * size;
        let side = dir.any_orthonormal_vector() * 0.22 * size;
        let up = dir.cross(side);
        let root = at + dir * 0.25 * size;
        for (p, q) in [(side, up), (up, -side), (-side, -up), (-up, side)] {
            paint(out, [root + p, root + q, tip, tip], mix(CORE, TIP, 0.6));
        }
    }
    // The hot puffy middle.
    for k in 0..6 {
        let a = TAU * k as f32 / 6.;
        let c = at + Vec3::new(a.cos(), (k % 2) as f32 - 0.5, a.sin()) * 0.25 * size;
        let r = 0.38 * size;
        paint(
            out,
            [
                c - Vec3::X * r,
                c - Vec3::Y * r,
                c + Vec3::X * r,
                c + Vec3::Y * r,
            ],
            CORE,
        );
        paint(
            out,
            [
                c - Vec3::Z * r,
                c - Vec3::Y * r,
                c + Vec3::Z * r,
                c + Vec3::Y * r,
            ],
            CORE,
        );
    }
}

/// The smoke ring a bang leaves `age` ticks on: a fat grey hoop rolling out
/// and up, thinning as it goes.
fn smoke_ring(out: &mut Vec<Vertex>, at: Vec3, age: u32, seed: u32) {
    const RING_TICKS: u32 = 110;
    if !(6..RING_TICKS).contains(&age) {
        return;
    }
    let t = (age - 6) as f32 / (RING_TICKS - 6) as f32;
    let reach = 0.5 + 2.6 * (1. - (1. - t).powi(3));
    let centre = at + Vec3::Y * (0.2 + 1.4 * t);
    let puff = 0.32 * (1. - t * t) + 0.05;
    let colour = mix(SMOKE, SMOKE_PALE, t);
    for k in 0..16 {
        let a = TAU * k as f32 / 16. + t * 0.6;
        let roll = t * 9. + hash(seed, k) * TAU;
        let c =
            centre + Vec3::new(a.cos(), 0., a.sin()) * reach + Vec3::Y * roll.sin() * puff * 0.3;
        let r = puff * (0.8 + 0.4 * hash(k, seed));
        let (x, z) = (
            Vec3::new(a.cos(), 0., a.sin()) * r,
            Vec3::new(-a.sin(), 0., a.cos()) * r,
        );
        let y = Vec3::Y * r;
        paint(out, [c - x - y, c + x - y, c + x + y, c - x + y], colour);
        paint(out, [c - z - y, c + z - y, c + z + y, c - z + y], colour);
        paint(out, [c - x - z, c + x - z, c + x + z, c - x + z], colour);
    }
}

#[cfg(test)]
mod bang_tests {
    use super::*;

    #[test]
    fn a_bang_pops_out_big_then_snaps_away() {
        assert!(bang_size(0) > 0.3);
        assert!(bang_size(4) > 1.);
        assert!(bang_size(12) < bang_size(5));
        assert_eq!(bang_size(16), 0.);
        assert_eq!(bang_size(200), 0.);
    }

    #[test]
    fn the_barrel_glows_only_once_warm_and_most_when_white_hot() {
        assert_eq!(glow_strength(0.1), 0.);
        assert!(glow_strength(0.5) > 0.);
        assert!(glow_strength(1.) > 2. * glow_strength(0.5));
    }
}
