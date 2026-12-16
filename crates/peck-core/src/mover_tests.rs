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
/// A jockey thrown by the Quarry's boulder rides `input` (the tick and when
/// they were thrown) while a guest, `LAG` ticks behind the host's word as on
/// a slow link, replays what it sent since. When the host puts the jockey
/// back in the saddle, the tick it did and the worst gap between host and
/// guest over the next `LAG` ticks.
fn remount_forecast(input: impl Fn(u32, Option<u32>) -> Input) -> (Option<u32>, f32) {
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
    const LAG: u32 = 6;
    let mut frames = std::collections::VecDeque::new();
    let mut inputs = std::collections::VecDeque::new();
    let (mut thrown, mut back, mut worst) = (false, None, 0f32);
    let (mut older, mut down) = (None, None);
    for n in 1..=boulder.period() + 30 * HZ {
        let i = input(n, down);
        step(&mut game, i);
        frames.push_back(game.snapshot(1).unwrap());
        inputs.push_back(i);
        if frames.len() > LAG as usize + 1 {
            older = frames.pop_front();
            inputs.pop_front();
        }
        let host = game.rider(1).unwrap();
        thrown |= host.kit.foot_ticks > 0;
        if thrown && down.is_none() {
            down = Some(n);
        }
        if !thrown || frames.len() <= LAG as usize {
            continue;
        }
        // The guest has the snapshot LAG ticks old and replays what it sent since.
        let current = &frames[0];
        let mut predictor = predicted_blast::RiderPredictor::default();
        predictor.observe_rivals(current, older.as_ref());
        let mut guest = current.own;
        for (k, i) in inputs.iter().enumerate().skip(1) {
            predictor.step_with_rivals(
                &mut guest,
                *i,
                false,
                current.tick + k as u32,
                &current.arena,
                &[],
                &[],
            );
        }
        let mounted = host.kit.foot_ticks == 0;
        if mounted && back.is_none() {
            back = Some(n);
            assert_eq!(guest.kit.foot_ticks, 0, "the remount was not foreseen");
        }
        if back.is_some_and(|at| n <= at + LAG) {
            worst = worst.max(host.pos.distance(guest.pos));
        }
        if back.is_some_and(|at| n > at + LAG) {
            break;
        }
    }
    (back, worst)
}

/// From v69 a guest foresees its own remount: thrown by a boulder, it jumps
/// for its bird once the bird is at rest, and its prediction puts it in the
/// saddle where the host does.
#[test]
fn a_predicted_guest_remounts_where_the_host_remounts_it() {
    // A fresh jump every ten ticks, from three seconds after the throw,
    // when the loose bird has come to rest: a bird still running is carried
    // on at its last pace, which only the network soaks can judge.
    let (back, worst) = remount_forecast(|n, down| Input {
        slot: ARENA_MOVEMENT,
        seq: n,
        buttons: if down.is_some_and(|d| n > d + 3 * HZ) && n.is_multiple_of(10) {
            JUMP
        } else {
            0
        },
        ..Default::default()
    });
    println!("remount: back at tick {back:?}, worst prediction error {worst:.3} m");
    assert!(back.is_some(), "never back in the saddle");
    assert!(worst < 0.5, "{worst}");
}

/// A jockey who walks on, away from their bird, past the run-back cap and
/// a second and a half more: the host stops calling the bird and sets it
/// down beside them whenever they leave its reach. The guest sets it down
/// there too, and mounts it at rest, not as a bird sprinting back.
#[test]
fn a_predicted_guest_finds_a_stranded_bird_where_the_host_sets_it_down() {
    let stranded = u32::from(RUN_BACK_CAP_TICKS + STRANDED_TICKS);
    let (back, worst) = remount_forecast(|n, down| {
        let late = down.is_some_and(|d| n > d + stranded + HZ);
        Input {
            slot: ARENA_MOVEMENT,
            seq: n,
            forward: if down.is_some_and(|d| n > d + 2 * HZ) {
                110
            } else {
                0
            },
            // A slow turn keeps the walk off the walls.
            yaw: (n.wrapping_mul(40)) as i16,
            buttons: if late && n.is_multiple_of(17) {
                JUMP
            } else {
                0
            },
            ..Default::default()
        }
    });
    println!("stranded remount: back at tick {back:?}, worst prediction error {worst:.3} m");
    assert!(back.is_some(), "never back in the saddle");
    assert!(worst < 0.5, "{worst}");
}

