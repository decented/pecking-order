//! Moving obstacles: where each is depends on the tick alone, so the host,
//! a guest's prediction and a match restored from a checkpoint all agree.
use super::*;
use crate::movers::{MoverKind, Path};

fn solo(map: ArenaId, twists: Twists) -> Game {
    let rules = Rules {
        map,
        twists,
        bots: 0,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 5).past_opening();
    let seat = game.start_seat(1, false);
    game.seats.insert(1, seat);
    game
}

fn step(game: &mut Game, input: Input) {
    game.seats.get_mut(&1).unwrap().last = input;
    let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
    game.tick(time).unwrap();
}

fn the(map: ArenaId, kind: MoverKind) -> &'static crate::movers::Mover {
    map.movers().iter().find(|m| m.kind == kind).unwrap()
}

#[test]
fn only_the_arenas_built_with_obstacles_have_any() {
    for map in ArenaId::ALL {
        let expected = matches!(
            map,
            ArenaId::Quarry | ArenaId::Polder | ArenaId::Glacier | ArenaId::Flyover
        );
        assert_eq!(!map.movers().is_empty(), expected, "{map:?}");
    }
    assert_eq!(ArenaId::Quarry.movers().len(), 5);
    assert_eq!(ArenaId::Polder.movers().len(), 4);
    assert_eq!(ArenaId::Glacier.movers().len(), 1);
    assert_eq!(ArenaId::Flyover.movers().len(), 1);
}

#[test]
fn an_obstacle_is_where_the_tick_says_and_comes_round_again() {
    for map in [
        ArenaId::Quarry,
        ArenaId::Polder,
        ArenaId::Glacier,
        ArenaId::Flyover,
    ] {
        for mover in map.movers() {
            let period = mover.period();
            for tick in [0, 17, 233, period - 1] {
                let (now, again) = (mover.pose(tick, 0.), mover.pose(tick + 7 * period, 0.));
                assert!(now.pos.distance(again.pos) < 1e-4, "{map:?} {tick}");
                // Never further in a tick than a rider's own body is deep.
                let next = mover.pose(tick + 1, 0.);
                assert!(now.pos.distance(next.pos) < 0.45, "{map:?} {tick}");
            }
        }
    }
    // The gate is shut three seconds in every nine.
    let gate = the(ArenaId::Quarry, MoverKind::Gate);
    let Path::Slide { a, .. } = gate.path else {
        panic!()
    };
    let shut = (0..gate.period())
        .filter(|&t| gate.pose(t, 0.).pos.distance(a) < 0.5)
        .count();
    assert_eq!(gate.period(), 9 * HZ);
    assert!((150..=200).contains(&shut), "{shut}");
    // The mill turns once in twelve seconds, a sail every three.
    assert!(
        ArenaId::Polder
            .movers()
            .iter()
            .all(|m| m.period() == 12 * HZ)
    );
}

#[test]
fn pads_starts_crates_and_cake_lie_clear_of_every_swept_path() {
    for map in [ArenaId::Quarry, ArenaId::Polder] {
        let spec = map.spec().unwrap();
        let mut points: Vec<(String, Vec3)> = Vec::new();
        for (i, (_, at)) in spec.pads.iter().enumerate() {
            points.push((format!("pad {i}"), *at));
        }
        for (i, start) in spec.starts.iter().enumerate() {
            points.push((format!("start {i}"), start.at));
        }
        for (i, at) in spec.crates.iter().chain(&spec.cake).enumerate() {
            points.push((format!("crate or cake {i}"), *at));
        }
        for (name, at) in points {
            for (m, mover) in map.movers().iter().enumerate() {
                assert!(!mover.sweeps(at, 1.5), "{map:?} {name} under mover {m}");
            }
        }
    }
}

