//! Short-range self-blast prediction. The authority still decides damage, frags and mount ownership.
use super::*;

#[derive(Clone, Copy)]
struct LocalBlast {
    fired: u32,
    impact: u32,
    point: Vec3,
}
#[derive(Default)]
pub struct RiderPredictor {
    blasts: Vec<LocalBlast>,
}
impl RiderPredictor {
    pub fn reconcile(&mut self, ack: u32, alive: bool) {
        self.blasts
            .retain(|b| alive && b.fired <= ack && b.impact > ack);
    }
    pub fn step(&mut self, r: &mut Rider, i: Input, practice: bool, tick: u32, world: &ArenaView) {
        let mut i = r.spawn_input(i);
        // Only the authority knows which bird a jockey has mounted.
        i.livery = r.livery;
        let edge = i.buttons & !r.prev;
        move_on(world.map, r, i, practice);
        // Shot effects use confirmed impact endpoints from the last snapshot.
        let confirmed = (r.shot, r.kit.last_weapon);
        let local_shot = weapons::trigger(0, r, i, edge, tick, tick);
        (r.shot, r.kit.last_weapon) = confirmed;
        if let Some(s) = local_shot
            && s.weapon == Weapon::Egg
        {
            // Any egg that immediately meets track geometry can push the shooter. Plan the
            // collision in input time so a rewind only reapplies the outstanding impulse.
            let mut pos = s.eye;
            let mut vel =
                s.velocity + s.dir.normalize_or_zero() * Weapon::Egg.projectile_speed().unwrap();
            for dt in 0..12 {
                vel.y -= weapons::EGG_GRAVITY * DT;
                let delta = vel * DT;
                let dir = delta.normalize_or_zero();
                let limit = world
                    .map
                    .trace(pos, delta, 0., 0.)
                    .map(|(t, _)| t * delta.length());
                let sign = weapons::sign_intersection(
                    world.map,
                    &world.sign_damage,
                    pos,
                    dir,
                    limit.unwrap_or(delta.length()),
                );
                if let Some(dist) = sign.map(|(_, t)| t).or(limit) {
                    self.blasts.push(LocalBlast {
                        fired: i.seq,
                        impact: i.seq.saturating_add(dt),
                        point: pos + dir * (dist - 0.015).max(0.),
                    });
                    break;
                }
                pos += delta;
            }
        }
        for blast in &self.blasts {
            if blast.impact == i.seq {
                weapons::push_owner(world.map, r, blast.point);
            }
        }
        self.blasts
            .retain(|b| i.seq.saturating_sub(b.impact) <= 160);
    }
}
