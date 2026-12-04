//! Nobody dies (v44): a knock-off is the score, a rider on foot can't be hit
//! or attack, the throw grows with speed and the bird comes back by seven
//! seconds whatever happens.
use super::*;

fn step(g: &mut Game) {
    let time = Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
    g.tick(time).unwrap();
}

fn duel(twists: Twists) -> Game {
    let rules = Rules {
        twists,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 19).past_opening();
    for id in [1, 2] {
        let seat = game.start_seat(id, false);
        game.seats.insert(id, seat);
    }
    game
}

fn nobody_dies() -> Twists {
    Twists::default().with(Twists::NOBODY_DIES, true)
}

/// Rider 1 lands the hit that empties rider 2's grip.
fn knock_off(game: &mut Game) {
    let from = game.rider(1).unwrap().pos;
    game.seats.get_mut(&2).unwrap().r.hp = 10;
    game.damage(1, 2, 25, false, Weapon::Laser, from, false);
}

#[test]
fn a_knock_off_scores_and_nobody_dies() {
    let mut game = duel(nobody_dies());
    knock_off(&mut game);
    let thrown = game.rider(2).unwrap();
    assert!(thrown.kit.foot_ticks > 0, "thrown off the bird");
    assert_eq!(thrown.dead, 0);
    assert_eq!(game.rider(1).unwrap().score, 1);
    assert_eq!(game.kills[Weapon::Laser as usize], 1);
    let record = game.kill_records().last().unwrap();
    assert!(record.is_frag(), "the knock-off is the scoring record");
    assert_eq!(game.snapshot(2).unwrap().eliminated_by, Some(1));
    assert!(game.snapshot(1).unwrap().twists.nobody_dies());
}

#[test]
fn the_classic_rules_still_score_only_frags() {
    let mut game = duel(Twists::default());
    knock_off(&mut game);
    assert!(game.rider(2).unwrap().kit.foot_ticks > 0);
    assert_eq!(game.rider(1).unwrap().score, 0);
    assert!(!game.kill_records().last().unwrap().is_frag());
}

#[test]
fn a_rider_on_foot_can_be_neither_hit_nor_armed() {
    let mut game = duel(nobody_dies());
    knock_off(&mut game);
    for _ in 0..30 {
        step(&mut game);
    }
    let before = game.rider(2).unwrap();
    assert!(game.untouchable(&before) && game.shielded(&before));
    let from = game.rider(1).unwrap().pos;
    game.damage(1, 2, 80, true, Weapon::Egg, from, true);
    assert_eq!(game.rider(2).unwrap().hp, before.hp);
    assert_eq!(game.rider(1).unwrap().score, 1);
    // A thrown rider who pulls the trigger fires nothing.
    let shots = game.shots;
    let seat = game.seats.get_mut(&2).unwrap();
    seat.last.buttons = FIRE;
    seat.last.slot = 0;
    for _ in 0..30 {
        step(&mut game);
    }
    assert_eq!(game.shots, shots);
}

#[test]
fn the_faster_the_rider_the_further_the_throw() {
    let throw = |speed: f32| {
        let mut game = duel(nobody_dies());
        let seat = game.seats.get_mut(&2).unwrap();
        let forward = Input {
            yaw: seat.r.yaw,
            ..Default::default()
        }
        .direction();
        seat.r.vel = forward * speed;
        knock_off(&mut game);
        let rider = game.rider(2).unwrap();
        let bird = game
            .field
            .objects
            .iter()
            .find(|o| o.owner == 2 && o.kind.is_bird())
            .unwrap();
        // The rider's flight from launch to landing, less the bird's coast
        // to a stop (it keeps 94% of its speed each tick).
        let airtime = 2. * rider.vel.y / 23.;
        let coast = bird.vel.with_y(0.).length() * DT / 0.06;
        let apart = rider.vel.with_y(0.).dot(forward) * airtime - coast;
        (apart, bird.vel.with_y(0.).length())
    };
    let (trot, _) = throw(8.);
    let (gallop, bird) = throw(24.);
    let (redline, _) = throw(36.);
    assert!(trot > 3. && trot < 9., "trot {trot:.1} m");
    assert!(gallop > 12. && gallop < 22., "gallop {gallop:.1} m");
    assert!(redline > 22. && redline < 34., "redline {redline:.1} m");
    assert!(bird < 8., "the bird pulls up: {bird:.1} m/s");
}

