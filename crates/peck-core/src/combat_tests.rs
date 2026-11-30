use super::*;
fn step(g: &mut Game) {
    let time = Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
    g.tick(time).unwrap();
}
fn duel() -> Game {
    let mut game = Game::new(Rules::default(), 19);
    for id in [1, 2] {
        game.seats
            .insert(id, Seat::new(game.grid_start(id, 0), false));
    }
    game.seats.get_mut(&1).unwrap().r.vel = Vec3::ZERO;
    game
}
#[test]
fn a_joining_rider_keeps_the_spawn_heading_until_input_arrives() {
    let mut game = duel();
    for _ in 0..4 {
        step(&mut game);
    }
    for id in [1, 2] {
        let rider = game.rider(id).unwrap();
        assert_eq!(rider.yaw, Rider::spawn(id, 0).yaw);
    }
}

#[test]
fn moving_target_rewind_matches_the_zero_delay_shot() {
    let mut recovered = 0;
    let mut baseline = 0;
    for trial in 0..100 {
        let mut g = duel();
        let target = &mut g.seats.get_mut(&2).unwrap().r;
        target.pos = Vec3::new(-9. + trial as f32 * 0.10, 4., -25.);
        target.vel = Vec3::X * 20.;
        for _ in 0..8 {
            step(&mut g);
        }
        let observed = g.tick_no;
        let aim = g.rider(2).unwrap().pos + Vec3::Y * 1.05 - g.rider(1).unwrap().eye();
        let i = Input {
            seq: 1,
            view: observed,
            yaw: (libm::atan2f(aim.x, aim.z) * 10430.378) as i16,
            pitch: (libm::atan2f(aim.y, libm::hypotf(aim.x, aim.z)) * 20860.75) as i16,
            buttons: FIRE,
            ..Default::default()
        };
        let mut fast = g.clone();
        for (game, delay, count) in [(&mut fast, 0, &mut baseline), (&mut g, 6, &mut recovered)] {
            for _ in 0..delay {
                step(game);
            }
            let s = game.seats.get_mut(&1).unwrap();
            s.last = i;
            s.seen = observed;
            step(game);
            *count += u32::from(game.rider(2).unwrap().hp == 75);
        }
    }
    println!(
        "Crossing target at 20 m/s: {baseline}/100 zero-delay hits, {recovered}/100 with six ticks of delay"
    );
    assert_eq!(baseline, 100);
    assert!(recovered >= 95);
}
#[test]
fn laser_timing_cooling_and_overheat_are_tick_based() {
    let mut g = duel();
    g.seats.get_mut(&1).unwrap().last.buttons = FIRE;
    for _ in 0..97 {
        step(&mut g);
    }
    let r = g.rider(1).unwrap();
    assert_eq!((r.shot, r.overheat, r.heat), (97, 90, 100.));
    g.seats.get_mut(&1).unwrap().last.buttons = 0;
    for _ in 0..90 {
        step(&mut g);
    }
    assert_eq!(g.rider(1).unwrap().heat, 0.);
    g.seats.get_mut(&1).unwrap().last.buttons = FIRE;
    step(&mut g);
    g.seats.get_mut(&1).unwrap().last.buttons = 0;
    for _ in 0..29 {
        step(&mut g);
    }
    assert_eq!(g.rider(1).unwrap().heat, 20.);
    for _ in 0..24 {
        step(&mut g);
    }
    assert!((g.rider(1).unwrap().heat - 10.).abs() < 0.01);
}
#[test]
fn a_waiting_dedicated_room_gets_a_full_match_clock() {
    let mut g = Game::new(Rules::default(), 3);
    g.tick_no = MATCH_TICKS + 10;
    g.seats.insert(1, Seat::new(g.grid_start(1, 0), false));
    step(&mut g);
    assert!(g.outcome().is_none());
    g.seats.insert(2, Seat::new(g.grid_start(2, 0), false));
    step(&mut g);
    assert_eq!(g.started, Some(g.tick_no));
    assert!(g.outcome().is_none());
}

#[test]
fn a_delayed_burst_does_not_leave_a_permanent_input_backlog() {
    let mut game = duel();
    for seq in 1..=30 {
        game.seats.get_mut(&1).unwrap().pending.insert(
            seq,
            Input {
                seq,
                forward: 127,
                ..Input::default()
            },
        );
    }
    let start = game.rider(1).unwrap().pos;
    step(&mut game);
    let r = game.rider(1).unwrap();
    assert_eq!(r.ack, 25);
    assert!(r.pos.distance(start) < 0.5);
    for _ in 0..5 {
        step(&mut game);
    }
    assert_eq!(game.rider(1).unwrap().ack, 30);
}

