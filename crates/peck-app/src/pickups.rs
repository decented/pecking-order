//! Pickup feedback follows the authoritative weapon and gadget inventories.
use glam::Vec3;
use peck_session::{
    Balance, CRATE_WEAPONS_VERSION, Gadget, INVENTORY_VERSION, Item, SPEED_KILLS_VERSION, Slot,
    Snapshot, Weapon, unpack,
};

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

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Pad,
    Drop,
    Crate,
}

pub fn nearby_prompt(frame: &Snapshot, use_key: Option<&str>) -> Option<NearbyPickup> {
    let kit = frame.own.kit;
    let balance = Balance::at(frame.version);
    let pads = frame
        .arena
        .map
        .pads()
        .iter()
        .zip(frame.arena.timers)
        .filter(|((item, _), _)| pad_collectible(frame, *item))
        .map(|(&(item, at), timer)| (at, item.weapon(), timer, Source::Pad));
    let drops = frame.arena.objects.iter().filter_map(|object| {
        Some((
            unpack(object.xyz),
            Some(object.kind.dropped_weapon()?),
            object.reclaim_delay(frame.version),
            Source::Drop,
        ))
    });
    let can_collect_crates = kit.foot_ticks == 0 && weapon_crate_rules(frame);
    let crates = frame.arena.objects.iter().filter_map(|object| {
        if !can_collect_crates || object.velocity[1] < 0 {
            return None;
        }
        Some((
            unpack(object.xyz),
            Some(object.crate_weapon()?),
            0,
            Source::Crate,
        ))
    });

    let best = pads
        .chain(drops)
        .chain(crates)
        .filter_map(|(at, weapon, timer, source)| {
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
            let action = if timer > 0 && source == Source::Pad {
                Action::Cooldown(timer.div_ceil(60))
            } else if let Some(weapon) = weapon {
                if let Some(slot) = kit.slots.iter().find(|slot| slot.weapon == weapon) {
                    if slot.ammo >= balance.ammo(weapon) {
                        Action::AmmoFull
                    } else {
                        Action::Refill
                    }
                } else {
                    let mut next = kit;
                    let pickup = Slot {
                        weapon,
                        ammo: balance.ammo(weapon),
                    };
                    if next.collect_at(pickup, false, balance).is_some() {
                        Action::Equip
                    } else {
                        Action::Swap(kit.slots[usize::from(kit.selected.saturating_sub(1))].weapon)
                    }
                }
            } else if frame.own.hp >= 100 {
                Action::HealthFull
            } else {
                Action::Heal((100 - frame.own.hp).min(25))
            };
            let action = if source == Source::Drop && timer > 0 && action.actionable() {
                Action::ReclaimDelay(timer)
            } else {
                action
            };
            Some((distance, weapon, source, action, at))
        })
        .min_by(|a, b| {
            b.3.actionable()
                .cmp(&a.3.actionable())
                .then_with(|| a.0.total_cmp(&b.0))
        });

    let (_, weapon, source, action, at) = best?;
    // From v68 a crate keeps quiet about what is inside until it is taken.
    let mystery = source == Source::Crate && frame.version >= peck_session::WEAPONS_VERSION;
    let name = weapon.map_or("Seed pouch", Weapon::name);
    let actionable = action.actionable() || (mystery && !matches!(action, Action::Swap(_)));
    let pending_reclaim = matches!(action, Action::ReclaimDelay(_));
    let instruction = match action {
        Action::Equip | Action::Refill | Action::AmmoFull if mystery => "Move over to open".into(),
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
        name: match source {
            Source::Pad => name.into(),
            Source::Drop => format!("Dropped {name}"),
            Source::Crate if mystery => "Mystery crate".into(),
            Source::Crate => format!("{name} crate"),
        },
        instruction,
        actionable,
        pending_reclaim,
    })
}

pub(crate) fn weapon_crate_rules(frame: &Snapshot) -> bool {
    frame.version >= CRATE_WEAPONS_VERSION && frame.breakaway.is_some() && !frame.practice
}

/// Whether the static pad should appear in the arena and on the map.
pub(crate) fn pad_visible(frame: &Snapshot, item: Item) -> bool {
    item == Item::Health || !weapon_crate_rules(frame)
}

