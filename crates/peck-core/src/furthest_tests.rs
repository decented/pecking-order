//! Furthest run (v46): metres ridden, the run bonus, the crown and the final
//! furlong.
use super::*;

const FURTHEST: u16 = Twists::NOBODY_DIES | Twists::FURTHEST_RUN;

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
    game
}

/// Ride `id` at `speed` for `ticks`, scoring as the tick would.
fn ride(game: &mut Game, id: u64, speed: f32, ticks: u32) {
    for _ in 0..ticks {
        for (&other, seat) in game.seats.iter_mut() {
            seat.r.vel = if other == id {
                Vec3::Z * speed
            } else {
                Vec3::ZERO
            };
        }
        game.ride_for_metres();
    }
}

fn score(game: &Game, id: u64) -> i16 {
    game.rider(id).unwrap().score
}

fn knock_off(game: &mut Game, by: u64, id: u64) {
    let from = game.rider(by).unwrap().pos;
    game.seats.get_mut(&id).unwrap().r.hp = 10;
    game.damage(by, id, 25, false, Weapon::Laser, from, false);
}

#[test]
fn a_mounted_rider_scores_the_metres_they_ride_at_a_trot_or_faster() {
    let mut game = game(FURTHEST);
    ride(&mut game, 1, 20., HZ);
    assert_eq!(score(&game, 1), 20);
    assert!((game.run_metres(1) - 20.).abs() < 0.01);
    // A walk scores nothing.
    ride(&mut game, 1, TROT_SPEED - 1., HZ * 3);
    assert_eq!(score(&game, 1), 20);
}

#[test]
fn nothing_scores_on_foot() {
    let mut game = game(FURTHEST);
    knock_off(&mut game, 2, 1);
    ride(&mut game, 1, 20., HZ);
    assert_eq!(score(&game, 1), 0);
    assert_eq!(game.run_metres(1), 0.);
}

#[test]
fn a_knock_off_pays_half_the_victims_run_and_the_victim_keeps_their_score() {
    let mut game = game(FURTHEST);
    game.seats.get_mut(&3).unwrap().r.score = 1000;
    ride(&mut game, 2, 20., HZ * 10);
    let ridden = score(&game, 2);
    assert!((199..=200).contains(&ridden), "{ridden}");
    knock_off(&mut game, 1, 2);
    assert!((99..=100).contains(&score(&game, 1)), "half of a 200 m run");
    assert_eq!(score(&game, 2), ridden, "the victim keeps what they scored");
    assert_eq!(game.run_metres(2), 0., "their run starts again");
    assert!((game.longest_run(2) - 200.).abs() < 0.1);
}

#[test]
fn knocking_off_the_crown_pays_the_whole_run() {
    let mut game = game(FURTHEST);
    ride(&mut game, 2, 20., HZ * 10);
    assert_eq!(game.crown(), Some(2));
    knock_off(&mut game, 1, 2);
    assert!(
        (199..=200).contains(&score(&game, 1)),
        "{}",
        score(&game, 1)
    );
}

#[test]
fn the_leader_wears_the_crown() {
    let mut game = game(FURTHEST);
    assert_eq!(game.crown(), None, "nobody has scored");
    ride(&mut game, 3, 20., HZ);
    assert_eq!(game.crown(), Some(3));
    ride(&mut game, 2, 30., HZ);
    assert_eq!(game.crown(), Some(2));
    let view = game.snapshot(1).unwrap().furthest.unwrap();
    assert_eq!(view.crown, 2);
    assert!(
        game.snapshot(1)
            .unwrap()
            .others
            .iter()
            .any(|o| o.id == 2 && o.run == 30)
    );
}

#[test]
fn the_final_furlong_counts_everything_double() {
    let mut game = game(FURTHEST);
    let target = game.frag_target();
    assert_eq!(target, 2400);
    ride(&mut game, 2, 20., HZ * 5);
    game.seats.get_mut(&3).unwrap().r.score = target * 7 / 8 + 1;
    assert!(game.final_furlong());
    let before = score(&game, 1);
    ride(&mut game, 1, 20., HZ);
    let doubled = score(&game, 1) - before;
    assert!((39..=40).contains(&doubled), "riding doubles: {doubled}");
    knock_off(&mut game, 1, 2);
    let bonus = score(&game, 1) - before - doubled;
    assert!((99..=101).contains(&bonus), "the whole 100 m run: {bonus}");
}

#[test]
fn the_last_minute_is_the_final_furlong_too() {
    let mut game = game(FURTHEST);
    assert!(!game.final_furlong());
    let started = game.tick_no;
    game.started = Some(started);
    game.tick_no = started + MATCH_TICKS - FURLONG_CLOCK_TICKS;
    assert!(game.final_furlong());
}

#[test]
fn the_first_rider_to_the_distance_wins() {
    let mut game = game(FURTHEST);
    let target = game.frag_target();
    game.seats.get_mut(&2).unwrap().r.score = target - 5;
    ride(&mut game, 2, 20., HZ);
    let time = Time::at_tick(game.tick_no as u64 + 1, HZ).unwrap();
    game.tick(time).unwrap();
    assert_eq!(game.outcome(), Some(2));
}

#[test]
fn nobody_dies_alone_still_scores_knock_offs() {
    let mut game = game(Twists::NOBODY_DIES);
    ride(&mut game, 2, 20., HZ * 10);
    assert_eq!(score(&game, 2), 0, "no metres without Furthest run");
    knock_off(&mut game, 1, 2);
    assert_eq!(score(&game, 1), 1);
    assert_eq!(game.crown(), None);
    assert!(game.snapshot(1).unwrap().furthest.is_none());
}

#[test]
fn furthest_run_needs_nobody_dies() {
    let rules = Rules {
        twists: Twists(Twists::FURTHEST_RUN),
        ..Rules::default()
    };
    assert!(!rules.twists.furthest_run());
    assert_eq!(
        score_target(VERSION, rules.twists, 8),
        frag_target(VERSION, 8)
    );
}