fn put(game: &mut Game, id: u64, pos: Vec3) {
    let seat = game.seats.get_mut(&id).unwrap();
    seat.r.pos = pos;
    seat.r.vel = Vec3::ZERO;
    seat.last = Input::default();
}
#[test]
fn egg_pickup_can_attack_and_launch_its_rider() {
    let mut game = duel();
    let pad = PADS[0].1;
    put(&mut game, 1, pad);
    put(&mut game, 2, pad + Vec3::Z * 6.);
    step(&mut game);
    assert_eq!(game.rider(1).unwrap().kit.handheld(), Weapon::Egg);
    assert_eq!(game.snapshot(1).unwrap().arena.timers[0], 1200);
    game.seats.get_mut(&1).unwrap().last.buttons = FIRE;
    step(&mut game);
    game.seats.get_mut(&1).unwrap().last.buttons = 0;
    for _ in 0..47 {
        step(&mut game);
    }
    assert_eq!(game.rider(2).unwrap().hp, 20);
    let seat = game.seats.get_mut(&1).unwrap();
    seat.last.pitch = -32767;
    seat.last.buttons = FIRE;
    for _ in 0..8 {
        step(&mut game);
    }
    let r = game.rider(1).unwrap();
    assert_eq!(r.hp, 80);
    assert!(r.vel.y > 10.);
    assert_eq!(r.kit.slots[0].ammo, 4);
}
#[test]
fn egg_jump_predicts_the_authoritative_impulse_across_an_acknowledgement() {
    let mut game = duel();
    put(&mut game, 1, PADS[0].1);
    step(&mut game);
    let mut rider = game.rider(1).unwrap();
    let mut motion = RiderPredictor::default();
    let arena = game.snapshot(1).unwrap().arena;
    for seq in 1..=10 {
        let input = Input {
            seq,
            pitch: -32767,
            buttons: if seq == 1 { FIRE } else { 0 },
            ..Default::default()
        };
        let tick = game.tick_no + 1;
        motion.step(&mut rider, input, false, tick, &arena);
        game.seats.get_mut(&1).unwrap().last = input;
        step(&mut game);
        let authoritative = game.rider(1).unwrap();
        assert!(
            rider.pos.distance(authoritative.pos) < 1e-4,
            "position at {seq}"
        );
        assert!(
            rider.vel.distance(authoritative.vel) < 1e-4,
            "velocity at {seq}"
        );
        if seq == 2 {
            motion.reconcile(seq, true);
            rider = authoritative;
        }
    }
    assert!(rider.vel.y > 8.);
    assert_eq!(rider.hp, 100);
    assert_eq!(game.rider(1).unwrap().hp, 80);
    assert_eq!(rider.kit.slots[0].ammo, 5);
}
#[test]
fn a_fast_peck_bucks_a_survivor_and_a_different_jockey_can_steal_the_bird() {
    let mut g = duel();
    put(&mut g, 1, Vec3::new(0., 0.004, -30.));
    put(&mut g, 2, Vec3::new(0., 0.004, -28.));
    let s = g.seats.get_mut(&1).unwrap();
    let personal = Appearance {
        rider: 9,
        breed: 1,
        ..Default::default()
    };
    let donor = Appearance {
        rider: 8,
        breed: 2,
        headwear: 2,
        coat_rgb: Some([9, 31, 214]),
        ..Default::default()
    };
    s.last.livery = personal.pack();
    s.r.vel = Vec3::Z * 20.;
    s.last.buttons = JUMP | MELEE;
    g.seats.get_mut(&2).unwrap().last.livery = donor.pack();
    step(&mut g);
    assert!(g.rider(2).unwrap().kit.foot_ticks > 0);
    let struck = g.rider(2).unwrap();
    assert!(struck.hp <= 40);
    assert_eq!(struck.hit_by, Weapon::Peck);
    assert_eq!(struck.attacker_rider, Some(personal.rider as u8));
    assert!(struck.hurt_bearing.unsigned_abs() > 32000);
    let bird = g
        .field
        .objects
        .iter()
        .find(|o| o.kind == ObjectKind::Bird)
        .unwrap()
        .pos;
    put(&mut g, 1, bird);
    let s = g.seats.get_mut(&1).unwrap();
    s.r.kit.foot_ticks = 1;
    s.last.livery = personal.pack();
    s.last.buttons = USE;
    for _ in 0..30 {
        step(&mut g);
    }
    assert_eq!(g.rider(1).unwrap().kit.foot_ticks, 0);
    let stolen = Appearance {
        rider: personal.rider,
        ..donor
    }
    .pack();
    assert_eq!(g.rider(1).unwrap().livery, stolen);
    for _ in 0..6 {
        step(&mut g);
        assert_eq!(g.snapshot(1).unwrap().own.livery, stolen);
    }
    let mut predicted = g.rider(1).unwrap();
    RiderPredictor::default().step(
        &mut predicted,
        Input {
            livery: personal.pack(),
            ..Default::default()
        },
        false,
        g.tick_no + 1,
        &g.snapshot(1).unwrap().arena,
    );
    assert_eq!(predicted.livery, stolen);
    let outfit = Appearance {
        breed: 2,
        coat_rgb: Some([22, 30, 190]),
        ..Default::default()
    }
    .pack();
    g.seats.get_mut(&2).unwrap().last.livery = outfit;
    let mut saw_replacement = false;
    for _ in 0..510 {
        step(&mut g);
        if let Some(bird) = g
            .field
            .objects
            .iter()
            .find(|b| b.owner == 2 && b.kind == ObjectKind::ReturningBird)
        {
            saw_replacement = true;
            assert_eq!(bird.livery, outfit);
        }
        if g.rider(2).unwrap().kit.foot_ticks == 0 {
            break;
        }
    }
    assert!(saw_replacement);
    let remounted = g.rider(2).unwrap();
    assert_eq!(remounted.kit.foot_ticks, 0);
    assert!((remounted.speed() - 12.).abs() < 0.1);
}
#[test]
fn seed_zap_healing_and_slot_swaps_obey_their_limits() {
    let mut g = duel();
    let p = PADS[2].1;
    put(&mut g, 1, p);
    put(&mut g, 2, p + Vec3::Z * 1.15);
    step(&mut g);
    assert_eq!(g.rider(1).unwrap().kit.handheld(), Weapon::Seed);
    g.seats.get_mut(&1).unwrap().last.buttons = FIRE;
    for _ in 0..3 {
        step(&mut g);
    }
    assert_eq!(g.rider(2).unwrap().hp, 10);
    put(&mut g, 1, PADS[4].1);
    step(&mut g);
    assert_eq!(g.rider(1).unwrap().kit.handheld(), Weapon::Zap);
    put(&mut g, 1, PADS[0].1);
    step(&mut g);
    assert_eq!(g.field.pads[0], 0);
    g.seats.get_mut(&1).unwrap().last.buttons = USE;
    step(&mut g);
    assert_eq!(g.rider(1).unwrap().kit.handheld(), Weapon::Egg);
    assert!(
        g.field
            .objects
            .iter()
            .any(|o| o.kind == ObjectKind::ZapDrop)
    );
    put(&mut g, 2, PADS[5].1);
    step(&mut g);
    assert_eq!(g.rider(2).unwrap().hp, 35);
    assert_eq!(g.snapshot(1).unwrap().arena.timers[5], 900);
    let mut r = Rider::spawn(1, 0);
    r.kit.collect(
        Slot {
            weapon: Weapon::Zap,
            ammo: 3,
        },
        false,
    );
    r.vel = Vec3::Z * 20.;
    let input = Input {
        buttons: FIRE,
        ..Default::default()
    };
    for n in 1..36 {
        assert!(super::weapons::trigger(1, &mut r, input, 0, n, 0).is_none());
    }
    let shot = super::weapons::trigger(1, &mut r, input, 0, 36, 0).unwrap();
    assert_eq!(shot.damage, 100);
    assert_eq!(r.recharge, 90);
}

