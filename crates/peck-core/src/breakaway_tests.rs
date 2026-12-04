//! Breakaway (v52): split steering, Laser Eyes on speed, the EMP, airdrops
//! and the four gadgets.
use super::*;

const TWISTS: u16 = Twists::NOBODY_DIES | Twists::BREAKAWAY;
const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

fn game() -> Game {
    let rules = Rules {
        twists: Twists(TWISTS),
        ..Rules::default()
    };
    let mut game = Game::new(rules, 19);
    game.tick_no = 1000;
    game.started = Some(0);
    for id in [1, 2, 3] {
        let seat = game.start_seat(id, false);
        game.seats.insert(id, seat);
    }
    for (id, x) in [(1, 0.), (2, 60.), (3, -60.)] {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        r.pos = FIELD + Vec3::X * x;
        r.vel = Vec3::ZERO;
        r.yaw = 0;
        r.spawn_tick = 0;
    }
    game
}

fn place(game: &mut Game, id: u64, pos: Vec3, vel: Vec3) {
    let r = &mut game.seats.get_mut(&id).unwrap().r;
    r.pos = pos;
    r.vel = vel;
}

fn run(game: &mut Game, ticks: u32) {
    for _ in 0..ticks {
        game.tick_no += 1;
        game.run_breakaway();
    }
}

fn give(game: &mut Game, id: u64, gadget: Gadget) {
    let gear = game.seats.get_mut(&id).unwrap().gear.as_mut().unwrap();
    gear.gadget = gadget;
    gear.uses = gadget.uses();
}

fn press_use(game: &mut Game, id: u64) {
    let seat = game.seats.get_mut(&id).unwrap();
    seat.last.yaw = seat.r.yaw;
    seat.last.pitch = 0;
    seat.last.buttons = USE;
    run(game, 1);
    game.seats.get_mut(&id).unwrap().last.buttons = 0;
    run(game, 1);
}

fn thrown(game: &Game, id: u64) -> bool {
    game.rider(id).unwrap().kit.foot_ticks > 0
}

#[test]
fn steering_turns_the_bird_without_losing_speed() {
    let mut r = game().rider(1).unwrap();
    r.vel = Vec3::Z * 20.;
    r.grounded = true;
    let input = Input {
        forward: 1,
        side: 1,
        yaw: 12000,
        ..Default::default()
    };
    for _ in 0..30 {
        move_breakaway(ArenaId::Coop, &mut r, input, false, VERSION, None);
    }
    let heading = libm::atan2f(r.vel.x, r.vel.z);
    assert!(r.speed() > 19.5, "kept {} m/s", r.speed());
    // Half a second at 20 m/s turns about 45 degrees, to the right.
    assert!((0.6..1.0).contains(&heading), "turned {heading} rad");
    assert_eq!(r.yaw, 12000, "the rider still aims where they looked");
}

#[test]
fn a_gallop_turns_wider_than_a_trot() {
    assert!(breakaway_turn_rate(30.) < breakaway_turn_rate(20.));
    assert!(breakaway_turn_rate(20.) < breakaway_turn_rate(8.));
}

#[test]
fn laser_eyes_blink_pulse_and_beam_with_speed() {
    assert_eq!(LaserTier::at(4.), LaserTier::Blink);
    assert_eq!(LaserTier::at(14.), LaserTier::Pulse);
    assert_eq!(LaserTier::at(24.), LaserTier::Beam);
    let mut until = 0;
    assert_eq!(breakaway::hold_beam(&mut until, 22., 10), LaserTier::Beam);
    // A turn that drops below a gallop keeps the beam for a moment.
    assert_eq!(breakaway::hold_beam(&mut until, 15., 40), LaserTier::Beam);
    assert_eq!(breakaway::hold_beam(&mut until, 15., 60), LaserTier::Pulse);
}

#[test]
fn a_slow_crowd_brings_a_siren_then_a_blast_that_throws_it_apart() {
    let mut game = game();
    for (id, x) in [(1, 0.), (2, 4.), (3, -4.)] {
        place(&mut game, id, FIELD + Vec3::X * x, Vec3::ZERO);
    }
    run(&mut game, 3 * HZ);
    let siren = game
        .field
        .objects
        .iter()
        .any(|o| o.kind == ObjectKind::EmpWarning);
    assert!(siren, "three seconds of a slow crowd sound the siren");
    assert!(!thrown(&game, 1), "the siren warns before the blast");
    run(&mut game, EMP_WARNING_TICKS + 1);
    for id in [1, 2, 3] {
        assert!(thrown(&game, id), "rider {id} was thrown");
    }
    assert_eq!(game.emp_record(), (1, 3));
    // Thrown outward, away from the middle.
    assert!(game.rider(2).unwrap().vel.x > 10.);
    assert!(game.rider(3).unwrap().vel.x < -10.);
    // Nobody scores a natural EMP.
    assert!(game.seats.values().all(|s| s.r.score == 0));
}

