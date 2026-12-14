//! Rules v59: a head-on wall is a glance, not a dead stop, and a Breakaway
//! rider starts down the longest straight.
use super::*;

/// A rider holding forward with random steering, its view riding with the
/// bird as the default key steering does: the longest stretch, in ticks,
/// a mounted rider spent below 2 m/s after the first second, and how many
/// such stretches went past 1.5 s.
fn hold_forward(map: ArenaId, schema: u8, spot: u64, seed: u64, seconds: u32) -> (u32, u32) {
    let rules = Rules {
        twists: Twists::STANDARD,
        map,
        bots: 0,
        ..Rules::default()
    };
    let mut game = Game::new(rules, seed).past_opening();
    game.schema = schema;
    let seat = game.start_seat(spot, false);
    game.seats.insert(spot, seat);
    let mut rng = seed.wrapping_mul(6364136223846793005).wrapping_add(spot);
    let mut next = || {
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (rng >> 33) as u32
    };
    let mut yaw = f32::from(game.rider(spot).unwrap().yaw) / 10430.378;
    let (mut side, mut hold) = (0_i8, 0_u32);
    let (mut stall, mut longest, mut long) = (0_u32, 0_u32, 0_u32);
    for t in 0..seconds * HZ {
        let r = game.rider(spot).unwrap();
        if hold == 0 {
            side = [-127, 0, 0, 127][(next() % 4) as usize];
            hold = 20 + next() % 70;
        }
        hold -= 1;
        let mut i = Input {
            forward: 127,
            side,
            seq: t + 1,
            ..Default::default()
        };
        yaw += breakaway_steer(&r, i);
        if r.speed() >= STEER_FROM {
            // The view eases back behind the bird's line.
            let line = libm::atan2f(r.vel.x, r.vel.z);
            let mut off = (yaw - line) % std::f32::consts::TAU;
            if off > std::f32::consts::PI {
                off -= std::f32::consts::TAU;
            } else if off < -std::f32::consts::PI {
                off += std::f32::consts::TAU;
            }
            yaw -= off * 0.04;
        }
        i.yaw = (yaw * 10430.378) as i32 as i16;
        let seat = game.seats.get_mut(&spot).unwrap();
        seat.last = i;
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        let r = game.rider(spot).unwrap();
        let mounted = r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0;
        if t >= HZ && mounted && r.speed() < 2. {
            stall += 1;
            longest = longest.max(stall);
            if std::env::var("WEDGE_DEBUG").is_ok() && stall % 60 == 1 {
                println!(
                    "{map:?} {spot} {seed} t={t} pos={:?} vel={:?} grounded={} side={side} yaw={yaw:.2}",
                    r.pos, r.vel, r.grounded
                );
            }
            if stall == HZ * 3 / 2 + 1 {
                long += 1;
            }
        } else {
            stall = 0;
        }
    }
    (longest, long)
}

fn survey(schema: u8) -> Vec<(ArenaId, u64, u64, u32)> {
    let mut wedged = Vec::new();
    for map in [
        ArenaId::Coop,
        ArenaId::Thornwatch,
        ArenaId::RedGorge,
        ArenaId::Clover,
        ArenaId::Serpent,
        ArenaId::Quarry,
        ArenaId::Polder,
        ArenaId::Cinder,
    ] {
        if map.spec().is_some() && schema < WEAPONS_VERSION {
            continue;
        }
        for spot in 1..=16 {
            for seed in [3, 11] {
                let (longest, long) = hold_forward(map, schema, spot, seed, 30);
                if long > 0 {
                    wedged.push((map, spot, seed, longest));
                }
            }
        }
    }
    wedged
}

#[test]
#[ignore = "slow survey; run to compare rules versions"]
fn survey_wedges_by_version() {
    for schema in [GLANCE_VERSION - 1, GLANCE_VERSION] {
        let wedged = survey(schema);
        println!("v{schema}: {} wedged runs of 96: {wedged:?}", wedged.len());
    }
}

#[test]
fn holding_forward_never_wedges_a_breakaway_rider_from_v59() {
    let wedged = survey(VERSION);
    assert!(
        wedged.is_empty(),
        "wedged (arena, spot, seed, ticks): {wedged:?}"
    );
}