/// Whether the rules let this pad hand out its item.
pub(crate) fn pad_collectible(frame: &Snapshot, item: Item) -> bool {
    pad_visible(frame, item)
        && (frame.breakaway.is_none()
            || frame.version >= INVENTORY_VERSION
            || item == Item::Health
            || (frame.version >= SPEED_KILLS_VERSION && item == Item::Egg))
}

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Collection {
    pub weapon: Option<(Weapon, u8, bool)>,
    gadget: Option<(Gadget, u8)>,
    pub health: i16,
    pub respawn: bool,
    pub remounted: bool,
}
impl Collection {
    fn text(self) -> String {
        let mut detail = match self.weapon {
            // From v68 a Zap Cannon's count is contact, and from v71 wear:
            // neither is rounds.
            Some((Weapon::Zap, count, true)) if count > 4 => Weapon::Zap.name().into(),
            Some((Weapon::Zap, count, false)) if count > 4 => "Zap Cannon  renewed".into(),
            Some((w, 1, true)) => format!("{}  ·  1 round", w.name()),
            Some((w, count, true)) => format!("{}  ·  {count} rounds", w.name()),
            Some((w, count, false)) => format!("{}  +{count} ammo", w.name()),
            None => String::new(),
        };
        if let Some((gadget, uses)) = self.gadget {
            if !detail.is_empty() {
                detail.push_str("   /   ");
            }
            detail.push_str(&format!("{}  ·  Gadget ×{uses}", gadget.name()));
        }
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
    slots: [Slot; 3],
    gadget: Option<(Gadget, u8)>,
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
            gadget: s
                .breakaway
                .filter(|_| s.version >= INVENTORY_VERSION)
                .map(|view| (view.gadget(), view.uses)),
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
        let gadget = now.gadget.filter(|&(gadget, uses)| {
            gadget != Gadget::None
                && uses > 0
                && old
                    .gadget
                    .is_none_or(|(previous, remaining)| gadget != previous || uses > remaining)
        });
        let mut gained = Collection {
            health: if remounted && now.remount_heals {
                0
            } else {
                (now.hp - old.hp).max(0)
            },
            remounted,
            gadget,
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
        if gained.remounted
            || gained.health > 0
            || gained.weapon.is_some()
            || gained.gadget.is_some()
        {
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
        frame.own.kit.slots = [Slot::default(); 3];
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
        assert_eq!(ready.name, "Dropped Bag of Seed");
        assert_eq!(ready.instruction, "Move over to equip");
        assert!(ready.actionable);
    }

    #[test]
    fn a_visible_drop_takes_priority_over_a_cooling_pad_and_names_a_legacy_swap() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.version = INVENTORY_VERSION - 1;
        frame.arena.map = ArenaId::Coop;
        frame.arena.objects.clear();
        frame.own.pos = frame.arena.map.pads()[0].1;
        frame.arena.timers[0] = 120;
        frame.own.kit.foot_ticks = 50;
        frame.own.kit.slots = [Slot::default(); 3];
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
        assert_eq!(dropped.name, "Dropped Bag of Seed");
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
            Slot::default(),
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
        frame.version = INVENTORY_VERSION;
        assert_eq!(
            nearby_prompt(&frame, None).unwrap().instruction,
            "Move over to equip"
        );
        frame.own.kit.slots[2] = Slot {
            weapon: Weapon::Seed,
            ammo: 1,
        };
        assert_eq!(
            nearby_prompt(&frame, Some("K")).unwrap().instruction,
            "Move over to refill"
        );
        frame.own.kit.slots[2].ammo = Balance::at(frame.version).ammo(Weapon::Seed);
        frame.own.pos = unpack(frame.arena.objects[0].xyz);
        assert_eq!(
            nearby_prompt(&frame, Some("K")).unwrap().instruction,
            "Ammo full"
        );
    }

    #[test]
    fn standard_weapon_pads_all_work_in_rules_63() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.breakaway = Some(peck_session::BreakawayView::default());
        frame.arena.map = ArenaId::Coop;
        frame.arena.objects.clear();
        frame.arena.timers.fill(0);
        frame.own.kit.slots = [Slot::default(); 3];
        for weapon in [Weapon::Egg, Weapon::Seed, Weapon::Zap] {
            frame.own.pos = frame
                .arena
                .map
                .pads()
                .iter()
                .find(|(item, _)| item.weapon() == Some(weapon))
                .unwrap()
                .1;
            frame.version = INVENTORY_VERSION;
            let pickup = nearby_prompt(&frame, Some("F")).unwrap();
            assert_eq!(pickup.name, weapon.name());
            assert_eq!(pickup.instruction, "Move over to equip");

            frame.version -= 1;
            assert_eq!(
                nearby_prompt(&frame, Some("F")).map(|pickup| pickup.name),
                (weapon == Weapon::Egg).then(|| weapon.name().to_owned())
            );
        }
    }