#[test]
fn riding_out_of_the_ring_escapes_the_blast() {
    let mut game = game();
    for (id, x) in [(1, 0.), (2, 4.), (3, -4.)] {
        place(&mut game, id, FIELD + Vec3::X * x, Vec3::ZERO);
    }
    run(&mut game, 3 * HZ + 5);
    place(&mut game, 2, FIELD + Vec3::X * 40., Vec3::ZERO);
    run(&mut game, EMP_WARNING_TICKS);
    assert!(thrown(&game, 1) && thrown(&game, 3));
    assert!(!thrown(&game, 2));
}

#[test]
fn a_fast_crowd_is_left_alone() {
    let mut game = game();
    for (id, x) in [(1, 0.), (2, 4.), (3, -4.)] {
        place(&mut game, id, FIELD + Vec3::X * x, Vec3::Z * 20.);
    }
    for _ in 0..6 * HZ {
        for id in [1, 2, 3] {
            let r = &mut game.seats.get_mut(&id).unwrap().r;
            r.pos.z = 0.;
        }
        run(&mut game, 1);
    }
    assert_eq!(game.emp_record().0, 0);
}

#[test]
fn crates_fall_far_from_the_action_and_a_rider_takes_one() {
    let mut game = game();
    for (id, x) in [(1, 0.), (2, 6.), (3, 12.)] {
        place(&mut game, id, FIELD + Vec3::X * x, Vec3::Z * 22.);
    }
    run(&mut game, 1);
    let crates: Vec<Vec3> = game
        .field
        .objects
        .iter()
        .filter(|o| o.kind == ObjectKind::Crate)
        .map(|o| o.pos)
        .collect();
    assert_eq!(crates.len(), 2);
    for c in &crates {
        assert!(c.with_y(0.).distance(FIELD) > 45., "crate at {c}");
        assert!(c.y > 20., "it starts high up");
    }
    assert!(crates[0].distance(crates[1]) > 40., "the two land apart");
    run(&mut game, CRATE_FALL_TICKS);
    let ground = game
        .field
        .objects
        .iter()
        .find(|o| o.kind == ObjectKind::Crate)
        .unwrap()
        .pos;
    place(&mut game, 1, ground, Vec3::ZERO);
    run(&mut game, 1);
    assert_ne!(game.gadget(1), Gadget::None);
    let left = game
        .field
        .objects
        .iter()
        .filter(|o| o.kind == ObjectKind::Crate)
        .count();
    assert_eq!(left, 1);
}

#[test]
fn a_lasso_at_a_gallop_plucks_a_rider_off_and_a_slow_one_only_tugs() {
    let mut game = game();
    give(&mut game, 1, Gadget::Lasso);
    place(&mut game, 1, FIELD, Vec3::Z * 22.);
    place(&mut game, 2, FIELD + Vec3::Z * 12., Vec3::Z * 10.);
    press_use(&mut game, 1);
    assert!(thrown(&game, 2));
    assert_eq!(game.rider(1).unwrap().score, 1);
    assert_eq!(game.seats[&1].gear.unwrap().uses, 2);

    place(&mut game, 1, FIELD, Vec3::Z * 6.);
    place(&mut game, 3, FIELD + Vec3::Z * 12., Vec3::Z * 18.);
    press_use(&mut game, 1);
    assert!(!thrown(&game, 3));
    assert!(game.rider(3).unwrap().speed() < 10.);
}

#[test]
fn the_hot_egg_hatches_on_whoever_holds_it_and_scores_for_who_passed_it() {
    let mut game = game();
    give(&mut game, 1, Gadget::HotEgg);
    place(&mut game, 1, FIELD, Vec3::ZERO);
    place(&mut game, 2, FIELD + Vec3::X * 5., Vec3::ZERO);
    place(&mut game, 3, FIELD + Vec3::X * 60., Vec3::ZERO);
    press_use(&mut game, 1);
    assert_eq!(game.gadget(1), Gadget::None);
    // Rider 2 rides fast past rider 3 and hands it on.
    place(&mut game, 2, FIELD + Vec3::X * 58., Vec3::Z * 15.);
    run(&mut game, 1);
    place(&mut game, 2, FIELD + Vec3::X * 20., Vec3::ZERO);
    run(&mut game, 5 * HZ);
    assert!(thrown(&game, 3));
    assert!(!thrown(&game, 2));
    assert_eq!(game.rider(2).unwrap().score, 1);
}