#[test]
fn before_v59_a_head_on_wall_still_stops_the_bird() {
    // v58 replays keep the old contact: the same survey wedges most runs.
    assert!(survey(GLANCE_VERSION - 1).len() > 48);
}

const EAST: i16 = (std::f32::consts::FRAC_PI_2 * 10430.378) as i16;

/// A rider galloping due east from the middle of The Coop.
fn head_on(schema: u8) -> Game {
    let rules = Rules {
        twists: Twists::STANDARD,
        bots: 0,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 5).past_opening();
    game.schema = schema;
    let seat = game.start_seat(1, false);
    game.seats.insert(1, seat);
    let r = &mut game.seats.get_mut(&1).unwrap().r;
    r.pos = Vec3::new(0., 0.004, 0.);
    r.vel = Vec3::X * 20.;
    r.yaw = EAST;
    game
}

fn east(seq: u32) -> Input {
    Input {
        seq,
        forward: 127,
        yaw: EAST,
        ..Default::default()
    }
}

/// The slowest the rider ran after first meeting a wall, if it met one.
fn ride_east(game: &mut Game, ticks: u32) -> Option<f32> {
    let mut slowest = None::<f32>;
    for seq in 1..=ticks {
        game.seats.get_mut(&1).unwrap().last = east(seq);
        let before = game.rider(1).unwrap().speed();
        game.tick(Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap())
            .unwrap();
        let after = game.rider(1).unwrap().speed();
        if slowest.is_some() || after < before * 0.8 {
            slowest = Some(slowest.unwrap_or(f32::MAX).min(after));
        }
    }
    slowest
}

#[test]
fn a_galloping_bird_glances_off_a_wall_and_keeps_running() {
    let slowest = ride_east(&mut head_on(VERSION), 240).expect("the rider met a wall");
    assert!(
        slowest >= GLANCE_FLOOR - 0.1,
        "it slowed to {slowest:.2} m/s"
    );
    let stopped = ride_east(&mut head_on(GLANCE_VERSION - 1), 240).expect("a wall");
    assert!(
        stopped < 1.,
        "before v59 the wall stops it, at {stopped:.2} m/s"
    );
}

#[test]
fn the_client_predicts_the_glance_as_the_authority_rides_it() {
    let mut g = head_on(VERSION);
    let mut motion = RiderPredictor::default();
    let mut worst = 0_f32;
    let mut glanced = false;
    for seq in 1..=240 {
        let snap = g.snapshot(1).unwrap();
        motion.observe_rivals(&snap, None);
        let mut rider = g.rider(1).unwrap();
        let tick = g.tick_no + 1;
        motion.step_with_rivals(
            &mut rider,
            east(seq),
            false,
            tick,
            &snap.arena,
            &snap.others,
            &[],
        );
        g.seats.get_mut(&1).unwrap().last = east(seq);
        g.tick(Time::at_tick(u64::from(g.tick_no) + 1, HZ).unwrap())
            .unwrap();
        let truth = g.rider(1).unwrap();
        glanced |= truth.vel.x.abs() < truth.vel.z.abs() && truth.speed() > 2.;
        worst =
            worst.max(rider.pos.distance(truth.pos) + rider.vel.distance(truth.vel) / HZ as f32);
    }
    assert!(glanced, "the bird turned along the wall");
    assert!(worst < 1e-3, "the prediction strayed {worst} m");
}

#[test]
fn every_coop_start_points_down_a_straight_from_v59() {
    let rules = Rules {
        twists: Twists::STANDARD,
        bots: 0,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 1);
    game.schema = VERSION;
    for life in 0..16 {
        let r = game.grid_start(1, life);
        let ahead = r.vel.normalize() * STRAIGHT;
        let clear = ArenaId::Coop
            .trace(r.pos + Vec3::Y * 0.015, ahead, RADIUS, HEIGHT)
            .map_or(STRAIGHT, |(t, _)| STRAIGHT * t);
        assert!(clear >= 24., "start {life} faces a wall {clear:.1} m ahead");
    }
}
