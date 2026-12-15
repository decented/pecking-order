//! The arenas built for speed in rules v69, felt for: the Coop's wall and
//! roofs, the Glacier's pipe, the Flyover's gap, the Mesa's thermals, and
//! the ground that drives differently.
use super::*;
use crate::surface::Surface;

fn heading(to: Vec3) -> i16 {
    (libm::atan2f(to.x, to.z) * 10430.378) as i32 as i16
}

fn drive(yaw: i16, seq: u32, buttons: u8) -> Input {
    Input {
        yaw,
        forward: 127,
        slot: ARENA_MOVEMENT,
        seq,
        buttons,
        ..Default::default()
    }
}

/// A mounted rider at `pos` riding along `dir` at `speed`.
fn rider_at(pos: Vec3, dir: Vec3, speed: f32) -> Rider {
    let mut r = Rider::spawn(1, 0);
    r.pos = pos;
    r.vel = dir.normalize() * speed;
    r.yaw = heading(dir);
    r.grounded = true;
    r
}

/// One tick as the authority plays it, less the other riders: the move,
/// then the lifts.
fn tick(map: ArenaId, r: &mut Rider, i: Input, t: u32) {
    crate::movement::move_breakaway_on(map, r, i, false);
    crate::lifts::apply(map, t, r, i, VERSION);
}

#[test]
fn the_coop_wall_holds_a_gallop_round_the_bend() {
    let map = ArenaId::CoopOval;
    let centre = Vec3::new(0., 0., 58.);
    let line = 70.;
    let start = 1.2f32;
    let at = |a: f32| centre + Vec3::new(libm::cosf(a), 0., libm::sinf(a)) * line;
    let mut r = rider_at(
        at(start) + Vec3::Y * 8.9,
        Vec3::new(-libm::sinf(start), 0., libm::cosf(start)),
        28.,
    );
    let (mut low, mut slow) = (f32::MAX, f32::MAX);
    for t in 0..HZ * 3 / 2 {
        let out = (r.pos - centre).with_y(0.);
        let ahead = libm::atan2f(out.z, out.x) + 0.3;
        let i = drive(heading(at(ahead) - r.pos), t + 1, 0);
        tick(map, &mut r, i, t);
        low = low.min(r.pos.y);
        slow = slow.min(r.vel.with_y(0.).length());
    }
    println!("Coop wall: never below {low:.1} m, never under {slow:.1} m/s");
    assert!(low > 6. && slow > 25., "{low} {slow}");
}

#[test]
fn a_gallop_and_a_flap_jump_the_gap_between_the_henhouse_roofs() {
    let map = ArenaId::CoopOval;
    for (speed, flap, clears) in [(28., true, true), (30., false, false)] {
        let mut r = rider_at(Vec3::new(0., 7.7, 40.), Vec3::NEG_Z, speed);
        let (mut jumped, mut flapped) = (false, false);
        for t in 0..HZ * 2 {
            let mut buttons = 0;
            if !jumped && r.pos.z < 11. {
                buttons = JUMP;
                jumped = true;
            } else if flap && jumped && !flapped && r.vel.y < 0. {
                buttons = JUMP;
                flapped = true;
            }
            tick(map, &mut r, drive(heading(Vec3::NEG_Z), t + 1, buttons), t);
            if jumped && r.grounded {
                break;
            }
        }
        println!(
            "Coop roofs at {speed} m/s, flap {flap}: landed at {:?}",
            r.pos
        );
        assert_eq!(
            r.pos.z < -10. && r.pos.y > 7.,
            clears,
            "{speed} {flap} {:?}",
            r.pos
        );
    }
}

#[test]
fn a_feed_blower_throws_a_rider_up_to_glide() {
    let map = ArenaId::CoopOval;
    let mut r = rider_at(Vec3::new(0., 0.01, 98.), Vec3::NEG_Z, 0.);
    let mut top = 0f32;
    for t in 0..HZ * 2 {
        tick(map, &mut r, drive(heading(Vec3::NEG_Z), t + 1, 0), t);
        top = top.max(r.pos.y);
    }
    println!("blower: up to {top:.1} m");
    assert!(top > 9., "{top}");
}

