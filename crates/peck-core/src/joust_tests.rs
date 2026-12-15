//! The joust (v48): hold Peck to lower the beak; a committed pass throws.
use super::*;

const ND: u16 = Twists::NOBODY_DIES;
const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

fn game(twists: u16) -> Game {
    let rules = Rules {
        twists: Twists(twists),
        ..Rules::default()
    };
    let mut game = Game::new(rules, 19).past_opening();
    // These are the lowered-beak rules before the charge of v68.
    game.schema = WEAPONS_VERSION - 1;
    for id in [1, 2, 3] {
        let seat = game.start_seat(id, false);
        game.seats.insert(id, seat);
    }
    // Nobody is shielded or close to anyone else.
    for (id, x) in [(1, 0.), (2, 40.), (3, -40.)] {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        r.pos = FIELD + Vec3::X * x;
        r.vel = Vec3::ZERO;
        r.spawn_tick = 0;
    }
    game
}

/// Place `id` at `pos`, facing along `yaw`, riding at `speed` along it.
fn ride(game: &mut Game, id: u64, pos: Vec3, yaw: i16, speed: f32) {
    let r = &mut game.seats.get_mut(&id).unwrap().r;
    r.pos = pos;
    r.yaw = yaw;
    r.vel = Input {
        yaw,
        ..Default::default()
    }
    .direction()
    .with_y(0.)
    .normalize()
        * speed;
}

/// Hold Peck for `ticks`.
fn hold(game: &mut Game, id: u64, ticks: u16) {
    game.seats.get_mut(&id).unwrap().last.buttons = MELEE;
    for _ in 0..ticks {
        game.couch();
    }
}

fn thrown(game: &Game, id: u64) -> bool {
    game.rider(id).unwrap().kit.foot_ticks > 0
}

/// Yaw 0 faces +Z.
const NORTH: i16 = 0;
const SOUTH: i16 = i16::MIN;
const EAST: i16 = 16384;

#[test]
fn a_tap_pecks_and_a_hold_lowers_the_beak() {
    let mut game = game(ND);
    hold(&mut game, 1, COUCH_TICKS - 1);
    assert!(!game.couched(1), "a tap is a peck");
    hold(&mut game, 1, 1);
    assert!(game.couched(1));
    assert_eq!(game.joust_record(1).0, 1);
    let input = game.beak_input(
        1,
        Input {
            buttons: FIRE | MELEE | JUMP,
            ..Default::default()
        },
    );
    assert_eq!(
        input.buttons, JUMP,
        "no shooting or pecking with the beak down"
    );
    assert!(game.snapshot(1).unwrap().couched);
    assert!(
        game.snapshot(2)
            .unwrap()
            .others
            .iter()
            .any(|o| o.id == 1 && o.motion.couched())
            || game.snapshot(2).unwrap().others.iter().all(|o| o.id != 1)
    );
    game.seats.get_mut(&1).unwrap().last.buttons = 0;
    game.couch();
    assert!(!game.couched(1), "released: the beak comes up");
}

#[test]
fn a_lowered_beak_throws_a_rival_from_the_side() {
    let mut game = game(ND);
    ride(&mut game, 1, FIELD, NORTH, 18.);
    ride(&mut game, 2, FIELD + Vec3::Z * 2., EAST, 12.);
    hold(&mut game, 1, COUCH_TICKS);
    game.joust();
    assert!(thrown(&game, 2));
    assert!(!thrown(&game, 1));
    assert_eq!(game.rider(1).unwrap().score, 1, "a scoring knock-off");
    let record = game.kill_records().last().unwrap();
    assert_ne!(record.flags & kill_flags::JOUST, 0);
    assert_eq!(record.weapon, Weapon::Peck);
    assert_eq!(game.joust_record(1), (1, 1));
    assert!(!game.couched(1), "the pass raises the beak");
    hold(&mut game, 1, COUCH_TICKS * 2);
    assert!(!game.couched(1), "lowering it again needs a fresh hold");
}

