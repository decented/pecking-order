//! Solid rider bodies exchange momentum along the contact normal. The tangential
//! velocity stays with each rider so a glancing strike slides past.
use super::*;

#[derive(Clone, Copy)]
struct Body {
    pos: Vec3,
    velocity: Vec3,
    height: f32,
    radius: f32,
}
impl Body {
    fn new(pos: Vec3, velocity: Vec3, crouched: bool, mounted: bool) -> Self {
        Self {
            pos,
            velocity,
            height: hit_height(crouched, mounted),
            radius: if mounted { 0.86 } else { RADIUS },
        }
    }
    fn rider(r: &Rider) -> Self {
        Self::new(r.pos, r.vel, r.crouched, r.kit.foot_ticks == 0)
    }
    fn remote(r: &Remote) -> Self {
        Self::new(r.position(), Vec3::ZERO, r.motion.crouched(), r.mounted)
    }
    fn bird(pos: Vec3, velocity: Vec3) -> Self {
        Self {
            pos,
            velocity,
            height: 2.15,
            radius: 0.86,
        }
    }
    fn visible_bird(b: &ObjectView) -> Self {
        Self::bird(unpack(b.xyz), Vec3::from(b.velocity.map(f32::from)))
    }
    fn contact(self, other: Self) -> Option<(Vec3, f32)> {
        let delta = other.pos - self.pos;
        let radius = self.radius + other.radius;
        if delta.y >= self.height
            || -delta.y >= other.height
            || delta.x.abs() >= radius
            || delta.z.abs() >= radius
        {
            return None;
        }
        let horizontal = delta.with_y(0.);
        let distance = horizontal.length();
        if distance >= radius - 0.0005 {
            return None;
        }
        let normal = horizontal
            .try_normalize()
            .or_else(|| (self.velocity - other.velocity).with_y(0.).try_normalize())
            .unwrap_or(Vec3::X);
        Some((normal, radius - distance))
    }
    fn separated_by_wall(self, map: ArenaId, other: Self) -> bool {
        let y = (self.pos.y.max(other.pos.y)
            + (self.pos.y + self.height).min(other.pos.y + other.height))
            * 0.5;
        map.occluded(self.pos.with_y(y), other.pos.with_y(y))
    }
    fn push(&mut self, map: ArenaId, direction: Vec3, distance: f32, slide_walls: bool) -> f32 {
        let delta = direction * distance;
        let mut offset = delta;
        if let Some((fraction, n)) = map.trace(self.pos, delta, RADIUS, self.height) {
            offset = delta * fraction;
            if n.y > 0.68 || (slide_walls && n.y.abs() < 0.35) {
                let rest = delta - offset;
                let slide = rest - n * rest.dot(n).min(0.);
                let room = map
                    .trace(self.pos + offset + n * 0.001, slide, RADIUS, self.height)
                    .map_or(1., |(t, _)| t);
                offset += slide * room;
            }
        }
        self.pos += offset;
        map.separate(&mut self.pos, &mut self.velocity, RADIUS, self.height);
        offset.dot(direction).max(0.)
    }

