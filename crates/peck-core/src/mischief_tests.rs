//! Mischief (v45): honk, whistle, dive, scare fatigue, any saddle and the
//! bird that always arrives.
use super::*;

fn step(g: &mut Game) {
    let time = Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
    g.tick(time).unwrap();
}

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

/// Throw rider `id` and stand them still where they land, bird beside them.
fn throw(game: &mut Game, id: u64) {
    let from = game.rider(1).unwrap().pos;
    game.seats.get_mut(&id).unwrap().r.hp = 10;
    let attacker = if id == 1 { 2 } else { 1 };
    game.damage(attacker, id, 25, false, Weapon::Laser, from, false);
    for _ in 0..HZ {
        step(game);
    }
}

fn bird_of(game: &Game, id: u64) -> MovingObject {
    game.field
        .objects
        .iter()
        .find(|o| o.owner == id && o.kind.is_bird())
        .cloned()
        .unwrap()
}

fn place(game: &mut Game, id: u64, pos: Vec3) {
    let seat = game.seats.get_mut(&id).unwrap();
    seat.r.pos = pos;
    seat.r.vel = Vec3::ZERO;
}

fn place_bird(game: &mut Game, id: u64, pos: Vec3) {
    for o in game
        .field
        .objects
        .iter_mut()
        .filter(|o| o.owner == id && o.kind.is_bird())
    {
        o.pos = pos;
        o.vel = Vec3::ZERO;
        o.ammo = 0;
        o.launch = Vec3::ZERO;
    }
}

fn press(game: &mut Game, id: u64, buttons: u8) {
    game.seats.get_mut(&id).unwrap().last.buttons = buttons;
}

const ND: u16 = Twists::NOBODY_DIES;
const SADDLE: u16 = Twists::NOBODY_DIES | Twists::ANY_SADDLE;
/// Open ground in the middle of The Coop's infield.
const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

#[test]
fn a_mounted_honk_scares_a_rivals_loose_bird_away() {
    let mut game = game(ND);
    throw(&mut game, 2);
    place(&mut game, 2, FIELD + Vec3::X * 30.);
    place_bird(&mut game, 2, FIELD);
    place(&mut game, 1, FIELD - Vec3::Z * 8.);
    place(&mut game, 3, FIELD - Vec3::Z * 14.);
    press(&mut game, 1, HONK);
    step(&mut game);
    let bird = bird_of(&game, 2);
    assert!(bird.ammo > 0, "the bird bolts");
    assert!(bird.launch.z > 0.5, "away from the honk: {:?}", bird.launch);
    assert!(game.honking(1));
    assert!(
        game.snapshot(3)
            .unwrap()
            .others
            .iter()
            .any(|o| o.id == 1 && o.motion.honking())
    );
}

#[test]
fn each_scare_of_the_same_bird_runs_shorter() {
    assert_eq!(
        (0..6).map(mischief::fatigued).collect::<Vec<_>>(),
        [34, 22, 17, 13, 11, 9]
    );
    let mut game = game(ND);
    throw(&mut game, 2);
    place(&mut game, 2, FIELD + Vec3::X * 30.);
    let mut runs = Vec::new();
    for _ in 0..3 {
        place_bird(&mut game, 2, FIELD);
        place(&mut game, 1, FIELD - Vec3::Z * 8.);
        press(&mut game, 1, HONK);
        step(&mut game);
        runs.push(bird_of(&game, 2).ammo);
        press(&mut game, 1, 0);
        for _ in 0..HZ * 2 {
            step(&mut game);
        }
    }
    assert!(runs[0] > runs[1] && runs[1] > runs[2], "{runs:?}");
    assert_eq!(game.bird_scares(2), 3);
}

#[test]
fn a_held_honk_honks_once_and_waits_for_the_cooldown() {
    let mut game = game(ND);
    throw(&mut game, 2);
    place(&mut game, 2, FIELD + Vec3::X * 30.);
    place(&mut game, 1, FIELD - Vec3::Z * 8.);
    place_bird(&mut game, 2, FIELD);
    press(&mut game, 1, HONK);
    for _ in 0..HZ {
        step(&mut game);
    }
    assert_eq!(game.bird_scares(2), 1, "held: one honk");
}

#[test]
fn a_whistle_brings_the_bird_toward_its_rider() {
    let mut game = game(ND);
    throw(&mut game, 2);
    place(&mut game, 2, FIELD);
    place_bird(&mut game, 2, FIELD + Vec3::X * 20.);
    let before = bird_of(&game, 2).pos.distance(FIELD);
    press(&mut game, 2, HONK);
    for _ in 0..30 {
        step(&mut game);
    }
    let after = bird_of(&game, 2).pos.distance(game.rider(2).unwrap().pos);
    assert!(after < before - 4., "{before:.1} m to {after:.1} m");
}

#[test]
fn a_rider_on_foot_dives_once_per_throw() {
    let mut game = game(ND);
    throw(&mut game, 2);
    place(&mut game, 2, FIELD);
    place_bird(&mut game, 2, FIELD + Vec3::X * 40.);
    for _ in 0..10 {
        step(&mut game);
    }
    press(&mut game, 2, SLIDE);
    step(&mut game);
    let dive = game.rider(2).unwrap();
    assert!(dive.vel.with_y(0.).length() > 7., "a lunge: {:?}", dive.vel);
    for _ in 0..HZ {
        step(&mut game);
    }
    assert!(
        game.rider(2).unwrap().vel.with_y(0.).length() < 7.,
        "only once"
    );
}

#[test]
fn the_classic_rules_ignore_honk() {
    let mut game = game(0);
    throw(&mut game, 2);
    place(&mut game, 2, FIELD + Vec3::X * 30.);
    place_bird(&mut game, 2, FIELD);
    place(&mut game, 1, FIELD - Vec3::Z * 8.);
    press(&mut game, 1, HONK);
    step(&mut game);
    assert_eq!(bird_of(&game, 2).ammo, 0);
}

