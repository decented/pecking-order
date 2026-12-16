//! The Golden Goose (rules v71), drawn: the big golden egg swinging under a
//! striped parachute and then glowing in a column of light where it lands;
//! the giant egg hugged by its carrier; the stream of eggs the bird lays,
//! each plopping out, wobbling and cracking; the fluffy golden chicks that
//! scurry about with laser eyes, burst into feathers when popped and run
//! off flapping their tiny wings when their time is up.
//!
//! Everything comes from the snapshot's [`GoldenEggView`] and [`Brood`]
//! objects; the brood's eggs, chicks and lasers are derived with the rules'
//! own code. A little [`Memory`] remembers what the wire does not say: when
//! a chick popped, and which scattering chicks have gone from view.
use super::super::{Vertex, beam, graphics, quad, tri};
use super::{Flash, Ray};
use glam::{Mat4, Vec3};
use peck_session::{
    ArenaId, Brood, CHICK_EVERY, ChickView, GoldenEggView, ObjectView, Snapshot, unpack,
};
use std::collections::{HashMap, HashSet};
use std::f32::consts::{PI, TAU};

const GOLD: [f32; 3] = [1.0, 0.70, 0.13];
const SHELL: [f32; 3] = [1.0, 0.72, 0.16];
const SHELL_INSIDE: [f32; 3] = [1.0, 0.96, 0.86];
const CRACK: [f32; 3] = [0.25, 0.14, 0.03];
const FLUFF: [f32; 3] = [1.0, 0.68, 0.1];
const FLUFF_LIGHT: [f32; 3] = [1.0, 0.8, 0.34];
const ORANGE: [f32; 3] = [1.0, 0.45, 0.08];
const EYE_WHITE: [f32; 3] = [1.0, 1.0, 1.0];
const PUPIL: [f32; 3] = [0.03, 0.03, 0.04];
const STRIPES: [[f32; 3]; 2] = [[0.95, 0.16, 0.12], [0.98, 0.95, 0.88]];
const LASER: [f32; 3] = [2.6, 0.1, 0.06];

/// How tall the big golden egg stands, metres.
pub(crate) const BIG_EGG: f32 = 1.5;
/// How tall each laid egg stands, metres.
const SMALL_EGG: f32 = 0.42;
/// Ticks a feather puff stays in the air.
const PUFF_TICKS: u32 = 54;
/// Ticks the shell of a hatched egg flies before it is gone.
const SHARD_TICKS: u32 = 34;
/// How far a scattering chick runs before it is let go, metres.
const SCATTER_REACH: f32 = 25.;

/// A small integer hash in [0, 1).
fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b1) ^ b.wrapping_mul(0x85eb_ca77);
    h ^= h >> 15;
    h = h.wrapping_mul(0x2c1b_3c6d);
    h ^= h >> 12;
    (h & 0xffff) as f32 / 65536.
}

/// Gold that looks polished: lit from a fixed key with a hot highlight, on
/// top of the scene's own light.
pub(crate) fn shine(base: [f32; 3], n: Vec3) -> [f32; 3] {
    let key = Vec3::new(0.45, 0.8, 0.4).normalize();
    let lit = n.dot(key).max(0.);
    let spec = lit.powi(14);
    let rim = (1. - n.y.abs()).powi(3) * 0.25;
    [
        base[0] * (0.9 + 0.5 * lit) + 1.4 * spec + rim,
        base[1] * (0.9 + 0.5 * lit) + 1.25 * spec + rim * 0.8,
        base[2] * (0.9 + 0.5 * lit) + 0.8 * spec + rim * 0.3,
    ]
}

/// The egg's profile: its radius out of its half-height at `y` from -1 at
/// the bottom to 1 at the top, plumper below.
pub(crate) fn egg_radius(y: f32) -> f32 {
    let y = y.clamp(-1., 1.);
    (1. - y * y).max(0.).sqrt() * (1. - 0.16 * y) * 0.78
}

/// An egg `height` tall standing on `frame`'s origin, its axis `frame`'s y.
/// `shade` colours each face by its normal.
fn egg(
    out: &mut Vec<Vertex>,
    frame: Mat4,
    height: f32,
    rings: usize,
    shade: impl Fn(Vec3) -> [f32; 3],
) {
    let sides = rings * 2;
    let half = height * 0.5;
    let point = |ring: usize, side: usize| {
        let y = -1. + 2. * ring as f32 / rings as f32;
        let a = TAU * side as f32 / sides as f32;
        let r = egg_radius(y) * half;
        frame.transform_point3(Vec3::new(a.cos() * r, half + y * half, a.sin() * r))
    };
    for ring in 0..rings {
        for side in 0..sides {
            let next = (side + 1) % sides;
            let p = [
                point(ring, side),
                point(ring, next),
                point(ring + 1, next),
                point(ring + 1, side),
            ];
            let n = (p[2] - p[0]).cross(p[1] - p[3]).normalize_or_zero();
            let colour = shade(n);
            quad(out, p, colour, 4.);
        }
    }
}

