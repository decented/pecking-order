//! Rules v60 (round 13): on The Coop a mounted Breakaway bird glances off
//! the oval's outer lip instead of riding over it into the service lane,
//! and a glance from a trot or faster keeps a trot, so the rider can still
//! fire.
use super::*;

/// What one rider did holding forward with random steering, its view riding
/// with the bird as the default key steering does.
#[derive(Default, Clone, Copy)]
struct Ride {
    /// Mounted ticks counted (after the first three seconds).
    mounted: u32,
    /// ... below a trot, where nothing fires.
    slow: u32,
    /// ... in The Coop's service lane.
    lane: u32,
    /// Stretches below 2 m/s longer than 1.5 s.
    stalls: u32,
}

fn steer(game: &mut Game, spot: u64, seconds: u32, seed: u64, from: u32) -> Ride {
    let mut rng = seed.wrapping_mul(6364136223846793005).wrapping_add(spot);
    let mut next = || {
        rng = rng
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        (rng >> 33) as u32
    };
    let mut yaw = f32::from(game.rider(spot).unwrap().yaw) / 10430.378;
    let (mut side, mut hold) = (0_i8, 0_u32);
    let mut ride = Ride::default();
    let mut stall = 0;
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
        game.seats.get_mut(&spot).unwrap().last = i;
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        let r = game.rider(spot).unwrap();
        let mounted = r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0;
        if t >= from && mounted {
            ride.mounted += 1;
            if r.speed() < SpeedBand::TROT {
                ride.slow += 1;
            }
            if game.rules.map == ArenaId::Coop && coop_return::return_deck(r.pos).is_some() {
                ride.lane += 1;
            }
            if r.speed() < 2. {
                stall += 1;
                if stall == HZ * 3 / 2 + 1 {
                    ride.stalls += 1;
                    if std::env::var("WEDGE_DEBUG").is_ok() {
                        println!("stall at t={t} pos={:?} vel={:?}", r.pos, r.vel);
                    }
                }
            } else {
                stall = 0;
            }
        } else {
            stall = 0;
        }
    }
    ride
}

fn game(map: ArenaId, schema: u8, seed: u64) -> Game {
    let rules = Rules {
        twists: Twists::STANDARD,
        map,
        bots: 0,
        ..Rules::default()
    };
    let mut game = Game::new(rules, seed).past_opening();
    game.schema = schema;
    game
}

/// One minute from grid start `spot`.
fn from_start(map: ArenaId, schema: u8, spot: u64, seed: u64) -> Ride {
    let mut game = game(map, schema, seed);
    let seat = game.start_seat(spot, false);
    game.seats.insert(spot, seat);
    steer(&mut game, spot, 60, seed, 3 * HZ)
}

/// Twenty seconds from standing on spring deck `deck`, mounted: the
/// spring throws the bird back over the bank.
fn from_deck(schema: u8, deck: usize, seed: u64) -> Ride {
    let mut game = game(ArenaId::Coop, schema, seed);
    let mut seat = game.start_seat(1, false);
    let at = coop_return::DECKS[deck];
    seat.r.pos = at + Vec3::Y * 0.01;
    seat.r.vel = Vec3::ZERO;
    seat.r.grounded = true;
    let inward = coop_return::inward(at);
    seat.r.yaw = (libm::atan2f(inward.x, inward.z) * 10430.378) as i32 as i16;
    game.seats.insert(1, seat);
    steer(&mut game, 1, 20, seed, HZ)
}

fn sum(rides: impl IntoIterator<Item = Ride>) -> (Ride, u32, f32) {
    let mut all = Ride::default();
    let (mut over_quarter, mut worst) = (0, 0_f32);
    for r in rides {
        all.mounted += r.mounted;
        all.slow += r.slow;
        all.lane += r.lane;
        all.stalls += r.stalls;
        let share = r.lane as f32 / r.mounted.max(1) as f32;
        worst = worst.max(share);
        if share > 0.25 {
            over_quarter += 1;
        }
    }
    (all, over_quarter, worst)
}

fn starts(map: ArenaId, schema: u8) -> (Ride, u32, f32) {
    sum((1..=16).flat_map(|spot| [3, 11].map(|seed| from_start(map, schema, spot, seed))))
}

fn decks(schema: u8) -> Ride {
    sum((0..coop_return::DECKS.len()).flat_map(|d| [3, 11].map(|seed| from_deck(schema, d, seed))))
        .0
}

fn pct(a: u32, b: u32) -> f32 {
    100. * a as f32 / b.max(1) as f32
}

#[test]
#[ignore = "slow survey; run to compare rules versions"]
fn survey_lane_and_trot_by_version() {
    for schema in [ARENA_VERSION - 1, ARENA_VERSION] {
        for map in [ArenaId::Coop, ArenaId::Thornwatch, ArenaId::RedGorge] {
            let (r, over, worst) = starts(map, schema);
            println!(
                "v{schema} {map:?}: below a trot {:.1}%, service lane {:.1}% (runs over 25%: {over}/32, worst {:.0}%), stalls {}",
                pct(r.slow, r.mounted),
                pct(r.lane, r.mounted),
                worst * 100.,
                r.stalls
            );
        }
        let d = decks(schema);
        println!(
            "v{schema} Coop spring decks: below a trot {:.1}%, stalls {}",
            pct(d.slow, d.mounted),
            d.stalls
        );
    }
}

