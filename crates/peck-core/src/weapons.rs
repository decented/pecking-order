use super::*;
pub(super) const EGG_GRAVITY: f32 = 13.;
pub(super) fn push_owner(map: ArenaId, r: &mut Rider, p: Vec3) -> bool {
    let closest = r.pos + Vec3::Y * (p.y - r.pos.y).clamp(0.2, 1.65);
    if closest.distance_squared(p) >= 4. || map.occluded(p, closest) {
        return false;
    }
    r.vel += (r.eye() - p).normalize_or_zero() * 13.;
    r.grounded = false;
    true
}
pub(super) struct Shot {
    pub id: u64,
    pub eye: Vec3,
    pub dir: Vec3,
    pub velocity: Vec3,
    pub weapon: Weapon,
    pub damage: i16,
    pub view: u32,
}
pub(super) fn trigger(
    id: u64,
    r: &mut Rider,
    input: Input,
    edge: u8,
    tick: u32,
    seen: u32,
) -> Option<Shot> {
    r.kit.choose(input.slot, edge & CYCLE != 0);
    if r.overheat > 0 {
        r.overheat -= 1;
        if r.overheat == 0 {
            r.heat = 0.;
        }
    } else if r.kit.last_laser > 0 && tick - r.kit.last_laser >= 30 {
        r.heat = (r.heat - (25. + 25. * r.laser_power()) * DT).max(0.);
    }
    r.recharge = r.recharge.saturating_sub(1);
    let peck = input.buttons & MELEE != 0 && r.kit.foot_ticks == 0;
    let weapon = if peck { Weapon::Peck } else { r.kit.handheld() };
    let fire = peck || input.buttons & FIRE != 0;
    if r.recharge > 0 {
        return None;
    }
    let damage = match weapon {
        Weapon::Zap => {
            let needed = Weapon::charge_ticks(r.laser_power());
            if fire {
                r.kit.charge = r.kit.charge.saturating_add(1);
                if r.kit.charge < needed {
                    return None;
                }
            } else if r.kit.charge == 0 {
                return None;
            }
            (100 * u16::from(r.kit.charge) / u16::from(needed)).clamp(1, 100) as i16
        }
        _ if !fire => return None,
        Weapon::Laser => {
            if r.overheat > 0 {
                return None;
            }
            r.kit.last_laser = tick;
            r.heat = (r.heat + 20.).min(100.);
            if r.heat >= 100. {
                r.overheat = 90;
            }
            r.laser_damage()
        }
        Weapon::Peck => 25,
        Weapon::Sling => 15,
        Weapon::Egg => 80,
        Weapon::Seed => 9,
    };
    r.kit.charge = 0;
    if weapon.ammo() > 0 {
        let slot = &mut r.kit.slots[(r.kit.selected - 1) as usize];
        slot.ammo = slot.ammo.saturating_sub(1);
        if slot.ammo == 0 {
            *slot = Slot::default();
            r.kit.selected = 0;
        }
    }
    r.recharge = weapon.refire_ticks();
    r.shot = tick;
    r.kit.last_weapon = weapon;
    Some(Shot {
        id,
        eye: r.eye(),
        dir: input.direction(),
        velocity: r.vel,
        weapon,
        damage,
        view: input.view.min(seen).clamp(tick.saturating_sub(15), tick),
    })
}
fn object(kind: ObjectKind, owner: u64, pos: Vec3, vel: Vec3, expires: u32) -> MovingObject {
    MovingObject {
        id: 0,
        livery: 0,
        kind,
        owner,
        pos,
        vel,
        launch: vel,
        expires,
        ammo: 0,
        yaw: 0,
    }
}
pub(super) fn hit_body(id: u64, r: Rider) -> HitBody {
    HitBody {
        id,
        pos: r.pos,
        height: hit_height(r.crouched, r.kit.foot_ticks == 0),
    }
}
fn drop_item(map: ArenaId, field: &mut Field, owner: u64, position: Vec3, slot: Slot, tick: u32) {
    if slot.ammo == 0 {
        return;
    }
    let kind = match slot.weapon {
        Weapon::Egg => ObjectKind::EggDrop,
        Weapon::Seed => ObjectKind::SeedDrop,
        Weapon::Zap => ObjectKind::ZapDrop,
        _ => return,
    };
    let floor = map
        .trace(position + Vec3::Y * 0.1, Vec3::NEG_Y * 48., 0., 0.)
        .map_or(position, |(t, _)| position + Vec3::Y * (0.1 - 48. * t));
    let mut o = object(kind, owner, floor, Vec3::ZERO, tick + 20 * HZ);
    o.ammo = slot.ammo;
    field.add(o);
}
pub(super) fn sign_intersection(
    map: ArenaId,
    sign_damage: &[u8; 6],
    origin: Vec3,
    dir: Vec3,
    limit: f32,
) -> Option<(usize, f32)> {
    if dir.z.abs() < 0.0001 {
        return None;
    }
    map.signs()
        .iter()
        .enumerate()
        .filter(|(i, _)| sign_damage[*i] < 90)
        .filter_map(|(i, p)| {
            let t = (p.z - origin.z) / dir.z;
            if !(0.0..limit).contains(&t) {
                return None;
            }
            let local = origin + dir * t - *p;
            (local.x.abs() < 1.55 && local.y.abs() < 0.64).then_some((i, t))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
}
impl Game {
    fn damage(
        &mut self,
        owner: u64,
        target: u64,
        damage: i16,
        buck: bool,
        weapon: Weapon,
        source: Vec3,
    ) {
        let attacker = self
            .rider(owner)
            .filter(|_| owner != target)
            .map(|r| Appearance::unpack(r.livery).rider as u8);
        let Some(seat) = self.seats.get_mut(&target) else {
            return;
        };
        let r = &mut seat.r;
        if r.hp <= 0 {
            return;
        }
        r.attacker_rider = attacker;
        r.hit_by = weapon;
        let incoming = source - r.pos;
        r.hurt_bearing = (libm::atan2f(incoming.x, incoming.z) * 10430.378) as i32 as i16;
        {
            let angle = f32::from(r.yaw) / 10430.378;
            let right = Vec3::new(libm::cosf(angle), 0., -libm::sinf(angle));
            r.hurt_side = if (source - r.pos).dot(right) >= 0. {
                -1
            } else {
                1
            };
        }
        r.hurt_tick = self.tick_no;
        r.hp = (r.hp - damage).max(0);
        if r.hp == 0 {
            if r.kit.selected > 0 {
                drop_item(
                    self.rules.map,
                    &mut self.field,
                    target,
                    r.pos,
                    r.kit.slots[(r.kit.selected - 1) as usize],
                    self.tick_no,
                );
            }
            r.dead = 120;
            if target != owner
                && let Some(s) = self.seats.get_mut(&owner)
            {
                s.r.score += 1;
                self.kills[weapon as usize] += 1;
            }
            self.standings_changed = true;
        } else if buck && r.kit.foot_ticks == 0 {
            let mut bird = object(ObjectKind::Bird, target, r.pos, r.vel, 0);
            bird.yaw = r.yaw;
            bird.livery = r.livery;
            self.field.add(bird);
            r.kit.foot_ticks = 1;
            r.kit.charge = 0;
            r.kit.mounting = 0;
            r.pos.y += 0.25;
        }
        if target != owner
            && let Some(shooter) = self.seats.get_mut(&owner)
        {
            shooter.r.confirmed_hit = self.tick_no;
        }
    }
    pub(super) fn shoot(&mut self, shot: Shot) {
        self.shots[shot.weapon as usize] += 1;
        let Shot {
            id,
            eye,
            dir,
            velocity,
            weapon,
            damage,
            view,
        } = shot;
        if let Some(speed) = weapon.projectile_speed() {
            let count = if weapon == Weapon::Egg { 1 } else { 10 };
            let tangent = dir.any_orthonormal_vector();
            let across = dir.cross(tangent);
            for n in 0..count {
                let angle = n as f32 * 2.3999631 + self.tick_no as f32 * 0.071;
                let spread = (tangent * libm::cosf(angle) + across * libm::sinf(angle))
                    * libm::sqrtf(n as f32)
                    * 0.021;
                let (kind, lifetime) = if weapon == Weapon::Egg {
                    (ObjectKind::Egg, 180)
                } else {
                    (ObjectKind::Seed, 16)
                };
                let mut o = object(
                    kind,
                    id,
                    eye,
                    velocity + (dir + spread).normalize_or_zero() * speed,
                    self.tick_no + lifetime,
                );
                o.launch = velocity;
                self.field.add(o);
            }
            self.seats.get_mut(&id).unwrap().r.beam = eye + dir * 2.;
            return;
        }
        let bodies = &self
            .history
            .iter()
            .rev()
            .find(|(t, _)| *t <= view)
            .unwrap_or(&self.history[0])
            .1;
        let range = if weapon == Weapon::Peck { 2.6 } else { 140. };
        let wall = self.rules.map.trace(eye, dir * range, 0., 0.);
        let mut distance = wall.map_or(range, |(t, _)| t * range);
        let mut target = None;
        for body in bodies {
            if body.id != id
                && let Some(t) = ray_capsule(eye, dir, body)
                && t < distance
            {
                distance = t;
                target = Some(body.id);
            }
        }
        if let Some((index, t)) =
            sign_intersection(self.rules.map, &self.field.sign_damage, eye, dir, distance)
        {
            self.field.sign_damage[index] =
                self.field.sign_damage[index].saturating_add(damage as u8);
            target = None;
            distance = t;
        }
        let end = eye + dir * distance;
        self.seats.get_mut(&id).unwrap().r.beam = end;
        if let Some(target) = target {
            let Some(r) = self.rider(target) else { return };
            let closing = (velocity - r.vel).dot(dir);
            let amount = if weapon == Weapon::Peck {
                (25. + 50. * ((closing - 5.) / 15.).clamp(0., 1.)).round() as i16
            } else {
                damage
            };
            self.damage(
                id,
                target,
                amount,
                weapon == Weapon::Peck && closing >= 15.,
                weapon,
                eye,
            );
        } else if wall.is_some() && matches!(weapon, Weapon::Laser | Weapon::Zap) {
            if self
                .field
                .objects
                .iter()
                .filter(|o| o.kind == ObjectKind::Scorch)
                .count()
                >= 32
                && let Some(i) = self
                    .field
                    .objects
                    .iter()
                    .position(|o| o.kind == ObjectKind::Scorch)
            {
                self.field.objects.remove(i);
            }
            self.field.add(object(
                ObjectKind::Scorch,
                id,
                end - dir * 0.04,
                Vec3::ZERO,
                u32::MAX,
            ));
        }
    }
    fn explode(&mut self, o: &MovingObject, direct: Option<u64>) {
        for (i, p) in self.rules.map.signs().iter().enumerate() {
            if p.distance_squared(o.pos) < 5. {
                self.field.sign_damage[i] = 100;
            }
        }
        let victims: Vec<_> = self
            .seats
            .iter()
            .filter(|(_, s)| s.r.hp > 0)
            .map(|(&id, s)| (id, s.r))
            .collect();
        for (id, r) in victims {
            let closest = r.pos + Vec3::Y * (o.pos.y - r.pos.y).clamp(0.2, 1.65);
            let delta = closest - o.pos;
            let distance = delta.length();
            if Some(id) == direct {
                let closing = (o.launch - r.vel).dot(o.vel.normalize_or_zero());
                self.damage(o.owner, id, 80, closing >= 15., Weapon::Egg, o.pos);
            } else if distance < 2. && !self.rules.map.occluded(o.pos, closest) {
                if id == o.owner {
                    let rider = &mut self.seats.get_mut(&id).unwrap().r;
                    push_owner(self.rules.map, rider, o.pos);
                    self.damage(id, id, 20, false, Weapon::Egg, o.pos);
                    if self.rules.practice
                        && let Some(seat) = self.seats.get_mut(&id)
                        && seat.trial.gate == 5
                        && seat.trial.start != 0
                    {
                        let (x, z, _) = GATES[5];
                        if (seat.r.pos.x - x).powi(2) + (seat.r.pos.z - z).powi(2) < 18. {
                            seat.trial.pass(self.tick_no);
                        }
                    }
                } else {
                    self.damage(
                        o.owner,
                        id,
                        (40. * (1. - distance / 2.)).ceil() as i16,
                        false,
                        Weapon::Egg,
                        o.pos,
                    );
                }
            }
        }
        self.field.add(object(
            ObjectKind::Explosion,
            o.owner,
            o.pos,
            Vec3::ZERO,
            self.tick_no + BLAST_TICKS,
        ));
    }
    pub(super) fn advance_field(&mut self) {
        let tick = self.tick_no;
        let bodies: Vec<_> = self
            .seats
            .iter()
            .filter(|(_, s)| s.r.hp > 0)
            .map(|(&id, s)| hit_body(id, s.r))
            .collect();
        let mut retained = Vec::new();
        for mut o in std::mem::take(&mut self.field.objects) {
            match o.kind {
                ObjectKind::Egg | ObjectKind::Seed => {
                    let egg = o.kind == ObjectKind::Egg;
                    if egg {
                        o.vel.y -= EGG_GRAVITY * DT;
                    }
                    let step = o.vel * DT;
                    let dir = step.normalize_or_zero();
                    let mut limit = self
                        .rules
                        .map
                        .trace(o.pos, step, 0., 0.)
                        .map(|(t, _)| t * step.length());
                    let mut hit = None;
                    for b in &bodies {
                        if b.id != o.owner
                            && let Some(d) =
                                sphere_cast(o.pos, dir, b, if egg { 0.20 } else { 0.035 })
                            && d <= limit.unwrap_or(step.length())
                        {
                            hit = Some(b.id);
                            limit = Some(d);
                        }
                    }
                    if let Some((i, t)) = sign_intersection(
                        self.rules.map,
                        &self.field.sign_damage,
                        o.pos,
                        dir,
                        limit.unwrap_or(step.length()),
                    ) {
                        self.field.sign_damage[i] =
                            self.field.sign_damage[i].saturating_add(if egg { 80 } else { 9 });
                        limit = Some(t);
                        hit = None;
                    }
                    if let Some(d) = limit {
                        o.pos += dir * (d - 0.015).max(0.);
                    } else {
                        o.pos += step;
                    }
                    if limit.is_some() || tick >= o.expires {
                        if egg {
                            self.explode(&o, hit);
                        } else if let Some(id) = hit {
                            self.damage(o.owner, id, 9, false, Weapon::Seed, o.pos - dir);
                        }
                        continue;
                    }
                }
                ObjectKind::Bird | ObjectKind::ReturningBird => {
                    if o.kind == ObjectKind::ReturningBird {
                        let Some(r) = self
                            .rider(o.owner)
                            .filter(|r| r.hp > 0 && r.kit.foot_ticks > 0)
                        else {
                            continue;
                        };
                        let d = r.pos - o.pos;
                        let collect = if self.schema >= 13 {
                            remount::can_collect(self.rules.map, &r, o.pos)
                        } else {
                            d.length() < 1.6
                        };
                        if collect {
                            let seat = self.seats.get_mut(&o.owner).unwrap();
                            if self.schema >= 11 {
                                seat.mount_target = 0;
                            }
                            let r = &mut seat.r;
                            r.kit.foot_ticks = 0;
                            r.kit.mounting = 0;
                            r.vel = o.vel;
                            r.vel.y = 0.;
                            if self.schema >= 13 {
                                r.vel = r.vel.try_normalize().unwrap_or_else(|| {
                                    Input {
                                        yaw: o.yaw,
                                        ..Default::default()
                                    }
                                    .direction()
                                }) * remount::SPEED;
                            }
                            continue;
                        }
                        if self.schema >= 13 {
                            if let Some(next) = remount::chase(self.rules.map, o.pos, r.pos) {
                                o.vel = (next - o.pos) / DT;
                                o.pos = next;
                            } else {
                                o.vel = Vec3::ZERO;
                            }
                        } else {
                            o.vel = d.normalize_or_zero() * 12.;
                            o.pos += o.vel * DT;
                        }
                        if self.schema < 13 || o.vel.length_squared() > 0.01 {
                            o.yaw = (libm::atan2f(o.vel.x, o.vel.z) * 10430.378) as i32 as i16;
                        }
                    } else {
                        o.vel.x *= 0.965;
                        o.vel.z *= 0.965;
                        o.vel.y -= 23. * DT;
                        let delta = o.vel * DT;
                        if let Some((t, n)) = self.rules.map.trace(o.pos, delta, RADIUS, HEIGHT) {
                            o.pos += delta * t + n * 0.001;
                            o.vel -= n * o.vel.dot(n).min(0.);
                            o.pos += o.vel * DT * (1. - t);
                        } else {
                            o.pos += delta
                        }
                        self.rules
                            .map
                            .separate(&mut o.pos, &mut o.vel, RADIUS, HEIGHT);
                        if self.schema >= 11 && o.vel.x * o.vel.x + o.vel.z * o.vel.z > 0.25 {
                            o.yaw = (libm::atan2f(o.vel.x, o.vel.z) * 10430.378) as i32 as i16;
                        }
                        if o.vel.length() < 0.3 && o.expires == 0 {
                            o.expires = tick + 8 * HZ;
                        }
                    }
                    if o.expires != 0 && tick >= o.expires {
                        continue;
                    }
                }
                _ if tick >= o.expires => continue,
                _ => {}
            }
            retained.push(o);
        }
        self.field.objects.extend(retained);
    }
    pub(super) fn interact(&mut self) {
        let tick = self.tick_no;
        for (&id, s) in &mut self.seats {
            let r = &mut s.r;
            if r.hp <= 0 {
                continue;
            }
            let use_key = s.last.buttons & USE != 0;
            for (i, &(item, p)) in self.rules.map.pads().iter().enumerate() {
                if self.field.pads[i] > tick || r.pos.distance_squared(p) > 2.65 {
                    continue;
                }
                if let Some(weapon) = item.weapon() {
                    let Some(old) = r.kit.collect(
                        Slot {
                            weapon,
                            ammo: weapon.ammo(),
                        },
                        use_key && !s.used,
                    ) else {
                        continue;
                    };
                    drop_item(self.rules.map, &mut self.field, id, r.pos, old, tick);
                } else if r.hp < 100 {
                    r.hp = (r.hp + 25).min(100);
                } else {
                    continue;
                }
                self.field.pads[i] = tick + item.cooldown();
                self.pickups[item as usize] += 1;
            }
            let near = self.field.objects.iter().position(|o| {
                matches!(
                    o.kind,
                    ObjectKind::EggDrop | ObjectKind::SeedDrop | ObjectKind::ZapDrop
                ) && r.pos.distance_squared(o.pos) < 2.65
                    && (o.owner != id || o.expires.saturating_sub(tick) < 19 * HZ)
            });
            if let Some(index) = near {
                let o = &self.field.objects[index];
                let weapon = match o.kind {
                    ObjectKind::EggDrop => Weapon::Egg,
                    ObjectKind::SeedDrop => Weapon::Seed,
                    _ => Weapon::Zap,
                };
                if let Some(old) = r.kit.collect(
                    Slot {
                        weapon,
                        ammo: o.ammo,
                    },
                    use_key && !s.used,
                ) {
                    self.field.objects.remove(index);
                    drop_item(self.rules.map, &mut self.field, id, r.pos, old, tick);
                }
            }
            s.used = use_key;
            if r.kit.foot_ticks == 0 {
                continue;
            }
            r.kit.foot_ticks = r.kit.foot_ticks.saturating_add(1);
            let bird = if !use_key {
                None
            } else if self.schema < 11 {
                self.field
                    .objects
                    .iter()
                    .position(|o| o.kind == ObjectKind::Bird && o.pos.distance_squared(r.pos) < 5.)
            } else {
                self.field
                    .objects
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| {
                        o.kind == ObjectKind::Bird && self.rules.map.can_mount(r, o.pos)
                    })
                    .min_by(|(_, a), (_, b)| {
                        a.pos
                            .distance_squared(r.pos)
                            .total_cmp(&b.pos.distance_squared(r.pos))
                    })
                    .map(|(index, _)| index)
            };
            if let Some(index) = bird {
                let uid = self.field.objects[index].id;
                if s.mount_target != uid {
                    r.kit.mounting = 0;
                    s.mount_target = uid;
                }
                r.kit.mounting += 1;
                if r.kit.mounting >= 30 {
                    let b = self.field.objects.remove(index);
                    if self.schema >= 11 {
                        r.livery = Appearance {
                            rider: Appearance::unpack(r.livery).rider,
                            ..Appearance::unpack(b.livery)
                        }
                        .pack();
                    }
                    r.pos = b.pos;
                    r.vel = b.vel;
                    r.kit.foot_ticks = 0;
                    r.kit.mounting = 0;
                }
            } else {
                r.kit.mounting = 0;
                s.mount_target = 0;
            }
            if r.kit.foot_ticks >= 8 * HZ as u16
                && !self
                    .field
                    .objects
                    .iter()
                    .any(|o| o.owner == id && o.kind == ObjectKind::ReturningBird)
            {
                let forward = Input {
                    yaw: r.yaw,
                    ..Default::default()
                }
                .direction();
                let (start, velocity, expires) = if self.schema >= 13 {
                    let Some((start, velocity)) = remount::approach(self.rules.map, r.pos, forward)
                    else {
                        continue;
                    };
                    // If the jockey crosses to another level, a fresh bird can approach from there.
                    (start, velocity, tick + 4 * HZ)
                } else {
                    (r.pos - forward * 6., forward * 12., 0)
                };
                let mut replacement =
                    object(ObjectKind::ReturningBird, id, start, velocity, expires);
                if self.schema >= 13 {
                    replacement.yaw =
                        (libm::atan2f(velocity.x, velocity.z) * 10430.378) as i32 as i16;
                }
                replacement.livery = r.livery;
                self.field.add(replacement);
            }
        }
    }
}