/// A ball `radius` across and `tall` high.
fn ball(
    out: &mut Vec<Vertex>,
    centre: Vec3,
    radius: f32,
    tall: f32,
    colour: [f32; 3],
    rings: usize,
) {
    let sides = rings * 2;
    let point = |ring: usize, side: usize| {
        let lat = PI * ring as f32 / rings as f32 - PI / 2.;
        let lon = TAU * side as f32 / sides as f32;
        centre
            + Vec3::new(
                lat.cos() * lon.cos() * radius,
                lat.sin() * tall,
                lat.cos() * lon.sin() * radius,
            )
    };
    for ring in 0..rings {
        for side in 0..sides {
            let next = (side + 1) % sides;
            quad(
                out,
                [
                    point(ring, side),
                    point(ring, next),
                    point(ring + 1, next),
                    point(ring + 1, side),
                ],
                colour,
                4.,
            );
        }
    }
}

/// A four-point twinkle: two crossed glowing strokes and a flare.
fn sparkle(rays: &mut Vec<Ray>, flashes: &mut Vec<Flash>, at: Vec3, size: f32, power: f32) {
    if power <= 0.01 {
        return;
    }
    for (a, b) in [(Vec3::X, Vec3::Y), (Vec3::Z, Vec3::Y)] {
        rays.push(Ray::new(at - a * size, at + a * size, [1.6, 1.4, 0.9], 0.006, power).glow(2.5));
        rays.push(Ray::new(at - b * size, at + b * size, [1.6, 1.4, 0.9], 0.006, power).glow(2.5));
    }
    flashes.push(Flash::flare(
        at,
        [1., 0.9, 0.6],
        2.2 * power,
        size * 0.7,
        power,
    ));
}

/// How a twinkle on a golden surface comes and goes: a quick glint about
/// once a second, staggered by `seed`.
pub(crate) fn twinkle(tick: u32, seed: u32) -> f32 {
    let period = 70 + seed % 23;
    let t = (tick + seed * 17) % period;
    if t < 14 {
        (PI * t as f32 / 14.).sin()
    } else {
        0.
    }
}

/// The parachute's sway at `tick`, radians about two axes.
pub(crate) fn sway(tick: u32) -> (f32, f32) {
    let t = tick as f32 / 60.;
    (0.16 * (t * 1.9).sin(), 0.09 * (t * 1.3 + 0.7).sin())
}

/// The big golden egg on `frame`: polished gold and a twinkle.
fn big_egg(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    frame: Mat4,
    height: f32,
    tick: u32,
    seed: u32,
) {
    egg(out, frame, height, 10, |n| shine(GOLD, n));
    for k in 0..2 {
        let glint = twinkle(tick, seed + k * 31);
        let a = 0.8 + 2.4 * k as f32 + hash(seed, k) * 0.6;
        let y = 0.55 + 0.18 * k as f32;
        let r = egg_radius(2. * y - 1.) * height * 0.5;
        let at = frame.transform_point3(Vec3::new(a.cos() * r, y * height, a.sin() * r));
        sparkle(rays, flashes, at, 0.18 * height / BIG_EGG, glint);
    }
}

/// The big golden egg: under its parachute while it falls, then on the
/// ground with a column of light over it. Carried, its carrier shows it.
pub(in crate::scene) fn golden_egg(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    o: &ObjectView,
    tick: u32,
) {
    let Some(view) = GoldenEggView::from_object(o) else {
        return;
    };
    if view.carrier.is_some() {
        return;
    }
    let at = graphics(view.pos);
    if view.parachute() {
        let (x, z) = sway(tick);
        let tilt = Mat4::from_rotation_z(x) * Mat4::from_rotation_x(z);
        // The egg hangs from the canopy and swings under it.
        let hang = at + Vec3::Y * BIG_EGG;
        let pivot = hang + Vec3::Y * 4.2;
        let swing = Mat4::from_translation(pivot) * tilt * Mat4::from_translation(-pivot);
        let frame = swing * Mat4::from_translation(at);
        big_egg(out, rays, flashes, frame, BIG_EGG, tick, view.id);
        parachute(
            out,
            rays,
            frame.transform_point3(Vec3::Y * BIG_EGG),
            pivot,
            tick,
        );
        return;
    }
    // Landed: a gentle rock and a column of golden light.
    let rock = 0.04 * (tick as f32 * 0.05).sin();
    let frame = Mat4::from_translation(at) * Mat4::from_rotation_z(rock);
    big_egg(out, rays, flashes, frame, BIG_EGG, tick, view.id);
    let pulse = 0.75 + 0.25 * (tick as f32 * 0.07).sin();
    rays.push(
        Ray::new(
            at + Vec3::Y * 0.2,
            at + Vec3::Y * 34.,
            [1.1, 0.8, 0.22],
            0.55,
            0.22 * pulse,
        )
        .glow(1.4),
    );
    rays.push(
        Ray::new(
            at + Vec3::Y * 0.4,
            at + Vec3::Y * 22.,
            [1.4, 1.1, 0.4],
            0.16,
            0.45 * pulse,
        )
        .glow(2.2),
    );
    // Motes drifting up the column.
    for k in 0..6 {
        let rise = ((tick as f32 / 60.) * 0.35 + hash(view.id, k)) % 1.;
        let a = TAU * hash(k, view.id) + tick as f32 * 0.02;
        let p = at + Vec3::new(a.cos() * 0.5, 0.6 + rise * 9., a.sin() * 0.5);
        flashes.push(Flash::flare(
            p,
            [1., 0.82, 0.35],
            1.6,
            0.12,
            (1. - rise) * pulse,
        ));
    }
    flashes.push(Flash::flare(
        at + Vec3::Y * 0.8,
        [1., 0.8, 0.25],
        1.4 * pulse,
        1.4,
        0.7 * pulse,
    ));
}

