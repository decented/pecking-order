//! Polder Mill: what stands round the hulls. A Dutch polder under a big
//! sky: tulips in rows across the fields, canals beside the causeways, a
//! white rail and a painted line round each banking, the mill's cap, gallery
//! and turning rotor, and flat country with trees and far mills beyond.
use super::mover_draw::{self, crate_box, face, patch, sheet};
use super::speedway::{self, Paint};
use super::{Vertex, beam, graphics, tri};
use glam::Vec3;
use peck_session::ArenaId;
use std::f32::consts::TAU;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.50, 0.56, 0.33];
const RAIL: Paint = [0.95, 0.94, 0.90];
const CHALK: Paint = [0.97, 0.96, 0.90];
const WATER: Paint = [0.29, 0.50, 0.66];
const OAK: Paint = [0.38, 0.27, 0.18];
const THATCH: Paint = [0.34, 0.29, 0.22];
const MAP: ArenaId = ArenaId::Polder;
const DIKE: f32 = 3.;
/// Each bend's name and the quarter it lies in.
const BENDS: [(&str, f32, f32); 4] = [
    ("NE", 53., 53.),
    ("NW", -53., 53.),
    ("SW", -53., -53.),
    ("SE", 53., -53.),
];
const TULIPS: [Paint; 6] = [
    [0.86, 0.13, 0.16],
    [0.97, 0.80, 0.12],
    [0.93, 0.42, 0.62],
    [0.52, 0.22, 0.60],
    [0.96, 0.95, 0.90],
    [0.95, 0.48, 0.10],
];

/// A flat cloud, seen from below.
fn cloud(v: &mut Vec<Vertex>, at: Vec3, size: f32, seed: f32) {
    for puff in 0..4 {
        let k = puff as f32;
        let middle =
            at + Vec3::new((seed + k * 2.1).cos(), 0.05 * k, (seed * 1.3 + k).sin()) * size * 0.55;
        let (rx, rz) = (size * (0.7 + 0.2 * (seed + k).sin()), size * 0.42);
        let rim = |i: i32| {
            let a = i as f32 * TAU / 10.;
            middle + Vec3::new(a.cos() * rx, 0., a.sin() * rz)
        };
        for i in 0..10 {
            let shade = 1.18 - 0.05 * k;
            let mut p = [middle, rim(i), rim(i + 1)].map(graphics);
            // Seen from below only.
            if (p[1] - p[0]).cross(p[2] - p[0]).y > 0. {
                p.swap(1, 2);
            }
            tri(v, p[0], p[1], p[2], [shade, shade, shade * 1.02], 4.);
        }
    }
}

/// A far windmill, small on the horizon.
fn far_mill(v: &mut Vec<Vertex>, foot: Vec3, turn: f32) {
    let top = foot + Vec3::Y * 15.;
    beam(v, graphics(foot), graphics(top), 3.2, [0.52, 0.44, 0.36]);
    beam(v, graphics(top), graphics(top + Vec3::Y * 3.), 2.2, THATCH);
    let towards = (-foot).with_y(0.).normalize_or_zero();
    let side = towards.cross(Vec3::Y);
    let hub = top + towards * 3.4 + Vec3::Y * 0.5;
    for blade in 0..4 {
        let a = turn + blade as f32 * TAU / 4.;
        let out = side * a.cos() + Vec3::Y * a.sin();
        beam(v, graphics(hub), graphics(hub + out * 13.), 0.5, RAIL);
    }
}

/// Green out to a wide pale sky, with clouds, trees and far mills.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.37, 0.57, 0.28]);
    speedway::sky(v, 21., [0.86, 1.0, 1.16]);
    for k in 0..16 {
        let a = k as f32 * TAU / 16. + 0.2 * (k as f32 * 1.9).sin();
        let far = 250. + 120. * (k as f32 * 2.7).sin().abs();
        let high = 190. + 40. * (k as f32 * 1.3).cos().abs();
        let at = Vec3::new(a.cos() * far, high, a.sin() * far);
        cloud(v, at, 46. + 18. * (k as f32 * 0.7).sin(), k as f32 * 3.1);
    }
    // A row of trees along each side, beyond the nets.
    let half = MAP.half_width();
    for side in 0..4 {
        for k in -6..=6 {
            let along = k as f32 * 19. + 6. * (k as f32 * 1.7 + side as f32).sin();
            let out = half + 16. + 5. * (k as f32 * 2.3).cos();
            let (x, z) = match side {
                0 => (along, out),
                1 => (along, -out),
                2 => (out, along),
                _ => (-out, along),
            };
            let size = 1.25 + 0.3 * (along * 0.3).sin();
            speedway::tree(v, Vec3::new(x, -2., z), size, along + side as f32);
        }
    }
    for (k, (x, z)) in [(-260., 180.), (300., 90.), (150., -290.), (-190., -260.)]
        .into_iter()
        .enumerate()
    {
        far_mill(v, Vec3::new(x, -2., z), 0.4 + k as f32);
    }
    // The canal round the outside, and a long one away to the horizon.
    let ring = half + 7.;
    for side in 0..4 {
        let (a, b) = match side {
            0 => (Vec3::new(-ring, -2., ring), Vec3::new(ring, -2., ring)),
            1 => (Vec3::new(ring, -2., ring), Vec3::new(ring, -2., -ring)),
            2 => (Vec3::new(ring, -2., -ring), Vec3::new(-ring, -2., -ring)),
            _ => (Vec3::new(-ring, -2., -ring), Vec3::new(-ring, -2., ring)),
        };
        let across = (b - a).normalize().cross(Vec3::Y) * 3.5;
        patch(v, [a - across, b - across, b + across, a + across], WATER);
    }
    patch(
        v,
        [
            Vec3::new(ring, -2., -4.),
            Vec3::new(430., -2., -4.),
            Vec3::new(430., -2., 4.),
            Vec3::new(ring, -2., 4.),
        ],
        WATER,
    );
}

