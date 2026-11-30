//! Pickup feedback follows changes to the authoritative inventory, including dropped weapons.
use peck_session::{Slot, Snapshot, Weapon};

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Collection {
    pub weapon: Option<(Weapon, u8, bool)>,
    pub health: i16,
    pub respawn: bool,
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
        detail
    }
}
#[derive(Clone, Copy)]
pub struct Inventory {
    id: u64,
    tick: u32,
    spawn: u32,
    hp: i16,
    slots: [Slot; 2],
}
impl From<&Snapshot> for Inventory {
    fn from(s: &Snapshot) -> Self {
        Self {
            id: s.id,
            tick: s.tick,
            spawn: s.own.spawn_tick,
            hp: s.own.hp,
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
        let mut gained = Collection {
            health: (now.hp - old.hp).max(0),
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
        if gained.health > 0 || gained.weapon.is_some() {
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
}