/// The striped canopy over `harness`, its apex near `pivot`, its lines down
/// to the harness on the egg's top.
fn parachute(out: &mut Vec<Vertex>, rays: &mut Vec<Ray>, harness: Vec3, pivot: Vec3, tick: u32) {
    const GORES: usize = 12;
    const RINGS: usize = 4;
    let breathe = 1. + 0.05 * (tick as f32 * 0.21).sin();
    let apex = pivot + Vec3::Y * 0.9;
    let (x, z) = sway(tick);
    // The canopy leans with the swing, the other way to the egg below.
    let lean = Vec3::new(-x, 0., z) * 1.5;
    let point = |ring: usize, gore: usize| {
        let lat = (ring as f32 / RINGS as f32) * 1.25;
        let a = TAU * gore as f32 / GORES as f32;
        let flutter = if ring == RINGS {
            0.08 * (tick as f32 * 0.6 + gore as f32 * 1.7).sin()
        } else {
            0.
        };
        let r = 2.6 * lat.sin() * breathe + flutter;
        let drop = 1.6 * (1. - lat.cos()) - flutter * 0.5;
        apex + Vec3::new(a.cos() * r, -drop, a.sin() * r) + lean * (ring as f32 / RINGS as f32)
    };
    for gore in 0..GORES {
        let next = (gore + 1) % GORES;
        let colour = STRIPES[gore % 2];
        for ring in 0..RINGS {
            let p = [
                point(ring, gore),
                point(ring + 1, gore),
                point(ring + 1, next),
                point(ring, next),
            ];
            quad(out, p, colour, 4.);
            let under = colour.map(|c| c * 0.62);
            quad(out, [p[3], p[2], p[1], p[0]], under, 4.);
        }
        if gore.is_multiple_of(2) {
            rays.push(
                Ray::new(point(RINGS, gore), harness, [0.85, 0.85, 0.8], 0.006, 0.55)
                    .beam(0., 1., 0.),
            );
        }
    }
}

/// The giant egg hugged by a carrier, standing `height` tall on `frame`,
/// and the golden glint over the bird carrying it.
pub(in crate::scene) fn hugged(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    frame: Mat4,
    height: f32,
    tick: u32,
    seed: u32,
) {
    big_egg(out, rays, flashes, frame, height, tick, seed);
}

/// A golden glint that runs along a carrier's bird from `beak` to `tail`
/// now and then, and a warm golden light on it.
pub(in crate::scene) fn glint(
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    beak: Vec3,
    tail: Vec3,
    tick: u32,
    seed: u32,
) {
    let mid = beak.lerp(tail, 0.5) + Vec3::Y * 0.2;
    flashes.push(Flash::flare(mid, [1., 0.78, 0.25], 1.1, 1.3, 0.5));
    let period = 95;
    let t = (tick + seed % 50) % period;
    if t < 24 {
        let u = t as f32 / 24.;
        let at = beak.lerp(tail, u) + Vec3::Y * (0.15 + 0.25 * (PI * u).sin());
        sparkle(rays, flashes, at, 0.16, (PI * u).sin());
    }
}

/// A laid egg's drop from under the tail and its bounce: how high it is off
/// the floor and how squashed (under 1) or stretched (over 1), `age` ticks
/// after it was laid.
pub(crate) fn plop(age: u32) -> (f32, f32) {
    const FALL: f32 = 9.;
    const BOUNCE: f32 = 13.;
    let a = age as f32;
    if a < FALL {
        let t = a / FALL;
        (0.85 * (1. - t * t), 1. + 0.12 * t)
    } else if a < FALL + 3. {
        (0., 0.72 + 0.09 * (a - FALL))
    } else if a < FALL + 3. + BOUNCE {
        let t = (a - FALL - 3.) / BOUNCE;
        (0.2 * (PI * t).sin(), 1. + 0.06 * (PI * t).sin())
    } else {
        (0., 1.)
    }
}

/// How far a laid egg leans, radians: the rules' wobble, and a shiver that
/// grows just before it cracks.
pub(crate) fn lean(wobble: f32, crack: f32, age: u32) -> f32 {
    let shiver = ((crack - 0.7) / 0.3).clamp(0., 1.);
    wobble * 0.8 + 0.28 * shiver * shiver * (age as f32 * 2.3).sin()
}

/// A chick's stride phase: a fast scurry, faster still when it scatters.
pub(crate) fn stride(age: u32, scattering: bool) -> f32 {
    age as f32 * if scattering { 1.25 } else { 0.85 }
}

