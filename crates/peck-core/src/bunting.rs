//! Bunting (v49, with Nobody dies): the first trap.
//!
//! - **The kit.** A mounted rider without one picks it up from any pad.
//! - **Setting it.** Press Use in the saddle: a line of bunting is strung
//!   between two posts [`LINE_AHEAD`] metres ahead, square across the
//!   rider's heading, [`ROPE_HEIGHT`] metres up. One live line a rider,
//!   gone after [`LINE_TICKS`] or one catch.
//! - **The catch.** The bird runs under, the rider doesn't: a mounted rider
//!   who crosses the line with the rope at body height is thrown, and its
//!   setter earns the knock-off. It catches its owner too.
//! - **The dodges** are moves the game already teaches: a belly slide goes
//!   under, a well-timed hop goes over, and the posts can be ridden round.
//! - **Fairness.** Riders within [`FAIR_WARNING`] metres when the line went
//!   up can't be caught by it. It can't be set near a rider on foot or
//!   shielded. A laser, a peck or an egg blast cuts it down.
use super::*;

/// The first rules version with [`Twists::BUNTING`].
pub const BUNTING_VERSION: u8 = 49;
/// How far ahead of its setter a line goes up.
pub const LINE_AHEAD: f32 = 9.;
/// Half the distance between the posts.
pub const HALF_SPAN: f32 = 5.;
/// The rope's height above the ground: a mounted rider's chest.
pub const ROPE_HEIGHT: f32 = 2.4;
/// A line comes down after thirty seconds.
pub const LINE_TICKS: u32 = 30 * HZ;
/// A rider this close when a line went up can't be caught by it: at full
/// speed, a little under a second's warning.
pub const FAIR_WARNING: f32 = 30.;
/// No line within this distance of a rider on foot or shielded.
const CLEAR_OF_HELPLESS: f32 = 15.;
/// The rope catches a rider whose feet are this far below it, or less far:
/// only the top of a hop, or a flap, carries a rider over.
const BODY: (f32, f32) = (0.95, 3.3);

/// A rider's bunting.
#[derive(Clone, Copy, Default, Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Kit {
    /// Carrying a kit.
    pub held: bool,
    /// Use was down last tick.
    using: bool,
    /// Lines set, riders caught and lines crossed safely this match.
    pub set: u16,
    pub catches: u16,
    pub caught: u16,
    pub dodged: u16,
}

/// A line of bunting.
#[derive(Clone, Serialize, Deserialize, Debug, PartialEq)]
pub(crate) struct Line {
    /// The field object that shows it.
    object: u32,
    owner: u64,
    a: Vec3,
    b: Vec3,
    /// The rope's height.
    rope: f32,
    /// Riders too close when it went up, and their distance then.
    immune: Vec<u64>,
    /// Where each rider was when it went up, for the probe.
    #[serde(skip)]
    distances: Vec<(u64, f32)>,
}

/// One crossing, for the design probe.
#[derive(Clone, Copy, Debug)]
pub struct Crossing {
    pub rider: u64,
    pub caught: bool,
    /// How far the rider was from the line when it went up.
    pub distance_at_set: f32,
}

impl Game {
    pub(crate) fn bunting_on(&self) -> bool {
        self.schema >= BUNTING_VERSION
            && !self.rules.practice
            && self.twists.is_some_and(Twists::bunting)
    }

    /// `id` carries a bunting kit.
    pub fn has_bunting(&self, id: u64) -> bool {
        self.seats
            .get(&id)
            .and_then(|s| s.bunting)
            .is_some_and(|k| k.held)
    }

    /// `id`'s line, if one is up.
    pub(super) fn line_of(&self, id: u64) -> Option<&Line> {
        self.lines.as_ref()?.iter().find(|l| l.owner == id)
    }

    /// Lines set, riders caught by them, times caught and lines crossed
    /// safely, for `id` this match.
    pub fn bunting_record(&self, id: u64) -> (u16, u16, u16, u16) {
        self.seats
            .get(&id)
            .and_then(|s| s.bunting)
            .map_or((0, 0, 0, 0), |k| (k.set, k.catches, k.caught, k.dodged))
    }

    /// The crossings since the last call, for the design probe.
    pub fn take_crossings(&mut self) -> Vec<Crossing> {
        std::mem::take(&mut self.crossings)
    }

