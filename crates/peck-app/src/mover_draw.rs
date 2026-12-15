//! An arena's moving obstacles: the boulders, logs, gate and sails drawn
//! where the tick puts them, and the paint and ironwork that warn of them.
//! Points are in the game's own space until `graphics` turns them.
use super::{Vertex, beam, graphics, quad, tri};
use glam::{Quat, Vec3};
use peck_session::ArenaId;
use peck_session::movers::{Mover, MoverKind, Path, Pose, Shape};
use std::f32::consts::TAU;

type Paint = [f32; 3];
const HAZARD: Paint = [0.95, 0.74, 0.08];
const INK: Paint = [0.11, 0.11, 0.12];
const IRON: Paint = [0.25, 0.27, 0.30];
const GRANITE: Paint = [0.53, 0.55, 0.58];
const BARK: Paint = [0.45, 0.31, 0.19];
const ROPE: Paint = [0.74, 0.65, 0.45];
const CANVAS: Paint = [1.08, 1.03, 0.88];
const OAK: Paint = [0.38, 0.27, 0.18];

pub(super) fn along(angle: f32) -> Vec3 {
    Vec3::new(angle.cos(), 0., angle.sin())
}

fn hash(n: u32) -> f32 {
    let mut x = n.wrapping_mul(0x9e37_79b9) ^ 0x85eb_ca6b;
    x ^= x >> 15;
    x = x.wrapping_mul(0x2c1b_3c6d);
    x ^= x >> 12;
    (x & 0xffff) as f32 / 65535.
}

/// A triangle facing away from `inside`, whichever way its corners run.
pub(super) fn face(v: &mut Vec<Vertex>, corners: [Vec3; 3], inside: Vec3, colour: Paint) {
    let [a, b, c] = corners.map(graphics);
    let out = (a + b + c) / 3. - graphics(inside);
    if (b - a).cross(c - a).dot(out) >= 0. {
        tri(v, a, b, c, colour, 4.);
    } else {
        tri(v, a, c, b, colour, 4.);
    }
}

/// Canvas: a sheet that takes the light through it, so neither side of it
/// goes grey in its own shade.
fn cloth(v: &mut Vec<Vertex>, corners: [Vec3; 4], colour: Paint) {
    let p = corners.map(graphics);
    quad(v, p, colour, CLOTH);
    quad(v, [p[3], p[2], p[1], p[0]], colour, CLOTH);
}
/// The course shader's kind for cloth: plain paint, lit from both sides.
const CLOTH: f32 = 4.25;

/// A flat sheet seen from both sides.
pub(super) fn sheet(v: &mut Vec<Vertex>, corners: [Vec3; 4], colour: Paint) {
    let p = corners.map(graphics);
    quad(v, p, colour, 4.);
    quad(v, [p[3], p[2], p[1], p[0]], colour, 4.);
}

/// A box about `middle` with half-sizes `half` along `x`, up and `z`.
pub(super) fn crate_box(
    v: &mut Vec<Vertex>,
    middle: Vec3,
    x: Vec3,
    z: Vec3,
    half: Vec3,
    colour: Paint,
) {
    let corner = |sx: f32, sy: f32, sz: f32| {
        middle + x * (half.x * sx) + Vec3::Y * (half.y * sy) + z * (half.z * sz)
    };
    let sides: [[(f32, f32, f32); 4]; 6] = [
        [(1., -1., -1.), (1., 1., -1.), (1., 1., 1.), (1., -1., 1.)],
        [
            (-1., -1., -1.),
            (-1., 1., -1.),
            (-1., 1., 1.),
            (-1., -1., 1.),
        ],
        [(-1., 1., -1.), (1., 1., -1.), (1., 1., 1.), (-1., 1., 1.)],
        [
            (-1., -1., -1.),
            (1., -1., -1.),
            (1., -1., 1.),
            (-1., -1., 1.),
        ],
        [(-1., -1., 1.), (1., -1., 1.), (1., 1., 1.), (-1., 1., 1.)],
        [
            (-1., -1., -1.),
            (1., -1., -1.),
            (1., 1., -1.),
            (-1., 1., -1.),
        ],
    ];
    for side in sides {
        let p = side.map(|(sx, sy, sz)| corner(sx, sy, sz));
        face(v, [p[0], p[1], p[2]], middle, colour);
        face(v, [p[2], p[3], p[0]], middle, colour);
    }
}

