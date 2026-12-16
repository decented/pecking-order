//! Breakaway (v52, with Nobody dies): speed is everything.
//!
//! - **Split steering.** The mouse or right stick aims the rider; the keys or
//!   left stick steer the bird, which turns more slowly the faster it runs
//!   and never loses speed by turning. See [`crate::breakaway_input`].
//! - **Laser Eyes run on speed.** Below a trot nothing fires (a few blinks before v54), a trot steady
//!   pulses, a gallop a beam you can hold. Only running refills the laser.
//! - **The EMP.** Riders bunched up and slow for a few seconds bring a siren
//!   and, [`EMP_WARNING_TICKS`] later, a blast that flings everyone near its
//!   centre off their birds and takes their gadgets and laser charge.
//! - **Airdrops.** From v64 each wave carries one gadget and three different
//!   weapons. Gadget swaps and automatic weapon collection are independent.
use super::*;

/// The first rules version with [`Twists::BREAKAWAY`].
pub const BREAKAWAY_VERSION: u8 = 52;
/// From rules v54 a Breakaway rider below a trot can't fire at all: no
/// blinks and no peck. Running is the price of a shot.
pub const ARMED_VERSION: u8 = 54;
/// From rules v55 the egg launcher is back on its pads in Breakaway, and
/// running charges it: the egg in hand grows from a trot to
/// [`EGG_FULL_SPEED`], and a full one glows and bursts wider and harder.
pub const CHARGED_VERSION: u8 = 55;
/// A held egg grows toward full from a trot to this speed.
pub const EGG_FULL_SPEED: f32 = 22.;
/// A held egg's charge, out of [`EGG_FULL`]: it grows this much a tick
/// toward what the speed allows, about two seconds from nothing, and
/// shrinks twice as fast.
pub const EGG_FULL: u8 = 100;
const EGG_GROW: u8 = 1;
const EGG_SHRINK: u8 = 2;

/// The charge a held egg grows toward at `speed`.
pub fn egg_charge_target(speed: f32) -> u8 {
    let t = ((speed - PULSE_SPEED) / (EGG_FULL_SPEED - PULSE_SPEED)).clamp(0., 1.);
    (t * f32::from(EGG_FULL)).round() as u8
}

/// One tick of a held egg's charge.
pub fn grow_egg(charge: u8, speed: f32) -> u8 {
    let target = egg_charge_target(speed);
    if charge < target {
        (charge + EGG_GROW).min(target)
    } else {
        charge.saturating_sub(EGG_SHRINK).max(target)
    }
}

/// A charged egg's or blast's charge, from its object's `yaw`: 0 is an
/// uncharged egg, from before v55 or outside Breakaway.
pub fn object_charge(yaw: i16) -> Option<u8> {
    (yaw > 0).then(|| (yaw - 1).clamp(0, i16::from(EGG_FULL)) as u8)
}

/// How a charged egg's blast scales its reach, its splash and its direct
/// hit, from its charge.
pub fn charged_blast(charge: u8) -> (f32, f32, i16) {
    if charge >= EGG_FULL {
        (1.6, 1.4, 100)
    } else {
        let c = f32::from(charge) / f32::from(EGG_FULL);
        (0.8 + 0.4 * c, 0.85 + 0.3 * c, 80)
    }
}
/// A gallop: from here Laser Eyes are a beam.
pub const BEAM_SPEED: f32 = 20.;
/// A trot: from here Laser Eyes pulse.
pub const PULSE_SPEED: f32 = 10.;
/// A blink's damage, a beam's damage at each of its ten pulses a second,
/// and the beam's refire.
pub const BLINK_DAMAGE: i16 = 14;
pub const BEAM_DAMAGE: i16 = 9;
pub const BEAM_REFIRE: u8 = 6;
/// From rules v69 the beam reaches its full strength at this speed.
pub const FULL_BEAM_SPEED: f32 = SpeedBand::REDLINE;
/// How strong Laser Eyes burn at `speed` (v69): 0 at a trot, a thin pointer,
/// and 1 at [`FULL_BEAM_SPEED`].
pub fn beam_strength(speed: f32) -> f32 {
    ((speed - PULSE_SPEED) / (FULL_BEAM_SPEED - PULSE_SPEED)).clamp(0., 1.)
}
/// Below this strength (v69) a laser is a pointer and leaves no burn.
pub const BURN_MIN_STRENGTH: f32 = 0.15;
/// From this strength (v69) a burn stays on the wall all match.
pub const BURN_FOREVER_STRENGTH: f32 = 0.95;
/// How long a laser burn of `strength` stays on the wall (v69): `None` for a
/// pointer that leaves none, `Some(u32::MAX)` for one that stays all match,
/// else the ticks, from 2 s for a faint mark to a minute near full.
pub fn burn_ticks(strength: f32) -> Option<u32> {
    if strength < BURN_MIN_STRENGTH {
        None
    } else if strength >= BURN_FOREVER_STRENGTH {
        Some(u32::MAX)
    } else {
        let t = (strength - BURN_MIN_STRENGTH) / (BURN_FOREVER_STRENGTH - BURN_MIN_STRENGTH);
        Some(libm::roundf((2. + 58. * t * t) * HZ as f32) as u32)
    }
}
/// The second a burn ending at `expires` is gone, as a scorch carries it in
/// its heading (v69): 0, as before, for one that stays all match.
pub fn burn_end_second(expires: u32) -> i16 {
    if expires == u32::MAX {
        0
    } else {
        expires.div_ceil(HZ).clamp(1, i16::MAX as u32) as i16
    }
}
/// One bite of the v69 beam at `speed`, before the starter laser's cut.
pub(super) fn beam_bite(speed: f32) -> i16 {
    libm::roundf(1. + f32::from(BEAM_DAMAGE - 1) * beam_strength(speed)) as i16
}
/// The beam holds this long after the bird drops below a gallop.
const BEAM_HOLD: u32 = 45;
/// Riders within this distance of one another make a crowd.
pub const EMP_CROWD_RADIUS: f32 = 15.;
/// Riders in a crowd that brings the EMP.
const EMP_CROWD: usize = 3;
/// A crowd whose average speed is under this is fighting slowly.
const EMP_SLOW: f32 = 12.;
/// How long a slow crowd lasts before the siren.
const EMP_BREW_TICKS: u16 = 3 * HZ as u16;
/// The siren's warning.
pub const EMP_WARNING_TICKS: u32 = 2 * HZ;
/// The blast's reach.
pub const EMP_BLAST_RADIUS: f32 = 18.;
const EMP_HEIGHT: f32 = 8.;
// EmpWarning is rotationally symmetric. Older senders set yaw to zero, so
// clients can require positive confirmation without changing packet length.
const EMP_FORECAST_VERSION: u8 = 67;
const STATIONARY_EMP: i16 = 1;

fn emp_velocity(direction: Vec3, distance: f32) -> Vec3 {
    let strength = (1. - distance / EMP_BLAST_RADIUS).clamp(0.15, 1.);
    direction * (12. + 22. * strength) + Vec3::Y * (7. + 7. * strength)
}

/// A confirmed stationary siren affects movement only, on the same world
/// tick as the authoritative throw. A missing or legacy warning is inert.
#[derive(Clone, Copy)]
pub(super) struct StationaryEmp {
    pub impact: u32,
    centre: Vec3,
    mounted: bool,
    clearance: f32,
}

