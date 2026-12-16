//! The arcing Zap Cannon (v68). Held, it crackles in pulses that lengthen
//! with speed until it is one unbroken arc at a gallop, and reaches further.
//! It picks its own target, where you aim coming first.
//!
//! Rules v71 ([`GOOSE_VERSION`]) make it the best weapon, and a dangerous
//! one:
//!
//! - From its target it chains on to the nearest mounted rival within
//!   [`ZAP_CHAIN_REACH`] of the last, never to a rider on foot, four riders
//!   at most, each link biting less ([`ZAP_CHAIN`]). The target itself may
//!   be on foot, to be finished as ever.
//! - With nobody in reach it arcs back into the shooter: a small bite
//!   ([`ZAP_SELF_BITE`]) and half as much heat again.
//! - Held, it heats; let go, it cools, fully in 3 s. At full heat it
//!   explodes and throws the shooter off the bird.
//! - It wears: a burst of a second or more is a use, a tap a tenth of one.
//!   Fresh it takes 8 s of holding to blow, then 6, 4 and 2 s
//!   ([`ZAP_STAGE_SECONDS`]). After that it is a wreck with one last burst of
//!   at most 2 s, and then it sputters out in hand. The wear rides in the
//!   slot's ammo ([`ZAP_LIFE`]), so a dropped cannon keeps it.
//! - Cycle twice within 0.4 s with it in hand and it is thrown away.
use super::*;

/// What one bite of the arc takes, and how often it bites while it holds.
pub const ZAP_BITE: i16 = 4;
pub const ZAP_EVERY: u32 = 6;
/// The reach standing still, and at a gallop, metres.
pub const ZAP_NEAR: f32 = 10.;
pub const ZAP_FAR: f32 = 26.;
/// A pulse starts this often when slow.
const PULSE: u32 = 30;
/// Within this cosine of the aim (about 15 degrees) a rival is aimed at.
const AIMED: f32 = 0.966;
/// How much nearer another rival must be to take the arc off its target, and
/// how close in range two count as the same distance.
const CLING: f32 = 4.;
const LEVEL: f32 = 2.5;

/// v71: how far the arc jumps on from one rider to the next, metres.
pub const ZAP_CHAIN_REACH: f32 = 12.;
/// v71: what each rider in the chain takes of a bite, the target first.
pub const ZAP_CHAIN: [f32; 4] = [1., 0.7, 0.5, 0.35];
/// v71: what the arc bites out of its own shooter when it has nobody else.
pub const ZAP_SELF_BITE: i16 = 1;
/// v71: what the cannon's explosion takes, on top of throwing the shooter.
pub const ZAP_BLAST_DAMAGE: i16 = 20;
/// v71: full heat, in units that divide evenly by every stage's hold.
pub const ZAP_HEAT_FULL: u16 = 2880;
/// v71: heat shed each tick the trigger is not held: full to cold in 3 s.
pub const ZAP_COOL: u16 = ZAP_HEAT_FULL / 180;
/// v71: seconds of holding from cold to explosion, fresh and then after one,
/// two and three uses.
pub const ZAP_STAGE_SECONDS: [u16; 4] = [8, 6, 4, 2];
/// v71: the wear stage of a wreck, past the last of [`ZAP_STAGE_SECONDS`].
pub const ZAP_WRECK: u8 = 4;
/// v71: a fresh cannon's slot ammo, in tenths of a use: ten a stage, so the
/// slot never runs dry before the wreck's last burst.
pub const ZAP_LIFE: u8 = 10 * ZAP_WRECK + 10;
/// v71: what a burst of [`ZAP_USE_TICKS`] or more takes off the slot. A
/// shorter tap takes one.
pub const ZAP_USE: u8 = 10;
pub const ZAP_USE_TICKS: u16 = 60;
/// v71: the longest last burst a wreck has in it, 2 s.
pub const ZAP_FINAL_TICKS: u16 = 120;
/// v71: a second Cycle press this soon after the first throws the cannon
/// away: 0.4 s.
pub const ZAP_DISCARD_TICKS: u32 = 24;