    /// Where a line set by `r` now would go: its posts and rope height.
    fn place(&self, r: &Rider) -> Option<(Vec3, Vec3, f32)> {
        let (x, z) = (f32::from(r.yaw) / 10430.378).sin_cos();
        let ahead = Vec3::new(x, 0., z);
        let across = Vec3::new(z, 0., -x);
        let map = self.rules.map;
        let ground = |at: Vec3| {
            map.trace(at + Vec3::Y * 1.5, Vec3::NEG_Y * 6., 0., 0.)
                .map(|(t, _)| at.y + 1.5 - 6. * t)
        };
        let centre = r.pos + ahead * LINE_AHEAD;
        let floor = ground(centre)?;
        let centre = centre.with_y(floor);
        let rope = Vec3::Y * ROPE_HEIGHT;
        let (a, b) = (centre - across * HALF_SPAN, centre + across * HALF_SPAN);
        let (a, b) = (a.with_y(ground(a)?), b.with_y(ground(b)?));
        let level = (a.y - floor).abs() < 1. && (b.y - floor).abs() < 1.;
        let clear = !map.occluded(r.eye(), centre + rope)
            && !map.occluded(centre + rope, a + rope)
            && !map.occluded(centre + rope, b + rope);
        (level && clear).then_some((a, b, floor + ROPE_HEIGHT))
    }

    /// Set and catch: after movement, remounts and the joust.
    pub(super) fn string_bunting(&mut self) {
        if !self.bunting_on() {
            return;
        }
        let tick = self.tick_no;
        // Lines whose object expired or was cut come down.
        let live: Vec<u32> = self
            .field
            .objects
            .iter()
            .filter(|o| o.kind == ObjectKind::Bunting)
            .map(|o| o.id)
            .collect();
        if let Some(lines) = &mut self.lines {
            lines.retain(|l| live.contains(&l.object));
        }
        // Setting: Use pressed in the saddle with a kit, clear of helpless
        // riders and with nothing of the setter's still up.
        let ids: Vec<u64> = self.seats.keys().copied().collect();
        for id in ids {
            let seat = &self.seats[&id];
            let Some(mut kit) = seat.bunting else {
                continue;
            };
            let using = seat.last.buttons & USE != 0;
            let pressed = using && !kit.using;
            kit.using = using;
            let r = seat.r;
            let mut set = None;
            if pressed
                && kit.held
                && r.hp > 0
                && r.kit.foot_ticks == 0
                && self.line_of(id).is_none()
                && let Some((a, b, rope)) = self.place(&r)
            {
                let centre = (a + b) * 0.5;
                let helpless = self.seats.values().any(|s| {
                    s.r.hp > 0
                        && (s.r.kit.foot_ticks > 0 || self.shielded(&s.r))
                        && s.r.pos.distance(centre) < CLEAR_OF_HELPLESS
                });
                if !helpless {
                    set = Some((a, b, rope));
                }
            }
            if let Some((a, b, rope)) = set {
                kit.held = false;
                kit.set = kit.set.saturating_add(1);
                let centre = (a + b) * 0.5;
                let distances: Vec<(u64, f32)> = self
                    .seats
                    .iter()
                    .map(|(&other, s)| (other, line_distance(s.r.pos, a, b)))
                    .collect();
                let immune = distances
                    .iter()
                    .filter(|(_, d)| *d < FAIR_WARNING)
                    .map(|(other, _)| *other)
                    .collect();
                let across = b - a;
                let mut o = weapons::object(
                    ObjectKind::Bunting,
                    id,
                    centre,
                    Vec3::ZERO,
                    tick + LINE_TICKS,
                );
                o.yaw = (libm::atan2f(across.x, across.z) * 10430.378) as i32 as i16;
                o.livery = r.livery;
                self.field.add(o);
                let object = self.field.objects.last().map_or(0, |o| o.id);
                self.lines.get_or_insert_with(Vec::new).push(Line {
                    object,
                    owner: id,
                    a,
                    b,
                    rope,
                    immune,
                    distances,
                });
                self.standings_changed = true;
            }
            self.seats.get_mut(&id).unwrap().bunting = Some(kit);
        }
        self.catch_riders();
    }