impl StationaryEmp {
    pub(super) fn read(s: &Snapshot) -> Option<Self> {
        let left = u32::from(s.breakaway?.emp);
        if s.version < EMP_FORECAST_VERSION || !(1..=EMP_WARNING_TICKS).contains(&left) {
            return None;
        }
        let warning = s.arena.objects.iter().find(|o| {
            o.kind == ObjectKind::EmpWarning
                && o.yaw == STATIONARY_EMP
                && u32::from(o.life_left) == left
        })?;
        Some(Self {
            impact: s.tick.checked_add(left)?,
            centre: unpack(warning.xyz),
            mounted: s.own.kit.foot_ticks == 0,
            // Leave room for an unseen outward shove of up to half a
            // gallop since the last confirmed state. A newer snapshot
            // narrows the margin as the throw approaches.
            clearance: (0.5 * GALLOP_SPEED * DT * left as f32).max(0.25),
        })
    }

    pub(super) fn forecast(self, r: &mut Rider) -> bool {
        if r.hp <= 0 || r.dead != 0 || (r.kit.foot_ticks == 0) != self.mounted {
            return false;
        }
        let offset = r.pos - self.centre;
        let flat = offset.with_y(0.);
        let d = flat.length();
        // The direction is unstable at the origin. Vertical clearance is
        // measured before ejection lifts the rider, independently of speed.
        if !(0.25..EMP_BLAST_RADIUS - self.clearance).contains(&d)
            || offset.y.abs() >= EMP_HEIGHT - 0.125
        {
            return false;
        }
        if self.mounted {
            companion::leave_saddle(r);
        }
        // A jockey already on foot can be pushed too. Preserve their
        // position, time on foot and remount progress exactly as the host does.
        r.grounded = false;
        r.vel = emp_velocity(flat.normalize(), d);
        true
    }
}

/// No natural EMP within this long of the last.
const EMP_CALM_TICKS: u32 = 20 * HZ;
/// A rider caught by an EMP is spared the next for this long.
const EMP_SPARED_TICKS: u32 = 30 * HZ;
/// The first airdrop comes this long after green, then one every
/// [`DROP_EVERY`].
const FIRST_DROP: u32 = 8 * HZ;
const DROP_EVERY: u32 = 25 * HZ;
/// A crate falls for this long, from this high.
pub const CRATE_FALL_TICKS: u32 = 5 * HZ;
pub const CRATE_DROP_HEIGHT: f32 = 32.;
/// A landed crate waits this long.
// Carry the descent in the existing object velocity so clients can tell
// exactly when a drop has landed, including on elevated platforms.
const CRATE_DESCENT: Vec3 = Vec3::new(
    0.,
    -CRATE_DROP_HEIGHT * HZ as f32 / CRATE_FALL_TICKS as f32,
    0.,
);
const CRATE_LIFE: u32 = 45 * HZ;
/// At most this many crates are out at once.
const MAX_CRATES: usize = 4;
/// The Lasso Worm reaches this far, within this cone of the aim.
const LASSO_RANGE: f32 = 30.;
const LASSO_CONE: f32 = 0.985;
/// A lasso thrown at this speed plucks the rider off; slower, it tugs.
pub const LASSO_PLUCK_SPEED: f32 = 16.;
/// The grappling hook reaches this far and holds this long.
const HOOK_RANGE: f32 = 36.;
const HOOK_TICKS: u32 = 150;
/// The Hot Potato Egg: thrown this far, passed this close, hatching this
/// long after each pass, and never lasting longer than this.
const EGG_THROW: f32 = 9.;
const EGG_PASS: f32 = 3.8;
const EGG_FUSE: u32 = 5 * HZ;
const EGG_LIFE: u32 = 24 * HZ;
/// A rider who just passed the egg can't take it straight back.
const EGG_BACK_OFF: u32 = 90;

// Both the simulation and the HUD use the same geometry. A snapshot can
// only estimate a hit, since the rival may move before the next input arrives.
fn lasso_score(map: ArenaId, eye: Vec3, aim: Vec3, target_eye: Vec3) -> Option<f32> {
    let to = target_eye - Vec3::Y * 0.4 - eye;
    let distance = to.length();
    let cos = aim.dot(to / distance.max(0.01));
    (distance < LASSO_RANGE && cos > LASSO_CONE && !map.occluded(eye, target_eye)).then_some(cos)
}

fn hook_anchor(map: ArenaId, r: &Rider, aim: Vec3) -> Option<(Vec3, f32)> {
    let eye = r.eye();
    let (t, _) = map.trace(eye, aim * HOOK_RANGE, 0., 0.)?;
    let anchor = eye + aim * (HOOK_RANGE * t);
    let length = (anchor - r.pos).with_y(0.).length();
    if length < 4. {
        return None;
    }
    Some((anchor, length))
}

impl Snapshot {
    /// Is there a visible opportunity for the held gadget along this unit aim?
    /// For a rod, this only reports a nearby rival. It can be used anywhere.
    /// Availability, active effects and bindings are handled by the caller.
    pub fn gadget_in_range(&self, aim: Vec3) -> bool {
        let Some(b) = self.breakaway else {
            return false;
        };
        let gadget = b.gadget();
        match gadget {
            Gadget::None => return false,
            Gadget::Hook => return hook_anchor(self.arena.map, &self.own, aim).is_some(),
            _ => {}
        }
        self.others.iter().any(|r| {
            if r.id == self.id || r.hp == 0 || r.motion.shielded() || self.allies.contains(&r.id) {
                return false;
            }
            let at = r.position();
            match gadget {
                Gadget::Lasso => {
                    let eye = at + Vec3::Y * r.motion.eye_height(r.mounted);
                    r.mounted && lasso_score(self.arena.map, self.own.eye(), aim, eye).is_some()
                }
                Gadget::Rod => {
                    let d = at - self.own.pos;
                    d.y.abs() < EMP_HEIGHT && d.with_y(0.).length() < EMP_BLAST_RADIUS
                }
                Gadget::HotEgg => r.mounted && at.distance(self.own.pos) < EGG_THROW,
                _ => false,
            }
        })
    }
}

/// What an airdropped crate holds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Gadget {
    #[default]
    None,
    Lasso,
    Rod,
    Hook,
    HotEgg,
}
impl Gadget {
    pub const ALL: [Self; 4] = [Self::Lasso, Self::Rod, Self::Hook, Self::HotEgg];
    pub fn uses(self) -> u8 {
        match self {
            Self::None => 0,
            Self::Lasso => 3,
            Self::Rod | Self::HotEgg => 1,
            Self::Hook => 4,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Lasso => "Lasso Worm",
            Self::Rod => "Lightning Rod",
            Self::Hook => "Grappling Hook",
            Self::HotEgg => "Hot Potato Egg",
        }
    }
    /// What Use does with it, for the HUD.
    pub fn hint(self) -> &'static str {
        match self {
            Self::None => "",
            Self::Lasso => "Aim at a rider · gallop to pluck",
            Self::Rod => "Ride into the pack · blast in 2 s",
            Self::Hook => "Aim at a wall · hold to swing",
            Self::HotEgg => "Get within 9 m · nearest rider",
        }
    }
    /// How near a rival must be for this gadget to be worth using, metres,
    /// for the HUD's prompt; the hook works off walls, not riders.
    pub fn reach(self) -> Option<f32> {
        match self {
            Self::None | Self::Hook => None,
            Self::Lasso => Some(LASSO_RANGE),
            Self::Rod => Some(EMP_BLAST_RADIUS),
            Self::HotEgg => Some(EGG_THROW),
        }
    }
    pub fn code(self) -> u8 {
        self as u8
    }
    pub fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Lasso,
            2 => Self::Rod,
            3 => Self::Hook,
            4 => Self::HotEgg,
            _ => Self::None,
        }
    }
}

