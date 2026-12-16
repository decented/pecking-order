//! The arenas that shipped before v68 still simulate bit for bit.
use super::*;

fn digest(map: ArenaId, twists: Twists, seed: u64) -> String {
    let rules = Rules {
        map,
        bots: 8,
        seats: 8,
        difficulty: 2,
        twists,
        ..Rules::default()
    };
    // Under the rules they were pinned with, so this also shows that rules
    // added since leave v68 recordings alone.
    let mut game = Game::from_recorded_rules(rules, seed, WEAPONS_VERSION).unwrap();
    for _ in 0..2400 {
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
    }
    assert_eq!(game.seats.len(), 8);
    let hash = game.state_hash().unwrap();
    hash[..8].iter().map(|b| format!("{b:02x}")).collect()
}

#[test]
fn the_old_arenas_keep_their_checksums() {
    let got: Vec<String> = [
        ArenaId::Coop,
        ArenaId::RedGorge,
        ArenaId::Thornwatch,
        ArenaId::CoopXl,
    ]
    .into_iter()
    .flat_map(|map| {
        [
            digest(map, Twists::default(), 31),
            digest(map, Twists::STANDARD, 47),
        ]
    })
    .collect();
    assert_eq!(got, GOLDEN, "{got:#?}");
}

const GOLDEN: [&str; 8] = [
    "0b27f64920be3c18",
    "9f029ee04fadadb4",
    "ed0546a7daec83a9",
    "f23801efa6a6d52c",
    "2eb20078a42e1611",
    "47bedc6a10f2a53e",
    "45ab567d175fffac",
    "12815a47b86e2e04",
];

/// The way round an arena a player out for speed would take: the bankings
/// by their high lines, and the ground between.
fn tour(map: ArenaId) -> Vec<Vec3> {
    let lanes = map.spec().unwrap().lanes;
    let lane = |i: usize, forward: bool| {
        let mut points = lanes[i].to_vec();
        if !forward {
            points.reverse();
        }
        points
    };
    let at = |x: f32, z: f32| vec![Vec3::new(x, 0., z)];
    match map {
        // East leaf, through the crossing, west leaf and back: half the clover.
        ArenaId::Clover => [lane(0, true), lane(2, false)].concat(),
        // Along the upper face, round the east bowl, back along the mid
        // terrace and round the west bowl.
        ArenaId::Quarry => [
            lane(0, true),
            lane(2, true),
            at(30., 16.),
            at(-30., 16.),
            lane(3, true),
        ]
        .concat(),
        // From a start near the top: down the banking's high line to the
        // floor, across it, up a ramp and the line again to the plateau.
        ArenaId::Cinder => {
            let ramp = &map.spec().unwrap().ramps[1];
            [
                lane(2, false),
                lane(1, false),
                lane(0, false),
                at(30., -12.),
                vec![ramp.foot, ramp.top],
                // Right onto the road before turning, not across its inner edge.
                vec![ramp.top + ramp.top.with_y(0.).normalize() * 12.],
                lane(1, true)[7..].to_vec(),
                lane(2, true),
                // Round on the plateau.
                vec![Vec3::new(-92., 14., -18.), Vec3::new(-84., 14., -40.)],
                vec![Vec3::new(-96., 14., -12.)],
            ]
            .concat()
        }
        // Round the dike, bend after bend.
        ArenaId::Polder => [lane(0, true), lane(1, true), lane(2, true), lane(3, true)].concat(),
        // The wall lap: the high band down each straight, the wall round
        // each bend.
        ArenaId::CoopOval => [lane(0, true), lane(2, true)].concat(),
        // Up one side of the pipe, round its head and down the other, then
        // back along the floor beside the ice.
        ArenaId::Glacier => [lane(0, true), at(14., -50.), at(-14., -50.)].concat(),
        // Down the east corkscrew, out under the deck, round to the south
        // humpback, up it, along the deck and into the corkscrew again.
        ArenaId::Flyover => [
            lane(0, true),
            at(38., -30.),
            at(30., -66.),
            at(22., -60.),
            vec![
                Vec3::new(22., 4., -22.),
                Vec3::new(22., 8., -4.),
                Vec3::new(50., 8., 0.),
            ],
        ]
        .concat(),
        // Round the salt pan ring, clockwise from the grid.
        ArenaId::Mesa => [
            at(60., 96.),
            at(96., 60.),
            at(96., -60.),
            at(60., -96.),
            at(-60., -96.),
            at(-96., -60.),
            at(-96., 60.),
            at(-60., 96.),
        ]
        .concat(),
        // The lazy S and its way back, over the dune.
        // Down the ribbon, round the far roundabout, back up it and round
        // the near one.
        _ => [
            at(0., 90.),
            lane(0, true),
            at(30., 6.),
            at(-30., -6.),
            lane(1, true),
            at(-20., -90.),
            at(20., -90.),
            lane(3, true),
            at(20., -90.),
            at(-20., -90.),
            lane(1, false),
            at(-30., -6.),
            at(30., 6.),
            lane(0, false),
            at(0., 90.),
            lane(2, true),
        ]
        .concat(),
    }
}

