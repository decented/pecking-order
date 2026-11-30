use glam::Vec3;
pub const HALF_WIDTH: f32 = 68.;
pub const HALF_LENGTH: f32 = 109.;
pub struct Hull {
    pub min: Vec3,
    pub max: Vec3,
    pub name: &'static str,
    pub kind: &'static str,
    pub planes: &'static [[f32; 4]],
    pub vertices: &'static [Vec3],
    pub triangles: &'static [[usize; 3]],
}
include!(concat!(env!("OUT_DIR"), "/course.rs"));
/// Sweep a vertical capsule whose origin is the bottom of its feet. Clip its
/// segment against the outward planes expanded by the capsule support radius.
pub fn trace(origin: Vec3, delta: Vec3, radius: f32, height: f32) -> Option<(f32, Vec3)> {
    crate::ArenaId::Coop.trace(origin, delta, radius, height)
}
pub fn occluded(from: Vec3, to: Vec3) -> bool {
    crate::ArenaId::Coop.occluded(from, to)
}
impl crate::ArenaId {
    pub fn trace(self, origin: Vec3, delta: Vec3, radius: f32, height: f32) -> Option<(f32, Vec3)> {
        self.first_hull(origin, delta, radius, height)
            .map(|(t, n, _)| (t, n))
    }
    pub(crate) fn first_hull(
        self,
        origin: Vec3,
        delta: Vec3,
        radius: f32,
        height: f32,
    ) -> Option<(f32, Vec3, &'static Hull)> {
        let mut closest = None;
        let end = origin + delta;
        let margin = Vec3::splat(radius + 0.002);
        let low = origin.min(end) - margin;
        let high = origin.max(end) + margin + Vec3::Y * height;
        for solid in self.hulls() {
            if low.cmpgt(solid.max).any() || high.cmplt(solid.min).any() {
                continue;
            }
            let mut enter = -1.0f32;
            let mut leave = 1.0f32;
            let mut normal = Vec3::ZERO;
            for &[x, y, z, d] in solid.planes {
                let n = Vec3::new(x, y, z);
                let support = radius - y * if y >= 0. { radius } else { height - radius };
                let dist = n.dot(origin) - d - support;
                let dot = n.dot(delta);
                if dot.abs() < 0.000001 {
                    if dist > 0.00001 {
                        leave = -2.;
                        break;
                    }
                } else {
                    let t = if dist.abs() < 0.00002 {
                        0.
                    } else {
                        -dist / dot
                    };
                    if dot < 0. && t > enter {
                        enter = t;
                        normal = n;
                    }
                    if dot > 0. {
                        leave = leave.min(t);
                    }
                    if enter > leave {
                        break;
                    }
                }
            }
            if enter >= -0.0001
                && enter <= leave
                && enter <= 1.
                && closest.is_none_or(|(t, _, _)| enter < t)
            {
                closest = Some((enter.max(0.), normal, solid));
            }
        }
        closest
    }
    pub fn on_surf_bank(self, pos: Vec3) -> bool {
        self.trace(pos, Vec3::NEG_Y * 0.24, crate::RADIUS, crate::HEIGHT)
            .is_some_and(|(_, n)| n.y > 0.49 && n.y < 0.65)
    }
    pub fn can_mount(self, rider: &crate::Rider, bird: Vec3) -> bool {
        bird.distance_squared(rider.pos) < 5. && !self.occluded(rider.eye(), bird + Vec3::Y)
    }
    pub fn occluded(self, from: Vec3, to: Vec3) -> bool {
        self.trace(from, to - from, 0., 0.).is_some()
    }

    /// At a corner two planes can be reached at the same instant. Roundoff in the
    /// first slide can put the capsule just inside the other hull. Recover using
    /// the least penetrating face before the next sweep starts.
    pub fn separate(self, pos: &mut Vec3, velocity: &mut Vec3, radius: f32, height: f32) {
        for _ in 0..4 {
            let mut repaired = false;
            for hull in self.hulls() {
                let margin = Vec3::splat(radius + 0.002);
                if (*pos - margin).cmpgt(hull.max).any()
                    || (*pos + margin + Vec3::Y * height).cmplt(hull.min).any()
                {
                    continue;
                }
                let mut face = Vec3::ZERO;
                let mut gap = f32::NEG_INFINITY;
                for &[x, y, z, d] in hull.planes {
                    let n = Vec3::new(x, y, z);
                    let support = radius - y * if y >= 0. { radius } else { height - radius };
                    let signed = n.dot(*pos) - d - support;
                    if signed >= 0. {
                        gap = signed;
                        break;
                    }
                    if signed > gap {
                        gap = signed;
                        face = n;
                    }
                }
                if gap < 0. {
                    *pos += face * (0.001 - gap);
                    *velocity -= face * velocity.dot(face).min(0.);
                    repaired = true;
                }
            }
            if !repaired {
                break;
            }
        }
    }
}
