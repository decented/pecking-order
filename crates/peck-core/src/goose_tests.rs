//! Rules v71: the Golden Goose.
use super::*;

const FIELD: Vec3 = Vec3::new(0., 0.001, 0.);

/// Riders 1 onwards at `at`, mounted and well, in a v71 match under way.
fn field(at: &[Vec3]) -> Game {
    let mut game = Game::new(Rules::default(), 19);
    game.tick_no = 1000;
    game.started = Some(0);
    for (n, p) in at.iter().enumerate() {
        let id = n as u64 + 1;
        let mut seat = game.start_seat(id, false);
        seat.r.pos = FIELD + *p;
        seat.r.vel = Vec3::ZERO;
        seat.r.yaw = 0;
        seat.r.spawn_tick = 0;
        seat.r.hp = 100;
        game.seats.insert(id, seat);
    }
    game
}

/// A landed golden egg at `at`, nobody's.
fn egg_at(game: &mut Game, at: Vec3) {
    game.goose = Some(Goose {
        due: 1,
        dropped: true,
        called: true,
        egg: Some(GoldenEgg {
            id: 500,
            at: FIELD + at,
            lands: 0,
            carrier: 0,
        }),
        brood: None,
    });
}

fn goose(game: &Game) -> Goose {
    game.goose.unwrap()
}

fn holds_goose(game: &Game, id: u64) -> bool {
    game.rider(id)
        .unwrap()
        .kit
        .slots
        .iter()
        .any(|s| s.weapon == Weapon::Goose)
}

fn upkeep(game: &mut Game, layers: &[u64]) {
    game.tick_no += 1;
    game.goose_upkeep(layers);
}

/// Rider 1 takes a golden egg and lays it running along +Z at `speed`.
fn laid(rivals: &[Vec3], speed: f32) -> Game {
    let at: Vec<Vec3> = std::iter::once(Vec3::ZERO)
        .chain(rivals.iter().copied())
        .collect();
    let mut game = field(&at);
    egg_at(&mut game, Vec3::ZERO);
    upkeep(&mut game, &[]);
    assert!(holds_goose(&game, 1));
    game.seats.get_mut(&1).unwrap().r.vel = Vec3::Z * speed;
    upkeep(&mut game, &[1]);
    game
}

#[test]
fn a_brood_travels_as_one_object_and_comes_back_whole() {
    for start in [0, 5, 2047, 2048, 99_999] {
        for age in [0, 1, 500, BROOD_TICKS - 1] {
            let brood = Brood {
                id: 77,
                owner: 1003,
                start,
                origin: unpack(pack(Vec3::new(3.3, 1.2, -7.9))),
                yaw: -12345,
                length: 33,
                popped: 0b1010_0000_0101,
            };
            let view = brood.object();
            let wire: ObjectView = decode(&encode(&view), 64).unwrap();
            assert_eq!(Brood::from_object(&wire, start + age), Some(brood));
        }
    }
}

#[test]
fn the_egg_drops_once_between_minutes_three_and_six_and_the_feed_calls_it() {
    let mut game = field(&[Vec3::ZERO, Vec3::X * 5.]);
    upkeep(&mut game, &[]);
    let due = goose(&game).due;
    assert!((GOOSE_DROP_FROM..GOOSE_DROP_FROM + GOOSE_DROP_SPAN).contains(&due));
    assert!(goose(&game).egg.is_none());
    game.tick_no = due - 1;
    upkeep(&mut game, &[]);
    let egg = goose(&game).egg.unwrap();
    // Far from both riders.
    assert!(egg.at.with_y(0.).distance(FIELD) > 15., "{:?}", egg.at);
    let view = game.snapshot(1).unwrap();
    let falling = view
        .arena
        .objects
        .iter()
        .find_map(GoldenEggView::from_object)
        .unwrap();
    assert!(falling.parachute());
    assert!(falling.pos.y > egg.at.y + 30.);
    assert!(!game.kill_records().any(|r| r.goose_landing()));
    for _ in 0..GOOSE_FALL_TICKS {
        upkeep(&mut game, &[]);
    }
    let landed: Vec<_> = game.kill_records().filter(|r| r.goose_landing()).collect();
    assert_eq!(landed.len(), 1);
    let view = game.snapshot(2).unwrap();
    let egg = view
        .arena
        .objects
        .iter()
        .find_map(GoldenEggView::from_object)
        .unwrap();
    assert!(!egg.parachute() && egg.carrier.is_none());
    // Never again this match.
    for _ in 0..HZ * 60 {
        upkeep(&mut game, &[]);
    }
    assert_eq!(game.kill_records().filter(|r| r.goose_landing()).count(), 1);
    assert!(KillFeed::read(&KillFeed::new(game.kill_records().copied()).to_bytes()).is_some());
}