    fn meet_bird(&mut self, map: ArenaId, bird: &mut Self, kind: ObjectKind, owner: bool) -> bool {
        let Some((mut normal, mut overlap)) = self.contact(*bird) else {
            return false;
        };
        if self.separated_by_wall(map, *bird) {
            return false;
        }
        // A sprinting bird can cross a rider's centre in a single simulation step.
        let delta = (bird.pos - self.pos).with_y(0.);
        let prior = delta - (bird.velocity - self.velocity).with_y(0.) * DT;
        if delta.dot(prior) < 0. && prior.length_squared() >= (self.radius + bird.radius).powi(2) {
            normal = prior.normalize();
            overlap = self.radius + bird.radius - delta.dot(normal);
        }
        if kind == ObjectKind::ReturningBird {
            if owner {
                // Finish the approach beside the jockey, including when the
                // final sprint step would otherwise push them out of reach.
                let room = bird.push(map, normal, overlap, true);
                if overlap - room > 0.001 {
                    self.push(map, -normal, overlap - room, true);
                }
                return true;
            }
            let heading = bird.velocity.with_y(0.);
            if heading.length_squared() > MAX_RIDE_SPEED * MAX_RIDE_SPEED {
                // Pass a rival shoulder to shoulder instead of sweeping them
                // along the whole recall route. Try the other side in a corner.
                let mut side = Vec3::new(heading.z, 0., -heading.x).normalize();
                if side.dot(delta) < 0. {
                    side = -side;
                }
                for side in [side, -side] {
                    let mut rider = *self;
                    let mut mount = *bird;
                    let clearance = self.radius + bird.radius - delta.dot(side);
                    separate_pair(map, &mut rider, &mut mount, side, clearance, true);
                    if rider.contact(mount).is_none() {
                        *self = rider;
                        *bird = mount;
                        return true;
                    }
                }
            }
        }
        let closing = self.velocity.dot(normal) - bird.velocity.dot(normal).max(0.);
        self.velocity -= normal * closing.max(0.);
        // The bird keeps its footing, unless the rider has no room against a wall.
        let room = self.push(map, -normal, overlap, true);
        if overlap - room > 0.001 {
            bird.push(map, normal, overlap - room, true);
        }
        true
    }
}

fn separate_pair(
    map: ArenaId,
    a: &mut Body,
    b: &mut Body,
    normal: Vec3,
    overlap: f32,
    slide_walls: bool,
) {
    let moved = a.push(map, -normal, overlap * 0.5, slide_walls);
    let other = b.push(map, normal, overlap - moved, slide_walls);
    let left = overlap - moved - other;
    if left > 0.001 {
        a.push(map, -normal, left, slide_walls);
    }
}

fn bump(map: ArenaId, a: &mut Body, b: &mut Body, slide_walls: bool) -> bool {
    let Some((normal, overlap)) = a.contact(*b) else {
        return false;
    };
    if a.separated_by_wall(map, *b) {
        return false;
    }
    let closing = (a.velocity - b.velocity).dot(normal).max(0.);
    a.velocity -= normal * (closing * 0.5);
    b.velocity += normal * (closing * 0.5);
    separate_pair(map, a, b, normal, overlap, slide_walls);
    true
}

struct LooseMount {
    index: usize,
    kind: ObjectKind,
    body: Body,
}

fn separate_mounts(map: ArenaId, birds: &mut [LooseMount]) -> bool {
    let mut touched = false;
    for i in 0..birds.len() {
        let (first, rest) = birds.split_at_mut(i + 1);
        let a = &mut first[i];
        for b in rest {
            touched |= if a.kind == ObjectKind::ReturningBird {
                b.body.meet_bird(map, &mut a.body, a.kind, false)
            } else if b.kind == ObjectKind::ReturningBird {
                a.body.meet_bird(map, &mut b.body, b.kind, false)
            } else {
                bump(map, &mut a.body, &mut b.body, true)
            };
        }
    }
    touched
}