    #[test]
    fn crate_rules_hide_static_weapons_and_keep_health_pickups() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.version = CRATE_WEAPONS_VERSION;
        frame.practice = false;
        frame.breakaway = Some(peck_session::BreakawayView::default());
        frame.arena.map = ArenaId::Coop;
        frame.arena.objects.clear();
        frame.arena.timers.fill(0);
        frame.own.kit.slots = [Slot::default(); 3];
        frame.own.kit.foot_ticks = 0;
        frame.own.hp = 80;
        for &(item, at) in frame.arena.map.pads() {
            frame.own.pos = at;
            let is_health = item == Item::Health;
            assert_eq!(pad_visible(&frame, item), is_health);
            assert_eq!(pad_collectible(&frame, item), is_health);
            assert_eq!(
                nearby_prompt(&frame, Some("F")).map(|prompt| prompt.instruction),
                is_health.then(|| "Move over for +20 HP".to_owned()),
            );
        }

        let (item, at) = frame.arena.map.pads()[0];
        frame.own.pos = at;
        frame.breakaway = None;
        assert!(pad_visible(&frame, item));
        assert_eq!(
            nearby_prompt(&frame, Some("F")).unwrap().name,
            "Egg Launcher"
        );

        frame.practice = true;
        frame.breakaway = Some(peck_session::BreakawayView::default());
        assert!(pad_visible(&frame, item));
        assert!(pad_collectible(&frame, item));
    }

    #[test]
    fn only_a_landed_weapon_crate_prompts_a_mounted_rider() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.version = CRATE_WEAPONS_VERSION;
        frame.breakaway = Some(peck_session::BreakawayView::default());
        frame.arena.map = ArenaId::Coop;
        frame.own.pos = frame.arena.map.pads()[0].1;
        frame.own.kit.foot_ticks = 0;
        frame.own.kit.slots = [Slot::default(); 3];
        frame.arena.objects = vec![ObjectView {
            velocity: [0, -1, 0],
            life_left: 255,
            id: 1,
            kind: ObjectKind::Crate,
            livery: 0,
            xyz: pack(frame.own.pos),
            yaw: 5, // The wire code for an Egg Launcher crate.
        }];
        assert_eq!(frame.arena.objects[0].crate_weapon(), Some(Weapon::Egg));
        assert!(nearby_prompt(&frame, Some("F")).is_none());

        frame.arena.objects[0].velocity[1] = 0;
        let pickup = nearby_prompt(&frame, Some("F")).unwrap();
        assert_eq!(pickup.name, "Egg Launcher crate");
        assert_eq!(pickup.instruction, "Move over to equip");
        assert!(pickup.actionable);

        frame.own.kit.foot_ticks = 1;
        assert!(nearby_prompt(&frame, Some("F")).is_none());
        frame.own.kit.foot_ticks = 0;
        frame.arena.objects[0].yaw = i16::from(Gadget::Lasso.code());
        assert!(nearby_prompt(&frame, Some("F")).is_none());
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

    #[test]
    fn third_slot_pickups_and_gadget_swaps_are_reported_independently() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.version = INVENTORY_VERSION;
        frame.own.kit.slots = [Slot::default(); 3];
        frame.breakaway = Some(peck_session::BreakawayView {
            gadget: Gadget::Lasso.code(),
            uses: 2,
            ..Default::default()
        });
        let mut track = Track::default();
        track.observe(Some((&frame).into()));

        frame.tick += 1;
        frame.own.kit.slots[2] = Slot {
            weapon: Weapon::Zap,
            ammo: 3,
        };
        let held = frame.breakaway.as_mut().unwrap();
        held.gadget = Gadget::Hook.code();
        held.uses = Gadget::Hook.uses();
        let event = track.observe(Some((&frame).into()));
        assert_eq!(event.weapon, Some((Weapon::Zap, 3, true)));
        assert_eq!(event.gadget, Some((Gadget::Hook, 4)));
        assert_eq!(
            track.label().as_deref(),
            Some("Zap Cannon  ·  3 rounds   /   Grappling Hook  ·  Gadget ×4")
        );
        assert_eq!(track.observe(Some((&frame).into())), Collection::default());

        frame.tick += 1;
        frame.breakaway.as_mut().unwrap().uses -= 1;
        frame.own.kit.slots[2].ammo += 1;
        let event = track.observe(Some((&frame).into()));
        assert_eq!(event.weapon, Some((Weapon::Zap, 1, false)));
        assert_eq!(event.gadget, None);
    }
}