#[test]
fn riding_over_the_egg_takes_it_and_an_unseat_drops_it_for_anyone() {
    let mut game = field(&[Vec3::ZERO, Vec3::X * 20.]);
    egg_at(&mut game, Vec3::ZERO);
    upkeep(&mut game, &[]);
    assert!(holds_goose(&game, 1));
    let r = game.rider(1).unwrap();
    assert_eq!(r.kit.handheld(), Weapon::Goose);
    assert_eq!(goose(&game).egg.unwrap().carrier, 1);
    // Carried, it follows the carrier for the map.
    game.seats.get_mut(&1).unwrap().r.pos = FIELD + Vec3::X * 4.;
    upkeep(&mut game, &[]);
    let view = game.snapshot(2).unwrap();
    let egg = view
        .arena
        .objects
        .iter()
        .find_map(GoldenEggView::from_object)
        .unwrap();
    assert_eq!(egg.carrier, Some(1));
    // Thrown off the bird: it falls there.
    game.seats.get_mut(&1).unwrap().r.kit.foot_ticks = 1;
    upkeep(&mut game, &[]);
    assert!(!holds_goose(&game, 1));
    let egg = goose(&game).egg.unwrap();
    assert_eq!(egg.carrier, 0);
    assert!(egg.at.distance(FIELD + Vec3::X * 4.) < 0.5);
    game.seats.get_mut(&2).unwrap().r.pos = FIELD + Vec3::X * 4.5;
    upkeep(&mut game, &[]);
    assert!(holds_goose(&game, 2));
}

#[test]
fn a_full_rack_still_takes_the_goose_into_the_slot_in_hand() {
    let mut game = field(&[Vec3::ZERO]);
    let r = &mut game.seats.get_mut(&1).unwrap().r;
    r.kit.slots = [Slot {
        weapon: Weapon::Egg,
        ammo: 5,
    }; 3];
    r.kit.selected = 2;
    egg_at(&mut game, Vec3::ZERO);
    upkeep(&mut game, &[]);
    let kit = game.rider(1).unwrap().kit;
    assert_eq!(kit.slots[1].weapon, Weapon::Goose);
    assert_eq!(kit.selected, 2);
}

