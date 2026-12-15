//! The Flyover: a broken motorway bridge over a wet lot at night, lit
//! by sodium lamps, a crane over the hole and the city far off.
use super::speedway::{self, Paint};
use super::{Vertex, beam, graphics, quad};
use glam::Vec3;
use peck_session::ArenaId;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.30, 0.30, 0.32];
const MAP: ArenaId = ArenaId::Flyover;
const PAINT: Paint = [0.98, 0.80, 0.22];
const WHITE: Paint = [0.92, 0.92, 0.90];
const SODIUM: Paint = [2.4, 1.4, 0.45];
const POST: Paint = [0.30, 0.31, 0.33];
const CRANE: Paint = [0.95, 0.70, 0.10];
const CONE: Paint = [1.0, 0.40, 0.10];

/// The lot runs out to a city skyline, lit windows under a night sky.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.10, 0.10, 0.12]);
    speedway::sky(v, 24., [0.22, 0.25, 0.42]);
    for k in 0..48 {
        let a = k as f32 * std::f32::consts::TAU / 48.;
        let out = 230. + 50. * ((k * 7 % 5) as f32 / 5.);
        let tall = 20. + 60. * ((k * 11 % 7) as f32 / 7.);
        let (c, s) = (a.cos(), a.sin());
        let side = Vec3::new(-s, 0., c) * 9.;
        let foot = Vec3::new(c * out, -1., s * out);
        let face = [
            foot - side,
            foot + side,
            foot + side + Vec3::Y * tall,
            foot - side + Vec3::Y * tall,
        ]
        .map(graphics);
        let shade = [0.07, 0.07, 0.10];
        quad(v, face, shade, 4.);
        quad(v, [face[3], face[2], face[1], face[0]], shade, 4.);
        for row in 0..(tall / 6.) as i32 {
            if (row + k) % 3 == 0 {
                continue;
            }
            let at = foot + Vec3::Y * (4. + row as f32 * 6.) - Vec3::new(c, 0., s) * 0.3;
            beam(
                v,
                graphics(at - side * 0.7),
                graphics(at + side * 0.7),
                0.5,
                [1.3, 1.0, 0.55],
            );
        }
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    // Lane paint on each half of the deck, and lamps along its edges.
    for sign in [-1., 1.] {
        for z in [-2.7, 2.7] {
            speedway::dashes(
                v,
                Vec3::new(sign * 14., 8., z),
                Vec3::new(sign * 64., 8., z),
                0.25,
                WHITE,
            );
        }
        for z in [-7.6, 7.6] {
            let (a, b) = (Vec3::new(sign * 12., 8., z), Vec3::new(sign * 65., 8., z));
            speedway::paint(
                v,
                [
                    a,
                    b,
                    b + Vec3::Z * 0.25 * z.signum(),
                    a + Vec3::Z * 0.25 * z.signum(),
                ],
                PAINT,
            );
        }
        for k in 0..5 {
            let x = sign * (16. + k as f32 * 12.);
            for z in [-8.3, 8.3] {
                let foot = Vec3::new(x, 8., z);
                beam(v, graphics(foot), graphics(foot + Vec3::Y * 7.), 0.1, POST);
                let arm = foot + Vec3::Y * 7. - Vec3::Z * 1.6 * z.signum();
                beam(v, graphics(foot + Vec3::Y * 7.), graphics(arm), 0.08, POST);
                beam(v, graphics(arm), graphics(arm - Vec3::Y * 0.4), 0.3, SODIUM);
            }
        }
        // The fast line round each corkscrew's banking.
        let centre = Vec3::new(66. * sign, 0., 28. * sign);
        let side = if sign > 0. { "E" } else { "W" };
        let high = speedway::facets(MAP, &format!("BANK_High{side}_"), centre);
        speedway::fast_line(v, &high, PAINT);
        // Cones and a barrier at the broken end.
        for k in 0..5 {
            let at = graphics(Vec3::new(sign * 11.8, 8., -6. + k as f32 * 3.));
            beam(v, at, at + Vec3::Y * 0.7, 0.18, CONE);
        }
    }
    // The crane over the hole: mast, jib and the line to the ball.
    let mast = Vec3::new(0., 0., -17.);
    beam(
        v,
        graphics(mast),
        graphics(mast + Vec3::Y * 25.),
        0.6,
        CRANE,
    );
    beam(
        v,
        graphics(mast + Vec3::Y * 24.5),
        graphics(Vec3::new(0., 24.5, 3.)),
        0.4,
        CRANE,
    );
    beam(
        v,
        graphics(Vec3::new(0., 24.5, 0.)),
        graphics(Vec3::new(0., 21., 0.)),
        0.08,
        POST,
    );
}
