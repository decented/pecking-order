//! A replacement mount needs a continuous, bird-sized run-up on the arena surface.
use crate::{ArenaId, DT, HEIGHT, RADIUS, Vec3};

pub(super) const SPEED: f32 = 12.;

fn footing(map: ArenaId, probe: Vec3, drop: f32) -> Option<Vec3> {
    let (fraction, normal) = map.trace(probe, Vec3::NEG_Y * drop, RADIUS, HEIGHT)?;
    if normal.y < 0.49 {
        return None;
    }
    let at = probe - Vec3::Y * (fraction * drop) + Vec3::Y * 0.004;
    let mut clear = at;
    let mut velocity = Vec3::ZERO;
    map.separate(&mut clear, &mut velocity, RADIUS, HEIGHT);
    (clear.distance_squared(at) < 0.0001).then_some(at)
}

fn stride(map: ArenaId, from: Vec3, delta: Vec3) -> Option<Vec3> {
    let lift = delta.length() * 1.8 + 0.04;
    let next = footing(map, from + delta + Vec3::Y * lift, lift * 2.)?;
    let toes = Vec3::Y * 0.012;
    map.trace(from + toes, next - from, RADIUS, HEIGHT)
        .is_none()
        .then_some(next)
}

pub(super) fn bearings(towards: Vec3) -> impl Iterator<Item = Vec3> {
    let side = Vec3::new(towards.z, 0., -towards.x);
    const C: f32 = std::f32::consts::FRAC_1_SQRT_2;
    [
        towards,
        (towards + side) * C,
        (towards - side) * C,
        side,
        -side,
        (side - towards) * C,
        (-side - towards) * C,
        -towards,
    ]
    .into_iter()
}

pub(super) fn approach(map: ArenaId, jockey: Vec3, forward: Vec3) -> Option<(Vec3, Vec3)> {
    let ground = footing(map, jockey + Vec3::Y * 0.12, 2.2)?;
    // Prefer the full run-up behind the rider, with a shorter approach in tight spaces.
    for distance in [6., 3.] {
        for heading in bearings(-forward) {
            let mut at = Some(ground);
            for _ in 0..12 {
                at = at.and_then(|p| stride(map, p, heading * (distance / 12.)));
                if at.is_none() {
                    break;
                }
            }
            if let Some(start) = at {
                return Some((start, -heading * SPEED));
            }
        }
    }
    None
}

/// Take the shorter clear way around the first piece of cover between bird and jockey.
fn around_cover(map: ArenaId, from: Vec3, goal: Vec3) -> Option<Vec3> {
    let toes = Vec3::Y * 0.035;
    let (_, normal, cover) = map.first_hull(from + toes, goal - from, RADIUS, HEIGHT)?;
    if normal.y.abs() > 0.35 {
        return None;
    }
    let margin = RADIUS + 0.22;
    let left = cover.min.x - margin;
    let right = cover.max.x + margin;
    let near = cover.min.z - margin;
    let far = cover.max.z + margin;
    let corners = [(left, near), (right, near), (right, far), (left, far)].map(|(x, z)| {
        let probe = Vec3::new(x, from.y + 0.8, z);
        (probe.distance_squared(from) < 16. * 16.)
            .then(|| footing(map, probe, 1.6))
            .flatten()
    });
    let clear = |a: Vec3, b: Vec3| map.trace(a + toes, b - a, RADIUS, HEIGHT).is_none();
    let mut best = None;
    for (i, corner) in corners.iter().enumerate() {
        let Some(start) = *corner else { continue };
        if start.distance_squared(from) < 0.008 || !clear(from, start) {
            continue;
        }
        for &end in [i, (i + 1) % 4, (i + 3) % 4]
            .iter()
            .filter_map(|&j| corners[j].as_ref())
        {
            if !clear(start, end) || !clear(end, goal) {
                continue;
            }
            let length = from.distance(start) + start.distance(end) + end.distance(goal);
            if best.is_none_or(|(d, _)| length < d) {
                best = Some((length, start));
            }
        }
    }
    best.map(|(_, at)| at)
}

pub(super) fn chase(map: ArenaId, from: Vec3, jockey: Vec3) -> Option<Vec3> {
    step_towards(
        map,
        from,
        around_cover(map, from, jockey).unwrap_or(jockey),
        SPEED,
    )
}

pub(super) fn detour(map: ArenaId, from: Vec3, goal: Vec3, speed: f32) -> Option<Vec3> {
    step_towards(map, from, around_cover(map, from, goal)?, speed)
}

fn step_towards(map: ArenaId, from: Vec3, next_corner: Vec3, speed: f32) -> Option<Vec3> {
    let difference = (next_corner - from).with_y(0.);
    let heading = difference.try_normalize()?;
    // Probe ahead far enough to choose a shoulder before hitting it.
    for direction in bearings(heading).take(5) {
        if stride(map, from, direction * difference.length().min(0.55)).is_some()
            && let Some(next) = stride(map, from, direction * (speed * DT).min(difference.length()))
        {
            return Some(next);
        }
    }
    None
}

pub(super) fn can_collect(map: ArenaId, rider: &crate::Rider, bird: Vec3) -> bool {
    rider.pos.distance_squared(bird) < 1.6 * 1.6
        && map.can_mount(rider, bird)
        && footing(map, rider.pos + Vec3::Y * 0.06, 0.35)
            .is_some_and(|p| (p.y - rider.pos.y).abs() < 0.24)
}