/// v71: the wear stage of a Zap Cannon slot holding `ammo`: 0 fresh, up to
/// [`ZAP_WRECK`].
pub fn zap_wear(ammo: u8) -> u8 {
    (ZAP_LIFE.saturating_sub(ammo) / ZAP_USE).min(ZAP_WRECK)
}

/// v71: heat gained each tick the trigger is held at wear stage `wear`, so
/// that a hold from cold explodes after that stage's seconds.
pub fn zap_rise(wear: u8) -> u16 {
    let seconds = ZAP_STAGE_SECONDS[usize::from(wear.min(ZAP_WRECK - 1))];
    ZAP_HEAT_FULL / (seconds * HZ as u16)
}

/// v71: what the `link`th rider of the chain takes from one bite, the
/// target being link 0.
pub fn zap_chain_damage(link: usize) -> i16 {
    ZAP_CHAIN
        .get(link)
        .map_or(0, |share| libm::roundf(f32::from(ZAP_BITE) * share) as i16)
}

/// v71: the chain from the arc's target on. From `first`, each link jumps
/// to the nearest of `riders` (id and where the arc lands on them) within
/// [`ZAP_CHAIN_REACH`] of the one before that `clear` lets it reach, up to
/// [`ZAP_CHAIN`]'s length in all. The result starts with `first`. The game
/// passes only mounted rivals; a client draws the same chain from what it
/// sees.
pub fn zap_chain(
    first: (u64, Vec3),
    riders: &[(u64, Vec3)],
    mut clear: impl FnMut(Vec3, Vec3) -> bool,
) -> Vec<(u64, Vec3)> {
    let mut chain = vec![first];
    while chain.len() < ZAP_CHAIN.len() {
        let from = chain[chain.len() - 1].1;
        let next = riders
            .iter()
            .filter(|(id, _)| chain.iter().all(|c| c.0 != *id))
            .map(|&(id, at)| (id, at, at.distance(from)))
            .filter(|c| c.2 <= ZAP_CHAIN_REACH)
            .filter(|c| clear(from, c.1))
            .min_by(|a, b| a.2.total_cmp(&b.2).then(a.0.cmp(&b.0)));
        let Some((id, at, _)) = next else {
            break;
        };
        chain.push((id, at));
    }
    chain
}

/// v71: a Zap Cannon's heat and wear as every client sees it, packed into
/// [`crate::Loadout::charge`] (and so [`crate::Remote::charge`]) while the
/// cannon is in hand: heat in 32 steps in bits 0-4, the wear stage above.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct ZapGauge {
    /// Heat, 0 to 31 (full).
    pub heat: u8,
    /// Wear stage, 0 fresh to [`ZAP_WRECK`].
    pub wear: u8,
}
impl ZapGauge {
    pub fn pack(self) -> u8 {
        self.heat.min(31) | self.wear.min(7) << 5
    }
    pub fn unpack(byte: u8) -> Self {
        Self {
            heat: byte & 31,
            wear: byte >> 5,
        }
    }
    /// The gauge of a held weapon under rules `version`, from its charge
    /// byte: `None` unless it is a Zap Cannon under rules that heat it.
    pub fn of(version: u8, held: Weapon, charge: u8) -> Option<Self> {
        (version >= GOOSE_VERSION && held == Weapon::Zap).then(|| Self::unpack(charge))
    }
    /// Heat from 0 (cold) to 1 (about to blow).
    pub fn heat(self) -> f32 {
        f32::from(self.heat.min(31)) / 31.
    }
    /// Seconds of holding from cold before it blows at this wear, or
    /// `None` for a wreck, which sputters out instead.
    pub fn hold_seconds(self) -> Option<u16> {
        ZAP_STAGE_SECONDS.get(usize::from(self.wear)).copied()
    }
    fn of_heat(heat: u16, wear: u8) -> Self {
        let full = u32::from(ZAP_HEAT_FULL);
        Self {
            heat: ((u32::from(heat) * 31).div_ceil(full)).min(31) as u8,
            wear,
        }
    }
}