impl Snapshot {
    /// Interpolation and camera smoothing put the two displayed bodies at
    /// different moments. Remove their residual overlap in the presentation copy.
    pub fn separate_view_contacts(&mut self) {
        let alive = self.own.hp > 0;
        if !alive && self.version < 22 {
            return;
        }
        let map = self.arena.map;
        let mut own = Body::rider(&self.own);
        let mut birds: Vec<_> = self
            .arena
            .objects
            .iter()
            .enumerate()
            .filter(|(_, o)| self.version >= 22 && o.kind.is_bird())
            .map(|(index, o)| LooseMount {
                index,
                kind: o.kind,
                body: Body::visible_bird(o),
            })
            .collect();
        for _ in 0..4 {
            let mut touched = separate_mounts(map, &mut birds);
            if !alive {
                if touched {
                    continue;
                }
                break;
            }
            for other in self
                .others
                .iter_mut()
                .filter(|r| r.hp > 0 && r.id != self.id)
            {
                let mut rival = Body::remote(other);
                if let Some((normal, overlap)) = own.contact(rival)
                    && !own.separated_by_wall(map, rival)
                {
                    separate_pair(map, &mut own, &mut rival, normal, overlap, false);
                    other.xyz = pack(rival.pos);
                    touched = true;
                }
            }
            for bird in &mut birds {
                let owner = self.arena.objects[bird.index].id == self.arena.own_bird;
                if !owner || !self.own.kit.recovering_on_foot() {
                    touched |= own.meet_bird(map, &mut bird.body, bird.kind, owner);
                }
            }
            if !touched {
                break;
            }
        }
        for bird in birds {
            self.arena.objects[bird.index].xyz = pack(bird.body.pos);
        }
        self.own.pos = own.pos;
    }
}

pub(super) fn resolve(map: ArenaId, seats: &mut BTreeMap<u64, Seat>, objects: &mut [MovingObject]) {
    let mut birds: Vec<_> = objects
        .iter()
        .enumerate()
        .filter(|(_, o)| o.kind.is_bird())
        .map(|(index, o)| LooseMount {
            index,
            kind: o.kind,
            body: Body::bird(o.pos, o.vel),
        })
        .collect();
    if seats.len() < 2 && birds.is_empty() {
        return;
    }
    let mut field: Vec<_> = seats
        .iter()
        .filter(|(_, s)| s.r.hp > 0)
        .map(|(&id, s)| (id, Body::rider(&s.r)))
        .collect();
    for _ in 0..4 {
        let mut touched = separate_mounts(map, &mut birds);
        for i in 0..field.len() {
            let (left, rest) = field.split_at_mut(i + 1);
            let (id, a) = &mut left[i];
            for (_, b) in rest {
                touched |= bump(map, a, b, false);
            }
            for bird in &mut birds {
                let owner = objects[bird.index].owner == *id;
                if owner && seats[id].r.kit.recovering_on_foot() {
                    continue;
                }
                touched |= a.meet_bird(map, &mut bird.body, bird.kind, owner);
            }
        }
        if !touched {
            break;
        }
    }
    for bird in birds {
        objects[bird.index].pos = bird.body.pos;
        objects[bird.index].vel = bird.body.velocity;
    }
    for (id, body) in field {
        let rider = &mut seats.get_mut(&id).unwrap().r;
        rider.pos = body.pos;
        rider.vel = body.velocity;
    }
}

pub(super) struct Rebound {
    pub index: usize,
    pub start: Vec3,
    pub velocity: Vec3,
    pub height: f32,
}

/// `ridden`: a loose bird in `world` the prediction has already put its
/// jockey on, which is under them now and no body to meet.
pub(super) fn predict(
    world: &ArenaView,
    rider: &mut Rider,
    others: &[Remote],
    breakaway: bool,
    ridden: Option<u32>,
) -> Option<Rebound> {
    let map = world.map;
    let mut a = Body::rider(rider);
    let mut rebound = None;
    for (index, other) in others.iter().enumerate().filter(|(_, r)| r.hp > 0) {
        let mut b = Body::remote(other);
        if let Some((normal, overlap)) = a.contact(b)
            && !a.separated_by_wall(map, b)
        {
            // The authority exchanges relative momentum. A rival running
            // into us adds to the impact and leaves it on a new path; one
            // running ahead only absorbs the speed at which we catch up.
            let travel = other.travel().filter(|_| breakaway);
            let along = travel.map_or(0., |(dir, speed)| dir.dot(normal) * speed);
            let oncoming = along < 0. && other.mounted;
            let away = if oncoming { along } else { along.max(0.) };
            let impulse = (a.velocity.dot(normal) - away).max(0.) * 0.5;
            a.velocity -= normal * impulse;
            a.push(map, -normal, overlap * 0.5, false);
            if oncoming
                && impulse > 0.
                && rebound.is_none()
                && let Some((dir, speed)) = travel
            {
                b.push(map, normal, overlap * 0.5, false);
                rebound = Some(Rebound {
                    index,
                    start: b.pos,
                    velocity: dir * speed + normal * impulse,
                    height: b.height,
                });
            }
        }
    }
    for o in world
        .objects
        .iter()
        .filter(|o| o.kind.is_bird() && Some(o.id) != ridden)
    {
        if o.id != world.own_bird || !rider.kit.recovering_on_foot() {
            a.meet_bird(
                map,
                &mut Body::visible_bird(o),
                o.kind,
                o.id == world.own_bird,
            );
        }
    }
    rider.pos = a.pos;
    rider.vel = a.velocity;
    rebound
}