#[test]
fn the_glacier_wall_sends_a_fast_rider_high() {
    let map = ArenaId::Glacier;
    for (speed, high) in [(30., 12.), (22., 6.)] {
        let mut r = rider_at(Vec3::new(12., 0.01, 30.), Vec3::Z, speed);
        let mut top = 0f32;
        for t in 0..HZ * 3 {
            tick(map, &mut r, drive(heading(Vec3::Z), t + 1, 0), t);
            top = top.max(r.pos.y);
        }
        println!("Glacier headwall at {speed} m/s: up to {top:.1} m");
        assert!(top > high, "{speed} {top}");
    }
}

#[test]
fn the_flyover_gap_wants_a_flap() {
    let map = ArenaId::Flyover;
    let ride = |speed: f32, flap: bool| {
        let mut r = rider_at(Vec3::new(40., 8.01, 0.), Vec3::NEG_X, speed);
        let (mut jumped, mut flapped) = (false, false);
        for t in 0..HZ * 3 {
            let mut buttons = 0;
            if !jumped && r.pos.x < 12. {
                buttons = JUMP;
                jumped = true;
            } else if flap && jumped && !flapped && r.vel.y < 0. {
                buttons = JUMP;
                flapped = true;
            }
            tick(map, &mut r, drive(heading(Vec3::NEG_X), t + 1, buttons), t);
            if jumped && r.grounded {
                break;
            }
        }
        r.pos
    };
    for (speed, flap, clears) in [(30., true, true), (24., true, true), (22., false, false)] {
        let landed = ride(speed, flap);
        println!("Flyover gap at {speed} m/s, flap {flap}: landed at {landed:?}");
        assert_eq!(landed.y > 7., clears, "{speed} {flap} {landed:?}");
    }
}

#[test]
fn the_chimney_thermal_carries_a_glider_to_the_needle() {
    let map = ArenaId::Mesa;
    let needle = Vec3::new(0., 11., 50.);
    let mut r = rider_at(Vec3::new(0., 0.01, -14.), Vec3::Z, 26.);
    let mut top = 0f32;
    let mut glided = 0;
    for t in 0..HZ * 4 {
        // Wings open once the climb is spent, and fold over the needle.
        let to = (needle - r.pos).with_y(0.);
        let held = !r.grounded && r.vel.y < 0. && to.length() > 5.;
        tick(
            map,
            &mut r,
            drive(heading(to), t + 1, if held { JUMP } else { 0 }),
            t,
        );
        if held && (r.vel.y + crate::lifts::GLIDE_SINK).abs() < 0.01 {
            glided += 1;
        }
        top = top.max(r.pos.y);
        if t > 20 && r.grounded {
            break;
        }
    }
    println!(
        "Mesa chimney: up to {top:.1} m, glided {glided} ticks, landed at {:?}",
        r.pos
    );
    assert!(glided > 10, "{glided}");
    assert!(
        r.pos.y > 10. && r.pos.with_y(0.).distance(needle.with_y(0.)) < 8.,
        "{:?}",
        r.pos
    );
}

#[test]
fn ice_will_not_steer_and_mud_bogs_a_gallop_down() {
    // Turn hard for a second: on ice the line hardly bends.
    let swing = |map: ArenaId, pos: Vec3| {
        let mut r = rider_at(pos, Vec3::NEG_Z, 24.);
        for t in 0..HZ {
            tick(map, &mut r, drive(heading(Vec3::X), t + 1, 0), t);
        }
        let v = r.vel.with_y(0.).normalize();
        libm::atan2f(v.x, -v.z).to_degrees()
    };
    let ice = swing(ArenaId::Glacier, Vec3::new(0., 0.01, -10.));
    let snow = swing(ArenaId::Glacier, Vec3::new(14., 0.01, -10.));
    println!("a second's hard turn: {ice:.0} degrees on ice, {snow:.0} on snow");
    assert!(ice < snow * 0.5, "{ice} {snow}");
    assert_eq!(
        Surface::under(ArenaId::Glacier, Vec3::new(0., 0.01, -10.), VERSION),
        Surface::Slick
    );
    // Three seconds flat out across a field: mud holds a gallop well down.
    let gallop = |pos: Vec3| {
        let mut r = rider_at(pos, Vec3::Z, 24.);
        for t in 0..HZ * 3 {
            tick(
                ArenaId::Polder,
                &mut r,
                drive(heading(Vec3::Z), t + 1, 0),
                t,
            );
        }
        r.vel.with_y(0.).length()
    };
    let field = Vec3::new(-58., 0.01, -20.);
    assert_eq!(
        Surface::under(ArenaId::Polder, field, VERSION),
        Surface::Mud
    );
    let mud = gallop(field);
    println!("three seconds in the mud: {mud:.1} m/s");
    assert!(mud < 18., "{mud}");
    // None of it before v69.
    assert_eq!(Surface::under(ArenaId::Polder, field, 68), Surface::Firm);
}

