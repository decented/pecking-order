//! Bots perceive visible opponents periodically; their steering and firing use normal input frames.
use super::*;

#[derive(Clone, Copy, Default, Serialize, Deserialize)]
pub(super) struct Mind {
    opponent: u64,
    last_seen: u32,
    aim: Vec3,
    velocity: Vec3,
    vitality: u8,
    pad: u8,
    plan_until: u32,
    last_position: Vec3,
    detour: Vec3,
    detour_until: u32,
}
fn horizontal(v: Vec3) -> Vec3 {
    Vec3::new(v.x, 0., v.z)
}
fn route_to(map: ArenaId, r: Rider, goal: Vec3) -> Vec3 {
    if map != ArenaId::Coop && goal.y > 7. {
        let side = if r.pos.x < 0. { -1. } else { 1. };
        let end = if r.pos.z < 0. { -1. } else { 1. };
        let (x, foot, lip, level, crossing) = if map == ArenaId::RedGorge {
            (32.7, 64., 36., 9., 23.)
        } else {
            (25., 48., 28., 5.9, 0.)
        };
        if r.pos.y < level - 0.4 {
            if (r.pos.x - x * side).abs() > 3. || (r.pos.z.abs() < lip && r.pos.y < 1.) {
                return Vec3::new(x * side, 0., foot * end);
            }
            return Vec3::new(x * side, level, lip * end);
        }
        if (r.pos.z - crossing).abs() > 1.25 {
            return Vec3::new(x * side, level, crossing);
        }
    }
    if map == ArenaId::Coop && goal.y > 8. && r.pos.y < 8.8 {
        let side = goal.x.signum();
        let end = if r.pos.z < 0. { -1. } else { 1. };
        if r.pos.x * side < 29. || (r.pos.z.abs() < 29. && r.pos.y < 2.) {
            return Vec3::new(30.5 * side, 0., 48. * end);
        }
        return Vec3::new(30.5 * side, 10.2, 26. * end);
    }
    let delta = goal - r.pos;
    if let Some((_, normal)) = map.trace(
        r.pos + Vec3::Y * 0.55,
        horizontal(delta).normalize_or_zero() * 3.,
        RADIUS,
        1.,
    ) && normal.y < 0.4
    {
        let tangent = Vec3::Y.cross(normal);
        return r.pos + normal * 1.2 + tangent * if tangent.dot(delta) >= 0. { 5. } else { -5. };
    }
    goal
}
impl Game {
    pub(super) fn think(&self, id: u64, s: &Seat) -> (Input, Mind) {
        let t = self.tick_no;
        let r = s.r;
        let mut mind = s.mind;
        let phase = (self.seed ^ id) as u32 % 1_000_003;
        let skill = u32::from(self.rules.difficulty.min(2));
        let personality = phase % 4;
        let interval = 18 - 5 * skill + phase % 4;
        if (t + phase).is_multiple_of(interval) {
            let visible = self
                .seats
                .iter()
                .filter(|(key, b)| {
                    **key != id && b.r.hp > 0 && !self.rules.map.occluded(r.eye(), b.r.eye())
                })
                .min_by(|a, b| {
                    r.pos
                        .distance_squared(a.1.r.pos)
                        .total_cmp(&r.pos.distance_squared(b.1.r.pos))
                });
            if let Some((&key, b)) = visible {
                mind.opponent = key;
                mind.last_seen = t;
                mind.aim = b.r.eye();
                mind.velocity = b.r.vel;
                mind.vitality = b.r.hp as u8;
            }
        }
        let age = t.saturating_sub(mind.last_seen);
        let knows = mind.opponent != 0 && age < interval + 12;
        // Recheck progress over two seconds so a wall cannot pin a rider indefinitely.
        if (t + phase).is_multiple_of(120) {
            if horizontal(r.pos - mind.last_position).length_squared() < 2.5 * 2.5 {
                let heading = horizontal(self.rules.map.pads()[mind.pad as usize].1 - r.pos)
                    .normalize_or_zero();
                let side = Vec3::Y.cross(heading);
                let flip = if ((t + phase) / 120).is_multiple_of(2) {
                    1.
                } else {
                    -1.
                };
                let origin = r.pos + Vec3::Y * 0.4;
                let mut best = 0.;
                for dir in [side * flip, -side * flip, -heading] {
                    let clear = self
                        .rules
                        .map
                        .trace(origin, dir * 9., RADIUS, 1.45)
                        .map_or(1., |(t, _)| t);
                    if clear > best {
                        best = clear;
                        mind.detour = r.pos + dir * (clear * 9. - 0.3).max(0.);
                    }
                }
                if best > 0.2 {
                    mind.detour_until = t + 66;
                }
                mind.plan_until = t;
            }
            mind.last_position = r.pos;
        }
        let tactical = self.schema >= 10;
        let carrying = |weapon| {
            r.kit
                .slots
                .iter()
                .any(|slot| slot.weapon == weapon && slot.ammo > 0)
        };
        let power_run = tactical
            && personality == 2
            && r.hp >= 65
            && r.kit.foot_ticks == 0
            && !carrying(Weapon::Zap)
            && self.field.pads[4].saturating_sub(t) <= 90;
        if t >= mind.plan_until {
            let next = self
                .rules
                .map
                .pads()
                .iter()
                .enumerate()
                .filter(|(i, (item, pos))| {
                    self.field.pads[*i].saturating_sub(t) as f32
                        <= (r.pos.distance(*pos) * 4.5).max(28.)
                        && (*item != Item::Health || r.hp < 80)
                })
                .map(|(i, &(item, pos))| {
                    let interest = match item {
                        Item::Health => {
                            if r.hp < 65 {
                                4.
                            } else {
                                0.05
                            }
                        }
                        Item::Zap => {
                            if r.pos.y > 5. && (r.pos.y - pos.y).abs() < 3. {
                                8.
                            } else if personality == 2 {
                                5.
                            } else {
                                1.
                            }
                        }
                        Item::Egg => {
                            if personality == 1 {
                                4.
                            } else {
                                2.
                            }
                        }
                        Item::Seed => {
                            if personality == 3 {
                                4.
                            } else {
                                2.
                            }
                        }
                    };
                    let own = item.weapon().is_some_and(|w| {
                        r.kit
                            .slots
                            .iter()
                            .any(|slot| slot.weapon == w && slot.ammo > 2)
                    });
                    let distance = r.pos.distance(pos);
                    (i, interest * if own { 0.1 } else { 1. } / (10. + distance))
                })
                .max_by(|a, b| a.1.total_cmp(&b.1));
            mind.pad = next.map_or(0, |(i, _)| i as u8);
            mind.plan_until = t + 135 + phase % 65;
        }
        if power_run {
            mind.pad = 4;
        }
        let mut goal = self.rules.map.pads()[mind.pad as usize].1;
        if self.field.pads[mind.pad as usize].saturating_sub(t) > 150 {
            mind.plan_until = t;
        }
        let direction_to_enemy = mind.aim - r.eye();
        let range = direction_to_enemy.length();
        if knows
            && !power_run
            && r.kit.slots.iter().any(|slot| slot.ammo > 0)
            && r.hp >= 40
            && !(mind.pad == 4 && r.pos.y > 5. && !carrying(Weapon::Zap))
        {
            let radial = horizontal(direction_to_enemy).normalize_or_zero();
            let strafe = if (t / 120 + phase).is_multiple_of(2) {
                1.
            } else {
                -1.
            };
            let comfortable = if carrying(Weapon::Seed) {
                3.8
            } else if carrying(Weapon::Zap) {
                18.
            } else {
                8.
            };
            goal = if carrying(Weapon::Zap) && r.pos.y > self.rules.map.pads()[4].1.y - 0.5 {
                r.pos + Vec3::Z * (4. * strafe)
            } else if range < comfortable {
                r.pos - radial * 5. + Vec3::Y.cross(radial) * strafe * 3.
            } else {
                mind.aim
                    + Vec3::Y.cross(radial) * strafe * if carrying(Weapon::Seed) { 1.5 } else { 4. }
            };
        }
        if r.kit.foot_ticks > 0
            && let Some(b) = self
                .field
                .objects
                .iter()
                .filter(|o| {
                    o.kind == ObjectKind::Bird && !self.rules.map.occluded(r.eye(), o.pos + Vec3::Y)
                })
                .min_by(|a, b| {
                    a.pos
                        .distance_squared(r.pos)
                        .total_cmp(&b.pos.distance_squared(r.pos))
                })
        {
            goal = b.pos;
        }
        if r.kit.foot_ticks == 0
            && r.kit.slots.iter().all(|slot| slot.ammo == 0)
            && let Some(drop) = self
                .field
                .objects
                .iter()
                .filter(|o| {
                    matches!(
                        o.kind,
                        ObjectKind::EggDrop | ObjectKind::ZapDrop | ObjectKind::SeedDrop
                    ) && r.pos.distance_squared(o.pos) < r.pos.distance_squared(goal)
                        && !self.rules.map.occluded(r.eye(), o.pos + Vec3::Y * 0.5)
                })
                .min_by(|a, b| {
                    r.pos
                        .distance_squared(a.pos)
                        .total_cmp(&r.pos.distance_squared(b.pos))
                })
        {
            goal = drop.pos;
        }
        if !knows && !power_run && mind.opponent != 0 && age < 180 && r.hp >= 65 && range > 8. {
            goal = mind.aim;
        }
        let lane = if t < mind.detour_until {
            mind.detour
        } else if power_run
            && self.rules.map == ArenaId::Coop
            && r.pos.y < 1.75
            && (r.pos.x - 30.5).abs() > 1.5
        {
            // Cross the oval beyond the end of both banks, then line up with the open ramp mouth.
            let end = if r.pos.z < 0. { -52. } else { 52. };
            let x = if r.pos.z.abs() < 50. { r.pos.x } else { 30.5 };
            Vec3::new(x, 0., end)
        } else {
            route_to(self.rules.map, r, goal)
        };
        let steer = horizontal(lane - r.pos).normalize_or_zero();
        let mut slot = 0;
        let mut best = 0.;
        for (i, item) in r.kit.slots.iter().enumerate() {
            let value = match item.weapon {
                Weapon::Seed if range < 17. => 3.2,
                Weapon::Seed if !tactical || !knows => 0.6,
                Weapon::Egg if !tactical || !knows || range < 42. => 2.6,
                Weapon::Zap if range > 4. => 3.,
                _ => 0.,
            };
            if value > best && item.ammo > 0 {
                slot = i as u8 + 1;
                best = value;
            }
        }
        let pad = self.rules.map.pads()[mind.pad as usize];
        let swap = tactical
            && self.field.pads[mind.pad as usize] <= t
            && pad.1.distance_squared(r.pos) < 2.65
            && pad.0.weapon().is_some_and(|w| !carrying(w))
            && r.kit.slots.iter().all(|s| s.ammo > 0);
        if swap {
            let expendable = r
                .kit
                .slots
                .iter()
                .enumerate()
                .min_by_key(|(_, s)| {
                    (
                        s.weapon == Weapon::Zap,
                        u16::from(s.ammo) * 100 / u16::from(s.weapon.ammo().max(1)),
                    )
                })
                .unwrap()
                .0;
            slot = expendable as u8 + 1;
        }
        let armed = if slot > 0 {
            r.kit.slots[(slot - 1) as usize].weapon
        } else if tactical && r.kit.foot_ticks > 0 {
            Weapon::Sling
        } else {
            Weapon::Laser
        };
        let flight_age = age.min(interval) as f32 * DT;
        let lead = match armed {
            Weapon::Egg => (range
                / (36.
                    + horizontal(r.vel).dot(horizontal(direction_to_enemy).normalize_or_zero()))
                .max(12.))
            .min(1.4),
            Weapon::Seed => (range / 70.).min(0.30),
            _ => 0.,
        };
        let lead = if let Some(projectile_speed) = armed.projectile_speed() {
            let rel = horizontal(mind.velocity - r.vel);
            let offset = horizontal(direction_to_enemy + mind.velocity * flight_age);
            (0..3)
                .fold(lead, |dt, _| {
                    (offset + rel * dt).length() / projectile_speed
                })
                .min(1.4)
        } else {
            lead
        };
        let mut aim = if knows {
            direction_to_enemy + mind.velocity * flight_age + (mind.velocity - r.vel) * lead
                - Vec3::Y * 0.5
        } else {
            lane - r.pos
        };
        if knows && armed == Weapon::Egg {
            let target_floor = self
                .rules
                .map
                .trace(mind.aim, Vec3::NEG_Y * 25., 0., 0.)
                .map_or(mind.aim.y - 2., |(t, _)| mind.aim.y - t * 25.);
            let horizon = lead + flight_age;
            let predicted = (mind.aim.y - 0.65 + mind.velocity.y * horizon
                - 10. * horizon * horizon)
                .max(target_floor + 0.75);
            aim.y = predicted - r.eye().y - r.vel.y * lead + 6.5 * lead * lead;
        }
        let error = libm::sinf(((t / interval + phase) % 8192) as f32 * 1.73)
            * (490. - 160. * skill as f32);
        // A rider can aim independently while strafing toward a pickup or cover.
        let track = knows;
        if !track {
            aim = lane - r.pos;
        }
        let desired = (libm::atan2f(aim.x, aim.z) * 10430.378 + error) as i32 as i16;
        let limit = 750 + skill as i16 * 240;
        let yaw = desired
            .wrapping_sub(r.yaw)
            .clamp(-limit, limit)
            .wrapping_add(r.yaw);
        let angle = f32::from(yaw) / 10430.378;
        let front = Vec3::new(libm::sinf(angle), 0., libm::cosf(angle));
        let mut buttons = if !tactical || r.kit.foot_ticks > 0 || (swap && !s.used) {
            USE
        } else {
            0
        };
        if !power_run
            && horizontal(goal - r.pos).length() > 6.
            && r.kit.foot_ticks == 0
            && (r.speed() > 7. || r.pos.distance(lane) > 14.)
            && (t + phase) % 83 < 77
        {
            buttons |= JUMP;
        }
        if !power_run && r.grounded && r.speed() > 12. && (t + phase) % 220 < 26 {
            buttons = (buttons & !JUMP) | SLIDE;
        }
        // A rider racing to a pickup looks along their escape route. Gunners keep their target in view.
        let attack = match armed {
            Weapon::Seed => range < 17.,
            Weapon::Egg => range < 42.,
            Weapon::Zap => true,
            _ => range < 42. + 10. * skill as f32,
        };
        if armed == Weapon::Zap && r.kit.charge > 0 {
            buttons |= FIRE;
        }
        if knows
            && track
            && attack
            && age < interval + 2
            && desired.wrapping_sub(yaw).unsigned_abs() < 1500
        {
            buttons |= if range < 2.45
                && r.kit.foot_ticks == 0
                && (r.speed() > 12. || armed == Weapon::Laser)
            {
                MELEE
            } else {
                FIRE
            };
        }
        let lift = armed == Weapon::Egg
            && r.hp > 60
            && r.grounded
            && !knows
            && goal.y - r.pos.y > 2.
            && r.pos.distance(lane) < 7.;
        if lift && !power_run {
            buttons = if tactical { FIRE } else { USE | FIRE };
        }
        (
            Input {
                seq: t,
                view: t.saturating_sub(2),
                forward: (front.dot(steer) * 127.) as i8,
                side: (Vec3::Y.cross(front).dot(steer) * 127.) as i8,
                yaw,
                pitch: if lift && !power_run {
                    -31900
                } else {
                    (libm::atan2f(aim.y, libm::hypotf(aim.x, aim.z)) * 20860.) as i16
                },
                slot: slot + 1,
                livery: crate::Appearance {
                    breed: phase as usize % 3,
                    rider: phase as usize % crate::RIDERS,
                    coat: phase as usize % crate::COATS,
                    trim: phase as usize % crate::TRIMS,
                    headwear: phase as usize % 3,
                    eyewear: phase as usize / 3 % 3,
                    neckwear: phase as usize / 7 % 3,
                    ..Default::default()
                }
                .pack(),
                buttons,
            },
            mind,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_loaded_short_range_pickup_does_not_silence_the_starter_at_range() {
        let mut g = Game::new(Rules::default(), 19);
        g.tick_no = 31;
        let mut bot = Seat::new(g.grid_start(1, 0), true);
        bot.r.kit.slots = [
            Slot {
                weapon: Weapon::Seed,
                ammo: 8,
            },
            Slot {
                weapon: Weapon::Egg,
                ammo: 6,
            },
        ];
        bot.mind.opponent = 2;
        bot.mind.aim = bot.r.eye() + Vec3::Z * 50.;
        bot.mind.last_seen = g.tick_no;
        bot.mind.plan_until = 200;
        let (input, _) = g.think(1, &bot);
        assert_eq!(input.slot, 1);
        assert_ne!(input.buttons & FIRE, 0);
        bot.mind.aim = bot.r.eye() + Vec3::Z * 9.;
        assert_eq!(g.think(1, &bot).0.slot, 2);
    }

    #[test]
    fn a_bot_swaps_its_low_ammo_slot_at_the_power_station() {
        let mut g = Game::new(Rules::default(), 19);
        g.tick_no = 31;
        let mut bot = Seat::new(g.grid_start(1, 0), true);
        bot.r.pos = g.rules.map.pads()[4].1;
        bot.r.kit.slots = [
            Slot {
                weapon: Weapon::Seed,
                ammo: 8,
            },
            Slot {
                weapon: Weapon::Egg,
                ammo: 1,
            },
        ];
        bot.mind.pad = 4;
        bot.mind.plan_until = 200;
        let (input, _) = g.think(1, &bot);
        assert_eq!(input.slot, 3);
        assert_ne!(input.buttons & USE, 0);
        bot.r.kit.choose(input.slot, false);
        bot.last = input;
        g.seats.insert(1, bot);
        g.interact();
        let kit = g.rider(1).unwrap().kit;
        assert_eq!(kit.slots[0].weapon, Weapon::Seed);
        assert_eq!(kit.slots[1].weapon, Weapon::Zap);
    }
}