/// Whether a tulip may grow at (x, z): in a field, clear of the island, the
/// causeways, the dike's foot, the pads and the pump houses.
fn field(x: f32, z: f32) -> bool {
    let (ax, az) = (x.abs(), z.abs());
    let island = (x * x + z * z).sqrt() < 43.;
    let causeway = ax < 15. || az < 15.;
    let dike = ax > 77. || az > 77.;
    let bend = ax > 53. && az > 53. && ((ax - 53.).powi(2) + (az - 53.).powi(2)).sqrt() > 24.;
    let pad = ((ax - 40.).powi(2) + (az - 40.).powi(2)).sqrt() < 5.5;
    let pump = ((ax - 58.).powi(2) + (az - 58.).powi(2)).sqrt() < 7.5;
    !(island || causeway || dike || bend || pad || pump)
}

/// Rows of tulips across the four fields, a colour to a row.
fn tulips(v: &mut Vec<Vertex>) {
    for row in -24..=24 {
        let z = row as f32 * 3.2;
        let colour = TULIPS[(row + 24) as usize % TULIPS.len()];
        let mut x = -78.;
        while x < 78. {
            let (from, to) = (x, x + 4.);
            x = to;
            if !(field(from + 0.3, z) && field(to - 0.3, z)) {
                continue;
            }
            // The blooms, and the leaves under them.
            let middle = Vec3::new((from + to) / 2., 0.24, z);
            let (a, b, c, d) = (
                Vec3::new(from, 0.33, z - 0.5),
                Vec3::new(to, 0.33, z - 0.5),
                Vec3::new(to, 0.33, z + 0.5),
                Vec3::new(from, 0.33, z + 0.5),
            );
            face(v, [a, b, c], middle - Vec3::Y, colour);
            face(v, [c, d, a], middle - Vec3::Y, colour);
            let green = [0.20, 0.44, 0.18];
            for (p, q) in [(a, b), (c, d)] {
                let (low_p, low_q) = (p.with_y(0.02), q.with_y(0.02));
                face(v, [p, q, low_q], middle, green);
                face(v, [low_q, low_p, p], middle, green);
            }
        }
    }
}

/// The mill's cap, its gallery and its door.
fn mill(v: &mut Vec<Vertex>) {
    let top = Vec3::new(0., DIKE + 22., 0.);
    // A thatched cap: a low cone over the tower's top.
    let rim = |k: i32, radius: f32, y: f32| {
        let a = k as f32 * TAU / 12.;
        Vec3::new(a.cos() * radius, y, a.sin() * radius)
    };
    let peak = top + Vec3::Y * 4.2;
    for k in 0..12 {
        face(
            v,
            [peak, rim(k, 5.6, top.y - 0.2), rim(k + 1, 5.6, top.y - 0.2)],
            top,
            THATCH.map(|c| c * (0.92 + 0.12 * (k % 2) as f32)),
        );
        face(
            v,
            [
                top - Vec3::Y * 0.2,
                rim(k, 5.6, top.y - 0.2),
                rim(k + 1, 5.6, top.y - 0.2),
            ],
            peak,
            OAK,
        );
    }
    // The gallery the booms are carried on, with its rail.
    let deck = DIKE + 10.2;
    for k in 0..12 {
        let (a, b) = (rim(k, 7.4, deck), rim(k + 1, 7.4, deck));
        let (c, d) = (rim(k + 1, 5.4, deck), rim(k, 5.4, deck));
        sheet(v, [a, b, c, d], OAK);
        beam(v, graphics(a), graphics(a + Vec3::Y * 1.1), 0.06, RAIL);
        beam(
            v,
            graphics(a + Vec3::Y * 1.1),
            graphics(b + Vec3::Y * 1.1),
            0.05,
            RAIL,
        );
        beam(v, graphics(rim(k, 5.6, deck - 2.4)), graphics(a), 0.07, OAK);
    }
    // A door facing each causeway, and a window over it.
    for quarter in 0..4 {
        let out = mover_draw::along(quarter as f32 * TAU / 4.);
        let side = out.cross(Vec3::Y);
        let at = out * 6.38 + Vec3::Y * (DIKE + 1.2);
        crate_box(
            v,
            at,
            side,
            out,
            Vec3::new(0.8, 1.2, 0.12),
            [0.16, 0.36, 0.30],
        );
        let window = out * 5.9 + Vec3::Y * (DIKE + 6.5);
        crate_box(
            v,
            window,
            side,
            out,
            Vec3::new(0.5, 0.6, 0.12),
            [0.20, 0.24, 0.30],
        );
    }
}