/// How big a chick is as it tumbles out of its egg, 0 to 1 with an
/// overshoot.
pub(crate) fn hatch_grow(age: u32) -> f32 {
    let t = (age as f32 / 10.).min(1.);
    if t >= 1. {
        return 1.;
    }
    0.55 + 0.45 * t + 0.25 * (PI * t).sin()
}

/// Whether a scattering chick that has run `run` metres is still shown:
/// within [`SCATTER_REACH`] and short of the first wall, `wall` metres out.
pub(crate) fn scatter_shown(run: f32, wall: Option<f32>) -> bool {
    run < SCATTER_REACH && wall.is_none_or(|w| run < (w - 0.4).max(0.))
}

/// Who `brood`'s chicks may laser in `s`: every rider up but the owner's
/// side, as far as the viewer can tell it.
pub(crate) fn targets(s: &Snapshot, brood: &Brood) -> Vec<(u64, Vec3)> {
    let owner_side = s.id == brood.owner || s.allies.contains(&brood.owner);
    let mut riders: Vec<(u64, Vec3)> = s
        .others
        .iter()
        .filter(|r| r.hp > 0)
        .map(|r| (r.id, unpack(r.xyz)))
        .collect();
    if s.own.hp > 0 {
        riders.push((s.id, s.own.pos));
    }
    riders.retain(|&(id, _)| !(owner_side && (id == s.id || s.allies.contains(&id))));
    riders
}

/// What the eye can see, for letting scattered chicks go: the last frame's
/// view and projection.
#[derive(Clone, Copy)]
pub(in crate::scene) struct Sight(pub Mat4);
impl Sight {
    fn sees(&self, p: Vec3) -> bool {
        let c = self.0 * p.extend(1.);
        c.w > 0.05 && c.x.abs() < c.w * 1.05 && c.y.abs() < c.w * 1.05
    }
}

/// What the draw remembers between frames that the wire does not carry.
#[derive(Default)]
pub(crate) struct Memory {
    tick: u32,
    /// Each brood's popped chicks as last seen.
    popped: HashMap<u32, u16>,
    /// Feather puffs: where, the tick they burst and a seed.
    puffs: Vec<(Vec3, u32, u32)>,
    /// Scattering chicks let go: out of view, too far, or at a wall.
    gone: HashSet<(u32, u8)>,
}
impl Memory {
    fn age(&mut self, tick: u32) {
        if tick < self.tick || tick > self.tick + 600 {
            *self = Self::default();
        }
        self.tick = tick;
        self.puffs.retain(|p| tick.saturating_sub(p.1) < PUFF_TICKS);
    }
}

/// A laying: its eggs plopping and cracking, its chicks and their lasers.
pub(in crate::scene) fn brood(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    memory: &mut Memory,
    sight: Sight,
    o: &ObjectView,
    s: &Snapshot,
) {
    let Some(brood) = Brood::from_objects(o, &s.arena.objects, s.tick, s.version) else {
        return;
    };
    let map = s.arena.map;
    let tick = s.tick;
    memory.age(tick);
    for e in brood.eggs(map, tick) {
        let ahead = graphics(e.ahead);
        let age = tick - brood.laid(usize::from(e.index));
        let (lift, squash) = plop(age);
        let at = graphics(e.pos) + Vec3::Y * lift;
        let across = ahead.cross(Vec3::Y);
        let tilt = Mat4::from_axis_angle(across, lean(e.wobble, e.crack, age));
        let frame = Mat4::from_translation(at)
            * tilt
            * Mat4::from_scale(Vec3::new(1. / squash.sqrt(), squash, 1. / squash.sqrt()));
        let seed = u32::from(e.index) + o.id * 16;
        egg(out, frame, SMALL_EGG, 8, |n| shine(GOLD, n));
        if e.crack > 0.55 {
            cracks(out, frame, SMALL_EGG, (e.crack - 0.55) / 0.45, seed);
        }
    }
    // Shells flying off the newly hatched.
    for index in 0..peck_session::GOOSE_EGGS {
        let hatched = brood.hatched(index);
        if tick < hatched || tick >= hatched + SHARD_TICKS {
            continue;
        }
        if let Some(last) = brood.egg(map, index, hatched - 1) {
            shards(
                out,
                graphics(last.pos),
                tick - hatched,
                o.id * 16 + index as u32,
            );
        }
    }
    // Chicks popped since the last frame: a puff where each was.
    let was = memory
        .popped
        .insert(o.id, brood.popped)
        .unwrap_or(brood.popped);
    let fresh = brood.popped & !was;
    if fresh != 0 {
        let whole = Brood { popped: 0, ..brood };
        for index in 0..peck_session::GOOSE_EGGS {
            if fresh & 1 << index == 0 {
                continue;
            }
            let at = whole
                .chick(map, index, tick)
                .map(|c| c.pos)
                .or_else(|| whole.egg(map, index, tick).map(|e| e.pos));
            if let Some(at) = at {
                memory
                    .puffs
                    .push((graphics(at) + Vec3::Y * 0.3, tick, o.id ^ index as u32));
            }
        }
    }
    let lasers = brood.lasers(map, &s.arena.sign_damage, tick, targets(s, &brood));
    for c in brood.chicks(map, tick) {
        let key = (o.id, c.index);
        if memory.gone.contains(&key) {
            continue;
        }
        let at = graphics(c.pos);
        if c.scattering {
            let index = usize::from(c.index);
            let start = brood
                .chick(map, index, brood.scatters(index))
                .map_or(c.pos, |c| c.pos);
            let out_dir = (c.pos - start).with_y(0.);
            let run = out_dir.length();
            let wall = (run > 0.01)
                .then(|| {
                    let dir = out_dir / run;
                    let lift = Vec3::Y * peck_session::CHICK_EYE;
                    map.trace(start + lift, dir * SCATTER_REACH, 0., 0.)
                        .map(|(t, _)| t * SCATTER_REACH)
                })
                .flatten();
            let seen = sight.sees(at + Vec3::Y * 0.3);
            if !scatter_shown(run, wall) || (!seen && run > 1.5) {
                memory.gone.insert(key);
                if seen {
                    memory
                        .puffs
                        .push((at + Vec3::Y * 0.3, tick, o.id ^ u32::from(c.index) ^ 0x55));
                }
                continue;
            }
        }
        let firing = lasers.iter().find(|l| l.index == c.index);
        let eyes = chick(out, &c, at);
        if let Some(l) = firing {
            let phase = (tick - brood.hatched(usize::from(c.index))) % CHICK_EVERY;
            let power = if phase < 4 { 1. } else { 0.5 };
            let to = graphics(l.to);
            for eye in eyes {
                rays.push(
                    Ray::new(eye, to, LASER, 0.007, 0.9 * power)
                        .glow(1.6)
                        .beam(0., 1.2, 0.),
                );
            }
            flashes.push(Flash::flare(
                to,
                [1., 0.15, 0.08],
                2.4,
                0.14 + 0.08 * power,
                power,
            ));
            for eye in eyes {
                flashes.push(Flash::flare(eye, [1., 0.2, 0.1], 2., 0.05, 0.8 * power));
            }
        }
    }
    for &(at, start, seed) in &memory.puffs {
        puff(out, flashes, at, tick - start, seed);
    }
}