/// The wire rounds a bird's speed to whole metres a second. Its last two
/// places give the pace closer, unless it was set down between them: a
/// bird that leapt two metres in six ticks runs at the wire's speed.
#[test]
fn a_loose_birds_pace_keeps_to_the_wire() {
    let mut game = solo(ArenaId::Quarry, Twists::STANDARD);
    for _ in 0..10 {
        step(&mut game, Input::default());
    }
    let mut current = game.snapshot(1).unwrap();
    current.own.kit.foot_ticks = 30;
    current.arena.own_bird = 77;
    let at = current.own.pos + Vec3::X * 1.5;
    current.arena.objects.push(ObjectView {
        velocity: [3, 0, 0],
        life_left: 0,
        id: 77,
        kind: ObjectKind::Bird,
        livery: 0,
        xyz: pack(at),
        yaw: 0,
    });
    let pace = |previous_at: Vec3| {
        let mut previous = current.clone();
        previous.tick -= 6;
        previous.arena.objects.last_mut().unwrap().xyz = pack(previous_at);
        let mut predictor = predicted_blast::RiderPredictor::default();
        predictor.trace_remounts(true);
        predictor.observe_rivals(&current, Some(&previous));
        predictor.remount_traces().1.seen.unwrap().pace
    };
    // Slowing to about 3 m/s: the run gives the pace at the last tick,
    // a little under its average of 3.55.
    let slowing = pace(at - Vec3::X * 0.355);
    assert!(slowing.x > 2.95 && slowing.x < 3.15, "{slowing}");
    // Set down beside its rider between the two snapshots.
    assert_eq!(pace(at - Vec3::X * 2.), Vec3::new(3., 0., 0.));
}

/// Where a jockey went back into the saddle: the tick, the input that did
/// it and the speed it left at.
type Mount = (u32, u32, Vec3);

/// A jockey thrown by the Quarry's boulder walks off and stands, then jumps
/// every ten ticks from `phase` on once the host calls its bird back, so
/// the bird comes in at a run. The host, under rules `schema`, misses one
/// input at `stall` and holds the last one, as on a stalled uplink: from
/// there it plays input `seq` at tick `seq + 1`. Returns the host's mount
/// and its snapshots.
fn held_tick_host(
    phase: u32,
    stall: u32,
    schema: u8,
) -> (Option<Mount>, Vec<Snapshot>, Vec<Input>) {
    let map = ArenaId::Quarry;
    let boulder = the(map, MoverKind::Boulder);
    let Path::Slide { a, b, .. } = boulder.path else {
        panic!()
    };
    let mut game = solo(map, Twists::STANDARD);
    game.schema = schema;
    {
        let r = &mut game.seats.get_mut(&1).unwrap().r;
        r.pos = ((a + b) / 2.).with_y(a.y - 1.999);
        r.vel = Vec3::ZERO;
    }
    let cap = u32::from(RUN_BACK_CAP_TICKS);
    let mut down = None;
    let mut inputs = vec![Input::default()];
    let mut frames = vec![game.snapshot(1).unwrap()];
    let (mut played, mut mount) = (Input::default(), None);
    for n in 1..=boulder.period() + 30 * HZ {
        // The input the guest sends at tick n.
        let walking = down.is_some_and(|d| n > d + 2 * HZ && n <= d + 4 * HZ);
        inputs.push(Input {
            slot: ARENA_MOVEMENT,
            seq: n,
            forward: if walking { 110 } else { 0 },
            yaw: (n.wrapping_mul(40)) as i16,
            buttons: if down.is_some_and(|d| n > d + cap) && n % 10 == phase {
                JUMP
            } else {
                0
            },
            ..Default::default()
        });
        if n != stall {
            played = inputs[if n > stall { n - 1 } else { n } as usize];
        }
        let was = game.rider(1).unwrap();
        step(&mut game, played);
        frames.push(game.snapshot(1).unwrap());
        let host = game.rider(1).unwrap();
        if down.is_none() && host.kit.foot_ticks > 0 {
            down = Some(n);
        }
        if was.kit.foot_ticks > 0 && host.kit.foot_ticks == 0 && host.hp > 0 && down.is_some() {
            mount = mount.or(Some((n, host.ack, host.vel)));
        }
        // The guest's replay reaches past the mount.
        if mount.is_some_and(|(at, ..)| n >= at + 24) {
            break;
        }
    }
    (mount, frames, inputs)
}

/// The guest's forecast from the snapshot at `tick`: it replays the inputs
/// the host has yet to play, leaving out `skip` of them, from the tick after.
/// Its mount, and the furthest it strays from the host tick by tick.
fn held_tick_guest(
    frames: &[Snapshot],
    inputs: &[Input],
    tick: u32,
    skip: u32,
) -> (Option<Mount>, f32) {
    let current = &frames[tick as usize];
    let older = &frames[tick as usize - 6];
    let mut predictor = predicted_blast::RiderPredictor::default();
    predictor.observe_rivals(current, Some(older));
    let mut guest = current.own;
    let ack = current.own.ack;
    let (mut mount, mut worst) = (None, 0f32);
    for (k, seq) in (ack + 1 + skip..=ack + 16).enumerate() {
        let at = tick + 1 + k as u32;
        let was = guest.kit.foot_ticks;
        predictor.step_with_rivals(
            &mut guest,
            inputs[seq as usize],
            false,
            at,
            &current.arena,
            &[],
            &[],
        );
        if was > 0 && guest.kit.foot_ticks == 0 {
            mount = mount.or(Some((at, seq, guest.vel)));
        }
        worst = worst.max(guest.pos.distance(frames[at as usize].own.pos));
    }
    (mount, worst)
}