/// Paint lying on the ground, whichever way its corners run.
pub(super) fn patch(v: &mut Vec<Vertex>, corners: [Vec3; 4], colour: Paint) {
    let mut p = corners.map(|c| graphics(c + Vec3::Y * 0.06));
    if (p[1] - p[0]).cross(p[2] - p[0]).y < 0. {
        p.reverse();
    }
    quad(v, p, colour, 4.);
}

/// A ball of twenty faces, each split in four: corners on the unit sphere.
fn ball() -> &'static [[Vec3; 3]] {
    static BALL: std::sync::OnceLock<Vec<[Vec3; 3]>> = std::sync::OnceLock::new();
    BALL.get_or_init(|| {
        let t = (1. + 5f32.sqrt()) / 2.;
        let p: Vec<Vec3> = [
            (-1., t, 0.),
            (1., t, 0.),
            (-1., -t, 0.),
            (1., -t, 0.),
            (0., -1., t),
            (0., 1., t),
            (0., -1., -t),
            (0., 1., -t),
            (t, 0., -1.),
            (t, 0., 1.),
            (-t, 0., -1.),
            (-t, 0., 1.),
        ]
        .into_iter()
        .map(|(x, y, z)| Vec3::new(x, y, z).normalize())
        .collect();
        const FACES: [[usize; 3]; 20] = [
            [0, 11, 5],
            [0, 5, 1],
            [0, 1, 7],
            [0, 7, 10],
            [0, 10, 11],
            [1, 5, 9],
            [5, 11, 4],
            [11, 10, 2],
            [10, 7, 6],
            [7, 1, 8],
            [3, 9, 4],
            [3, 4, 2],
            [3, 2, 6],
            [3, 6, 8],
            [3, 8, 9],
            [4, 9, 5],
            [2, 4, 11],
            [6, 2, 10],
            [8, 6, 7],
            [9, 8, 1],
        ];
        let mut out = Vec::new();
        for [a, b, c] in FACES {
            let (a, b, c) = (p[a], p[b], p[c]);
            let (ab, bc, ca) = (
                (a + b).normalize(),
                (b + c).normalize(),
                (c + a).normalize(),
            );
            out.extend([[a, ab, ca], [ab, b, bc], [ca, bc, c], [ab, bc, ca]]);
        }
        out
    })
}

/// A rough boulder that has rolled `turned` radians about `axle`.
fn boulder(v: &mut Vec<Vertex>, at: Vec3, radius: f32, axle: Vec3, turned: f32, seed: u32) {
    let spin = Quat::from_axis_angle(axle, turned);
    // Each corner sits a little in or out, the same wherever it is shared.
    let lump = |p: Vec3| {
        let key = (p.x * 31. + p.y * 57. + p.z * 91.).to_bits();
        p * (0.9 + 0.13 * hash(key ^ seed))
    };
    for (i, corners) in ball().iter().enumerate() {
        let middle = (corners[0] + corners[1] + corners[2]) / 3.;
        // A band of safety paint round it shows the roll.
        let colour = if middle.dot(Vec3::new(0.3, 0.2, 0.93)).abs() < 0.13 {
            HAZARD
        } else {
            GRANITE.map(|c| c * (0.82 + 0.3 * hash(i as u32 * 7 + seed)))
        };
        let p = corners.map(|c| at + spin * (lump(c) * radius));
        face(v, p, at, colour);
    }
}

const SNOW: Paint = [0.93, 0.96, 1.0];
const STEEL: Paint = [0.16, 0.17, 0.19];

