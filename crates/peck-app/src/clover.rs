//! Clover Downs: what stands round the hulls. The turf, bankings, beds and
//! bales are the hulls themselves; this adds the country beyond the nets,
//! a white rail along the top of each banking and the painted fast line,
//! flowers in the beds, bunting, trees and the marquees of a race day.
use super::speedway::{self, Paint};
use super::{Vertex, beam, graphics, tri};
use glam::Vec3;
use peck_session::ArenaId;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.52, 0.58, 0.36];
const RAIL: Paint = [0.94, 0.93, 0.87];
const CHALK: Paint = [0.96, 0.95, 0.88];
const MAP: ArenaId = ArenaId::Clover;
const LEAVES: [char; 4] = ['E', 'N', 'W', 'S'];

/// Open meadow out to a clear sky.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.40, 0.57, 0.28]);
    speedway::sky(v, 21., [0.80, 0.98, 1.12]);
}

/// The middle of each leaf, in the order of [`LEAVES`].
fn centres() -> impl Iterator<Item = (char, Vec3)> {
    let rounds = MAP.spec().map_or(&[][..], |spec| spec.rounds);
    LEAVES.into_iter().zip(rounds.iter().map(|r| r.centre))
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    let mut ends = Vec::new();
    for (leaf, centre) in centres() {
        let ring = speedway::facets(MAP, &format!("BANK_High_{leaf}_"), centre);
        speedway::rail(v, &ring, centre, RAIL);
        speedway::fast_line(v, &ring, CHALK);
        if let (Some(first), Some(last)) = (ring.first(), ring.last()) {
            ends.push((first[2], last[3]));
        }
        flowers(v, centre, leaf as u32);
        // A flag at the far point of each leaf.
        let out = centre.normalize_or_zero();
        let foot = graphics(centre + out * 47.5 + Vec3::Y * 8.9);
        super::stadium::flagpole(v, foot, 7., Vec3::new(0.8, 0., 0.6), leaf as u32);
    }
    // Bunting across each gap between neighbouring leaves, on tall poles.
    for i in 0..ends.len() {
        let (a, b) = (ends[i].1, ends[(i + 1) % ends.len()].0);
        let (a, b) = (
            graphics(a.with_y(0.)) + Vec3::Y * 7.,
            graphics(b.with_y(0.)) + Vec3::Y * 7.,
        );
        for top in [a, b] {
            beam(v, top.with_y(0.), top, 0.1, RAIL);
        }
        super::stadium::bunting(v, a, b, 0.9, 11 + i as u32);
        super::stadium::bunting(v, a - Vec3::Y * 2.2, b - Vec3::Y * 2.2, 0.7, 23 + i as u32);
    }
    outside(v);
}

/// Flowers standing in a leaf's bed.
fn flowers(v: &mut Vec<Vertex>, centre: Vec3, seed: u32) {
    const PETALS: [Paint; 4] = [
        [0.88, 0.22, 0.26],
        [0.96, 0.80, 0.22],
        [0.95, 0.93, 0.90],
        [0.62, 0.36, 0.78],
    ];
    for i in 0..90u32 {
        let a = (i * 37 + seed * 11) as f32 * 0.618 * std::f32::consts::TAU;
        let r = 6.3 * ((i as f32 + 0.5) / 90.).sqrt();
        let foot = graphics(centre + Vec3::new(a.cos() * r, 0.9, a.sin() * r));
        let height = 0.35 + 0.2 * ((i * 7 + seed) % 5) as f32 / 4.;
        let head = foot + Vec3::Y * height;
        beam(v, foot, head, 0.02, [0.24, 0.42, 0.18]);
        let colour = PETALS[((i + seed) % 4) as usize];
        for turn in [0., 1.57] {
            let side = Vec3::new(f32::cos(a + turn), 0., f32::sin(a + turn)) * 0.16;
            tri(
                v,
                head - side,
                head + side,
                head + Vec3::Y * 0.2,
                colour,
                4.,
            );
            tri(
                v,
                head + side,
                head - side,
                head + Vec3::Y * 0.2,
                colour,
                4.,
            );
        }
    }
}

/// Beyond the nets: trees in the four corners, and the marquees.
fn outside(v: &mut Vec<Vertex>) {
    let clear =
        |p: Vec3| p.length() > 56. && centres().all(|(_, centre)| (p - centre).length() > 54.);
    for i in 0..110u32 {
        let a = i as f32 * 2.399963;
        let r = 64. + (i % 13) as f32 * 9.5;
        let foot = Vec3::new(a.cos() * r, -0.4, a.sin() * r);
        if clear(foot) && (foot - Vec3::new(88., 0., 88.)).length() > 26. {
            speedway::tree(v, foot, 0.8 + (i % 5) as f32 * 0.14, a);
        }
    }
    // The members' marquees stand in the north-east corner, the beer tent opposite.
    speedway::marquee(
        v,
        Vec3::new(84., 0., 84.),
        22.,
        9.,
        -0.785,
        [0.80, 0.24, 0.22],
    );
    speedway::marquee(
        v,
        Vec3::new(100., 0., 68.),
        12.,
        7.,
        -0.785,
        [0.20, 0.42, 0.62],
    );
    speedway::marquee(
        v,
        Vec3::new(-86., 0., -86.),
        18.,
        8.,
        -0.785,
        [0.93, 0.74, 0.22],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_leaf_has_a_rail_and_a_painted_line_round_its_banking() {
        for (leaf, centre) in centres() {
            let ring = speedway::facets(MAP, &format!("BANK_High_{leaf}_"), centre);
            assert_eq!(ring.len(), 44, "{leaf}");
            for pair in ring.windows(2) {
                // Each facet starts where the last one ended, inside and out.
                assert!(pair[0][1].distance(pair[1][0]) < 0.05, "{leaf}");
                assert!(pair[0][3].distance(pair[1][2]) < 0.05, "{leaf}");
                let gap = pair[0][2].distance(pair[0][3]);
                assert!((3. ..8.).contains(&gap), "{leaf}: {gap}");
            }
        }
        assert_eq!(centres().count(), 4);
        let mut v = Vec::new();
        dress(&mut v);
        landscape(&mut v);
        assert!(v.len() > 10_000);
    }
}
