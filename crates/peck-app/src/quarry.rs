//! Quarry Run: what stands round the hulls. An abandoned granite quarry
//! under a cold sky: the benches of the pit rising beyond the nets, yellow
//! safety paint along every edge, a tower crane over the east bowl, tipper
//! wagons, floodlights, and the rails and frames of the things that move.
use super::mover_draw::{self, crate_box, patch};
use super::speedway::{self, Paint};
use super::{Vertex, beam, graphics, quad};
use glam::Vec3;
use peck_session::ArenaId;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.62, 0.65, 0.68];
const PAINT: Paint = [0.95, 0.74, 0.08];
const INK: Paint = [0.12, 0.12, 0.13];
const IRON: Paint = [0.27, 0.29, 0.32];
const MAP: ArenaId = ArenaId::Quarry;
/// The top and mid terraces, and where each face begins and ends.
const TOP: f32 = 7.;
const MID: f32 = 3.5;
const FACES: [(f32, f32, f32, f32); 2] = [(-27., -21., TOP, MID), (22., 28., MID, 0.)];
const BOWLS: [(&str, f32); 2] = [("E", 56.), ("W", -56.)];

/// Bare rock out to the sky, and the pit's own benches all round.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.52, 0.51, 0.47]);
    speedway::sky(v, 21., [0.80, 0.87, 0.97]);
    let (hx, hz) = (MAP.half_width(), MAP.half_length());
    // Three benches, each set back from the one below: the cut rock a
    // quarry leaves behind.
    for tier in 0..3 {
        let (back, low, high) = (
            7. + tier as f32 * 11.,
            tier as f32 * 10. - 2.,
            (tier + 1) as f32 * 10.,
        );
        let corners = [
            Vec3::new(-hx - back, 0., -hz - back),
            Vec3::new(hx + back, 0., -hz - back),
            Vec3::new(hx + back, 0., hz + back),
            Vec3::new(-hx - back, 0., hz + back),
        ];
        for side in 0..4 {
            let (a, b) = (corners[side], corners[(side + 1) % 4]);
            let pieces = 9;
            for k in 0..pieces {
                let (p, q) = (
                    a.lerp(b, k as f32 / pieces as f32),
                    a.lerp(b, (k + 1) as f32 / pieces as f32),
                );
                // Blocks of slightly different stone, some standing proud.
                let seed = (tier * 40 + side * 10 + k) as f32;
                let shade = 0.86 + 0.16 * (seed * 1.7).sin().abs();
                let proud = (b - a).normalize().cross(Vec3::Y) * (1.2 * (seed * 2.3).cos());
                let colour = [0.47, 0.50, 0.55].map(|c: f32| c * shade);
                let wall = [
                    p.with_y(low) + proud,
                    q.with_y(low) + proud,
                    q.with_y(high) + proud,
                    p.with_y(high) + proud,
                ]
                .map(graphics);
                quad(v, wall, colour, 13.);
                quad(v, [wall[3], wall[2], wall[1], wall[0]], colour, 13.);
                // The bench on top of it, back to the next face.
                let out = -(b - a).normalize().cross(Vec3::Y) * 11.;
                patch(
                    v,
                    [
                        p.with_y(high) + proud,
                        q.with_y(high) + proud,
                        q.with_y(high) + out,
                        p.with_y(high) + out,
                    ],
                    [0.43, 0.47, 0.52].map(|c: f32| c * shade),
                );
            }
        }
    }
}