/// v71: how a Zap Cannon left its rider, carried in the wreck's yaw (bits
/// 0-1) with its wear stage (bits 2-4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZapWreck {
    /// Thrown away with a double press of Cycle: tossed aside, a clatter.
    Thrown,
    /// The wreck's last burst spent: it sputtered out and was dropped.
    Sputtered,
    /// It blew up in the rider's hands.
    Exploded,
}
impl ZapWreck {
    pub fn yaw(self, wear: u8) -> i16 {
        self as i16 | i16::from(wear.min(7)) << 2
    }
    /// How it went, and its wear, from a [`crate::ObjectKind::ZapWreck`]'s yaw.
    pub fn from_yaw(yaw: i16) -> (Self, u8) {
        let how = match yaw & 3 {
            1 => Self::Sputtered,
            2 => Self::Exploded,
            _ => Self::Thrown,
        };
        (how, (yaw >> 2 & 7) as u8)
    }
}
/// v71: how long a wreck lies on the ground, smoking.
pub const ZAP_WRECK_TICKS: u32 = 4 * HZ;

/// v71: a rider's Zap Cannon, besides the wear its slot carries.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct ZapHeat {
    /// Out of [`ZAP_HEAT_FULL`].
    pub heat: u16,
    /// Ticks the trigger has been held in this burst, 0 when not firing.
    pub burst: u16,
    /// The seat number the arc has hold of, as `charge` was before v71.
    pub target: u8,
    /// The slot a Cycle press last took the cannon out of hand from, and the
    /// tick of that press: 0 when none.
    pub cycled_slot: u8,
    pub cycled: u32,
}

/// How far through the speed range a rider is, to a gallop.
fn pace(speed: f32) -> f32 {
    (speed / movement::GALLOP_SPEED).clamp(0., 1.)
}

/// Whether the arc is crackling this tick.
pub fn zap_live(speed: f32, tick: u32) -> bool {
    tick % PULSE < 8 + (22. * pace(speed)) as u32
}

/// How far the arc reaches at `speed`.
pub fn zap_reach(speed: f32) -> f32 {
    ZAP_NEAR + (ZAP_FAR - ZAP_NEAR) * pace(speed)
}

/// Where the arc can come down on a rider.
fn chest(r: &Rider) -> Vec3 {
    r.pos + Vec3::Y * 1.3
}

impl Game {
    /// The arc may hop over low cover, so it needs one of two clear paths:
    /// straight, or up and down again.
    pub(super) fn arc_clear(&self, from: Vec3, to: Vec3) -> bool {
        let map = self.rules.map;
        let over = from.lerp(to, 0.5) + Vec3::Y * 2.5;
        // Something that moves is in the way as a wall is.
        let shut = |a: Vec3, b: Vec3| {
            map.occluded(a, b) || crate::movers::shields(map, self.tick_no, a, b)
        };
        !shut(from, to) || !shut(from, over) && !shut(over, to)
    }

