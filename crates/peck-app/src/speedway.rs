//! Shared dressing for the arenas built for speed: rails and painted lines
//! that follow a banking's own hulls, a tinted sky, trees and tents.
use super::{Vertex, beam, graphics, quad, tri};
use glam::Vec3;
use peck_session::ArenaId;

pub(super) type Paint = [f32; 3];

/// The top of each facet of a ring of banking about `centre`, in order
/// round it: the two corners nearer the centre, then the two further out.
pub(super) fn facets(map: ArenaId, prefix: &str, centre: Vec3) -> Vec<[Vec3; 4]> {
    let far = |p: &Vec3| (*p - centre).with_y(0.).length_squared();
    let mut found: Vec<(usize, [Vec3; 4])> = Vec::new();
    for hull in map.hulls() {
        let Some(index) = hull.name.strip_prefix(prefix) else {
            continue;
        };
        let Ok(index) = index.parse::<usize>() else {
            continue;
        };
        let mut top: Vec<Vec3> = hull
            .vertices
            .iter()
            .copied()
            .filter(|p| p.y > -0.5)
            .collect();
        if top.len() != 4 {
            continue;
        }
        top.sort_by(|a, b| far(a).total_cmp(&far(b)));
        found.push((index, [top[0], top[1], top[2], top[3]]));
    }
    found.sort_by_key(|(index, _)| *index);
    let mut ring: Vec<[Vec3; 4]> = found.into_iter().map(|(_, facet)| facet).collect();
    // Turn each pair so it runs the way the facets do.
    let middle = |f: &[Vec3; 4]| (f[0] + f[1] + f[2] + f[3]) / 4.;
    for i in 0..ring.len() {
        let (towards, flip) = match (ring.get(i + 1), i.checked_sub(1)) {
            (Some(next), _) => (middle(next), false),
            (None, Some(last)) => (middle(&ring[last]), true),
            (None, None) => continue,
        };
        let facet = &mut ring[i];
        for pair in [0, 2] {
            let nearer = facet[pair].distance(towards) < facet[pair + 1].distance(towards);
            if nearer != flip {
                facet.swap(pair, pair + 1);
            }
        }
    }
    ring
}

/// A flat patch of paint just proud of the ground, whichever way it winds.
pub(super) fn paint(v: &mut Vec<Vertex>, corners: [Vec3; 4], colour: Paint) {
    let mut p = corners.map(|c| graphics(c + Vec3::Y * 0.05));
    if (p[1] - p[0]).cross(p[2] - p[0]).y < 0. {
        p.reverse();
    }
    quad(v, p, colour, 4.);
}

/// A post-and-rail fence along the outer edge of a banking.
pub(super) fn rail(v: &mut Vec<Vertex>, ring: &[[Vec3; 4]], centre: Vec3, colour: Paint) {
    let inset = |p: Vec3| graphics(p - (p - centre).with_y(0.).normalize_or_zero() * 0.45);
    for facet in ring {
        let (a, b) = (inset(facet[2]), inset(facet[3]));
        beam(v, a, a + Vec3::Y * 1.15, 0.07, colour);
        for height in [0.6, 1.1] {
            beam(v, a + Vec3::Y * height, b + Vec3::Y * height, 0.05, colour);
        }
    }
    if let Some(last) = ring.last() {
        let a = inset(last[3]);
        beam(v, a, a + Vec3::Y * 1.15, 0.07, colour);
    }
}

/// The fast line painted on a banking: a solid line along its foot and
/// dashes up the middle of it, so the high band reads at speed.
pub(super) fn fast_line(v: &mut Vec<Vertex>, ring: &[[Vec3; 4]], colour: Paint) {
    for (i, facet) in ring.iter().enumerate() {
        let [a, b, c, d] = *facet;
        let up = |from: Vec3, to: Vec3, t: f32| from + (to - from) * t;
        paint(v, [a, b, up(b, d, 0.035), up(a, c, 0.035)], colour);
        if i % 2 == 0 {
            let (p, q) = (up(a, c, 0.47), up(b, d, 0.47));
            let (r, s) = (up(a, c, 0.53), up(b, d, 0.53));
            paint(v, [p, q, s, r], colour);
        }
    }
}

/// Painted dashes along the ground from `a` to `b`.
pub(super) fn dashes(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, width: f32, colour: Paint) {
    let length = (b - a).length();
    let along = (b - a) / length;
    let across = Vec3::new(-along.z, 0., along.x) * width * 0.5;
    let mut at = 0.;
    while at + 6. <= length {
        let (p, q) = (a + along * at, a + along * (at + 6.));
        paint(v, [p - across, q - across, q + across, p + across], colour);
        at += 14.;
    }
}

