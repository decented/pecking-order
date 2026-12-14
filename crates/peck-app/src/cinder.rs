//! Cinder Cone: what stands round the hulls. The inside of a volcano at
//! dusk: black cinder under an ember sky, the fast line and the ledges'
//! edges picked out in orange, lava glowing in the floor's cracks and steam
//! standing over its vents.
use super::speedway::{self, Paint};
use super::{Vertex, graphics, quad};
use glam::Vec3;
use peck_session::ArenaId;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.34, 0.30, 0.30];
const EMBER: Paint = [1.25, 0.52, 0.16];
const EDGE: Paint = [0.95, 0.42, 0.14];
const MAP: ArenaId = ArenaId::Cinder;
/// Where steam rises from the floor, clear of the boulders and the pads.
const VENTS: [(f32, f32); 5] = [(0., 0.), (-9., 30.), (36., 14.), (8., -30.), (-40., -16.)];

/// The cone's outer slopes falling away to a dark plain, under a dusk sky.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.15, 0.13, 0.14]);
    speedway::sky(v, 24., [0.98, 0.58, 0.44]);
    let ring = |i: u32, radius: f32, height: f32| {
        let a = i as f32 * std::f32::consts::TAU / 48.;
        Vec3::new(a.cos() * radius, height, a.sin() * radius)
    };
    for i in 0..48 {
        let shade = 0.17 + 0.03 * (i as f32 * 2.3).sin();
        quad(
            v,
            [
                ring(i + 1, 106.2, 22.),
                ring(i, 106.2, 22.),
                ring(i, 215., -2.),
                ring(i + 1, 215., -2.),
            ],
            [shade, shade * 0.92, shade * 0.95],
            13.,
        );
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    let centre = Vec3::ZERO;
    // The fast line glows along the whole banking.
    let bank = speedway::facets(MAP, "BANK_High_", centre);
    speedway::fast_line(v, &bank, EMBER);
    // Each ledge's inner edge is marked: beyond it is the drop.
    for facet in speedway::facets(MAP, "ROAD_Spiral_", centre) {
        let [a, b, c, d] = facet;
        let in_from = |from: Vec3, to: Vec3| from + (to - from) * 0.03;
        speedway::paint(v, [a, b, in_from(b, d), in_from(a, c)], EDGE);
    }
    // Lava in the cracks of the floor, brightest at the middle.
    let glow = |v: &mut Vec<Vertex>, at: Vec3, along: Vec3, length: f32, width: f32| {
        let across = Vec3::new(-along.z, 0., along.x) * width;
        let (p, q) = (at - along * length, at + along * length);
        speedway::paint(v, [p - across, q - across, q + across, p + across], EMBER);
    };
    for k in 0..9 {
        let turn = k as f32 * 0.698 + 0.2;
        let out = Vec3::new(turn.cos(), 0., turn.sin());
        let bend = Vec3::new((turn + 0.5).cos(), 0., (turn + 0.5).sin());
        glow(v, out * 6., out, 3.2, 0.16);
        glow(v, out * 11.2 + bend * 1.4, bend, 2.6, 0.12);
    }
    for &(x, z) in &VENTS {
        let foot = Vec3::new(x, 0., z);
        // A ring of scorched rock, a glowing throat and the steam over it.
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::FRAC_PI_4;
            let out = Vec3::new(a.cos(), 0., a.sin());
            let side = Vec3::new(-out.z, 0., out.x);
            glow(v, foot + out * 1.1, side, 0.46, 0.14);
        }
        for (k, (rise, size)) in [(0.9, 0.7), (1.9, 1.0), (3.1, 1.35), (4.6, 1.8)]
            .into_iter()
            .enumerate()
        {
            let drift = Vec3::new(0.5, 0., 0.25) * rise * 0.22;
            let pale = 0.80 - 0.05 * k as f32;
            super::stadium::canopy(
                v,
                graphics(foot + Vec3::Y * rise + drift),
                size,
                x + z + k as f32,
                [pale, pale * 0.93, pale * 0.9],
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_road_and_its_banking_wind_unbroken_from_the_floor_to_the_plateau() {
        for prefix in ["ROAD_Spiral_", "BANK_High_"] {
            let ring = speedway::facets(MAP, prefix, Vec3::ZERO);
            assert_eq!(ring.len(), 72, "{prefix}");
            for pair in ring.windows(2) {
                assert!(pair[0][1].distance(pair[1][0]) < 0.05, "{prefix}");
                assert!(pair[0][3].distance(pair[1][2]) < 0.05, "{prefix}");
            }
            assert!(ring[0][0].y < 0.1 && ring[71][1].y > 13.9, "{prefix}");
        }
        // No vent under a boulder, a pad or a start.
        let spec = MAP.spec().unwrap();
        for (x, z) in VENTS {
            let vent = Vec3::new(x, 0., z);
            let clear = |p: Vec3| (p - vent).with_y(0.).length() > 4.;
            assert!(spec.rounds.iter().all(|r| clear(r.centre)), "{vent}");
            assert!(spec.pads.iter().all(|p| clear(p.1)), "{vent}");
            assert!(spec.starts.iter().all(|s| clear(s.at)), "{vent}");
        }
        let mut v = Vec::new();
        dress(&mut v);
        landscape(&mut v);
        assert!(v.len() > 4_000);
    }
}
