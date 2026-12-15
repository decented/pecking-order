//! Arena FPS turns the velocity towards the world-space input. Camera rotation
//! alone never supplies a steering impulse, including on a jump tick.
use super::*;

/// Once the bird glances along a wall, pressing into it must not charge
/// another hard turn every tick. Follow the open tangent while the stick
/// still points into the face. Pulling away or braking remains immediate.
pub(super) fn along_wall(map: ArenaId, r: &Rider, wish: Vec3, height: f32) -> Vec3 {
    let speed = r.speed();
    if speed < GLANCE_FLOOR || wish == Vec3::ZERO || r.slide > 0 {
        return wish;
    }
    let line = r.vel.with_y(0.) / speed;
    if !(-0.45..0.96).contains(&line.dot(wish)) {
        return wish;
    }
    let Some((_, n)) = map.trace(r.pos + Vec3::Y * 0.02, wish * 0.18, RADIUS, height) else {
        return wish;
    };
    if n.y.abs() > 0.3 || n.dot(wish) > -0.25 || line.dot(n).abs() > 0.2 {
        return wish;
    }
    let tangent = Vec3::new(-n.z, 0., n.x).normalize();
    tangent * tangent.dot(line).signum()
}

/// What a full banking adds to the top speed, and to the pull towards it.
pub(super) const BANK_GAIN: f32 = 8.;
pub(super) const BANK_PULL: f32 = 3.;

/// How fully a rider heading `heading` over ground with normal `n` rides a
/// banking: 0 on the flat or straight up and down it, 1 along the contour
/// of a steep one. The high line is the fast line.
pub(super) fn banked(n: Vec3, heading: Vec3) -> f32 {
    let slope = libm::sqrtf((1. - n.y * n.y).max(0.));
    if slope < 0.12 || n.y <= 0.68 {
        return 0.;
    }
    let across = (heading.dot(n.with_y(0.)) / slope).abs();
    let steep = ((slope - 0.12) / 0.4).min(1.);
    steep * (1. - across / 0.5).clamp(0., 1.)
}

/// The speed a second that gravity gives a rider heading down a slope.
pub(super) fn descent(n: Vec3, heading: Vec3) -> f32 {
    if n.y <= 0.68 {
        return 0.;
    }
    let fall = (heading.dot(n) / n.y).max(0.);
    23. * fall / (1. + fall * fall)
}

#[cfg(test)]
pub(super) fn drive(
    r: &mut Rider,
    wish: Vec3,
    throttle: f32,
    drafting: bool,
    charging: bool,
    support: Option<Vec3>,
    practice: bool,
) {
    drive_on(
        r,
        wish,
        throttle,
        drafting,
        charging,
        support,
        practice,
        false,
        0.,
        crate::Surface::Firm,
    );
}

