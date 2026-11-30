//! Depth-tested emissive ribbons. Width includes a pixel footprint for distant shots.
use super::{Vertex, graphics};
use glam::Vec3;
use peck_session::Weapon;

#[derive(Clone, Copy)]
pub(super) struct Shot {
    weapon: Weapon,
    age: u32,
    end: Vec3,
    power: f32,
}
impl Shot {
    pub fn recent(weapon: Weapon, end: Vec3, fired: u32, now: u32) -> Option<Self> {
        let age = now.checked_sub(fired)?;
        (fired != 0 && age < 7).then(|| Self {
            weapon,
            age,
            end: graphics(end),
            power: (1. - age as f32 / 7.).sqrt(),
        })
    }
    pub fn eyes(self, rays: &mut Vec<Ray>, eyes: [Vec3; 2]) {
        if self.weapon == Weapon::Laser {
            for eye in eyes {
                rays.push(Ray::new(
                    eye,
                    self.end,
                    [1., 0.085, 0.018],
                    0.032,
                    self.power,
                ));
            }
        }
    }
    pub fn muzzle(self, rays: &mut Vec<Ray>, start: Vec3, forward: Vec3) {
        let (end, color, width) = match self.weapon {
            Weapon::Seed => (start + forward * 0.27, [1., 0.58, 0.08], 0.065),
            Weapon::Egg => (start + forward * 0.15, [1., 0.46, 0.06], 0.08),
            Weapon::Zap => {
                let axis = self.end - start;
                let reach = axis.length();
                if reach < 0.015 {
                    return;
                }
                let side = axis.normalize().any_orthonormal_vector();
                let up = axis.normalize().cross(side);
                let count = ((reach / 2.6).ceil() as u32).clamp(3, 26);
                let mut last = start;
                for k in 1..=count {
                    let t = k as f32 / count as f32;
                    let phase = k as f32 * 11.31 + (self.age / 2) as f32 * 7.7;
                    let bend = (std::f32::consts::PI * t).sin() * reach.min(14.) * 0.035;
                    let next =
                        start + axis * t + (side * phase.sin() + up * (phase * 1.73).cos()) * bend;
                    rays.push(Ray::new(last, next, [0.44, 0.20, 1.], 0.052, self.power));
                    if k % 3 == 1 && k < count && self.age < 4 {
                        let spark = next + (next - last) * 0.40 + up * bend * 1.2;
                        rays.push(Ray::new(
                            next,
                            spark,
                            [0.30, 0.62, 1.],
                            0.016,
                            0.68 * self.power,
                        ));
                    }
                    last = next;
                }
                return;
            }
            Weapon::Sling => (self.end, [0.90, 0.66, 0.25], 0.009),
            _ => return,
        };
        rays.push(Ray::new(start, end, color, width, self.power));
    }
}
pub(super) struct Ray {
    start: Vec3,
    end: Vec3,
    color: [f32; 3],
    width: f32,
    power: f32,
}
impl Ray {
    fn new(start: Vec3, end: Vec3, color: [f32; 3], width: f32, power: f32) -> Self {
        Self {
            start,
            end,
            color,
            width,
            power,
        }
    }
    pub fn ribbon(&self, vertices: &mut Vec<Vertex>, eye: Vec3, units_per_pixel: f32) {
        let axis = self.end - self.start;
        if axis.length_squared() < 0.00001 {
            return;
        }
        let side = axis
            .cross(eye - self.start)
            .try_normalize()
            .unwrap_or_else(|| axis.normalize().any_orthonormal_vector());
        let point = |pos: Vec3, u: f32| Vertex {
            crease: [255, 255, 255, 0],
            p: (pos
                + side * u * (self.width + pos.distance(eye) * units_per_pixel * 3.) * self.power)
                .to_array(),
            n: [self.power, 0., 0.],
            rgb: self.color,
            kind: u,
        };
        let a = point(self.start, -1.);
        let b = point(self.start, 1.);
        let c = point(self.end, 1.);
        let d = point(self.end, -1.);
        vertices.extend([a, b, c, a, c, d]);
    }
}

/// Bridge the two physical fork tips; the charge swells and flickers before discharge.
pub(super) fn zap_charge(
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    gun: glam::Mat4,
    charge: u8,
    tick: u32,
    speed: f32,
) {
    if charge == 0 {
        return;
    }
    let max = 60. - 24. * ((speed - 8.) / 12.).clamp(0., 1.);
    let t = (f32::from(charge) / max).min(1.);
    let offset = |x: f32, y: f32, z: f32| gun.transform_point3(Vec3::new(x, y, z));
    let left = offset(-0.13, 0.44, 0.91);
    let right = offset(0.13, 0.44, 0.91);
    let pulse = (tick as f32 * 1.75).sin();
    let crown = offset(0., 0.46 + 0.06 * t + 0.022 * pulse, 0.91 + 0.08 * t);
    flashes.push(Flash {
        centre: crown,
        radius: 0.035 + t * 0.065,
        strength: 0.65 + t * 0.3,
        color: [0.35, 0.31, 1.],
    });
    for lamp in 0..(t * 3.).ceil() as u8 {
        flashes.push(Flash {
            centre: offset(0.094, 0.245 + f32::from(lamp) * 0.039, -0.219),
            radius: 0.024 * gun.x_axis.truncate().length(),
            strength: 0.95,
            color: [0.20, 0.76, 1.],
        });
    }
    let rib = offset(-0.065, 0.428, 0.90 + 0.03 * pulse);
    let next = offset(0.067, 0.45 + 0.022 * pulse, 0.91);
    for (a, b) in [(left, rib), (rib, crown), (crown, next), (next, right)] {
        rays.push(Ray::new(
            a,
            b,
            [0.27, 0.21, 1.],
            0.006 + 0.013 * t,
            0.70 + 0.30 * t,
        ));
    }
}

