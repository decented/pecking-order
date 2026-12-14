//! The arcing Zap Cannon (v68). Held, it crackles in pulses that lengthen
//! with speed until it is one unbroken arc at a gallop, and reaches further.
//! It picks its own target, where you aim coming first.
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
    fn arc_clear(&self, from: Vec3, to: Vec3) -> bool {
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