/// Glacier Pipe's snowball: packed snow, lumpier than a boulder, with a
/// ring of orange marker tape to show the roll.
fn snowball(v: &mut Vec<Vertex>, at: Vec3, radius: f32, axle: Vec3, turned: f32, seed: u32) {
    let spin = Quat::from_axis_angle(axle, turned);
    let lump = |p: Vec3| {
        let key = (p.x * 31. + p.y * 57. + p.z * 91.).to_bits();
        p * (0.92 + 0.1 * hash(key ^ seed))
    };
    for (i, corners) in ball().iter().enumerate() {
        let middle = (corners[0] + corners[1] + corners[2]) / 3.;
        let colour = if middle.dot(Vec3::new(0.3, 0.2, 0.93)).abs() < 0.1 {
            HAZARD
        } else {
            SNOW.map(|c| c * (0.86 + 0.14 * hash(i as u32 * 7 + seed)))
        };
        let p = corners.map(|c| at + spin * (lump(c) * radius));
        face(v, p, at, colour);
    }
}

/// The Flyover's wrecking ball: dark steel on a chain from the crane hook.
fn wrecking_ball(v: &mut Vec<Vertex>, at: Vec3, radius: f32, pivot: Vec3) {
    for (i, corners) in ball().iter().enumerate() {
        let shine = 0.85 + 0.35 * hash(i as u32 * 13);
        let p = corners.map(|c| at + c * radius);
        face(v, p, at, STEEL.map(|c| c * shine));
    }
    // The chain: a link every 0.6 m from the hook to the ball's top.
    let top = at + (pivot - at).normalize_or_zero() * radius;
    let links = ((pivot - top).length() / 0.6).ceil() as u32;
    for k in 0..links {
        let centre = top.lerp(pivot, (k as f32 + 0.5) / links as f32);
        for corners in ball().iter() {
            let p = corners.map(|c| centre + c * 0.16);
            face(v, p, centre, STEEL);
        }
    }
}

/// Grit thrown up behind a boulder as it rolls.
fn grit(v: &mut Vec<Vertex>, pose: &Pose, radius: f32, tick: u32, dust: Paint) {
    let speed = pose.vel.with_y(0.).length();
    if speed < 1.5 {
        return;
    }
    let back = -pose.vel.with_y(0.) / speed;
    let across = back.cross(Vec3::Y);
    let ground = pose.pos - Vec3::Y * radius;
    for k in 0..10u32 {
        // Each chip lives a third of a second and is thrown again.
        let age = ((tick + k * 7) % 20) as f32 / 20.;
        let throw = (tick + k * 7) / 20 + k * 131;
        let side = (hash(throw) - 0.5) * 2. * radius;
        let out = radius * 0.5 + age * (1.2 + 2.2 * hash(throw + 3));
        let up = (age * (1. - age) * 4.) * (0.4 + 0.9 * hash(throw + 5));
        let at = ground + back * out + across * side + Vec3::Y * (0.08 + up);
        let size = 0.09 + 0.1 * hash(throw + 9);
        let (a, b, c) = (
            at + across * size,
            at - across * size + back * size * 0.6,
            at + Vec3::Y * size * 1.4,
        );
        sheet(v, [a, b, c, c], dust);
    }
}

/// The dust a rolling boulder leaves behind: a puff where it was every
/// few ticks back, each swelling, lifting and thinning out as it ages.
fn dust_trail(v: &mut Vec<Vertex>, mover: &Mover, radius: f32, tick: u32, dust: Paint) {
    const EVERY: u32 = 5;
    const PUFFS: u32 = 12;
    let pale = dust.map(|c| c + (1. - c) * 0.3);
    for k in 1..=PUFFS {
        // Puffs are born on a fixed beat, so each stays where it was left.
        let born = (tick / EVERY).saturating_sub(k - 1) * EVERY;
        let then = mover.pose(born, 0.);
        let speed = then.vel.with_y(0.).length();
        if born == 0 || speed < 1.5 {
            continue;
        }
        let age = (tick - born) as f32 / (PUFFS * EVERY) as f32;
        let seed = born.wrapping_mul(31) ^ (radius.to_bits() >> 9);
        let across = then.vel.with_y(0.).cross(Vec3::Y) / speed;
        let size = radius * (0.22 + 0.5 * age) * (1. - age * age) * (0.8 + 0.4 * hash(seed));
        let at = then.pos - Vec3::Y * (radius - 0.15 - size * 0.4)
            + across * ((hash(seed + 1) - 0.5) * radius * 1.2)
            + Vec3::Y * (age * (0.5 + 1.3 * hash(seed + 2)));
        for (i, corners) in ball().iter().enumerate() {
            // Squashed, and every other face left out: a ragged cloud.
            if (i as u32 + seed).is_multiple_of(3) {
                continue;
            }
            let shade = 0.9 + 0.14 * hash(seed + i as u32);
            let p = corners.map(|c| at + Vec3::new(c.x, c.y * 0.62, c.z) * size);
            face(v, p, at, pale.map(|c| c * shade));
        }
    }
}