/// A rider touring `map`, steering as a player holding forward would: mean
/// ground speed, the share of ticks at 30 m/s or more, and the longest
/// stall in ticks. With `pair`, a second rider starts on the first one's
/// tail, stays in its wake and is the one measured.
fn ride(map: ArenaId, seconds: u32, pair: bool) -> (f32, f32, u32) {
    let rules = Rules {
        map,
        twists: Twists::STANDARD,
        bots: 0,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 5).past_opening();
    let riders: &[u64] = if pair { &[1, 2] } else { &[1] };
    for &id in riders {
        let seat = game.start_seat(id, false);
        game.seats.insert(id, seat);
    }
    let line = tour(map);
    if pair {
        // The second starts on the first one's tail.
        let lead = game.rider(1).unwrap();
        let seat = game.seats.get_mut(&2).unwrap();
        seat.r.pos = lead.pos - lead.vel.normalize() * 8.;
        (seat.r.vel, seat.r.yaw) = (lead.vel, lead.yaw);
    }
    let mut yaw = [0f32; 2];
    let mut started = false;
    let mut next = [0usize; 2];
    let (mut total, mut fast, mut samples) = (0., 0u32, 0u32);
    let (mut stall, mut longest) = (0u32, 0u32);
    for t in 0..seconds * HZ {
        for (n, &id) in riders.iter().enumerate() {
            let r = game.rider(id).unwrap();
            if (line[next[n]] - r.pos).with_y(0.).length() < 11. {
                next[n] = (next[n] + 1) % line.len();
            }
            // Off the edge of the crater's road, ride on from the ledge below
            // instead of circling under the corner that was missed.
            if map == ArenaId::Cinder && line[next[n]].y - r.pos.y > 4. && r.grounded {
                let gap = |p: &Vec3| p.distance_squared(r.pos);
                let nearest = (0..line.len())
                    .min_by(|&a, &b| gap(&line[a]).total_cmp(&gap(&line[b])))
                    .unwrap();
                if line[nearest].y - r.pos.y < 4. {
                    next[n] = (nearest + 1) % line.len();
                }
            }
            let mut goal = line[next[n]];
            if n == 1 {
                // Sit in the leader's wake while it is close ahead.
                let lead = game.rider(1).unwrap();
                let gap = (lead.pos - r.pos).with_y(0.);
                // On the crater's ledges a line cut to a far leader goes over the edge.
                let reach = if map == ArenaId::Cinder { 14. } else { 30. };
                // A leader on a deck overhead is no wake to sit in.
                let level = (lead.pos.y - r.pos.y).abs() < 2.;
                if gap.length() < reach && gap.dot(r.vel) > 0. && level {
                    goal = lead.pos;
                    next[1] = next[0];
                }
            }
            let to = goal - r.pos;
            if !started {
                yaw[n] = f32::from(r.yaw) / 10430.378;
            }
            // A steady hand: three degrees a tick at most.
            let mut turn = (libm::atan2f(to.x, to.z) - yaw[n]) % std::f32::consts::TAU;
            if turn > std::f32::consts::PI {
                turn -= std::f32::consts::TAU;
            } else if turn < -std::f32::consts::PI {
                turn += std::f32::consts::TAU;
            }
            yaw[n] += turn.clamp(-0.05, 0.05);
            let seat = game.seats.get_mut(&id).unwrap();
            seat.last = Input {
                forward: 127,
                yaw: (yaw[n] * 10430.378) as i32 as i16,
                slot: ARENA_MOVEMENT,
                seq: t + 1,
                ..Default::default()
            };
        }
        started = true;
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        let watched = game.rider(*riders.last().unwrap()).unwrap();
        if t >= 5 * HZ && watched.kit.foot_ticks == 0 && watched.hp > 0 {
            let speed = watched.vel.with_y(0.).length();
            total += speed;
            samples += 1;
            fast += u32::from(speed >= 30.);
            stall = if speed < 2. { stall + 1 } else { 0 };
            longest = longest.max(stall);
        }
    }
    (
        total / samples as f32,
        fast as f32 / samples as f32,
        longest,
    )
}