pub(super) struct Flash {
    color: [f32; 3],
    pub centre: Vec3,
    pub radius: f32,
    pub strength: f32,
}
impl Flash {
    pub fn draw(&self, out: &mut Vec<Vertex>, eye: Vec3) {
        let dir = (eye - self.centre).normalize_or_zero();
        let right = Vec3::Y.cross(dir).try_normalize().unwrap_or(Vec3::X);
        let up = dir.cross(right);
        let v = |x: f32, y: f32| Vertex {
            crease: [255, 255, 255, 0],
            p: (self.centre + (right * x + up * y) * self.radius).to_array(),
            n: [self.strength, 1., y],
            rgb: self.color,
            kind: x,
        };
        let [a, b, c, d] = [v(-1., -1.), v(1., -1.), v(1., 1.), v(-1., 1.)];
        out.extend([a, b, c, a, c, d]);
    }
}

pub(super) fn projectile(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    object: &peck_session::ObjectView,
    eye: Vec3,
) {
    let pos = graphics(peck_session::unpack(object.xyz));
    let velocity = graphics(Vec3::from_array(object.velocity.map(f32::from)));
    let Some(direction) = velocity.try_normalize() else {
        return;
    };
    let right = direction
        .cross(eye - pos)
        .try_normalize()
        .unwrap_or_else(|| direction.any_orthonormal_vector());
    if object.kind == peck_session::ObjectKind::Seed {
        let tail = pos - velocity * 0.013;
        let width = (eye.distance(pos) * 0.0014).clamp(0.018, 0.05);
        super::quad(
            out,
            [
                tail,
                pos - right * width,
                pos + direction * width,
                pos + right * width,
            ],
            [0.95, 0.58, 0.19],
            4.,
        );
        super::tri(
            out,
            pos - right * width,
            pos + direction * width,
            pos + right * width,
            [1., 0.86, 0.55],
            4.,
        );
    } else {
        let age = 180_u8.saturating_sub(object.life_left) as f32;
        let extent = (age / 60.).min(0.089);
        for k in 0..4 {
            let trail = |j: u32| {
                let t = extent * j as f32 / 4.;
                pos - velocity * t - Vec3::Y * (6.5 * t * t)
            };
            let power = 0.55 - 0.10 * k as f32;
            rays.push(Ray::new(
                trail(k),
                trail(k + 1),
                [1., 0.58, 0.20],
                0.028,
                power,
            ));
        }
    }
}

pub(super) fn egg_burst(
    out: &mut Vec<Vertex>,
    rays: &mut Vec<Ray>,
    flashes: &mut Vec<Flash>,
    pos: Vec3,
    age: f32,
    seed: u32,
    detail: u8,
) {
    use std::f32::consts::TAU;
    let t = age.clamp(0., 1.);
    let fade = 1. - t;
    let radius = 2. * (1. - (1. - t * 2.8).max(0.).powi(2));
    if t < 0.56 {
        flashes.push(Flash {
            centre: pos + Vec3::Y * 0.11,
            color: [1., 0.39, 0.026],
            radius: 0.16 + 0.83 * (t * 7.).min(1.),
            strength: (1. - t / 0.56).powi(2),
        });
        for j in 0..24 {
            let edge = |j: usize| {
                let a = j as f32 * TAU / 24.;
                pos + Vec3::new(a.cos() * radius, 0.055 + t * 0.18, a.sin() * radius)
            };
            rays.push(Ray::new(
                edge(j),
                edge(j + 1),
                [1., 0.55, 0.16],
                0.068 * (1. - t),
                1. - t / 0.56,
            ));
        }
    }
    for j in 0..(8 + usize::from(detail.min(2)) * 4) {
        let k = j as f32;
        let a = k * 2.399963 + ((seed % 29) as f32) * 0.73;
        let dir = Vec3::new(a.cos(), 0., a.sin());
        let lateral = Vec3::new(-dir.z, 0., dir.x);
        let c = pos
            + dir * t * (1.55 + 0.7 * (a * 3.).sin())
            + Vec3::Y * (0.075 + (3.6 + 1.25 * (a * 2.).cos()) * t - 3.6 * t * t).max(0.);
        let r = 0.13 * fade.sqrt();
        let spin = a + t * (7. + k * 0.25);
        let wing = (lateral * spin.cos() + Vec3::Y * spin.sin()) * r;
        let ridge = dir * r * 0.55;
        super::tri(
            out,
            c - wing,
            c + wing,
            c + ridge + Vec3::Y * r,
            [0.97, 0.87, 0.63],
            4.,
        );
        super::tri(
            out,
            c + wing,
            c - wing,
            c - ridge - Vec3::Y * r * 0.65,
            [0.83, 0.61, 0.37],
            4.,
        );
    }
}