/// A rider held at the shut gate and let through when it opens: the guest's
/// own prediction of it never needs correcting.
#[test]
fn a_predicted_guest_among_the_obstacles_sees_no_correction() {
    let map = ArenaId::Quarry;
    let gate = the(map, MoverKind::Gate);
    let mut game = solo(map, Twists::STANDARD);
    // Wait for the gate to shut.
    while !(game.tick_no + gate.phase).is_multiple_of(gate.period()) {
        step(&mut game, Input::default());
    }
    let shut = gate.pose(game.tick_no, 0.).pos;
    {
        let r = &mut game.seats.get_mut(&1).unwrap().r;
        r.pos = Vec3::new(shut.x - 3., shut.y - 2.199, shut.z);
        r.vel = Vec3::ZERO;
    }
    let current = game.snapshot(1).unwrap();
    let mut predictor = predicted_blast::RiderPredictor::default();
    predictor.observe_rivals(&current, None);
    let mut guest = current.own;
    let (mut worst, mut held, mut through) = (0f32, 0u32, false);
    for n in 1..=7 * HZ {
        let input = Input {
            forward: 127,
            yaw: 16384,
            slot: ARENA_MOVEMENT,
            seq: n,
            ..Default::default()
        };
        step(&mut game, input);
        predictor.step_with_rivals(
            &mut guest,
            input,
            false,
            current.tick + n,
            &current.arena,
            &[],
            &[],
        );
        let host = game.rider(1).unwrap();
        worst = worst.max(host.pos.distance(guest.pos));
        held += u32::from(host.pos.x > shut.x - 1.2 && host.pos.x < shut.x && host.speed() < 0.5);
        through |= host.pos.x > shut.x + 4.;
        if through {
            break;
        }
    }
    println!("gate: held {held} ticks, worst prediction error {worst:.4} m");
    assert!(held > HZ, "{held}");
    assert!(through);
    assert!(worst < 0.01, "{worst}");
    assert_eq!(game.mover_hits, 0);
}

/// A boulder at speed throws a rider from the saddle. Nobody scores for it,
/// and with Nobody Dies on it is a knock-off like any other.
#[test]
fn a_boulder_at_speed_unseats_and_nobody_scores() {
    for twists in [
        Twists::STANDARD,
        Twists::STANDARD.with(Twists::NOBODY_DIES, true),
    ] {
        let map = ArenaId::Quarry;
        let boulder = the(map, MoverKind::Boulder);
        let Path::Slide { a, b, .. } = boulder.path else {
            panic!()
        };
        let mut game = solo(map, twists);
        {
            let r = &mut game.seats.get_mut(&1).unwrap().r;
            r.pos = ((a + b) / 2.).with_y(a.y - 1.999);
            r.vel = Vec3::ZERO;
        }
        let mut struck = None;
        for n in 1..=boulder.period() {
            step(
                &mut game,
                Input {
                    slot: ARENA_MOVEMENT,
                    seq: n,
                    ..Default::default()
                },
            );
            let r = game.rider(1).unwrap();
            if r.hit_by == Weapon::Hazard {
                struck = Some(r);
                break;
            }
        }
        let r = struck.expect("the boulder never came");
        assert!(r.kit.foot_ticks > 0, "still mounted");
        assert!(r.hp > 0 && r.dead == 0);
        assert_eq!(game.mover_hits, 1);
        assert_eq!(game.kills.iter().sum::<u32>(), 0);
        assert!(game.scores().all(|s| s.frags == 0), "someone scored");
        // Thrown clear: the boulder rolls on without holding the rider.
        for n in 0..90 {
            step(
                &mut game,
                Input {
                    slot: ARENA_MOVEMENT,
                    seq: 1000 + n,
                    ..Default::default()
                },
            );
        }
        assert!(game.mover_hits <= 2, "{}", game.mover_hits);
    }
}