#[test]
fn the_speed_arenas_ride_fast_and_never_stall() {
    for map in [
        ArenaId::Clover,
        ArenaId::Serpent,
        ArenaId::Quarry,
        ArenaId::Polder,
        ArenaId::Cinder,
        ArenaId::CoopOval,
        ArenaId::Glacier,
        ArenaId::Flyover,
        ArenaId::Mesa,
    ] {
        let (alone, alone_fast, alone_stall) = ride(map, 120, false);
        let (drafting, drafting_fast, drafting_stall) = ride(map, 120, true);
        println!(
            "{map:?} alone {alone:.1} m/s, {:.0}% at 30+; drafting {drafting:.1} m/s, {:.0}% at 30+",
            alone_fast * 100.,
            drafting_fast * 100.
        );
        // Faster than a flat gallop, by the bankings alone. Every lap of the
        // crater has a climb in it, and its ledges are no place to hold a wake:
        // there the road down has to make up for the road up.
        // The Flyover and Red Mesa are arenas of levels and air: their
        // pace is in the corkscrews and the thermals, not round a lap.
        let (lone, wake) = match map {
            ArenaId::Cinder => (23., 20.),
            ArenaId::Flyover | ArenaId::Mesa => (20., 15.),
            _ => (25., 25.),
        };
        assert!(
            alone >= lone && drafting >= wake,
            "{map:?} {alone} {drafting}"
        );
        // The quarry and the polder have long flats between their bankings.
        // From v73 a hull whose top edge meets a walkable neighbour has a
        // top bevel, so a crest between two pieces no longer throws a rider
        // higher than its shape: the Flyover's lone tour holds 30 m/s for
        // 15% of the ride, not 20%.
        let share = match map {
            ArenaId::Quarry | ArenaId::Polder => 0.1,
            ArenaId::Flyover => 0.13,
            ArenaId::Mesa => 0.,
            _ => 0.15,
        };
        assert!(alone_fast >= share, "{map:?} {alone_fast}");
        assert!(
            alone_stall < HZ && drafting_stall < HZ,
            "{map:?} {alone_stall} {drafting_stall}"
        );
    }
}