/// The rotor on the mill's cap, as it stands at `tick`: four lattice
/// blades turning high over the island. It is for show; the sails that
/// sweep the island are the obstacles.
pub(super) fn rotor(v: &mut Vec<Vertex>, tick: u32) {
    let hub = Vec3::new(0., DIKE + 23.5, 6.2);
    beam(v, graphics(hub - Vec3::Z * 4.), graphics(hub), 0.35, OAK);
    let turn = (tick % 600) as f32 * TAU / 600.;
    for blade in 0..4 {
        let a = turn + blade as f32 * TAU / 4.;
        let out = Vec3::X * a.cos() + Vec3::Y * a.sin();
        let across = Vec3::X * -a.sin() + Vec3::Y * a.cos();
        beam(v, graphics(hub), graphics(hub + out * 13.), 0.12, OAK);
        for k in 0..6 {
            let r = 3. + k as f32 * 2.;
            beam(
                v,
                graphics(hub + out * r),
                graphics(hub + out * r + across * 2.2),
                0.05,
                OAK,
            );
        }
        beam(
            v,
            graphics(hub + out * 3. + across * 2.2),
            graphics(hub + out * 13. + across * 2.2),
            0.05,
            OAK,
        );
        sheet(
            v,
            [
                hub + out * 3.2 + across * 0.15,
                hub + out * 12.8 + across * 0.15,
                hub + out * 12.8 + across * 2.05,
                hub + out * 3.2 + across * 2.05,
            ],
            [0.94, 0.90, 0.78],
        );
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    mover_draw::markings(v, MAP);
    for (name, x, z) in BENDS {
        let centre = Vec3::new(x, 0., z);
        let ring = speedway::facets(MAP, &format!("BANK_High_{name}_"), centre);
        speedway::rail(v, &ring, centre, RAIL);
        speedway::fast_line(v, &ring, CHALK);
        // A flag at the outside of each bend.
        let out = centre.normalize_or_zero();
        let foot = graphics(centre + out * 52. + Vec3::Y * (DIKE + 0.2));
        super::stadium::flagpole(v, foot, 8., Vec3::new(0.9, 0., 0.4), x as i32 as u32);
    }
    tulips(v);
    mill(v);
    // A canal along both sides of each causeway, a dashed line down the
    // middle of it, and white posts along its edges.
    for quarter in 0..4 {
        let out = mover_draw::along(quarter as f32 * TAU / 4.);
        let side = out.cross(Vec3::Y);
        for flank in [-1., 1.] {
            let (a, b) = (
                out * 41. + side * (12.6 * flank),
                out * 78. + side * (12.6 * flank),
            );
            patch(
                v,
                [
                    a - side * 1.3,
                    b - side * 1.3,
                    b + side * 1.3,
                    a + side * 1.3,
                ],
                WATER,
            );
            for step in 0..6 {
                let at = out * (38. + step as f32 * 8.) + side * (4.6 * flank) + Vec3::Y * DIKE;
                speedway::marker(v, at, [RAIL, [0.16, 0.32, 0.56]]);
            }
        }
        speedway::dashes(
            v,
            out * 36. + Vec3::Y * DIKE,
            out * 84. + Vec3::Y * DIKE,
            0.35,
            CHALK,
        );
        // And down the middle of the dike's straight on that side.
        let middle = out * 93. + Vec3::Y * DIKE;
        speedway::dashes(v, middle - side * 50., middle + side * 50., 0.45, CHALK);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bend_is_railed_and_tulips_keep_to_the_fields() {
        for (name, x, z) in BENDS {
            let centre = Vec3::new(x, 0., z);
            let ring = speedway::facets(MAP, &format!("BANK_High_{name}_"), centre);
            assert_eq!(ring.len(), 14, "{name}");
            for pair in ring.windows(2) {
                assert!(pair[0][3].distance(pair[1][2]) < 0.05, "{name}");
            }
        }
        // No tulips on a pad, a start on the flat, the island or a causeway.
        let spec = MAP.spec().unwrap();
        for (_, pad) in &spec.pads {
            assert!(!field(pad.x, pad.z), "{pad}");
        }
        assert!(!field(0., 30.) && !field(60., 0.) && field(30., 60.));
        let mut v = Vec::new();
        dress(&mut v);
        let dressed = v.len();
        landscape(&mut v);
        rotor(&mut v, 77);
        assert!(dressed > 10_000, "{dressed}");
        assert!(v.len() > dressed + 2_000);
        assert!(v.iter().all(|p| p.p.iter().all(|c| c.is_finite())));
    }
}
