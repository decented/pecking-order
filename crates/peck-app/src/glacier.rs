//! Glacier Pipe: a glacial valley at dawn, blue-white walls round an ice
//! river under a pink sky, orange poles on the nets and strings of flags
//! across the valley.
use super::speedway::{self, Paint};
use super::{Vertex, beam, graphics};
use glam::Vec3;
use peck_session::ArenaId;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.94, 0.97, 1.0];
const MAP: ArenaId = ArenaId::Glacier;
const LINE: Paint = [0.95, 0.45, 0.30];
const POLE: Paint = [1.0, 0.45, 0.12];
const FLAGS: [Paint; 4] = [
    [0.95, 0.30, 0.25],
    [0.98, 0.85, 0.25],
    [0.25, 0.55, 0.95],
    [0.95, 0.95, 0.95],
];

/// Snowfields and dark pines out to the peaks, under a dawn sky.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.86, 0.90, 0.96]);
    speedway::sky(v, 24., [1.02, 0.86, 0.92]);
    for k in 0..40 {
        let a = k as f32 * 0.157 + 0.1;
        let out = 120. + 60. * ((k * 5 % 11) as f32 / 11.);
        let foot = graphics(Vec3::new(a.cos() * out, -0.5, a.sin() * out * 1.4));
        let size = 0.8 + 0.5 * ((k % 4) as f32 / 3.);
        beam(
            v,
            foot,
            foot + Vec3::Y * 2. * size,
            0.25 * size,
            [0.30, 0.22, 0.16],
        );
        for (tier, width) in [(1.6, 2.6), (3.6, 2.0), (5.4, 1.3), (7.0, 0.7)] {
            super::stadium::canopy(
                v,
                foot + Vec3::Y * tier * size,
                width * size,
                k as f32 + tier,
                [0.13, 0.27, 0.22],
            );
        }
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    // The fast line high on the face, up each side and round the head.
    for prefix in ["BANK_Face_E_", "BANK_Face_W_"] {
        let face = speedway::facets(MAP, prefix, Vec3::new(0., 0., 300.));
        speedway::fast_line(v, &face, LINE);
    }
    for (prefix, x) in [("BOWL_Face_E_", 18.), ("BOWL_Face_W_", -18.)] {
        let bowl = speedway::facets(MAP, prefix, Vec3::new(x, 0., 66.));
        speedway::fast_line(v, &bowl, LINE);
    }
    // Orange poles along the nets, and the river's edges flagged.
    for k in 0..12 {
        let z = -100. + k as f32 * 18.;
        for side in [-1., 1.] {
            let foot = graphics(Vec3::new(side * 56.4, 0., z));
            let top = foot
                + Vec3::Y
                    * (if z > -40. {
                        20.
                    } else {
                        6. + (z + 92.).max(0.) * 0.28
                    });
            beam(v, foot, top, 0.12, POLE);
        }
        for side in [-1., 1.] {
            speedway::marker(v, Vec3::new(side * 8.2, 0., z), [POLE, [0.95; 3]]);
        }
    }
    // Strings of flags across the valley, deck to deck.
    for (n, z) in [-20., 15., 45.].into_iter().enumerate() {
        let (a, b) = (Vec3::new(-50., 22., z), Vec3::new(50., 22., z));
        for k in 0..40 {
            let t0 = k as f32 / 40.;
            let t1 = (k + 1) as f32 / 40.;
            let sag = |t: f32| Vec3::Y * (-6. * 4. * t * (1. - t));
            let (p, q) = (a.lerp(b, t0) + sag(t0), a.lerp(b, t1) + sag(t1));
            beam(v, graphics(p), graphics(q), 0.03, [0.2; 3]);
            if k % 2 == 0 {
                let flag = FLAGS[(k / 2 + n) % FLAGS.len()];
                beam(v, graphics(p), graphics(p - Vec3::Y * 0.9), 0.22, flag);
            }
        }
    }
}