    /// Mounted riders crossing a line this tick.
    fn catch_riders(&mut self) {
        let Some(lines) = self.lines.clone() else {
            return;
        };
        let mut spent = Vec::new();
        for line in &lines {
            let riders: Vec<(u64, Rider)> = self
                .seats
                .iter()
                .filter(|(_, s)| s.r.hp > 0 && s.r.dead == 0 && s.r.kit.foot_ticks == 0)
                .map(|(&id, s)| (id, s.r))
                .collect();
            for (id, r) in riders {
                let from = r.pos - r.vel * DT;
                if !crosses(from, r.pos, line.a, line.b) {
                    continue;
                }
                let below = line.rope - r.pos.y;
                if !(BODY.0..=BODY.1).contains(&below) && !(0.0..BODY.0).contains(&below) {
                    // Far above or below the rope: a ledge or a drop.
                    continue;
                }
                let distance_at_set = line
                    .distances
                    .iter()
                    .find(|(other, _)| *other == id)
                    .map_or(f32::INFINITY, |(_, d)| *d);
                if line.immune.contains(&id) {
                    continue;
                }
                let ducked = r.slide > 0;
                let caught = !ducked && below >= BODY.0;
                self.crossings.push(Crossing {
                    rider: id,
                    caught,
                    distance_at_set,
                });
                if !caught {
                    if let Some(k) = self.seats.get_mut(&id).and_then(|s| s.bunting.as_mut()) {
                        k.dodged = k.dodged.saturating_add(1);
                    }
                    continue;
                }
                let at = (line.a + line.b) * 0.5;
                self.trapping = true;
                self.damage(
                    line.owner,
                    id,
                    i16::MAX / 2,
                    false,
                    Weapon::Sling,
                    at,
                    false,
                );
                self.trapping = false;
                if let Some(k) = self.seats.get_mut(&id).and_then(|s| s.bunting.as_mut()) {
                    k.caught = k.caught.saturating_add(1);
                }
                if line.owner != id
                    && let Some(k) = self
                        .seats
                        .get_mut(&line.owner)
                        .and_then(|s| s.bunting.as_mut())
                {
                    k.catches = k.catches.saturating_add(1);
                }
                spent.push(line.object);
                break;
            }
        }
        for object in spent {
            self.take_down(object);
        }
    }

    fn take_down(&mut self, object: u32) {
        self.field
            .objects
            .retain(|o| !(o.kind == ObjectKind::Bunting && o.id == object));
        if let Some(lines) = &mut self.lines {
            lines.retain(|l| l.object != object);
        }
    }

    /// `shooter`'s shot from `from` to `to` cuts any rival's rope it passes.
    pub(super) fn cut_by_line(&mut self, shooter: u64, from: Vec3, to: Vec3) {
        let Some(lines) = &self.lines else { return };
        let cut: Vec<u32> = lines
            .iter()
            .filter(|l| l.owner != shooter)
            .filter(|l| {
                let rope = |p: Vec3| p.with_y(l.rope);
                segment_gap(from, to, rope(l.a), rope(l.b)) < 0.35
            })
            .map(|l| l.object)
            .collect();
        for object in cut {
            self.take_down(object);
        }
    }

    /// `owner`'s blast at `at` cuts any rival's rope within `radius`.
    pub(super) fn cut_by_blast(&mut self, owner: u64, at: Vec3, radius: f32) {
        let Some(lines) = &self.lines else { return };
        let cut: Vec<u32> = lines
            .iter()
            .filter(|l| l.owner != owner)
            .filter(|l| segment_gap(at, at, l.a.with_y(l.rope), l.b.with_y(l.rope)) < radius)
            .map(|l| l.object)
            .collect();
        for object in cut {
            self.take_down(object);
        }
    }
}

/// Horizontal distance from `p` to the segment `a`–`b`.
fn line_distance(p: Vec3, a: Vec3, b: Vec3) -> f32 {
    let (p, a, b) = (p.with_y(0.), a.with_y(0.), b.with_y(0.));
    let ab = b - a;
    let t = ((p - a).dot(ab) / ab.length_squared().max(1e-6)).clamp(0., 1.);
    p.distance(a + ab * t)
}

/// Whether the move `from`–`to` crosses `a`–`b` seen from above.
fn crosses(from: Vec3, to: Vec3, a: Vec3, b: Vec3) -> bool {
    let cross = |o: Vec3, p: Vec3, q: Vec3| (p.x - o.x) * (q.z - o.z) - (p.z - o.z) * (q.x - o.x);
    let (d1, d2) = (cross(a, b, from), cross(a, b, to));
    let (d3, d4) = (cross(from, to, a), cross(from, to, b));
    d1 * d2 < 0. && d3 * d4 < 0.
}

