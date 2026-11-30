//! Render-only landing positions for eliminated competitors and short-lived contact debris.
use super::{Vertex, graphics, quad, tri};
use glam::{Mat4, Vec3};
use peck_session::{ArenaId, Remote};

pub(super) fn landing(map: ArenaId, r: &Remote, jockey: bool) -> Vec3 {
    let t = f32::from(r.hurt_age) / 60.;
    let yaw = f32::from(r.yaw) / 10430.378;
    let forward = Vec3::new(yaw.sin(), 0., yaw.cos());
    let right = Vec3::new(forward.z, 0., -forward.x);
    let takeoff = r.position();
    let separated = jockey && r.mounted;
    let travel = (1. - (-3.8 * t).exp()) * (f32::from(r.speed) / 7. * 0.19).min(3.2);
    // The bird rolls to the opposite side of its detached jockey.
    let side = f32::from(r.hurt_side) * if separated { -1.65 } else { 0.18 };
    let delta = forward * travel + right * side * (t * 2.9).min(1.);
    let room = map
        .trace(takeoff + Vec3::Y * 0.22, delta, 0.33, 0.82)
        .map_or(1., |(fraction, _)| (fraction - 0.035).max(0.));
    let at = takeoff + delta * room;
    let floor = map
        .trace(at + Vec3::Y * 0.28, Vec3::NEG_Y * 55., 0.20, 0.60)
        .map_or(takeoff.y, |(f, _)| at.y + 0.28 - 55. * f);
    let airborne = if separated { 1.02 + 3.4 * t } else { 0. };
    graphics(at.with_y(floor.max(takeoff.y + airborne - 10.5 * t * t)))
}

pub(super) fn roll(age: u32, side: f32, jockey: bool) -> Mat4 {
    let t = (age as f32 / if jockey { 31. } else { 23. }).min(1.);
    let eased = t * t * (3. - 2. * t);
    let settle = ((age as f32 - 25.) / 15.).clamp(0., 1.);
    let bounce = (std::f32::consts::PI * settle).sin() * 0.065;
    Mat4::from_translation(Vec3::Y * (if jockey { 0.27 } else { 0.49 } * eased + bounce))
        * Mat4::from_rotation_z((if jockey { -1.51 } else { 1.43 }) * side * eased)
        * Mat4::from_rotation_x(-0.18 * eased)
}

pub(super) fn contact(out: &mut Vec<Vertex>, r: &Remote, age: u32, detail: u8) {
    let t = age as f32 / 60.;
    let yaw = f32::from(r.yaw) / 10430.378;
    let side = graphics(Vec3::new(yaw.cos(), 0., -yaw.sin())) * f32::from(r.hurt_side);
    let forward = Vec3::new(-side.z, 0., side.x);
    let at = graphics(r.position())
        + side * if r.mounted { 0.36 } else { 0.22 }
        + Vec3::Y * if r.mounted { 1.5 } else { 1.10 };
    if !r.mounted {
        // A small flash at jacket height leaves the jockey silhouette readable.
        if age >= 8 {
            return;
        }
        for k in 0..4 {
            let a = k as f32 * std::f32::consts::FRAC_PI_2 + 0.4;
            let d = (side * 0.48 + Vec3::Y * a.sin() + forward * a.cos()).normalize();
            let w = d.any_orthonormal_vector() * 0.022;
            let p = at + d * (0.12 + t * 2.9);
            tri(
                out,
                p - w,
                p + w,
                p + d * (0.18 * (1. - t * 6.)),
                [1., 0.79, 0.43],
                4.,
            );
        }
        return;
    }
    let coat = crate::garage::paint(r.livery)[0].map(|c| c.sqrt());
    for k in 0..(if r.hp == 0 { 8 } else { 4 } + detail.min(2) * 2) {
        let seed = (r.id % 71) as f32 + f32::from(k) * 2.40;
        let lift = 1.3 + 1.3 * (seed * 1.7).sin().abs();
        let v = side * (1.0 + seed.cos() * 0.65) + forward * (seed.sin() * 1.75) + Vec3::Y * lift;
        let pos = at + v * t + Vec3::NEG_Y * (5.7 * t * t);
        let axis = (side * (seed + 7. * t).cos()
            + forward * (seed + 7. * t).sin()
            + Vec3::Y * (0.42 - 2. * t))
            .normalize();
        let vane = (axis.cross(Vec3::Y).normalize_or_zero() * (seed + 12. * t).cos()
            + Vec3::Y * (seed + 12. * t).sin())
            * 0.055;
        let root = pos - axis * 0.07;
        let tip = pos + axis * 0.23 + Vec3::Y * 0.024;
        let mid = pos + axis * 0.09;
        tri(out, root, mid - vane, tip, coat.map(|x| x * 0.76), 4.);
        tri(out, root, tip, mid + vane, coat.map(|x| 0.10 + x * 0.9), 4.);
        quad(
            out,
            [
                root - vane * 0.08,
                root + vane * 0.08,
                mid + vane * 0.045,
                mid - vane * 0.045,
            ],
            [0.72, 0.62, 0.46],
            4.,
        );
    }
}