/// A log hung level from two ropes, with painted ends.
fn log(v: &mut Vec<Vertex>, pose: &Pose, half: Vec3, pivot: Vec3) {
    let axis = along(pose.yaw);
    let side = axis.cross(Vec3::Y);
    let ring = |k: usize, radius: f32| {
        let a = k as f32 * TAU / 8.;
        (side * a.cos() + Vec3::Y * a.sin()) * radius
    };
    let bands = [
        (-1., -0.82, HAZARD),
        (-0.82, 0.82, BARK),
        (0.82, 1., HAZARD),
    ];
    for (from, to, colour) in bands {
        let (a, b) = (
            pose.pos + axis * (half.x * from),
            pose.pos + axis * (half.x * to),
        );
        for k in 0..8 {
            let (p, q) = (ring(k, half.y), ring(k + 1, half.y));
            let middle = (a + b) / 2.;
            face(v, [a + p, a + q, b + q], middle, colour);
            face(v, [b + q, b + p, a + p], middle, colour);
        }
    }
    for end in [-1., 1.] {
        let cap = pose.pos + axis * (half.x * end);
        for k in 0..8 {
            let inside = pose.pos;
            face(
                v,
                [cap, cap + ring(k, half.y), cap + ring(k + 1, half.y)],
                inside,
                [0.80, 0.66, 0.44],
            );
        }
        let tie = pose.pos + axis * (half.x * end * 0.7) + Vec3::Y * half.y;
        let hook = pivot + axis * (half.x * end * 0.7);
        beam(v, graphics(tie), graphics(hook), 0.05, ROPE);
    }
}

/// A steel gate with warning chevrons on both faces.
fn gate(v: &mut Vec<Vertex>, pose: &Pose, half: Vec3) {
    let (x, z) = (along(pose.yaw), along(pose.yaw + TAU / 4.));
    crate_box(v, pose.pos, x, z, half, IRON);
    // Slanted bars of paint, just proud of each face.
    let bars = 6;
    for sign in [-1., 1.] {
        let skin = pose.pos + x * (sign * (half.x + 0.02));
        for k in 0..bars {
            let (a, b) = (
                -half.z + 2. * half.z * k as f32 / bars as f32,
                -half.z + 2. * half.z * (k as f32 + 0.5) / bars as f32,
            );
            let lean = half.z / bars as f32;
            let low = half.y * 0.2;
            let p = [
                skin + z * a - Vec3::Y * (half.y - low),
                skin + z * b - Vec3::Y * (half.y - low),
                skin + z * (b + lean).min(half.z) + Vec3::Y * (half.y - low),
                skin + z * (a + lean).min(half.z) + Vec3::Y * (half.y - low),
            ];
            sheet(v, p, HAZARD);
        }
    }
    // The wheels it runs on.
    for end in [-0.7, 0.7] {
        let hub = pose.pos + z * (half.z * end) - Vec3::Y * half.y;
        beam(
            v,
            graphics(hub - x * (half.x + 0.12)),
            graphics(hub + x * (half.x + 0.12)),
            0.22,
            INK,
        );
    }
}

