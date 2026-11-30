//! Shared loadout, pickup locations and compact descriptions of arena objects.
use crate::*;
use serde::{Deserialize, Serialize};

pub const SIGNS: [Vec3; 6] = [
    Vec3::new(-17., 1.9, -29.),
    Vec3::new(17., 1.9, 29.),
    Vec3::new(-18., 1.9, 16.),
    Vec3::new(18., 1.9, -16.),
    Vec3::new(9., 1.9, -39.),
    Vec3::new(-9., 1.9, 39.),
];
pub const USE: u8 = 32;
pub const MELEE: u8 = 64;
pub const CYCLE: u8 = 128;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Weapon {
    #[default]
    Laser,
    Egg,
    Seed,
    Zap,
    Peck,
    Sling,
}
impl Weapon {
    pub fn name(self) -> &'static str {
        match self {
            Self::Laser => "Laser eyes",
            Self::Egg => "Egg Launcher",
            Self::Seed => "Seed Shotgun",
            Self::Zap => "Zap Cannon",
            Self::Peck => "Peck",
            Self::Sling => "Slingshot",
        }
    }
    pub fn ammo(self) -> u8 {
        match self {
            Self::Egg => 6,
            Self::Seed => 8,
            Self::Zap => 3,
            _ => 0,
        }
    }
    pub fn refire_ticks(self) -> u8 {
        match self {
            Self::Laser => 24,
            Self::Egg => 48,
            Self::Seed => 54,
            Self::Zap => 90,
            Self::Peck => 42,
            Self::Sling => 27,
        }
    }
    pub fn charge_ticks(power: f32) -> u8 {
        (60. - 24. * power.clamp(0., 1.)).round() as u8
    }
    pub fn projectile_speed(self) -> Option<f32> {
        match self {
            Self::Egg => Some(36.),
            Self::Seed => Some(70.),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            Self::Egg => "EGG",
            Self::Seed => "SEED",
            Self::Zap => "ZAP",
            Self::Peck => "PECK",
            Self::Sling => "SLING",
            Self::Laser => "LASER",
        }
    }
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Slot {
    pub weapon: Weapon,
    pub ammo: u8,
}
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Loadout {
    pub slots: [Slot; 2],
    pub selected: u8,
    pub charge: u8,
    pub last_weapon: Weapon,
    pub foot_ticks: u16,
    pub mounting: u8,
    pub last_laser: u32,
}
impl Loadout {
    pub fn handheld(self) -> Weapon {
        if self.selected > 0 {
            self.slots[(self.selected - 1) as usize].weapon
        } else if self.foot_ticks > 0 {
            Weapon::Sling
        } else {
            Weapon::Laser
        }
    }
    pub fn collect(&mut self, pickup: Slot, swap: bool) -> Option<Slot> {
        if let Some(index) = self.slots.iter().position(|s| s.weapon == pickup.weapon) {
            let slot = &mut self.slots[index];
            if slot.ammo >= pickup.weapon.ammo() {
                return None;
            }
            slot.ammo = (slot.ammo + pickup.ammo).min(pickup.weapon.ammo());
            return Some(Slot::default());
        }
        let index = self
            .slots
            .iter()
            .position(|s| s.weapon == Weapon::Laser)
            .or_else(|| swap.then_some(self.selected.saturating_sub(1) as usize))?;
        let old = std::mem::replace(&mut self.slots[index], pickup);
        self.selected = index as u8 + 1;
        self.charge = 0;
        Some(old)
    }
    pub fn choose(&mut self, slot: u8, cycle: bool) {
        let next = if cycle {
            (1..=3)
                .map(|i| (self.selected + i) % 3)
                .find(|s| *s == 0 || self.slots[(*s - 1) as usize].ammo > 0)
        } else {
            slot.checked_sub(1)
                .filter(|s| *s < 3 && (*s == 0 || self.slots[(*s - 1) as usize].ammo > 0))
        };
        if let Some(s) = next
            && self.selected != s
        {
            self.selected = s;
            self.charge = 0;
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Item {
    Egg,
    Seed,
    Zap,
    Health,
}
impl Item {
    pub fn weapon(self) -> Option<Weapon> {
        match self {
            Self::Egg => Some(Weapon::Egg),
            Self::Seed => Some(Weapon::Seed),
            Self::Zap => Some(Weapon::Zap),
            Self::Health => None,
        }
    }
    pub fn cooldown(self) -> u32 {
        match self {
            Self::Health => 15 * HZ,
            Self::Zap => 45 * HZ,
            _ => 20 * HZ,
        }
    }
}
pub const PADS: [(Item, Vec3); 9] = [
    (Item::Egg, Vec3::new(-3., 0., -23.)),
    (Item::Egg, Vec3::new(38., 0., 47.)),
    (Item::Seed, Vec3::new(-7., 0., -18.)),
    (Item::Seed, Vec3::new(13., 0., 59.)),
    (Item::Zap, Vec3::new(30.5, 10.06, 0.)),
    (Item::Health, Vec3::new(-38., 0., -51.)),
    (Item::Health, Vec3::new(1., 0., 88.)),
    (Item::Health, Vec3::new(-45., 0., 39.)),
    (Item::Health, Vec3::new(0., 0., -87.)),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum ObjectKind {
    Egg,
    Seed,
    Zap,
    Explosion,
    Bird,
    ReturningBird,
    EggDrop,
    SeedDrop,
    ZapDrop,
    Scorch,
}
pub const BLAST_TICKS: u32 = 25;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ObjectView {
    pub velocity: [i8; 3],
    pub life_left: u8,
    pub id: u32,
    pub kind: ObjectKind,
    pub livery: u64,
    pub xyz: [i16; 3],
    pub yaw: i16,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct ArenaView {
    pub map: ArenaId,
    pub sign_damage: [u8; 6],
    pub timers: [u16; 9],
    pub objects: Vec<ObjectView>,
}

#[derive(Clone, Serialize, Deserialize)]
pub(crate) struct MovingObject {
    pub id: u32,
    pub kind: ObjectKind,
    pub livery: u64,
    pub owner: u64,
    pub pos: Vec3,
    pub vel: Vec3,
    pub launch: Vec3,
    pub expires: u32,
    pub ammo: u8,
    pub yaw: i16,
}
impl MovingObject {
    pub(crate) fn view(&self, tick: u32) -> ObjectView {
        ObjectView {
            velocity: self.vel.to_array().map(|v| v.round() as i8),
            life_left: self.expires.saturating_sub(tick).min(255) as u8,
            id: self.id,
            kind: self.kind,
            livery: self.livery,
            xyz: self.pos.to_array().map(|v| (v * 128.) as i16),
            yaw: self.yaw,
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
pub(crate) struct Field {
    pub sign_damage: [u8; 6],
    pub pads: [u32; 9],
    pub objects: Vec<MovingObject>,
    pub serial: u32,
}
impl Field {
    pub fn add(&mut self, mut object: MovingObject) {
        self.serial = self.serial.wrapping_add(1);
        object.id = self.serial;
        self.objects.push(object);
    }
    pub fn view(&self, map: ArenaId, tick: u32, eye: Vec3) -> ArenaView {
        let mut candidates: Vec<_> = self
            .objects
            .iter()
            .filter(|o| o.kind != ObjectKind::Seed)
            .collect();
        candidates.sort_by(|a, b| {
            let priority = |o: &MovingObject| match o.kind {
                ObjectKind::Egg | ObjectKind::Explosion => 0,
                ObjectKind::Bird | ObjectKind::ReturningBird => 1,
                ObjectKind::Scorch => 3,
                _ => 2,
            };
            priority(a).cmp(&priority(b)).then_with(|| {
                a.pos
                    .distance_squared(eye)
                    .total_cmp(&b.pos.distance_squared(eye))
            })
        });
        ArenaView {
            map,
            sign_damage: self.sign_damage,
            timers: self.pads.map(|t| t.saturating_sub(tick).min(65535) as u16),
            objects: candidates
                .into_iter()
                .take(18)
                .map(|o| o.view(tick))
                .collect(),
        }
    }
}
