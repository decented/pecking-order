use super::*;
// A fifth less starter damage against riders, rounded to a whole point.
fn crate_laser_damage(schema: u8, damage: i16) -> i16 {
    if schema >= CRATE_WEAPONS_VERSION {
        (damage * 4 + 2) / 5
    } else {
        damage
    }
}
pub(super) const DIRECT_RANGE: f32 = 140.;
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
    /// A Breakaway egg's charge plus one from v55, else 0.
    pub charge: u8,
}
pub(super) struct LineHit {
    pub end: Vec3,
    pub target: Option<AimTarget>,
    pub sign: Option<usize>,
    pub wall: bool,
}

/// What a shot along `dir` at `tick` meets first: a wall, something that
/// moves, a rider, a loose bird or a sign.
pub(super) fn fire_line(
    (map, tick): (ArenaId, u32),
    signs: &[u8; 6],
    eye: Vec3,
    dir: Vec3,
    weapon: Weapon,
    bodies: impl Iterator<Item = HitBody>,
    birds: impl Iterator<Item = (u32, Vec3)>,
) -> LineHit {
    let range = if weapon == Weapon::Peck {
        2.6
    } else {
        DIRECT_RANGE
    };
    fire_line_within((map, tick), signs, eye, dir, range, bodies, birds)
}

/// [`fire_line`] with a reach of `range` metres.
pub(super) fn fire_line_within(
    (map, tick): (ArenaId, u32),
    signs: &[u8; 6],
    eye: Vec3,
    dir: Vec3,
    range: f32,
    bodies: impl Iterator<Item = HitBody>,
    birds: impl Iterator<Item = (u32, Vec3)>,
) -> LineHit {
    let wall = map.trace(eye, dir * range, 0., 0.);
    let mut distance = wall.map_or(range, |(t, _)| t * range);
    // A boulder, a gate or a sail in the way is cover (v68).
    let cover = crate::movers::stop_shot(map, tick, eye, dir * distance);
    if let Some(t) = cover {
        distance *= t;
    }
    let mut target = None;
    for body in bodies {
        if let Some(t) = ray_capsule(eye, dir, &body)
            && t < distance
        {
            distance = t;
            target = Some(AimTarget::Rider(body.id));
        }
    }
    if let Some((id, t)) = companion::intersect(birds, eye, dir, distance, 0.) {
        distance = t;
        target = Some(AimTarget::LooseBird(id));
    }
    let sign = sign_intersection(map, signs, eye, dir, distance);
    if let Some((_, t)) = sign {
        distance = t;
        target = None;
    }
    LineHit {
        end: eye + dir * distance,
        target,
        sign: sign.map(|(i, _)| i),
        wall: wall.is_some() || cover.is_some(),
    }
}

/// Whether a shot from `from` to `to` at `tick` gets there: nothing that
/// stops a rider's laser in [`fire_line_within`] stands between them, no wall
/// or cover, nothing that moves and no standing sign.
pub(super) fn clear_shot(
    (map, tick): (ArenaId, u32),
    signs: &[u8; 6],
    from: Vec3,
    to: Vec3,
) -> bool {
    let line = to - from;
    let range = line.length();
    if range < 1e-4 {
        return true;
    }
    map.trace(from, line, 0., 0.).is_none()
        && crate::movers::stop_shot(map, tick, from, line).is_none()
        && sign_intersection(map, signs, from, line / range, range).is_none()
}

pub(super) fn peck_line(
    map: ArenaId,
    signs: &[u8; 6],
    eye: Vec3,
    aim: Vec3,
    bodies: impl Iterator<Item = HitBody>,
) -> Option<Vec3> {
    let mut best = None;
    let mut nearest = 2.61;
    for body in bodies {
        let center = body.pos + Vec3::Y * (eye.y - body.pos.y).clamp(RADIUS, body.height - RADIUS);
        let delta = center - eye;
        let horizontal = delta.with_y(0.);
        if horizontal.dot(aim.with_y(0.)) <= 0. || delta.length_squared() > 3.08 * 3.08 {
            continue;
        }
        let line = if ray_capsule(eye, aim, &body).is_some_and(|t| t <= 2.6) {
            aim
        } else {
            let to_body = delta.normalize_or_zero();
            if to_body.dot(aim) < 0.84 {
                continue;
            }
            to_body
        };
        let Some(t) = ray_capsule(eye, line, &body) else {
            continue;
        };
        if t <= 2.6
            && t < nearest
            && !map.occluded(eye, eye + line * t)
            && sign_intersection(map, signs, eye, line, t).is_none()
        {
            nearest = t;
            best = Some(line);
        }
    }
    best
}
/// A peck's damage from rules v68; it was 25.
pub const PECK_DAMAGE: i16 = 15;
fn peck_damage(schema: u8) -> i16 {
    if schema >= crate::matchplay::WEAPONS_VERSION {
        PECK_DAMAGE
    } else {
        25
    }
}

/// Select the slot before deciding whether this input can use a close target.
pub(super) fn prepare_attack(r: &mut Rider, input: Input, edge: u8, schema: u8) -> bool {
    r.kit.choose(
        input.equipment_slot(),
        edge & CYCLE != 0,
        schema >= crate::matchplay::WEAPONS_VERSION,
    );
    // From v68 the trigger never turns into a peck: that is right click's job.
    let primary = schema < crate::matchplay::WEAPONS_VERSION
        && input.buttons & FIRE != 0
        && r.kit.handheld() == Weapon::Laser;
    let manual = schema >= 28 && input.buttons & MELEE != 0;
    schema >= 18 && r.kit.foot_ticks == 0 && r.recharge <= 1 && (primary || manual)
}