#[test]
fn the_bird_comes_back_by_the_cap_whatever_happens() {
    let mut game = duel(nobody_dies());
    knock_off(&mut game);
    // Chase the bird well away from its rider.
    let rider = game.rider(2).unwrap().pos;
    let bird = game
        .field
        .objects
        .iter_mut()
        .find(|o| o.owner == 2 && o.kind.is_bird())
        .unwrap();
    bird.pos = rider + Vec3::new(40., 0., 0.);
    bird.vel = Vec3::ZERO;
    while game.rider(2).unwrap().kit.foot_ticks < RUN_BACK_CAP_TICKS {
        step(&mut game);
    }
    step(&mut game);
    assert!(
        game.field
            .objects
            .iter()
            .any(|o| o.owner == 2 && o.kind == ObjectKind::ReturningBird),
        "the bird sprints back at the cap"
    );
    for _ in 0..HZ * 2 {
        step(&mut game);
    }
    let r = game.rider(2).unwrap();
    assert!(
        game.field
            .objects
            .iter()
            .any(|o| o.owner == 2 && o.kind.is_bird() && game.rules.map.can_mount(&r, o.pos)),
        "the bird reaches its rider"
    );
}

#[test]
fn remounting_gives_the_shield_and_full_grip() {
    let mut game = duel(nobody_dies());
    knock_off(&mut game);
    for _ in 0..HZ {
        step(&mut game);
    }
    let rider = game.rider(2).unwrap().pos;
    for o in game.field.objects.iter_mut().filter(|o| o.owner == 2) {
        o.pos = rider;
        o.vel = Vec3::ZERO;
    }
    let seat = game.seats.get_mut(&2).unwrap();
    seat.last.buttons = JUMP;
    for _ in 0..4 {
        step(&mut game);
        if game.rider(2).unwrap().kit.foot_ticks == 0 {
            break;
        }
    }
    let back = game.rider(2).unwrap();
    assert_eq!(back.kit.foot_ticks, 0, "back in the saddle");
    assert_eq!(back.hp, 100);
    assert!(game.shielded(&back), "shielded after remounting");
}

#[test]
fn speed_bands_read_from_the_birds_speed() {
    assert_eq!(SpeedBand::of(5.), SpeedBand::Walk);
    assert_eq!(SpeedBand::of(12.), SpeedBand::Trot);
    assert_eq!(SpeedBand::of(GALLOP_SPEED), SpeedBand::Gallop);
    assert_eq!(SpeedBand::of(31.), SpeedBand::Redline);
}

#[test]
fn a_faster_rider_hits_harder_across_the_whole_range() {
    let scales: Vec<f32> = [0., 10., 15., 20., 25., 30., 36., 42., 50.]
        .map(hit_scale)
        .to_vec();
    assert!(scales.windows(2).all(|w| w[1] >= w[0]), "{scales:?}");
    assert!((scales[1] - 0.8).abs() < 1e-6 && (scales[3] - 1.).abs() < 1e-6);
    assert!((scales[5] - 1.2).abs() < 1e-6 && (scales[7] - 1.4).abs() < 1e-6);
    // Strictly rising inside each band.
    assert!(scales[2] > scales[1] && scales[4] > scales[3] && scales[6] > scales[5]);
}

#[test]
fn from_v47_an_egg_from_a_faster_rider_takes_more_grip() {
    let grip_after = |twists: Twists, speed: f32, weapon: Weapon| {
        let mut game = duel(twists);
        game.seats.get_mut(&1).unwrap().r.vel = Vec3::Z * speed;
        let from = game.rider(1).unwrap().pos;
        game.damage(1, 2, 20, false, weapon, from, false);
        game.rider(2).unwrap().hp
    };
    assert_eq!(grip_after(nobody_dies(), 0., Weapon::Egg), 100 - 16);
    assert_eq!(grip_after(nobody_dies(), 20., Weapon::Egg), 100 - 20);
    assert_eq!(grip_after(nobody_dies(), 30., Weapon::Egg), 100 - 24);
    // Laser Eyes already scale with speed; the classic rules are unchanged.
    assert_eq!(grip_after(nobody_dies(), 30., Weapon::Laser), 100 - 20);
    assert_eq!(grip_after(Twists::default(), 30., Weapon::Egg), 100 - 20);
}
