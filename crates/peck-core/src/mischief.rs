//! Mischief (v45, under Nobody dies): what a rider on foot can do to get back
//! to a bird, and what a rival can do to their bird meanwhile.
//!
//! - **Honk** (one button). Mounted, it scares every rival's loose bird within
//!   [`HONK_RANGE`] into bolting away. On foot, it is a whistle: your own loose
//!   bird turns and trots toward you for a moment.
//! - **Dive**: once per throw, slide on foot to lunge the last few metres.
//! - A shot, an egg or a close gallop past scares a loose bird the same way.
//!   Each scare of the same bird runs shorter than the one before, and a
//!   bird already sprinting back at the seven-second cap can't be scared.
//! - **Any saddle** ([`Twists::ANY_SADDLE`]) lets a rider on foot take any
//!   loose bird; see `interact`.
use super::*;

/// The first rules version with honk, whistle, dive and scare fatigue.
pub const MISCHIEF_VERSION: u8 = 45;
/// The honk button. In practice the same bit retries the movement course.
pub const HONK: u8 = 16;
pub const HONK_RANGE: f32 = 16.;
/// From v45, how long after the cap a bird that still hasn't reached its
/// rider is placed beside them.
pub const STRANDED_TICKS: u16 = 90;
/// From v51 a stranded bird is set down once, beside its rider. Before, it
/// was put on the rider every tick until they mounted, and the two bodies
/// shoved the rider across the arena at about 78 m/s.
pub const STRANDED_BESIDE_VERSION: u8 = 51;
/// How far from the rider a stranded bird is set down: clear of their body
/// (0.86 + 0.48 m) and inside mounting reach (2.24 m).
const BESIDE: f32 = 1.6;
/// A bird's body radius, as rider contact uses it.
const BIRD_RADIUS: f32 = 0.86;

/// Where to set a stranded bird down beside rider `r`: the first spot round
/// them, right side first, with a clear path from the rider, within mounting
/// reach and clear of every other body (`others`: position and radius). None
/// if there's no room yet; the bird then waits a tick and tries again.
pub(super) fn beside(map: ArenaId, r: &Rider, others: &[(Vec3, f32)]) -> Option<Vec3> {
    let ahead = Input {
        yaw: r.yaw,
        ..Default::default()
    }
    .direction()
    .with_y(0.)
    .try_normalize()
    .unwrap_or(Vec3::Z);
    let right = Vec3::new(ahead.z, 0., -ahead.x);
    let start = r.pos + Vec3::Y * 0.015;
    let diagonal = std::f32::consts::FRAC_1_SQRT_2;
    [
        right,
        -right,
        -ahead,
        (right - ahead) * diagonal,
        (-right - ahead) * diagonal,
        ahead,
        (right + ahead) * diagonal,
        (-right + ahead) * diagonal,
    ]
    .into_iter()
    .flat_map(|side| [side * BESIDE, side * (BESIDE + 0.35)])
    .map(|step| r.pos + step)
    .find(|&spot| {
        map.trace(start, spot - r.pos, RADIUS, HEIGHT).is_none()
            && map.can_mount(r, spot)
            && others.iter().all(|&(at, radius)| {
                (at - spot).with_y(0.).length() > BIRD_RADIUS + radius + 0.05
                    || (at.y - spot.y).abs() > 2.2
            })
    })
}
const HONK_COOLDOWN: u32 = HZ * 3 / 2;
const WHISTLE_COOLDOWN: u32 = 2 * HZ;
const WHISTLE_TICKS: u8 = 30;
/// How long a rider's honk shows on their rivals' screens.
pub const HONK_SHOWN_TICKS: u32 = 20;
const GALLOP_SCARE_SPEED: f32 = 16.;
const GALLOP_SCARE_RANGE: f32 = 5.;
const DIVE_SPEED: f32 = 9.;
const DIVE_LIFT: f32 = 3.;

#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Mischief {
    /// Honk held on the last tick, so a held button honks once.
    held: bool,
    /// The tick the next honk or whistle is allowed.
    ready: u32,
    /// The last honk or whistle.
    pub honked: u32,
    /// The dive has been used since this rider was thrown.
    dove: bool,
    /// How often this rider's loose bird has been scared since they were thrown.
    scares: u8,
}

impl Game {
    pub(crate) fn mischief_on(&self) -> bool {
        self.schema >= MISCHIEF_VERSION
            && !self.rules.practice
            && self.twists.is_some_and(Twists::nobody_dies)
    }

    /// Whether `id` honked or whistled in the last [`HONK_SHOWN_TICKS`].
    pub fn honking(&self, id: u64) -> bool {
        self.seats
            .get(&id)
            .and_then(|s| s.mischief)
            .is_some_and(|m| {
                m.honked > 0 && self.tick_no.saturating_sub(m.honked) < HONK_SHOWN_TICKS
            })
    }

    /// How often `id`'s loose bird has been scared since they were thrown.
    pub fn bird_scares(&self, id: u64) -> u8 {
        self.seats
            .get(&id)
            .and_then(|s| s.mischief)
            .map_or(0, |m| m.scares)
    }

