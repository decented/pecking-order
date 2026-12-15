//! Rules v58: the slipstream and the speed carried past the gallop under
//! Breakaway, and the speed-kills target sized by the bots' level.
use super::*;

const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

fn game(schema: u8) -> Game {
    let rules = Rules {
        twists: Twists::STANDARD,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 19).past_opening();
    game.schema = schema;
    for id in [1, 2] {
        let seat = game.start_seat(id, false);
        game.seats.insert(id, seat);
    }
    for (id, z) in [(1, -60.), (2, -45.)] {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        r.pos = FIELD + Vec3::Z * z;
        r.vel = Vec3::Z * 20.;
        r.yaw = 0;
        r.spawn_tick = 0;
    }
    game
}

fn hold_forward(game: &mut Game, id: u64) {
    let seat = game.seats.get_mut(&id).unwrap();
    seat.last = Input {
        forward: 127,
        seq: seat.last.seq + 1,
        ..Default::default()
    };
}

/// Both riders hold forward due north; rider 1 starts 15 m behind. The top
/// speed rider 1 reaches.
fn chase(game: &mut Game, ticks: u32) -> f32 {
    let mut top = 0_f32;
    for _ in 0..ticks {
        hold_forward(game, 1);
        hold_forward(game, 2);
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        top = top.max(game.rider(1).unwrap().speed());
    }
    top
}

#[test]
fn a_rider_in_a_running_rivals_wake_reaches_the_redline() {
    let mut g = game(VERSION);
    let top = chase(&mut g, 45);
    assert!(
        top >= SpeedBand::REDLINE,
        "the wake lifts the bird to {top:.1} m/s"
    );
    assert!(
        g.rider(2).unwrap().speed() < SpeedBand::REDLINE,
        "the leader draws no wake"
    );
    // Before v58 nobody draws a wake.
    let mut old = game(ROUND_11_VERSION - 1);
    let top = chase(&mut old, 45);
    assert!(
        top <= GALLOP_SPEED + 0.01,
        "{top:.2} m/s without the slipstream"
    );
}

#[test]
fn the_wake_needs_a_rival_running_away_ahead() {
    let rival = |pos: Vec3, heading: i16| {
        let mut r = Rider::spawn(2, 0);
        r.pos = pos;
        r.vel = Input {
            yaw: heading,
            ..Default::default()
        }
        .direction()
        .with_y(0.)
        .normalize()
            * 20.;
        Wake::of(&Remote::from_rider(2, r, 1))
    };
    let mut me = Rider::spawn(1, 0);
    me.pos = FIELD;
    me.vel = Vec3::Z * 20.;
    let ahead = Vec3::Z * 12.;
    assert!(in_slipstream(&me, rival(FIELD + ahead, 0)));
    assert!(
        !in_slipstream(&me, rival(FIELD + ahead, i16::MIN)),
        "coming at me"
    );
    assert!(!in_slipstream(&me, rival(FIELD - ahead, 0)), "behind me");
    assert!(
        !in_slipstream(&me, rival(FIELD + Vec3::X * 12., 0)),
        "off to the side"
    );
    assert!(
        !in_slipstream(&me, rival(FIELD + Vec3::Z * (SLIPSTREAM_BEHIND + 2.), 0)),
        "too far"
    );
    me.vel = Vec3::Z * (SLIPSTREAM_FROM - 1.);
    assert!(
        !in_slipstream(&me, rival(FIELD + ahead, 0)),
        "too slow to draw it"
    );
}

#[test]
fn out_of_the_wake_the_bird_holds_the_redline_a_moment() {
    let held = Input {
        forward: 127,
        ..Default::default()
    };
    let ride = |schema: u8| {
        let mut r = Rider::spawn(1, 0);
        r.pos = FIELD;
        r.vel = Vec3::Z * 33.;
        r.grounded = true;
        for _ in 0..HZ / 4 {
            crate::movement::move_breakaway(ArenaId::Coop, &mut r, held, false, schema, None);
        }
        r.speed()
    };
    let now = ride(VERSION);
    assert!(
        now >= SpeedBand::REDLINE,
        "{now:.1} m/s after a quarter second"
    );
    // Before v58 the ground drag takes it back to a gallop at once.
    let before = ride(ROUND_11_VERSION - 1);
    assert!(before < 26., "{before:.1} m/s");
}