/// Seeking a replay restores a checkpoint and plays on. Obstacles carry no
/// state, so the match that was restored ends exactly where the other does.
#[test]
fn a_match_restored_mid_way_plays_on_identically_among_obstacles() {
    for map in [ArenaId::Quarry, ArenaId::Polder] {
        let rules = Rules {
            map,
            bots: 8,
            seats: 8,
            difficulty: 2,
            twists: Twists::STANDARD,
            ..Rules::default()
        };
        let run = |game: &mut Game, ticks: u32| {
            for _ in 0..ticks {
                let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
                game.tick(time).unwrap();
            }
        };
        let mut blows = 0;
        for seed in [31, 32, 33, 34] {
            let mut game = Game::new(rules, seed);
            run(&mut game, 15 * HZ);
            let mut sought = Game::restore(&encode(&rules), &game.checkpoint().unwrap()).unwrap();
            run(&mut game, 45 * HZ);
            run(&mut sought, 45 * HZ);
            assert_eq!(
                game.state_hash().unwrap(),
                sought.state_hash().unwrap(),
                "{map:?} seed {seed}"
            );
            blows += game.mover_hits;
        }
        // The runs met their obstacles: the agreement is not an empty one.
        assert!(blows > 0, "{map:?}");
    }
}

/// Two riders four metres either side of the quarry's gate, on its floor.
fn either_side_of_the_gate(game: &mut Game) -> (Vec3, Vec3) {
    let gate = the(ArenaId::Quarry, MoverKind::Gate);
    let Path::Slide { a, .. } = gate.path else {
        panic!()
    };
    let stand = |x: f32| {
        let over = Vec3::new(a.x + x, a.y + 3., a.z);
        let (t, _) = ArenaId::Quarry
            .trace(over, Vec3::NEG_Y * 12., 0., 0.)
            .unwrap();
        over - Vec3::Y * (12. * t - 0.001)
    };
    let places = (stand(-4.), stand(4.));
    for (id, at) in [(1, places.0), (2, places.1)] {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        (r.pos, r.vel, r.grounded) = (at, Vec3::ZERO, true);
    }
    places
}

/// The gate stops a laser, seed, an egg, the Zap's arc and the line a
/// client draws for its own shot; with the gate drawn back each gets by.
#[test]
fn a_shut_gate_is_cover_from_every_weapon_and_an_open_one_is_not() {
    let map = ArenaId::Quarry;
    let gate = the(map, MoverKind::Gate);
    let Path::Slide { a, b, .. } = gate.path else {
        panic!()
    };
    for weapon in [Weapon::Laser, Weapon::Seed, Weapon::Egg, Weapon::Zap] {
        let mut game = solo(map, Rules::default().twists);
        let seat = game.start_seat(2, false);
        game.seats.insert(2, seat);
        let mut seq = 0;
        let mut idle = |game: &mut Game| {
            seq += 1;
            let input = Input {
                slot: ARENA_MOVEMENT,
                seq,
                ..Default::default()
            };
            game.seats.get_mut(&2).unwrap().last = input;
            step(game, input);
        };
        let mut hurt = [false; 2];
        // Shut, with two seconds of it left; then drawn right back.
        for (phase, at) in [a, b].into_iter().enumerate() {
            let settled = |tick: u32| {
                gate.pose(tick, 0.).pos.distance(at) < 0.01
                    && gate.pose(tick + 120, 0.).pos.distance(at) < 0.01
            };
            for _ in 0..gate.period() + 240 {
                if settled(game.tick_no) && game.tick_no > 5 * HZ {
                    break;
                }
                idle(&mut game);
            }
            assert!(settled(game.tick_no), "{weapon:?} {phase}");
            let (near, far) = either_side_of_the_gate(&mut game);
            idle(&mut game);
            either_side_of_the_gate(&mut game);
            let (eye, chest) = (near + Vec3::Y * 1.6, far + Vec3::Y * 1.3);
            let dir = (chest - eye).normalize();
            assert!(!map.occluded(eye, chest));
            assert_eq!(
                crate::movers::shields(map, game.tick_no, eye, chest),
                phase == 0,
                "{weapon:?}"
            );
            // What the shooter's own client draws.
            let sight = game.snapshot(1).unwrap().primary_sight(dir);
            assert_eq!(sight.point.distance(eye) < 4.5, phase == 0, "{weapon:?}");
            let (since, mut struck) = (game.tick_no, false);
            for n in 0..40 {
                if weapon == Weapon::Zap {
                    game.zap_arc(1, eye, dir);
                } else if n % 20 == 0 {
                    game.shoot(weapons::Shot {
                        id: 1,
                        eye,
                        dir,
                        velocity: Vec3::ZERO,
                        weapon,
                        damage: 20,
                        view: game.tick_no,
                        charge: 0,
                    });
                }
                idle(&mut game);
                struck |= game.rider(2).unwrap().hurt_tick > since;
                either_side_of_the_gate(&mut game);
            }
            hurt[phase] = struck;
        }
        assert_eq!(hurt, [false, true], "{weapon:?}");
    }
}