#[test]
fn holding_forward_stays_in_the_coop_and_above_a_trot_from_v60() {
    let (r, over, worst) = starts(ArenaId::Coop, VERSION);
    let lane = pct(r.lane, r.mounted);
    let slow = pct(r.slow, r.mounted);
    assert!(lane <= 10., "service lane {lane:.1}% of mounted time");
    assert_eq!(
        over,
        0,
        "runs over a quarter in the lane (worst {:.0}%)",
        worst * 100.
    );
    assert!(slow <= 12., "below a trot {slow:.1}% of mounted time");
    assert_eq!(r.stalls, 0, "stalls below 2 m/s");
    for map in [
        ArenaId::Thornwatch,
        ArenaId::RedGorge,
        ArenaId::Clover,
        ArenaId::Serpent,
        ArenaId::Quarry,
        ArenaId::Polder,
        ArenaId::Cinder,
    ] {
        let (r, ..) = starts(map, VERSION);
        let slow = pct(r.slow, r.mounted);
        assert!(slow <= 10., "{map:?}: below a trot {slow:.1}%");
        assert_eq!(r.stalls, 0, "{map:?}: stalls");
    }
}

#[test]
fn a_spring_lands_a_mounted_bird_running_on_the_oval_from_v60() {
    let d = decks(VERSION);
    assert_eq!(d.stalls, 0, "a spring landing stalled");
    assert!(
        pct(d.slow, d.mounted) <= 12.,
        "below a trot {:.1}%",
        pct(d.slow, d.mounted)
    );
    // Each deck: thrown in, the bird lands inside the lip and runs on.
    for deck in 0..coop_return::DECKS.len() {
        let mut g = game(ArenaId::Coop, VERSION, 3);
        let mut seat = g.start_seat(1, false);
        seat.r.pos = coop_return::DECKS[deck] + Vec3::Y * 0.01;
        seat.r.vel = Vec3::ZERO;
        seat.r.grounded = true;
        g.seats.insert(1, seat);
        for seq in 1..=HZ * 2 {
            g.seats.get_mut(&1).unwrap().last = Input {
                seq,
                ..Default::default()
            };
            g.tick(Time::at_tick(u64::from(g.tick_no) + 1, HZ).unwrap())
                .unwrap();
        }
        let r = g.rider(1).unwrap();
        let out = coop_return::radial(r.pos).length();
        assert!(
            (45. ..coop_return::LIP).contains(&out),
            "deck {deck}: landed {out:.1} m out"
        );
    }
}

/// A bird galloping straight out from the side straight, at `schema`.
fn ride_out(schema: u8) -> Game {
    let mut g = game(ArenaId::Coop, schema, 3);
    let mut seat = g.start_seat(1, false);
    seat.r.pos = Vec3::new(58., 3.7, 0.);
    seat.r.vel = Vec3::new(16., 0., 0.);
    seat.r.yaw = (std::f32::consts::FRAC_PI_2 * 10430.378) as i16;
    g.seats.insert(1, seat);
    g
}

fn east(seq: u32) -> Input {
    Input {
        seq,
        forward: 127,
        yaw: (std::f32::consts::FRAC_PI_2 * 10430.378) as i16,
        ..Default::default()
    }
}

#[test]
fn the_lip_turns_a_bird_back_from_v60_and_let_it_over_before() {
    for (schema, kept) in [(VERSION, true), (ARENA_VERSION - 1, false)] {
        let mut g = ride_out(schema);
        // The speed the tick the bird met the lip, and the slowest after,
        // holding the stick straight at it the whole time.
        let (mut met, mut slowest) = (None, f32::MAX);
        for seq in 1..=HZ * 3 {
            g.seats.get_mut(&1).unwrap().last = east(seq);
            g.tick(Time::at_tick(u64::from(g.tick_no) + 1, HZ).unwrap())
                .unwrap();
            let r = g.rider(1).unwrap();
            if met.is_none() && coop_return::radial(r.pos).length() > coop_return::LIP - 0.05 {
                met = Some(r.speed());
            }
            if met.is_some() {
                slowest = slowest.min(r.speed());
            }
        }
        let r = g.rider(1).unwrap();
        let inside = coop_return::return_deck(r.pos).is_none();
        assert_eq!(inside, kept, "v{schema}: at {:?}", r.pos);
        if kept {
            let met = met.expect("the bird met the lip");
            assert!(
                met >= SpeedBand::TROT - 0.1,
                "v{schema}: met the lip at {met:.2}"
            );
            assert!(
                slowest >= GLANCE_FLOOR - 0.1,
                "v{schema}: slowed to {slowest:.2}"
            );
        }
    }
}

#[test]
fn the_client_predicts_the_lip_as_the_authority_rides_it() {
    let mut g = ride_out(VERSION);
    let mut motion = RiderPredictor::default();
    let mut worst = 0_f32;
    let mut railed = false;
    for seq in 1..=HZ * 3 {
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
        railed |= coop_return::radial(truth.pos).length() > coop_return::LIP - 0.05;
        worst =
            worst.max(rider.pos.distance(truth.pos) + rider.vel.distance(truth.vel) / HZ as f32);
    }
    assert!(railed, "the bird reached the lip");
    assert!(worst < 1e-3, "the prediction strayed {worst} m");
}