#[test]
fn a_slow_or_wide_pass_throws_nobody() {
    let mut game = game(ND);
    ride(&mut game, 1, FIELD, NORTH, JOUST_SPEED - 1.);
    ride(&mut game, 2, FIELD + Vec3::Z * 2., EAST, 12.);
    hold(&mut game, 1, COUCH_TICKS);
    game.joust();
    assert!(!thrown(&game, 2), "too slow");
    ride(&mut game, 1, FIELD, NORTH, 20.);
    ride(&mut game, 2, FIELD + Vec3::X * 2., EAST, 12.);
    game.joust();
    assert!(!thrown(&game, 2), "beside the beak, not in front of it");
}

#[test]
fn head_on_the_faster_beak_wins_and_a_dead_heat_throws_both() {
    let mut game = game(ND);
    ride(&mut game, 1, FIELD, NORTH, 24.);
    ride(&mut game, 2, FIELD + Vec3::Z * 2.5, SOUTH, 16.);
    hold(&mut game, 1, COUCH_TICKS);
    hold(&mut game, 2, COUCH_TICKS);
    game.joust();
    assert!(thrown(&game, 2) && !thrown(&game, 1), "the faster wins");

    let mut game = self::game(ND);
    ride(&mut game, 1, FIELD, NORTH, 20.);
    ride(&mut game, 2, FIELD + Vec3::Z * 2.5, SOUTH, 20.5);
    hold(&mut game, 1, COUCH_TICKS);
    hold(&mut game, 2, COUCH_TICKS);
    game.joust();
    assert!(thrown(&game, 1) && thrown(&game, 2), "a dead heat");
}

#[test]
fn a_lowered_beak_is_no_shield_from_behind() {
    let mut game = game(ND);
    ride(&mut game, 1, FIELD, NORTH, 24.);
    // Rider 2 rides away with the beak down; rider 1 comes up behind.
    ride(&mut game, 2, FIELD + Vec3::Z * 2.5, NORTH, 16.);
    hold(&mut game, 1, COUCH_TICKS);
    hold(&mut game, 2, COUCH_TICKS);
    game.joust();
    assert!(thrown(&game, 2) && !thrown(&game, 1));
}

#[test]
fn a_joust_pays_the_whole_run() {
    let mut game = game(ND | Twists::FURTHEST_RUN);
    // Rider 3 leads, so rider 2 isn't the crown.
    game.seats.get_mut(&3).unwrap().r.score = 2000;
    for _ in 0..HZ * 10 {
        for (&id, seat) in game.seats.iter_mut() {
            seat.r.vel = if id == 2 { Vec3::Z * 20. } else { Vec3::ZERO };
        }
        game.ride_for_metres();
    }
    let run = game.run_metres(2);
    let before = game.rider(1).unwrap().score;
    ride(&mut game, 1, FIELD, NORTH, 18.);
    ride(&mut game, 2, FIELD + Vec3::Z * 2., EAST, 12.);
    hold(&mut game, 1, COUCH_TICKS);
    game.joust();
    assert!(thrown(&game, 2));
    let bonus = f32::from(game.rider(1).unwrap().score - before);
    assert!((bonus - run).abs() <= 1., "{bonus} for a {run} m run");
}

#[test]
fn the_classic_rules_keep_the_held_peck() {
    let mut game = game(0);
    hold(&mut game, 1, COUCH_TICKS * 2);
    assert!(!game.couched(1));
}

#[test]
fn with_the_beak_down_the_line_of_travel_swings_slowly() {
    let mut r = Rider::spawn(1, 0);
    let before = Vec3::Z * 20.;
    r.vel = Vec3::X * 20.;
    couched_carve(ArenaId::Coop, &mut r, before, false, VERSION);
    let swung = Vec3::Z.angle_between(r.vel.with_y(0.));
    assert!((swung - COUCHED_TURN * DT).abs() < 1e-3, "{swung}");
    assert!((r.vel.length() - 20.).abs() < 1e-3, "speed is kept");
    // A small change passes untouched, and so does a slow rider.
    let mut r = Rider::spawn(1, 0);
    r.vel = Vec3::new(0.2, 0., 20.);
    couched_carve(ArenaId::Coop, &mut r, before, false, VERSION);
    assert_eq!(r.vel, Vec3::new(0.2, 0., 20.));
    r.vel = Vec3::X;
    couched_carve(ArenaId::Coop, &mut r, Vec3::Z, false, VERSION);
    assert_eq!(r.vel, Vec3::X);
}