/// The sky dome, tinted.
pub(super) fn sky(v: &mut Vec<Vertex>, kind: f32, tint: Paint) {
    let from = v.len();
    super::stadium::sky(v, kind);
    for vertex in &mut v[from..] {
        vertex.rgb = tint;
    }
}

/// Open country out to the sky.
pub(super) fn ground(v: &mut Vec<Vertex>, colour: Paint) {
    quad(
        v,
        [
            Vec3::new(-432., -2., -432.),
            Vec3::new(-432., -2., 432.),
            Vec3::new(432., -2., 432.),
            Vec3::new(432., -2., -432.),
        ],
        colour,
        22.,
    );
}

/// A round-headed tree standing at `foot`.
pub(super) fn tree(v: &mut Vec<Vertex>, foot: Vec3, size: f32, seed: f32) {
    let foot = graphics(foot);
    let fork = foot + Vec3::Y * 3.2 * size;
    beam(v, foot, fork, 0.3 * size, [0.36, 0.27, 0.19]);
    let green = [0.22 + 0.05 * seed.sin(), 0.44 + 0.06 * seed.cos(), 0.19];
    super::stadium::canopy(v, fork + Vec3::Y * 2.2 * size, 3.6 * size, seed, green);
    super::stadium::canopy(
        v,
        fork + Vec3::new(seed.cos(), 0.4, seed.sin()) * 1.8 * size,
        2.4 * size,
        seed + 2.,
        green.map(|c| c * 0.9),
    );
}

/// A striped marquee `width` by `depth`, turned `yaw` about its middle.
pub(super) fn marquee(
    v: &mut Vec<Vertex>,
    middle: Vec3,
    width: f32,
    depth: f32,
    yaw: f32,
    stripe: Paint,
) {
    const CANVAS: Paint = [0.95, 0.93, 0.86];
    let (sin, cos) = yaw.sin_cos();
    let at = |x: f32, y: f32, z: f32| {
        graphics(middle + Vec3::new(x * cos + z * sin, y, z * cos - x * sin))
    };
    let (hw, hd, eave, peak) = (width / 2., depth / 2., 3.2, 5.6);
    let bays = (width / 2.).round().max(2.) as i32;
    for bay in 0..bays {
        let x0 = -hw + width * bay as f32 / bays as f32;
        let x1 = -hw + width * (bay + 1) as f32 / bays as f32;
        let colour = if bay % 2 == 0 { CANVAS } else { stripe };
        for side in [-1., 1.] {
            // The roof pitch, then the wall under it.
            let mut roof = [
                at(x0, eave, hd * side),
                at(x1, eave, hd * side),
                at(x1, peak, 0.),
                at(x0, peak, 0.),
            ];
            if (roof[1] - roof[0]).cross(roof[2] - roof[0]).y < 0. {
                roof.reverse();
            }
            quad(v, roof, colour, 4.);
            quad(
                v,
                [
                    at(x0, 0., hd * side),
                    at(x1, 0., hd * side),
                    at(x1, eave, hd * side),
                    at(x0, eave, hd * side),
                ],
                colour.map(|c| c * 0.9),
                4.,
            );
            quad(
                v,
                [
                    at(x0, eave, hd * side),
                    at(x1, eave, hd * side),
                    at(x1, 0., hd * side),
                    at(x0, 0., hd * side),
                ],
                colour.map(|c| c * 0.9),
                4.,
            );
        }
    }
    for end in [-1., 1.] {
        let gable = [
            at(hw * end, eave, -hd),
            at(hw * end, eave, hd),
            at(hw * end, peak, 0.),
        ];
        tri(v, gable[0], gable[1], gable[2], CANVAS, 4.);
        tri(v, gable[2], gable[1], gable[0], CANVAS, 4.);
    }
    for (x, z) in [(-hw, -hd), (hw, -hd), (hw, hd), (-hw, hd)] {
        beam(v, at(x, 0., z), at(x, eave, z), 0.08, [0.5, 0.4, 0.3]);
    }
}

/// A banded marker post, to judge speed against.
pub(super) fn marker(v: &mut Vec<Vertex>, foot: Vec3, bands: [Paint; 2]) {
    let foot = graphics(foot);
    for band in 0..4 {
        let (a, b) = (band as f32 * 0.4, (band + 1) as f32 * 0.4);
        beam(
            v,
            foot + Vec3::Y * a,
            foot + Vec3::Y * b,
            0.09,
            bands[band % 2],
        );
    }
}
