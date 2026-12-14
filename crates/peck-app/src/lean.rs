//! Birds lean into what they are doing: into a turn, forward when driving,
//! back when braking. Presentation only, worked out from where each bird was
//! drawn, so it is the same live, for rivals and in replays.
use glam::{Quat, Vec3};

/// The most a bird banks into a turn, radians (about 26 degrees).
pub const MAX_BANK: f32 = 0.45;
/// The most it leans forward under drive, and back under braking.
const MAX_DRIVE: f32 = 0.20;
const MAX_BRAKE: f32 = 0.26;
/// A flat-out gallop leans a little forward even at a steady speed.
const GALLOP_PITCH: f32 = 0.07;
const GALLOP_SPEED: f32 = 24.;
const GRAVITY: f32 = 23.;
/// Seconds a change takes to show: quick enough to carve, slow enough that
/// stepped speeds and headings in a snapshot don't twitch.
const SETTLE: f32 = 0.14;

/// One bird's recent motion.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lean {
    clock: f32,
    heading: f32,
    speed: f32,
    turn: f32,
    accel: f32,
    seen: bool,
}

/// How far a bird is leaning now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tilt {
    /// Into the turn: positive towards a rising heading.
    pub bank: f32,
    /// Positive forward.
    pub pitch: f32,
}

fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

impl Lean {
    /// Take in where the bird faces (`heading`, radians in yaw units) and how
    /// fast it is going. A gap in time (a respawn, a replay seek) starts
    /// afresh; a held clock holds the pose.
    pub fn update(&mut self, clock: f32, heading: f32, speed: f32) -> Tilt {
        let dt = clock - self.clock;
        if !self.seen || !(0.0..0.25).contains(&dt) {
            *self = Self {
                clock,
                heading,
                speed,
                seen: true,
                ..Self::default()
            };
        } else if dt > 0. {
            let follow = 1. - (-dt / SETTLE).exp();
            let turn = (wrap(heading - self.heading) / dt).clamp(-8., 8.);
            let accel = ((speed - self.speed) / dt).clamp(-60., 60.);
            self.turn += (turn - self.turn) * follow;
            self.accel += (accel - self.accel) * follow;
            self.clock = clock;
            self.heading = heading;
            self.speed = speed;
        }
        self.tilt()
    }

    /// How far the bird leans now.
    pub fn tilt(&self) -> Tilt {
        let going = (self.speed / 4.).clamp(0., 1.);
        let bank = (self.speed * self.turn / GRAVITY)
            .atan()
            .clamp(-MAX_BANK, MAX_BANK)
            * going;
        let drive = (self.accel * 0.014).clamp(-MAX_BRAKE, MAX_DRIVE);
        let gallop = GALLOP_PITCH * (self.speed / GALLOP_SPEED).clamp(0., 1.);
        Tilt {
            bank,
            pitch: (drive + gallop).clamp(-MAX_BRAKE, MAX_DRIVE),
        }
    }
}

impl Tilt {
    /// The world-space turn that tips a bird facing `forward`, whose heading
    /// rises towards `inward`. Both are unit vectors along the ground.
    pub fn rotation(self, forward: Vec3, inward: Vec3) -> Quat {
        // Turning about `up × way` tips the top towards `way`.
        let towards = |way: Vec3, angle: f32| {
            Vec3::Y
                .cross(way)
                .try_normalize()
                .map_or(Quat::IDENTITY, |axis| Quat::from_axis_angle(axis, angle))
        };
        towards(inward, self.bank) * towards(forward, self.pitch)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ride(mut bird: Lean, seconds: f32, turn: f32, from: f32, accel: f32) -> (Lean, Tilt) {
        let mut out = Tilt::default();
        let start = bird.clock;
        let heading = bird.heading;
        for frame in 1..=(seconds * 60.) as u32 {
            let t = frame as f32 / 60.;
            out = bird.update(start + t, wrap(heading + turn * t), from + accel * t);
        }
        (bird, out)
    }

    #[test]
    fn it_banks_into_turns_and_pitches_with_drive_and_braking() {
        let mut bird = Lean::default();
        bird.update(0., 0., 16.);
        let (_, straight) = ride(bird, 1., 0., 16., 0.);
        assert!(straight.bank.abs() < 0.01, "{straight:?}");
        let (_, one) = ride(bird, 1., 1.2, 16., 0.);
        let (_, other) = ride(bird, 1., -1.2, 16., 0.);
        assert!(one.bank > 0.3 && (one.bank + other.bank).abs() < 0.01);
        let (_, driving) = ride(bird, 0.5, 0., 8., 16.);
        let (_, braking) = ride(bird, 0.5, 0., 20., -24.);
        assert!(
            driving.pitch > 0.1 && braking.pitch < -0.1,
            "{driving:?} {braking:?}"
        );
        // Spinning on the spot doesn't bank.
        let mut still = Lean::default();
        still.update(0., 0., 0.);
        assert_eq!(ride(still, 1., 4., 0., 0.).1.bank, 0.);
    }

    #[test]
    fn a_held_clock_keeps_the_pose_and_a_jump_starts_afresh() {
        let mut bird = Lean::default();
        bird.update(0., 0., 16.);
        let (mut bird, leaning) = ride(bird, 1., 1.5, 16., 0.);
        assert_eq!(bird.update(bird.clock, bird.heading, 16.), leaning);
        assert!(bird.update(bird.clock + 5., 2., 16.).bank.abs() < 1e-6);
        // Crossing the half turn is not a spin the other way.
        let mut bird = Lean::default();
        bird.update(0., 3.1, 16.);
        assert!(bird.update(1. / 60., -3.1, 16.).bank > 0.);
    }

    #[test]
    fn the_top_of_the_bird_goes_the_way_it_leans() {
        let (forward, inward) = (Vec3::Z, Vec3::X);
        let up = Tilt {
            bank: 0.3,
            pitch: 0.,
        }
        .rotation(forward, inward)
            * Vec3::Y;
        assert!(up.x > 0.25 && up.z.abs() < 1e-5, "{up}");
        let up = Tilt {
            bank: 0.,
            pitch: -0.2,
        }
        .rotation(forward, inward)
            * Vec3::Y;
        assert!(up.z < -0.15 && up.x.abs() < 1e-5, "{up}");
    }
}