/// Zig-zag cracks round an egg on `frame`, spreading as `t` runs 0 to 1.
fn cracks(out: &mut Vec<Vertex>, frame: Mat4, height: f32, t: f32, seed: u32) {
    let steps = 14;
    let shown = ((steps as f32) * (0.3 + 0.7 * t)).ceil() as usize;
    let half = height * 0.5;
    let start = hash(seed, 3) * TAU;
    let point = |k: usize, out_by: f32| {
        let a = start + TAU * k as f32 / steps as f32;
        let y = 0.12 + if k.is_multiple_of(2) { 0.09 } else { -0.09 };
        let r = egg_radius(y) * half * 1.03 + out_by;
        frame.transform_point3(Vec3::new(a.cos() * r, half + y * half, a.sin() * r))
    };
    let width = 0.012 * height / SMALL_EGG;
    for k in 0..shown.min(steps) {
        let (a, b) = (point(k, 0.), point(k + 1, 0.));
        let up = frame.transform_vector3(Vec3::Y).normalize_or_zero() * width;
        quad(out, [a - up, b - up, b + up, a + up], CRACK, 4.);
    }
}

/// The shell of an egg hatched `age` ticks ago at `at`, flying apart: the
/// cap pops up and the pieces tumble out and settle.
fn shards(out: &mut Vec<Vertex>, at: Vec3, age: u32, seed: u32) {
    let s = age as f32 / 60.;
    let fade = 1. - (age as f32 / SHARD_TICKS as f32).powi(3);
    for k in 0..7 {
        let a = TAU * (k as f32 / 7. + hash(seed, k) * 0.1);
        let cap = k == 0;
        let up = if cap { 3.6 } else { 1.6 + hash(k, seed) * 1.2 };
        let speed = if cap {
            0.3
        } else {
            1.2 + hash(seed ^ 7, k) * 1.1
        };
        let dir = Vec3::new(a.cos(), 0., a.sin());
        let height = (0.2 + up * s - 4.9 * s * s).max(0.02);
        let centre = at + dir * speed * s.min(0.5) + Vec3::Y * height;
        let spin = age as f32 * (0.3 + hash(seed, k + 9) * 0.3);
        let size = if cap { 0.11 } else { 0.07 } * fade;
        let u = Vec3::new(spin.cos(), spin.sin(), 0.3) * size;
        let v = dir.cross(Vec3::Y) * size + Vec3::Y * size * 0.4;
        tri(out, centre - u, centre + v, centre + u - v * 0.5, SHELL, 4.);
        tri(
            out,
            centre + u - v * 0.5,
            centre + v,
            centre - u,
            SHELL_INSIDE,
            4.,
        );
    }
}