/// A tower crane standing on `foot`, its jib swung to `bearing`.
fn crane(v: &mut Vec<Vertex>, foot: Vec3, bearing: f32) {
    let top = foot + Vec3::Y * 24.;
    // A lattice mast: four legs and their bracing.
    let legs = [(-0.9, -0.9), (0.9, -0.9), (0.9, 0.9), (-0.9, 0.9)];
    for (k, (x, z)) in legs.into_iter().enumerate() {
        let leg = Vec3::new(x, 0., z);
        beam(v, graphics(foot + leg), graphics(top + leg), 0.1, PAINT);
        let (nx, nz) = legs[(k + 1) % 4];
        let next = Vec3::new(nx, 0., nz);
        for storey in 0..8 {
            let (a, b) = (storey as f32 * 3., (storey + 1) as f32 * 3.);
            beam(
                v,
                graphics(foot + leg + Vec3::Y * a),
                graphics(foot + next + Vec3::Y * b),
                0.05,
                PAINT,
            );
        }
    }
    let out = mover_draw::along(bearing);
    let side = out.cross(Vec3::Y);
    // The cab, the jib and the counter-jib with its weights.
    crate_box(
        v,
        top + Vec3::Y * 1.2,
        out,
        side,
        Vec3::new(1.6, 1.2, 1.3),
        PAINT,
    );
    crate_box(
        v,
        top + out * 0.9 + side * 1.5 + Vec3::Y * 1.2,
        out,
        side,
        Vec3::new(0.9, 0.8, 0.5),
        [0.55, 0.70, 0.78],
    );
    let (tip, tail, peak) = (
        top + out * 30. + Vec3::Y * 2.4,
        top - out * 9. + Vec3::Y * 2.4,
        top + Vec3::Y * 8.,
    );
    for offset in [-0.6, 0.6] {
        beam(
            v,
            graphics(tail + side * offset),
            graphics(tip + side * offset),
            0.09,
            PAINT,
        );
    }
    beam(
        v,
        graphics(top + Vec3::Y * 2.4),
        graphics(peak),
        0.12,
        PAINT,
    );
    for k in 0..10 {
        let (a, b) = (k as f32 * 3., (k + 1) as f32 * 3.);
        let sign = if k % 2 == 0 { 0.6 } else { -0.6 };
        beam(
            v,
            graphics(top + out * a + side * sign + Vec3::Y * 2.4),
            graphics(top + out * b - side * sign + Vec3::Y * 2.4),
            0.05,
            PAINT,
        );
    }
    beam(v, graphics(peak), graphics(tip), 0.04, IRON);
    beam(v, graphics(peak), graphics(tail), 0.04, IRON);
    crate_box(
        v,
        tail + Vec3::Y * -0.9,
        out,
        side,
        Vec3::new(1.4, 0.9, 0.9),
        IRON,
    );
    // The hook, with a block of stone left hanging on it.
    let trolley = top + out * 21. + Vec3::Y * 2.2;
    let hook = trolley - Vec3::Y * 9.;
    beam(v, graphics(trolley), graphics(hook), 0.03, IRON);
    crate_box(
        v,
        hook - Vec3::Y * 1.1,
        out,
        side,
        Vec3::new(1.5, 1.1, 1.1),
        [0.58, 0.60, 0.63],
    );
    for corner in [(1., 1.), (1., -1.), (-1., 1.), (-1., -1.)] {
        let at = hook - Vec3::Y * 0.05 + out * (1.4 * corner.0) + side * (1. * corner.1);
        beam(
            v,
            graphics(hook + Vec3::Y * 1.2),
            graphics(at),
            0.025,
            PAINT,
        );
    }
}

/// A tipper wagon on a short length of track.
fn wagon(v: &mut Vec<Vertex>, at: Vec3, bearing: f32, load: bool) {
    let (way, across) = (
        mover_draw::along(bearing),
        mover_draw::along(bearing + 1.5708),
    );
    for side in [-0.6, 0.6] {
        beam(
            v,
            graphics(at + across * side - way * 3.5 + Vec3::Y * 0.08),
            graphics(at + across * side + way * 3.5 + Vec3::Y * 0.08),
            0.06,
            IRON,
        );
    }
    crate_box(
        v,
        at + Vec3::Y * 0.55,
        way,
        across,
        Vec3::new(1.5, 0.12, 0.8),
        INK,
    );
    crate_box(
        v,
        at + Vec3::Y * 1.2,
        way,
        across,
        Vec3::new(1.4, 0.55, 0.95),
        [0.62, 0.30, 0.18],
    );
    if load {
        crate_box(
            v,
            at + Vec3::Y * 1.85,
            way,
            across,
            Vec3::new(1.1, 0.25, 0.7),
            [0.55, 0.57, 0.60],
        );
    }
    for end in [-1., 1.] {
        let axle = at + way * end + Vec3::Y * 0.3;
        beam(
            v,
            graphics(axle - across * 0.75),
            graphics(axle + across * 0.75),
            0.3,
            IRON,
        );
    }
}