/// Eight Pro bots play two minutes: their mean ground speed, the share of
/// their riding at 30 m/s or more, the longest any stood still, the frags,
/// and the blows moving obstacles dealt.
/// Eight Pro bots on `map`, over four matches of two minutes: mean ground
/// speed, the share of riding time at 30 m/s or more, the longest stand in
/// ticks, frags and blows from obstacles.
fn bot_match(map: ArenaId) -> (f32, f32, u32, u32, u32) {
    let mut sum = (0., 0., 0, 0, 0);
    for seed in SEEDS {
        let (mean, fast, worst, kills, blows) = one_bot_match(map, seed);
        sum = (
            sum.0 + mean / SEEDS.len() as f32,
            sum.1 + fast / SEEDS.len() as f32,
            sum.2.max(worst),
            sum.3 + kills,
            sum.4 + blows,
        );
    }
    sum
}
const SEEDS: [u64; 4] = [23, 41, 77, 105];

fn one_bot_match(map: ArenaId, seed: u64) -> (f32, f32, u32, u32, u32) {
    let rules = Rules {
        map,
        bots: 8,
        seats: 8,
        difficulty: 2,
        twists: Twists::STANDARD,
        ..Rules::default()
    };
    let mut game = Game::new(rules, seed);
    let (mut total, mut samples, mut stuck) = (0., 0u32, std::collections::BTreeMap::new());
    let (mut worst, mut fast) = (0u32, 0u32);
    for t in 0..120 * HZ {
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        if t < 10 * HZ {
            continue;
        }
        for (&id, seat) in &game.seats {
            let r = seat.r;
            let still: &mut u32 = stuck.entry(id).or_default();
            if r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0 {
                let speed = r.vel.with_y(0.).length();
                total += speed;
                samples += 1;
                fast += u32::from(speed >= 30.);
                // A bot crawling up a long slope is slow, not standing.
                let climbing = r.vel.y > 0.25;
                *still = if speed < 2. && !climbing {
                    *still + 1
                } else {
                    0
                };
                worst = worst.max(*still);
            } else {
                *still = 0;
            }
            assert!(
                r.pos.x.abs() < 140. && r.pos.z.abs() < 140. && r.pos.y > -0.5,
                "{id} left the arena at {:?}",
                r.pos
            );
        }
    }
    (
        total / samples as f32,
        fast as f32 / samples as f32,
        worst,
        game.kills.iter().sum(),
        game.mover_hits,
    )
}

#[test]
fn bots_play_the_speed_arenas_more_briskly_than_the_coop() {
    let (xl_mean, xl_fast, xl_worst, xl_kills, _) = bot_match(ArenaId::CoopXl);
    println!(
        "bots: CoopXl {xl_mean:.1} m/s, {:.1}% at 30+, longest stand {xl_worst} ticks, {xl_kills} frags",
        xl_fast * 100.
    );
    for map in [
        ArenaId::Clover,
        ArenaId::Serpent,
        ArenaId::Quarry,
        ArenaId::Polder,
        ArenaId::Cinder,
        ArenaId::CoopOval,
        ArenaId::Glacier,
        ArenaId::Flyover,
        ArenaId::Mesa,
    ] {
        let (mean, fast, worst, kills, blows) = bot_match(map);
        // Eight bots, measured for 110 seconds of each match.
        let blows = blows as f32 / (SEEDS.len() as f32 * 8. * 110. / 60.);
        println!(
            "bots: {map:?} {mean:.1} m/s, {:.1}% at 30+, longest stand {worst} ticks, {kills} frags, {blows:.2} obstacle blows a bot-minute",
            fast * 100.
        );
        // An obstacle catches a bot now and then, not all the time.
        assert!(blows < 1., "{map:?} {blows}");
        assert!(mean > xl_mean, "{map:?} {mean} {xl_mean}");
        assert!(worst < 6 * HZ, "{map:?} {worst}");
        assert!(kills > 0);
    }
}