/// As [`drive`]. On an arena built for speed (`fast`) a banking raises the
/// top speed and a descent keeps what gravity gives. The rider can always
/// swing their line by `carve` radians a second.
#[allow(clippy::too_many_arguments)]
pub(super) fn drive_on(
    r: &mut Rider,
    wish: Vec3,
    throttle: f32,
    drafting: bool,
    charging: bool,
    support: Option<Vec3>,
    practice: bool,
    fast: bool,
    carve: f32,
    surface: crate::Surface,
) {
    let speed = r.speed();
    let sliding = r.slide > 0;
    if wish == Vec3::ZERO {
        if r.grounded {
            let drag = if sliding {
                0.26
            } else if speed >= 10. {
                0.2
            } else {
                2.8
            } * surface.feel(0.).brake;
            r.vel.x *= 1. - drag * DT;
            r.vel.z *= 1. - drag * DT;
        }
        return;
    }

    // Courses use the baseline bird. All breeds share ceilings and jump arcs.
    let breed = if practice {
        0
    } else {
        crate::Appearance::unpack(r.livery).breed
    };
    let (grip, thrust) = match breed {
        1 => (1.18, 0.90), // Salt Heron
        2 => (0.87, 1.13), // Cinder Runner
        _ => (1., 1.),     // Copper Kite
    };
    // A bird stopped on a banking slips down it a little every tick: on an
    // arena built for speed that slip is not a heading to turn round from.
    let standing = if fast { 1. } else { 0.2 };
    let line = if speed > standing {
        r.vel.with_y(0.) / speed
    } else {
        wish
    };
    let alignment = line.dot(wish).clamp(-1., 1.);
    let angle = libm::atan2f(line.z * wish.x - line.x * wish.z, alignment);
    // What the ground under the feet makes of the turn (v69).
    let feel = if r.grounded {
        surface.feel(angle)
    } else {
        crate::surface::Feel::FIRM
    };
    // Braking straight back must not choose a side from rounding at +/- pi.
    let reverse = ((-alignment - 0.65) / 0.35).clamp(0., 1.);
    let traction = if !r.grounded {
        0.26
    } else if sliding {
        0.38
    } else {
        grip * feel.grip
    };
    let rate = 1.45 * breakaway_turn_rate(speed) + (6. - speed).max(0.);
    let limit = (rate * traction).max(carve) * throttle * (1. - reverse) * DT;
    let turn = angle.clamp(-limit, limit);
    let heading = if angle.abs() < 1e-6 {
        line
    } else if angle.abs() <= limit {
        wish
    } else {
        let (s, c) = (libm::sinf(turn), libm::cosf(turn));
        Vec3::new(line.x * c + line.z * s, 0., line.z * c - line.x * s)
    };
    let mut next = speed;
    if !r.grounded {
        // A standing jump can still be steered. Air control cannot pump a gallop.
        next += (8. * throttle - speed).clamp(0., 10. * throttle * DT) * alignment.max(0.);
    } else if sliding {
        next *= 1. - 0.26 * DT;
    } else {
        // Small corrections are free. A hard cut loses speed over several
        // footfalls, then recovers as the bird catches the requested line.
        let scrub = ((0.97 - alignment) / 0.97).clamp(0., 1.);
        next -= (speed * 0.86 * scrub * feel.scrub
            + (1. - alignment).max(0.) * 2.
            + 22. * reverse * feel.brake)
            * throttle
            * DT;
        let top = if drafting {
            SLIPSTREAM_TOP
        } else if charging {
            crate::CHARGE_TOP
        } else {
            GALLOP_SPEED
        };
        let ground = support.filter(|_| fast);
        let bank = ground.map_or(0., |n| banked(n, heading));
        let fall = ground.map_or(0., |n| descent(n, heading));
        let top = (top + BANK_GAIN * bank + feel.top).min(MAX_RIDE_SPEED - 2.) * throttle;
        next += fall * alignment.max(0.) * DT;
        if speed > top {
            // A descent holds its speed; the flat bleeds it.
            next -= (speed - top) * CARRY_FADE * feel.fade * DT * (1. - fall / 2.).max(0.);
        } else {
            let grade = support.map_or(0., |n| (-heading.dot(n) / n.y.max(0.68)).clamp(0., 1.));
            let pull = if drafting {
                SLIPSTREAM_PULL
            } else if charging {
                crate::CHARGE_PULL
            } else {
                0.
            };
            let acceleration =
                (thrust * (4.5 + (12. - speed).max(0.)) + pull + BANK_PULL * bank + 35. * grade)
                    * feel.drive;
            next += (acceleration * alignment.max(0.) * DT).min(top - speed);
        }
    }
    r.vel = (heading * next.max(0.)).with_y(r.vel.y);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn running(speed: f32, breed: usize) -> Rider {
        let mut r = Rider::spawn(1, 0);
        r.grounded = true;
        r.pos = Vec3::new(52., 0.001, -22.);
        r.vel = Vec3::Z * speed;
        r.livery = crate::Appearance {
            breed,
            ..Default::default()
        }
        .pack();
        r
    }

    fn input(yaw: i16, forward: i8, side: i8) -> Input {
        Input {
            yaw,
            forward,
            side,
            slot: ARENA_MOVEMENT,
            ..Default::default()
        }
    }

    #[test]
    fn compensated_look_keeps_speed_and_draft() {
        for (speed, draft) in [(24., false), (30., false), (24., true), (8., false)] {
            let step = |i| {
                let mut r = running(speed, 0);
                move_breakaway_drafting(
                    ArenaId::Coop,
                    &mut r,
                    i,
                    false,
                    crate::VERSION,
                    None,
                    draft,
                );
                r
            };
            let straight = step(input(0, 127, 0));
            assert!(straight.grounded);
            if draft {
                assert!(straight.speed() > speed);
            }
            for i in [
                input(-16384, 0, 127),
                input(16384, 0, -127),
                input(-8192, 127, 127),
                input(i16::MIN, -127, 0),
            ] {
                let r = step(i);
                assert_eq!(r.yaw, i.yaw);
                assert!((r.vel - straight.vel).length() < 0.0001);
                assert_eq!(r.pos, straight.pos);
            }
        }
    }

    #[test]
    fn corner_cost_is_gradual_and_reverse_brakes_straight() {
        let mut r = running(24., 0);
        let mut reverse = r;
        let mut low = 24_f32;
        for tick in 1..=60 {
            drive(&mut r, Vec3::X, 1., false, false, None, false);
            drive(&mut reverse, Vec3::NEG_Z, 1., false, false, None, false);
            assert_eq!(reverse.vel.x, 0.);
            low = low.min(r.speed());
            if tick == 1 {
                assert!(r.vel.z > 23. && reverse.vel.z > 23. && r.vel.x > 0.);
            }
            if tick == 30 {
                assert!(r.vel.z > 0. && r.vel.x > 10.);
            }
            if [1, 15, 30, 45, 60].contains(&tick) {
                println!(
                    "tick {tick}: speed {:.2}, heading {:.1}, reverse {:.2}",
                    r.speed(),
                    heading_of(r.vel).to_degrees(),
                    reverse.vel.z
                );
            }
        }
        assert!((15.0..22.0).contains(&low));
        assert!(r.vel.z.abs() < 0.01 && reverse.vel.z < 0.);
    }

    #[test]
    fn breeds_trade_launch_for_grip_and_share_the_ceiling() {
        let mut launch = [0.; 3];
        let mut turn = [0.; 3];
        for breed in 0..3 {
            let mut r = running(0., breed);
            let mut corner = running(24., breed);
            for _ in 0..30 {
                drive(&mut r, Vec3::Z, 1., false, false, None, false);
                drive(&mut corner, Vec3::X, 1., false, false, None, false);
            }
            launch[breed] = r.speed();
            turn[breed] = heading_of(corner.vel);
            let mut trot = 30;
            while r.speed() < 10. && trot < 300 {
                drive(&mut r, Vec3::Z, 1., false, false, None, false);
                trot += 1;
            }
            let mut full = trot;
            while r.speed() < GALLOP_SPEED && full < 600 {
                drive(&mut r, Vec3::Z, 1., false, false, None, false);
                full += 1;
            }
            assert_eq!(r.speed(), GALLOP_SPEED);
            println!(
                "breed {breed} trot {trot} full {full} turn {:.1}",
                turn[breed].to_degrees()
            );
        }
        assert!(launch[2] > launch[0] && launch[0] > launch[1]);
        assert!(turn[1] > turn[0] && turn[0] > turn[2]);
    }

    #[test]
    fn no_camera_kick_on_jump_or_air_turn() {
        let mut r = running(24., 0);
        let mut i = input(8192, 0, 127);
        i.buttons = JUMP;
        assert!(move_breakaway_on(ArenaId::Coop, &mut r, i, false));
        assert_eq!(r.vel.with_y(0.), Vec3::Z * 24.);
        for _ in 0..15 {
            drive(&mut r, Vec3::X, 1., false, false, None, false);
        }
        assert!((r.speed() - 24.).abs() < 0.001 && r.vel.z > 23. && r.vel.x > 0.);
    }

    #[test]
    fn analog_half_drive_and_unpowered_coast() {
        let mut r = running(0., 0);
        for _ in 0..300 {
            drive(&mut r, Vec3::Z, 0.5, false, false, None, false);
        }
        assert_eq!(r.speed(), 12.);
        drive(&mut r, Vec3::ZERO, 1., true, false, None, false);
        assert!(r.vel.z < 12. && r.vel.z > 11.9);
    }
}
