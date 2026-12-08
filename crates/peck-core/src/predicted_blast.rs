//! Local self-blast and rider contact prediction. The authority decides damage, frags and mount ownership.
use super::*;

#[derive(Clone, Copy)]
struct LocalBlast {
    fired: u32,
    impact: u32,
    point: Vec3,
}

#[derive(Default)]
struct ContactForecast {
    tick: u32,
    steps: usize,
    riders: [Vec<Remote>; 4],
}

impl ContactForecast {
    fn at(&self, tick: u32) -> Option<&[Remote]> {
        let age = tick.saturating_sub(self.tick) as usize;
        let index = age.min(self.steps).checked_sub(1)?;
        Some(&self.riders[index])
    }
}

#[derive(Default)]
pub struct RiderPredictor {
    blasts: Vec<LocalBlast>,
    contact_forecast: Option<Box<ContactForecast>>,
    /// The last snapshot had our beak down (v50): turns are limited.
    couched: bool,
    /// The match is played under Breakaway (v52).
    breakaway: bool,
    /// The grappling hook we swing on, from the last snapshot.
    hook: Option<(Vec3, f32)>,
    /// When our laser beam stops holding.
    beam_until: u32,
    /// From v60: the authority has us in a wake the last snapshot left out
    /// (a rival behind a wall), so prediction drafts as the authority does.
    hidden_draft: bool,
}

impl RiderPredictor {
    pub fn observe_rivals(&mut self, current: &Snapshot, previous: Option<&Snapshot>) {
        self.couched = current.couched && current.version >= crate::COUCHED_TURN_VERSION;
        self.breakaway = current.twists.breakaway()
            && (!current.practice || crate::gallery::is_course(current.arena.map));
        self.hook = current.breakaway.and_then(|b| b.hook());
        self.hidden_draft = current.version >= ROUND_13_VERSION
            && current.drafting
            && !crate::movement::in_slipstream(
                &current.own,
                current
                    .others
                    .iter()
                    .filter(|o| o.id != current.id)
                    .filter_map(crate::Wake::of),
            );
        if let Some(forecast) = &mut self.contact_forecast {
            forecast.steps = 0;
        }
        let Some(previous) = previous.filter(|frame| frame.arena.map == current.arena.map) else {
            return;
        };
        let span = current.tick.saturating_sub(previous.tick);
        if !(1..=9).contains(&span) || current.others.is_empty() || current.outcome.is_some() {
            return;
        }
        let forecast = self.contact_forecast.get_or_insert_default();
        forecast.tick = current.tick;
        // Sparse snapshots provide a weaker estimate when a rival turns or hits cover.
        forecast.steps = if span <= 2 { forecast.riders.len() } else { 2 };
        let predicted = &mut forecast.riders[..forecast.steps];
        for rivals in &mut *predicted {
            rivals.clone_from(&current.others);
        }
        let max_motion = (MAX_RIDE_SPEED * span as f32 * DT + 0.125).powi(2);
        for (index, rider) in current.others.iter().enumerate() {
            let Some(prior) = previous.others.iter().find(|other| other.id == rider.id) else {
                continue;
            };
            if rider.hp == 0 || rider.hp != prior.hp || rider.mounted != prior.mounted {
                continue;
            }
            let from = rider.position();
            let movement = from - prior.position();
            let horizontal = movement.with_y(0.);
            if horizontal == Vec3::ZERO || movement.length_squared() > max_motion {
                continue;
            }
            let height = hit_height(rider.motion.crouched(), rider.mounted);
            for (age, rivals) in predicted.iter_mut().enumerate() {
                let delta = horizontal * ((age + 1) as f32 / span as f32);
                let clear = current
                    .arena
                    .map
                    .trace(from + Vec3::Y * 0.035, delta, RADIUS, height)
                    .map_or(1., |(fraction, _)| fraction);
                rivals[index].xyz = pack(from + delta * clear);
            }
        }
    }