/// Steer round the high band of a banking, as a player holding forward would.
fn along_the_banking(centre: Vec3, pos: Vec3, seq: u32) -> Input {
    let out = (pos - centre).with_y(0.);
    let ahead = libm::atan2f(out.z, out.x) + 0.35;
    let goal = centre + Vec3::new(libm::cosf(ahead), 0., libm::sinf(ahead)) * BANK_LINE;
    let to = goal - pos;
    Input {
        yaw: (libm::atan2f(to.x, to.z) * 10430.378) as i32 as i16,
        forward: 127,
        slot: ARENA_MOVEMENT,
        seq,
        ..Default::default()
    }
}
const BANK_LINE: f32 = 41.;

#[test]
fn the_high_line_builds_speed_and_a_dive_off_it_keeps_it() {
    let map = ArenaId::Clover;
    let centre = map.spec().unwrap().rounds[0].centre;
    let mut rider = Rider::spawn(1, 0);
    rider.pos = centre + Vec3::new(BANK_LINE, 5., 0.);
    rider.vel = Vec3::Z * 20.;
    let (mut best, mut low) = (0f32, f32::MAX);
    for t in 0..2 * HZ {
        let input = along_the_banking(centre, rider.pos, t + 1);
        crate::movement::move_breakaway_on(map, &mut rider, input, false);
        best = best.max(rider.vel.with_y(0.).length());
        if t > HZ {
            low = low.min(rider.pos.y);
        }
    }
    println!("high line: {best:.1} m/s after two seconds, never below {low:.1} m up");
    // Well past a flat gallop, and speed holds the rider up on the banking.
    assert!(best >= 30. && low > 2., "{best} {low}");
    // Peel off down the banking and out across the flat.
    let inward = -(rider.pos - centre).with_y(0.).normalize();
    let down = (rider.vel.with_y(0.).normalize() * 0.8 + inward * 0.6).normalize();
    let mut dive = 0f32;
    for t in 0..2 * HZ {
        let input = Input {
            yaw: (libm::atan2f(down.x, down.z) * 10430.378) as i32 as i16,
            forward: 127,
            slot: ARENA_MOVEMENT,
            seq: 200 + t,
            ..Default::default()
        };
        crate::movement::move_breakaway_on(map, &mut rider, input, false);
        if rider.pos.y < 0.2 && dive == 0. {
            dive = rider.vel.with_y(0.).length();
        }
    }
    println!("off the banking and onto the flat at {dive:.1} m/s");
    assert!(dive >= 30., "{dive} {best}");
}

/// A guest's own prediction rides a banking exactly as the host plays it.
#[test]
fn a_predicted_guest_sees_no_correction_riding_a_banking() {
    let map = ArenaId::Clover;
    let rules = Rules {
        map,
        twists: Twists::STANDARD,
        bots: 0,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 5).past_opening();
    let seat = game.start_seat(1, false);
    game.seats.insert(1, seat);
    let centre = map.spec().unwrap().rounds[0].centre;
    {
        let r = &mut game.seats.get_mut(&1).unwrap().r;
        r.pos = centre + Vec3::new(BANK_LINE, 5.6, 0.);
        r.vel = Vec3::Z * 22.;
    }
    // Let the rider settle onto the banking before the guest takes over.
    let mut seq = 0;
    let mut play = |game: &mut Game| {
        seq += 1;
        let input = along_the_banking(centre, game.rider(1).unwrap().pos, seq);
        game.seats.get_mut(&1).unwrap().last = input;
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        input
    };
    for _ in 0..40 {
        play(&mut game);
    }
    let current = game.snapshot(1).unwrap();
    let mut predictor = predicted_blast::RiderPredictor::default();
    predictor.observe_rivals(&current, None);
    let mut guest = current.own;
    let (mut worst, mut top) = (0f32, 0f32);
    for n in 1..=4 * HZ {
        let input = play(&mut game);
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
        top = top.max(host.vel.with_y(0.).length());
    }
    println!("banking prediction: worst error {worst:.4} m at up to {top:.1} m/s");
    assert!(top > 30., "{top}");
    assert!(worst < 0.01, "{worst}");
}