#[test]
fn any_saddle_takes_the_nearest_bird_and_hands_yours_on() {
    let mut game = game(SADDLE);
    throw(&mut game, 2);
    throw(&mut game, 3);
    let livery_3 = bird_of(&game, 3).livery;
    let own_2 = bird_of(&game, 2).id;
    place(&mut game, 2, FIELD);
    place_bird(&mut game, 3, FIELD + Vec3::X * 0.5);
    place_bird(&mut game, 2, FIELD + Vec3::X * 30.);
    place(&mut game, 3, FIELD + Vec3::X * 50.);
    press(&mut game, 2, USE);
    step(&mut game);
    let rider = game.rider(2).unwrap();
    assert_eq!(rider.kit.foot_ticks, 0, "rider 2 took rider 3's bird");
    let (ridden, owner) = (
        Appearance::unpack(rider.livery),
        Appearance::unpack(livery_3),
    );
    assert_eq!(
        (ridden.breed, ridden.coat, ridden.trim, ridden.coat_rgb),
        (owner.breed, owner.coat, owner.trim, owner.coat_rgb),
        "in its owner's colours"
    );
    // Rider 3 now owns the bird rider 2 left: nobody is stranded.
    assert_eq!(bird_of(&game, 3).id, own_2);
    assert_eq!(game.loose_birds(), 1);
}

#[test]
fn without_any_saddle_a_rivals_bird_cant_be_taken() {
    let mut game = game(ND);
    throw(&mut game, 2);
    throw(&mut game, 3);
    place(&mut game, 2, FIELD);
    place_bird(&mut game, 3, FIELD + Vec3::X * 0.5);
    place_bird(&mut game, 2, FIELD + Vec3::X * 30.);
    place(&mut game, 3, FIELD + Vec3::X * 50.);
    press(&mut game, 2, USE);
    step(&mut game);
    assert!(game.rider(2).unwrap().kit.foot_ticks > 0);
}

#[test]
fn a_stranded_bird_arrives_after_the_cap_whatever_the_route() {
    let mut game = game(ND);
    throw(&mut game, 2);
    while game.rider(2).unwrap().kit.foot_ticks < RUN_BACK_CAP_TICKS {
        step(&mut game);
    }
    // Pin the bird far away every tick, as a route dead end would.
    let r = game.rider(2).unwrap();
    for _ in 0..STRANDED_TICKS - 1 {
        place_bird(&mut game, 2, r.pos + Vec3::X * 40.);
        step(&mut game);
    }
    step(&mut game);
    let r = game.rider(2).unwrap();
    let bird = bird_of(&game, 2);
    assert!(
        game.rules.map.can_mount(&r, bird.pos),
        "the bird is beside its rider"
    );
}

#[test]
fn a_stranded_bird_is_set_down_once_and_never_drags_its_rider() {
    let mut game = game(ND);
    throw(&mut game, 2);
    while game.rider(2).unwrap().kit.foot_ticks < RUN_BACK_CAP_TICKS {
        step(&mut game);
    }
    let r = game.rider(2).unwrap();
    for _ in 0..STRANDED_TICKS - 1 {
        place_bird(&mut game, 2, r.pos + Vec3::X * 40.);
        step(&mut game);
    }
    // The rider stays on foot for three more seconds without mounting. Before
    // v51 the bird was put on them every tick and shoved them along.
    let mut last = game.rider(2).unwrap().pos;
    let mut placed = None;
    for _ in 0..3 * HZ {
        step(&mut game);
        let r = game.rider(2).unwrap();
        assert!(r.kit.foot_ticks > 0, "nobody pressed mount");
        let moved = r.pos.with_y(0.).distance(last.with_y(0.));
        assert!(moved < 0.2, "the rider was dragged {moved:.2} m in a tick");
        last = r.pos;
        let bird = bird_of(&game, 2).pos;
        assert!(
            game.rules.map.can_mount(&r, bird),
            "the bird stays within reach"
        );
        let gap = bird.with_y(0.).distance(r.pos.with_y(0.));
        assert!(gap > 1.3, "beside, not on top: {gap:.2} m");
        placed.get_or_insert(bird);
    }
}

#[test]
fn a_stranded_bird_lands_clear_of_other_riders() {
    let mut game = game(ND);
    throw(&mut game, 2);
    while game.rider(2).unwrap().kit.foot_ticks < RUN_BACK_CAP_TICKS {
        step(&mut game);
    }
    let r = game.rider(2).unwrap();
    // A mounted rival stands where the bird would go first, on the right.
    let ahead = Input {
        yaw: r.yaw,
        ..Default::default()
    }
    .direction()
    .with_y(0.)
    .normalize();
    let right = Vec3::new(ahead.z, 0., -ahead.x);
    place(&mut game, 3, r.pos + right * 1.6);
    for _ in 0..STRANDED_TICKS - 1 {
        place_bird(&mut game, 2, r.pos + Vec3::X * 40.);
        place(&mut game, 3, r.pos + right * 1.6);
        step(&mut game);
    }
    place(&mut game, 3, r.pos + right * 1.6);
    step(&mut game);
    let bird = bird_of(&game, 2).pos;
    let rival = game.rider(3).unwrap().pos;
    let r = game.rider(2).unwrap();
    assert!(game.rules.map.can_mount(&r, bird), "within reach");
    assert!(
        bird.with_y(0.).distance(rival.with_y(0.)) > 1.7,
        "clear of the rival: {:.2} m",
        bird.with_y(0.).distance(rival.with_y(0.))
    );
}