#[test]
fn firing_lays_twelve_eggs_that_hatch_chicks_on_the_trail() {
    let game = laid(&[], 16.);
    assert!(!holds_goose(&game, 1));
    assert!(goose(&game).egg.is_none());
    let brood = goose(&game).brood.unwrap();
    assert_eq!(brood.owner, 1);
    assert!(brood.length > 20, "{}", brood.length);
    let map = game.rules.map;
    let start = brood.start;
    assert_eq!(brood.eggs(map, start).len(), 1);
    // The last four still rolling as the last is laid.
    assert_eq!(brood.eggs(map, start + 3 * HZ - 15).len(), 4);
    assert!(brood.chicks(map, start + HZ - 1).is_empty());
    assert_eq!(brood.chicks(map, start + HZ).len(), 1);
    let all = start + 11 * GOOSE_LAY_EVERY + HZ;
    let chicks = brood.chicks(map, all);
    assert_eq!(chicks.len(), GOOSE_EGGS);
    let (along, across) = brood.axes();
    for c in &chicks {
        let off = c.pos - brood.origin;
        assert!((-2.1..=f32::from(brood.length) + 2.1).contains(&off.dot(along)));
        assert!(off.dot(across).abs() <= 4.6);
        assert!(!c.scattering);
    }
    // Every client derives the same brood from the wire.
    let wire = Brood::from_object(&brood.object(), all + 7).unwrap();
    assert_eq!(wire.chicks(map, all + 7), brood.chicks(map, all + 7));
    // Then they scatter, and go.
    let late = brood.scatters(11) + 10;
    assert!(brood.chicks(map, late).iter().all(|c| c.scattering));
    assert!(brood.chicks(map, start + BROOD_TICKS).is_empty());
}

#[test]
fn chicks_laser_a_rival_near_the_trail_and_the_owner_scores_with_the_goose() {
    // Beside the trail, not on it: out of reach of the chicks' feet.
    let rival = Vec3::new(7., 0., 12.);
    let mut game = laid(&[rival], 16.);
    let start = goose(&game).brood.unwrap().start;
    let mut lowest = 100;
    while game.tick_no < start + BROOD_TICKS + 5 {
        upkeep(&mut game, &[]);
        let r = &mut game.seats.get_mut(&2).unwrap().r;
        lowest = lowest.min(r.hp);
        if r.hp < 100 {
            assert_eq!(r.hit_by, Weapon::Goose);
        }
        // Stand fast: a fresh rider each time one falls.
        if r.hp <= 0 || r.dead > 0 {
            break;
        }
        r.pos = FIELD + rival;
    }
    assert!(lowest < 60, "{lowest}");
    // The owner is never a target.
    let brood = Brood {
        start: game.tick_no - 3 * HZ,
        ..goose(&laid(&[], 16.)).brood.unwrap()
    };
    let map = game.rules.map;
    let owner_only = brood.lasers(map, brood.start + 4 * HZ, [(1, brood.origin)]);
    assert!(owner_only.is_empty());
}

#[test]
fn a_dozen_chicks_kill_in_seconds_but_a_rival_can_ride_out() {
    let brood = goose(&laid(&[], 6.)).brood.unwrap();
    let game = laid(&[], 6.);
    let map = game.rules.map;
    let tick = brood.start + 11 * GOOSE_LAY_EVERY + HZ + 30;
    let centre = brood.origin + brood.axes().0 * f32::from(brood.length) * 0.5;
    let lasers = brood.lasers(map, tick, [(9, centre)]);
    // Most of them, from the middle of a short trail.
    assert!(lasers.len() >= 8, "{}", lasers.len());
    let far = brood.lasers(map, tick, [(9, centre + brood.axes().1 * 16.)]);
    assert!(far.is_empty());
}

#[test]
fn any_hit_pops_a_chick_but_not_the_owners_own() {
    let mut game = laid(&[Vec3::X * 30.], 12.);
    let brood = goose(&game).brood.unwrap();
    game.tick_no = brood.hatched(GOOSE_EGGS - 1) + 30;
    let map = game.rules.map;
    let chick = brood.chicks(map, game.tick_no)[3];
    let body = chick.pos + Vec3::Y * CHICK_EYE;
    let across = Vec3::X * 6.;
    game.goose_pop_line(1, body - across, body + across);
    assert_eq!(goose(&game).brood.unwrap().popped, 0);
    game.goose_pop_line(2, body - across, body + across);
    let popped = goose(&game).brood.unwrap();
    assert_ne!(popped.popped & 1 << chick.index, 0);
    assert!(
        popped
            .chicks(map, game.tick_no)
            .iter()
            .all(|c| c.index != chick.index)
    );
    // A blast pops every chick in reach.
    let others = popped.chicks(map, game.tick_no);
    game.goose_pop_blast(2, others[0].pos, 2.);
    assert_ne!(goose(&game).brood.unwrap().popped & 1 << others[0].index, 0);
    // A rival rides one down.
    let next = goose(&game).brood.unwrap().chicks(map, game.tick_no + 1)[0];
    game.seats.get_mut(&2).unwrap().r.pos = next.pos;
    upkeep(&mut game, &[]);
    assert_ne!(goose(&game).brood.unwrap().popped & 1 << next.index, 0);
}

