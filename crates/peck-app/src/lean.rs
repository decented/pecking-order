//! Birds and riders lean into what they are doing: into a turn, forward when
//! driving, back when braking, square to a bank, down into a landing and
//! sideways in a skid. Presentation only, worked out from where each bird was
//! drawn over time, so it is the same live, for rivals and in replays.
//!
//! The turn lean is the physical one, `atan(a / g)` for the bird's sideways
//! acceleration `a = v * turn rate`, in full, and taken from the ground
//! under the feet: on a banking turned just as hard as it is built for, a
//! bird stands square to it. Springs carry every angle, so a
//! change never snaps: critically damped for the body, a little loose for
//! the neck and the landing, which overshoot once and settle.
use glam::{Quat, Vec3};

/// The most a bird banks into a turn off its ground, radians (45 degrees).
pub const MAX_BANK: f32 = 0.785;
/// The share of the physical lean a bird shows: all of it.
pub const STRENGTH: f32 = 1.0;
/// How square to a banking a bird stands with no turn to lean into.
pub const SQUARE: f32 = 0.6;
/// The rider leans this much further than the bird, and hangs off inside.
pub const RIDER_LEAN: f32 = 1.5;
/// The most a rider leans off the ground, radians (55 degrees).
pub const MAX_RIDER: f32 = 0.96;
/// Lean targets smaller than this (radians, about 0.9 degrees) are none, so
/// a bird on the straight stands still instead of twitching.
pub const DEADZONE: f32 = 0.016;
/// The most it leans forward under drive, and back under braking.
const MAX_DRIVE: f32 = 0.20;
const MAX_BRAKE: f32 = 0.26;
/// A flat-out gallop leans a little forward even at a steady speed.
const GALLOP_PITCH: f32 = 0.07;
const GALLOP_SPEED: f32 = 24.;
/// The game's gravity, m/s².
const GRAVITY: f32 = 23.;
/// Seconds the measured turn rate takes to show: enough to hide a stepped
/// heading in a snapshot.
const TURN_SETTLE: f32 = 0.06;
/// Seconds a change in speed takes to show.
const DRIVE_SETTLE: f32 = 0.14;
/// The body's spring: critically damped, 63% of a change in about 0.15 s.
const BANK_OMEGA: f32 = 14.;
/// The rider's: quicker, so the rider goes into a turn before the bird.
const RIDER_OMEGA: f32 = 20.;
/// The neck leads the turn by this many seconds of it, on a loose spring.
const NECK_LEAD: f32 = 0.14;
const NECK_MAX: f32 = 0.35;
/// The landing spring: a quick squat (peak at about 0.06 s), one small
/// overshoot (about 13%) and settled by about 0.35 s.
const LAND_OMEGA: f32 = 19.;
const LAND_ZETA: f32 = 0.55;
/// The speed kick that peaks the landing spring at 1.
const LAND_KICK: f32 = 36.5;

/// A damped spring on one value.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub x: f32,
    pub v: f32,
}

impl Spring {
    /// Move toward `target` over `dt` seconds, at natural frequency `omega`
    /// (rad/s) and damping ratio `zeta` (1 is critical: no overshoot).
    pub fn step(&mut self, target: f32, dt: f32, omega: f32, zeta: f32) {
        let steps = (dt * 240.).ceil().max(1.) as u32;
        let h = dt / steps as f32;
        for _ in 0..steps {
            let a = omega * omega * (target - self.x) - 2. * zeta * omega * self.v;
            self.v += a * h;
            self.x += self.v * h;
        }
    }
}

/// `x` with the first `zone` of it taken off, so small values are none and
/// larger ones grow from zero without a step.
pub fn deadzone(x: f32, zone: f32) -> f32 {
    x.signum() * (x.abs() - zone).max(0.)
}