/// Under kills the joust is a house rule from v58, on in the standard.
#[test]
fn under_kills_the_joust_is_on_with_its_bit_from_v58() {
    let mut game = game(Twists::STANDARD.0);
    assert_eq!(game.joust_on(), Twists::STANDARD.joust());
    game.twists = Some(Twists::STANDARD.with(Twists::JOUST, true));
    assert!(game.joust_on());
    game.schema = ROUND_11_VERSION - 1;
    assert!(
        !game.joust_on(),
        "a v57 recording replays without the joust"
    );
    game.schema = VERSION;
    game.twists = Some(Twists::STANDARD.with(Twists::JOUST, false));
    assert!(!game.joust_on(), "the house rule switches it off");
    assert!(Twists(ND).joust_at(VERSION), "Nobody dies always has it");
    assert_eq!(Twists::known_at(ROUND_11_VERSION - 1) & Twists::JOUST, 0);
}

/// Under kills a pass at a gallop kills, marked as a joust; a slower pass
/// only throws, and scores nothing.
#[test]
fn under_kills_a_galloping_pass_kills_and_a_trot_only_throws() {
    let kills = Twists::STANDARD.with(Twists::JOUST, true).0;
    let mut g = game(kills);
    ride(&mut g, 1, FIELD, NORTH, JOUST_KILL_SPEED + 1.);
    ride(&mut g, 2, FIELD + Vec3::Z * 2., EAST, 12.);
    hold(&mut g, 1, COUCH_TICKS);
    g.joust();
    let victim = g.rider(2).unwrap();
    assert!(victim.hp <= 0 && victim.dead > 0, "killed outright");
    assert_eq!(g.rider(1).unwrap().score, 1, "a frag");
    let record = g.kill_records().last().unwrap();
    assert!(record.is_frag());
    assert_ne!(record.flags & kill_flags::JOUST, 0);
    assert_eq!(g.joust_record(1), (1, 1));

    let mut g = game(kills);
    ride(&mut g, 1, FIELD, NORTH, JOUST_KILL_SPEED - 2.);
    ride(&mut g, 2, FIELD + Vec3::Z * 2., EAST, 12.);
    hold(&mut g, 1, COUCH_TICKS);
    g.joust();
    let victim = g.rider(2).unwrap();
    assert!(thrown(&g, 2) && victim.dead == 0, "thrown, not killed");
    assert_eq!(g.rider(1).unwrap().score, 0);
}

/// A pass under the charged joust after holding for `ticks`.
fn charged_pass(ticks: u16) -> Game {
    let mut game = game(ND);
    game.schema = VERSION;
    ride(&mut game, 1, FIELD, NORTH, 14.);
    ride(&mut game, 2, FIELD + Vec3::Z * 2., EAST, 12.);
    hold(&mut game, 1, ticks);
    game.joust();
    game
}

#[test]
fn a_charged_joust_takes_a_rival_out_only_at_full_power() {
    let early = charged_pass(CHARGE_DOWN_TICKS - 1);
    assert!(!early.couched(1) && early.rider(2).unwrap().hp == 100);
    let half = charged_pass(CHARGE_FULL_TICKS - 1);
    assert!(!thrown(&half, 2), "short of full power it only pecks");
    let hp = half.rider(2).unwrap().hp;
    assert!((60..100).contains(&hp), "{hp}");
    assert!(!half.couched(1), "the pass raises the head");
    assert!(thrown(&charged_pass(CHARGE_FULL_TICKS), 2));
}