#[test]
fn hit_confirmation_only_follows_damage_and_equipped_gear_replicates_before_firing() {
    let mut game = duel();
    put(&mut game, 1, Vec3::new(-3., 0.005, -34.));
    put(&mut game, 2, Vec3::new(-3., 0.005, -27.));
    step(&mut game);
    let attacker = game.seats.get_mut(&1).unwrap();
    attacker.last.yaw = i16::MIN;
    attacker.last.buttons = FIRE;
    step(&mut game);
    assert_eq!(game.rider(1).unwrap().confirmed_hit, 0);
    let attacker = game.seats.get_mut(&1).unwrap();
    attacker.last.yaw = 0;
    attacker.r.recharge = 0;
    step(&mut game);
    assert_eq!(game.rider(1).unwrap().confirmed_hit, game.tick_no);
    assert_eq!(game.rider(2).unwrap().hurt_tick, game.tick_no);
    let target = game.seats.get_mut(&2).unwrap();
    target.r.kit.collect(
        Slot {
            weapon: Weapon::Seed,
            ammo: 8,
        },
        false,
    );
    let view = game.snapshot(1).unwrap();
    assert_eq!(view.others[0].hurt_age, 0);
    assert_eq!(view.others[0].held, Weapon::Seed);
    assert_eq!(view.others[0].last_shot, 0);
}