/// A sail: an oak frame with canvas laced to it, on a boom from the mill.
fn sail(v: &mut Vec<Vertex>, pose: &Pose, half: Vec3, arm: f32) {
    let out = along(pose.yaw);
    let hub = pose.pos - out * arm;
    let (low, high) = (pose.pos.y - half.y, pose.pos.y + half.y);
    let at = |r: f32, y: f32| (hub + out * r).with_y(y);
    let (inner, outer) = (arm - half.x, arm + half.x);
    // The frame, and the boom that carries it from the cap.
    let g = |p: Vec3| graphics(p);
    beam(v, g(at(5., high)), g(at(outer, high)), 0.16, OAK);
    beam(v, g(at(inner, low)), g(at(outer, low)), 0.14, OAK);
    beam(v, g(at(6., high + 4.)), g(at(inner, low + 1.2)), 0.09, OAK);
    beam(v, g(at(6., high + 4.)), g(at(outer, high)), 0.05, ROPE);
    let slats = 7;
    for k in 0..=slats {
        let r = inner + (outer - inner) * k as f32 / slats as f32;
        beam(v, g(at(r, low)), g(at(r, high)), 0.07, OAK);
    }
    // Canvas in panels, a hand's width inside the frame.
    for k in 0..slats {
        let (a, b) = (
            inner + (outer - inner) * (k as f32 + 0.08) / slats as f32,
            inner + (outer - inner) * (k as f32 + 0.92) / slats as f32,
        );
        let shade = if k % 2 == 0 { 1. } else { 0.93 };
        cloth(
            v,
            [
                at(a, low + 0.2),
                at(b, low + 0.2),
                at(b, high - 0.2),
                at(a, high - 0.2),
            ],
            CANVAS.map(|c| c * shade),
        );
    }
    // The low edge is the one a rider meets: paint it.
    for k in 0..slats {
        if k % 2 == 0 {
            let (a, b) = (
                inner + (outer - inner) * k as f32 / slats as f32,
                inner + (outer - inner) * (k + 1) as f32 / slats as f32,
            );
            sheet(
                v,
                [
                    at(a, low - 0.02),
                    at(b, low - 0.02),
                    at(b, low + 0.3),
                    at(a, low + 0.3),
                ],
                HAZARD,
            );
        }
    }
}

/// How far a slider has rolled from its first end, and the axle it turns on.
fn rolled(mover: &Mover, pose: &Pose) -> (Vec3, f32) {
    match mover.path {
        Path::Slide { a, b, .. } => {
            let way = (b - a).normalize_or_zero();
            (Vec3::Y.cross(way), (pose.pos - a).dot(way))
        }
        _ => (Vec3::X, 0.),
    }
}

/// Every obstacle of `map` as it is at `tick`, and the shadow of each that
/// is near the ground.
pub(super) fn draw(
    map: ArenaId,
    tick: u32,
    dust: Paint,
    v: &mut Vec<Vertex>,
    shadows: &mut Vec<Vertex>,
    cast: u8,
) {
    for (index, mover) in map.movers().iter().enumerate() {
        let pose = mover.pose(tick, 0.);
        match (mover.kind, mover.shape) {
            (MoverKind::Boulder, Shape::Sphere { radius }) => {
                let (axle, way) = rolled(mover, &pose);
                boulder(v, pose.pos, radius, axle, way / radius, index as u32 * 97);
                grit(v, &pose, radius, tick, dust);
                dust_trail(v, mover, radius, tick, dust);
                super::ground_shadow(
                    shadows,
                    Some(map),
                    graphics(pose.pos),
                    0.,
                    radius * 1.5,
                    cast,
                );
            }
            (MoverKind::Log, Shape::Block { half }) => {
                let pivot = match mover.path {
                    Path::Swing { pivot, .. } => pivot,
                    _ => pose.pos + Vec3::Y * 8.,
                };
                log(v, &pose, half, pivot);
                super::ground_shadow(
                    shadows,
                    Some(map),
                    graphics(pose.pos),
                    pose.yaw,
                    half.x * 0.9,
                    cast,
                );
            }
            (MoverKind::Gate, Shape::Block { half }) => gate(v, &pose, half),
            (MoverKind::Sail, Shape::Block { half }) => {
                let arm = match mover.path {
                    Path::Spin { arm, .. } => arm,
                    _ => 0.,
                };
                sail(v, &pose, half, arm);
            }
            (MoverKind::Snowball, Shape::Sphere { radius }) => {
                let (axle, way) = rolled(mover, &pose);
                snowball(v, pose.pos, radius, axle, way / radius, index as u32 * 97);
                grit(v, &pose, radius, tick, SNOW);
                dust_trail(v, mover, radius, tick, SNOW);
                super::ground_shadow(
                    shadows,
                    Some(map),
                    graphics(pose.pos),
                    0.,
                    radius * 1.5,
                    cast,
                );
            }
            (MoverKind::WreckingBall, Shape::Sphere { radius }) => {
                let pivot = match mover.path {
                    Path::Swing { pivot, .. } => pivot,
                    _ => pose.pos + Vec3::Y * 10.,
                };
                wrecking_ball(v, pose.pos, radius, pivot);
                super::ground_shadow(
                    shadows,
                    Some(map),
                    graphics(pose.pos),
                    0.,
                    radius * 1.3,
                    cast,
                );
            }
            _ => {}
        }
    }
    if map == ArenaId::Polder {
        super::polder::rotor(v, tick);
    }
}