#[test]
fn a_crowded_snapshot_with_a_full_brood_fits_one_datagram() {
    let at: Vec<Vec3> = std::iter::once(Vec3::ZERO)
        .chain((0..30).map(|n| Vec3::new((n % 6) as f32 * 3. - 8., 0., 6. + (n / 6) as f32 * 3.)))
        .collect();
    let mut game = laid(&at[1..], 14.);
    for id in 1..=at.len() as u64 {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        r.kit.slots = [Slot {
            weapon: Weapon::Zap,
            ammo: ZAP_LIFE,
        }; 3];
        r.kit.selected = 1;
        r.kit.charge = 255;
    }
    let brood = goose(&game).brood.unwrap();
    game.goose.as_mut().unwrap().egg = Some(GoldenEgg {
        id: 900,
        at: FIELD,
        lands: game.tick_no + 100,
        carrier: 0,
    });
    for n in 0..30 {
        let o = weapons::object(
            ObjectKind::Scorch,
            1,
            Vec3::X * n as f32,
            Vec3::new(9., 9., 9.),
            game.tick_no + 200,
        );
        game.field.add(o);
    }
    game.tick_no = brood.hatched(GOOSE_EGGS - 1) + 10;
    for id in 1..=at.len() as u64 {
        let s = game.snapshot(id).unwrap();
        assert!(encode(&s).len() <= 1023, "{} bytes", encode(&s).len());
        let wire = Snapshot::read(&encode(&s)).unwrap();
        let sent = wire
            .arena
            .objects
            .iter()
            .find_map(|o| Brood::from_object(o, wire.tick))
            .unwrap();
        assert_eq!(sent, brood);
        assert!(
            wire.arena
                .objects
                .iter()
                .any(|o| o.kind == ObjectKind::GoldenEgg)
        );
    }
}

#[test]
fn older_rules_and_practice_have_no_goose() {
    let game = Game::new_for_schema(Rules::default(), 19, BRAWL_VERSION);
    assert!(game.goose.is_none());
    let rules = Rules {
        practice: true,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 19);
    game.started = Some(0);
    game.tick_no = GOOSE_DROP_FROM + GOOSE_DROP_SPAN + 10;
    game.goose_upkeep(&[]);
    assert!(goose(&game).egg.is_none() && !goose(&game).dropped);
}

#[test]
fn a_bot_rides_for_a_near_egg_and_lays_it_with_a_rival_behind() {
    let mut game = field(&[Vec3::ZERO, Vec3::new(0., 0., -10.)]);
    egg_at(&mut game, Vec3::new(0., 0., 20.));
    let seat = game.seats.get_mut(&1).unwrap();
    seat.bot = true;
    seat.skill = Some(1);
    assert!(game.golden_egg_near(FIELD, 40.).is_some());
    // Holding it, running away from a rival on its tail: it lays.
    game.goose.as_mut().unwrap().egg = None;
    egg_at(&mut game, Vec3::ZERO);
    upkeep(&mut game, &[]);
    assert!(holds_goose(&game, 1));
    let seat = game.seats.get_mut(&1).unwrap();
    seat.r.vel = Vec3::Z * 15.;
    let bot = game.seats[&1].clone();
    let (input, _) = game.think(1, &bot);
    assert_ne!(input.buttons & FIRE, 0);
}