/// A jump phase, the host's mount, and each guest's mount and furthest stray.
type HeldTickRemount = (u32, Mount, (Option<Mount>, f32), (Option<Mount>, f32));

/// For each jump phase whose remount the host makes a few ticks after a
/// held input: the host's mount, the guest's that replays the held input,
/// and the guest's that leaves it out, with how far each strays.
fn held_tick_remounts(schema: u8) -> Vec<HeldTickRemount> {
    let mut found = Vec::new();
    for phase in 0..10 {
        let (Some((free, ..)), ..) = held_tick_host(phase, u32::MAX, schema) else {
            continue;
        };
        // The host holds one input a few ticks before the mount, and the
        // guest has the snapshot of the tick after.
        let stall = free - 4;
        let (Some(host), frames, inputs) = held_tick_host(phase, stall, schema) else {
            continue;
        };
        let snapshot = stall + 1;
        assert_eq!(
            snapshot - frames[snapshot as usize].own.ack,
            1,
            "one held tick"
        );
        if host.0 <= snapshot || host.0 > snapshot + 8 {
            continue;
        }
        let narrow = held_tick_guest(&frames, &inputs, snapshot, 0);
        let skipped = held_tick_guest(&frames, &inputs, snapshot, 1);
        println!(
            "v{schema} phase {phase}: host {host:?} guest {narrow:?} one held left out {skipped:?}"
        );
        found.push((phase, host, narrow, skipped));
    }
    found
}

/// The capped Polder miss, on the Quarry under rules 72: a guest one tick
/// behind the host after a held input jumped for a returning bird a tick
/// out of step, and mounted it at rest where the host had it leave at the
/// bird's run, or the other way round. Replaying the held input as well
/// puts the jump on the host's tick: the forecast mounts where, when and
/// as fast as the host.
#[test]
fn a_guest_one_held_tick_behind_remounts_on_the_hosts_tick() {
    let found = held_tick_remounts(GOOSE_TRAIL_VERSION);
    assert!(found.len() >= 5, "{}", found.len());
    let mut wrong_speed = 0;
    for (phase, host, (narrow, _), (skipped, _)) in found {
        let (tick, seq, velocity) = narrow.expect("the remount was not foreseen");
        assert_eq!((tick, seq), (host.0, host.1), "phase {phase}");
        assert!(
            velocity.distance(host.2) < 0.5,
            "phase {phase}: {velocity} {}",
            host.2
        );
        // Leaving the held input out puts it out of step every time, and
        // for some phases the jockey leaves at the bird's run, not at rest.
        let skipped = skipped.expect("no remount");
        assert_ne!((skipped.0, skipped.1), (host.0, host.1), "phase {phase}");
        wrong_speed += usize::from(skipped.2.distance(host.2) > 10.);
    }
    assert!(wrong_speed > 0);
}

/// From v73 a remount leaves at no more than the cap: before, a jockey who
/// caught a bird at its run left at up to 42 m/s.
#[test]
fn a_remount_leaves_at_no_more_than_the_cap_from_v73() {
    let speed = |schema| {
        let (Some((_, _, velocity)), ..) = held_tick_host(1, u32::MAX, schema) else {
            panic!("never back in the saddle");
        };
        velocity.length()
    };
    let (before, after) = (speed(GOOSE_TRAIL_VERSION), speed(REMOUNT_PACE_VERSION));
    println!("remount at a run: v72 {before:.2} m/s, v73 {after:.2} m/s");
    assert!(before > 30., "{before}");
    assert!(after <= REMOUNT_PACE_CAP + 1e-3, "{after}");
}

/// The capped Polder slip under rules 73: whether the host catches the bird
/// on the tick it arrives or a tick later, a guest one held tick out of step
/// strays no more than 4 m. Under 72 the same slip strayed further.
#[test]
fn a_remount_a_tick_out_of_step_strays_less_than_four_metres_from_v73() {
    let strays = |schema| {
        let found = held_tick_remounts(schema);
        // Caught on the arrival tick, at the run, and a tick later, at rest.
        assert!(found.iter().any(|(_, host, ..)| host.2.length() > 5.));
        assert!(found.iter().any(|(_, host, ..)| host.2.length() < 1.));
        found
            .iter()
            .map(|(_, _, narrow, skipped)| narrow.1.max(skipped.1))
            .fold(0f32, f32::max)
    };
    let (before, after) = (strays(GOOSE_TRAIL_VERSION), strays(REMOUNT_PACE_VERSION));
    println!("a tick out of step: v72 strays {before:.2} m, v73 {after:.2} m");
    assert!(before > 4., "{before}");
    assert!(after <= 4., "{after}");
}