/// A rider driven by `input` on `map` from `place`, by the authority and by
/// its own prediction: the worst gap between them until the authority
/// throws the rider (on foot, beside a loose bird this does not show the
/// predictor, they part), and the authority's rider at the end. A throw the
/// prediction did not see coming counts as a gap of a kilometre.
fn agree(
    map: ArenaId,
    place: impl Fn(&mut Rider),
    input: impl Fn(&Rider, u32) -> Input,
    ticks: u32,
) -> (f32, Rider) {
    let mut g = Game::new(
        Rules {
            twists: Twists::STANDARD,
            map,
            bots: 0,
            ..Rules::default()
        },
        42,
    )
    .past_opening();
    let mut seat = g.start_seat(1, false);
    place(&mut seat.r);
    g.seats.insert(1, seat);
    let mut predictor = RiderPredictor::default();
    let mut worst = 0f32;
    for seq in 1..=ticks {
        let snap = g.snapshot(1).unwrap();
        predictor.observe_rivals(&snap, None);
        let mut r = snap.own;
        let i = input(&r, seq);
        predictor.step_with_rivals(
            &mut r,
            i,
            false,
            g.tick_no + 1,
            &snap.arena,
            &snap.others,
            &[],
        );
        g.seats.get_mut(&1).unwrap().pending.insert(i.seq, i);
        g.tick(Time::at_tick(u64::from(g.tick_no) + 1, HZ).unwrap())
            .unwrap();
        let truth = g.rider(1).unwrap();
        if truth.kit.foot_ticks > 0 {
            if r.kit.foot_ticks == 0 {
                worst = 1000.;
            }
            break;
        }
        worst = worst.max(r.pos.distance(truth.pos));
    }
    (worst, g.rider(1).unwrap())
}

#[test]
fn crossed_up_off_the_oil_throws_a_rider_and_prediction_agrees() {
    let map = ArenaId::Flyover;
    let place = |r: &mut Rider| {
        r.pos = Vec3::new(0., 0.01, -6.);
        r.vel = Vec3::Z * 28.;
        r.yaw = 0;
        r.grounded = true;
    };
    // Steering square across the line as the slide leaves the oil.
    let (worst, thrown) = agree(map, place, |_, seq| drive(heading(Vec3::X), seq, 0), 80);
    println!(
        "crossed up off the oil: thrown {}, prediction off by {worst} m",
        thrown.kit.foot_ticks > 0
    );
    assert!(thrown.kit.foot_ticks > 0, "{thrown:?}");
    assert!(worst < 0.001, "{worst}");
    // Straight off it, nothing happens.
    let (worst, kept) = agree(map, place, |_, seq| drive(heading(Vec3::Z), seq, 0), 80);
    assert_eq!(kept.kit.foot_ticks, 0);
    assert!(worst < 0.001, "{worst}");
}

#[test]
fn a_launch_and_a_glide_play_the_same_on_the_authority_and_in_prediction() {
    let map = ArenaId::Cinder;
    let place = |r: &mut Rider| {
        r.pos = Vec3::new(-20., 0.01, 0.);
        r.vel = Vec3::X * 26.;
        r.yaw = heading(Vec3::X);
        r.grounded = true;
    };
    let (worst, end) = agree(
        map,
        place,
        |r, seq| {
            let held = !r.grounded && r.vel.y < 0.;
            drive(heading(Vec3::X), seq, if held { JUMP } else { 0 })
        },
        HZ * 2,
    );
    println!(
        "geyser: ended at {:?}, prediction off by {worst} m",
        end.pos
    );
    assert!(worst < 0.001, "{worst}");
}