    /// One tick of `id`'s arc, fired from `eye` while aiming along `aim`.
    pub(super) fn zap_arc(&mut self, id: u64, eye: Vec3, aim: Vec3) {
        if self.schema >= GOOSE_VERSION && self.seats.get(&id).is_some_and(|s| s.zap.is_some()) {
            self.zap_chain_arc(id, eye, aim);
            return;
        }
        let Some(shooter) = self.rider(id) else {
            return;
        };
        let reach = zap_reach(shooter.speed());
        let ahead = aim.with_y(0.).normalize_or_zero();
        // (seat number, id, distance, how squarely aimed at)
        let near: Vec<(u8, u64, f32, f32)> = self
            .seats
            .iter()
            .enumerate()
            .filter(|&(_, (&other, s))| {
                other != id
                    && s.r.hp > 0
                    && s.r.dead == 0
                    && !self.allies(id, other)
                    && !self.shielded(&s.r)
            })
            .filter_map(|(n, (&other, s))| {
                let to = chest(&s.r) - eye;
                let distance = to.length();
                let facing = ahead.dot(to.with_y(0.).normalize_or_zero());
                (distance <= reach && self.arc_clear(eye, chest(&s.r))).then_some((
                    n.min(254) as u8 + 1,
                    other,
                    distance,
                    facing,
                ))
            })
            .collect();
        let aimed = near
            .iter()
            .filter(|c| c.3 >= AIMED)
            .max_by(|a, b| a.3.total_cmp(&b.3));
        let closest = near.iter().map(|c| c.2).fold(f32::MAX, f32::min);
        let held = shooter.kit.charge;
        let target = aimed
            .or_else(|| near.iter().find(|c| c.0 == held && c.2 <= closest + CLING))
            .or_else(|| {
                near.iter()
                    .filter(|c| c.2 <= closest + LEVEL)
                    .max_by(|a, b| a.3.total_cmp(&b.3))
            })
            .copied();
        let end = target
            .and_then(|c| self.rider(c.1))
            .map_or(eye + aim * reach * 0.4, |r| chest(&r));
        let tick = self.tick_no;
        let bites = target.is_some() && tick.is_multiple_of(ZAP_EVERY);
        if let Some(seat) = self.seats.get_mut(&id) {
            let r = &mut seat.r;
            r.beam = end;
            r.kit.charge = target.map_or(0, |c| c.0);
            if bites && r.kit.selected > 0 {
                let slot = &mut r.kit.slots[(r.kit.selected - 1) as usize];
                slot.ammo = slot.ammo.saturating_sub(1);
                if slot.ammo == 0 {
                    *slot = Slot::default();
                    r.kit.selected = 0;
                    r.kit.charge = 0;
                }
            }
        }
        if bites && let Some(c) = target {
            self.damage(id, c.1, ZAP_BITE, false, Weapon::Zap, eye, false);
        }
    }
}