/// A golden chick at `at` (graphics space): fluffy round body on stubby
/// running legs, a long wobbly neck, tiny wings and big eyes. Returns where
/// its two eyes are, for its lasers.
fn chick(out: &mut Vec<Vertex>, c: &ChickView, at: Vec3) -> [Vec3; 2] {
    let ahead = graphics(Vec3::new(c.heading.sin(), 0., c.heading.cos()));
    let across = ahead.cross(Vec3::Y);
    let grow = hatch_grow(c.age);
    let phase = stride(c.age, c.scattering);
    let bob = phase.sin().abs() * 0.035;
    let p = |x: f32, y: f32, z: f32| at + (across * x + Vec3::Y * y + ahead * z) * grow;
    // Stubby legs and three-toed feet.
    for side in [-1., 1.] {
        let swing = (phase + if side > 0. { PI } else { 0. }).sin();
        let lift = (phase + if side > 0. { PI } else { 0. }).cos().max(0.) * 0.05;
        let hip = p(0.06 * side, 0.13 + bob, 0.);
        let foot = p(0.06 * side, lift, 0.085 * swing);
        beam(out, hip, foot, 0.016 * grow, ORANGE);
        for toe in [-0.5_f32, 0., 0.5] {
            let tip = foot + (ahead * toe.cos() + across * toe.sin()) * 0.06 * grow;
            tri(
                out,
                foot - across * 0.012,
                tip,
                foot + across * 0.012,
                ORANGE,
                4.,
            );
            tri(
                out,
                foot + across * 0.012,
                tip,
                foot - across * 0.012,
                ORANGE,
                4.,
            );
        }
    }
    // The fluffy body, with tufts.
    let body = p(0., 0.21 + bob, -0.03);
    ball(out, body, 0.14 * grow, 0.12 * grow, FLUFF, 5);
    for k in 0..3 {
        let a = 0.5 + 0.45 * k as f32;
        let root = body + (Vec3::Y * a.cos() - ahead * a.sin()) * 0.1 * grow;
        let tip = body + (Vec3::Y * a.cos() - ahead * a.sin()) * 0.16 * grow;
        let w = across * 0.03 * grow;
        tri(out, root - w, tip, root + w, FLUFF_LIGHT, 4.);
        tri(out, root + w, tip, root - w, FLUFF_LIGHT, 4.);
    }
    // Tiny wings: tucked and twitching on the run, flapping wildly when
    // scattering.
    let flap = if c.scattering {
        0.3 + 0.9 * (c.age as f32 * 2.4).sin().abs()
    } else {
        0.15 + 0.12 * (phase * 2.).sin()
    };
    for side in [-1., 1.] {
        let root = body + across * side * 0.13 * grow + Vec3::Y * 0.03 * grow;
        let out_dir = (across * side * flap.cos() + Vec3::Y * flap.sin()) * 0.12 * grow;
        let back = -ahead * 0.08 * grow;
        tri(
            out,
            root,
            root + out_dir + back * 0.3,
            root + back,
            FLUFF_LIGHT,
            4.,
        );
        tri(
            out,
            root + back,
            root + out_dir + back * 0.3,
            root,
            FLUFF_LIGHT,
            4.,
        );
    }
    // The long wobbly neck up to the head, bobbing with the run.
    let wobble = |k: f32| (c.age as f32 * 0.31 + k * 1.3).sin() * 0.025 * k;
    let nod = (phase * 2.).sin() * 0.03;
    let base = p(0., 0.27 + bob, 0.08);
    let head = p(
        wobble(1.),
        peck_session::CHICK_EYE / grow + bob * 0.5,
        0.2 + nod,
    );
    let mut last = base;
    for k in 1..=4 {
        let t = k as f32 / 4.;
        let next = base.lerp(head, t) + across * wobble(t) * grow - ahead * 0.04 * (PI * t).sin();
        beam(out, last, next, 0.022 * grow, FLUFF);
        last = next;
    }
    ball(out, head, 0.065 * grow, 0.06 * grow, FLUFF, 4);
    // A little tuft on top.
    let crown = head + Vec3::Y * 0.055 * grow;
    tri(
        out,
        crown - ahead * 0.02,
        crown + Vec3::Y * 0.05 * grow,
        crown + ahead * 0.02,
        FLUFF_LIGHT,
        4.,
    );
    tri(
        out,
        crown + ahead * 0.02,
        crown + Vec3::Y * 0.05 * grow,
        crown - ahead * 0.02,
        FLUFF_LIGHT,
        4.,
    );
    // The beak.
    let beak = head + ahead * 0.06 * grow;
    let tip = beak + ahead * 0.06 * grow - Vec3::Y * 0.01;
    for (a, b) in [
        (across, Vec3::Y),
        (Vec3::Y, -across),
        (-across, -Vec3::Y),
        (-Vec3::Y, across),
    ] {
        tri(
            out,
            beak + a * 0.018 * grow,
            beak + b * 0.018 * grow,
            tip,
            ORANGE,
            4.,
        );
    }
    // Big eyes.
    let mut eyes = [Vec3::ZERO; 2];
    for (n, side) in [-1., 1.].into_iter().enumerate() {
        let eye = head + (across * side * 0.042 + ahead * 0.035 + Vec3::Y * 0.018) * grow;
        ball(out, eye, 0.032 * grow, 0.036 * grow, EYE_WHITE, 3);
        let pupil = eye + (ahead * 0.024 + across * side * 0.006) * grow;
        ball(out, pupil, 0.016 * grow, 0.02 * grow, PUPIL, 3);
        eyes[n] = pupil + ahead * 0.012 * grow;
    }
    eyes
}