#[test]
fn respawn_protects_the_grid_heading_until_the_new_life_is_visible() {
    let mut g = duel();
    let seat = g.seats.get_mut(&1).unwrap();
    seat.r.hp = 0;
    seat.r.dead = 1;
    seat.last.yaw = 12345;
    seat.last.pitch = 19000;
    seat.last.buttons = FIRE;
    step(&mut g);
    let fresh = g.rider(1).unwrap();
    assert_eq!(fresh.spawn_tick, g.tick_no);
    step(&mut g);
    let held = g.rider(1).unwrap();
    assert_eq!((held.yaw, held.pitch, held.shot), (fresh.spawn_yaw, 0, 0));
    g.seats.get_mut(&1).unwrap().last.view = g.tick_no;
    step(&mut g);
    let ready = g.rider(1).unwrap();
    assert_eq!((ready.yaw, ready.pitch), (12345, 19000));
    assert_eq!(ready.shot, g.tick_no);
}

#[test]
fn every_grid_start_has_room_for_a_rolling_rider() {
    for map in ArenaId::ALL {
        for id in 1..=16 {
            let r = Rider::spawn_for(map, id, 0);
            assert!((r.speed() - 8.).abs() < 0.001);
            let dir = Input {
                yaw: r.yaw,
                ..Default::default()
            }
            .direction();
            assert!(r.vel.normalize().dot(dir) > 0.9999);
            assert!(
                map.trace(r.pos + Vec3::Y * 0.015, dir * 11.95, RADIUS, HEIGHT)
                    .is_none(),
                "{map:?} seat {id}"
            );
        }
    }
}

#[test]
fn respawns_avoid_exposed_entries_and_reserve_space_for_the_same_tick() {
    let mut game = duel();
    // IDs one full grid apart have the same nominal return position.
    game.seats
        .insert(17, Seat::new(game.grid_start(17, 0), false));
    for id in [1, 17] {
        let seat = game.seats.get_mut(&id).unwrap();
        seat.r.hp = 0;
        seat.r.dead = 1;
    }
    let preferred = game.grid_start(1, 1);
    let pursuer = &mut game.seats.get_mut(&2).unwrap().r;
    pursuer.pos = preferred.pos + Vec3::X * 12.;
    pursuer.vel = Vec3::ZERO;
    let threat = *pursuer;
    assert!(!game.rules.map.occluded(threat.eye(), preferred.eye()));
    step(&mut game);
    let first = game.rider(1).unwrap();
    let second = game.rider(17).unwrap();
    for spawn in [first, second] {
        assert!(spawn.pos.distance(threat.pos) >= 8.);
        assert!(
            spawn.pos.distance(threat.pos) >= 32.
                || game.rules.map.occluded(threat.eye(), spawn.eye())
        );
    }
    assert!(first.pos.distance(second.pos) >= 8.);
}

#[test]
fn visible_shotgun_grain_follows_the_simulated_spread_within_the_packet_budget() {
    let mut game = duel();
    game.seats.get_mut(&1).unwrap().r.kit.collect(
        Slot {
            weapon: Weapon::Seed,
            ammo: 8,
        },
        false,
    );
    game.seats.get_mut(&1).unwrap().last.buttons = FIRE;
    step(&mut game);
    let frame = game.snapshot(1).unwrap();
    let grain: Vec<_> = frame
        .arena
        .objects
        .iter()
        .filter(|o| o.kind == ObjectKind::Seed)
        .collect();
    assert_eq!(grain.len(), 10);
    assert!(encode(&frame).len() <= 1023);
    let mut distinct = std::collections::BTreeSet::new();
    for pellet in grain {
        let physical = game
            .field
            .objects
            .iter()
            .find(|o| o.id == pellet.id)
            .unwrap();
        assert!(unpack(pellet.xyz).distance(physical.pos) < 0.014);
        assert!(Vec3::from_array(pellet.velocity.map(f32::from)).distance(physical.vel) < 0.88);
        distinct.insert(pellet.velocity);
    }
    assert!(distinct.len() >= 8);
}