/// Alternate bars of warning paint along the ground from `a` to `b`.
fn hatch(v: &mut Vec<Vertex>, map: ArenaId, a: Vec3, b: Vec3, half: f32) {
    let run = (b - a).with_y(0.);
    let length = run.length();
    if length < 0.5 {
        return;
    }
    let (way, across) = (run / length, (run / length).cross(Vec3::Y));
    let bars = (length / 1.4).ceil() as u32;
    let on = |p: Vec3| super::course_surface(map, p);
    for k in 0..bars {
        if k % 2 == 1 {
            continue;
        }
        let (s, e) = (
            length * k as f32 / bars as f32,
            length * (k + 1) as f32 / bars as f32,
        );
        for side in [-1., 1.] {
            // A chevron leaning the way the thing travels.
            let (inner, outer) = (half * 0.72 * side, half * side);
            patch(
                v,
                [
                    on(a + way * s + across * inner),
                    on(a + way * e + across * inner),
                    on(a + way * (e + 0.5) + across * outer),
                    on(a + way * (s + 0.5) + across * outer),
                ],
                HAZARD,
            );
        }
    }
}

/// What stands still about the obstacles: the rails a boulder rolls on, the
/// frame a log hangs from, and warning paint on every lane one crosses.
pub(super) fn markings(v: &mut Vec<Vertex>, map: ArenaId) {
    let on = |p: Vec3| super::course_surface(map, p);
    for mover in map.movers() {
        match (mover.path, mover.shape) {
            (Path::Slide { a, b, .. }, Shape::Sphere { radius }) => {
                let way = (b - a).normalize_or_zero();
                let across = way.cross(Vec3::Y);
                let (a, b) = (on(a - way * radius), on(b + way * radius));
                hatch(v, map, a, b, radius + 1.3);
                for side in [-0.8, 0.8] {
                    let lift = Vec3::Y * 0.09;
                    beam(
                        v,
                        graphics(a + across * side + lift),
                        graphics(b + across * side + lift),
                        0.07,
                        IRON,
                    );
                }
                let ties = ((b - a).length() / 1.6) as u32;
                for k in 0..=ties {
                    let at = a.lerp(b, k as f32 / ties.max(1) as f32) + Vec3::Y * 0.04;
                    beam(
                        v,
                        graphics(at - across * 1.15),
                        graphics(at + across * 1.15),
                        0.08,
                        OAK,
                    );
                }
                // Buffers at each end.
                for (end, out) in [(a, -way), (b, way)] {
                    for side in [-0.8, 0.8] {
                        let foot = end + out * 0.5 + across * side;
                        beam(
                            v,
                            graphics(foot),
                            graphics(foot + Vec3::Y * 1.4),
                            0.14,
                            HAZARD,
                        );
                    }
                    let bar = end + out * 0.5 + Vec3::Y * 1.2;
                    beam(
                        v,
                        graphics(bar - across * 1.1),
                        graphics(bar + across * 1.1),
                        0.12,
                        INK,
                    );
                }
            }
            (Path::Slide { a, .. }, Shape::Block { half }) => {
                // The gate's threshold, and a lamp post either side of it.
                let z = along(mover.yaw + TAU / 4.);
                let x = along(mover.yaw);
                let sill = on(a);
                for side in [-1., 1.] {
                    hatch(
                        v,
                        map,
                        sill - z * half.z + x * (side * 1.6),
                        sill + z * half.z + x * (side * 1.6),
                        0.7,
                    );
                }
                for end in [-1., 1.] {
                    let foot = sill + z * (half.z * end);
                    beam(
                        v,
                        graphics(foot),
                        graphics(foot + Vec3::Y * (half.y * 2. + 0.6)),
                        0.2,
                        HAZARD,
                    );
                }
                let top = sill + Vec3::Y * (half.y * 2. + 0.5);
                beam(
                    v,
                    graphics(top - z * (half.z * 3.1)),
                    graphics(top + z * half.z),
                    0.16,
                    IRON,
                );
            }
            (
                Path::Swing {
                    pivot,
                    length,
                    reach,
                    heading,
                    ..
                },
                Shape::Block { half },
            ) => {
                let way = along(heading);
                let axis = along(mover.yaw);
                let swing = length * reach.sin() + half.z;
                let under = on(pivot);
                hatch(
                    v,
                    map,
                    under - way * swing,
                    under + way * swing,
                    half.x + 0.6,
                );
                // A frame of two posts and a beam to hang it from.
                for end in [-1., 1.] {
                    let foot = on(pivot + axis * ((half.x + 1.2) * end));
                    let head = foot.with_y(pivot.y + 0.3);
                    beam(v, graphics(foot), graphics(head), 0.26, HAZARD);
                    beam(
                        v,
                        graphics(foot + way * 2.4),
                        graphics(head - Vec3::Y * 2.),
                        0.12,
                        IRON,
                    );
                    beam(
                        v,
                        graphics(foot - way * 2.4),
                        graphics(head - Vec3::Y * 2.),
                        0.12,
                        IRON,
                    );
                }
                let span = axis * (half.x + 1.5);
                beam(
                    v,
                    graphics(pivot - span + Vec3::Y * 0.3),
                    graphics(pivot + span + Vec3::Y * 0.3),
                    0.24,
                    IRON,
                );
            }
            (Path::Spin { pivot, arm, .. }, Shape::Block { half }) => {
                // Two dashed rings on the ground: between them the sails sweep.
                // Every sail shares them, so paint them for the first alone.
                if mover.phase != 0 {
                    continue;
                }
                for radius in [arm - half.x - 0.6, arm + half.x + 0.6] {
                    let dashes = 96;
                    for k in (0..dashes).step_by(2) {
                        let (p, q) = (
                            along(k as f32 * TAU / dashes as f32),
                            along((k + 1) as f32 * TAU / dashes as f32),
                        );
                        patch(
                            v,
                            [
                                on(pivot + p * (radius - 0.25)),
                                on(pivot + q * (radius - 0.25)),
                                on(pivot + q * (radius + 0.25)),
                                on(pivot + p * (radius + 0.25)),
                            ],
                            HAZARD,
                        );
                    }
                }
            }
            _ => {}
        }
    }
}

