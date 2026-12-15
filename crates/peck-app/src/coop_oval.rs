//! The Coop, rebuilt for speed: plywood bankings in late-afternoon light
//! round two henhouses with tin roofs, floodlights on the corners, the salt
//! flats beyond.
use super::speedway::{self, Paint};
use super::{Vertex, beam, graphics, quad};
use glam::Vec3;
use peck_session::ArenaId;

/// What a bird's feet and a falling rider throw up here.
pub(super) const DUST: [f32; 3] = [0.89, 0.72, 0.52];
const MAP: ArenaId = ArenaId::CoopOval;
const LINE: Paint = [0.95, 0.94, 0.86];
const ENAMEL: Paint = [0.70, 0.17, 0.12];
const TEAL: Paint = [0.11, 0.39, 0.37];
const STEEL: Paint = [0.42, 0.45, 0.48];
const LAMP: Paint = [2.2, 2.0, 1.6];

/// The salt flats round the oval, under a late sun.
pub(super) fn landscape(v: &mut Vec<Vertex>) {
    speedway::ground(v, [0.81, 0.66, 0.48]);
    speedway::sky(v, 24., [1.08, 0.92, 0.76]);
    for k in 0..26 {
        let a = k as f32 * 0.2417 + 0.3;
        let out = 150. + 40. * ((k * 7 % 9) as f32 / 9.);
        let foot = Vec3::new(a.cos() * out, -0.5, a.sin() * out * 1.3);
        speedway::tree(v, foot, 0.9 + 0.4 * ((k % 3) as f32), k as f32);
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>) {
    // The fast line round each bend, the wall's lip in enamel.
    for (bend, z) in [("N", 58.), ("S", -58.)] {
        let centre = Vec3::new(0., 0., z);
        let high = speedway::facets(MAP, &format!("BANK_High_{bend}_"), centre);
        speedway::fast_line(v, &high, LINE);
        let wall = speedway::facets(MAP, &format!("BANK_Wall_{bend}_"), centre);
        for facet in &wall {
            speedway::paint(
                v,
                [
                    facet[2],
                    facet[3],
                    facet[3] - Vec3::Y * 0.3,
                    facet[2] - Vec3::Y * 0.3,
                ],
                ENAMEL,
            );
        }
    }
    // Down the straights: the line on the high band, chevrons on the rim.
    for side in [-1., 1.] {
        let x = side * 63.5;
        speedway::dashes(
            v,
            Vec3::new(x, 3.7, -56.),
            Vec3::new(x, 3.7, 56.),
            0.4,
            LINE,
        );
        for k in 0..9 {
            let z = -48. + k as f32 * 12.;
            speedway::marker(v, Vec3::new(side * 72.4, 6.24, z), [ENAMEL, LINE]);
        }
    }
    // The henhouses: a weather vane on each ridge, a door in each gable.
    for sign in [-1., 1.] {
        let ridge = Vec3::new(0., 7.7, sign * 27.);
        beam(
            v,
            graphics(ridge),
            graphics(ridge + Vec3::Y * 3.),
            0.06,
            STEEL,
        );
        beam(
            v,
            graphics(ridge + Vec3::new(-1.2, 2.6, 0.)),
            graphics(ridge + Vec3::new(1.2, 2.6, 0.)),
            0.12,
            ENAMEL,
        );
        for end in [10., 44.] {
            let z = sign * end + sign * if end < 20. { -0.05 } else { 0.05 };
            let door = [
                Vec3::new(-2.2, 0.05, z),
                Vec3::new(2.2, 0.05, z),
                Vec3::new(2.2, 3.4, z),
                Vec3::new(-2.2, 3.4, z),
            ]
            .map(graphics);
            quad(v, door, TEAL, 4.);
            quad(v, [door[3], door[2], door[1], door[0]], TEAL, 4.);
        }
    }
    // Floodlights at the four corners, outside the nets.
    for (x, z) in [(-80., -118.), (80., -118.), (-80., 118.), (80., 118.)] {
        let foot = Vec3::new(x, 0., z);
        beam(
            v,
            graphics(foot),
            graphics(foot + Vec3::Y * 26.),
            0.35,
            STEEL,
        );
        for k in 0..3 {
            let head = foot + Vec3::new(-1.6 + 1.6 * k as f32, 26.5, 0.);
            beam(
                v,
                graphics(head),
                graphics(head + Vec3::Y * 1.2),
                0.55,
                LAMP,
            );
        }
    }
}