/// A floodlight mast.
fn floodlight(v: &mut Vec<Vertex>, foot: Vec3, towards: Vec3) {
    let head = foot + Vec3::Y * 17.;
    beam(v, graphics(foot), graphics(head), 0.22, IRON);
    let face = (towards - foot).with_y(0.).normalize_or_zero();
    let side = face.cross(Vec3::Y);
    crate_box(
        v,
        head + face * 0.3,
        side,
        face,
        Vec3::new(2.2, 1.1, 0.25),
        INK,
    );
    for (x, y) in [
        (-1.3, 0.5),
        (0., 0.5),
        (1.3, 0.5),
        (-1.3, -0.5),
        (0., -0.5),
        (1.3, -0.5),
    ] {
        let lamp = head + face * 0.58 + side * x + Vec3::Y * y;
        crate_box(
            v,
            lamp,
            side,
            face,
            Vec3::new(0.45, 0.35, 0.04),
            [1.6, 1.5, 1.2],
        );
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    mover_draw::markings(v, MAP);
    // Each bowl: a rail round the rim and the fast line painted on it.
    for (name, x) in BOWLS {
        let centre = Vec3::new(x, MID, 0.5);
        let ring = speedway::facets(MAP, &format!("BANK_Bowl_{name}_"), centre);
        speedway::rail(v, &ring, centre, PAINT);
        speedway::fast_line(v, &ring, PAINT);
    }
    // Safety paint along the lip and the foot of each face, and dashes
    // along the high line between the bowls.
    for (lip, foot, high, low) in FACES {
        for (z, y) in [(lip - 0.5, high), (foot + 0.5, low)] {
            patch(
                v,
                [
                    Vec3::new(-99., y, z - 0.18),
                    Vec3::new(99., y, z - 0.18),
                    Vec3::new(99., y, z + 0.18),
                    Vec3::new(-99., y, z + 0.18),
                ],
                PAINT,
            );
        }
        let z = (lip * 2. + foot) / 3.;
        let y = low + (high - low) * 2. / 3.;
        speedway::dashes(v, Vec3::new(-50., y, z), Vec3::new(50., y, z), 0.4, PAINT);
    }
    // Marker posts down the top terrace and the floor, to judge speed against.
    for step in -6..=6 {
        let x = step as f32 * 15.;
        let bands = [PAINT, INK];
        speedway::marker(v, Vec3::new(x, TOP, -29.5), bands);
        speedway::marker(v, Vec3::new(x, 0., 73.), bands);
    }
    // The crane on its footing in the east bowl, swung out over the terrace.
    crane(v, Vec3::new(58., MID + 5., 0.5), 2.6);
    // Tipper wagons left where they stood.
    wagon(v, Vec3::new(-17., 2., 67.), 0., true);
    wagon(v, Vec3::new(-8., 0., 70.), 0.12, false);
    wagon(v, Vec3::new(64., TOP, -68.), 0.5, true);
    wagon(v, Vec3::new(-88., TOP, -40.), 1.5, false);
    for (x, z) in [(-97., -72.), (97., -72.), (97., 72.), (-97., 72.)] {
        let y = if z < 0. { TOP } else { 0. };
        floodlight(v, Vec3::new(x, y, z), Vec3::new(0., y, 0.));
    }
    // Bunting over the gate, and a flag on each ramp head.
    let (a, b) = (
        graphics(Vec3::new(34., MID + 5.6, -20.5)),
        graphics(Vec3::new(34., MID + 5.6, -12.5)),
    );
    super::stadium::bunting(v, a, b, 0.5, 7);
    for side in [-1., 1.] {
        let foot = graphics(Vec3::new(90. * side, TOP, -30.));
        super::stadium::flagpole(
            v,
            foot,
            8.,
            Vec3::new(0.9, 0., 0.3),
            (3 + side as i32) as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_bowls_are_railed_and_the_pit_is_dressed() {
        for (name, x) in BOWLS {
            let centre = Vec3::new(x, MID, 0.5);
            let ring = speedway::facets(MAP, &format!("BANK_Bowl_{name}_"), centre);
            assert_eq!(ring.len(), 18, "{name}");
            for pair in ring.windows(2) {
                assert!(pair[0][3].distance(pair[1][2]) < 0.05, "{name}");
            }
        }
        let mut v = Vec::new();
        dress(&mut v);
        let dressed = v.len();
        landscape(&mut v);
        assert!(dressed > 8_000, "{dressed}");
        assert!(v.len() > dressed + 1_000);
        // Nothing that stands in the pit is a hull a rider could not see.
        assert!(v.iter().all(|p| p.p.iter().all(|c| c.is_finite())));
    }
}