impl Game {
    /// One tick of `id`'s arc under v71: chained on through mounted riders,
    /// and back into the shooter when there is nobody to take it.
    fn zap_chain_arc(&mut self, id: u64, eye: Vec3, aim: Vec3) {
        let Some(seat) = self.seats.get(&id) else {
            return;
        };
        let shooter = seat.r;
        let held = seat.zap.unwrap_or_default().target;
        let reach = zap_reach(shooter.speed());
        let ahead = aim.with_y(0.).normalize_or_zero();
        // (seat number, id, where the arc lands, mounted) of every rival.
        let rivals: Vec<(u8, u64, Vec3, bool)> = self
            .seats
            .iter()
            .enumerate()
            .filter(|&(_, (&other, s))| {
                other != id
                    && s.r.hp > 0
                    && s.r.dead == 0
                    && !self.allies(id, other)
                    && !self.shielded(&s.r)
            })
            .map(|(n, (&other, s))| {
                let mounted = s.r.kit.foot_ticks == 0;
                (n.min(254) as u8 + 1, other, chest(&s.r), mounted)
            })
            .collect();
        // (seat number, id, distance, how squarely aimed at)
        let near: Vec<(u8, u64, f32, f32)> = rivals
            .iter()
            .filter_map(|&(n, other, at, _)| {
                let to = at - eye;
                let distance = to.length();
                let facing = ahead.dot(to.with_y(0.).normalize_or_zero());
                (distance <= reach && self.arc_clear(eye, at))
                    .then_some((n, other, distance, facing))
            })
            .collect();
        let aimed = near
            .iter()
            .filter(|c| c.3 >= AIMED)
            .max_by(|a, b| a.3.total_cmp(&b.3));
        let closest = near.iter().map(|c| c.2).fold(f32::MAX, f32::min);
        let target = aimed
            .or_else(|| near.iter().find(|c| c.0 == held && c.2 <= closest + CLING))
            .or_else(|| {
                near.iter()
                    .filter(|c| c.2 <= closest + LEVEL)
                    .max_by(|a, b| a.3.total_cmp(&b.3))
            })
            .copied();
        // The beam takes its target, mounted or not; the chain jumps on only
        // to riders in the saddle.
        let chain = target.map(|c| {
            let first = rivals.iter().find(|m| m.1 == c.1).map_or(eye, |m| m.2);
            let others: Vec<(u64, Vec3)> = rivals
                .iter()
                .filter(|m| m.1 != c.1 && m.3)
                .map(|m| (m.1, m.2))
                .collect();
            zap_chain((c.1, first), &others, |a, b| self.arc_clear(a, b))
        });
        let bites = self.tick_no.is_multiple_of(ZAP_EVERY);
        if let Some(seat) = self.seats.get_mut(&id) {
            let wear = seat
                .r
                .kit
                .slots
                .get(usize::from(seat.r.kit.selected.max(1) - 1))
                .map_or(0, |slot| zap_wear(slot.ammo));
            let z = seat.zap.get_or_insert_default();
            z.target = target.map_or(0, |c| c.0);
            match &chain {
                Some(chain) => seat.r.beam = chain[0].1,
                None => {
                    // Nobody to take it: it curls back into the shooter.
                    seat.r.beam = chest(&seat.r);
                    z.heat = (z.heat + zap_rise(wear) / 2).min(ZAP_HEAT_FULL);
                }
            }
        }
        if !bites {
            return;
        }
        match chain {
            Some(chain) => {
                for (link, &(other, _)) in chain.iter().enumerate() {
                    let from = if link == 0 { eye } else { chain[link - 1].1 };
                    self.damage(
                        id,
                        other,
                        zap_chain_damage(link),
                        false,
                        Weapon::Zap,
                        from,
                        false,
                    );
                }
            }
            None => self.damage(id, id, ZAP_SELF_BITE, false, Weapon::Zap, eye, false),
        }
    }

    /// v71: a Cycle press by `id` that may throw the Zap Cannon away. Call
    /// after the press has changed the selection, with the selection and the
    /// weapon in hand from before it. The first press takes the cannon out
    /// of hand as ever; a second within [`ZAP_DISCARD_TICKS`] throws it,
    /// leaving the selection where the first press put it.
    pub(super) fn zap_cycle(&mut self, id: u64, before: u8, was: Weapon) {
        let tick = self.tick_no;
        let Some(seat) = self.seats.get_mut(&id) else {
            return;
        };
        let Some(z) = &mut seat.zap else {
            return;
        };
        if was == Weapon::Zap {
            z.cycled = tick.max(1);
            z.cycled_slot = before;
            return;
        }
        let slot = usize::from(z.cycled_slot);
        let thrown = z.cycled != 0
            && tick.saturating_sub(z.cycled) <= ZAP_DISCARD_TICKS
            && (1..=seat.r.kit.slots.len()).contains(&slot)
            && seat.r.kit.slots[slot - 1].weapon == Weapon::Zap
            && seat.r.kit.slots[slot - 1].ammo > 0;
        z.cycled = 0;
        if thrown {
            seat.r.kit.selected = before;
            self.zap_gone(id, slot - 1, ZapWreck::Thrown);
        }
    }

