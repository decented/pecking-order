//! Red Mesa: orange table rocks at noon over white salt pan and rippled
//! sand, acacias, and a haze over the thermals.
use super::speedway::{self, Paint};
use super::{Vertex, beam, graphics};
use glam::Vec3;
use peck_session::ArenaId;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.86, 0.64, 0.42];
const MAP: ArenaId = ArenaId::Mesa;
const LINE: Paint = [0.98, 0.92, 0.80];
const MESAS: [(f32, f32); 4] = [(52., 52.), (52., -52.), (-52., 52.), (-52., -52.)];

/// Sand out to far buttes, under a turquoise noon.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.85, 0.66, 0.43]);
    speedway::sky(v, 21., [0.78, 1.0, 1.05]);
    for k in 0..14 {
        let a = k as f32 * 0.449 + 0.2;
        let out = 240. + 40. * ((k * 3 % 5) as f32 / 5.);
        let at = Vec3::new(a.cos() * out, -1., a.sin() * out);
        let (wide, tall) = (
            14. + 10. * ((k % 3) as f32),
            18. + 14. * ((k * 5 % 4) as f32),
        );
        for ring in 0..6 {
            let y = tall * ring as f32 / 6.;
            super::stadium::canopy(
                v,
                graphics(at + Vec3::Y * y),
                wide * (1. - 0.05 * ring as f32),
                k as f32,
                [0.72, 0.38, 0.24],
            );
        }
    }
    for k in 0..30 {
        let a = k as f32 * 0.31;
        let out = 125. + 35. * ((k * 7 % 9) as f32 / 9.);
        acacia(
            v,
            Vec3::new(a.cos() * out, -0.5, a.sin() * out),
            1. + 0.3 * ((k % 3) as f32),
            k as f32,
        );
    }
}

/// A flat-topped acacia.
fn acacia(v: &mut Vec<Vertex>, foot: Vec3, size: f32, seed: f32) {
    let foot = graphics(foot);
    let fork = foot + Vec3::Y * 3.5 * size;
    beam(v, foot, fork, 0.22 * size, [0.38, 0.28, 0.20]);
    for k in 0..3 {
        let a = seed + k as f32 * 2.1;
        let tip = fork + Vec3::new(a.cos() * 2.2, 1.2, a.sin() * 2.2) * size;
        beam(v, fork, tip, 0.12 * size, [0.38, 0.28, 0.20]);
        super::stadium::canopy(
            v,
            tip + Vec3::Y * 0.3 * size,
            2.6 * size,
            seed + k as f32,
            [0.42, 0.50, 0.22],
        );
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    // The fast line round each mesa's skirt, where a gallop circles it.
    for (i, (x, z)) in MESAS.into_iter().enumerate() {
        let skirt = speedway::facets(MAP, &format!("BANK_Skirt_{i}_"), Vec3::new(x, 0., z));
        speedway::fast_line(v, &skirt, LINE);
    }
    // Cairns along the pan so its speed reads.
    for k in 0..16 {
        let t = k as f32 * std::f32::consts::TAU / 16.;
        let at = Vec3::new(t.cos(), 0., t.sin()) * 104.5;
        let at = at.clamp(Vec3::splat(-104.5), Vec3::splat(104.5));
        speedway::marker(v, at, [[0.72, 0.38, 0.24], LINE]);
    }
}