/// The closest distance between segments `p`–`q` and `a`–`b`.
fn segment_gap(p: Vec3, q: Vec3, a: Vec3, b: Vec3) -> f32 {
    let (d1, d2, r) = (q - p, b - a, p - a);
    let (aa, ee, f) = (d1.length_squared(), d2.length_squared(), d2.dot(r));
    let (s, t) = if aa <= 1e-6 && ee <= 1e-6 {
        (0., 0.)
    } else if aa <= 1e-6 {
        (0., (f / ee).clamp(0., 1.))
    } else {
        let c = d1.dot(r);
        if ee <= 1e-6 {
            ((-c / aa).clamp(0., 1.), 0.)
        } else {
            let bb = d1.dot(d2);
            let denom = aa * ee - bb * bb;
            let mut s = if denom > 1e-6 {
                ((bb * f - c * ee) / denom).clamp(0., 1.)
            } else {
                0.
            };
            let mut t = (bb * s + f) / ee;
            if t < 0. {
                t = 0.;
                s = (-c / aa).clamp(0., 1.);
            } else if t > 1. {
                t = 1.;
                s = ((bb - c) / aa).clamp(0., 1.);
            }
            (s, t)
        }
    };
    (p + d1 * s).distance(a + d2 * t)
}

/// How often a bot of each skill sees a line in time to slide under it:
/// Rookie, Club, Pro. From v50 Pros look out a little more, since the
/// joust's slower turning leaves them less room to save a late dodge.
const BOT_DODGE: [u32; 3] = [15, 55, 95];
const BOT_DODGE_V49: [u32; 3] = [15, 55, 90];

impl Game {
    /// A bot's bunting this tick: whether to set its line, whether to keep
    /// its feet on the ground for a line coming up, and whether to slide.
    pub(super) fn bot_bunting(
        &self,
        id: u64,
        r: &Rider,
        skill: u32,
        phase: u32,
        pad: Vec3,
    ) -> (bool, bool, bool) {
        if !self.bunting_on() || r.kit.foot_ticks > 0 || r.hp <= 0 {
            return (false, false, false);
        }
        let t = self.tick_no;
        let (x, z) = (f32::from(r.yaw) / 10430.378).sin_cos();
        let ahead = Vec3::new(x, 0., z);
        // Set it for a rival chasing from far enough back to be caught, or
        // across the run-in to a pad, where the next rider will come.
        let ready = self.has_bunting(id) && r.speed() >= 10. && self.line_of(id).is_none();
        let to_pad = (pad - r.pos).with_y(0.);
        let on_spec = (LINE_AHEAD + 3. ..LINE_AHEAD + 12.).contains(&to_pad.length())
            && ahead.dot(to_pad.normalize_or_zero()) > 0.9
            && (pad.y - r.pos.y).abs() < 1.;
        let set = ready
            && (t / 20 + phase).is_multiple_of(3)
            && (on_spec
                || self.seats.iter().any(|(&other, s)| {
                    let gap = (r.pos - s.r.pos).with_y(0.);
                    let distance = gap.length();
                    other != id
                        && !self.allies(id, other)
                        && s.r.hp > 0
                        && s.r.kit.foot_ticks == 0
                        && (FAIR_WARNING + 2. ..90.).contains(&distance)
                        && ahead.dot(gap / distance) > 0.8
                        && s.r.vel.dot(gap / distance) > 6.
                        && !self.rules.map.occluded(r.eye(), s.r.eye())
                }))
            && self.place(r).is_some();
        // Slide under a line about to be crossed, if this bot saw it in
        // time: stop hopping a second out, slide from the last half second.
        let coming = |seconds: f32| {
            r.speed() > 4.
                && self.lines.iter().flatten().any(|l| {
                    let soon = r.pos + r.vel.with_y(0.) * seconds;
                    let noticed = (u64::from(l.object).wrapping_mul(0x9E37_79B9) ^ id) % 100;
                    !l.immune.contains(&id)
                        && crosses(r.pos, soon, l.a, l.b)
                        && (noticed as u32)
                            < if self.schema >= COUCHED_TURN_VERSION {
                                BOT_DODGE
                            } else {
                                BOT_DODGE_V49
                            }[skill.min(2) as usize]
                        && !self
                            .rules
                            .map
                            .occluded(r.eye(), (l.a + l.b) * 0.5 + Vec3::Y * l.rope)
                })
        };
        let grounded = coming(1.);
        let slide = grounded && (r.slide > 0 || (r.grounded && coming(0.45)));
        (set, grounded, slide)
    }
}
