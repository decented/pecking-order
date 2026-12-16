//! A loose mount stays in the world until its own jockey takes the saddle.
use super::*;

pub const RETURN_SPEED: f32 = 72.;
pub(super) const FLEE_SPEED: f32 = 12.;

/// Throw a rider off their bird. With `fling` (nobody dies), the bird pulls up
/// where it happened and the rider flies on ahead, further the faster they
/// were riding: about 3 m from a standstill, 7 m from a trot, 18 m from a
/// gallop and 28 m at 36 m/s, before the rider lands and stops.
pub(super) fn eject(field: &mut Field, id: u64, r: &mut Rider, bird_id: &mut u32, fling: bool) {
    let forward = Input {
        yaw: r.yaw,
        ..Default::default()
    }
    .direction();
    let side = Vec3::new(forward.z, 0., -forward.x) * f32::from(r.hurt_side);
    let mut bird = weapons::object(
        ObjectKind::Bird,
        id,
        r.pos,
        if fling {
            r.vel.with_y(0.) * 0.3
        } else {
            r.vel + forward * 4. - side * 2.
        },
        0,
    );
    bird.yaw = r.yaw;
    bird.livery = r.livery;
    if *bird_id == 0 {
        field.add(bird);
        *bird_id = field.serial;
    } else {
        bird.id = *bird_id;
        field.objects.push(bird);
    }
    r.hp = 1;
    throw_off(r, fling);
}

/// How an unseat throws the jockey: out of the saddle and off to the side
/// they were hit from, or flung on along their way under Nobody dies. The
/// authority and a client foreseeing an obstacle's throw both run it.
pub(super) fn throw_off(r: &mut Rider, fling: bool) {
    let forward = Input {
        yaw: r.yaw,
        ..Default::default()
    }
    .direction();
    let side = Vec3::new(forward.z, 0., -forward.x) * f32::from(r.hurt_side);
    r.kit.charge = 0;
    leave_saddle(r);
    r.vel = if fling {
        let flat = r.vel.with_y(0.);
        let speed = flat.length();
        let along = flat.try_normalize().unwrap_or(forward);
        along * (6. + 0.7 * speed) + side * 2. + Vec3::Y * (6. + 0.12 * speed)
    } else {
        r.vel.with_y(0.) * 0.40 + side * 4. + Vec3::Y * 6.5
    };
}

/// The movement part of an unseat. Damage, inventory, the bird and scores
/// remain authoritative even when the client can anticipate a throw.
pub(super) fn leave_saddle(r: &mut Rider) {
    r.kit.foot_ticks = 1;
    r.kit.mounting = 0;
    r.slide = 0;
    r.crouched = false;
    r.grounded = false;
    r.pos.y += 0.30;
}

pub(super) fn recall(field: &mut Field, id: u64, from: Vec3, livery: u64) {
    if let Some(bird) = field
        .objects
        .iter_mut()
        .find(|b| b.owner == id && b.kind.is_bird())
    {
        bird.kind = ObjectKind::ReturningBird;
        bird.launch = Vec3::ZERO;
        bird.ammo = 0;
    } else {
        // A restored or administratively placed foot rider can have no field object.
        let mut bird = weapons::object(ObjectKind::ReturningBird, id, from, Vec3::ZERO, 0);
        bird.livery = livery;
        field.add(bird);
    }
}

pub(super) fn spook(bird: &mut MovingObject, direction: Vec3, map: Option<ArenaId>) {
    let away = direction.with_y(0.).try_normalize().unwrap_or_else(|| {
        Input {
            yaw: bird.yaw,
            ..Default::default()
        }
        .direction()
    });
    bird.launch = away;
    if let Some(map) = map {
        let reach = FLEE_SPEED * DT * f32::from(BIRD_FLEE_TICKS);
        let start = bird.pos + Vec3::Y * 0.015;
        let mut best = 0.;
        for direction in remount::bearings(away) {
            let room = map
                .trace(start, direction * reach, RADIUS, HEIGHT)
                .filter(|(_, normal)| normal.y < 0.49)
                .map_or(1., |(fraction, _)| fraction);
            if room > best {
                bird.launch = direction;
                best = room;
            }
            if room >= 1. {
                break;
            }
        }
    }
    bird.ammo = BIRD_FLEE_TICKS;
}