/// Everyone is told when an obstacle throws a rider: a record with no
/// scorer, which is nobody's unseat.
#[test]
fn a_rider_an_obstacle_throws_is_named_to_everyone() {
    let map = ArenaId::Quarry;
    let boulder = the(map, MoverKind::Boulder);
    let Path::Slide { a, b, .. } = boulder.path else {
        panic!()
    };
    let mut game = solo(map, Twists::STANDARD);
    {
        let r = &mut game.seats.get_mut(&1).unwrap().r;
        r.pos = ((a + b) / 2.).with_y(a.y - 1.999);
        r.vel = Vec3::ZERO;
    }
    for n in 1..=boulder.period() {
        step(
            &mut game,
            Input {
                slot: ARENA_MOVEMENT,
                seq: n,
                ..Default::default()
            },
        );
        if game.rider(1).unwrap().hit_by == Weapon::Hazard {
            break;
        }
    }
    let records: Vec<_> = game.kill_records().collect();
    assert_eq!(records.len(), 1);
    let record = records[0];
    assert!(record.by_obstacle() && !record.is_frag());
    assert_eq!((record.killer, record.victim), (1, 1));
    assert_eq!(record.obstacle_kind(), Some(MoverKind::Boulder));
    // It travels: the feed message carries it, and a rider's own record
    // of another kind may not name one rider twice.
    let bytes = game.kill_feed_window().unwrap();
    let feed = crate::KillFeed::read(&bytes).unwrap();
    assert_eq!(feed.records, vec![*record]);
    let mut forged = feed.clone();
    forged.records[0].weapon = Weapon::Laser;
    assert!(crate::KillFeed::read(&forged.to_bytes()).is_none());
}

/// From v69 a guest's own prediction foresees a boulder's throw as the host
/// decides it, under both ways of being thrown, so the jockey does not jump
/// when the snapshot arrives.
#[test]
fn a_predicted_guest_is_thrown_by_a_boulder_as_the_host_throws_them() {
    for twists in [
        Twists::STANDARD,
        Twists::STANDARD.with(Twists::NOBODY_DIES, true),
    ] {
        let map = ArenaId::Quarry;
        let boulder = the(map, MoverKind::Boulder);
        let Path::Slide { a, b, .. } = boulder.path else {
            panic!()
        };
        let mut game = solo(map, twists);
        {
            let r = &mut game.seats.get_mut(&1).unwrap().r;
            r.pos = ((a + b) / 2.).with_y(a.y - 1.999);
            r.vel = Vec3::ZERO;
        }
        let current = game.snapshot(1).unwrap();
        let mut predictor = predicted_blast::RiderPredictor::default();
        predictor.observe_rivals(&current, None);
        let mut guest = current.own;
        let (mut worst, mut after) = (0f32, None);
        for n in 1..=boulder.period() {
            let input = Input {
                slot: ARENA_MOVEMENT,
                seq: n,
                ..Default::default()
            };
            step(&mut game, input);
            predictor.step_with_rivals(
                &mut guest,
                input,
                false,
                current.tick + n,
                &current.arena,
                &[],
                &[],
            );
            let host = game.rider(1).unwrap();
            worst = worst.max(host.pos.distance(guest.pos));
            if host.hit_by == Weapon::Hazard && after.is_none() {
                assert!(guest.kit.foot_ticks > 0, "{twists:?}: not foreseen");
                after = Some(n);
            }
            if after.is_some_and(|at| n > at + 30) {
                break;
            }
        }
        println!("{twists:?}: worst prediction error {worst:.3} m");
        assert!(after.is_some(), "the boulder never came");
        assert!(worst < 0.05, "{twists:?}: {worst}");
    }
}