fn smoothstep(edge0: f32, edge1: f32, x: f32) -> f32 {
    let t = ((x - edge0) / (edge1 - edge0)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// The bird's lean into a turn off its ground, radians, for a speed (m/s)
/// and turn rate (rad/s, positive toward a rising heading), on ground banked
/// `surface` radians the same way. Short of what the banking is built for,
/// the bird stays [`SQUARE`] of the way square to it.
pub fn turn_lean(speed: f32, turn: f32, surface: f32) -> f32 {
    let physical = (speed * turn / GRAVITY).atan();
    let going = (speed / 4.).clamp(0., 1.);
    let off = physical - surface;
    let share = if off * surface < 0. {
        1. - SQUARE
    } else {
        STRENGTH
    };
    deadzone(share * off, DEADZONE).clamp(-MAX_BANK, MAX_BANK) * going
}

/// How far the rider leans off the ground for the bird's lean `bird` off it.
pub fn rider_lean(bird: f32) -> f32 {
    (RIDER_LEAN * bird).clamp(-MAX_RIDER, MAX_RIDER)
}

/// How tucked the rider is at a speed (m/s): upright at a canter, fully
/// tucked at a gallop and beyond.
pub fn tuck(speed: f32) -> f32 {
    smoothstep(10., 30., speed)
}

/// How hard a landing is, 0 to 1, for the speed it came down at (m/s).
pub fn impact(descent: f32) -> f32 {
    ((descent - 3.) / 12.).clamp(0., 1.)
}

fn wrap(angle: f32) -> f32 {
    use std::f32::consts::{PI, TAU};
    (angle + PI).rem_euclid(TAU) - PI
}

fn follow(now: f32, target: f32, dt: f32, tau: f32) -> f32 {
    now + (target - now) * (1. - (-dt / tau).exp())
}

/// What a frame says about one bird.
#[derive(Clone, Copy, Debug)]
pub struct Sample {
    /// Seconds of game time.
    pub clock: f32,
    /// The line of travel, radians in yaw units.
    pub heading: f32,
    /// Metres per second.
    pub speed: f32,
    /// Height of the feet, metres.
    pub height: f32,
    /// On the ground or riding a bank.
    pub grounded: bool,
    /// On ice or oil.
    pub slick: bool,
    /// The ground's bank toward a rising heading, radians.
    pub roll: f32,
    /// The ground's fall ahead, radians: positive downhill.
    pub slope: f32,
    /// Where the rider looks or steers, off the line of travel, radians.
    pub aim: f32,
}

impl Sample {
    /// A bird on flat ground going `speed` along `heading`.
    pub fn new(clock: f32, heading: f32, speed: f32) -> Self {
        Self {
            clock,
            heading,
            speed,
            height: 0.,
            grounded: true,
            slick: false,
            roll: 0.,
            slope: 0.,
            aim: 0.,
        }
    }
}

/// One bird's recent motion.
#[derive(Clone, Copy, Debug, Default)]
pub struct Lean {
    clock: f32,
    heading: f32,
    speed: f32,
    height: f32,
    seen: bool,
    turn: f32,
    accel: f32,
    vy: f32,
    grounded: bool,
    airtime: f32,
    fall: f32,
    air: f32,
    crouch: f32,
    slope: f32,
    slick: f32,
    bank: Spring,
    rider: Spring,
    neck: Spring,
    slide: Spring,
    land: Spring,
}

/// How a bird and its rider are leaning now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Tilt {
    /// The bird's roll: positive toward a rising heading.
    pub bank: f32,
    /// The bird's pitch: positive forward.
    pub pitch: f32,
    /// The rider's roll, the same way as `bank` and further.
    pub rider: f32,
    /// How tucked the rider is, 0 to 1.
    pub crouch: f32,
    /// Landing squat: positive down, a little negative on the rebound.
    pub land: f32,
    /// The body turned off its line of travel in a skid, radians in yaw units.
    pub slide: f32,
    /// The neck reaching into the turn, radians in yaw units.
    pub neck: f32,
    /// The turn rate, rad/s in yaw units.
    pub turn: f32,
    /// A skidding rider's arms going, -1 to 1.
    pub flail: f32,
}

impl Lean {
    /// Take in a frame. A gap in time (a respawn, a replay seek) starts
    /// afresh; a held clock holds the pose.
    pub fn update(&mut self, s: Sample) -> Tilt {
        let dt = s.clock - self.clock;
        if !self.seen || !(0.0..0.25).contains(&dt) {
            *self = Self {
                clock: s.clock,
                heading: s.heading,
                speed: s.speed,
                height: s.height,
                grounded: s.grounded,
                seen: true,
                ..Self::default()
            };
        } else if dt > 0. {
            let turn = (wrap(s.heading - self.heading) / dt).clamp(-8., 8.);
            let accel = ((s.speed - self.speed) / dt).clamp(-60., 60.);
            let vy = ((s.height - self.height) / dt).clamp(-60., 60.);
            self.turn = follow(self.turn, turn, dt, TURN_SETTLE);
            self.accel = follow(self.accel, accel, dt, DRIVE_SETTLE);
            self.vy = follow(self.vy, vy, dt, 0.03);
            // Airborne, the deepest fall counts; touching down kicks the squat.
            if s.grounded {
                if !self.grounded && self.airtime > 0.1 {
                    self.land.v += LAND_KICK * impact(self.fall);
                }
                self.airtime = 0.;
                self.fall = 0.;
            } else {
                self.airtime += dt;
                self.fall = self.fall.max(-self.vy);
            }
            self.grounded = s.grounded;
            let flying = !s.grounded && self.airtime > 0.12;
            self.air = follow(self.air, f32::from(flying), dt, 0.12);
            self.crouch = follow(self.crouch, tuck(s.speed).max(0.85 * self.air), dt, 0.35);
            self.slope = follow(self.slope, s.slope, dt, 0.15);
            // Ice and oil: the body swings off the line toward where the rider
            // pulls, wobbling, and the rider leans against it.
            let skid = s.slick && s.grounded && s.speed > 5.;
            self.slick = follow(self.slick, f32::from(skid), dt, 0.2);
            let wobble = 0.16 * (s.clock * 6.3).sin() * (s.clock * 1.7 + 0.6).sin().abs();
            let slide = ((0.55 * wrap(s.aim)).clamp(-0.45, 0.45) + wobble) * self.slick;
            self.slide.step(slide, dt, 14., 0.5);
            let lean = turn_lean(s.speed, self.turn, s.roll);
            let going = (s.speed / 4.).clamp(0., 1.);
            self.bank.step(s.roll + lean, dt, BANK_OMEGA, 1.);
            self.rider.step(
                s.roll + rider_lean(lean) - 0.9 * self.slide.x,
                dt,
                RIDER_OMEGA,
                0.9,
            );
            let neck = (self.turn * NECK_LEAD).clamp(-NECK_MAX, NECK_MAX) * going;
            self.neck.step(neck, dt, 25., 0.55);
            self.land.step(0., dt, LAND_OMEGA, LAND_ZETA);
            self.clock = s.clock;
            self.heading = s.heading;
            self.speed = s.speed;
            self.height = s.height;
        }
        self.tilt()
    }

    /// How far the bird and rider lean now.
    pub fn tilt(&self) -> Tilt {
        let drive = (self.accel * 0.014).clamp(-MAX_BRAKE, MAX_DRIVE);
        let gallop = GALLOP_PITCH * (self.speed / GALLOP_SPEED).clamp(0., 1.);
        Tilt {
            bank: self.bank.x,
            pitch: (drive + gallop).clamp(-MAX_BRAKE, MAX_DRIVE) + 0.6 * self.slope,
            rider: self.rider.x,
            crouch: self.crouch,
            land: self.land.x,
            slide: self.slide.x,
            neck: self.neck.x,
            turn: self.turn,
            flail: self.slick * (self.clock * 10.5).sin(),
        }
    }
}

/// The share of its rider's lean a chase camera rolls with, and the most it
/// rolls (about 9 degrees).
pub const CHASE_ROLL: f32 = 0.25;
pub const CHASE_MAX: f32 = 0.16;
/// The eye barely rolls (1.5 degrees at most), so the sight stays steady.
pub const EYE_ROLL: f32 = 0.05;
pub const EYE_MAX: f32 = 0.026;

/// How far a riding camera rolls with the lean of the bird it rides with.
#[derive(Clone, Copy, Debug, Default)]
pub struct CameraRoll {
    clock: f32,
    roll: f32,
}

impl CameraRoll {
    /// The roll now, radians the same way as [`Tilt::bank`], for the bird's
    /// bank (`None` for a camera that stays level) seen from the eye or not.
    pub fn update(&mut self, clock: f32, bank: Option<f32>, eye: bool) -> f32 {
        let target = bank.map_or(0., |bank| {
            if eye {
                (bank * EYE_ROLL).clamp(-EYE_MAX, EYE_MAX)
            } else {
                (bank * CHASE_ROLL).clamp(-CHASE_MAX, CHASE_MAX)
            }
        });
        let dt = clock - self.clock;
        self.clock = clock;
        self.roll = if (0.0..0.25).contains(&dt) {
            follow(self.roll, target, dt, 0.12)
        } else {
            target
        };
        self.roll
    }
}

/// The way along the ground a bird facing `yaw` turns toward as its heading
/// rises, in graphics space: where a bank tips its top.
pub fn inward(yaw: f32) -> Vec3 {
    Vec3::new(yaw.cos(), 0., yaw.sin())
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
            out = bird.update(Sample::new(
                start + t,
                wrap(heading + turn * t),
                from + accel * t,
            ));
        }
        (bird, out)
    }

    fn rolling(speed: f32) -> Lean {
        let mut bird = Lean::default();
        bird.update(Sample::new(0., 0., speed));
        bird
    }

    #[test]
    fn it_banks_into_turns_and_pitches_with_drive_and_braking() {
        let bird = rolling(16.);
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
        assert_eq!(ride(rolling(0.), 1., 4., 0., 0.).1.bank, 0.);
    }

    #[test]
    fn the_lean_follows_speed_and_tightness_and_stops_at_the_limit() {
        // The same 40 m circle, faster: a = v² / r grows, and so does the lean.
        let at = |v: f32, r: f32| turn_lean(v, v / r, 0.);
        let leans: Vec<f32> = [8., 14., 20., 26.].iter().map(|&v| at(v, 40.)).collect();
        assert!(leans.windows(2).all(|w| w[1] > w[0]), "{leans:?}");
        // At 20 m/s round 40 m: a = 10 m/s², atan(10 / 23) = 23.5°, less the
        // deadzone.
        assert!(
            (at(20., 40.).to_degrees() - 22.6).abs() < 0.3,
            "{}",
            at(20., 40.)
        );
        // Tighter at the same speed leans more.
        assert!(at(20., 25.) > at(20., 40.));
        // At 42 m/s even a wide bend hits the limit, and no further.
        assert_eq!(at(42., 10.), MAX_BANK);
        assert_eq!(at(42., -10.), -MAX_BANK);
    }

    #[test]
    fn a_straight_with_a_little_noise_stays_level() {
        // A wobble of 0.01 rad/s at a gallop is under the deadzone.
        assert_eq!(turn_lean(30., 0.01, 0.), 0.);
        assert_eq!(turn_lean(30., -0.01, 0.), 0.);
        // Just past it the lean grows from zero, without a step.
        let small = turn_lean(30., 0.018, 0.);
        assert!(small > 0. && small < 0.01, "{small}");
    }

    #[test]
    fn the_body_settles_without_overshoot_and_quickly() {
        let mut spring = Spring::default();
        let mut most = 0f32;
        let mut reached = None;
        for frame in 1..=60 {
            spring.step(1., 1. / 60., BANK_OMEGA, 1.);
            most = most.max(spring.x);
            if reached.is_none() && spring.x > 0.63 {
                reached = Some(frame as f32 / 60.);
            }
        }
        let reached = reached.unwrap();
        assert!((0.1..=0.2).contains(&reached), "{reached}");
        assert!(most <= 1.0005 && spring.x > 0.99, "{most} {}", spring.x);
        // A long frame still settles rather than blowing up.
        let mut spring = Spring::default();
        spring.step(1., 0.24, BANK_OMEGA, 1.);
        assert!((0.5..1.).contains(&spring.x), "{spring:?}");
    }

    #[test]
    fn the_rider_leans_further_than_the_bird_and_gets_there_first() {
        let bird = rolling(26.);
        let mut early = None;
        let mut lean = bird;
        for frame in 1..=60 {
            let t = frame as f32 / 60.;
            let tilt = lean.update(Sample::new(t, 0.45 * t, 26.));
            if frame == 6 {
                early = Some(tilt);
            }
        }
        let early = early.unwrap();
        let late = lean.tilt();
        assert!(early.rider > early.bank * 1.3, "{early:?}");
        assert!(late.bank > 0.25, "{late:?}");
        assert!(
            (late.rider / late.bank - RIDER_LEAN).abs() < 0.05,
            "{late:?}"
        );
        assert!(rider_lean(MAX_BANK) <= MAX_RIDER);
    }

    #[test]
    fn the_rider_tucks_with_speed() {
        assert_eq!(tuck(6.), 0.);
        assert!(tuck(15.) > 0. && tuck(15.) < tuck(22.) && tuck(22.) < tuck(28.));
        assert_eq!(tuck(30.), 1.);
        assert_eq!(tuck(42.), 1.);
        let (_, galloping) = ride(rolling(36.), 2., 0., 36., 0.);
        let (_, walking) = ride(rolling(5.), 2., 0., 5., 0.);
        assert!(galloping.crouch > 0.95 && walking.crouch < 0.01);
    }

    /// Fall for `airtime` seconds at `descent` m/s, then land and watch.
    fn landing(descent: f32) -> Vec<f32> {
        let mut bird = Lean::default();
        let mut height = 5.;
        let mut sample = Sample::new(0., 0., 12.);
        sample.height = height;
        sample.grounded = false;
        bird.update(sample);
        let mut out = vec![];
        for frame in 1..=90 {
            sample.clock = frame as f32 / 60.;
            if frame <= 30 {
                height -= descent / 60.;
            } else {
                sample.grounded = true;
            }
            sample.height = height;
            let tilt = bird.update(sample);
            if frame > 30 {
                out.push(tilt.land);
            }
        }
        out
    }

    #[test]
    fn a_landing_squats_by_how_hard_it_was_and_springs_back_once() {
        let soft = landing(2.);
        assert!(soft.iter().all(|x| x.abs() < 1e-4), "{soft:?}");
        let hard = landing(15.);
        let medium = landing(9.);
        let peak = |l: &[f32]| l.iter().cloned().fold(0., f32::max);
        let (h, m) = (peak(&hard), peak(&medium));
        assert!((0.9..1.1).contains(&h), "{h}");
        assert!((h / m - 2.).abs() < 0.2, "{h} {m}");
        // The deepest point comes quickly.
        let deepest = hard.iter().position(|&x| x == h).unwrap();
        assert!(deepest <= 6, "{deepest}");
        // One small rebound past level, then settled.
        let rebound = hard.iter().cloned().fold(0., f32::min);
        assert!(rebound < -0.05 && rebound > -0.2, "{rebound}");
        assert!(hard[30..].iter().all(|x| x.abs() < 0.02), "{hard:?}");
        // A flying rider tucks.
        let mut bird = Lean::default();
        let mut sample = Sample::new(0., 0., 12.);
        sample.grounded = false;
        bird.update(sample);
        for frame in 1..=60 {
            sample.clock = frame as f32 / 60.;
            bird.update(sample);
        }
        assert!(bird.tilt().crouch > 0.7, "{:?}", bird.tilt());
    }

    #[test]
    fn on_a_bank_the_bird_stands_square_to_it() {
        // A 0.5 rad bank, turning just as hard as it is banked for.
        let speed = 26.;
        let turn = GRAVITY * 0.5_f32.tan() / speed;
        assert!(turn_lean(speed, turn, 0.5).abs() < 1e-3);
        let mut bird = rolling(speed);
        for frame in 1..=60 {
            let t = frame as f32 / 60.;
            let mut s = Sample::new(t, turn * t, speed);
            s.roll = 0.5;
            bird.update(s);
        }
        assert!((bird.tilt().bank - 0.5).abs() < 0.02, "{:?}", bird.tilt());
        // Straight along it, it stands part way back toward upright.
        assert!((0.15..0.35).contains(&(0.5 + turn_lean(speed, 0., 0.5))));
    }

    #[test]
    fn on_ice_the_body_swings_off_its_line_and_the_rider_counters() {
        let mut bird = rolling(20.);
        let mut most = 0f32;
        for frame in 1..=90 {
            let mut s = Sample::new(frame as f32 / 60., 0., 20.);
            s.slick = true;
            s.aim = 0.6;
            let tilt = bird.update(s);
            most = most.max(tilt.flail.abs());
        }
        let tilt = bird.tilt();
        assert!(tilt.slide > 0.1 && tilt.rider < -0.05, "{tilt:?}");
        assert!(most > 0.5);
    }

    #[test]
    fn a_held_clock_keeps_the_pose_and_a_jump_starts_afresh() {
        let (mut bird, leaning) = ride(rolling(16.), 1., 1.5, 16., 0.);
        assert_eq!(
            bird.update(Sample::new(bird.clock, bird.heading, 16.)),
            leaning
        );
        assert!(
            bird.update(Sample::new(bird.clock + 5., 2., 16.))
                .bank
                .abs()
                < 1e-6
        );
        // Crossing the half turn is not a spin the other way.
        let mut bird = Lean::default();
        bird.update(Sample::new(0., 3.1, 16.));
        for frame in 1..=6 {
            bird.update(Sample::new(
                frame as f32 / 60.,
                wrap(3.1 + 0.1 * frame as f32),
                16.,
            ));
        }
        assert!(bird.tilt().bank > 0.);
    }

    #[test]
    fn the_camera_rolls_a_quarter_of_the_lean_and_the_eye_barely() {
        let mut chase = CameraRoll::default();
        let mut eye = CameraRoll::default();
        let mut level = CameraRoll::default();
        for frame in 0..=60 {
            let t = frame as f32 / 60.;
            chase.update(t, Some(0.4), false);
            eye.update(t, Some(0.4), true);
            level.update(t, None, false);
        }
        assert!((chase.roll - 0.1).abs() < 1e-3, "{chase:?}");
        assert!(eye.roll > 0. && eye.roll <= EYE_MAX && level.roll == 0.);
        assert!(chase.update(1.1, Some(-3.), false) > -CHASE_MAX);
        // The inward way is where a rising heading turns the facing.
        let facing = |yaw: f32| {
            glam::Mat4::from_rotation_y(std::f32::consts::PI - yaw).transform_vector3(Vec3::Z)
        };
        let turned = (facing(0.71) - facing(0.7)).normalize();
        assert!(
            turned.distance(inward(0.7)) < 1e-2,
            "{turned} {}",
            inward(0.7)
        );
    }

    #[test]
    fn the_top_of_the_bird_goes_the_way_it_leans() {
        let (forward, inward) = (Vec3::Z, Vec3::X);
        let up = Tilt {
            bank: 0.3,
            ..Default::default()
        }
        .rotation(forward, inward)
            * Vec3::Y;
        assert!(up.x > 0.25 && up.z.abs() < 1e-5, "{up}");
        let up = Tilt {
            pitch: -0.2,
            ..Default::default()
        }
        .rotation(forward, inward)
            * Vec3::Y;
        assert!(up.z < -0.15 && up.x.abs() < 1e-5, "{up}");
    }
}