/// A puff of golden feathers `age` ticks after bursting at `at`.
fn puff(out: &mut Vec<Vertex>, flashes: &mut Vec<Flash>, at: Vec3, age: u32, seed: u32) {
    let t = age as f32 / PUFF_TICKS as f32;
    let s = age as f32 / 60.;
    if age < 8 {
        flashes.push(Flash::flare(
            at,
            [1., 0.85, 0.4],
            2.,
            0.5 + 0.05 * age as f32,
            1. - age as f32 / 8.,
        ));
    }
    // A soft ball of fluff blooming and fading.
    if age < 16 {
        let r = 0.12 + 0.3 * (age as f32 / 16.).sqrt();
        let shrink = 1. - age as f32 / 16.;
        for k in 0..5 {
            let a = TAU * k as f32 / 5. + hash(seed, k);
            let c = at + Vec3::new(a.cos(), 0.3 * hash(k, seed), a.sin()) * r;
            ball(
                out,
                c,
                0.1 * shrink + 0.02,
                0.09 * shrink + 0.02,
                FLUFF_LIGHT,
                4,
            );
        }
    }
    for k in 0..12 {
        let a = TAU * hash(seed, k + 40);
        let up = 0.5 + hash(k + 40, seed) * 1.2;
        let dir = Vec3::new(a.cos(), up, a.sin()).normalize();
        let speed = 2.2 + 1.6 * hash(seed ^ 3, k);
        // Thrown out, dragged to a stop, then drifting down with a flutter.
        let reach = speed * (1. - (-s * 5.).exp()) / 5.;
        let sink = (s * 0.9).powi(2) + 0.25 * s;
        let flutter = (s * 9. + k as f32).sin() * 0.06 * s.min(1.);
        let pos = at + dir * reach - Vec3::Y * sink + Vec3::new(flutter, 0., flutter * 0.5);
        let size = 0.15 * (1. - t * t);
        let spin = s * 6. + k as f32;
        let quill = Vec3::new(spin.cos(), 0.4, spin.sin()).normalize() * size;
        let vane = quill.cross(Vec3::Y).normalize_or(Vec3::X) * size * 0.35;
        let colour = if k.is_multiple_of(3) {
            FLUFF_LIGHT
        } else {
            FLUFF
        };
        tri(out, pos - quill, pos + vane, pos + quill, colour, 4.);
        tri(out, pos + quill, pos - vane, pos - quill, colour, 4.);
    }
}

/// The Golden Goose's sounds as a laying goes on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cue {
    /// An egg plops out.
    Plop,
    /// An egg cracks open.
    Crack,
    /// A chick peeps (on hatching and as it scatters).
    Peep,
    /// A chick's laser shot.
    Pew,
    /// A chick popped in a puff of feathers.
    Pop,
}