#[cfg(test)]
mod coupled_contact_tests {
    use super::*;

    fn template() -> (ArenaView, Rider) {
        let world = ArenaView {
            map: ArenaId::Coop,
            ..Default::default()
        };
        let mut rider = Rider::spawn_for(world.map, 1, 0);
        rider.pos = Vec3::new(-0.65, 0.001, -32.);
        rider.vel = Vec3::X * 31.;
        rider.grounded = true;
        (world, rider)
    }

    #[test]
    fn a_clear_head_on_contact_exchanges_both_riders_momentum() {
        let (world, mut a) = template();
        let mut b = a;
        b.pos.x = 0.65;
        b.vel = Vec3::NEG_X * 6.;
        let contact =
            predict(&world, &mut a, &[Remote::from_rider(2, b, 100)], true, None).unwrap();
        assert!((a.vel.x - 12.5).abs() < 0.02);
        assert!(a.vel.distance(contact.velocity) < 0.02);
        assert!((contact.start.x - a.pos.x) > 1.70);
    }

    #[test]
    fn a_falling_rider_takes_the_full_impact_of_an_oncoming_rival() {
        let (world, mut a) = template();
        a.pos.y = 0.6;
        a.grounded = false;
        let mut b = a;
        b.pos = Vec3::new(0.65, 0.001, -32.);
        b.vel = Vec3::NEG_X * 6.;
        b.grounded = true;
        assert!(predict(&world, &mut a, &[Remote::from_rider(2, b, 100)], true, None).is_some());
        assert!((a.vel.x - 12.5).abs() < 0.02, "{}", a.vel);
    }

    #[test]
    fn an_unseen_or_receding_rival_does_not_start_a_shared_rebound() {
        let (world, mut a) = template();
        let before = a;
        assert!(predict(&world, &mut a, &[], true, None).is_none());
        assert_eq!(before, a);

        let mut leader = a;
        leader.pos.x = 0.65;
        leader.vel = Vec3::X * 6.;
        assert!(
            predict(
                &world,
                &mut a,
                &[Remote::from_rider(2, leader, 100)],
                true,
                None
            )
            .is_none()
        );
        assert!((a.vel.x - 18.5).abs() < 0.02, "{}", a.vel);
    }

    #[test]
    fn a_wall_still_blocks_a_coupled_prediction() {
        let (world, mut a) = template();
        a.pos = Vec3::new(-20.42, 0.02, -59.5);
        let mut b = a;
        b.pos.x = -18.78;
        b.vel = Vec3::NEG_X * 6.;
        let before = a;
        assert!(Body::rider(&a).contact(Body::rider(&b)).is_some());
        assert!(Body::rider(&a).separated_by_wall(world.map, Body::rider(&b)));
        assert!(predict(&world, &mut a, &[Remote::from_rider(2, b, 100)], true, None).is_none());
        assert_eq!(a, before);
    }
}
