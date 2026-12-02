//! Pickup feedback follows changes to the authoritative inventory, including dropped weapons.
use glam::Vec3;
use peck_session::{Balance, Slot, Snapshot, Weapon, unpack};

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Equip,
    Refill,
    Swap(Weapon),
    Heal(i16),
    AmmoFull,
    HealthFull,
    Cooldown(u16),
    ReclaimDelay(u16),
}

impl Action {
    fn actionable(&self) -> bool {
        matches!(
            self,
            Self::Equip | Self::Refill | Self::Swap(_) | Self::Heal(_)
        )
    }
}

pub struct NearbyPickup {
    pub at: Vec3,
    pub name: String,
    pub instruction: String,
    pub actionable: bool,
    pub pending_reclaim: bool,
}

pub fn nearby_prompt(frame: &Snapshot, use_key: Option<&str>) -> Option<NearbyPickup> {
    let kit = frame.own.kit;
    let pads = frame
        .arena
        .map
        .pads()
        .iter()
        .zip(frame.arena.timers)
        .map(|(&(item, at), timer)| (at, item.weapon(), timer, false));
    let drops = frame.arena.objects.iter().filter_map(|object| {
        Some((
            unpack(object.xyz),
            Some(object.kind.dropped_weapon()?),
            object.reclaim_delay(frame.version),
            true,
        ))
    });

    let best = pads
        .chain(drops)
        .filter_map(|(at, weapon, timer, dropped)| {
            let distance = at.distance_squared(frame.own.pos);
            if distance >= 25.
                || (weapon.is_none() && frame.version >= 19 && kit.foot_ticks > 0)
                || frame
                    .arena
                    .map
                    .occluded(frame.own.eye(), at + Vec3::Y * 0.85)
            {
                return None;
            }
            let action = if timer > 0 && !dropped {
                Action::Cooldown(timer.div_ceil(60))
            } else if let Some(weapon) = weapon {
                if let Some(slot) = kit.slots.iter().find(|slot| slot.weapon == weapon) {
                    if slot.ammo >= Balance::at(frame.version).ammo(weapon) {
                        Action::AmmoFull
                    } else {
                        Action::Refill
                    }
                } else if kit.slots.iter().any(|slot| slot.weapon == Weapon::Laser) {
                    Action::Equip
                } else {
                    Action::Swap(kit.slots[usize::from(kit.selected.saturating_sub(1))].weapon)
                }
            } else if frame.own.hp >= 100 {
                Action::HealthFull
            } else {
                Action::Heal((100 - frame.own.hp).min(25))
            };
            let action = if dropped && timer > 0 && action.actionable() {
                Action::ReclaimDelay(timer)
            } else {
                action
            };
            Some((distance, weapon, dropped, action, at))
        })
        .min_by(|a, b| {
            b.3.actionable()
                .cmp(&a.3.actionable())
                .then_with(|| a.0.total_cmp(&b.0))
        });

    let (_, weapon, dropped, action, at) = best?;
    let name = weapon.map_or("Seed pouch", Weapon::name);
    let source = if dropped { "Dropped " } else { "" };
    let actionable = action.actionable();
    let pending_reclaim = matches!(action, Action::ReclaimDelay(_));
    let instruction = match action {
        Action::Equip => "Move over to equip".into(),
        Action::Refill => "Move over to refill".into(),
        Action::Swap(old) => use_key.map_or_else(
            || "Bind Use in Controls to swap".into(),
            |key| format!("Hold {key} to swap {}", old.name()),
        ),
        Action::Heal(amount) => format!("Move over for +{amount} HP"),
        Action::AmmoFull => "Ammo full".into(),
        Action::HealthFull => "Health full".into(),
        Action::Cooldown(seconds) => format!("Returns in {seconds} s"),
        Action::ReclaimDelay(ticks) => {
            format!("Available in {:.1} s", f32::from(ticks.div_ceil(6)) / 10.)
        }
    };
    Some(NearbyPickup {
        at,
        name: format!("{source}{name}"),
        instruction,
        actionable,
        pending_reclaim,
    })
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Collection {
    pub weapon: Option<(Weapon, u8, bool)>,
    pub health: i16,
    pub respawn: bool,
    pub remounted: bool,
}
impl Collection {
    fn text(self) -> String {
        let mut detail = match self.weapon {
            Some((w, 1, true)) => format!("{}  ·  1 round", w.name()),
            Some((w, count, true)) => format!("{}  ·  {count} rounds", w.name()),
            Some((w, count, false)) => format!("{}  +{count} ammo", w.name()),
            None => String::new(),
        };
        if self.health > 0 {
            if !detail.is_empty() {
                detail.push_str("   /   ");
            }
            detail.push_str(&format!("Seed pouch  +{} HP", self.health));
        }
        if self.remounted {
            if detail.is_empty() {
                return "Back in the saddle".into();
            }
            return format!("Back in the saddle   /   {detail}");
        }
        detail
    }
}
#[derive(Clone, Copy)]
pub struct Inventory {
    id: u64,
    tick: u32,
    spawn: u32,
    hp: i16,
    on_foot: bool,
    remount_heals: bool,
    slots: [Slot; 2],
}
impl From<&Snapshot> for Inventory {
    fn from(s: &Snapshot) -> Self {
        Self {
            id: s.id,
            tick: s.tick,
            spawn: s.own.spawn_tick,
            hp: s.own.hp,
            on_foot: s.own.kit.foot_ticks > 0,
            remount_heals: s.version >= 19,
            slots: s.own.kit.slots,
        }
    }
}
#[derive(Default)]
pub struct Track {
    previous: Option<Inventory>,
    notice: Option<(u32, Collection)>,
}
impl Track {
    pub fn observe(&mut self, now: Option<Inventory>) -> Collection {
        let Some(now) = now else {
            *self = Self::default();
            return Collection::default();
        };
        let Some(old) = self.previous.replace(now) else {
            return Collection::default();
        };
        if old.id != now.id || now.tick < old.tick {
            self.notice = None;
            return Collection::default();
        }
        if now.tick == old.tick {
            return Collection::default();
        }
        if now.spawn != old.spawn || now.hp == 0 || old.hp == 0 {
            self.notice = None;
            return Collection {
                respawn: now.spawn > old.spawn && now.hp > 0,
                ..Default::default()
            };
        }
        let remounted = old.on_foot && !now.on_foot;
        let mut gained = Collection {
            health: if remounted && now.remount_heals {
                0
            } else {
                (now.hp - old.hp).max(0)
            },
            remounted,
            ..Default::default()
        };
        for (before, after) in old.slots.into_iter().zip(now.slots) {
            if after.ammo == 0 {
                continue;
            }
            if before.weapon != after.weapon {
                gained.weapon = Some((after.weapon, after.ammo, true));
                break;
            }
            if after.ammo > before.ammo {
                gained.weapon = Some((after.weapon, after.ammo - before.ammo, false));
            }
        }
        if gained.remounted || gained.health > 0 || gained.weapon.is_some() {
            self.notice = Some((now.tick, gained));
        }
        gained
    }
    pub fn label(&self) -> Option<String> {
        let (tick, gain) = self.notice?;
        (self.previous?.tick.saturating_sub(tick) < 85).then(|| gain.text())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{ArenaId, ObjectKind, ObjectView, pack};

    #[test]
    fn a_protected_drop_yields_to_a_usable_pickup_and_reappears_when_ready() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.arena.map = ArenaId::Coop;
        frame.own.pos = Vec3::new(-14.6, 0., -22.);
        frame.own.kit.slots = [Slot::default(); 2];
        let pending = ObjectView {
            velocity: [0; 3],
            life_left: 255,
            id: 1,
            kind: ObjectKind::SeedDrop,
            livery: 0,
            xyz: pack(Vec3::new(-12.6, 0., -22.)),
            yaw: 23,
        };
        frame.arena.objects = vec![pending];
        let blocked = nearby_prompt(&frame, Some("F")).unwrap();
        assert_eq!(blocked.instruction, "Available in 0.4 s");
        assert!(!blocked.actionable);
        assert!(blocked.pending_reclaim);
        frame.arena.objects.push(ObjectView {
            id: 2,
            kind: ObjectKind::EggDrop,
            xyz: pack(Vec3::new(-10.2, 0., -22.)),
            yaw: 0,
            ..pending
        });
        let other = nearby_prompt(&frame, Some("F")).unwrap();
        assert_eq!(other.name, "Dropped Egg Launcher");
        assert!(other.actionable);
        frame.arena.objects[0].yaw = 0;
        let ready = nearby_prompt(&frame, Some("F")).unwrap();
        assert_eq!(ready.name, "Dropped Seed Shotgun");
        assert_eq!(ready.instruction, "Move over to equip");
        assert!(ready.actionable);
    }

    #[test]
    fn a_visible_drop_takes_priority_over_a_cooling_pad_and_names_the_swap() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.arena.map = ArenaId::Coop;
        frame.arena.objects.clear();
        frame.own.pos = frame.arena.map.pads()[0].1;
        frame.arena.timers[0] = 120;
        frame.own.kit.foot_ticks = 50;
        frame.own.kit.slots = [Slot::default(); 2];
        let cooling = nearby_prompt(&frame, Some("K")).unwrap();
        assert_eq!(cooling.name, "Egg Launcher");
        assert_eq!(cooling.instruction, "Returns in 2 s");
        assert!(!cooling.actionable);
        frame.arena.objects.push(ObjectView {
            velocity: [0; 3],
            life_left: 255,
            id: 1,
            kind: ObjectKind::SeedDrop,
            livery: 0,
            xyz: pack(frame.own.pos + Vec3::X * 2.),
            yaw: 0,
        });
        let dropped = nearby_prompt(&frame, Some("K")).unwrap();
        assert_eq!(dropped.name, "Dropped Seed Shotgun");
        assert_eq!(dropped.instruction, "Move over to equip");
        assert_eq!(dropped.at, unpack(frame.arena.objects[0].xyz));
        assert!(dropped.actionable);
        frame.own.kit.slots = [
            Slot {
                weapon: Weapon::Egg,
                ammo: 5,
            },
            Slot {
                weapon: Weapon::Zap,
                ammo: 2,
            },
        ];
        frame.own.kit.selected = 2;
        assert_eq!(
            nearby_prompt(&frame, Some("K")).unwrap().instruction,
            "Hold K to swap Zap Cannon"
        );
        assert_eq!(
            nearby_prompt(&frame, None).unwrap().instruction,
            "Bind Use in Controls to swap"
        );
        frame.own.kit.slots[1].weapon = Weapon::Seed;
        assert_eq!(
            nearby_prompt(&frame, Some("K")).unwrap().instruction,
            "Move over to refill"
        );
    }

    #[test]
    fn a_drop_behind_a_pylon_does_not_suggest_walking_through_it() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.arena.map = ArenaId::Coop;
        frame.own.pos = Vec3::new(-14.6, 0., -18.);
        frame.arena.objects = vec![ObjectView {
            velocity: [0; 3],
            life_left: 255,
            id: 1,
            kind: ObjectKind::ZapDrop,
            livery: 0,
            xyz: pack(Vec3::new(-9.8, 0., -18.)),
            yaw: 0,
        }];
        assert!(nearby_prompt(&frame, Some("F")).is_none());
        frame.own.pos.z = -22.;
        frame.arena.objects[0].xyz = pack(Vec3::new(-9.8, 0., -22.));
        assert!(
            nearby_prompt(&frame, Some("F"))
                .is_some_and(|prompt| prompt.name == "Dropped Zap Cannon")
        );
    }

    #[test]
    fn swapped_weapon_and_clamped_heal_are_reported_once_across_packets() {
        let mut frame = peck_session::Game::new(
            peck_session::Rules {
                bots: 2,
                ..Default::default()
            },
            19,
        )
        .snapshot(1001)
        .unwrap();
        let mut track = Track::default();
        frame.tick = 60;
        frame.own.hp = 92;
        frame.own.kit.slots[0] = Slot {
            weapon: Weapon::Egg,
            ammo: 6,
        };
        track.observe(Some((&frame).into()));
        frame.tick += 4;
        frame.own.hp = 100;
        frame.own.kit.slots[0] = Slot {
            weapon: Weapon::Zap,
            ammo: 1,
        };
        let event = track.observe(Some((&frame).into()));
        assert_eq!(event.weapon, Some((Weapon::Zap, 1, true)));
        assert_eq!(event.health, 8);
        assert_eq!(
            track.label().unwrap(),
            "Zap Cannon  ·  1 round   /   Seed pouch  +8 HP"
        );
        assert_eq!(track.observe(Some((&frame).into())), Collection::default());
        frame.tick += 1;
        frame.own.hp = 0;
        track.observe(Some((&frame).into()));
        assert!(track.label().is_none());
        frame.tick += 120;
        frame.own.hp = 100;
        frame.own.spawn_tick = frame.tick;
        assert!(track.observe(Some((&frame).into())).respawn);
        assert!(track.label().is_none());
        assert!(!track.observe(Some((&frame).into())).respawn);
    }
    #[test]
    fn mounting_restores_health_without_reporting_a_seed_pouch() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.own.kit.foot_ticks = 45;
        frame.own.hp = 1;
        let mut track = Track::default();
        track.observe(Some((&frame).into()));
        frame.tick += 1;
        frame.own.hp = 100;
        frame.own.kit.foot_ticks = 0;
        let event = track.observe(Some((&frame).into()));
        assert!(event.remounted);
        assert_eq!(event.health, 0);
        assert_eq!(track.label().as_deref(), Some("Back in the saddle"));
        assert_eq!(track.observe(Some((&frame).into())), Collection::default());
    }
}
