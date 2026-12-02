//! Clip the practice boundary to the riding surfaces beneath each gate.
use super::{ArenaId, GATES, Vec3, Vertex, beam, graphics};
use peck_session::GATE_RADIUS_SQUARED;

const SECTIONS: usize = 64;
const MINT: [f32; 3] = [0.25, 1., 0.77];
const INK: [f32; 3] = [0.022, 0.072, 0.064];

#[derive(Clone, Copy)]
struct Face {
    points: [Vec3; 3],
    normal: Vec3,
}

impl Face {
    fn side(a: Vec3, b: Vec3, p: Vec3) -> f32 {
        (b - a).cross(p - a).y
    }

    fn height(&self, p: Vec3) -> f32 {
        let a = self.points[0];
        a.y - (self.normal.x * (p.x - a.x) + self.normal.z * (p.z - a.z)) / self.normal.y
    }

    fn contains(&self, p: Vec3) -> bool {
        (0..3).all(|i| Self::side(self.points[i], self.points[(i + 1) % 3], p) >= -0.0001)
    }

    fn paint(&self, out: &mut Vec<Vertex>, strip: [Vec3; 4], tint: [f32; 3]) {
        let mut polygon = strip.to_vec();
        for i in 0..3 {
            let a = self.points[i];
            let b = self.points[(i + 1) % 3];
            let Some(&last) = polygon.last() else { return };
            let mut start = last;
            let mut clipped = Vec::with_capacity(polygon.len() + 1);
            let mut d0 = Self::side(a, b, start);
            for end in polygon {
                let d1 = Self::side(a, b, end);
                if (d0 >= 0.) != (d1 >= 0.) {
                    clipped.push(start.lerp(end, d0 / (d0 - d1)));
                }
                if d1 >= 0. {
                    clipped.push(end);
                }
                start = end;
                d0 = d1;
            }
            polygon = clipped;
        }
        let painted = |p: Vec3| graphics(p.with_y(self.height(p) + 0.033 / self.normal.y));
        for i in 2..polygon.len() {
            super::tri(
                out,
                painted(polygon[0]),
                painted(polygon[i - 1]),
                painted(polygon[i]),
                tint,
                4.,
            );
        }
    }
}

fn riding_faces(index: usize) -> Vec<Face> {
    let (x, z, _) = GATES[index];
    let r = GATE_RADIUS_SQUARED.sqrt();
    let mut faces = Vec::new();
    for hull in ArenaId::Coop.hulls() {
        // The flap gate is on the bridge. Other gates can include the floor
        // underneath a canopy or raised walkway.
        let riding_surface = matches!(hull.kind, "floor" | "deck" | "bank" | "launch")
            || (index == 2 && hull.kind == "walkway");
        if !riding_surface
            || (index == 4 && hull.kind == "floor")
            || x + r < hull.min.x
            || x - r > hull.max.x
            || z + r < hull.min.z
            || z - r > hull.max.z
        {
            continue;
        }
        for tri in hull.triangles {
            let [a, b, c] = tri.map(|i| hull.vertices[i]);
            let normal = (b - a).cross(c - a).normalize_or_zero();
            if normal.y > 0.48 {
                faces.push(Face {
                    points: [a, b, c],
                    normal,
                });
            }
        }
    }
    faces
}

fn section(centre: Vec3, angle: f32) -> [Vec3; 4] {
    let radius = GATE_RADIUS_SQUARED.sqrt();
    let radial = Vec3::new(angle.cos(), 0., angle.sin());
    [0.36, 0.305, 0.045, 0.].map(|inset| centre + radial * (radius - inset))
}

pub(super) fn mesh(index: usize) -> Vec<Vertex> {
    let (x, z, _) = GATES[index];
    let centre = Vec3::new(x, 0., z);
    let faces = riding_faces(index);
    let mut mesh = Vec::new();
    let first = section(centre, 0.);
    let mut previous = first;
    for i in 1..=SECTIONS {
        let next = if i == SECTIONS {
            first
        } else {
            section(centre, std::f32::consts::TAU * i as f32 / SECTIONS as f32)
        };
        for (j, tint) in [INK, MINT, INK].into_iter().enumerate() {
            let strip = [previous[j], previous[j + 1], next[j + 1], next[j]];
            for face in &faces {
                face.paint(&mut mesh, strip, tint);
            }
        }
        previous = next;
    }
    for side in [-1., 1.] {
        let p = centre + Vec3::X * side * GATE_RADIUS_SQUARED.sqrt();
        if let Some(y) = faces
            .iter()
            .filter(|f| f.contains(p))
            .map(|f| f.height(p))
            .max_by(f32::total_cmp)
        {
            let foot = p.with_y(y);
            let foot = graphics(foot);
            for (bottom, top, radius, tint) in [
                (0., 0.24, 0.082, INK),
                (0.24, 2.30, 0.055, MINT),
                (2.30, 2.41, 0.072, INK),
                (2.41, 2.62, 0.072, MINT),
            ] {
                beam(
                    &mut mesh,
                    foot + Vec3::Y * bottom,
                    foot + Vec3::Y * top,
                    radius,
                    tint,
                );
            }
        }
    }
    mesh
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surf_gate_reaches_both_shoulders_and_follows_the_bank_between_them() {
        let mesh = mesh(2);
        let (x, z, _) = GATES[2];
        for i in 0..SECTIONS {
            let angle = i as f32 * std::f32::consts::TAU / SECTIONS as f32;
            let radius = GATE_RADIUS_SQUARED.sqrt();
            let probe = Vec3::new(x + radius * angle.cos(), 10.8, z + radius * angle.sin());
            let drop = Vec3::NEG_Y * 12.;
            let (fraction, _) = ArenaId::Coop.trace(probe, drop, 0., 0.).unwrap();
            let ground = probe + drop * fraction;
            let edge = graphics(ground);
            // At a seam the collision trace can return the bevel normal. Check
            // clearance above the contact point on either adjoining surface.
            assert!(
                mesh.iter().any(|v| {
                    let offset = Vec3::from(v.p) - edge;
                    offset.with_y(0.).length() < 0.005 && (0.030..0.061).contains(&offset.y)
                }),
                "edge {i}"
            );
            if i == 0 || i == SECTIONS / 2 {
                let cap = graphics(ground) + Vec3::Y * 2.62;
                assert!(mesh.iter().any(
                    |v| (v.p[1] - cap.y).abs() < 0.005 && Vec3::from(v.p).distance(cap) < 0.09
                ));
            }
        }
    }

    #[test]
    fn bridge_paint_ends_at_the_lip_and_egg_gate_paint_stays_under_the_canopy() {
        let bridge = mesh(4);
        assert!(!bridge.is_empty());
        assert!(bridge.iter().all(|v| v.p[2].abs() < 3.01 && v.p[1] >= 3.69));
        let egg = mesh(5);
        assert!(egg.iter().all(|v| v.p[1] < 2.7));
        assert!(egg.iter().any(|v| v.p[1] < 0.05 && -v.p[2] > 16.));
    }
}