/// The cues of `brood` over the ticks after `from` up to `to` (game
/// space), with `was` the popped chicks last heard. A long gap is heard as
/// its last few ticks only.
pub(crate) fn cues(
    brood: &Brood,
    map: ArenaId,
    signs: &[u8; 6],
    from: u32,
    to: u32,
    was: u16,
    riders: &[(u64, Vec3)],
) -> Vec<(Cue, Vec3)> {
    let mut heard = Vec::new();
    let from = from.max(to.saturating_sub(12));
    let whole = Brood {
        popped: 0,
        ..*brood
    };
    for index in 0..peck_session::GOOSE_EGGS {
        let fresh = brood.popped & !was & 1 << index != 0;
        if fresh && let Some(c) = whole.chick(map, index, to) {
            heard.push((Cue::Pop, c.pos));
        }
        for tick in from + 1..=to {
            if tick == brood.laid(index)
                && let Some(e) = brood.egg(map, index, tick)
            {
                heard.push((Cue::Plop, e.pos));
            }
            if tick == brood.hatched(index)
                && !brood.is_popped(index)
                && let Some(e) = brood.egg(map, index, tick - 1)
            {
                heard.push((Cue::Crack, e.pos));
                heard.push((Cue::Peep, e.pos));
            }
            if tick == brood.scatters(index)
                && let Some(c) = brood.chick(map, index, tick)
            {
                heard.push((Cue::Peep, c.pos));
            }
            if tick > brood.hatched(index)
                && (tick - brood.hatched(index)).is_multiple_of(CHICK_EVERY)
                && brood.chick(map, index, tick).is_some_and(|c| !c.scattering)
                && let Some(l) = brood
                    .lasers(map, signs, tick, riders.iter().copied())
                    .into_iter()
                    .find(|l| usize::from(l.index) == index)
            {
                heard.push((Cue::Pew, l.from));
            }
        }
    }
    heard
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_egg_drops_bounces_and_settles() {
        let (top, _) = plop(0);
        assert!((top - 0.85).abs() < 1e-5);
        let (landed, squash) = plop(9);
        assert_eq!(landed, 0.);
        assert!(squash < 1., "squashed on landing");
        let (bounce, _) = plop(18);
        assert!(bounce > 0.1, "bounces up again: {bounce}");
        assert_eq!(plop(40), (0., 1.));
        // Never below the floor.
        assert!((0..60).all(|a| plop(a).0 >= 0.));
    }

    #[test]
    fn an_egg_shivers_harder_just_before_it_cracks() {
        let calm = (0..60).map(|a| lean(0., 0.3, a).abs()).fold(0., f32::max);
        let shaking = (0..60).map(|a| lean(0., 0.98, a).abs()).fold(0., f32::max);
        assert_eq!(calm, 0.);
        assert!(shaking > 0.2, "{shaking}");
    }

    #[test]
    fn the_egg_profile_is_plumper_below_and_closed_at_the_tips() {
        assert_eq!(egg_radius(1.), 0.);
        assert_eq!(egg_radius(-1.), 0.);
        assert!(egg_radius(-0.3) > egg_radius(0.3));
    }

    #[test]
    fn a_chick_pops_out_and_settles_to_full_size() {
        assert!(hatch_grow(0) < 0.6);
        assert!((1..10).any(|a| hatch_grow(a) > 1.), "overshoots");
        assert_eq!(hatch_grow(10), 1.);
        assert_eq!(hatch_grow(400), 1.);
    }

    #[test]
    fn scattering_chicks_run_faster_strides() {
        assert!(stride(30, true) > stride(30, false));
        assert_eq!(stride(0, false), 0.);
    }

    #[test]
    fn a_scattering_chick_goes_before_a_wall_or_far_away() {
        assert!(scatter_shown(3., None));
        assert!(!scatter_shown(26., None));
        assert!(scatter_shown(3., Some(10.)));
        assert!(!scatter_shown(9.8, Some(10.)));
        assert!(!scatter_shown(0.1, Some(0.3)));
    }

    #[test]
    fn twinkles_come_and_go() {
        let lit = (0..200).filter(|&t| twinkle(t, 3) > 0.).count();
        assert!(lit > 10 && lit < 100, "{lit}");
        assert!((0..200).all(|t| (0. ..=1.).contains(&twinkle(t, 9))));
    }

    #[test]
    fn the_parachute_sways_gently() {
        let (mut lo, mut hi) = (0_f32, 0_f32);
        for t in 0..600 {
            let (x, z) = sway(t);
            lo = lo.min(x.min(z));
            hi = hi.max(x.max(z));
        }
        assert!(hi > 0.1 && hi < 0.25 && lo < -0.1, "{lo} {hi}");
    }

    #[test]
    fn polished_gold_is_brighter_toward_the_light() {
        let toward = shine(GOLD, Vec3::new(0.45, 0.8, 0.4).normalize());
        let away = shine(GOLD, -Vec3::Y);
        assert!(toward[0] > away[0] && toward[1] > away[1]);
    }

    fn laying() -> Brood {
        Brood {
            id: 7,
            owner: 1,
            start: 100,
            origin: Vec3::new(46., 0.16, -56.),
            yaw: 0,
            length: 12,
            popped: 0,
            trail: None,
        }
    }

    #[test]
    fn a_laying_plops_cracks_and_peeps_once_each() {
        let b = laying();
        let map = ArenaId::Coop;
        let mut all = Vec::new();
        for t in 100..100 + peck_session::BROOD_TICKS {
            all.extend(
                cues(&b, map, &[0; 6], t - 1, t, 0, &[])
                    .into_iter()
                    .map(|c| c.0),
            );
        }
        let count = |cue| all.iter().filter(|&&c| c == cue).count();
        assert_eq!(count(Cue::Plop), peck_session::GOOSE_EGGS);
        assert_eq!(count(Cue::Crack), peck_session::GOOSE_EGGS);
        // One on hatching, one on scattering.
        assert_eq!(count(Cue::Peep), 2 * peck_session::GOOSE_EGGS);
        assert_eq!(count(Cue::Pew), 0, "nobody to shoot");
        assert_eq!(count(Cue::Pop), 0);
    }

    #[test]
    fn a_new_pop_is_heard_and_an_old_one_is_not() {
        let mut b = laying();
        let t = b.hatched(3) + 30;
        b.popped = 1 << 3;
        let heard = cues(&b, ArenaId::Coop, &[0; 6], t - 1, t, 0, &[]);
        assert!(heard.iter().any(|c| c.0 == Cue::Pop));
        let again = cues(&b, ArenaId::Coop, &[0; 6], t, t + 1, 1 << 3, &[]);
        assert!(again.iter().all(|c| c.0 != Cue::Pop));
    }

    #[test]
    fn chicks_pew_at_a_rival_nearby_on_their_beat() {
        let b = laying();
        let map = ArenaId::Coop;
        let t = b.hatched(0) + 2 * CHICK_EVERY;
        let Some(c) = b.chick(map, 0, t) else {
            panic!("chick 0 about");
        };
        let rival = [(9, c.pos + Vec3::new(2., 0., 0.))];
        let heard = cues(&b, map, &[0; 6], t - 1, t, 0, &rival);
        assert!(heard.iter().any(|c| c.0 == Cue::Pew), "{heard:?}");
    }
}