    /// v71: the Zap Cannon in slot `index` of `id` is gone, and how.
    fn zap_gone(&mut self, id: u64, index: usize, how: ZapWreck) {
        let tick = self.tick_no;
        let map = self.rules.map;
        let Some(seat) = self.seats.get_mut(&id) else {
            return;
        };
        let r = &mut seat.r;
        let wear = zap_wear(r.kit.slots[index].ammo);
        r.kit.slots[index] = Slot::default();
        if usize::from(r.kit.selected) == index + 1 {
            r.kit.selected = 0;
            r.kit.charge = 0;
        }
        if let Some(z) = &mut seat.zap {
            *z = ZapHeat::default();
        }
        let angle = f32::from(r.yaw) / 10430.378;
        let right = Vec3::new(libm::cosf(angle), 0., -libm::sinf(angle));
        let (from, toss) = match how {
            // Tossed off to the side and behind.
            ZapWreck::Thrown => (r.pos, right * 2.5 - r.vel.with_y(0.) * 0.15),
            _ => (r.pos, Vec3::ZERO),
        };
        let at = from + toss + Vec3::Y * 1.;
        let floor = map
            .trace(at, Vec3::NEG_Y * 48., 0., 0.)
            .map_or(r.pos, |(t, _)| at + Vec3::Y * (0.05 - 48. * t));
        let floor = if map.occluded(r.pos + Vec3::Y, at) {
            r.pos
        } else {
            floor
        };
        let mut wreck = weapons::object(
            ObjectKind::ZapWreck,
            id,
            floor,
            (floor - r.pos) / 0.4 + Vec3::Y * 4.,
            tick + ZAP_WRECK_TICKS,
        );
        wreck.yaw = how.yaw(wear);
        self.field.add(wreck);
        if how == ZapWreck::Exploded {
            let pos = self.rider(id).map_or(floor, |r| r.pos);
            self.damage(id, id, ZAP_BLAST_DAMAGE, true, Weapon::Zap, pos, false);
            // The feed: "<name>'s Zap Cannon went BANG".
            if let Some(r) = self.rider(id) {
                self.feed
                    .push(crate::KillRecord::backfire(self.tick_no, (id, &r)));
            }
        }
    }

    /// v71, once a tick after every shot: each Zap Cannon heats while its
    /// trigger is held (`firing` lists who held it with the cannon in hand)
    /// and cools when not, counts a burst towards its wear when it ends, and
    /// explodes at full heat or, a wreck, sputters out after its last burst.
    pub(super) fn zap_upkeep(&mut self, firing: &[u64]) {
        if self.schema < GOOSE_VERSION {
            return;
        }
        let ids: Vec<u64> = self.seats.keys().copied().collect();
        for id in ids {
            let Some(seat) = self.seats.get_mut(&id) else {
                continue;
            };
            let Some(z) = &mut seat.zap else {
                continue;
            };
            let r = &mut seat.r;
            let Some(index) = r
                .kit
                .slots
                .iter()
                .position(|s| s.weapon == Weapon::Zap && s.ammo > 0)
            else {
                *z = ZapHeat {
                    cycled: z.cycled,
                    cycled_slot: z.cycled_slot,
                    ..Default::default()
                };
                continue;
            };
            let in_hand = usize::from(r.kit.selected) == index + 1;
            let slot = &mut r.kit.slots[index];
            let wear = zap_wear(slot.ammo);
            let mut gone = None;
            if in_hand && firing.contains(&id) && r.hp > 0 && r.dead == 0 {
                z.burst = z.burst.saturating_add(1);
                z.heat = (z.heat + zap_rise(wear)).min(ZAP_HEAT_FULL);
                if wear >= ZAP_WRECK {
                    if z.burst >= ZAP_FINAL_TICKS {
                        gone = Some(ZapWreck::Sputtered);
                    }
                } else if z.heat >= ZAP_HEAT_FULL {
                    gone = Some(ZapWreck::Exploded);
                }
            } else {
                if z.burst > 0 {
                    if wear >= ZAP_WRECK {
                        gone = Some(ZapWreck::Sputtered);
                    } else {
                        let used = if z.burst >= ZAP_USE_TICKS { ZAP_USE } else { 1 };
                        slot.ammo = slot.ammo.saturating_sub(used).max(1);
                    }
                    z.burst = 0;
                }
                z.heat = z.heat.saturating_sub(ZAP_COOL);
            }
            if gone.is_none() && in_hand {
                r.kit.charge = ZapGauge::of_heat(z.heat, zap_wear(slot.ammo)).pack();
            }
            if let Some(how) = gone {
                self.zap_gone(id, index, how);
            }
        }
    }
}
