//! Mirage Serpent: what stands round the hulls. A salt flat at golden hour:
//! pale ground to a low sun, a mirage along the horizon, rope rails on the
//! bankings of the two bends and the two roundabouts, the painted fast
//! line, marker posts down the straights and a timing gantry.
use super::speedway::{self, Paint};
use super::{Vertex, beam, graphics, quad};
use glam::Vec3;
use peck_session::ArenaId;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.93, 0.88, 0.80];
const RAIL: Paint = [0.62, 0.24, 0.16];
const INK: Paint = [0.20, 0.33, 0.40];
const MAP: ArenaId = ArenaId::Serpent;
/// Each banking's name and the middle of its ring: the bends, then the
/// roundabouts.
const BENDS: [(&str, f32, f32); 4] = [
    ("EN", 68., 45.),
    ("WS", -68., -45.),
    ("RW", -68., 90.),
    ("RE", 68., -90.),
];

/// Salt out to the sky, and the shimmer of water that is not there.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.93, 0.88, 0.80]);
    speedway::sky(v, 24., [1.10, 0.93, 0.78]);
    let ring = |i: u32, radius: f32, height: f32| {
        let a = i as f32 * std::f32::consts::TAU / 64.;
        Vec3::new(a.cos() * radius, height, a.sin() * radius)
    };
    for i in 0..64 {
        // A pale band lying on the flat, a long way off.
        quad(
            v,
            [
                ring(i + 1, 330., -1.7),
                ring(i, 330., -1.7),
                ring(i, 400., -1.5),
                ring(i + 1, 400., -1.5),
            ],
            [1.25, 1.12, 1.0],
            4.,
        );
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    for (name, x, z) in BENDS {
        let centre = Vec3::new(x, 0., z);
        let ring = speedway::facets(MAP, &format!("BANK_High_{name}_"), centre);
        speedway::rail(v, &ring, centre, RAIL);
        speedway::fast_line(v, &ring, INK);
    }
    // A dashed line down the middle of each straight, and marker posts
    // along its edges to judge speed against.
    for z in [90., 0., -90.] {
        speedway::dashes(v, Vec3::new(-44., 0., z), Vec3::new(44., 0., z), 0.5, INK);
        for step in -3..=3 {
            let x = step as f32 * 15.;
            for side in [-11.5, 11.5] {
                if z == 0. && x.abs() < 14. {
                    continue;
                }
                let bands = [[0.86, 0.24, 0.16], [0.96, 0.94, 0.88]];
                speedway::marker(v, Vec3::new(x, 0., z + side), bands);
            }
        }
    }
    // The timing gantry over the north straight.
    let (west, east) = (Vec3::new(-30., 0., 78.), Vec3::new(-30., 0., 101.));
    let (a, b) = (graphics(west), graphics(east));
    for foot in [a, b] {
        beam(v, foot, foot + Vec3::Y * 7.5, 0.22, RAIL);
    }
    beam(v, a + Vec3::Y * 7.5, b + Vec3::Y * 7.5, 0.3, RAIL);
    beam(v, a + Vec3::Y * 6.3, b + Vec3::Y * 6.3, 0.12, RAIL);
    super::stadium::bunting(v, a + Vec3::Y * 6.2, b + Vec3::Y * 6.2, 0.4, 5);
    // Wind flags where each bend's banking begins.
    for (_, x, z) in &BENDS[..2] {
        let (x, z) = (*x, *z);
        let foot = graphics(Vec3::new(x, 0., z + 56.5 * z.signum()));
        super::stadium::flagpole(
            v,
            foot + Vec3::Y * 0.2,
            9.,
            Vec3::new(1., 0., 0.2),
            x as u32,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_bend_has_a_rail_and_a_painted_line_round_its_banking() {
        for (name, x, z) in BENDS {
            let centre = Vec3::new(x, 0., z);
            let ring = speedway::facets(MAP, &format!("BANK_High_{name}_"), centre);
            assert_eq!(ring.len(), 28, "{name}");
            for pair in ring.windows(2) {
                assert!(pair[0][3].distance(pair[1][2]) < 0.05, "{name}");
            }
        }
        let mut v = Vec::new();
        dress(&mut v);
        landscape(&mut v);
        assert!(v.len() > 5_000);
    }
}