#[test]
fn the_pit_abutment_blocks_a_mount_and_the_nearest_clear_saddle_wins() {
    let mut game = duel();
    let jockey = Vec3::new(-20.6, 0.02, -59.5);
    put(&mut game, 1, jockey);
    let seat = game.seats.get_mut(&1).unwrap();
    seat.r.kit.foot_ticks = 1;
    seat.last.buttons = USE;
    let behind = Vec3::new(-18.6, 0.02, -59.5);
    assert!(jockey.distance_squared(behind) < 5.);
    let bird = MovingObject {
        id: 0,
        kind: ObjectKind::Bird,
        livery: 1,
        owner: 2,
        pos: behind,
        vel: Vec3::ZERO,
        launch: Vec3::ZERO,
        expires: 0,
        ammo: 0,
        yaw: 0,
    };
    game.field.add(bird.clone());
    for _ in 0..40 {
        game.interact();
    }
    assert_eq!(game.rider(1).unwrap().kit.mounting, 0);
    for (distance, livery) in [(1.5, 1), (0.75, 2)] {
        game.field.add(MovingObject {
            pos: jockey - Vec3::X * distance,
            livery,
            ..bird.clone()
        });
    }
    for _ in 0..30 {
        game.interact();
    }
    assert_eq!(game.rider(1).unwrap().livery, 2);
    assert_eq!(
        game.field
            .objects
            .iter()
            .filter(|o| o.kind == ObjectKind::Bird)
            .count(),
        2
    );
}

#[test]
fn replacement_finds_a_grounded_run_up_and_keeps_race_speed_on_an_incline() {
    let map = ArenaId::Coop;
    let floor = |x, z| {
        let above = Vec3::new(x, 20., z);
        let (t, _) = map.trace(above, Vec3::NEG_Y * 24., RADIUS, HEIGHT).unwrap();
        above - Vec3::Y * (24. * t - 0.004)
    };
    for (name, pos, yaw) in [
        ("outer rail", floor(66.7, 48.), -16384i16),
        ("bridge ramp", floor(-12., 0.), -16384i16),
        ("lower pit", Vec3::new(-18., 0.004, -59.), 16384i16),
    ] {
        let mut game = duel();
        put(&mut game, 1, pos);
        let seat = game.seats.get_mut(&1).unwrap();
        seat.r.kit.foot_ticks = 479;
        seat.last.yaw = yaw;
        seat.r.yaw = yaw;
        let mut last = None;
        let mut samples = 0;
        for ticks in 1..=120 {
            step(&mut game);
            let r = game.rider(1).unwrap();
            if r.kit.foot_ticks == 0 {
                assert!((r.speed() - 12.).abs() < 0.01, "{name} speed {}", r.speed());
                println!(
                    "{name}: {samples} unobstructed ground samples, mounted after {ticks} ticks at {:.2} m/s",
                    r.speed()
                );
                break;
            }
            if let Some(b) = game
                .field
                .objects
                .iter()
                .find(|o| o.kind == ObjectKind::ReturningBird)
            {
                if let Some(old) = last {
                    let movement: Vec3 = b.pos - old;
                    assert!(
                        map.trace(old + Vec3::Y * 0.012, movement, RADIUS, HEIGHT)
                            .is_none(),
                        "{name} crossed solid"
                    );
                }
                assert!(
                    map.trace(b.pos, -Vec3::Y * 0.06, RADIUS, HEIGHT).is_some(),
                    "{name} left the ground"
                );
                assert!(b.pos.x.abs() < 67.6, "{name} behind rail");
                last = Some(b.pos);
                samples += 1;
            }
        }
        assert!(
            samples >= 10 && game.rider(1).unwrap().kit.foot_ticks == 0,
            "{name} failed to collect after {samples} samples"
        );
    }
}

#[test]
fn an_approaching_bird_runs_around_the_pit_abutment() {
    let map = ArenaId::Coop;
    let mut bird = Vec3::new(-17.3, 0.004, -59.5);
    let jockey = Vec3::new(-21.4, 0.004, -59.5);
    assert!(map.occluded(bird + Vec3::Y, jockey + Vec3::Y));
    for tick in 1..=120 {
        let next = remount::chase(map, bird, jockey).expect("path around the pillar");
        assert!(
            map.trace(bird + Vec3::Y * 0.012, next - bird, RADIUS, HEIGHT)
                .is_none()
        );
        bird = next;
        if bird.distance(jockey) < 1.4 && !map.occluded(bird + Vec3::Y, jockey + Vec3::Y) {
            println!("Passed the pit abutment in {tick} ticks");
            return;
        }
    }
    panic!("bird remained at {bird:?}");
}
