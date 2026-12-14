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
    /// Breakaway gadgets (v52), named in the feed when they score.
    Lasso,
    Hook,
    HotEgg,
    Rod,
    /// A moving obstacle of the arena (v68): nobody's weapon.
    Hazard,
}
impl Weapon {
    /// The weapons counted in the match's shot and kill tallies.
    pub const TALLIED: usize = 6;
    pub fn name(self) -> &'static str {
        match self {
            Self::Laser => "Laser eyes",
            Self::Egg => "Egg Launcher",
            Self::Seed => "Seed Shotgun",
            Self::Zap => "Zap Cannon",
            Self::Peck => "Peck",
            Self::Sling => "Slingshot",
            Self::Lasso => "Lasso Worm",
            Self::Hook => "Grappling Hook",
            Self::HotEgg => "Hot Potato Egg",
            Self::Rod => "Lightning Rod",
            Self::Hazard => "Obstacle",
        }
    }
    /// Whether firing spends a round from the selected slot.
    pub fn uses_ammo(self) -> bool {
        matches!(self, Self::Egg | Self::Seed | Self::Zap)
    }
    pub fn refire_ticks(self) -> u8 {
        match self {
            Self::Laser => 24,
            Self::Egg => 48,
            Self::Seed => 54,
            Self::Zap => 90,
            Self::Peck => 42,
            Self::Sling => 27,
            Self::Lasso | Self::Hook | Self::HotEgg | Self::Rod | Self::Hazard => 30,
        }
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
            Self::Lasso => "LASSO",
            Self::Hook => "HOOK",
            Self::HotEgg => "HOT EGG",
            Self::Rod => "EMP",
            Self::Hazard => "OBSTACLE",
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
    #[serde(with = "inventory_wire")]
    pub slots: [Slot; 3],
    pub selected: u8,
    pub charge: u8,
    pub last_weapon: Weapon,
    pub foot_ticks: u16,
    /// Remaining buffered jump ticks from v24. Before v19 this counted held mount ticks.
    pub mounting: u8,
    pub last_laser: u32,
}
// Fixed-width bincode stores the first weapon discriminant in four little-endian
// bytes. Use its spare bytes for the third pickup, so an empty third slot gives
// exactly the historical checkpoint bytes and snapshots keep their size.
mod inventory_wire {
    use super::*;
    use serde::{Deserializer, Serializer, de::Error};

    pub(super) fn serialize<S: Serializer>(slots: &[Slot; 3], s: S) -> Result<S::Ok, S::Error> {
        let [a, b, c] = *slots;
        ([a.weapon as u8, c.weapon as u8, c.ammo, 0u8], a.ammo, b).serialize(s)
    }

    pub(super) fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<[Slot; 3], D::Error> {
        let ([first, third, ammo, reserved], count, b) = <([u8; 4], u8, Slot)>::deserialize(d)?;
        if reserved != 0 {
            return Err(D::Error::custom("reserved inventory byte"));
        }
        let weapon = |code: u8| {
            crate::decode::<Weapon>(&u32::from(code).to_le_bytes(), 4)
                .ok_or_else(|| D::Error::custom("unknown pickup"))
        };
        Ok([
            Slot {
                weapon: weapon(first)?,
                ammo: count,
            },
            b,
            Slot {
                weapon: weapon(third)?,
                ammo,
            },
        ])
    }
}

impl Loadout {
    /// The selection past the carried slots: the slingshot, from rules v68.
    pub const SLING_SLOT: u8 = 4;

    /// The weapon that would fire: [`Self::handheld`], or the slingshot where
    /// a mounted rider is too slow (`cold`) for the laser.
    pub fn in_hand(self, cold: bool) -> Weapon {
        match self.handheld() {
            Weapon::Laser if cold => Weapon::Sling,
            weapon => weapon,
        }
    }