    /// Loose birds in the arena, including any sprinting back to a rider.
    pub fn loose_birds(&self) -> usize {
        self.field
            .objects
            .iter()
            .filter(|o| o.kind.is_bird())
            .count()
    }

    /// Honks, whistles, dives and gallop scares for this tick, before riders
    /// reach for a saddle.
    pub(super) fn mischief(&mut self) {
        if !self.mischief_on() {
            return;
        }
        let tick = self.tick_no;
        let ids: Vec<u64> = self.seats.keys().copied().collect();
        for id in ids {
            let seat = &self.seats[&id];
            let (r, input) = (seat.r, seat.last);
            let Some(mut m) = seat.mischief else { continue };
            if r.hp <= 0 {
                continue;
            }
            let on_foot = r.kit.foot_ticks > 0;
            if !on_foot {
                m.dove = false;
                m.scares = 0;
            }
            let pressed = input.buttons & HONK != 0;
            let honk = pressed && !m.held && tick >= m.ready;
            m.held = pressed;
            if honk && on_foot {
                // Whistle: the bird turns and trots over.
                if let Some(bird) = self.field.objects.iter_mut().find(|o| {
                    o.owner == id && o.kind == ObjectKind::Bird && o.pos.distance(r.pos) > 2.5
                }) {
                    whistle(bird, r.pos);
                }
                m.ready = tick + WHISTLE_COOLDOWN;
                m.honked = tick;
            } else if honk {
                let scared: Vec<(u32, Vec3)> = self
                    .field
                    .objects
                    .iter()
                    .filter(|o| {
                        o.kind == ObjectKind::Bird
                            && o.owner != id
                            && !self.allies(id, o.owner)
                            && o.pos.distance_squared(r.pos) < HONK_RANGE * HONK_RANGE
                    })
                    .map(|o| (o.id, o.pos - r.pos))
                    .collect();
                for (bird, away) in scared {
                    self.scare(bird, away);
                }
                m.ready = tick + HONK_COOLDOWN;
                m.honked = tick;
            }
            if !on_foot && r.speed() >= GALLOP_SCARE_SPEED {
                let passed: Vec<(u32, Vec3)> = self
                    .field
                    .objects
                    .iter()
                    .filter(|o| {
                        o.kind == ObjectKind::Bird
                            && o.ammo == 0
                            && o.owner != id
                            && !self.allies(id, o.owner)
                            && o.pos.distance_squared(r.pos)
                                < GALLOP_SCARE_RANGE * GALLOP_SCARE_RANGE
                    })
                    .map(|o| (o.id, o.pos - r.pos))
                    .collect();
                for (bird, away) in passed {
                    self.scare(bird, away);
                }
            }
            let seat = self.seats.get_mut(&id).unwrap();
            if on_foot
                && !m.dove
                && input.buttons & SLIDE != 0
                && seat.r.grounded
                && seat.r.kit.foot_ticks > 10
            {
                let ahead = Input {
                    yaw: seat.r.yaw,
                    ..Default::default()
                }
                .direction()
                .with_y(0.)
                .normalize_or_zero();
                seat.r.vel = ahead * DIVE_SPEED + Vec3::Y * DIVE_LIFT;
                seat.r.grounded = false;
                m.dove = true;
            }
            // A scare above may have counted against this rider's own bird.
            let current = seat.mischief.unwrap_or_default();
            m.scares = if on_foot { current.scares } else { 0 };
            seat.mischief = Some(m);
        }
    }

    /// Scare a loose bird away along `direction`. From v45 under Nobody dies,
    /// each scare of the same rider's bird runs shorter, and a bird sprinting
    /// back at the cap ignores it.
    pub(crate) fn scare(&mut self, bird_id: u32, direction: Vec3) {
        let map = (self.schema >= 26).then_some(self.rules.map);
        let fatigue = self.mischief_on();
        let Some(bird) = self.field.objects.iter_mut().find(|o| o.id == bird_id) else {
            return;
        };
        if !fatigue {
            companion::spook(bird, direction, map);
            return;
        }
        if bird.kind != ObjectKind::Bird {
            return;
        }
        let Some(m) = self
            .seats
            .get_mut(&bird.owner)
            .and_then(|s| s.mischief.as_mut())
        else {
            companion::spook(bird, direction, map);
            return;
        };
        companion::spook(bird, direction, map);
        bird.ammo = fatigued(m.scares);
        m.scares = m.scares.saturating_add(1);
    }
}

/// Flee ticks for a bird's next scare: 34, 22, 17, 13, 11 … never below 6.
pub(crate) fn fatigued(scares: u8) -> u8 {
    (u32::from(BIRD_FLEE_TICKS) * 2 / (2 + u32::from(scares))).max(6) as u8
}

fn whistle(bird: &mut MovingObject, to: Vec3) {
    bird.launch = (to - bird.pos).with_y(0.).normalize_or_zero();
    bird.ammo = WHISTLE_TICKS;
}
