//! Lifts (rules v69, arenas built from data): a pad that throws a rider
//! straight up, and the plume above it they can glide down through. Whether
//! a lift is on depends on the tick alone and the rest on where the rider is
//! and what they press, so the authority, a predicting client and a replay
//! all agree, and nothing is stored or sent.
use crate::{ArenaId, DT, Input, JUMP, Rider, Vec3};

/// What it is dressed as.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LiftKind {
    /// The Coop's feed blowers.
    Blower,
    /// Cinder Cone's geyser.
    Geyser,
    /// Red Mesa's thermals.
    Thermal,
    Fan,
}

#[derive(Clone, Copy, Debug)]
pub struct Lift {
    pub kind: LiftKind,
    /// The middle of the pad, on its surface.
    pub at: Vec3,
    /// How far out from the middle the pad throws.
    pub radius: f32,
    /// The rise it gives, in m/s.
    pub launch: f32,
    /// The plume a rider glides in: its radius, and its top above the pad.
    pub plume: (f32, f32),
    /// Ticks in a round, ticks of it on, and ticks into it at tick zero.
    pub period: u32,
    pub on: u32,
    pub phase: u32,
    /// Where it is for: the high ground a bot aims to land on.
    pub to: &'static [Vec3],
}

/// The fall a glider sinks at, in m/s.
pub const GLIDE_SINK: f32 = 3.5;
/// How fast the wings check a faster fall, in m/s².
const GLIDE_CHECK: f32 = 50.;
/// A glider's line swings towards the steering this fast, in rad/s.
pub const GLIDE_TURN: f32 = 1.3;
/// Above this a glider's speed eases off...
const GLIDE_CRUISE: f32 = 22.;
/// ...at this, in m/s².
const GLIDE_DRAG: f32 = 1.5;
/// A jockey on foot is thrown this share of the launch.
const ON_FOOT: f32 = 0.6;
/// The plume starts this far over the pad: no hovering on it.
const PLUME_FLOOR: f32 = 3.;
/// A lift rumbles this long before it comes on.
pub const WARNING_TICKS: u32 = 60;

impl Lift {
    /// Where in its round the lift is at `tick`.
    fn round(&self, tick: u32) -> u32 {
        (tick + self.phase) % self.period.max(1)
    }

    pub fn active(&self, tick: u32) -> bool {
        self.round(tick) < self.on
    }

    /// The last second before it comes on, for the rumble.
    pub fn warming(&self, tick: u32) -> bool {
        !self.active(tick) && self.period - self.round(tick) <= WARNING_TICKS
    }

    /// The top of a mounted rider's throw above the pad.
    pub fn height(&self) -> f32 {
        self.launch * self.launch / 46.
    }

    fn on_pad(&self, pos: Vec3) -> bool {
        (pos - self.at).with_y(0.).length() <= self.radius && (pos.y - self.at.y).abs() < 0.6
    }

    /// Inside the column a rider can glide in.
    pub fn in_plume(&self, pos: Vec3) -> bool {
        (pos - self.at).with_y(0.).length() <= self.plume.0
            && pos.y >= self.at.y + PLUME_FLOOR
            && pos.y <= self.at.y + self.plume.1
    }
}

impl ArenaId {
    /// The lifts of an arena built from data.
    pub fn lifts(self) -> &'static [Lift] {
        self.spec().map_or(&[], |spec| spec.lifts)
    }
}

/// What a lift did to a rider this tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lifted {
    Launched(LiftKind),
    Gliding,
}

/// Throw a rider on an active pad up, and hold a glider up in a plume
/// (v69). Run after the tick's move, as the movers are.
pub fn apply(map: ArenaId, tick: u32, r: &mut Rider, i: Input, schema: u8) -> Option<Lifted> {
    if schema < crate::matchplay::BEAM_VERSION || r.hp <= 0 || r.dead != 0 {
        return None;
    }
    let lifts = map.lifts();
    if lifts.is_empty() {
        return None;
    }
    let mounted = r.kit.foot_ticks == 0;
    for lift in lifts {
        if !lift.active(tick) || !lift.on_pad(r.pos) {
            continue;
        }
        let rise = lift.launch * if mounted { 1. } else { ON_FOOT };
        if r.vel.y < rise - 1. {
            r.vel.y = rise;
            r.grounded = false;
            // The flap is still in hand at the top.
            r.flapped = false;
            return Some(Lifted::Launched(lift.kind));
        }
    }
    // The glide: mounted, falling, wings open (jump held), in a plume.
    if !mounted || r.grounded || r.vel.y >= 0. || i.buttons & JUMP == 0 {
        return None;
    }
    if !lifts.iter().any(|lift| lift.in_plume(r.pos)) {
        return None;
    }
    if r.vel.y < -GLIDE_SINK {
        r.vel.y = (r.vel.y + GLIDE_CHECK * DT).min(-GLIDE_SINK);
    }
    let flat = r.vel.with_y(0.);
    let speed = flat.length();
    if speed > 0.5 {
        let mut line = flat / speed;
        let wish = crate::surface::steering(i);
        if wish != Vec3::ZERO {
            let angle = libm::atan2f(line.z * wish.x - line.x * wish.z, line.dot(wish));
            let turn = angle.clamp(-GLIDE_TURN * DT, GLIDE_TURN * DT);
            let (s, c) = (libm::sinf(turn), libm::cosf(turn));
            line = Vec3::new(line.x * c + line.z * s, 0., line.z * c - line.x * s);
        }
        let pace = if speed > GLIDE_CRUISE {
            (speed - GLIDE_DRAG * DT).max(GLIDE_CRUISE)
        } else {
            speed
        };
        r.vel = (line * pace).with_y(r.vel.y);
    }
    Some(Lifted::Gliding)
}

#[cfg(test)]
mod tests {
    use super::*;

    const PAD: Lift = Lift {
        kind: LiftKind::Thermal,
        at: Vec3::ZERO,
        radius: 4.,
        launch: 24.,
        plume: (40., 18.),
        period: 480,
        on: 300,
        phase: 0,
        to: &[],
    };

    #[test]
    fn a_lift_keeps_its_round_and_warns_before_it_comes_on() {
        assert!(PAD.active(0) && PAD.active(299) && !PAD.active(300));
        assert!(!PAD.warming(300) && PAD.warming(480 - 60) && PAD.warming(479));
        assert!((PAD.height() - 12.52).abs() < 0.01);
        assert!(PAD.in_plume(Vec3::new(30., 10., 0.)));
        assert!(!PAD.in_plume(Vec3::new(30., 2., 0.)), "not on the pad");
        assert!(!PAD.in_plume(Vec3::new(45., 10., 0.)));
    }
}
