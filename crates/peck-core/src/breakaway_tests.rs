//! Breakaway (v52): split steering, Laser Eyes on speed, the EMP, airdrops
//! and the four gadgets.
use super::*;

const TWISTS: u16 = Twists::NOBODY_DIES | Twists::BREAKAWAY;
const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

fn game() -> Game {
    game_with_twists(Twists(TWISTS))
}

fn game_with_twists(twists: Twists) -> Game {
    let rules = Rules {
        twists,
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
    game.schema = INVENTORY_VERSION;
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

fn falling_crate(game: &mut Game) -> (u32, Vec3, Gadget) {
    run(game, 1);
    let object = game
        .field
        .objects
        .iter()
        .find(|o| o.kind == ObjectKind::Crate)
        .unwrap();
    (
        object.id,
        object.pos - Vec3::Y * CRATE_DROP_HEIGHT,
        Gadget::from_code(object.yaw as u8),
    )
}

#[test]
fn a_fresh_use_at_a_landed_crate_swaps_instead_of_firing_from_inventory_rules() {
    for schema in [INVENTORY_VERSION - 1, INVENTORY_VERSION] {
        let mut game = game();
        game.schema = schema;
        let (object, ground, incoming) = falling_crate(&mut game);
        run(&mut game, CRATE_FALL_TICKS - 1);
        place(&mut game, 1, ground, Vec3::ZERO);
        give(&mut game, 1, Gadget::Rod);

        press_use(&mut game, 1);

        // Under older rules the rod fires first, then the empty slot takes the crate.
        assert_eq!(game.gadget(1), incoming);
        assert_eq!(game.seats[&1].gear.unwrap().uses, incoming.uses());
        assert!(!game.field.objects.iter().any(|o| o.id == object));
        assert_eq!(
            game.field
                .objects
                .iter()
                .any(|o| o.kind == ObjectKind::EmpWarning && o.owner == 1),
            schema < INVENTORY_VERSION
        );
    }
}

#[test]
fn a_falling_crate_does_not_take_precedence_over_gadget_use() {
    let mut game = game();
    game.schema = INVENTORY_VERSION;
    let (object, ground, _) = falling_crate(&mut game);
    place(&mut game, 1, ground, Vec3::ZERO);
    give(&mut game, 1, Gadget::Rod);

    press_use(&mut game, 1);

    assert_eq!(game.gadget(1), Gadget::None);
    assert!(game.field.objects.iter().any(|o| o.id == object));
    assert!(
        game.field
            .objects
            .iter()
            .any(|o| o.kind == ObjectKind::EmpWarning && o.owner == 1)
    );
}

#[test]
fn swapping_requires_a_fresh_press_while_mounted() {
    let mut game = game();
    game.schema = INVENTORY_VERSION;
    let (object, ground, incoming) = falling_crate(&mut game);
    run(&mut game, CRATE_FALL_TICKS);
    place(&mut game, 1, ground, Vec3::ZERO);
    give(&mut game, 1, Gadget::Rod);
    let seat = game.seats.get_mut(&1).unwrap();
    seat.r.kit.foot_ticks = 1;
    seat.last.buttons = USE;
    run(&mut game, 1);
    assert_eq!(game.gadget(1), Gadget::Rod);
    assert!(game.field.objects.iter().any(|o| o.id == object));

    game.seats.get_mut(&1).unwrap().r.kit.foot_ticks = 0;
    run(&mut game, 2);
    assert_eq!(game.gadget(1), Gadget::Rod);
    assert!(game.field.objects.iter().any(|o| o.id == object));

    game.seats.get_mut(&1).unwrap().last.buttons = 0;
    run(&mut game, 1);
    press_use(&mut game, 1);
    assert_eq!(game.gadget(1), incoming);
    assert!(!game.field.objects.iter().any(|o| o.id == object));
}

#[test]
fn breakaway_leaves_weapon_pad_timers_alone_from_inventory_rules() {
    for schema in [
        CHARGED_VERSION - 1,
        INVENTORY_VERSION - 1,
        INVENTORY_VERSION,
    ] {
        let mut game = game();
        game.schema = schema;
        game.field.pads.fill(42);

        run(&mut game, 1);

        for (i, (item, _)) in game.rules.map.pads().iter().enumerate() {
            let suppressed = schema < INVENTORY_VERSION
                && item.weapon().is_some()
                && (schema < CHARGED_VERSION || *item != Item::Egg);
            let expected = if suppressed {
                game.tick_no + 60 * HZ
            } else {
                42
            };
            assert_eq!(game.field.pads[i], expected, "schema {schema}, pad {i}");
        }
    }
}

#[test]
fn gadget_reach_advice_matches_a_real_press_at_the_range_boundary() {
    for (gadget, distance, expected) in [
        (Gadget::Lasso, 29.9, true),
        (Gadget::Lasso, 30., false),
        (Gadget::HotEgg, 8.9, true),
        (Gadget::HotEgg, 9., false),
    ] {
        let mut g = game();
        give(&mut g, 1, gadget);
        place(&mut g, 2, FIELD + Vec3::Z * distance, Vec3::ZERO);
        let frame = g.snapshot(1).unwrap();
        assert_eq!(
            frame.gadget_in_range(Vec3::Z),
            expected,
            "{gadget:?} at {distance}"
        );
        press_use(&mut g, 1);
        let uses = g.seats[&1].gear.unwrap().uses;
        assert_eq!(uses < gadget.uses(), expected, "{gadget:?} at {distance}");
    }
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

/// The client's predictor must agree with the authority tick by tick, or a
/// LAN rider sees their bird snap back: steering, coasting, the laser tiers
/// and the hook swing all run on both sides.
#[test]
fn the_client_predicts_steering_lasers_and_the_hook_exactly() {
    let mut game = game();
    // A long run on the Coop's back straight, clear of the other riders.
    place(&mut game, 1, Vec3::new(46., 0.16, -56.), Vec3::ZERO);
    place(&mut game, 2, Vec3::new(-46., 0.16, 56.), Vec3::ZERO);
    place(&mut game, 3, Vec3::new(-46., 0.16, -56.), Vec3::ZERO);
    let script = |seq: u32| -> Input {
        let t = seq;
        let mut buttons = 0;
        // Fire in bursts: blinks when slow, the beam once galloping.
        if t % 40 < 12 {
            buttons |= FIRE;
        }
        if (300..420).contains(&t) {
            buttons |= USE;
        }
        Input {
            seq,
            forward: if (500..560).contains(&t) { 0 } else { 127 },
            side: match t {
                120..150 => 127,
                200..260 => -127,
                330..400 => 90,
                _ => 0,
            },
            yaw: (t as i32 * 40 % 65536 - 32768) as i16,
            pitch: -800,
            buttons,
            ..Default::default()
        }
    };
    let mut motion = RiderPredictor::default();
    let mut rider = game.rider(1).unwrap();
    let mut worst = (0_f32, 0);
    // A LAN client runs about six ticks ahead of its last snapshot.
    let lead = 6;
    let mut hooked = 0;
    let mut beamed = 0;
    for seq in 1..=600 {
        if seq == 280 {
            give(&mut game, 1, Gadget::Hook);
        }
        let snap = game.snapshot(1).unwrap();
        motion.observe_rivals(&snap, None);
        // The client restarts from the authority's state at each
        // acknowledgement and predicts on its own in between.
        if seq % lead == 1 {
            rider = game.rider(1).unwrap();
            motion.reconcile(seq - 1, true);
        }
        let input = script(seq);
        let tick = game.tick_no + 1;
        let others = snap.others.clone();
        motion.step_with_rivals(&mut rider, input, false, tick, &snap.arena, &others, &[]);
        game.seats.get_mut(&1).unwrap().last = input;
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        let truth = game.rider(1).unwrap();
        let error = rider.pos.distance(truth.pos) + rider.vel.distance(truth.vel) / HZ as f32;
        if error > worst.0 {
            worst = (error, seq);
        }
        if !(300..430).contains(&seq) {
            assert!(error < 1e-4, "{error} m off at {seq}, away from the hook");
        }
        let view = game.breakaway_view(1).unwrap();
        hooked += u32::from(view.hook().is_some());
        beamed += u32::from(view.beam);
        assert_eq!(rider.kit.slots, truth.kit.slots, "laser kit at {seq}");
    }
    assert!(hooked > 10, "the hook never caught ({hooked})");
    assert!(beamed > 10, "never galloped into the beam ({beamed})");
    // The hook's length is read from snapshots, so a swing can drift by
    // a centimetre or two between acknowledgements (from v58 a swing past
    // the gallop carries its speed a moment longer): nobody sees that.
    assert!(
        worst.0 < 0.03,
        "worst disagreement {} m at tick {}",
        worst.0,
        worst.1
    );
}

/// A full LAN room under Breakaway, with crates, sirens and gadgets in
/// play, must still fit every snapshot in one packet.
#[test]
fn a_full_breakaway_room_fits_every_snapshot_in_a_packet() {
    let rules = Rules {
        twists: Twists(TWISTS),
        bots: 16,
        seats: 16,
        difficulty: 2,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 11);
    let mut largest = 0;
    let (mut checked, mut missing) = (0, 0);
    for _ in 0..3 * 60 * HZ {
        let time = Time::at_tick(game.tick_no as u64 + 1, HZ).unwrap();
        game.tick(time).unwrap();
        if game.tick_no.is_multiple_of(7) {
            for &id in game.seats.keys() {
                let snap = game.snapshot(id).unwrap();
                largest = largest.max(encode(&snap).len());
                let me = game.rider(id).unwrap().pos;
                for o in &game.field.objects {
                    let wanted = match o.kind {
                        ObjectKind::EmpWarning | ObjectKind::EmpBlast | ObjectKind::HotEgg => {
                            o.pos.distance(me) < 40.
                        }
                        ObjectKind::Crate => true,
                        _ => false,
                    };
                    if wanted {
                        checked += 1;
                        if !snap.arena.objects.iter().any(|v| v.id == o.id) {
                            missing += 1;
                        }
                    }
                }
            }
        }
        if game.outcome.is_some() {
            break;
        }
    }
    eprintln!(
        "largest breakaway snapshot {largest} bytes, {missing} of {checked} key objects missing"
    );
    assert!(largest <= 1023, "{largest} bytes");
    // Only a packet already full of riders, down to its last four objects,
    // may leave one out (the EMP banner travels in the seat's own view).
    assert!(
        missing * 200 < checked,
        "{missing} of {checked} EMPs, eggs and crates left out"
    );
}

#[test]
#[ignore = "diagnostic"]
fn spawn_facing() {
    for twists in [Twists::NOBODY_DIES, TWISTS] {
        let rules = Rules {
            twists: Twists(twists),
            ..Rules::default()
        };
        let mut game = Game::new(rules, 3);
        for id in [1, 2] {
            let seat = game.start_seat(id, false);
            game.seats.insert(id, seat);
        }
        let r = game.rider(1).unwrap();
        eprintln!(
            "twists {twists}: start yaw {} spawn_yaw {} pos {:?}",
            r.yaw, r.spawn_yaw, r.pos
        );
        for t in 0..240 {
            let time = Time::at_tick(game.tick_no as u64 + 1, HZ).unwrap();
            game.tick(time).unwrap();
            if t % 20 == 0 {
                eprint!("{:.1} ", game.rider(1).unwrap().speed());
            }
        }
        eprintln!();
        let r = game.rider(1).unwrap();
        eprintln!("  after: yaw {} pos {:?} speed {}", r.yaw, r.pos, r.speed());
    }
}

#[test]
#[ignore = "diagnostic"]
fn coast_decay() {
    for start in [4., 8., 14., 20., 28.] {
        let mut r = game().rider(1).unwrap();
        r.pos = FIELD - Vec3::Z * 40.;
        r.vel = Vec3::Z * start;
        r.grounded = true;
        eprint!("from {start}: ");
        for t in 0..300 {
            move_breakaway(
                ArenaId::Coop,
                &mut r,
                Input::default(),
                false,
                VERSION,
                None,
            );
            if t % 30 == 0 {
                eprint!("{:.1}@{:.0} ", r.speed(), r.pos.z);
            }
        }
        eprintln!();
    }
}

/// A Breakaway bird left alone on the grid settles where it stands, as in
/// the classic rules: it doesn't coast off into a wall before its rider
/// touches a key.
#[test]
fn an_untouched_bird_stays_on_the_grid() {
    for twists in [Twists::NOBODY_DIES, TWISTS] {
        let rules = Rules {
            twists: Twists(twists),
            ..Rules::default()
        };
        let mut game = Game::new(rules, 3);
        for id in [1, 2] {
            let seat = game.start_seat(id, false);
            game.seats.insert(id, seat);
        }
        let start = game.rider(1).unwrap().pos;
        for _ in 0..240 {
            let time = Time::at_tick(game.tick_no as u64 + 1, HZ).unwrap();
            game.tick(time).unwrap();
        }
        let r = game.rider(1).unwrap();
        assert!(r.speed() < 0.5, "still rolling at {} m/s", r.speed());
        assert!(
            r.pos.distance(start) < 3.,
            "drifted {} m",
            r.pos.distance(start)
        );
    }
}

/// Let go of forward at a gallop and the bird coasts on, easing off, then
/// stops once it drops below a trot.
#[test]
fn letting_go_coasts_then_stops() {
    let mut r = game().rider(1).unwrap();
    r.pos = FIELD - Vec3::Z * 40.;
    r.vel = Vec3::Z * 20.;
    r.grounded = true;
    for _ in 0..HZ {
        move_breakaway(
            ArenaId::Coop,
            &mut r,
            Input::default(),
            false,
            VERSION,
            None,
        );
    }
    assert!(
        (12.0..17.0).contains(&r.speed()),
        "{} m/s after a second",
        r.speed()
    );
    for _ in 0..3 * HZ {
        move_breakaway(
            ArenaId::Coop,
            &mut r,
            Input::default(),
            false,
            VERSION,
            None,
        );
    }
    assert!(r.speed() < 0.5, "{} m/s after four seconds", r.speed());
}

#[test]
fn the_view_rides_with_the_bird_like_a_driver() {
    // The client turns its view by `breakaway_steer` each tick, so a rider
    // looking off to one side keeps looking that far off the bird's line
    // while the keys turn it, and the look never steers the bird.
    let mut r = game().rider(1).unwrap();
    r.pos = FIELD - Vec3::Z * 30.;
    r.vel = Vec3::Z * 14.;
    r.grounded = true;
    let offset = 0.9_f32;
    let mut yaw = offset;
    let heading = |r: &Rider| r.vel.x.atan2(r.vel.z);
    for tick in 0..HZ {
        let i = Input {
            forward: 127,
            side: if tick < HZ / 2 { 127 } else { -127 },
            yaw: (yaw * 10430.378) as i32 as i16,
            ..Default::default()
        };
        yaw += breakaway_steer(&r, i);
        move_breakaway(ArenaId::Coop, &mut r, i, false, VERSION, None);
        let off = (yaw - heading(&r) + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
            - std::f32::consts::PI;
        assert!(
            (off - offset).abs() < 1e-3,
            "tick {tick}: view {off} off the line"
        );
    }
    // Looking around alone leaves the line alone.
    let before = heading(&r);
    for tick in 0..HZ / 2 {
        let i = Input {
            forward: 127,
            yaw: (tick as f32 * 0.1 * 10430.378) as i32 as i16,
            ..Default::default()
        };
        assert_eq!(breakaway_steer(&r, i), 0.);
        move_breakaway(ArenaId::Coop, &mut r, i, false, VERSION, None);
    }
    assert!((heading(&r) - before).abs() < 1e-3);
}

#[test]
fn nothing_fires_below_a_trot() {
    let game = game();
    let mut r = game.rider(1).unwrap();
    r.vel = Vec3::Z * 4.;
    let mut until = 0;
    assert_eq!(
        breakaway::rider_tier(&mut until, &r, 50, VERSION),
        LaserTier::Cold
    );
    assert_eq!(
        breakaway::rider_tier(&mut until, &r, 50, 53),
        LaserTier::Blink,
        "v53 replays still blink"
    );
    for buttons in [FIRE, MELEE] {
        let input = Input {
            buttons,
            ..Default::default()
        };
        let mut slow = r;
        slow.recharge = 0;
        let shot = super::weapons::trigger(
            1,
            &mut slow,
            input,
            60,
            0,
            None,
            crate::matchplay::WEAPONS_VERSION - 1,
            LaserTier::Cold,
        );
        assert!(shot.is_none(), "{buttons:#x} fired at a walk");
        // A rival alongside is no excuse for a peck either.
        let shot = super::weapons::trigger(
            1,
            &mut slow,
            input,
            61,
            0,
            Some(r.pos),
            crate::matchplay::WEAPONS_VERSION - 1,
            LaserTier::Cold,
        );
        assert!(shot.is_none());
    }
    r.vel = Vec3::Z * 12.;
    r.recharge = 0;
    let tier = breakaway::rider_tier(&mut until, &r, 70, VERSION);
    assert_eq!(tier, LaserTier::Pulse);
    let input = Input {
        buttons: FIRE,
        ..Default::default()
    };
    assert!(
        super::weapons::trigger(1, &mut r, input, 70, 0, None, VERSION, tier).is_some(),
        "a trot fires"
    );
}

#[test]
fn running_grows_the_egg_and_a_full_one_bursts_wider() {
    let mut r = Rider::spawn(1, 0);
    r.kit.foot_ticks = 0;
    r.kit.slots[0] = Slot {
        weapon: Weapon::Egg,
        ammo: 5,
    };
    r.kit.selected = 1;
    r.vel = Vec3::Z * 30.;
    let idle = Input::default();
    let mut until = 0;
    // Two seconds of a gallop fills it; a walk lets it shrink away.
    for tick in 0..130 {
        let tier = breakaway::rider_tier(&mut until, &r, tick, VERSION);
        assert!(super::weapons::trigger(1, &mut r, idle, tick, 0, None, VERSION, tier).is_none());
    }
    assert_eq!(r.kit.charge, breakaway::EGG_FULL);
    let mut walk = r;
    walk.vel = Vec3::Z * 4.;
    for tick in 130..150 {
        let tier = breakaway::rider_tier(&mut until, &walk, tick, VERSION);
        super::weapons::trigger(1, &mut walk, idle, tick, 0, None, VERSION, tier);
    }
    assert_eq!(walk.kit.charge, breakaway::EGG_FULL - 40);
    // Before v55 nothing grows.
    let mut old = r;
    old.kit.charge = 0;
    super::weapons::trigger(1, &mut old, idle, 200, 0, None, 54, LaserTier::Beam);
    assert_eq!(old.kit.charge, 0);
    // The full egg carries its charge into the air.
    r.recharge = 0;
    let fire = Input {
        buttons: FIRE,
        ..Default::default()
    };
    let shot = super::weapons::trigger(1, &mut r, fire, 300, 0, None, VERSION, LaserTier::Beam)
        .expect("a gallop throws");
    assert_eq!(shot.charge, breakaway::EGG_FULL + 1);
    assert_eq!(r.kit.charge, 0, "the next egg starts small");

    // A full egg reaches a rival five metres off; a small one doesn't.
    for (charge, reaches) in [(breakaway::EGG_FULL, true), (0, false)] {
        let mut g = game();
        let rival = FIELD + Vec3::new(0., 0., 30.);
        place(&mut g, 2, rival, Vec3::ZERO);
        let mut egg = super::weapons::object(
            ObjectKind::Egg,
            1,
            rival + Vec3::new(5., 1., 0.),
            Vec3::ZERO,
            0,
        );
        egg.yaw = i16::from(charge) + 1;
        g.explode(&egg, None);
        assert_eq!(g.rider(2).unwrap().hp < 100, reaches, "charge {charge}");
    }
}

#[test]
fn egg_pads_come_back_from_v55() {
    for (schema, open) in [(54, false), (INVENTORY_VERSION, true), (VERSION, false)] {
        let mut g = game();
        g.schema = schema;
        run(&mut g, 1);
        let pads = g.rules.map.pads();
        for (i, (item, _)) in pads.iter().enumerate() {
            if *item == Item::Egg {
                assert_eq!(g.field.pads[i] <= g.tick_no, open, "v{schema}");
            }
        }
    }
}

fn speed_kills() -> Game {
    let mut game = game();
    game.twists = Some(Twists::STANDARD);
    game.rules.twists = Twists::STANDARD;
    game
}

#[test]
fn speed_kills_is_breakaway_with_kills_from_v57() {
    let mut g = speed_kills();
    assert!(g.breakaway_on() && g.speed_hits_on());
    assert!(Twists::STANDARD.standard() && Twists::STANDARD.speed_kills());
    assert!(!Twists(TWISTS).speed_kills() && !Twists::default().standard());
    // Before v57 Breakaway needed Nobody dies: the bit alone did nothing.
    g.schema = SPEED_KILLS_VERSION - 1;
    assert!(!g.breakaway_on() && !g.speed_hits_on());
}

#[test]
fn under_speed_kills_a_galloping_rider_hits_harder_and_riders_die() {
    let hit = |speed: f32| {
        let mut g = speed_kills();
        place(&mut g, 1, FIELD, Vec3::Z * speed);
        g.damage(1, 2, 40, false, Weapon::Egg, FIELD, true);
        100 - g.rider(2).unwrap().hp
    };
    let (slow, fast) = (hit(5.), hit(MAX_RIDE_SPEED));
    assert_eq!((slow, fast), (32, 56), "a walk hits 0.8x, flat out 1.4x");
    // A hit that empties a mounted rider throws them; the next one kills,
    // and the kill scores.
    let mut g = speed_kills();
    g.damage(1, 2, 200, false, Weapon::Egg, FIELD, true);
    assert!(thrown(&g, 2) && g.rider(2).unwrap().dead == 0);
    assert_eq!(g.rider(1).unwrap().score, 0, "a throw is not a kill");
    g.tick_no += 30;
    g.seats.get_mut(&2).unwrap().r.kit.foot_ticks = 30;
    g.damage(1, 2, 200, false, Weapon::Egg, FIELD, true);
    assert!(g.rider(2).unwrap().dead > 0, "a rider on foot dies");
    assert_eq!(g.rider(1).unwrap().score, 1);
}

#[test]
fn a_rider_takes_the_egg_launcher_off_its_pad_from_v57() {
    for (schema, takes) in [(SPEED_KILLS_VERSION - 1, false), (INVENTORY_VERSION, true)] {
        let mut g = game();
        g.schema = schema;
        run(&mut g, 1);
        let (i, at) = g
            .rules
            .map
            .pads()
            .iter()
            .enumerate()
            .find(|(_, (item, _))| *item == Item::Egg)
            .map(|(i, (_, at))| (i, *at))
            .unwrap();
        assert!(g.field.pads[i] <= g.tick_no, "the egg pad is live");
        place(&mut g, 1, at, Vec3::ZERO);
        g.interact(&[]);
        let held = g
            .rider(1)
            .unwrap()
            .kit
            .slots
            .iter()
            .any(|s| s.weapon == Weapon::Egg && s.ammo > 0);
        assert_eq!(held, takes, "v{schema}");
    }
}

#[test]
fn crate_snapshot_stops_descending_on_the_first_collectible_tick() {
    let mut g = game();
    let (id, _, _) = falling_crate(&mut g);
    let falling = |g: &Game| {
        g.snapshot(1)
            .unwrap()
            .arena
            .objects
            .iter()
            .find(|o| o.id == id)
            .unwrap()
            .velocity[1]
            < 0
    };
    assert!(falling(&g));
    run(&mut g, CRATE_FALL_TICKS - 1);
    assert!(falling(&g));
    run(&mut g, 1);
    assert!(!falling(&g));
}

#[test]
fn standard_weapons_only_arrive_by_air_and_keep_the_gadget() {
    for map in ArenaId::ALL {
        let mut g = speed_kills();
        g.rules.map = map;
        give(&mut g, 1, Gadget::Hook);
        for (item, pos) in map.pads() {
            if item.weapon().is_some() {
                place(&mut g, 1, *pos, Vec3::ZERO);
                g.interact(&[]);
                assert_eq!(g.rider(1).unwrap().kit.selected, 0);
            }
        }
        run(&mut g, 1);
        let snap = g.snapshot(1).unwrap();
        let drops: Vec<_> = snap
            .arena
            .objects
            .iter()
            .filter_map(|o| {
                Some((
                    o.crate_weapon()?,
                    unpack(o.xyz) - Vec3::Y * CRATE_DROP_HEIGHT,
                ))
            })
            .collect();
        assert_eq!(drops.len(), 3);
        assert_ne!(drops[0].0, drops[1].0);
        assert!(drops[0].1.distance(drops[1].1) > 30.);
        let (weapon, at) = drops[0];
        place(&mut g, 1, at, Vec3::ZERO);
        run(&mut g, CRATE_FALL_TICKS - 1);
        assert_eq!(g.rider(1).unwrap().kit.selected, 0);
        run(&mut g, 1);
        assert_eq!(g.rider(1).unwrap().kit.handheld(), weapon);
        assert_eq!(g.gadget(1), Gadget::Hook);
        assert_eq!(g.pickups[..3].iter().sum::<u32>(), 1);
        let rider = &mut g.seats.get_mut(&1).unwrap().r;
        rider.kit.foot_ticks = 30;
        rider.hp = 1;
        g.damage(2, 1, 10, false, Weapon::Laser, at, true);
        assert!(g.rider(1).unwrap().dead > 0);
        assert!(
            !g.field
                .objects
                .iter()
                .any(|o| o.kind.dropped_weapon().is_some())
        );
    }
}

#[test]
fn full_ammo_does_not_waste_a_crate_and_later_refills_without_switching() {
    let mut g = speed_kills();
    run(&mut g, 1);
    let snap = g.snapshot(1).unwrap();
    let o = snap
        .arena
        .objects
        .iter()
        .find(|o| o.crate_weapon().is_some())
        .unwrap();
    let weapon = o.crate_weapon().unwrap();
    let ammo = Balance::current().ammo(weapon);
    let pos = unpack(o.xyz) - Vec3::Y * CRATE_DROP_HEIGHT;
    place(&mut g, 1, pos, Vec3::ZERO);
    let kit = &mut g.seats.get_mut(&1).unwrap().r.kit;
    kit.collect(Slot { weapon, ammo }, false);
    kit.choose(1, false, false);
    run(&mut g, CRATE_FALL_TICKS);
    assert!(g.field.objects.iter().any(|v| v.id == o.id));
    g.seats.get_mut(&1).unwrap().r.kit.slots[0].ammo -= 1;
    run(&mut g, 1);
    let kit = g.rider(1).unwrap().kit;
    assert_eq!(kit.slots[0].ammo, ammo);
    assert_eq!(kit.selected, 0);
    assert!(!g.field.objects.iter().any(|v| v.id == o.id));
}

#[test]
fn riding_over_a_gadget_replaces_or_refills_without_pressing_use() {
    for full in [false, true] {
        let mut g = speed_kills();
        let (id, at, incoming) = falling_crate(&mut g);
        let old = Gadget::ALL.into_iter().find(|g| *g != incoming).unwrap();
        give(&mut g, 1, if full { incoming } else { old });
        place(&mut g, 1, at, Vec3::ZERO);
        run(&mut g, CRATE_FALL_TICKS);
        assert_eq!(g.gadget(1), incoming);
        // Taken either way: a gadget already held takes its second load.
        assert!(!g.field.objects.iter().any(|o| o.id == id));
        // A second of the same stacks on top of what is left (v68).
        let held = g.seats[&1].gear.unwrap().uses;
        let stacked = if full {
            incoming.uses() * 2
        } else {
            incoming.uses()
        };
        assert_eq!(held, stacked);
    }
}

#[test]
fn the_mount_button_cannot_spend_a_gadget_on_the_remount_tick() {
    let mut g = speed_kills();
    let at = Vec3::new(0., 0.001, -32.);
    place(&mut g, 1, at - Vec3::Z * 1.4, Vec3::ZERO);
    give(&mut g, 1, Gadget::Rod);
    let seat = g.seats.get_mut(&1).unwrap();
    seat.r.kit.foot_ticks = 60;
    seat.r.hp = 1;
    seat.last.buttons = USE;
    g.field
        .add(weapons::object(ObjectKind::Bird, 1, at, Vec3::ZERO, 0));
    g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ).unwrap())
        .unwrap();
    assert_eq!(g.rider(1).unwrap().kit.foot_ticks, 0);
    assert_eq!(g.gadget(1), Gadget::Rod);
    assert_eq!(g.emp_record().0, 0);
}

fn before_stationary_emp() -> Game {
    before_stationary_emp_with(Twists(TWISTS))
}

fn before_stationary_emp_with(twists: Twists) -> Game {
    let mut g = game_with_twists(twists);
    for (id, x) in [(1, 0.), (2, 4.), (3, -4.)] {
        place(&mut g, id, FIELD + Vec3::X * x, Vec3::ZERO);
    }
    run(&mut g, 3 * HZ + EMP_WARNING_TICKS - 2);
    assert_eq!(g.snapshot(2).unwrap().breakaway.unwrap().emp, 2);
    g
}

#[test]
fn a_confirmed_stationary_emp_predicts_only_the_throw_on_its_world_tick() {
    let mut g = before_stationary_emp();
    let s = g.snapshot(2).unwrap();
    let mut motion = RiderPredictor::default();
    motion.observe_rivals(&s, None);
    let mut r = s.own;
    for n in 1..=2 {
        let i = Input {
            seq: 12 + n,
            ..Default::default()
        };
        motion.step(&mut r, i, false, s.tick + n, &s.arena);
        run(&mut g, 1);
        assert_eq!(r.kit.foot_ticks != 0, n == 2);
        assert_eq!(r.kit.foot_ticks != 0, thrown(&g, 2));
    }
    let actual = g.rider(2).unwrap();
    assert!(
        actual.vel.distance(r.vel) < 0.05,
        "{:?} vs {:?}",
        r.vel,
        actual.vel
    );
    assert!(actual.pos.distance(r.pos) < 0.05);
    assert_eq!(r.hp, s.own.hp);
    assert_eq!(r.score, s.own.score);
    assert_eq!(r.kit.slots, s.own.kit.slots);
    assert!(!r.grounded);
}

#[test]
fn stationary_emp_confirmation_is_per_rider_and_never_applies_to_rods() {
    let mut g = before_stationary_emp();
    let has_forecast = |g: &Game, id| {
        let view = g.snapshot(id).unwrap();
        breakaway::StationaryEmp::read(&view).is_some()
    };
    assert!(has_forecast(&g, 2));
    g.seats.get_mut(&2).unwrap().r.kit.foot_ticks = 1;
    assert!(!has_forecast(&g, 2));
    assert!(has_forecast(&g, 3));
    let r = &mut g.seats.get_mut(&2).unwrap().r;
    r.kit.foot_ticks = 0;
    r.spawn_tick = g.tick_no;
    assert!(!has_forecast(&g, 2));
    assert!(has_forecast(&g, 3));
    let mut rod = game();
    place(&mut rod, 2, FIELD + Vec3::X * 4., Vec3::ZERO);
    give(&mut rod, 1, Gadget::Rod);
    press_use(&mut rod, 1);
    assert!(rod.snapshot(2).unwrap().breakaway.unwrap().emp > 0);
    assert!(!has_forecast(&rod, 2));
    assert!(!has_forecast(&rod, 1));
}

#[test]
fn a_foot_siren_shoves_once_without_restarting_recovery_or_adding_saddle_height() {
    let mut g = before_stationary_emp_with(Twists::STANDARD);
    let rider = &mut g.seats.get_mut(&2).unwrap().r;
    rider.kit.foot_ticks = 40;
    rider.grounded = true;
    let s = g.snapshot(2).unwrap();
    let emp = breakaway::StationaryEmp::read(&s).unwrap();
    let mut rider = s.own;
    assert!(emp.forecast(&mut rider));
    run(&mut g, 2);
    let actual = g.rider(2).unwrap();
    assert_eq!(rider.kit.foot_ticks, 40);
    assert_eq!(rider.kit.mounting, s.own.kit.mounting);
    assert_eq!(rider.pos, actual.pos);
    assert!(!rider.grounded && !actual.grounded);
    assert!(rider.vel.distance(actual.vel) < 0.05);
    // The server may remount the rider before a delayed forecast is due.
    rider.kit.foot_ticks = 0;
    assert!(!emp.forecast(&mut rider));
}

#[test]
fn the_emp_estimate_uses_pre_throw_height_and_waits_on_uncertain_exits() {
    let g = before_stationary_emp();
    let mut s = g.snapshot(2).unwrap();
    let mut rider = s.own;
    rider.pos.y = 7.82;
    let emp = breakaway::StationaryEmp::read(&s).unwrap();
    assert!(emp.forecast(&mut rider));
    assert!(rider.pos.y > 8.);
    rider = s.own;
    rider.pos.y = 7.97;
    assert!(!emp.forecast(&mut rider));
    rider.pos = FIELD + Vec3::X * 17.5;
    let warning = s
        .arena
        .objects
        .iter_mut()
        .find(|o| o.kind == ObjectKind::EmpWarning)
        .unwrap();
    warning.life_left = 6;
    s.breakaway.as_mut().unwrap().emp = 6;
    // At 8 m/s an unobserved outward shove can carry the rider beyond
    // the ring in six ticks, even though a two-tick warning stays in range.
    assert!(
        !breakaway::StationaryEmp::read(&s)
            .unwrap()
            .forecast(&mut rider)
    );
    assert!(emp.forecast(&mut rider));
    rider = s.own;
    rider.pos = FIELD + Vec3::X * 17.49;
    s.breakaway.as_mut().unwrap().emp = 3;
    s.arena
        .objects
        .iter_mut()
        .find(|o| o.kind == ObjectKind::EmpWarning)
        .unwrap()
        .life_left = 3;
    assert!(
        !breakaway::StationaryEmp::read(&s)
            .unwrap()
            .forecast(&mut rider)
    );
}

#[test]
fn an_emp_warning_does_not_override_an_escape_or_immunity() {
    let mut g = before_stationary_emp();
    let s = g.snapshot(2).unwrap();
    let emp = breakaway::StationaryEmp::read(&s).unwrap();
    for pos in [Vec3::ZERO, Vec3::X * 18.1, Vec3::Y * 8.2 + Vec3::X] {
        let mut r = s.own;
        r.pos = pos;
        let before = r;
        assert!(!emp.forecast(&mut r));
        assert_eq!(r, before);
    }
    let mut r = s.own;
    assert!(emp.forecast(&mut r));
    let before = r;
    assert!(!emp.forecast(&mut r));
    assert_eq!(r, before);
    run(&mut g, 2);
    // A second natural siren after the 20 second calm is still inside
    // the 30 second immunity period, even after mounting again.
    for (id, x) in [(1, 0.), (2, 4.), (3, -4.)] {
        let rider = &mut g.seats.get_mut(&id).unwrap().r;
        rider.kit.foot_ticks = 0;
        rider.pos = FIELD + Vec3::X * x;
        rider.vel = Vec3::ZERO;
        rider.grounded = true;
    }
    run(&mut g, 20 * HZ + 1);
    let spared = g.snapshot(2).unwrap();
    assert!(
        spared
            .arena
            .objects
            .iter()
            .any(|o| o.kind == ObjectKind::EmpWarning)
    );
    assert!(breakaway::StationaryEmp::read(&spared).is_none());
    run(&mut g, EMP_WARNING_TICKS);
    assert!(!thrown(&g, 2));
}

#[test]
fn stale_or_legacy_warning_clears_the_pending_emp_on_reconciliation() {
    let g = before_stationary_emp();
    let s = g.snapshot(2).unwrap();
    for case in 0..5 {
        let mut motion = RiderPredictor::default();
        motion.observe_rivals(&s, None);
        let mut stale = s.clone();
        let object = stale
            .arena
            .objects
            .iter_mut()
            .find(|o| o.kind == ObjectKind::EmpWarning)
            .unwrap();
        match case {
            0 => object.yaw = 0,
            1 => stale.breakaway.as_mut().unwrap().emp = 0,
            2 => object.life_left += 1,
            3 => stale.arena.objects.clear(),
            _ => stale.version = REACTION_VERSION,
        }
        motion.observe_rivals(&stale, Some(&s));
        let mut r = stale.own;
        motion.step(&mut r, Input::default(), false, s.tick + 2, &stale.arena);
        assert_eq!(r.kit.foot_ticks, 0, "case {case}");
    }
}

#[test]
fn a_rider_knocked_off_loses_every_weapon_and_gadget() {
    for (version, kept) in [
        (crate::matchplay::WEAPONS_VERSION - 1, true),
        (VERSION, false),
    ] {
        let mut game = game();
        game.schema = version;
        give(&mut game, 1, Gadget::Lasso);
        let r = &mut game.seats.get_mut(&1).unwrap().r;
        r.kit.slots[0] = crate::Slot {
            weapon: Weapon::Egg,
            ammo: 3,
        };
        r.kit.selected = 1;
        let source = r.pos + Vec3::X * 2.;
        game.damage(2, 1, i16::MAX / 2, true, Weapon::Peck, source, true);
        assert!(thrown(&game, 1));
        let seat = &game.seats[&1];
        assert_eq!(seat.r.kit.slots[0].ammo > 0, kept, "rules {version}");
        assert_eq!(
            seat.gear.unwrap().gadget == Gadget::Lasso,
            kept,
            "rules {version}"
        );
    }
}

#[test]
fn the_slingshot_stands_in_for_a_laser_too_slow_to_fire() {
    use crate::matchplay::breakaway::LaserTier;
    let fire = Input {
        buttons: FIRE,
        ..Input::default()
    };
    let shot = |schema, selected, tier| {
        let mut r = Rider::spawn(1, 0);
        r.kit.selected = selected;
        weapons::trigger(1, &mut r, fire, 1000, 0, None, schema, tier).map(|s| s.weapon)
    };
    let now = crate::matchplay::WEAPONS_VERSION;
    assert_eq!(shot(now, 0, LaserTier::Cold), Some(Weapon::Sling));
    assert_eq!(shot(now - 1, 0, LaserTier::Cold), None);
    assert_eq!(shot(now, 0, LaserTier::Pulse), Some(Weapon::Laser));
    // Picked by hand it fires at speed too.
    let slot = crate::Loadout::SLING_SLOT;
    assert_eq!(shot(now, slot, LaserTier::Beam), Some(Weapon::Sling));
    let mut kit = Rider::spawn(1, 0).kit;
    kit.choose(0, true, true);
    assert_eq!(kit.selected, slot, "one step from the laser");
    kit.choose(0, true, true);
    assert_eq!(kit.selected, 0);
    kit.choose(0, true, false);
    assert_eq!(kit.selected, 0, "older rules have no slingshot to pick");
}

#[test]
fn the_zap_arcs_to_whoever_is_aimed_at_and_bites_the_same_at_any_speed() {
    // The v68 arc as it stayed through v70: v71 chains it (see zap_tests).
    let mut game = game();
    game.schema = BRAWL_VERSION;
    for seat in game.seats.values_mut() {
        seat.zap = None;
    }
    let setup = |game: &mut Game| {
        for (id, at) in [(1, Vec3::ZERO), (2, Vec3::Z * 9.), (3, Vec3::X * 6.)] {
            place(game, id, FIELD + at, Vec3::ZERO);
            game.seats.get_mut(&id).unwrap().r.hp = 100;
        }
        let r = &mut game.seats.get_mut(&1).unwrap().r;
        r.kit.slots[0] = crate::Slot {
            weapon: Weapon::Zap,
            ammo: 40,
        };
        r.kit.selected = 1;
        r.kit.charge = 0;
    };
    let arc = |game: &mut Game, aim: Vec3, ticks: u32| {
        for _ in 0..ticks {
            game.tick_no += 1;
            let eye = game.rider(1).unwrap().eye();
            game.zap_arc(1, eye, aim);
        }
        [2, 3].map(|id| 100 - game.rider(id).unwrap().hp)
    };
    setup(&mut game);
    // Aimed at the further rival, the arc takes them.
    let [far, near] = arc(&mut game, Vec3::Z, 30);
    assert!(far > 0 && near == 0, "{far} {near}");
    assert_eq!(far % crate::matchplay::ZAP_BITE, 0);
    assert_eq!(game.rider(1).unwrap().kit.slots[0].ammo, 35, "five bites");
    // Aimed at nobody, it takes the nearest.
    setup(&mut game);
    let [far, near] = arc(&mut game, Vec3::NEG_Z, 30);
    assert!(near > 0 && far == 0, "{far} {near}");
    // Faster, it reaches further and hardly pauses.
    let fast = crate::matchplay::zap_reach(24.);
    assert!(fast > crate::matchplay::zap_reach(0.) + 10.);
    let live = |speed| {
        (0..60)
            .filter(|&t| crate::matchplay::zap_live(speed, t))
            .count()
    };
    assert!(live(0.) < 20 && live(12.) > live(0.) && live(24.) == 60);
}

#[test]
fn a_bot_holds_the_zap_on_a_rival_in_reach_and_lets_go_beyond_it() {
    let mut game = game();
    place(&mut game, 1, FIELD, Vec3::ZERO);
    let seat = game.seats.get_mut(&1).unwrap();
    seat.bot = true;
    seat.r.kit.slots[0] = crate::Slot {
        weapon: Weapon::Zap,
        ammo: 40,
    };
    seat.r.kit.selected = 1;
    place(&mut game, 2, FIELD + Vec3::Z * 8., Vec3::ZERO);
    let rival = game.seats.get_mut(&2).unwrap();
    rival.r.hp = 100;
    for _ in 0..240 {
        let time = fray_session::authority::Time::at_tick(game.tick_no as u64 + 1, HZ).unwrap();
        game.tick(time).unwrap();
        place(&mut game, 1, FIELD, Vec3::ZERO);
        place(&mut game, 2, FIELD + Vec3::Z * 8., Vec3::ZERO);
    }
    let hurt = game.rider(2).unwrap().hp < 100;
    assert!(hurt, "the bot never put the arc on them");
}

/// v69: one steady beam from a trot, a faint pointer there and today's full
/// burn at the redline, rising all the way without a break between bites.
#[test]
fn the_beam_is_steady_and_grows_with_speed() {
    let at = |speed: f32, schema: u8| {
        let mut r = Rider::spawn(1, 0);
        r.kit.foot_ticks = 0;
        r.vel = Vec3::Z * speed;
        shot_damage(schema, &r, Weapon::Laser, LaserTier::at(speed), true).unwrap()
    };
    assert_eq!(at(10., VERSION), (1, BEAM_REFIRE));
    assert_eq!(at(30., VERSION), at(24., BEAM_VERSION - 1));
    let mut last = 0;
    for speed in 10..=34 {
        let (bite, refire) = at(speed as f32, VERSION);
        assert_eq!(refire, BEAM_REFIRE, "{speed} m/s: no pulse");
        assert!(
            (last..=last + 1).contains(&bite),
            "{speed} m/s: {last} to {bite}"
        );
        last = bite;
    }
    // Held at a trot it never runs dry, and it bites as the gauge says.
    let mut r = Rider::spawn(1, 0);
    r.kit.foot_ticks = 0;
    r.vel = Vec3::Z * 12.;
    let fire = Input {
        buttons: FIRE,
        ..Default::default()
    };
    let bites = (100..400)
        .filter(|&t| {
            super::weapons::trigger(1, &mut r, fire, t, t, None, VERSION, LaserTier::Pulse)
                .is_some()
        })
        .count();
    assert_eq!((bites, r.overheat), (50, 0));
}

/// v69: a burn lasts as long as the beam was strong. A pointer leaves none,
/// a stronger beam one that fades in time, a full beam one for the match.
#[test]
fn a_laser_burn_lasts_as_long_as_the_beam_was_strong() {
    assert_eq!(burn_ticks(0.), None);
    assert_eq!(burn_ticks(breakaway::BURN_MIN_STRENGTH - 0.01), None);
    assert_eq!(burn_ticks(1.), Some(u32::MAX));
    let mut last = 0;
    for step in 15..95 {
        let ticks = burn_ticks(step as f32 / 100.).unwrap();
        assert!(ticks >= last && ticks < 61 * HZ, "{step}: {ticks}");
        last = ticks;
    }
    assert_eq!(burn_end_second(u32::MAX), 0);
    assert_eq!(burn_end_second(HZ * 10 + 1), 11);

    let burns = |speed: f32, schema: u8| {
        let mut game = game();
        game.schema = schema;
        game.history.push_back((game.tick_no, Vec::new()));
        game.seats.get_mut(&1).unwrap().r.vel = Vec3::Z * speed;
        let eye = game.rider(1).unwrap().eye();
        for n in 0..3 {
            game.shoot(super::weapons::Shot {
                id: 1,
                eye,
                // Up the field to the wall, clear of riders 2 and 3.
                dir: Vec3::new(0.05 * n as f32, 0., 1.).normalize(),
                velocity: Vec3::Z * speed,
                weapon: Weapon::Laser,
                damage: 1,
                view: game.tick_no,
                charge: 0,
            });
        }
        game.field
            .objects
            .iter()
            .filter(|o| o.kind == ObjectKind::Scorch)
            .map(|o| (o.expires, o.view(game.tick_no, schema).yaw))
            .collect::<Vec<_>>()
    };
    // A pointer at a trot leaves nothing; before v69 every shot burned for good.
    assert!(burns(10., VERSION).is_empty());
    assert!(
        burns(10., BEAM_VERSION - 1)
            .iter()
            .all(|&(e, _)| e == u32::MAX)
    );
    assert_eq!(burns(10., BEAM_VERSION - 1).len(), 3);
    // Halfway, a burn that ends, its last second on the wire.
    let half = burns(20., VERSION);
    assert_eq!(half.len(), 3);
    for (expires, yaw) in half {
        assert!(expires > 1000 + 2 * HZ && expires < 1000 + 60 * HZ);
        assert_eq!(yaw, burn_end_second(expires));
    }
    // At the redline, for the match.
    assert!(
        burns(30., VERSION)
            .iter()
            .all(|&(e, yaw)| e == u32::MAX && yaw == 0)
    );
}