/// How Laser Eyes fire.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaserTier {
    /// Every mode but Breakaway.
    Classic,
    /// Below a trot, before rules v54: a few short blinks before the laser is empty.
    Blink,
    /// Below a trot, from rules v54: nothing fires.
    Cold,
    /// A trot: steady pulses.
    Pulse,
    /// A gallop: a beam that holds as long as the speed does.
    Beam,
}
impl LaserTier {
    /// The tier at `speed`, without the beam's hold.
    pub fn at(speed: f32) -> Self {
        if speed >= BEAM_SPEED {
            Self::Beam
        } else if speed >= PULSE_SPEED {
            Self::Pulse
        } else {
            Self::Blink
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Classic => "LASER",
            Self::Blink => "BLINK",
            Self::Cold => "RUN",
            Self::Pulse => "PULSE",
            Self::Beam => "BEAM",
        }
    }
}

/// A rider swinging on a grappling hook.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Hook {
    pub anchor: Vec3,
    pub length: f32,
    until: u32,
    object: u32,
}

/// A rider's Breakaway kit.
#[derive(Clone, Copy, Default, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct Gear {
    pub gadget: Gadget,
    pub uses: u8,
    /// Use was down last tick.
    pub(super) using: bool,
    /// The beam holds until this tick.
    beam_until: u32,
    /// The last EMP that caught this rider.
    last_emp: u32,
    pub(super) hook: Option<Hook>,
}
impl Gear {
    /// This tick's laser tier, holding the beam for a moment after a gallop.
    pub fn tier(&mut self, r: &Rider, tick: u32, schema: u8) -> LaserTier {
        rider_tier(&mut self.beam_until, r, tick, schema)
    }
}

/// [`Gear::tier`], shared with the client's prediction: the beam's hold,
/// and from rules v54 no weapon at all below a trot.
pub fn rider_tier(beam_until: &mut u32, r: &Rider, tick: u32, schema: u8) -> LaserTier {
    let tier = hold_beam(beam_until, r.speed(), tick);
    if r.kit.foot_ticks > 0 {
        LaserTier::Blink
    } else if tier == LaserTier::Blink && schema >= ARMED_VERSION {
        LaserTier::Cold
    } else {
        tier
    }
}