#[test]
fn the_client_predicts_the_wake_as_the_authority_rides_it() {
    let mut g = game(VERSION);
    let mut motion = RiderPredictor::default();
    let mut worst = 0_f32;
    for seq in 1..=60 {
        let snap = g.snapshot(1).unwrap();
        motion.observe_rivals(&snap, None);
        let mut rider = g.rider(1).unwrap();
        let input = Input {
            seq,
            forward: 127,
            ..Default::default()
        };
        let tick = g.tick_no + 1;
        motion.step_with_rivals(
            &mut rider,
            input,
            false,
            tick,
            &snap.arena,
            &snap.others,
            &[],
        );
        g.seats.get_mut(&1).unwrap().last = input;
        hold_forward(&mut g, 2);
        g.tick(Time::at_tick(u64::from(g.tick_no) + 1, HZ).unwrap())
            .unwrap();
        let truth = g.rider(1).unwrap();
        worst =
            worst.max(rider.pos.distance(truth.pos) + rider.vel.distance(truth.vel) / HZ as f32);
    }
    assert!(g.rider(1).unwrap().speed() >= SpeedBand::REDLINE);
    assert!(worst < 1e-3, "the prediction strayed {worst} m");
}

#[test]
fn rookie_bots_play_speed_kills_to_a_smaller_target_from_v58() {
    let standard = Twists::STANDARD;
    let v69 = BRAWL_VERSION - 1;
    assert_eq!(score_target_at(v69, standard, 8, Some(0)), 15);
    assert_eq!(score_target_at(v69, standard, 8, Some(1)), 25);
    assert_eq!(score_target_at(v69, standard, 8, None), 25);
    assert_eq!(score_target_at(v69, standard, 2, Some(0)), 5);
    assert_eq!(
        score_target_at(ROUND_11_VERSION - 1, standard, 8, Some(0)),
        25
    );
    let nobody_dies = Twists::default().with(Twists::NOBODY_DIES, true);
    assert_eq!(
        score_target_at(VERSION, nobody_dies, 8, Some(0)),
        score_target(VERSION, nobody_dies, 8)
    );
    let mut g = game(VERSION);
    g.rules.bots = 7;
    g.rules.difficulty = 0;
    assert_eq!(
        g.frag_target(),
        score_target_at(VERSION, standard, 2, Some(0))
    );
}

#[test]
fn bot_fields_play_speed_kills_to_smaller_targets_from_v70() {
    let standard = Twists::STANDARD;
    let target = |riders, level| score_target_at(BRAWL_VERSION, standard, riders, level);
    // Eight riders: Rookie, Club, Pro and a mixed field.
    let eight = [0, 1, 2, MIXED_LEVEL].map(|level| target(8, Some(level)));
    assert_eq!(eight, [6, 11, 18, 10]);
    // The Ride ramp's smaller fields, and never below five.
    assert_eq!(target(4, Some(0)), 5);
    assert_eq!(target(4, Some(MIXED_LEVEL)), 5);
    assert_eq!(target(5, Some(MIXED_LEVEL)), 7);
    assert_eq!(target(7, Some(MIXED_LEVEL)), 9);
    assert_eq!(target(7, Some(1)), 10);
    assert_eq!(target(2, Some(1)), 5);
    // Without bots, and under other twists, the frag target stands.
    assert_eq!(target(8, None), 25);
    let nobody_dies = Twists::default().with(Twists::NOBODY_DIES, true);
    assert_eq!(
        score_target_at(BRAWL_VERSION, nobody_dies, 8, Some(1)),
        score_target(BRAWL_VERSION, nobody_dies, 8)
    );
}
