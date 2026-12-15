//! From v36 bots build and carry speed with the same inputs a rider has.
//! Rookies keep the older hop-and-steer riding, though like every v36 bot they
//! contest pickups and recover from stalls sooner. Club riders gallop, carve
//! their turns and hold surf banks. Pro riders also chain air strafes, flap
//! over gaps, belly slide past close rivals, blast-jump with eggs and launch
//! from the Coop springs.
use super::*;

/// Yaw units per radian, as used by `Input::yaw`.
pub(super) const YAW_PER_RADIAN: f32 = 10430.378;

pub(super) fn flat(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0., v.z)
}

pub(super) fn heading(v: Vec3) -> i16 {
    (libm::atan2f(v.x, v.z) * YAW_PER_RADIAN) as i32 as i16
}

/// The largest angle between the wish direction and the current velocity
/// while carving at speed. Ground grip removes about 11% of the sideways
/// velocity each tick, so a smaller angle trades a wider arc for speed.
fn carve_limit(skill: u32) -> (f32, f32) {
    if skill >= 2 {
        // 15 degrees
        (0.9659, 0.2588)
    } else {
        // 20 degrees
        (0.9397, 0.3420)
    }
}

/// Rotate the steering direction no further than the carving limit from the
/// current velocity. A lane point inside the turning circle still gets a hard
/// turn, so a rider never orbits a pickup pad.
pub(super) fn carve(steer: Vec3, r: &Rider, offset: Vec3, skill: u32) -> Vec3 {
    let speed = r.speed();
    let along = flat(r.vel) / speed;
    let (cos, sin) = carve_limit(skill);
    if along.dot(steer) >= cos {
        return steer;
    }
    let right = Vec3::Y.cross(along);
    let side = if steer.dot(right) >= 0. { 1. } else { -1. };
    // Turn rate per tick is grip * sin * cos. Convert to a radius in metres.
    let inside = |sin: f32, cos: f32| {
        let radius = speed / (HZ as f32 * 0.113 * sin * cos);
        (flat(offset) - right * (side * radius)).length_squared() < radius * radius * 0.81
    };
    let (cos, sin) = if !inside(sin, cos) {
        (cos, sin)
    } else if !inside(0.5736, 0.8192) {
        // Tighten to 35 degrees for a point just inside the arc.
        (0.8192, 0.5736)
    } else {
        return steer;
    };
    along * cos + right * (side * sin)
}

/// A low obstacle ahead that a hop clears and a step does not. A slow rider
/// probes along the way it is steering.
pub(super) fn hurdle_ahead(map: ArenaId, r: &Rider, steer: Vec3) -> bool {
    let speed = r.speed();
    let reach = if speed < 3. {
        steer * 1.5
    } else {
        flat(r.vel) / speed * (speed * 0.3).max(1.5)
    };
    if reach == Vec3::ZERO {
        return false;
    }
    match map.trace(r.pos + Vec3::Y * 0.36, reach, RADIUS, 0.9) {
        Some((_, n)) if n.y < 0.4 => map
            .trace(r.pos + Vec3::Y * 1.6, reach, RADIUS, 0.7)
            .is_none(),
        _ => false,
    }
}

/// No floor within four metres below the point the rider is about to cross.
pub(super) fn gap_below(map: ArenaId, r: &Rider) -> bool {
    let ahead = r.pos + flat(r.vel) * 0.25 + Vec3::Y * 0.2;
    map.trace(ahead, Vec3::NEG_Y * 4.2, 0., 0.).is_none()
}

/// The up-slope direction of a surf bank under the rider, if they are on one.
pub(super) fn surf_bank(map: ArenaId, r: &Rider) -> Option<Vec3> {
    let (_, n) = map.trace(r.pos, Vec3::NEG_Y * 0.3, RADIUS, HEIGHT)?;
    (n.y > 0.3 && n.y <= 0.68).then(|| -flat(n).normalize_or_zero())
}

/// Approximate riding distance to the Zap Cannon by way of its access ramp.
pub(super) fn zap_trip(map: ArenaId, pos: Vec3) -> f32 {
    let pad = map.pads()[4].1;
    let side = if pos.x < 0. { -1. } else { 1. };
    let end = if pos.z < 0. { -1. } else { 1. };
    let (foot, lip) = match map {
        ArenaId::Coop | ArenaId::CoopXl => (
            map.scale_xz(Vec3::new(30.5, 0., 48. * end)),
            map.scale_xz(Vec3::new(30.5, 10.2, 26. * end)),
        ),
        ArenaId::RedGorge => (
            Vec3::new(32.7 * side, 0., 64. * end),
            Vec3::new(32.7 * side, 9., 36. * end),
        ),
        ArenaId::Thornwatch => (
            Vec3::new(25. * side, 0., 48. * end),
            Vec3::new(25. * side, 5.9, 28. * end),
        ),
        // No ramp to the pad: it sits on the ground.
        ArenaId::Gallery
        | ArenaId::GorgeRun
        | ArenaId::Narrows
        | ArenaId::Clover
        | ArenaId::Serpent
        | ArenaId::Quarry
        | ArenaId::Polder
        | ArenaId::Cinder
        | ArenaId::CoopOval
        | ArenaId::Glacier
        | ArenaId::Flyover
        | ArenaId::Mesa => (pad, pad),
    };
    if pos.y > lip.y - 1. {
        return pos.distance(pad);
    }
    pos.distance(foot) + foot.distance(lip) + lip.distance(pad)
}