/// The beam's hold at `speed`.
pub fn hold_beam(beam_until: &mut u32, speed: f32, tick: u32) -> LaserTier {
    if speed >= BEAM_SPEED {
        *beam_until = tick + BEAM_HOLD;
    }
    if tick < *beam_until {
        LaserTier::Beam
    } else {
        LaserTier::at(speed)
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct Emp {
    centre: Vec3,
    blast_at: u32,
    /// The Lightning Rod's wearer, who called it, rides at its centre and
    /// scores everyone it throws.
    rod: Option<u64>,
    object: u32,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct CrateDrop {
    object: u32,
    // The previous Gadget discriminant was a fixed-width u32 in checkpoints.
    cargo: CrateCargo,
    ground: Vec3,
    lands: u32,
}

// Codes 1–4 retain their original gadget meaning in checkpoints and object views.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
#[serde(transparent)]
struct CrateCargo(u32);

const WEAPON_WAVE: [Weapon; 3] = [Weapon::Egg, Weapon::Seed, Weapon::Zap];
const WAVE_PERIOD: u32 = 9 * HZ;

impl CrateCargo {
    fn weapon(self) -> Option<Weapon> {
        WEAPON_WAVE.get(self.0.checked_sub(5)? as usize).copied()
    }
    fn gadget(self) -> Gadget {
        Gadget::from_code(self.0 as u8)
    }
    fn pickup(self, schema: u8) -> Option<Slot> {
        let weapon = self.weapon()?;
        Some(Slot {
            weapon,
            ammo: Balance::at(schema).ammo(weapon),
        })
    }
}
impl ObjectView {
    pub fn crate_weapon(&self) -> Option<Weapon> {
        if self.kind != ObjectKind::Crate {
            return None;
        }
        CrateCargo(self.yaw as u32).weapon()
    }
}

impl CrateDrop {
    fn within_reach(&self, pos: Vec3) -> bool {
        pos.with_y(0.).distance(self.ground.with_y(0.)) < 2.8 && (pos.y - self.ground.y).abs() < 3.
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
struct HotEgg {
    holder: u64,
    /// Who planted or last passed it: they score if it hatches.
    giver: u64,
    hatches: u32,
    ends: u32,
    object: u32,
    back_off: (u64, u32),
}

/// The match's Breakaway state.
#[derive(Clone, Default, Debug, PartialEq, Serialize, Deserialize)]
pub(crate) struct State {
    /// Ticks a slow crowd has lasted.
    pressure: u16,
    emp: Option<Emp>,
    calm_until: u32,
    next_drop: u32,
    drops: u32,
    crates: Vec<CrateDrop>,
    egg: Option<HotEgg>,
    /// Birds blown away by an EMP, and when they run back to their riders.
    recalls: Vec<(u64, u32)>,
    /// EMPs and the riders they threw, for the design probe and results.
    pub blasts: u32,
    pub thrown: u32,
}

/// What a rider's snapshot carries about Breakaway.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct BreakawayView {
    /// [`Gadget::code`] of the gadget held.
    pub gadget: u8,
    pub uses: u8,
    /// The beam is holding.
    pub beam: bool,
    /// A grappling hook's anchor and rope length in centimetres.
    pub hook: Option<([i16; 3], u16)>,
    /// Ticks until the Hot Potato Egg on this rider's saddle hatches.
    pub egg: u16,
    /// Ticks until an EMP whose blast would reach this rider, or 0.
    pub emp: u16,
}
impl BreakawayView {
    pub fn gadget(&self) -> Gadget {
        Gadget::from_code(self.gadget)
    }
    pub fn hook(&self) -> Option<(Vec3, f32)> {
        self.hook
            .map(|(anchor, cm)| (unpack(anchor), f32::from(cm) / 100.))
    }
}

/// Swing on a grappling hook: once the rope is taut, the bird's line turns
/// round the anchor at the speed it had.
pub fn swing(r: &mut Rider, anchor: Vec3, length: f32) {
    let offset = (r.pos - anchor).with_y(0.);
    let distance = offset.length();
    if distance < 1. {
        return;
    }
    let out = offset / distance;
    let flat = r.vel.with_y(0.);
    let speed = flat.length();
    let radial = flat.dot(out);
    if distance < length || radial <= 0. {
        return;
    }
    let Some(tangent) = (flat - out * radial).try_normalize() else {
        return;
    };
    let pull = (distance - length).min(3.) * 3.;
    let v = tangent * speed - out * pull;
    r.vel.x = v.x;
    r.vel.z = v.z;
}

fn mix(seed: u64, a: u64, b: u64) -> u64 {
    let mut x =
        seed ^ a.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ b.wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    x ^= x >> 33;
    x = x.wrapping_mul(0xFF51_AFD7_ED55_8CCD);
    x ^= x >> 33;
    x
}

fn towards(from: Vec3, to: Vec3) -> [i8; 3] {
    (to - from)
        .to_array()
        .map(|v| v.round().clamp(-127., 127.) as i8)
}

impl Game {
    pub(super) fn crate_weapons(&self) -> bool {
        self.schema >= CRATE_WEAPONS_VERSION && !self.rules.practice && self.breakaway_on()
    }
    pub(crate) fn breakaway_on(&self) -> bool {
        // The Gallery rides and fires under Breakaway, with classic hits.
        self.gallery()
            || self.schema >= BREAKAWAY_VERSION
                && !self.rules.practice
                && self.twists.is_some_and(|t| {
                    t.breakaway() && (t.nobody_dies() || self.schema >= SPEED_KILLS_VERSION)
                })
    }

    /// `id`'s Breakaway HUD state.
    pub(super) fn breakaway_view(&self, id: u64) -> Option<BreakawayView> {
        if !self.breakaway_on() {
            return None;
        }
        let seat = self.seats.get(&id)?;
        let gear = seat.gear.unwrap_or_default();
        let state = self.breakaway.as_ref()?;
        let tick = self.tick_no;
        let egg = state
            .egg
            .as_ref()
            .filter(|e| e.holder == id)
            .map_or(0, |e| e.hatches.min(e.ends).saturating_sub(tick) as u16);
        let emp = state
            .emp
            .as_ref()
            .filter(|e| {
                e.rod != Some(id)
                    && e.centre.with_y(0.).distance(seat.r.pos.with_y(0.)) < EMP_BLAST_RADIUS
            })
            .map_or(0, |e| e.blast_at.saturating_sub(tick).max(1) as u16);
        Some(BreakawayView {
            gadget: gear.gadget.code(),
            uses: gear.uses,
            beam: tick < gear.beam_until,
            hook: gear
                .hook
                .map(|h| (pack(h.anchor), (h.length * 100.).min(65535.) as u16)),
            egg,
            emp,
        })
    }

    /// EMPs so far and riders they threw.
    pub fn emp_record(&self) -> (u32, u32) {
        self.breakaway
            .as_ref()
            .map_or((0, 0), |s| (s.blasts, s.thrown))
    }

    /// The gadget `id` holds.
    pub fn gadget(&self, id: u64) -> Gadget {
        self.seats
            .get(&id)
            .and_then(|s| s.gear)
            .map_or(Gadget::None, |g| g.gadget)
    }

    /// After movement and the joust: gadgets, the hot egg, crates and the EMP.
    pub(super) fn run_breakaway(&mut self) {
        if !self.breakaway_on() || self.started.is_none() {
            return;
        }
        let tick = self.tick_no;
        // Before v63, weapons come by air. From v55 the egg launcher's pads are back.
        if self.schema < INVENTORY_VERSION || self.crate_weapons() {
            let eggs = self.schema >= CHARGED_VERSION && !self.crate_weapons();
            for (i, (item, _)) in self.rules.map.pads().iter().enumerate() {
                if item.weapon().is_some() && !(eggs && *item == Item::Egg) {
                    self.field.pads[i] = self.field.pads[i].max(tick + 60 * HZ);
                }
            }
        }
        self.use_gadgets();
        self.swing_hooks();
        self.pass_the_egg();
        self.airdrop();
        self.brew_emp();
        let state = self.breakaway.get_or_insert_default();
        let due: Vec<u64> = state
            .recalls
            .iter()
            .filter(|(_, at)| *at <= tick)
            .map(|(id, _)| *id)
            .collect();
        state.recalls.retain(|(_, at)| *at > tick);
        for id in due {
            if let Some(r) = self.rider(id).filter(|r| r.hp > 0 && r.kit.foot_ticks > 0) {
                companion::recall(&mut self.field, id, r.pos, r.livery);
            }
        }
    }

    fn live_rivals(&self, id: u64) -> impl Iterator<Item = (u64, Rider)> + '_ {
        self.seats
            .iter()
            .filter(move |(other, s)| {
                let other = **other;
                other != id
                    && !self.allies(id, other)
                    && s.r.hp > 0
                    && s.r.dead == 0
                    && s.r.kit.foot_ticks == 0
                    && !self.shielded(&s.r)
            })
            .map(|(&other, s)| (other, s.r))
    }

    fn use_gadgets(&mut self) {
        let tick = self.tick_no;
        let ids: Vec<u64> = self.seats.keys().copied().collect();
        for id in ids {
            let seat = &self.seats[&id];
            let Some(mut gear) = seat.gear else { continue };
            let held = seat.last.buttons & USE != 0;
            let pressed = held && !gear.using;
            gear.using = held;
            let r = seat.r;
            let aim = seat.last.direction();
            let mounted = r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0;
            if !mounted {
                gear.hook = None;
            } else if let Some(hook) = gear.hook
                && (!held || tick >= hook.until)
            {
                gear.hook = None;
            }
            let mut spent = false;
            if pressed && mounted {
                if self.schema == INVENTORY_VERSION
                    && gear.gadget != Gadget::None
                    && let Some(gadget) = self.take_landed_crate(r.pos)
                {
                    gear.gadget = gadget;
                    gear.uses = gadget.uses();
                    gear.hook = None;
                    self.standings_changed = true;
                } else if gear.uses > 0 {
                    spent = match gear.gadget {
                        Gadget::None => false,
                        Gadget::Lasso => self.throw_lasso(id, &r, aim),
                        Gadget::Rod => self.call_emp(r.pos, Some(id)),
                        Gadget::Hook => match self.fire_hook(id, &r, aim) {
                            Some(hook) => {
                                gear.hook = Some(hook);
                                true
                            }
                            None => false,
                        },
                        Gadget::HotEgg => self.plant_egg(id, &r),
                    };
                }
            }
            if spent {
                gear.uses -= 1;
                if gear.uses == 0 && gear.hook.is_none() {
                    gear.gadget = Gadget::None;
                }
                self.standings_changed = true;
            }
            if gear.uses == 0 && gear.hook.is_none() {
                gear.gadget = Gadget::None;
            }
            // The hook's line follows its rider.
            let objects = &mut self.field.objects;
            match gear.hook {
                Some(h) => {
                    if let Some(o) = objects
                        .iter_mut()
                        .find(|o| o.kind == ObjectKind::Hook && o.id == h.object)
                    {
                        o.vel = Vec3::from(towards(h.anchor, r.pos).map(f32::from));
                        o.expires = tick + 2;
                    }
                }
                None => objects.retain(|o| !(o.kind == ObjectKind::Hook && o.owner == id)),
            }
            self.seats.get_mut(&id).unwrap().gear = Some(gear);
        }
    }

    fn throw_lasso(&mut self, id: u64, r: &Rider, aim: Vec3) -> bool {
        let eye = r.eye();
        let target = self
            .live_rivals(id)
            .filter_map(|(other, o)| {
                lasso_score(self.rules.map, eye, aim, o.eye()).map(|cos| (other, o, cos))
            })
            .max_by(|a, b| a.2.total_cmp(&b.2));
        let Some((other, o, _)) = target else {
            return false;
        };
        let tick = self.tick_no;
        let mut line = weapons::object(ObjectKind::Lasso, id, o.pos, Vec3::ZERO, tick + 24);
        line.vel = Vec3::from(towards(o.pos, r.pos).map(f32::from));
        line.livery = r.livery;
        self.field.add(line);
        if r.speed() >= LASSO_PLUCK_SPEED {
            self.damage(id, other, i16::MAX / 2, true, Weapon::Lasso, r.pos, false);
        } else {
            // A slow throw only tugs: the rival loses most of their speed.
            if let Some(s) = self.seats.get_mut(&other) {
                let pull = (r.pos - s.r.pos).with_y(0.).normalize_or_zero();
                s.r.vel.x = s.r.vel.x * 0.35 + pull.x * 4.;
                s.r.vel.z = s.r.vel.z * 0.35 + pull.z * 4.;
            }
            self.damage(id, other, 20, false, Weapon::Lasso, r.pos, false);
        }
        true
    }

    fn fire_hook(&mut self, id: u64, r: &Rider, aim: Vec3) -> Option<Hook> {
        let (anchor, length) = hook_anchor(self.rules.map, r, aim)?;
        let tick = self.tick_no;
        let mut line = weapons::object(ObjectKind::Hook, id, anchor, Vec3::ZERO, tick + 2);
        line.vel = Vec3::from(towards(anchor, r.pos).map(f32::from));
        line.livery = r.livery;
        self.field.add(line);
        Some(Hook {
            anchor,
            length,
            until: tick + HOOK_TICKS,
            object: self.field.serial,
        })
    }

    fn swing_hooks(&mut self) {
        for s in self.seats.values_mut() {
            if let Some(h) = s.gear.and_then(|g| g.hook) {
                swing(&mut s.r, h.anchor, h.length);
            }
        }
    }

    fn plant_egg(&mut self, id: u64, r: &Rider) -> bool {
        let tick = self.tick_no;
        if self.breakaway.as_ref().is_some_and(|s| s.egg.is_some()) {
            return false;
        }
        let Some((other, o)) = self
            .live_rivals(id)
            .filter(|(_, o)| o.pos.distance(r.pos) < EGG_THROW)
            .min_by(|a, b| {
                a.1.pos
                    .distance_squared(r.pos)
                    .total_cmp(&b.1.pos.distance_squared(r.pos))
            })
        else {
            return false;
        };
        let mut egg = weapons::object(
            ObjectKind::HotEgg,
            other,
            o.pos + Vec3::Y * 2.6,
            Vec3::ZERO,
            tick + EGG_LIFE,
        );
        egg.livery = r.livery;
        self.field.add(egg);
        let object = self.field.serial;
        self.breakaway.get_or_insert_default().egg = Some(HotEgg {
            holder: other,
            giver: id,
            hatches: tick + EGG_FUSE,
            ends: tick + EGG_LIFE,
            object,
            back_off: (id, tick + EGG_BACK_OFF),
        });
        true
    }

    fn pass_the_egg(&mut self) {
        let tick = self.tick_no;
        let Some(mut egg) = self.breakaway.as_ref().and_then(|s| s.egg.clone()) else {
            return;
        };
        let holder = self
            .rider(egg.holder)
            .filter(|r| r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0);
        let Some(h) = holder else {
            // Thrown or gone: the egg breaks harmlessly.
            self.drop_egg(egg.object);
            return;
        };
        // Riding past a rival at a trot or faster hands it on.
        if h.speed() >= PULSE_SPEED
            && let Some((next, _)) = self
                .live_rivals(egg.holder)
                .filter(|(other, o)| {
                    o.pos.distance(h.pos) < EGG_PASS
                        && !(egg.back_off.0 == *other && tick < egg.back_off.1)
                })
                .min_by(|a, b| {
                    a.1.pos
                        .distance_squared(h.pos)
                        .total_cmp(&b.1.pos.distance_squared(h.pos))
                })
        {
            egg.back_off = (egg.holder, tick + EGG_BACK_OFF);
            egg.giver = egg.holder;
            egg.holder = next;
            egg.hatches = tick + EGG_FUSE;
        }
        let at = self.rider(egg.holder).map_or(h.pos, |r| r.pos);
        if let Some(o) = self
            .field
            .objects
            .iter_mut()
            .find(|o| o.kind == ObjectKind::HotEgg && o.id == egg.object)
        {
            o.pos = at + Vec3::Y * 2.6;
            o.owner = egg.holder;
            o.expires = egg.hatches.min(egg.ends).max(tick + 1);
        }
        if tick >= egg.hatches || tick >= egg.ends {
            self.drop_egg(egg.object);
            self.damage(
                egg.giver,
                egg.holder,
                i16::MAX / 2,
                true,
                Weapon::HotEgg,
                at + Vec3::Y * 2.6,
                false,
            );
            let mut pop =
                weapons::object(ObjectKind::Explosion, egg.giver, at, Vec3::ZERO, tick + 20);
            pop.livery = 0;
            self.field.add(pop);
            return;
        }
        self.breakaway.get_or_insert_default().egg = Some(egg);
    }

    fn drop_egg(&mut self, object: u32) {
        self.field
            .objects
            .retain(|o| !(o.kind == ObjectKind::HotEgg && o.id == object));
        if let Some(s) = &mut self.breakaway {
            s.egg = None;
        }
    }

    /// The middle of the biggest slow crowd, and how many are in it.
    fn crowd(&self) -> Option<(Vec3, usize, f32)> {
        let riders: Vec<(Vec3, f32)> = self
            .seats
            .values()
            .filter(|s| s.r.hp > 0 && s.r.dead == 0 && s.r.kit.foot_ticks == 0)
            .filter(|s| !self.shielded(&s.r))
            .map(|s| (s.r.pos, s.r.speed()))
            .collect();
        let mut best: Option<(Vec3, usize, f32)> = None;
        for &(p, _) in &riders {
            let group: Vec<&(Vec3, f32)> = riders
                .iter()
                .filter(|(q, _)| {
                    (*q - p).with_y(0.).length() < EMP_CROWD_RADIUS && (q.y - p.y).abs() < 6.
                })
                .collect();
            let n = group.len();
            if n < EMP_CROWD || best.is_some_and(|b| b.1 >= n) {
                continue;
            }
            let centre = group.iter().map(|g| g.0).sum::<Vec3>() / n as f32;
            let speed = group.iter().map(|g| g.1).sum::<f32>() / n as f32;
            best = Some((centre, n, speed));
        }
        best
    }

    /// Start the siren at `at`. False if one is already sounding.
    fn call_emp(&mut self, at: Vec3, rod: Option<u64>) -> bool {
        let tick = self.tick_no;
        if self.breakaway.as_ref().is_some_and(|s| s.emp.is_some()) {
            return false;
        }
        let ground = self
            .rules
            .map
            .trace(at + Vec3::Y * 1.5, Vec3::NEG_Y * 30., 0., 0.)
            .map_or(at, |(t, _)| at + Vec3::Y * (1.5 - 30. * t));
        let mut siren = weapons::object(
            ObjectKind::EmpWarning,
            rod.unwrap_or(0),
            ground,
            Vec3::ZERO,
            tick + EMP_WARNING_TICKS,
        );
        siren.ammo = u8::from(rod.is_some());
        self.field.add(siren);
        let object = self.field.serial;
        let state = self.breakaway.get_or_insert_default();
        state.emp = Some(Emp {
            centre: ground,
            blast_at: tick + EMP_WARNING_TICKS,
            rod,
            object,
        });
        state.pressure = 0;
        true
    }

    fn brew_emp(&mut self) {
        let tick = self.tick_no;
        let opening = self.started.is_none_or(|t| tick < t + 10 * HZ);
        let crowd = self.crowd().filter(|c| c.2 < EMP_SLOW);
        let state = self.breakaway.get_or_insert_default();
        match state.emp.clone() {
            Some(mut emp) => {
                // The Lightning Rod's siren follows its wearer.
                if let Some(rod) = emp.rod
                    && let Some(r) = self.rider(rod).filter(|r| r.hp > 0 && r.dead == 0)
                {
                    emp.centre = r.pos;
                    if let Some(o) = self
                        .field
                        .objects
                        .iter_mut()
                        .find(|o| o.kind == ObjectKind::EmpWarning && o.id == emp.object)
                    {
                        o.pos = r.pos;
                    }
                }
                if tick >= emp.blast_at {
                    self.blast(&emp);
                    let state = self.breakaway.get_or_insert_default();
                    state.emp = None;
                    state.calm_until = tick + EMP_CALM_TICKS;
                } else {
                    self.breakaway.get_or_insert_default().emp = Some(emp);
                }
            }
            None => {
                if crowd.is_some() && !opening {
                    state.pressure = state.pressure.saturating_add(1);
                } else {
                    state.pressure = state.pressure.saturating_sub(2);
                }
                if state.pressure >= EMP_BREW_TICKS
                    && tick >= state.calm_until
                    && let Some((centre, _, _)) = crowd
                {
                    self.call_emp(centre, None);
                }
            }
        }
    }

    fn emp_eligible(&self, id: u64, seat: &Seat, emp: &Emp) -> bool {
        Some(id) != emp.rod
            && seat.r.hp > 0
            && seat.r.dead == 0
            && !self.shielded(&seat.r)
            && !emp.rod.is_some_and(|rod| self.allies(rod, id))
            && seat.gear.is_none_or(|gear| {
                gear.last_emp == 0 || self.tick_no.saturating_sub(gear.last_emp) >= EMP_SPARED_TICKS
            })
    }

    pub(super) fn confirm_stationary_emp(&self, id: u64, seat: &Seat, arena: &mut ArenaView) {
        let Some(emp) = self.breakaway.as_ref().and_then(|state| state.emp.as_ref()) else {
            return;
        };
        if self.schema < EMP_FORECAST_VERSION
            || emp.rod.is_some()
            || !self.emp_eligible(id, seat, emp)
        {
            return;
        }
        if let Some(warning) = arena
            .objects
            .iter_mut()
            .find(|o| o.kind == ObjectKind::EmpWarning && o.id == emp.object)
        {
            warning.yaw = STATIONARY_EMP;
        }
    }

    fn blast(&mut self, emp: &Emp) {
        let tick = self.tick_no;
        let centre = emp.centre;
        self.field
            .objects
            .retain(|o| !(o.kind == ObjectKind::EmpWarning && o.id == emp.object));
        self.field.add(weapons::object(
            ObjectKind::EmpBlast,
            emp.rod.unwrap_or(0),
            centre,
            Vec3::ZERO,
            tick + 40,
        ));
        let caught: Vec<(u64, Vec3)> = self
            .seats
            .iter()
            .filter(|(id, s)| self.emp_eligible(**id, s, emp))
            .filter_map(|(&id, s)| {
                let offset = (s.r.pos - centre).with_y(0.);
                let d = offset.length();
                (d < EMP_BLAST_RADIUS && (s.r.pos.y - centre.y).abs() < EMP_HEIGHT).then(|| {
                    let out = offset.try_normalize().unwrap_or_else(|| {
                        let a = (mix(self.seed, id, u64::from(tick)) % 6283) as f32 / 1000.;
                        Vec3::new(libm::sinf(a), 0., libm::cosf(a))
                    });
                    (id, emp_velocity(out, d))
                })
            })
            .collect();
        let state = self.breakaway.get_or_insert_default();
        state.blasts += 1;
        for &(id, velocity) in &caught {
            let mounted = self.seats[&id].r.kit.foot_ticks == 0;
            if mounted {
                match emp.rod {
                    Some(rod) => {
                        self.damage(rod, id, i16::MAX / 2, true, Weapon::Rod, centre, false);
                    }
                    None => {
                        let seat = self.seats.get_mut(&id).unwrap();
                        companion::eject(
                            &mut self.field,
                            id,
                            &mut seat.r,
                            &mut seat.mount_target,
                            true,
                        );
                    }
                }
                self.breakaway.get_or_insert_default().thrown += 1;
            }
            let seat = self.seats.get_mut(&id).unwrap();
            let r = &mut seat.r;
            // Flung outward holding the reins: rider and bird fly together,
            // further the nearer the middle.
            r.vel = velocity;
            r.grounded = false;
            r.kit.slots = Default::default();
            r.kit.selected = 0;
            r.kit.charge = 0;
            r.heat = 100.;
            r.overheat = 90;
            if let Some(g) = &mut seat.gear {
                g.gadget = Gadget::None;
                g.uses = 0;
                g.hook = None;
                g.last_emp = tick;
            }
            let rider_vel = r.vel;
            if let Some(bird) = self
                .field
                .objects
                .iter_mut()
                .find(|o| o.owner == id && o.kind.is_bird())
            {
                bird.kind = ObjectKind::Bird;
                bird.vel = rider_vel * 0.8;
                bird.ammo = 0;
                bird.launch = Vec3::ZERO;
            }
            self.breakaway
                .get_or_insert_default()
                .recalls
                .push((id, tick + 80));
        }
        // Loose birds in reach are blown away too.
        for bird in self.field.objects.iter_mut().filter(|o| {
            o.kind == ObjectKind::Bird
                && o.pos.with_y(0.).distance(centre.with_y(0.)) < EMP_BLAST_RADIUS
                && !caught.iter().any(|(id, _)| *id == o.owner)
        }) {
            let out = (bird.pos - centre).with_y(0.).normalize_or_zero();
            bird.vel = out * 20. + Vec3::Y * 8.;
        }
        self.standings_changed = true;
    }

    /// Ground the crates can land on: pads, grid and the Coop racing lines.
    pub(super) fn drop_sites(&self) -> Vec<Vec3> {
        let map = self.rules.map;
        let mut sites: Vec<Vec3> = map.pads().iter().map(|(_, p)| *p).collect();
        sites.extend((0..16).map(|life| Rider::grid_start(map, 0, life).pos));
        if let Some(spec) = map.spec() {
            sites.extend(spec.crates);
        }
        // Human-only rooms can default to Club. Check the recorded field
        // directly since bot_level also classifies MIXED_HEAVY as Club.
        let club_bank = self.schema >= COOP_BANK_VERSION
            && self.rules.bots > 0
            && map == ArenaId::Coop
            && self.crate_weapons()
            && self.rules.mode == Mode::FreeForAll
            && self.rules.twists == Twists::STANDARD
            && matches!(self.rules.difficulty, 1 | 2);
        if map == ArenaId::CoopXl || club_bank {
            let scale = if club_bank { 0.8 } else { 1. };
            // Along the banking, between the crash screens on each straight.
            for x in [-70., 70.] {
                for z in [-32., 32.] {
                    let top = Vec3::new(x * scale, 6., z * scale);
                    let down = Vec3::NEG_Y * 7.;
                    if let Some((t, _)) = map.trace(top, down, 0., 0.) {
                        sites.push(top + down * t);
                    }
                }
            }
        }
        sites
    }

    fn take_landed_crate(&mut self, pos: Vec3) -> Option<Gadget> {
        let tick = self.tick_no;
        let state = self.breakaway.as_mut()?;
        let objects = &mut self.field.objects;
        let (drop, object) = state.crates.iter().enumerate().find_map(|(i, c)| {
            if c.cargo.weapon().is_some() || tick < c.lands || !c.within_reach(pos) {
                return None;
            }
            objects
                .iter()
                .position(|o| o.kind == ObjectKind::Crate && o.id == c.object)
                .map(|object| (i, object))
        })?;
        objects.remove(object);
        Some(state.crates.remove(drop).cargo.gadget())
    }

    fn airdrop(&mut self) {
        let tick = self.tick_no;
        let started = self.started.unwrap_or(tick);
        // Landed crates can be taken; crates in the air fall.
        let crates = self
            .breakaway
            .as_ref()
            .map(|s| s.crates.clone())
            .unwrap_or_default();
        let mut taken = Vec::new();
        for c in &crates {
            let live = self
                .field
                .objects
                .iter()
                .any(|o| o.kind == ObjectKind::Crate && o.id == c.object);
            if !live {
                taken.push(c.object);
                continue;
            }
            let height = if tick < c.lands {
                CRATE_DROP_HEIGHT * (c.lands - tick) as f32 / CRATE_FALL_TICKS as f32
            } else {
                0.
            };
            if let Some(o) = self
                .field
                .objects
                .iter_mut()
                .find(|o| o.kind == ObjectKind::Crate && o.id == c.object)
            {
                o.pos = c.ground + Vec3::Y * height;
                if self.schema >= INVENTORY_VERSION && tick >= c.lands {
                    o.vel = Vec3::ZERO;
                }
            }
            if tick < c.lands {
                continue;
            }
            // First eligible rider wins. Full ammo leaves the crate for another rider.
            let mut detached = None;
            let collected = self.seats.values_mut().any(|s| {
                if s.r.hp <= 0
                    || s.r.dead != 0
                    || s.r.kit.foot_ticks != 0
                    || !c.within_reach(s.r.pos)
                {
                    return false;
                }
                if let Some(slot) = c.cargo.pickup(self.schema) {
                    return s
                        .r
                        .kit
                        .collect_at(slot, false, Balance::at(self.schema))
                        .is_some();
                }
                if let Some(g) = s.gear.as_mut()
                    && (g.gadget == Gadget::None || self.schema >= CRATE_WEAPONS_VERSION)
                {
                    let incoming = c.cargo.gadget();
                    // From v68 a second of the same stacks, up to three loads.
                    let stacks = self.schema >= crate::matchplay::WEAPONS_VERSION;
                    let full = incoming.uses() * if stacks { 3 } else { 1 };
                    if g.gadget == incoming && g.uses >= full {
                        return false;
                    }
                    if g.gadget != incoming {
                        detached = g.hook.take().map(|h| h.object);
                        g.uses = 0;
                    }
                    g.gadget = incoming;
                    g.uses = if stacks {
                        (g.uses + incoming.uses()).min(full)
                    } else {
                        incoming.uses()
                    };
                    return true;
                }
                false
            });
            if collected {
                if let Some(weapon) = c.cargo.weapon() {
                    let item = match weapon {
                        Weapon::Egg => Item::Egg,
                        Weapon::Seed => Item::Seed,
                        Weapon::Zap => Item::Zap,
                        _ => unreachable!(),
                    };
                    self.pickups[item as usize] += 1;
                }
                self.field.objects.retain(|o| {
                    Some(o.id) != detached && !(o.kind == ObjectKind::Crate && o.id == c.object)
                });
                taken.push(c.object);
                self.standings_changed = true;
            }
        }
        // The action: the biggest crowd, or everyone's middle.
        let riding: Vec<Vec3> = self
            .seats
            .values()
            .filter(|s| s.r.hp > 0 && s.r.dead == 0)
            .map(|s| s.r.pos)
            .collect();
        let action = self
            .crowd()
            .map(|c| c.0)
            .unwrap_or_else(|| riding.iter().copied().sum::<Vec3>() / riding.len().max(1) as f32);
        let mixed = self.crate_weapons();
        let all_sites = self.drop_sites();
        let state = self.breakaway.get_or_insert_default();
        state.crates.retain(|c| !taken.contains(&c.object));
        if state.next_drop == 0 {
            state.next_drop = started.max(1) + FIRST_DROP;
        }
        if tick < state.next_drop {
            return;
        }
        state.next_drop = tick + if mixed { WAVE_PERIOD } else { DROP_EVERY };
        let room = if mixed {
            8usize.saturating_sub(state.crates.len()).min(4)
        } else {
            MAX_CRATES.saturating_sub(state.crates.len()).min(2)
        };
        let drops = state.drops;
        if room == 0 {
            return;
        }
        let taken_sites: Vec<Vec3> = state.crates.iter().map(|c| c.ground).collect();
        let sites: Vec<Vec3> = all_sites
            .into_iter()
            .filter(|p| taken_sites.iter().all(|t| t.distance(*p) > 6.))
            .collect();
        let flat = |a: Vec3, b: Vec3| a.with_y(0.).distance(b.with_y(0.));
        let mut chosen: Vec<Vec3> = Vec::new();
        for _ in 0..room {
            let best = sites
                .iter()
                .filter(|p| chosen.iter().all(|c| c.distance(**p) > 6.))
                .max_by(|a, b| {
                    let score = |p: Vec3| {
                        let away = flat(p, action);
                        if mixed {
                            // Spread across the map and keep the previous wave in the spacing calculation.
                            let gap = chosen
                                .iter()
                                .chain(&taken_sites)
                                .map(|c| flat(p, *c))
                                .fold(150., f32::min);
                            return away.min(90.) + 1.5 * gap;
                        }
                        let apart = chosen.iter().map(|c| flat(p, *c)).fold(0., f32::max);
                        away + 0.6 * apart
                    };
                    score(**a).total_cmp(&score(**b))
                })
                .copied();
            if let Some(p) = best {
                chosen.push(p);
            }
        }
        for (n, ground) in chosen.into_iter().enumerate() {
            let roll = mix(self.seed, u64::from(drops), n as u64);
            let cargo = if mixed && n > 0 {
                // Rotate the weapon order so a given site does not always get the same pickup.
                CrateCargo(5 + ((self.seed % 3 + u64::from(drops) + n as u64 - 1) % 3) as u32)
            } else {
                CrateCargo(u32::from(Gadget::ALL[(roll % 4) as usize].code()))
            };
            let mut o = weapons::object(
                ObjectKind::Crate,
                0,
                ground + Vec3::Y * CRATE_DROP_HEIGHT,
                if self.schema >= INVENTORY_VERSION {
                    CRATE_DESCENT
                } else {
                    Vec3::ZERO
                },
                tick + if mixed {
                    2 * WAVE_PERIOD
                } else {
                    CRATE_FALL_TICKS + CRATE_LIFE
                },
            );
            o.yaw = cargo.0 as i16;
            self.field.add(o);
            let object = self.field.serial;
            let state = self.breakaway.get_or_insert_default();
            state.crates.push(CrateDrop {
                object,
                cargo,
                ground,
                lands: tick + CRATE_FALL_TICKS,
            });
        }
        let state = self.breakaway.get_or_insert_default();
        state.drops += 1;
    }

    /// Where a Breakaway bot rides: out of an EMP's reach, to a crate, at
    /// a rival to plant the egg, or away from an egg's holder.
    pub(super) fn bot_breakaway_goal(&self, id: u64, r: &Rider, skill: u32) -> Option<Vec3> {
        if !self.breakaway_on() || r.hp <= 0 || r.kit.foot_ticks > 0 {
            return None;
        }
        let state = self.breakaway.as_ref()?;
        let gear = self.seats.get(&id)?.gear?;
        if let Some(emp) = &state.emp
            && emp.rod != Some(id)
        {
            let offset = (r.pos - emp.centre).with_y(0.);
            if offset.length() < EMP_BLAST_RADIUS + 4. {
                // Rookies are often caught napping.
                let heard = skill > 0 || (emp.object + id as u32).is_multiple_of(2);
                if heard {
                    let out = offset.try_normalize().unwrap_or(Vec3::X);
                    return Some(r.pos + out * 30.);
                }
            }
        }
        if let Some(egg) = &state.egg {
            if egg.holder == id {
                // Pass it on: ride at the nearest rival.
                return self
                    .live_rivals(id)
                    .filter(|(other, _)| *other != egg.back_off.0)
                    .min_by(|a, b| {
                        a.1.pos
                            .distance_squared(r.pos)
                            .total_cmp(&b.1.pos.distance_squared(r.pos))
                    })
                    .map(|(_, o)| o.pos + o.vel * 0.3);
            }
            if let Some(h) = self.rider(egg.holder)
                && h.pos.distance(r.pos) < 14.
                && skill > 0
            {
                let away = (r.pos - h.pos).with_y(0.).normalize_or_zero();
                return Some(r.pos + away * 20.);
            }
        }
        if self.crate_weapons()
            && let Some(goal) = state
                .crates
                .iter()
                .filter(|c| c.lands <= self.tick_no + 2 * HZ)
                .filter(|c| {
                    let Some(slot) = c.cargo.pickup(self.schema) else {
                        return false;
                    };
                    !r.kit
                        .slots
                        .iter()
                        .any(|s| s.weapon == slot.weapon && s.ammo >= slot.ammo)
                })
                .map(|c| c.ground)
                .filter(|p| p.distance(r.pos) < 60. + 30. * skill as f32)
                .min_by(|a, b| {
                    a.distance_squared(r.pos)
                        .total_cmp(&b.distance_squared(r.pos))
                })
        {
            return Some(goal);
        }
        if gear.gadget == Gadget::Rod
            && let Some((centre, _, _)) = self.crowd()
        {
            return Some(centre);
        }
        if gear.gadget == Gadget::None {
            return state
                .crates
                .iter()
                .filter(|c| c.cargo.weapon().is_none() && c.lands <= self.tick_no + 2 * HZ)
                .map(|c| c.ground)
                .filter(|p| p.distance(r.pos) < 60. + 30. * skill as f32)
                .min_by(|a, b| {
                    a.distance_squared(r.pos)
                        .total_cmp(&b.distance_squared(r.pos))
                });
        }
        self.bot_wake_goal(id, r, skill)
    }

    /// The slipstream (v58): a Club or Pro bot with a rival running away
    /// ahead of it rides straight at them, into their wake and towards the
    /// redline, shooting them on the way.
    fn bot_wake_goal(&self, id: u64, r: &Rider, skill: u32) -> Option<Vec3> {
        if self.schema < ROUND_11_VERSION || skill == 0 || r.speed() < SLIPSTREAM_FROM {
            return None;
        }
        let line = r.vel.with_y(0.).normalize_or_zero();
        let reach = 30. + 15. * skill as f32;
        self.live_rivals(id)
            .filter_map(|(_, o)| {
                let speed = o.speed();
                if speed < SLIPSTREAM_FROM || (o.pos.y - r.pos.y).abs() > 3. {
                    return None;
                }
                let dir = o.vel.with_y(0.) / speed;
                let off = (o.pos - r.pos).with_y(0.);
                let distance = off.length();
                if !(2. ..reach).contains(&distance) {
                    return None;
                }
                let toward = off / distance;
                // Ahead of us, not so far off our line that turning in
                // throws the speed away, and running away from us.
                (toward.dot(line) > if skill > 1 { 0.2 } else { 0.5 } && dir.dot(toward) > 0.3)
                    .then_some((distance, o.pos))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|(_, at)| at)
    }

    /// Whether a Breakaway bot presses Use this tick.
    pub(super) fn bot_breakaway_use(&self, id: u64, r: &Rider, aim: Vec3) -> bool {
        if !self.breakaway_on() || r.hp <= 0 || r.kit.foot_ticks > 0 {
            return false;
        }
        let Some(gear) = self.seats.get(&id).and_then(|s| s.gear) else {
            return false;
        };
        if gear.using {
            // Let go first, so the next press counts.
            return gear.hook.is_some();
        }
        let tick = self.tick_no;
        let eye = r.eye();
        match gear.gadget {
            Gadget::None => false,
            Gadget::Lasso => {
                r.speed() >= LASSO_PLUCK_SPEED
                    && self.live_rivals(id).any(|(_, o)| {
                        let to = o.eye() - Vec3::Y * 0.4 - eye;
                        let d = to.length();
                        d < LASSO_RANGE - 4.
                            && aim.dot(to / d.max(0.01)) > LASSO_CONE
                            && !self.rules.map.occluded(eye, o.eye())
                    })
            }
            Gadget::Rod => {
                self.live_rivals(id)
                    .filter(|(_, o)| o.pos.distance(r.pos) < EMP_BLAST_RADIUS - 6.)
                    .count()
                    >= 2
            }
            Gadget::HotEgg => self
                .live_rivals(id)
                .any(|(_, o)| o.pos.distance(r.pos) < EGG_THROW - 1.),
            Gadget::Hook => {
                // Now and then, swing off something ahead at speed.
                r.speed() > 14.
                    && (tick / 30 + id as u32).is_multiple_of(9)
                    && self
                        .rules
                        .map
                        .trace(eye, aim * HOOK_RANGE, 0., 0.)
                        .is_some_and(|(t, _)| HOOK_RANGE * t > 10.)
            }
        }
    }
}

#[cfg(test)]
mod xl_tests {
    use super::*;

    #[test]
    fn coop_bank_routes_require_a_standard_club_or_pro_bot_field() {
        let rules = Rules {
            bots: 1,
            twists: Twists::STANDARD,
            ..Rules::default()
        };
        let sites = |r, version| Game::new_for_schema(r, 19, version).drop_sites();
        let baseline = sites(rules, REACTION_VERSION);
        assert_eq!(baseline.len(), 25);
        assert_eq!(
            sites(Rules { bots: 0, ..rules }, COOP_BANK_VERSION),
            baseline
        );
        let mut other = rules;
        for difficulty in [0, MIXED_FIELD, MIXED_HEAVY] {
            other.difficulty = difficulty;
            assert_eq!(sites(other, COOP_BANK_VERSION), baseline);
        }
        other = rules;
        other.mode = Mode::Teams;
        assert_eq!(sites(other, COOP_BANK_VERSION), baseline);
        other = rules;
        other.twists = Twists::STANDARD.with(Twists::JOUST, false);
        assert_eq!(sites(other, COOP_BANK_VERSION), baseline);
        other = rules;
        for difficulty in [1, 2] {
            other.difficulty = difficulty;
            let bank = sites(other, COOP_BANK_VERSION);
            assert_eq!(bank.len(), 29);
            for p in &bank[25..] {
                let start = *p + Vec3::Y * 0.15;
                assert!(rules.map.trace(start, Vec3::NEG_Y * 0.3, 0., 0.).is_some());
                assert!(
                    rules
                        .map
                        .trace(start, Vec3::Y * CRATE_DROP_HEIGHT, RADIUS, HEIGHT)
                        .is_none()
                );
            }
        }
    }

    #[test]
    fn coop_xl_has_four_clear_bank_drops() {
        let map = ArenaId::CoopXl;
        let game = Game::new(
            Rules {
                map,
                ..Rules::default()
            },
            1,
        );
        let sites = game.drop_sites();
        assert_eq!(sites.len(), 29);
        for p in &sites[25..] {
            assert!(p.x.abs() > ArenaId::Coop.half_width());
            let start = *p + Vec3::Y * 0.15;
            assert!(map.trace(start, Vec3::NEG_Y * 0.3, 0., 0.).is_some());
            assert!(
                map.trace(start, Vec3::Y * CRATE_DROP_HEIGHT, RADIUS, HEIGHT)
                    .is_none(),
                "{p:?}"
            );
        }
    }
}