#[test]
fn right_click_pecks_only_with_no_gadget_and_the_peck_key_throws_one_away() {
    let press = |gadget, buttons, before| {
        let mut game = game(ND);
        let seat = game.seats.get_mut(&1).unwrap();
        seat.gear = Some(Default::default());
        seat.gear.as_mut().unwrap().gadget = gadget;
        seat.last.buttons = before;
        let mut input = Input {
            buttons,
            ..Default::default()
        };
        let dropped = joust::claws(seat, &mut input);
        (input.buttons, seat.gear.unwrap().gadget, dropped)
    };
    let (none, lasso) = (crate::Gadget::None, crate::Gadget::Lasso);
    assert_eq!(press(none, USE, 0), (MELEE, none, false));
    // Still the same press that spent the last gadget.
    assert_eq!(press(none, USE, USE), (USE, none, false));
    assert_eq!(press(lasso, USE, 0), (USE, lasso, false));
    assert_eq!(press(lasso, MELEE, 0), (MELEE, none, true));
    assert_eq!(press(lasso, MELEE, MELEE), (MELEE, lasso, false));
}

/// Through the path a player's datagram takes, not the helper alone.
#[test]
fn a_players_right_click_pecks_charges_and_never_spends_a_crate_it_crossed() {
    let mut game = game(ND);
    game.schema = WEAPONS_VERSION;
    let send = |game: &mut Game, seq: u32, buttons: u8| {
        let seat = game.seats.get_mut(&1).unwrap();
        seat.pending.insert(
            seq,
            Input {
                seq,
                buttons,
                ..Input::default()
            },
        );
        seat.due = 0;
        step(game);
    };
    for seq in 1..=u32::from(CHARGE_FULL_TICKS) + 2 {
        send(&mut game, seq, USE);
    }
    let last = game.seats[&1].last.buttons;
    assert_eq!(last & (USE | MELEE), MELEE);
    assert!(game.couched(1));
    let gear = game.seats.get_mut(&1).unwrap().gear.get_or_insert_default();
    (gear.gadget, gear.uses) = (crate::Gadget::Rod, 1);
    send(&mut game, u32::from(CHARGE_FULL_TICKS) + 3, USE);
    let gear = game.seats[&1].gear.unwrap();
    assert_eq!((gear.gadget, gear.uses), (crate::Gadget::Rod, 1));
    // The Peck key throws it away.
    send(&mut game, u32::from(CHARGE_FULL_TICKS) + 4, 0);
    send(&mut game, u32::from(CHARGE_FULL_TICKS) + 5, MELEE);
    assert_eq!(game.seats[&1].gear.unwrap().gadget, crate::Gadget::None);
}

fn step(game: &mut Game) {
    let tick = game.tick_no + 1;
    game.tick(Time::at_tick(u64::from(tick), crate::HZ).unwrap())
        .unwrap();
}

/// v69: with the head down only a banking allows a sharp turn, and only into
/// its corner.
#[test]
fn a_charge_turns_sharply_only_into_a_banking() {
    let map = ArenaId::Clover;
    let mut r = Rider::spawn(1, 0);
    r.kit.foot_ticks = 0;
    // The middle of the east leaf's high band, at its far point.
    let x = 72. + 41.;
    let (ground, _) = map
        .trace(
            Vec3::new(x, 20., 0.),
            Vec3::NEG_Y * 30.,
            crate::RADIUS,
            crate::HEIGHT,
        )
        .unwrap();
    r.pos = Vec3::new(x, 20. - 30. * ground + 0.02, 0.);
    r.vel = Vec3::Z * 30.;
    // The corner's centre is towards -X.
    let into = crate::charge_turn(map, &r, -1., VERSION);
    let out = crate::charge_turn(map, &r, 1., VERSION);
    assert!(into > 2., "{into}");
    assert_eq!(out, crate::CHARGED_TURN);
    assert_eq!(
        crate::charge_turn(map, &r, -1., BEAM_VERSION - 1),
        crate::CHARGED_TURN
    );
    r.pos = Vec3::new(0., 0.02, 0.);
    for side in [-1., 1.] {
        assert_eq!(
            crate::charge_turn(map, &r, side, VERSION),
            crate::CHARGED_TURN
        );
    }
}