/// The squares only narrow the search: every sweep finds the same hull, at
/// the same instant, as looking at all of them in order.
#[test]
fn a_sweep_through_the_squares_finds_what_a_full_search_finds() {
    let mut seed = 0x2545_f491u32;
    let mut roll = move || {
        seed ^= seed << 13;
        seed ^= seed >> 17;
        seed ^= seed << 5;
        seed as f32 / u32::MAX as f32
    };
    for map in [
        ArenaId::Clover,
        ArenaId::Serpent,
        ArenaId::Quarry,
        ArenaId::Polder,
        ArenaId::Cinder,
    ] {
        let (hx, hz) = (map.half_width() + 6., map.half_length() + 6.);
        let mut hits = 0;
        for i in 0..40_000 {
            let origin = Vec3::new(
                (roll() * 2. - 1.) * hx,
                roll() * 12. - 0.5,
                (roll() * 2. - 1.) * hz,
            );
            let reach = if i % 4 == 0 { 120. } else { 4. };
            let delta = Vec3::new(roll() - 0.5, (roll() - 0.6) * 0.6, roll() - 0.5) * reach;
            let (radius, height) = if i % 3 == 0 {
                (0., 0.)
            } else {
                (crate::RADIUS, crate::HEIGHT)
            };
            let found = map.first_hull(origin, delta, radius, height);
            // The full search, written out the plain way.
            let end = origin + delta;
            let margin = Vec3::splat(radius + 0.002);
            let low = origin.min(end) - margin;
            let high = origin.max(end) + margin + Vec3::Y * height;
            let touching: Vec<&str> = map
                .hulls()
                .iter()
                .filter(|h| !(low.cmpgt(h.max).any() || high.cmplt(h.min).any()))
                .map(|h| h.name)
                .collect();
            if let Some((t, _, hull)) = found {
                hits += 1;
                assert!(
                    touching.contains(&hull.name),
                    "{map:?} {origin:?} {delta:?}"
                );
                // No hull earlier in the list is reached sooner. (Two that
                // touch where the sweep starts are both met at once.)
                for other in map.hulls() {
                    if std::ptr::eq(other, hull) {
                        break;
                    }
                    let alone = sweep_one(other, origin, delta, radius, height);
                    assert!(alone.is_none_or(|a| a >= t), "{map:?} {}", other.name);
                }
            } else {
                for other in map.hulls() {
                    assert!(
                        sweep_one(other, origin, delta, radius, height).is_none(),
                        "{map:?} missed {} from {origin:?} by {delta:?}",
                        other.name
                    );
                }
            }
        }
        assert!(hits > 5_000, "{map:?} {hits}");
    }
}

/// When a sweep enters one hull, by the same clipping as the arena's own.
fn sweep_one(
    hull: &crate::arena::Hull,
    origin: Vec3,
    delta: Vec3,
    radius: f32,
    height: f32,
) -> Option<f32> {
    let end = origin + delta;
    let margin = Vec3::splat(radius + 0.002);
    let low = origin.min(end) - margin;
    let high = origin.max(end) + margin + Vec3::Y * height;
    if low.cmpgt(hull.max).any() || high.cmplt(hull.min).any() {
        return None;
    }
    let (mut enter, mut leave) = (-1.0f32, 1.0f32);
    for &[x, y, z, d] in hull.planes {
        let n = Vec3::new(x, y, z);
        let support = radius - y * if y >= 0. { radius } else { height - radius };
        let dist = n.dot(origin) - d - support;
        let dot = n.dot(delta);
        if dot.abs() < 0.000001 {
            if dist > 0.00001 {
                return None;
            }
        } else {
            let t = if dist.abs() < 0.00002 {
                0.
            } else {
                -dist / dot
            };
            if dot < 0. && t > enter {
                enter = t;
            }
            if dot > 0. {
                leave = leave.min(t);
            }
            if enter > leave {
                return None;
            }
        }
    }
    (enter >= -0.0001 && enter <= leave && enter <= 1.).then_some(enter.max(0.))
}