    pub fn reconcile(&mut self, ack: u32, alive: bool) {
        self.blasts
            .retain(|b| alive && b.fired <= ack && b.impact > ack);
    }
    pub fn step(&mut self, r: &mut Rider, i: Input, practice: bool, tick: u32, world: &ArenaView) {
        let _ = self.step_with_rivals(r, i, practice, tick, world, &[], &[]);
    }
    #[allow(clippy::too_many_arguments)]
    pub fn step_with_rivals(
        &mut self,
        r: &mut Rider,
        i: Input,
        practice: bool,
        tick: u32,
        world: &ArenaView,
        others: &[Remote],
        allies: &[u64],
    ) -> Option<Weapon> {
        let mut i = r.spawn_input(i);
        // Only the authority knows which bird a jockey has mounted.
        i.livery = r.livery;
        let edge = i.buttons & !r.prev;
        let before = r.vel;
        if self.breakaway {
            if self.hidden_draft {
                crate::movement::move_breakaway_drafting(
                    world.map,
                    r,
                    i,
                    practice,
                    VERSION,
                    None,
                    !practice,
                );
            } else {
                crate::movement::move_breakaway_among(world.map, r, i, practice, others);
            }
        } else {
            move_on(world.map, r, i, practice);
        }
        if self.couched && r.kit.foot_ticks == 0 {
            crate::movement::couched_carve(r, before);
        }
        if let Some((anchor, length)) = self.hook.filter(|_| r.kit.foot_ticks == 0) {
            swing(r, anchor, length);
        }
        let tier = if self.breakaway {
            breakaway::rider_tier(&mut self.beam_until, r, tick, VERSION)
        } else {
            LaserTier::Classic
        };
        // Shot effects use confirmed impact endpoints from the last snapshot.
        let confirmed = (r.shot, r.kit.last_weapon);
        let close = if weapons::prepare_attack(r, i, edge, VERSION) {
            world.close_peck(r.eye(), i.direction(), others, 0, allies)
        } else {
            None
        };
        let local_shot = weapons::trigger(0, r, i, tick, tick, close, VERSION, tier);
        // Only local body contacts use the estimate. Weapon cues keep the observed rivals.
        let contacts = self
            .contact_forecast
            .as_ref()
            .and_then(|forecast| forecast.at(tick))
            .unwrap_or(others);
        rider_contact::predict(world, r, contacts);
        (r.shot, r.kit.last_weapon) = confirmed;
        if let Some(s) = &local_shot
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
        local_shot.map(|shot| shot.weapon)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rival_contacts_forecast_short_motion_without_crossing_the_arena_rim() {
        let game = Game::new(
            Rules {
                seats: 2,
                bots: 2,
                ..Rules::default()
            },
            7,
        );
        let mut previous = game.snapshot(1001).unwrap();
        previous.tick = 60;
        previous.others[0].xyz = pack(Vec3::new(-66.7, 11.48, -29.9));
        let mut current = previous.clone();
        current.tick += 1;
        current.others[0].xyz = pack(Vec3::new(-67.1, 11.48, -29.9));

        let mut predictor = RiderPredictor::default();
        predictor.observe_rivals(&current, Some(&previous));
        let estimated = predictor.contact_forecast.as_ref().unwrap().at(65).unwrap()[0].position();
        assert!(estimated.x < -67.1 && estimated.x >= -arena::HALF_WIDTH);
        assert_eq!(estimated.y, current.others[0].position().y);

        current.others[0].hp -= 1;
        predictor.observe_rivals(&current, Some(&previous));
        assert_eq!(
            predictor.contact_forecast.as_ref().unwrap().at(65).unwrap()[0].xyz,
            current.others[0].xyz
        );

        current.tick += 12;
        predictor.observe_rivals(&current, Some(&previous));
        assert!(
            predictor
                .contact_forecast
                .as_ref()
                .unwrap()
                .at(75)
                .is_none()
        );
    }
}