/// What one shot of `weapon` lands on a rival now, and the ticks until the
/// next: the number the speed gauge shows. `tier` is this tick's laser tier.
/// With `speed_hits` (speed kills) every weapon but Laser Eyes scales with
/// the rider's speed ([`hit_scale`]); Laser Eyes grow with speed on their
/// own. `None` when nothing fires now (under Breakaway below a trot), or
/// for a weapon whose damage is not one direct hit (eggs and seeds burst).
pub fn shot_damage(
    schema: u8,
    r: &Rider,
    weapon: Weapon,
    tier: LaserTier,
    speed_hits: bool,
) -> Option<(i16, u8)> {
    // From v68 the slingshot stands in for a laser too slow to fire.
    let stand_in = schema >= crate::matchplay::WEAPONS_VERSION && r.kit.foot_ticks == 0;
    let weapon = match weapon {
        Weapon::Laser if tier == LaserTier::Cold && stand_in => Weapon::Sling,
        _ if tier == LaserTier::Cold && !(stand_in && weapon == Weapon::Sling) => return None,
        weapon => weapon,
    };
    let steady = schema >= crate::matchplay::BEAM_VERSION;
    let (damage, refire) = match weapon {
        Weapon::Laser => match tier {
            LaserTier::Pulse | LaserTier::Beam if steady => {
                (breakaway::beam_bite(r.speed()), BEAM_REFIRE)
            }
            LaserTier::Classic | LaserTier::Pulse => (r.laser_damage(), weapon.refire_ticks()),
            LaserTier::Blink => (BLINK_DAMAGE, weapon.refire_ticks()),
            LaserTier::Beam => (BEAM_DAMAGE, BEAM_REFIRE),
            LaserTier::Cold => unreachable!(),
        },
        Weapon::Peck => (peck_damage(schema), weapon.refire_ticks()),
        Weapon::Sling => (15, weapon.refire_ticks()),
        _ => return None,
    };
    let damage = if speed_hits && weapon == Weapon::Laser && tier != LaserTier::Classic {
        crate_laser_damage(schema, damage)
    } else if speed_hits && weapon != Weapon::Laser {
        libm::roundf(f32::from(damage) * hit_scale(r.speed())) as i16
    } else {
        damage
    };
    Some((damage, refire))
}