#[test]
fn the_lightning_rod_calls_the_emp_on_its_wearer_who_scores_the_throws() {
    let mut game = game();
    give(&mut game, 1, Gadget::Rod);
    place(&mut game, 1, FIELD + Vec3::Z * 50., Vec3::ZERO);
    press_use(&mut game, 1);
    // The wearer rides into the others while the siren sounds.
    place(&mut game, 1, FIELD, Vec3::ZERO);
    place(&mut game, 2, FIELD + Vec3::X * 5., Vec3::ZERO);
    place(&mut game, 3, FIELD + Vec3::X * -8., Vec3::ZERO);
    run(&mut game, EMP_WARNING_TICKS);
    assert!(!thrown(&game, 1));
    assert!(thrown(&game, 2) && thrown(&game, 3));
    assert_eq!(game.rider(1).unwrap().score, 2);
}

#[test]
fn a_grappling_hook_swings_the_bird_round_its_anchor_at_speed() {
    let mut r = game().rider(1).unwrap();
    r.pos = FIELD;
    r.vel = Vec3::Z * 24.;
    let anchor = FIELD + Vec3::X * 10.;
    for _ in 0..40 {
        swing(&mut r, anchor, 10.);
        r.pos += r.vel * DT;
    }
    assert!(r.speed() > 23.);
    assert!(r.vel.x > 5., "swung round towards the anchor's side");
}

fn speeds(twists: u16) -> (usize, f32) {
    let rules = Rules {
        twists: Twists(twists),
        bots: 8,
        seats: 8,
        difficulty: 1,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 7);
    let (mut fast, mut samples, mut total) = (0, 0, 0.);
    for _ in 0..60 * HZ {
        let time = Time::at_tick(game.tick_no as u64 + 1, HZ).unwrap();
        game.tick(time).unwrap();
        for s in game.seats.values() {
            if s.r.hp > 0 && s.r.kit.foot_ticks == 0 {
                samples += 1;
                total += s.r.speed();
                fast += usize::from(s.r.speed() > 20.);
            }
        }
    }
    (100 * fast / samples.max(1), total / samples.max(1) as f32)
}

#[test]
#[ignore]
fn bot_speeds() {
    eprintln!("nobody dies: {:?}", speeds(Twists::NOBODY_DIES));
    eprintln!("breakaway: {:?}", speeds(TWISTS));
}

#[test]
fn eight_bots_play_breakaway() {
    let rules = Rules {
        twists: Twists(TWISTS),
        bots: 8,
        seats: 8,
        difficulty: 1,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 7);
    let (mut fast, mut samples) = (0, 0);
    let mut held = std::collections::BTreeSet::new();
    for _ in 0..4 * 60 * HZ {
        let time = Time::at_tick(game.tick_no as u64 + 1, HZ).unwrap();
        game.tick(time).unwrap();
        for (id, s) in &game.seats {
            if s.r.hp > 0 && s.r.kit.foot_ticks == 0 {
                samples += 1;
                fast += usize::from(s.r.speed() > 20.);
            }
            if s.gear.is_some_and(|g| g.gadget != Gadget::None) {
                held.insert((*id, s.gear.unwrap().gadget.code()));
            }
        }
        if game.outcome.is_some() {
            break;
        }
    }
    let gadget_scores = game
        .feed
        .recent()
        .filter(|k| matches!(k.weapon, Weapon::Lasso | Weapon::HotEgg | Weapon::Rod))
        .count();
    eprintln!(
        "breakaway bots: {}% above 20 m/s, EMPs {:?}, gadgets held {}, gadget scores in feed window {}",
        100 * fast / samples.max(1),
        game.emp_record(),
        held.len(),
        gadget_scores
    );
    assert!(!held.is_empty(), "bots fetch crates");
}

#[test]
#[ignore]
fn bot_trace() {
    let rules = Rules {
        twists: Twists(TWISTS),
        bots: 8,
        seats: 8,
        difficulty: 1,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 7);
    for n in 0..30 * HZ {
        let time = Time::at_tick(game.tick_no as u64 + 1, HZ).unwrap();
        game.tick(time).unwrap();
        if n % 30 == 0 {
            let s = &game.seats[&1001];
            eprintln!(
                "t{:>5} speed {:>5.1} fwd {:>4} side {:>4} slot {:>3} foot {} hp {} pos {:.0?} grounded {}",
                game.tick_no,
                s.r.speed(),
                s.last.forward,
                s.last.side,
                s.last.slot,
                s.r.kit.foot_ticks,
                s.r.hp,
                s.r.pos,
                s.r.grounded
            );
        }
    }
}