/// The lifts (v69): each pad a grate in a ring that glows while it is on
/// and pulses while it warms up, a column rising off it while it throws,
/// and motes drifting up through the plume a glider can ride.
pub(super) fn lifts(map: ArenaId, tick: u32, v: &mut Vec<Vertex>) {
    use peck_session::lifts::LiftKind;
    let mix = |a: Paint, b: Paint, t: f32| [0, 1, 2].map(|k| a[k] + (b[k] - a[k]) * t);
    let seconds = tick as f32 / 60.;
    for (index, lift) in map.lifts().iter().enumerate() {
        let on = lift.active(tick);
        let pulse = if lift.warming(tick) {
            0.5 + 0.5 * (seconds * 18.).sin()
        } else {
            0.
        };
        let (hot, cold): (Paint, Paint) = match lift.kind {
            LiftKind::Blower | LiftKind::Fan => ([1.05, 1.05, 1.0], [0.30, 0.33, 0.36]),
            LiftKind::Geyser => ([1.3, 0.62, 0.22], [0.26, 0.20, 0.19]),
            LiftKind::Thermal => ([1.2, 0.8, 0.38], [0.52, 0.34, 0.22]),
        };
        let glow = if on { 1. } else { pulse * 0.7 };
        let rim = mix(cold, hot, glow);
        let foot = lift.at + Vec3::Y * 0.06;
        // The ring and the grate across it.
        for k in 0..20 {
            let (a, b) = (k as f32 * TAU / 20., (k + 1) as f32 * TAU / 20.);
            beam(
                v,
                graphics(foot + along(a) * lift.radius),
                graphics(foot + along(b) * lift.radius),
                0.16,
                rim,
            );
        }
        for k in -2..=2 {
            let off = k as f32 * lift.radius * 0.33;
            let half = (lift.radius * lift.radius - off * off).max(0.).sqrt();
            beam(
                v,
                graphics(foot + Vec3::new(off, 0., -half)),
                graphics(foot + Vec3::new(off, 0., half)),
                0.07,
                IRON,
            );
        }
        // While it throws: a column of air, steam or heat over the pad.
        if on {
            let top = lift.height().min(lift.plume.1);
            for k in 0..14 {
                let t = (seconds * 0.9 + k as f32 / 14.) % 1.;
                let turn = k as f32 * 2.4 + index as f32;
                let out = lift.radius * 0.6 * ((k * 7 % 5) as f32 / 5.);
                let pos = foot + along(turn) * out + Vec3::Y * (t * top);
                let pale = mix(hot, [1., 1., 1.], 0.55);
                super::stadium::canopy(v, graphics(pos), 0.45 + t * 1.3, k as f32, pale);
            }
        }
        // Motes rising through the plume: where a held jump glides.
        for k in 0..12 {
            let t = (seconds * 0.12 + k as f32 / 12.) % 1.;
            let turn = k as f32 * 2.17 + index as f32 * 0.7;
            let out = lift.plume.0 * (0.15 + 0.7 * ((k * 5 % 7) as f32 / 7.));
            let pos = foot + along(turn) * out + Vec3::Y * (3. + t * (lift.plume.1 - 3.));
            beam(
                v,
                graphics(pos),
                graphics(pos + Vec3::Y * 0.6),
                0.05,
                mix(hot, [1., 1., 1.], 0.7),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_obstacle_is_drawn_and_marked() {
        for map in [ArenaId::Quarry, ArenaId::Polder] {
            let (mut v, mut shadows) = (Vec::new(), Vec::new());
            draw(map, 100, [0.6; 3], &mut v, &mut shadows, 2);
            assert!(v.len() > 1_000, "{map:?} {}", v.len());
            let mut paint = Vec::new();
            markings(&mut paint, map);
            assert!(paint.len() > 500, "{map:?} {}", paint.len());
            // Nothing is drawn far from where its obstacle is.
            let poses: Vec<Vec3> = map
                .movers()
                .iter()
                .map(|m| graphics(m.pose(100, 0.).pos))
                .collect();
            for vertex in &v {
                let p = Vec3::from_array(vertex.p);
                let near = poses.iter().any(|at| at.distance(p) < 40.);
                assert!(near || map == ArenaId::Polder, "{map:?} {p}");
            }
        }
        // An arena without obstacles draws none.
        let (mut v, mut shadows) = (Vec::new(), Vec::new());
        draw(ArenaId::Clover, 100, [0.6; 3], &mut v, &mut shadows, 2);
        assert!(v.is_empty() && shadows.is_empty());
    }

    #[test]
    fn a_boulder_turns_as_far_as_it_rolls() {
        let mover = &ArenaId::Quarry.movers()[0];
        let Shape::Sphere { radius } = mover.shape else {
            panic!()
        };
        let Path::Slide { a, b, .. } = mover.path else {
            panic!()
        };
        // At its far end it has turned by the length of its rails over its radius.
        let far = Pose {
            pos: b,
            vel: Vec3::ZERO,
            yaw: 0.,
        };
        let (axle, way) = rolled(mover, &far);
        assert!((way - a.distance(b)).abs() < 1e-3);
        assert!(axle.dot(b - a).abs() < 1e-3 && axle.y.abs() < 1e-3);
        assert!(radius > 1.);
    }
}