#[allow(clippy::too_many_arguments)]
pub(super) fn trigger(
    id: u64,
    r: &mut Rider,
    input: Input,
    tick: u32,
    seen: u32,
    close: Option<Vec3>,
    schema: u8,
    tier: LaserTier,
) -> Option<Shot> {
    let breakaway = tier != LaserTier::Classic;
    if r.overheat > 0 {
        r.overheat -= 1;
        if r.overheat == 0 {
            // Breakaway: an emptied laser comes back with one blink left,
            // and only running refills it.
            r.heat = if breakaway { 70. } else { 0. };
        }
    } else if breakaway {
        // Breakaway: the laser refills with running, even while firing.
        r.heat = (r.heat - (2. + 2.2 * r.speed()) * DT).max(0.);
    } else if r.kit.last_laser > 0 && tick - r.kit.last_laser >= 30 {
        r.heat = (r.heat - (25. + 25. * r.laser_power()) * DT).max(0.);
    }
    r.recharge = r.recharge.saturating_sub(1);
    // From v55 a Breakaway egg grows as its rider runs.
    let charged_egg = breakaway && schema >= CHARGED_VERSION && r.kit.handheld() == Weapon::Egg;
    if charged_egg {
        r.kit.charge = breakaway::grow_egg(r.kit.charge, r.speed());
    }
    let slow_slings = schema >= crate::matchplay::WEAPONS_VERSION && tier == LaserTier::Cold;
    // Too slow to peck, a rival alongside does not take the slingshot away.
    let close = close.filter(|_| !slow_slings);
    let peck = (input.buttons & MELEE != 0 || close.is_some()) && r.kit.foot_ticks == 0;
    let mut weapon = if peck { Weapon::Peck } else { r.kit.handheld() };
    // From v68 the slingshot works at any pace, and takes the place of a
    // laser too slow to fire.
    // From v68 the Zap arcs while held, at any pace (see `zap`).
    if schema >= crate::matchplay::WEAPONS_VERSION && weapon == Weapon::Zap {
        let held = input.buttons & FIRE != 0;
        if !held {
            r.kit.charge = 0;
        }
        if !held || r.recharge > 0 || !crate::matchplay::zap_live(r.speed(), tick) {
            return None;
        }
        // Marked once a bite, so clients crackle rather than drone.
        if tick.is_multiple_of(crate::matchplay::ZAP_EVERY) {
            r.shot = tick;
        }
        r.kit.last_weapon = weapon;
        return Some(Shot {
            id,
            eye: r.eye(),
            dir: input.direction(),
            velocity: r.vel,
            weapon,
            damage: crate::matchplay::ZAP_BITE,
            view: tick,
            charge: 0,
        });
    }
    let slinging = schema >= crate::matchplay::WEAPONS_VERSION && !peck;
    if slinging && tier == LaserTier::Cold && weapon == Weapon::Laser {
        weapon = Weapon::Sling;
    }
    // From v70 the Bag of Seed is the weapon for when there is no room to
    // run: the bird blasts at any pace.
    let brawl = weapon == Weapon::Seed && Balance::at(schema).seed_brawl();
    if tier == LaserTier::Cold && !(slinging && weapon == Weapon::Sling) && !brawl {
        // Breakaway, below a trot: run to fire.
        if !charged_egg {
            r.kit.charge = 0;
        }
        return None;
    }
    let egg_charge = if charged_egg { r.kit.charge + 1 } else { 0 };
    let fire = peck || input.buttons & FIRE != 0;
    if r.recharge > 0 {
        return None;
    }
    // From v69 every laser in the saddle is one steady beam.
    let steady = schema >= crate::matchplay::BEAM_VERSION
        && matches!(tier, LaserTier::Pulse | LaserTier::Beam);
    let damage = match weapon {
        Weapon::Zap => {
            let needed = Balance::at(schema).charge_ticks(r.laser_power());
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
            let (heat, damage) = match tier {
                _ if steady => (0., breakaway::beam_bite(r.speed())),
                LaserTier::Classic | LaserTier::Pulse => (20., r.laser_damage()),
                LaserTier::Blink | LaserTier::Cold => (34., BLINK_DAMAGE),
                LaserTier::Beam => (0., BEAM_DAMAGE),
            };
            r.heat = (r.heat + heat).min(100.);
            if r.heat >= 100. {
                r.overheat = 90;
            }
            damage
        }
        Weapon::Peck => peck_damage(schema),
        Weapon::Sling => 15,
        Weapon::Egg => 80,
        Weapon::Seed if brawl => SEED_PELLET_DAMAGE,
        Weapon::Seed => 9,
        Weapon::Lasso
        | Weapon::Hook
        | Weapon::HotEgg
        | Weapon::Rod
        | Weapon::Hazard
        | Weapon::Goose => {
            return None;
        }
    };
    r.kit.charge = 0;
    let mut left = 0;
    if weapon.uses_ammo() {
        let slot = &mut r.kit.slots[(r.kit.selected - 1) as usize];
        slot.ammo = slot.ammo.saturating_sub(1);
        left = slot.ammo;
        if slot.ammo == 0 {
            *slot = Slot::default();
            r.kit.selected = 0;
        }
    }
    r.recharge = if weapon == Weapon::Laser && (steady || tier == LaserTier::Beam) {
        BEAM_REFIRE
    } else if brawl && left > 0 && left.is_multiple_of(SEED_MOUTHFUL) {
        // The beak is empty (v70): head back while the next mouthful goes in.
        SEED_RELOAD_TICKS
    } else if brawl {
        SEED_BLAST_TICKS
    } else {
        weapon.refire_ticks()
    };
    r.shot = tick;
    r.kit.last_weapon = weapon;
    Some(Shot {
        id,
        eye: r.eye(),
        dir: close.unwrap_or_else(|| input.direction()),
        velocity: r.vel,
        weapon,
        damage,
        view: input
            .view
            .min(seen)
            .clamp(tick.saturating_sub(MAX_REWIND_TICKS), tick),
        charge: if weapon == Weapon::Egg { egg_charge } else { 0 },
    })
}
pub(super) fn object(
    kind: ObjectKind,
    owner: u64,
    pos: Vec3,
    vel: Vec3,
    expires: u32,
) -> MovingObject {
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
    pub(crate) fn speed_hits_on(&self) -> bool {
        self.schema >= SPEED_HITS_VERSION
            && !self.rules.practice
            && (self.twists.is_some_and(Twists::nobody_dies)
                || (self.schema >= SPEED_KILLS_VERSION && self.breakaway_on() && !self.gallery()))
    }
    #[allow(clippy::too_many_arguments)]
    pub(super) fn damage(
        &mut self,
        owner: u64,
        target: u64,
        damage: i16,
        buck: bool,
        weapon: Weapon,
        source: Vec3,
        direct: bool,
    ) {
        // Team Frag: a teammate's weapon, peck or blast does nothing at all.
        if self.allies(owner, target) {
            self.team_audit.blocked += 1;
            return;
        }
        // Spawn protection (v39) ignores the hit entirely: no damage, no hit
        // confirmation and no record.
        if self.rider(target).is_some_and(|r| self.shielded(&r)) {
            return;
        }
        if self.gallery_ignores(target, weapon) || !self.gallery_hit(owner, target) {
            return;
        }
        let killer = self.rider(owner).filter(|_| owner != target);
        let crates_only = self.crate_weapons();
        // From v47 under Nobody dies, faster riders hit harder. Laser Eyes
        // already grow with speed.
        let damage = match killer {
            Some(_) if crates_only && weapon == Weapon::Laser => {
                crate_laser_damage(self.schema, damage)
            }
            // The Zap bites the same at any pace (v68): speed buys contact.
            // Nor does the Bag of Seed (v70): it rewards slow and close.
            Some(k)
                if self.speed_hits_on()
                    && weapon != Weapon::Laser
                    && !(weapon == Weapon::Zap
                        && self.schema >= crate::matchplay::WEAPONS_VERSION)
                    && !(weapon == Weapon::Seed && Balance::at(self.schema).seed_brawl())
                    && weapon != Weapon::Goose =>
            {
                libm::roundf(f32::from(damage) * hit_scale(k.speed())) as i16
            }
            _ => damage,
        };
        let attacker = killer.map(|r| Appearance::unpack(r.livery).rider as u8);
        // King of the Cake: an unseat or frag of the carrier knocks it loose.
        let cake_carrier = self.cake_carrier() == Some(target);
        let Some(seat) = self.seats.get_mut(&target) else {
            return;
        };
        let r = &mut seat.r;
        if r.hp <= 0 || (self.schema >= 19 && r.kit.recovering_on_foot()) {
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
        self.team_audit.hits.push((owner, target));
        r.hp = (r.hp - damage).max(0);
        let unseated = self.schema >= 19
            && r.kit.foot_ticks == 0
            && (r.hp == 0 || buck)
            && !self.rules.practice;
        let mut flags = 0;
        if weapon == Weapon::Peck && buck {
            flags |= crate::kill_flags::FAST_PECK;
        }
        if direct {
            flags |= crate::kill_flags::DIRECT_EGG;
        }
        if cake_carrier {
            flags |= crate::kill_flags::CAKE;
        }
        if self.jousting {
            flags |= crate::kill_flags::JOUST;
        }
        if self.trapping {
            flags |= crate::kill_flags::TRAP;
        }
        // The record observes the hit; it never feeds back into the simulation.
        let record = killer.map(|k| {
            let high = !k.grounded
                && self
                    .rules
                    .map
                    .trace(k.pos, Vec3::NEG_Y * crate::AIRBORNE_HEIGHT, 0., 0.)
                    .is_none();
            let flags = flags | if high { crate::kill_flags::AIRBORNE } else { 0 };
            crate::KillRecord::between(self.tick_no, (owner, &k), (target, r), weapon, flags)
        });
        let nobody_dies = self.twists.is_some_and(Twists::nobody_dies);
        if unseated && nobody_dies {
            // Furthest run: the victim's run ends and pays its bonus.
            self.run_bonus(owner, target);
        }
        let furthest = self.furthest_on();
        let Some(seat) = self.seats.get_mut(&target) else {
            return;
        };
        let r = &mut seat.r;
        if unseated {
            if self.schema >= crate::matchplay::WEAPONS_VERSION {
                r.kit.slots = Default::default();
                r.kit.selected = 0;
                r.kit.charge = 0;
                if let Some(gear) = &mut seat.gear {
                    gear.gadget = crate::Gadget::None;
                    gear.uses = 0;
                    gear.hook = None;
                }
            }
            companion::eject(
                &mut self.field,
                target,
                r,
                &mut seat.mount_target,
                nobody_dies,
            );
            // Nobody dies: the knock-off is the score.
            let scored = nobody_dies && target != owner;
            if scored && let Some(eliminator) = &mut seat.eliminator {
                *eliminator = owner;
            }
            // Under Nobody dies a scoring knock-off is recorded as the
            // match's scoring event, as a frag is under the classic rules.
            if let Some(mut record) = record {
                if !scored {
                    record.flags |= crate::kill_flags::UNSEAT;
                }
                self.feed.push(record);
            }
            if scored && let Some(s) = self.seats.get_mut(&owner) {
                if !furthest {
                    s.r.score += 1;
                }
                s.frags.award(self.tick_no);
                if let Some(n) = self.kills.get_mut(weapon as usize) {
                    *n += 1;
                }
                self.standings_changed = true;
            }
        } else if r.hp == 0 {
            if let Some(eliminator) = &mut seat.eliminator {
                *eliminator = owner;
            }
            if self.schema >= SADDLE_RESPAWN_VERSION && !crates_only {
                // From v39 every loaded slot falls with the jockey outside crate-only play.
                for slot in r.kit.slots {
                    drop_item(
                        self.rules.map,
                        &mut self.field,
                        target,
                        r.pos,
                        slot,
                        self.tick_no,
                    );
                }
            } else if self.schema < SADDLE_RESPAWN_VERSION && r.kit.selected > 0 {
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
                s.frags.award(self.tick_no);
                if let Some(n) = self.kills.get_mut(weapon as usize) {
                    *n += 1;
                }
                if let Some(record) = record {
                    self.feed.push(record);
                }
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
            if weapon == Weapon::Peck
                && let Some(at) = &mut shooter.last_peck_hit
            {
                *at = self.tick_no;
            }
            if unseated && let Some(at) = &mut shooter.last_unseat {
                *at = self.tick_no;
            }
        }
    }
    /// A moving obstacle met a rider: a hard enough blow hurts, and a
    /// harder one throws them, as a hit that bucks does. Nobody scores.
    pub(super) fn struck_by_mover(&mut self, id: u64, bump: crate::movers::Bump) {
        if bump.blow < crate::movers::HURT_BLOW {
            return;
        }
        self.mover_hits += 1;
        let thrown = bump.blow >= crate::movers::UNSEAT_BLOW;
        let amount = if thrown { 30 } else { 10 };
        let up = |game: &Self| {
            game.rider(id)
                .is_some_and(|r| r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0)
        };
        let before = up(self);
        self.damage(id, id, amount, thrown, Weapon::Hazard, bump.at, false);
        // Everyone is told who it threw or killed. Nobody scored.
        if before
            && !up(self)
            && let Some(r) = self.rider(id)
        {
            let record = crate::KillRecord::obstacle(self.tick_no, (id, &r), bump.kind);
            self.feed.push(record);
        }
    }
    pub(super) fn shoot(&mut self, shot: Shot) {
        if let Some(n) = self.shots.get_mut(shot.weapon as usize) {
            *n += 1;
        }
        let Shot {
            id,
            eye,
            dir,
            velocity,
            weapon,
            damage,
            view,
            charge,
        } = shot;
        if weapon == Weapon::Zap && self.schema >= crate::matchplay::WEAPONS_VERSION {
            self.zap_arc(id, eye, dir);
            return;
        }
        if weapon == Weapon::Seed && Balance::at(self.schema).seed_brawl() {
            self.seed_blast(id, eye, dir, velocity, view);
            return;
        }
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
                o.yaw = i16::from(charge);
                self.field.add(o);
            }
            self.seats.get_mut(&id).unwrap().r.beam = eye + dir * 2.;
            return;
        }
        // The riders and the obstacles as the shooter saw them.
        let (seen, bodies) = self
            .history
            .iter()
            .rev()
            .find(|(t, _)| *t <= view)
            .unwrap_or(&self.history[0]);
        let hit = fire_line(
            (self.rules.map, *seen),
            &self.field.sign_damage,
            eye,
            dir,
            weapon,
            // Spawn protection (v39): the line passes through a shielded rider.
            bodies
                .iter()
                .filter(|b| b.id != id && !self.shielded_id(b.id))
                .cloned(),
            self.bird_targets(),
        );
        if let Some(index) = hit.sign {
            self.field.sign_damage[index] =
                self.field.sign_damage[index].saturating_add(damage as u8);
        }
        let end = hit.end;
        self.goose_pop_line(id, eye, end);
        self.seats.get_mut(&id).unwrap().r.beam = end;
        self.cut_by_line(id, eye, end);
        if let Some(AimTarget::LooseBird(bird_id)) = hit.target {
            // Team Frag: a teammate's shot never startles a teammate's ostrich.
            if !self.teammates_bird(id, bird_id) {
                self.scare(bird_id, dir);
            }
        } else if let Some(AimTarget::Rider(target)) = hit.target {
            let Some(r) = self.rider(target) else { return };
            let closing = (velocity - r.vel).dot(dir);
            // From v68 a peck is the light poke its shot says it is.
            let amount =
                if weapon == Weapon::Peck && self.schema < crate::matchplay::WEAPONS_VERSION {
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
                false,
            );
        } else if hit.wall && matches!(weapon, Weapon::Laser | Weapon::Zap) {
            // From v69 a burn lasts as long as the beam was strong: a pointer
            // leaves none, a full beam one that stays all match.
            let graded = self.schema >= crate::matchplay::BEAM_VERSION;
            let strength = match self.rider(id) {
                Some(r) if graded && weapon == Weapon::Laser && r.kit.foot_ticks == 0 => {
                    breakaway::beam_strength(r.speed())
                }
                _ => 1.,
            };
            let Some(life) = (if graded {
                breakaway::burn_ticks(strength)
            } else {
                Some(u32::MAX)
            }) else {
                return;
            };
            let expires = if life == u32::MAX {
                u32::MAX
            } else {
                self.tick_no + life
            };
            let scorches = || {
                self.field
                    .objects
                    .iter()
                    .enumerate()
                    .filter(|(_, o)| o.kind == ObjectKind::Scorch)
            };
            if scorches().count() >= 32 {
                // Make room: from v69 the burn nearest its end, else the oldest.
                let gone = if graded {
                    scorches().min_by_key(|(_, o)| o.expires).map(|(i, _)| i)
                } else {
                    scorches().next().map(|(i, _)| i)
                };
                if let Some(i) = gone {
                    self.field.objects.remove(i);
                }
            }
            let mut mark = object(
                ObjectKind::Scorch,
                id,
                end - dir * 0.04,
                Vec3::ZERO,
                expires,
            );
            if graded {
                mark.yaw = breakaway::burn_end_second(expires);
            }
            self.field.add(mark);
        }
    }
    /// One blast from a Bag of Seed (v70): every pellet is hit-tested at
    /// once along its line, against the riders as the shooter saw them.
    /// Pellets on one rider land as one hit, and enough of them stagger.
    fn seed_blast(&mut self, id: u64, eye: Vec3, dir: Vec3, velocity: Vec3, view: u32) {
        let speed = self.rider(id).map_or(0., |r| r.speed());
        let (seen, bodies) = self
            .history
            .iter()
            .rev()
            .find(|(t, _)| *t <= view)
            .unwrap_or(&self.history[0]);
        let seen = *seen;
        let bodies: Vec<HitBody> = bodies
            .iter()
            .filter(|b| b.id != id && !self.shielded_id(b.id))
            .cloned()
            .collect();
        let birds: Vec<_> = self.bird_targets().collect();
        // (rider, damage, pellets, push) in the order first struck.
        let mut struck: Vec<(u64, i16, usize, Vec3)> = Vec::new();
        let mut scared: Vec<(u32, Vec3)> = Vec::new();
        for line in seed_pellets(dir, speed, self.tick_no) {
            let hit = fire_line_within(
                (self.rules.map, seen),
                &self.field.sign_damage,
                eye,
                line,
                SEED_RANGE,
                bodies.iter().cloned(),
                birds.iter().copied(),
            );
            self.goose_pop_line(id, eye, hit.end);
            let distance = hit.end.distance(eye);
            let damage = seed_pellet_damage(distance);
            if let Some(index) = hit.sign {
                self.field.sign_damage[index] =
                    self.field.sign_damage[index].saturating_add(damage as u8);
            }
            match hit.target {
                Some(AimTarget::Rider(target)) => {
                    let push = line.with_y(0.).normalize_or_zero();
                    match struck.iter_mut().find(|(t, ..)| *t == target) {
                        Some(entry) => {
                            entry.1 += damage;
                            entry.2 += 1;
                            entry.3 += push;
                        }
                        None => struck.push((target, damage, 1, push)),
                    }
                }
                Some(AimTarget::LooseBird(bird)) if !scared.iter().any(|(b, _)| *b == bird) => {
                    scared.push((bird, line));
                }
                _ => {}
            }
            // The grain the clients draw flies to where its pellet ended and
            // no further. It is only a picture: the pellet has already hit.
            let grain = velocity + line * 70.;
            let along = grain.dot(line).max(10.);
            let flight = libm::ceilf(distance / (along * DT)).max(1.) as u32;
            let mut o = object(ObjectKind::Seed, id, eye, grain, self.tick_no + flight);
            o.launch = velocity;
            self.field.add(o);
        }
        if let Some(r) = self.seats.get_mut(&id).map(|s| &mut s.r) {
            r.beam = eye + dir * 2.;
            // The blast nudges the bird back a little.
            r.vel -= dir.with_y(0.).normalize_or_zero() * SEED_RECOIL;
        }
        for (bird, line) in scared {
            if !self.teammates_bird(id, bird) {
                self.scare(bird, line);
            }
        }
        for (target, damage, pellets, push) in struck {
            if damage <= 0 || self.allies(id, target) {
                continue;
            }
            self.damage(id, target, damage, false, Weapon::Seed, eye, false);
            // Stopping power: the rider hit hard is held and pushed back,
            // then cannot be staggered again for a second, so a mouthful
            // never locks anyone up.
            let tick = self.tick_no;
            if pellets >= SEED_STAGGER_PELLETS
                && let Some(seat) = self.seats.get_mut(&target)
                && seat.r.hp > 0
                && seat.r.dead == 0
                && seat.stagger_free.is_none_or(|free| tick >= free)
            {
                let r = &mut seat.r;
                r.recharge = r.recharge.max(SEED_STAGGER_TICKS);
                r.vel += push.normalize_or_zero() * SEED_KNOCK * pellets as f32;
                if let Some(free) = &mut seat.stagger_free {
                    *free = tick + u32::from(SEED_STAGGER_TICKS + SEED_STAGGER_IMMUNE_TICKS);
                }
            }
        }
    }
    /// The loose ostrich `bird` belongs to a teammate of `shooter`.
    fn teammates_bird(&self, shooter: u64, bird: u32) -> bool {
        self.field
            .objects
            .iter()
            .find(|o| o.id == bird)
            .is_some_and(|o| self.allies(shooter, o.owner))
    }
    fn bird_targets(&self) -> impl Iterator<Item = (u32, Vec3)> + '_ {
        self.field
            .objects
            .iter()
            .filter(|o| self.schema >= 19 && o.kind.is_bird())
            .map(|o| (o.id, o.pos))
    }
    pub(super) fn explode(&mut self, o: &MovingObject, direct: Option<u64>) {
        // A charged Breakaway egg (v55) bursts wider and harder.
        let (reach, strength, direct_damage) =
            breakaway::object_charge(o.yaw).map_or((1., 1., 80), breakaway::charged_blast);
        let (base_radius, base_peak) = Balance::at(self.schema).egg_splash();
        let (radius, peak) = (base_radius * reach, base_peak * strength);
        self.cut_by_blast(o.owner, o.pos, 2.);
        self.goose_pop_blast(o.owner, o.pos, radius);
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
                // From v39 any direct egg hit knocks the jockey out of the saddle.
                let buck = closing >= 15. || self.schema >= SADDLE_RESPAWN_VERSION;
                self.damage(o.owner, id, direct_damage, buck, Weapon::Egg, o.pos, true);
            } else if distance < radius && !self.rules.map.occluded(o.pos, closest) {
                // The egg jump keeps its two-metre reach in every version.
                if id == o.owner && distance >= 2. {
                    continue;
                }
                if id == o.owner {
                    let rider = &mut self.seats.get_mut(&id).unwrap().r;
                    push_owner(self.rules.map, rider, o.pos);
                    self.damage(id, id, 20, false, Weapon::Egg, o.pos, false);
                    if self.rules.practice
                        && let Some(seat) = self.seats.get_mut(&id)
                        && seat.trial.gate == 5
                        && seat.trial.start != 0
                    {
                        let (x, z, _) = GATES[5];
                        if (seat.r.pos.x - x).powi(2) + (seat.r.pos.z - z).powi(2)
                            < GATE_RADIUS_SQUARED
                        {
                            seat.trial.pass(self.tick_no);
                        }
                    }
                } else {
                    self.damage(
                        o.owner,
                        id,
                        (peak * (1. - distance / radius)).ceil() as i16,
                        false,
                        Weapon::Egg,
                        o.pos,
                        false,
                    );
                }
            }
        }
        let mut blast = object(
            ObjectKind::Explosion,
            o.owner,
            o.pos,
            Vec3::ZERO,
            self.tick_no + BLAST_TICKS,
        );
        blast.yaw = o.yaw;
        self.field.add(blast);
    }
    pub(super) fn advance_field(&mut self) {
        let tick = self.tick_no;
        // Eggs and seeds fly through a rider with spawn protection (v39).
        let bodies: Vec<_> = self
            .seats
            .iter()
            .filter(|(_, s)| s.r.hp > 0 && !self.shielded(&s.r))
            .map(|(&id, s)| hit_body(id, s.r))
            .collect();
        let birds: Vec<_> = self.bird_targets().collect();
        let mut scares = Vec::new();
        let mut retained = Vec::new();
        for mut o in std::mem::take(&mut self.field.objects) {
            match o.kind {
                // From v70 flying grain is only the picture of pellets
                // that have already hit (`seed_blast`).
                ObjectKind::Seed if Balance::at(self.schema).seed_brawl() => {
                    o.pos += o.vel * DT;
                    if tick >= o.expires {
                        continue;
                    }
                }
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
                    // It breaks on a boulder, a gate or a sail as on a wall.
                    let reach = step * limit.map_or(1., |d| d / step.length().max(1e-6));
                    if let Some(t) = crate::movers::stop_shot(self.rules.map, tick, o.pos, reach) {
                        limit = Some(t * reach.length());
                    }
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
                    let mut bird_hit = companion::intersect(
                        birds.iter().copied(),
                        o.pos,
                        dir,
                        limit.unwrap_or(step.length()),
                        if egg { 0.20 } else { 0.035 },
                    );
                    if let Some((_, d)) = bird_hit {
                        limit = Some(d);
                        hit = None;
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
                        bird_hit = None;
                    }
                    if let Some(d) = limit {
                        o.pos += dir * (d - 0.015).max(0.);
                    } else {
                        o.pos += step;
                    }
                    if limit.is_some() || tick >= o.expires {
                        if let Some((id, _)) = bird_hit {
                            scares.push((id, dir, o.owner));
                        }
                        if egg {
                            for &(id, at) in &birds {
                                let delta = at + Vec3::Y - o.pos;
                                if delta.length_squared() < 9.
                                    && !self.rules.map.occluded(o.pos, at + Vec3::Y)
                                {
                                    scares.push((id, delta, o.owner));
                                }
                            }
                            self.explode(&o, hit);
                        } else if let Some(id) = hit {
                            self.damage(o.owner, id, 9, false, Weapon::Seed, o.pos - dir, false);
                        }
                        continue;
                    }
                }
                kind if self.schema >= 19 && kind.is_bird() => {
                    let owner = self.rider(o.owner);
                    companion::advance(self.rules.map, &mut o, owner);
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
        for (id, direction, owner) in scares {
            // Team Frag: a teammate's egg never startles a teammate's ostrich.
            if !self.teammates_bird(owner, id) {
                self.scare(id, direction);
            }
        }
    }
    pub(super) fn interact(&mut self, jumps: &[u64]) {
        let tick = self.tick_no;
        let nobody_dies = self.twists.is_some_and(Twists::nobody_dies);
        let any_saddle = self.mischief_on() && self.twists.is_some_and(Twists::any_saddle);
        let bunting = self.bunting_on();
        let breakaway = self.breakaway_on();
        let crates_only = self.crate_weapons();
        // The run-back cap: from v57 under speed kills too, so a rider the
        // EMP flings far from their bird isn't stranded.
        let bird_returns =
            nobody_dies || (self.schema >= SPEED_KILLS_VERSION && breakaway && !self.gallery());
        // From v51 a stranded bird is set down clear of every rider's body.
        let bodies: Vec<(u64, Vec3, f32)> = if self.schema >= STRANDED_BESIDE_VERSION {
            self.seats
                .iter()
                .filter(|(_, s)| s.r.hp > 0)
                .map(|(&id, s)| {
                    let radius = if s.r.kit.foot_ticks == 0 {
                        0.86
                    } else {
                        RADIUS
                    };
                    (id, s.r.pos, radius)
                })
                .collect()
        } else {
            Vec::new()
        };
        for (&id, s) in &mut self.seats {
            let r = &mut s.r;
            if r.hp <= 0 {
                continue;
            }
            let use_key = s.last.buttons & USE != 0;
            // From v15 a held use stays armed until it actually replaces a slot.
            let held_swap = self.schema >= 15;
            for (i, &(item, p)) in self.rules.map.pads().iter().enumerate() {
                if self.field.pads[i] > tick || !Balance::at(self.schema).on_pad(r.pos, p) {
                    continue;
                }
                // Breakaway (v52): weapons come by airdrop, not from pads.
                // The egg pads came back in v55, but until v57 nobody could
                // take the launcher off them.
                if item.weapon().is_some()
                    && (crates_only
                        || (breakaway
                            && self.schema < INVENTORY_VERSION
                            && !(self.schema >= SPEED_KILLS_VERSION && item == Item::Egg)))
                {
                    continue;
                }
                // Bunting (v49): any live pad hands a mounted rider a kit.
                if bunting
                    && r.kit.foot_ticks == 0
                    && let Some(k) = s.bunting.as_mut()
                {
                    k.held = true;
                }
                if let Some(weapon) = item.weapon() {
                    let Some(old) = r.kit.collect_at(
                        Slot {
                            weapon,
                            ammo: Balance::at(self.schema).ammo(weapon),
                        },
                        use_key && !s.used,
                        Balance::at(self.schema),
                    ) else {
                        continue;
                    };
                    if held_swap && old.ammo > 0 {
                        s.used = true;
                    }
                    drop_item(self.rules.map, &mut self.field, id, r.pos, old, tick);
                } else if r.hp < 100 && (self.schema < 19 || r.kit.foot_ticks == 0) {
                    r.hp = (r.hp + 25).min(100);
                } else {
                    continue;
                }
                self.field.pads[i] = tick + Balance::at(self.schema).pad_cooldown(item);
                self.pickups[item as usize] += 1;
            }
            let mut nearby_drops =
                self.field
                    .objects
                    .iter()
                    .enumerate()
                    .filter_map(|(index, o)| {
                        let weapon = o.kind.dropped_weapon()?;
                        let distance = r.pos.distance_squared(o.pos);
                        (distance < 2.65 && o.reclaim_delay(id, tick) == 0).then_some((
                            index,
                            distance,
                            Slot {
                                weapon,
                                ammo: o.ammo,
                            },
                        ))
                    });
            let try_collect = |(index, distance, pickup)| {
                let mut kit = r.kit;
                let old = kit.collect_at(pickup, use_key && !s.used, Balance::at(self.schema))?;
                Some((index, distance, kit, old))
            };
            let collected = if self.schema >= 34 {
                nearby_drops
                    .filter_map(try_collect)
                    .min_by(|a, b| a.1.total_cmp(&b.1).then_with(|| a.0.cmp(&b.0)))
            } else {
                // Old recordings tried only the first drop in range.
                nearby_drops.next().and_then(try_collect)
            };
            if let Some((index, _, kit, old)) = collected {
                r.kit = kit;
                self.field.objects.remove(index);
                if held_swap && old.ammo > 0 {
                    s.used = true;
                }
                drop_item(self.rules.map, &mut self.field, id, r.pos, old, tick);
            }
            s.used = use_key && (!held_swap || s.used);
            if r.kit.foot_ticks == 0 {
                continue;
            }
            r.kit.foot_ticks = r.kit.foot_ticks.saturating_add(1);
            if self.schema >= 19 {
                let bird = if any_saddle {
                    // Any saddle: the nearest loose bird in reach, or your own
                    // when it is sprinting back to you.
                    self.field
                        .objects
                        .iter()
                        .enumerate()
                        .filter(|(_, o)| {
                            (o.owner == id && o.kind.is_bird() || o.kind == ObjectKind::Bird)
                                && self.rules.map.can_mount(r, o.pos)
                        })
                        .min_by(|a, b| {
                            a.1.pos
                                .distance_squared(r.pos)
                                .total_cmp(&b.1.pos.distance_squared(r.pos))
                        })
                        .map(|(index, _)| index)
                } else {
                    self.field.objects.iter().position(|o| {
                        o.owner == id && o.kind.is_bird() && self.rules.map.can_mount(r, o.pos)
                    })
                };
                let jump = jumps.binary_search(&id).is_ok();
                // A tap just before contact can finish once the saddle is reachable.
                // Only a fresh on-foot jump starts the six-tick window.
                let pending_jump = self.schema >= 24 && r.kit.mounting > 0;
                if self.schema >= 24 {
                    r.kit.mounting = if jump {
                        6
                    } else {
                        r.kit.mounting.saturating_sub(1)
                    };
                }
                // Nobody dies: a thrown rider lands before they can remount.
                let landed = !nobody_dies || r.grounded || r.kit.foot_ticks > HZ as u16;
                if let Some(index) = bird.filter(|_| {
                    (use_key || jump || pending_jump) && !r.kit.recovering_on_foot() && landed
                }) {
                    let bird = self.field.objects.remove(index);
                    if bird.owner != id {
                        // You ride the bird you grabbed, in its colours. The bird
                        // you left behind passes to the rider you took it from,
                        // so every rider on foot still has exactly one.
                        for left in self
                            .field
                            .objects
                            .iter_mut()
                            .filter(|o| o.owner == id && o.kind.is_bird())
                        {
                            left.owner = bird.owner;
                        }
                        r.livery = Appearance {
                            rider: Appearance::unpack(r.livery).rider,
                            ..Appearance::unpack(bird.livery)
                        }
                        .pack();
                    }
                    r.pos = bird.pos;
                    r.vel = bird.vel.clamp_length_max(remount_speed(self.schema));
                    r.hp = 100;
                    r.kit.foot_ticks = 0;
                    r.kit.mounting = 0;
                    s.mount_target = bird.id;
                    if nobody_dies {
                        // Back in the saddle with the two-second shield.
                        r.spawn_tick = tick;
                    }
                } else if bird_returns
                    && self.schema >= MISCHIEF_VERSION
                    && r.kit.foot_ticks >= RUN_BACK_CAP_TICKS + STRANDED_TICKS
                {
                    // The cap is a promise: a bird that can't find a way back
                    // (a fence, a pocket) arrives beside its rider anyway.
                    let map = self.rules.map;
                    let once = self.schema >= STRANDED_BESIDE_VERSION;
                    let spot = once
                        .then(|| {
                            let others: Vec<_> = bodies
                                .iter()
                                .filter(|b| b.0 != id)
                                .map(|b| (b.1, b.2))
                                .chain(
                                    self.field
                                        .objects
                                        .iter()
                                        .filter(|o| o.kind.is_bird() && o.owner != id)
                                        .map(|o| (o.pos, 0.86)),
                                )
                                .collect();
                            beside(map, r, &others)
                        })
                        .flatten();
                    if let Some(bird) = self
                        .field
                        .objects
                        .iter_mut()
                        .find(|o| o.owner == id && o.kind.is_bird())
                        // From v51 a bird already standing within reach stays put.
                        // and a bird with no clear spot beside its rider waits a tick.
                        .filter(|o| {
                            !once
                                || (spot.is_some()
                                    && (o.kind != ObjectKind::Bird || !map.can_mount(r, o.pos)))
                        })
                    {
                        bird.kind = ObjectKind::Bird;
                        bird.pos = spot.unwrap_or(r.pos);
                        bird.vel = Vec3::ZERO;
                        bird.launch = Vec3::ZERO;
                        bird.ammo = 0;
                    }
                } else if bird_returns
                    && r.kit.foot_ticks >= RUN_BACK_CAP_TICKS
                    && !self
                        .field
                        .objects
                        .iter()
                        .any(|o| o.owner == id && o.kind == ObjectKind::ReturningBird)
                {
                    // The cap: the bird sprints to its rider whatever happens.
                    companion::recall(&mut self.field, id, r.pos, r.livery);
                }
                continue;
            }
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