    /// The jockey has a brief recovery window after ejection or respawning on foot.
    pub fn recovering_on_foot(self) -> bool {
        (1..=18).contains(&self.foot_ticks)
    }

    pub fn handheld(self) -> Weapon {
        if self.selected == Self::SLING_SLOT {
            Weapon::Sling
        } else if self.selected > 0 {
            self.slots[(self.selected - 1) as usize].weapon
        } else if self.foot_ticks > 0 {
            Weapon::Sling
        } else {
            Weapon::Laser
        }
    }
    /// Collect under the current rules.
    #[cfg(test)]
    pub(crate) fn collect(&mut self, pickup: Slot, swap: bool) -> Option<Slot> {
        self.collect_at(pickup, swap, Balance::current())
    }
    /// Collect `pickup`, topping up a matching slot to its capacity under `rules`.
    pub fn collect_at(&mut self, pickup: Slot, swap: bool, rules: Balance) -> Option<Slot> {
        if let Some(index) = self.slots.iter().position(|s| s.weapon == pickup.weapon) {
            let slot = &mut self.slots[index];
            let capacity = rules.ammo(pickup.weapon);
            if slot.ammo >= capacity {
                return None;
            }
            slot.ammo = (slot.ammo + pickup.ammo).min(capacity);
            return Some(Slot::default());
        }
        let index = self.slots[..rules.pickup_slots()]
            .iter()
            .position(|s| s.weapon == Weapon::Laser)
            .or_else(|| {
                let held = self.selected.saturating_sub(1) as usize;
                (swap && held < rules.pickup_slots()).then_some(held)
            })?;
        let old = std::mem::replace(&mut self.slots[index], pickup);
        self.selected = index as u8 + 1;
        self.charge = 0;
        Some(old)
    }
    /// Change selection: `cycle` steps round, else `slot` is one-based.
    /// `sling` adds the slingshot after the carried slots.
    pub fn choose(&mut self, slot: u8, cycle: bool, sling: bool) {
        let count = self.slots.len() as u8 + 1 + u8::from(sling);
        let usable = |s: u8| {
            s == 0
                || (sling && s == Self::SLING_SLOT)
                || self.slots.get(s as usize - 1).is_some_and(|x| x.ammo > 0)
        };
        let next = if cycle {
            (1..=count)
                .map(|i| (self.selected + i) % count)
                .find(|s| usable(*s))
        } else {
            slot.checked_sub(1).filter(|s| *s < count && usable(*s))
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
}
/// Every rule number that differs between rules versions. The simulation and
/// the client both read them here, with the version being played or replayed,
/// so a replay of an older match explains and draws that match's rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Balance {
    schema: u8,
}
impl Balance {
    /// The rules of version `schema`.
    pub const fn at(schema: u8) -> Self {
        Self { schema }
    }
    /// The rules this build plays live.
    pub const fn current() -> Self {
        Self::at(crate::VERSION)
    }
    /// Whether the Zap Cannon arcs while held (v68) rather than charging.
    pub fn zap_arcs(self) -> bool {
        self.schema >= crate::matchplay::WEAPONS_VERSION
    }
    pub(crate) fn pickup_slots(self) -> usize {
        if self.schema >= INVENTORY_VERSION {
            3
        } else {
            2
        }
    }
    /// The v39 saddle respawn and weapon balance.
    fn v39(self) -> bool {
        self.schema >= crate::SADDLE_RESPAWN_VERSION
    }
    /// Ammo in a pickup, and the most one slot holds. From v39 each pickup
    /// carries more, so pickups stay in hand for longer.
    pub fn ammo(self, weapon: Weapon) -> u8 {
        let v39 = self.v39();
        match weapon {
            Weapon::Egg if v39 => 10,
            Weapon::Seed if v39 => 12,
            // From v68 the Zap's rounds are tenths of a second of contact.
            Weapon::Zap if self.schema >= crate::matchplay::WEAPONS_VERSION => 40,
            Weapon::Zap if v39 => 4,
            Weapon::Egg => 6,
            Weapon::Seed => 8,
            Weapon::Zap => 3,
            _ => 0,
        }
    }
    /// Zap Cannon charge time at laser `power`. From v39 a full charge takes
    /// 0.6 s at a walk and 0.37 s at full laser power.
    pub fn charge_ticks(self, power: f32) -> u8 {
        if self.v39() {
            (36. - 14. * power.clamp(0., 1.)).round() as u8
        } else {
            (60. - 24. * power.clamp(0., 1.)).round() as u8
        }
    }
    /// Pad respawn time. From v39 weapon pads return much sooner; health is
    /// unchanged.
    pub fn pad_cooldown(self, item: Item) -> u32 {
        if self.v39() {
            return match item {
                Item::Health => 15 * HZ,
                Item::Zap => 12 * HZ,
                Item::Egg | Item::Seed => 8 * HZ,
            };
        }
        match item {
            Item::Health => 15 * HZ,
            Item::Zap => 45 * HZ,
            _ => 20 * HZ,
        }
    }
    /// Egg splash reach in metres, measured to the nearest point of a rider's
    /// body, and the splash damage at the centre.
    pub fn egg_splash(self) -> (f32, f32) {
        if self.v39() { (4., 60.) } else { (2., 40.) }
    }
    /// How far from a body's middle (a metre above its feet) a blast can
    /// stand and still have reached that body: the splash reach plus the
    /// 1.5 m allowance for body height and quantised positions.
    pub fn egg_blast_reach(self) -> f32 {
        self.egg_splash().0 + 1.5
    }
    /// Whether a rider at `pos` collects from the pad at `pad`. From v39 a
    /// column over the pad, so a rider hopping across it still collects.
    pub fn on_pad(self, pos: Vec3, pad: Vec3) -> bool {
        if self.v39() {
            let dy = pos.y - pad.y;
            pos.with_y(0.).distance_squared(pad.with_y(0.)) <= 2.2 * 2.2
                && (-1.63..=3.5).contains(&dy)
        } else {
            pos.distance_squared(pad) <= 2.65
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
    /// A line of bunting (v49): at its centre, yawed along the rope.
    Bunting,
    /// Breakaway (v52): an airdropped crate. Its yaw is the gadget inside.
    Crate,
    /// Breakaway: the EMP siren at the centre of a crowd. Its life left is
    /// the ticks until the blast.
    EmpWarning,
    /// Breakaway: the EMP's ripple, at the centre of the blast.
    EmpBlast,
    /// Breakaway: a Lasso Worm at its catch. Its velocity points to the
    /// thrower, in metres.
    Lasso,
    /// Breakaway: a grappling hook at its anchor. Its velocity points to the
    /// rider swinging on it, in metres.
    Hook,
    /// Breakaway: the Hot Potato Egg over its holder's saddle. Its life left
    /// is the ticks until it hatches.
    HotEgg,
}
impl ObjectKind {
    pub fn is_bird(self) -> bool {
        matches!(self, Self::Bird | Self::ReturningBird)
    }

    pub fn dropped_weapon(self) -> Option<Weapon> {
        match self {
            Self::EggDrop => Some(Weapon::Egg),
            Self::SeedDrop => Some(Weapon::Seed),
            Self::ZapDrop => Some(Weapon::Zap),
            _ => None,
        }
    }
}
pub const BIRD_FLEE_TICKS: u8 = 34;
pub const BLAST_TICKS: u32 = 25;

#[derive(Clone, Copy, Debug, Serialize, Deserialize)]
pub struct ObjectView {
    pub velocity: [i8; 3],
    /// Remaining lifetime, or remaining flee ticks for a persistent bird (v19+).
    pub life_left: u8,
    pub id: u32,
    pub kind: ObjectKind,
    pub livery: u64,
    pub xyz: [i16; 3],
    /// Object heading, the viewer's reclaim delay for weapon drops in v34+,
    /// or confirmation of a stationary EMP for this rider in v67+.
    pub yaw: i16,
}
#[derive(Default, Clone, Debug, Serialize, Deserialize)]
pub struct ArenaView {
    pub own_bird: u32,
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
    pub(crate) fn reclaim_delay(&self, rider: u64, tick: u32) -> u32 {
        if self.owner == rider {
            self.expires
                .saturating_sub(tick)
                .saturating_sub(19 * HZ - 1)
        } else {
            0
        }
    }

    pub(crate) fn view(&self, tick: u32, schema: u8) -> ObjectView {
        ObjectView {
            velocity: self.vel.to_array().map(|v| v.round() as i8),
            life_left: if schema >= 19 && self.kind.is_bird() {
                self.ammo
            } else {
                self.expires.saturating_sub(tick).min(255) as u8
            },
            id: self.id,
            kind: self.kind,
            livery: self.livery,
            xyz: crate::pack(self.pos),
            yaw: self.yaw,
        }
    }
}
impl ObjectView {
    pub fn reclaim_delay(&self, schema: u8) -> u16 {
        if schema >= 34 && self.kind.dropped_weapon().is_some() {
            self.yaw.max(0) as u16
        } else {
            0
        }
    }

    pub fn spook_age(&self, schema: u8) -> Option<u8> {
        (schema >= 19 && self.kind.is_bird() && (1..=BIRD_FLEE_TICKS).contains(&self.life_left))
            .then(|| BIRD_FLEE_TICKS - self.life_left)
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
    pub fn view(&self, map: ArenaId, tick: u32, eye: Vec3, owner: u64, schema: u8) -> ArenaView {
        let mut candidates: Vec<_> = self
            .objects
            .iter()
            .filter(|o| o.kind != ObjectKind::Seed)
            .collect();
        candidates.sort_by(|a, b| {
            let priority = |o: &MovingObject| match o.kind {
                kind if kind.is_bird() && o.owner == owner => -2,
                kind if schema >= 22 && kind.is_bird() && o.pos.distance_squared(eye) < 8. * 8. => {
                    -1
                }
                // Breakaway (v52): the EMP ring and blast, the hot egg and the
                // crates riders are racing to must never lose their place to
                // a loose bird or, now the egg pads are live (v57), to eggs in
                // flight. Only v52 matches have them.
                ObjectKind::EmpWarning
                | ObjectKind::EmpBlast
                | ObjectKind::HotEgg
                | ObjectKind::Crate => -1,
                ObjectKind::Egg | ObjectKind::Explosion | ObjectKind::Bunting => 0,
                ObjectKind::Lasso | ObjectKind::Hook => 0,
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
        let objects = candidates
            .into_iter()
            .take(18)
            .map(|o| {
                let mut view = o.view(tick, schema);
                if schema >= 34 && o.kind.dropped_weapon().is_some() {
                    view.yaw = o.reclaim_delay(owner, tick).min(i16::MAX as u32) as i16;
                }
                view
            })
            .collect();
        self.view_with_objects(map, tick, owner, objects)
    }
    pub fn broadcast_view(&self, map: ArenaId, tick: u32, owner: u64, schema: u8) -> ArenaView {
        let objects = self.objects.iter().map(|o| o.view(tick, schema)).collect();
        self.view_with_objects(map, tick, owner, objects)
    }
    fn view_with_objects(
        &self,
        map: ArenaId,
        tick: u32,
        owner: u64,
        objects: Vec<ObjectView>,
    ) -> ArenaView {
        ArenaView {
            own_bird: self
                .objects
                .iter()
                .find(|o| o.kind.is_bird() && o.owner == owner)
                .map_or(0, |o| o.id),
            map,
            sign_damage: self.sign_damage,
            timers: self.pads.map(|t| t.saturating_sub(tick).min(65535) as u16),
            objects,
        }
    }
}