/// Measurements, not a gate: simulation ticks per second with eight bots on
/// each big arena, and where a bot stands still longest.
#[test]
#[ignore = "a measurement; run with --ignored --nocapture"]
fn measure_the_speed_arenas() {
    for map in [
        ArenaId::CoopXl,
        ArenaId::Clover,
        ArenaId::Serpent,
        ArenaId::Quarry,
        ArenaId::Polder,
        ArenaId::Cinder,
    ] {
        let mut rate = f64::MAX;
        let mut blows = 0;
        for seed in [23, 24, 25, 26] {
            let rules = Rules {
                map,
                bots: 8,
                seats: 8,
                difficulty: 2,
                twists: Twists::STANDARD,
                ..Rules::default()
            };
            let mut game = Game::new(rules, seed);
            let mut still = std::collections::BTreeMap::new();
            let started = std::time::Instant::now();
            for _ in 0..120 * HZ {
                let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
                game.tick(time).unwrap();
                for (&id, seat) in &game.seats {
                    let r = seat.r;
                    let count: &mut u32 = still.entry(id).or_default();
                    let riding = r.hp > 0 && r.dead == 0 && r.kit.foot_ticks == 0;
                    if riding && r.vel.with_y(0.).length() < 2. {
                        *count += 1;
                        continue;
                    }
                    if *count > 90 {
                        let near = game
                            .seats
                            .iter()
                            .filter(|(other, s)| **other != id && s.r.hp > 0)
                            .map(|(_, s)| s.r.pos.distance(r.pos))
                            .fold(f32::MAX, f32::min);
                        println!(
                            "{map:?} seed {seed}: {id} stood {count} ticks, ended at {:?} tick {}, nearest rival {near:.0} m",
                            r.pos, game.tick_no
                        );
                    }
                    *count = 0;
                }
            }
            let took = started.elapsed().as_secs_f64();
            rate = rate.min(f64::from(120 * HZ) / took);
            blows += game.mover_hits;
        }
        // Four matches of eight bots, two minutes each.
        println!(
            "{map:?}: {} hulls, {rate:.0} ticks a second at worst, {:.2} obstacle blows a bot-minute",
            map.hulls().len(),
            blows as f32 / 64.
        );
    }
}

/// A Pro bot alone on a banking's high line builds past a gallop on it and
/// keeps the speed when it peels off for its goal. In a full match bots ride
/// a line far less, because their fights are close (measured 15 December).
#[test]
fn a_pro_bot_alone_builds_speed_on_the_high_line() {
    let map = ArenaId::Clover;
    let rules = Rules {
        map,
        bots: 1,
        seats: 1,
        difficulty: 2,
        twists: Twists::STANDARD,
        ..Rules::default()
    };
    let mut game = Game::new(rules, 17).past_opening();
    let centre = map.spec().unwrap().rounds[0].centre;
    let id = *game.seats.keys().next().unwrap();
    {
        let r = &mut game.seats.get_mut(&id).unwrap().r;
        r.pos = centre + Vec3::new(BANK_LINE, 5.6, 0.);
        r.vel = Vec3::Z * 22.;
    }
    let (mut best, mut off) = (0f32, None);
    for _ in 0..6 * HZ {
        let time = Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        let r = game.rider(id).unwrap();
        assert_eq!(r.kit.foot_ticks, 0, "thrown");
        best = best.max(r.speed());
        if off.is_none() && r.pos.y < 0.2 && r.grounded {
            off = Some(r.speed());
        }
    }
    println!("bot on the high line: {best:.1} m/s, off it at {off:?}");
    assert!(best >= 30., "{best}");
    assert!(off.is_some_and(|s| s >= 28.), "{off:?}");
}
