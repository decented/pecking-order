//! Bunting (v49): a line across the lane ahead that throws riders who meet
//! it at body height.
use super::*;

const TWISTS: u16 = Twists::NOBODY_DIES | Twists::BUNTING;
const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

fn game(twists: u16) -> Game {
    let rules = Rules {
        twists: Twists(twists),
        ..Rules::default()
    };
    let mut game = Game::new(rules, 19).past_opening();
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

fn give_kit(game: &mut Game, id: u64) {
    game.seats
        .get_mut(&id)
        .unwrap()
        .bunting
        .as_mut()
        .unwrap()
        .held = true;
}

/// Press Use for one tick, then release it.
fn set_line(game: &mut Game, id: u64) {
    game.seats.get_mut(&id).unwrap().last.buttons = USE;
    game.string_bunting();
    game.seats.get_mut(&id).unwrap().last.buttons = 0;
    game.string_bunting();
}

fn line(game: &Game) -> Option<&MovingObject> {
    game.field
        .objects
        .iter()
        .find(|o| o.kind == ObjectKind::Bunting)
}

/// Put `id` at `from` riding north at `speed` and step them across.
fn ride_through(game: &mut Game, id: u64, from: Vec3, speed: f32, slide: bool) {
    let r = &mut game.seats.get_mut(&id).unwrap().r;
    r.pos = from;
    r.vel = Vec3::Z * speed;
    r.yaw = 0;
    r.slide = u8::from(slide) * 30;
    let target = line(game).unwrap().pos;
    while game.rider(id).unwrap().pos.z < target.z + 1.
        && game.rider(id).unwrap().kit.foot_ticks == 0
    {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        r.pos += r.vel * DT;
        game.string_bunting();
    }
}

fn thrown(game: &Game, id: u64) -> bool {
    game.rider(id).unwrap().kit.foot_ticks > 0
}

#[test]
fn a_kit_strings_a_line_ahead_and_only_one_at_a_time() {
    let mut game = game(TWISTS);
    set_line(&mut game, 1);
    assert!(line(&game).is_none(), "no kit, no line");
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    let o = line(&game).unwrap().clone();
    assert!((o.pos.z - LINE_AHEAD).abs() < 0.1 && o.pos.x.abs() < 0.1);
    assert_eq!(o.expires, game.tick_no + LINE_TICKS);
    assert!(!game.has_bunting(1));
    give_kit(&mut game, 1);
    game.seats.get_mut(&1).unwrap().r.pos.x = 20.;
    set_line(&mut game, 1);
    assert_eq!(
        game.field
            .objects
            .iter()
            .filter(|o| o.kind == ObjectKind::Bunting)
            .count(),
        1,
        "one live line a rider"
    );
    assert!(game.has_bunting(1), "the kit is kept");
}

#[test]
fn a_rider_from_further_than_thirty_metres_is_caught_and_scores_the_setter() {
    let mut game = game(TWISTS);
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    let at = line(&game).unwrap().pos;
    // Rider 2 was 60 m off when it went up.
    ride_through(&mut game, 2, at - Vec3::Z * 5., 18., false);
    assert!(thrown(&game, 2));
    assert_eq!(game.rider(1).unwrap().score, 1);
    let record = game.kill_records().last().unwrap();
    assert_ne!(record.flags & kill_flags::TRAP, 0);
    assert!(record.is_frag());
    assert!(line(&game).is_none(), "one catch takes it down");
    assert_eq!(game.bunting_record(1).1, 1);
    assert_eq!(game.bunting_record(2).2, 1);
}

#[test]
fn a_rider_too_close_when_it_went_up_rides_through() {
    let mut game = game(TWISTS);
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    // The setter was 9 m off.
    let at = line(&game).unwrap().pos;
    ride_through(&mut game, 1, at - Vec3::Z * 5., 18., false);
    assert!(!thrown(&game, 1));
    assert!(line(&game).is_some());
}

#[test]
fn a_belly_slide_goes_under_and_a_hop_goes_over() {
    let mut game = game(TWISTS);
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    let at = line(&game).unwrap().pos;
    ride_through(&mut game, 2, at - Vec3::Z * 5., 18., true);
    assert!(!thrown(&game, 2), "slid under");
    ride_through(&mut game, 3, at - Vec3::Z * 5. + Vec3::Y * 1.6, 18., false);
    assert!(!thrown(&game, 3), "hopped over");
    assert_eq!(game.bunting_record(2).3, 1);
    assert_eq!(game.bunting_record(3).3, 1);
    // Round the posts.
    ride_through(
        &mut game,
        2,
        at - Vec3::Z * 5. + Vec3::X * (HALF_SPAN + 1.),
        18.,
        false,
    );
    assert!(!thrown(&game, 2));
}

#[test]
fn a_laser_or_an_egg_blast_cuts_it_down() {
    let mut game = game(TWISTS);
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    let at = line(&game).unwrap().pos;
    let rope = at + Vec3::Y * ROPE_HEIGHT;
    game.cut_by_line(
        2,
        rope + Vec3::new(-3., 0.1, -10.),
        rope + Vec3::new(1., 0., 10.),
    );
    assert!(line(&game).is_none(), "shot down");
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    let rope = line(&game).unwrap().pos + Vec3::Y * ROPE_HEIGHT;
    game.cut_by_line(1, rope - Vec3::Z * 9., rope + Vec3::Z * 9.);
    assert!(line(&game).is_some(), "not by its own setter");
    game.cut_by_line(2, rope - Vec3::Z * 9., rope + Vec3::Z * 9.);
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    let rope = line(&game).unwrap().pos + Vec3::Y * ROPE_HEIGHT;
    game.cut_by_blast(2, rope + Vec3::new(2.5, -1.5, 0.5), 2.);
    assert!(line(&game).is_none(), "blown down");
}

#[test]
fn no_line_near_a_rider_on_foot_or_shielded() {
    let mut game = game(TWISTS);
    give_kit(&mut game, 1);
    {
        let r = &mut game.seats.get_mut(&2).unwrap().r;
        r.pos = FIELD + Vec3::new(3., 0., LINE_AHEAD + 2.);
        r.kit.foot_ticks = 10;
    }
    set_line(&mut game, 1);
    assert!(line(&game).is_none());
    assert!(game.has_bunting(1));
}

#[test]
fn a_line_survives_a_checkpoint_and_its_own_setter_runs_into_it_later() {
    let mut game = game(TWISTS);
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    let mut game = Game::restore(&encode(&game.rules()), &game.checkpoint().unwrap()).unwrap();
    assert!(line(&game).is_some());
    // The setter comes back round from 60 m: no longer warned, but it
    // was immune when the line went up, so it rides through.
    let at = line(&game).unwrap().pos;
    ride_through(&mut game, 1, at - Vec3::Z * 5., 18., false);
    assert!(!thrown(&game, 1));
}

#[test]
fn the_line_comes_down_after_thirty_seconds() {
    let mut game = game(TWISTS);
    give_kit(&mut game, 1);
    set_line(&mut game, 1);
    game.tick_no += LINE_TICKS;
    game.advance_field();
    game.string_bunting();
    assert!(line(&game).is_none());
    assert!(game.lines.as_ref().unwrap().is_empty());
}

#[test]
fn pads_hand_over_a_kit_only_with_the_switch() {
    for (twists, kit) in [(TWISTS, true), (Twists::NOBODY_DIES, false)] {
        let mut game = game(twists);
        let pad = game
            .rules
            .map
            .pads()
            .iter()
            .position(|(item, _)| *item == Item::Health)
            .unwrap();
        game.seats.get_mut(&1).unwrap().r.pos = game.rules.map.pads()[pad].1;
        game.interact(&[]);
        assert_eq!(game.has_bunting(1), kit);
    }
}