pub(super) fn intersect(
    birds: impl Iterator<Item = (u32, Vec3)>,
    from: Vec3,
    dir: Vec3,
    limit: f32,
    radius: f32,
) -> Option<(u32, f32)> {
    birds
        .filter_map(|(id, pos)| {
            let body = HitBody {
                id: u64::from(id),
                pos,
                height: 2.15,
            };
            sphere_cast(from, dir, &body, radius + 0.16)
                .filter(|&d| d < limit)
                .map(|d| (id, d))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}

pub(super) fn advance(map: ArenaId, bird: &mut MovingObject, owner: Option<Rider>) {
    let from = bird.pos;
    if bird.ammo > 0 {
        bird.ammo -= 1;
        bird.vel = (bird.launch * FLEE_SPEED).with_y(bird.vel.y);
        if bird.ammo == 0 {
            bird.launch = Vec3::ZERO;
        }
    } else if bird.kind == ObjectKind::ReturningBird
        && let Some(r) = owner.filter(|r| r.hp > 0)
    {
        if map.can_mount(&r, from) {
            bird.kind = ObjectKind::Bird;
            bird.vel = Vec3::ZERO;
        } else {
            let start = from + Vec3::Y * 0.015;
            let clear = |to: Vec3| map.trace(start, to - from, RADIUS, HEIGHT).is_none();
            let direct = clear(r.pos);
            let nearby = from.distance_squared(r.pos) < 14. * 14.;
            // A data arena is banks and dikes: a rider in plain sight may be
            // across a dip, so from afar the bird keeps to its route.
            let stepped = (r.pos.y - from.y).abs() > 0.35 || !nearby && map.spec().is_some();
            let destination = if bird.launch != Vec3::ZERO
                && from.distance_squared(bird.launch) > 0.02
                && clear(bird.launch)
            {
                bird.launch
            } else if direct && (nearby || !stepped) {
                bird.launch = Vec3::ZERO;
                r.pos
            } else {
                bird.launch = return_route::waypoint(map, from, r.pos).unwrap_or(Vec3::ZERO);
                if bird.launch == Vec3::ZERO {
                    r.pos
                } else {
                    bird.launch
                }
            };
            let delta = (destination - from)
                .with_y(0.)
                .clamp_length_max(RETURN_SPEED * DT);
            // Run across the surface. Vault tall lips and cover, then descend on
            // the far side. The vertical sweep keeps overhangs solid.
            let probe = from + delta + Vec3::Y * 1.8;
            let ground = map
                .trace(probe, Vec3::NEG_Y * 40., RADIUS, HEIGHT)
                .map_or(r.pos.y, |(f, _)| probe.y - 40. * f + 0.006);
            let desired = if bird.launch != Vec3::ZERO || (direct && stepped) {
                (destination - from).clamp_length_max(RETURN_SPEED * DT)
            } else {
                let y = if delta.length_squared() < 0.015 {
                    destination.y
                } else {
                    ground
                };
                delta.with_y((y - from.y).clamp(-0.75, 0.85))
            };
            let direct = map.first_hull(start, desired, RADIUS, HEIGHT);
            if direct.is_none() {
                bird.pos += desired;
            } else if map.trace(start, delta, RADIUS, HEIGHT).is_none()
                && delta.length_squared() > 0.01
            {
                bird.pos += delta;
            } else if let Some(next) = remount::detour(map, from, r.pos, RETURN_SPEED) {
                bird.pos = next;
            } else {
                let lift = Vec3::Y * 0.70;
                let room = map
                    .trace(start, lift, RADIUS, HEIGHT)
                    .map_or(1., |(f, _)| f);
                bird.pos += lift * room;
            }
            bird.vel = (bird.pos - from) / DT;
            turn(bird);
            return;
        }
    } else {
        bird.vel.x *= 0.94;
        bird.vel.z *= 0.94;
    }
    bird.vel.y -= 23. * DT;
    let delta = bird.vel * DT;
    if let Some((f, n)) = map.trace(from, delta, RADIUS, HEIGHT) {
        bird.pos += delta * f + n * 0.001;
        bird.vel -= n * bird.vel.dot(n).min(0.);
        let rest = bird.vel * DT * (1. - f);
        bird.pos += rest
            * map
                .trace(bird.pos, rest, RADIUS, HEIGHT)
                .map_or(1., |(t, _)| t);
    } else {
        bird.pos += delta;
    }
    map.separate(&mut bird.pos, &mut bird.vel, RADIUS, HEIGHT);
    turn(bird);
}

fn turn(bird: &mut MovingObject) {
    if bird.vel.with_y(0.).length_squared() > 0.25 {
        bird.yaw = (libm::atan2f(bird.vel.x, bird.vel.z) * 10430.378) as i32 as i16;
    }
}
