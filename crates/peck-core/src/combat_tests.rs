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
fn a_pickup_marker_is_hidden_only_by_an_actor_between_it_and_the_camera() {
    let mut game = duel();
    put(&mut game, 1, Vec3::ZERO);
    put(&mut game, 2, Vec3::Z * 3.);
    let camera = Vec3::Y;
    let pad = camera + Vec3::Z * 12.;
    let snapshot = game.snapshot(1).unwrap();
    assert!(snapshot.actor_blocks_view(camera, pad));
    assert!(!snapshot.actor_blocks_view(camera, camera + Vec3::Z));
    assert!(!snapshot.actor_blocks_view(camera + Vec3::X * 5., pad));
    game.seats.get_mut(&2).unwrap().r.hp = 0;
    assert!(!game.snapshot(1).unwrap().actor_blocks_view(camera, pad));
    game.field.add(weapons::object(
        ObjectKind::Bird,
        1,
        Vec3::Z * 4.,
        Vec3::ZERO,
        0,
    ));
    assert!(game.snapshot(1).unwrap().actor_blocks_view(camera, pad));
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
        let mut g = duel().past_opening();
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

#[test]
fn a_burst_keeps_a_tap_and_release_at_their_original_aim() {
    let mut game = duel();
    let seat = game.seats.get_mut(&1).unwrap();
    for seq in 1..=10 {
        seat.pending.insert(
            seq,
            Input {
                seq,
                buttons: if seq == 1 { FIRE | JUMP } else { 0 },
                yaw: if seq == 1 { 8000 } else { 12000 },
                ..Default::default()
            },
        );
    }
    step(&mut game);
    let rider = game.rider(1).unwrap();
    assert_eq!((rider.shot, rider.yaw, rider.ack), (game.tick_no, 8000, 1));
    assert!(rider.vel.y > 0.);
    step(&mut game);
    assert_eq!(game.rider(1).unwrap().prev, 0);
    for _ in 0..4 {
        step(&mut game);
    }
    assert_eq!(game.rider(1).unwrap().ack, 10);
}

fn put(game: &mut Game, id: u64, pos: Vec3) {
    let seat = game.seats.get_mut(&id).unwrap();
    seat.r.pos = pos;
    seat.r.vel = Vec3::ZERO;
    seat.last = Input::default();
}

#[test]
fn a_loose_ostrich_stops_a_jockey_and_can_be_mounted_from_contact() {
    let mut g = duel();
    let at = Vec3::new(0., 0.001, -32.);
    put(&mut g, 1, at - Vec3::Z * 3.);
    put(&mut g, 2, at + Vec3::X * 12.);
    let seat = g.seats.get_mut(&1).unwrap();
    seat.r.kit.foot_ticks = 60;
    seat.r.hp = 1;
    seat.last.forward = 127;
    g.field
        .add(weapons::object(ObjectKind::Bird, 1, at, Vec3::ZERO, 0));
    for _ in 0..90 {
        step(&mut g);
        let s = g.snapshot(1).unwrap();
        let bird = s
            .arena
            .objects
            .iter()
            .find(|b| b.id == s.arena.own_bird)
            .unwrap();
        assert!(unpack(bird.xyz).z - s.own.pos.z >= 1.33);
    }
    assert!((at.z - g.rider(1).unwrap().pos.z - 1.34).abs() < 0.01);
    g.seats.get_mut(&1).unwrap().last.buttons = JUMP;
    step(&mut g);
    let r = g.rider(1).unwrap();
    assert_eq!((r.kit.foot_ticks, r.hp), (0, 100));
}

#[test]
fn a_nearby_rivals_loose_mount_stays_visible_in_a_busy_snapshot() {
    let mut g = duel();
    let at = Vec3::new(0., 0.001, -32.);
    put(&mut g, 1, at);
    for _ in 0..24 {
        g.field.add(weapons::object(
            ObjectKind::Egg,
            2,
            at + Vec3::Z * 5.,
            Vec3::ZERO,
            0,
        ));
    }
    g.field.add(weapons::object(
        ObjectKind::Bird,
        2,
        at + Vec3::Z,
        Vec3::ZERO,
        0,
    ));
    let mut s = g.snapshot(1).unwrap();
    assert!(s.arena.objects.iter().any(|o| o.kind.is_bird()));
    assert!(encode(&s).len() <= 1023);
    s.separate_view_contacts();
    assert!((at.z + 1. - s.own.pos.z - 1.72).abs() < 0.01);
}

#[test]
fn a_returning_bird_passes_a_rival_without_carrying_them_to_the_new_spawn() {
    let mut g = duel();
    let start = Vec3::new(0., 0.001, -46.);
    let rival = start + Vec3::Z * 8.;
    let goal = start + Vec3::Z * 20.;
    put(&mut g, 1, goal);
    put(&mut g, 2, rival);
    g.seats.get_mut(&1).unwrap().r.kit.foot_ticks = 60;
    g.field.add(weapons::object(
        ObjectKind::ReturningBird,
        1,
        start,
        Vec3::ZERO,
        0,
    ));
    for _ in 0..100 {
        step(&mut g);
    }
    let bird = g.field.objects.iter().find(|b| b.kind.is_bird()).unwrap();
    let travel = (g.rider(2).unwrap().pos - rival).with_y(0.).length();
    println!("Rival displacement during the 20 m recall: {travel:.2} m");
    assert!(travel < 3., "stationary rival carried {travel:.2} m");
    assert!(g.rules.map.can_mount(&g.rider(1).unwrap(), bird.pos));
}

#[test]
fn a_rider_and_a_loose_bird_can_separate_along_perpendicular_walls() {
    let mut g = duel();
    let map = ArenaId::Thornwatch;
    let rider_start = Vec3::new(-27.138, 0.001, -28.519);
    let bird_start = Vec3::new(-26.531, 0.001, -27.138);
    put(&mut g, 1, rider_start);
    g.field.add(weapons::object(
        ObjectKind::Bird,
        2,
        bird_start,
        Vec3::ZERO,
        0,
    ));
    rider_contact::resolve(map, &mut g.seats, &mut g.field.objects);
    let rider = g.rider(1).unwrap();
    let bird = &g.field.objects[0];
    assert!((rider.pos - bird.pos).with_y(0.).length() > 1.71);
    assert!(rider.pos.z >= rider_start.z - 0.003);
    assert!(bird.pos.x <= bird_start.x + 0.003);
}

#[test]
fn two_loose_mounts_separate_and_each_accepts_its_own_jockey() {
    let mut g = duel();
    let origin = Vec3::new(0., 0.001, -32.);
    for (id, side) in [(1, -1.), (2, 1.)] {
        let x = Vec3::X * side;
        put(&mut g, id, origin + x * 2.5);
        g.seats.get_mut(&id).unwrap().r.kit.foot_ticks = 60;
        g.field.add(weapons::object(
            ObjectKind::Bird,
            id,
            origin + x * 0.5,
            -x,
            0,
        ));
    }
    step(&mut g);
    let mut poses = [Vec3::ZERO; 2];
    for (i, id) in [1, 2].into_iter().enumerate() {
        let s = g.snapshot(id).unwrap();
        let bird = s
            .arena
            .objects
            .iter()
            .find(|o| o.id == s.arena.own_bird)
            .unwrap();
        poses[i] = unpack(bird.xyz);
        g.seats.get_mut(&id).unwrap().last.buttons = JUMP;
    }
    assert!(poses[0].distance(poses[1]) > 1.70);
    step(&mut g);
    for (i, id) in [1, 2].into_iter().enumerate() {
        let r = g.rider(id).unwrap();
        assert_eq!(r.kit.foot_ticks, 0);
        assert!(r.pos.distance(poses[i]) < 0.02);
    }
}
#[test]
fn egg_pickup_can_attack_and_launch_its_rider() {
    // The v38 pad timer, ammo and splash; v39 has its own test below.
    let mut game = duel();
    game.schema = 38;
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
    assert_eq!(
        rider.kit.slots[0].ammo,
        Balance::current().ammo(Weapon::Egg) - 1
    );
}
#[test]
fn recording_v18_a_fast_peck_bucks_a_survivor_and_a_different_jockey_can_steal_the_bird() {
    let mut g = duel();
    g.schema = 18;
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
    // The v38 limits; v39 has its own test below.
    let mut g = duel();
    g.schema = 38;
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
    r.kit.collect_at(
        Slot {
            weapon: Weapon::Zap,
            ammo: 3,
        },
        false,
        Balance::at(38),
    );
    r.vel = Vec3::Z * 20.;
    let input = Input {
        buttons: FIRE,
        ..Default::default()
    };
    for n in 1..36 {
        assert!(
            super::weapons::trigger(1, &mut r, input, n, 0, None, 38, LaserTier::Classic).is_none()
        );
    }
    let shot =
        super::weapons::trigger(1, &mut r, input, 36, 0, None, 38, LaserTier::Classic).unwrap();
    assert_eq!(shot.damage, 100);
    assert_eq!(r.recharge, 90);
}

#[test]
fn the_drop_owner_sees_the_same_reclaim_delay_the_authority_applies() {
    let mut game = duel();
    let at = Vec3::new(-31., 0., 72.);
    put(&mut game, 1, at);
    put(&mut game, 2, at + Vec3::Z * 6.);
    let mut drop = weapons::object(ObjectKind::EggDrop, 1, at, Vec3::ZERO, 20 * HZ);
    drop.ammo = 2;
    game.field.add(drop);
    game.schema = 33;
    assert_eq!(game.snapshot(1).unwrap().arena.objects[0].yaw, 0);
    game.schema = VERSION;

    for (tick, delay) in [(0, HZ + 1), (HZ, 1), (HZ + 1, 0)] {
        game.tick_no = tick;
        let view = |rider| game.snapshot(rider).unwrap().arena.objects[0];
        assert_eq!(u32::from(view(1).reclaim_delay(VERSION)), delay);
        assert_eq!(view(2).reclaim_delay(VERSION), 0);
        game.interact(&[]);
        let slot = game.rider(1).unwrap().kit.slots[0];
        if delay > 0 {
            assert_eq!(slot.weapon, Weapon::Laser);
            assert_eq!(game.field.objects.len(), 1);
        } else {
            assert_eq!((slot.weapon, slot.ammo), (Weapon::Egg, 2));
            assert!(game.field.objects.is_empty());
        }
    }
}

#[test]
fn overlapping_drops_choose_the_closest_weapon_the_rider_can_collect() {
    let at = Vec3::new(-31., 0., 72.);
    for (legacy, expected) in [(false, Weapon::Zap), (true, Weapon::Laser)] {
        let mut game = duel();
        if legacy {
            game.schema = 33;
        }
        put(&mut game, 1, at);
        put(&mut game, 2, at + Vec3::Z * 6.);
        let kit = &mut game.seats.get_mut(&1).unwrap().r.kit;
        kit.slots[0] = Slot {
            weapon: Weapon::Egg,
            ammo: Balance::current().ammo(Weapon::Egg),
        };
        for (kind, owner, distance) in [
            (ObjectKind::EggDrop, 2, 0.15),
            (ObjectKind::ZapDrop, 1, 0.25),
            (ObjectKind::SeedDrop, 2, 1.20),
            (ObjectKind::ZapDrop, 2, 0.80),
        ] {
            let mut drop = weapons::object(
                kind,
                owner,
                at + Vec3::X * distance,
                Vec3::ZERO,
                game.tick_no + 20 * HZ,
            );
            drop.ammo = 2;
            game.field.add(drop);
        }
        game.interact(&[]);
        let slot = game.rider(1).unwrap().kit.slots[1];
        assert_eq!(
            slot.weapon, expected,
            "recording rules version {}",
            game.schema
        );
        let remaining: Vec<_> = game.field.objects.iter().map(|item| item.id).collect();
        assert_eq!(
            remaining,
            if legacy {
                vec![1, 2, 3, 4]
            } else {
                vec![1, 2, 3]
            }
        );
        if !legacy {
            assert_eq!(slot.ammo, 2);
        }
    }
}

#[test]
fn holding_use_on_approach_swaps_once_until_released() {
    for schema in [14, 62] {
        let mut game = duel();
        game.schema = schema;
        let rider = game.seats.get_mut(&1).unwrap();
        for weapon in [Weapon::Seed, Weapon::Zap] {
            rider.r.kit.collect(
                Slot {
                    weapon,
                    ammo: Balance::current().ammo(weapon),
                },
                false,
            );
        }
        let pad = PADS[0].1;
        rider.r.pos = pad + Vec3::Z * 4.;
        rider.last.buttons = USE;
        step(&mut game);
        game.seats.get_mut(&1).unwrap().r.pos = pad;
        step(&mut game);
        if schema == 14 {
            assert_eq!(game.rider(1).unwrap().kit.handheld(), Weapon::Zap);
            continue;
        }
        assert_eq!(game.rider(1).unwrap().kit.handheld(), Weapon::Egg);
        // The swapped-out Zap becomes eligible for recollection after one second.
        for _ in 0..75 {
            step(&mut game);
        }
        assert_eq!(game.rider(1).unwrap().kit.handheld(), Weapon::Egg);
        game.seats.get_mut(&1).unwrap().last.buttons = 0;
        step(&mut game);
        game.seats.get_mut(&1).unwrap().last.buttons = USE;
        step(&mut game);
        assert_eq!(game.rider(1).unwrap().kit.handheld(), Weapon::Zap);
    }
}

#[test]
fn hit_confirmation_only_follows_damage_and_equipped_gear_replicates_before_firing() {
    let mut game = duel().past_opening();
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
    assert_eq!(game.snapshot(1).unwrap().last_unseat, 0);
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
            if map == ArenaId::CoopXl {
                assert_eq!(r.pos, map.scale_xz(Rider::spawn(id, 0).pos));
            }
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
fn foot_respawn_uses_cover_from_a_rival_across_the_gorge() {
    let map = ArenaId::RedGorge;
    let shot = |schema| {
        let mut game = Game::from_recorded_rules(
            Rules {
                map,
                ..Default::default()
            },
            19,
            schema,
        )
        .unwrap();
        let mut down = Seat::new(game.grid_start(1, 0), false);
        down.r.hp = 0;
        down.r.dead = 1;
        let threat = game.grid_start(2, 14);
        game.seats.insert(1, down);
        game.seats.insert(2, Seat::new(threat, false));
        step(&mut game);
        let fresh = game.rider(1).unwrap();
        if schema >= SADDLE_RESPAWN_VERSION {
            assert_eq!((fresh.hp, fresh.kit.foot_ticks), (100, 0));
        } else {
            assert_eq!(fresh.hp, 1);
            assert!(fresh.kit.foot_ticks > 0);
        }
        (
            fresh.pos.distance(threat.pos),
            map.occluded(threat.eye(), fresh.eye()),
        )
    };
    let (range, covered) = shot(26);
    assert!((60. ..65.).contains(&range) && !covered);
    assert!(shot(38).1);
    assert!(shot(VERSION).1);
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
    for (schema, count) in [(BRAWL_VERSION - 1, 10), (VERSION, SEED_PELLETS)] {
        let mut game = duel();
        game.schema = schema;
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
        assert_eq!(grain.len(), count);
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
        assert!(distinct.len() >= count - 2, "{schema}: {distinct:?}");
    }
}

#[test]
fn recording_v18_the_pit_abutment_blocks_a_mount_and_the_nearest_clear_saddle_wins() {
    let mut game = duel();
    game.schema = 18;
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
        game.interact(&[]);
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
        game.interact(&[]);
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
fn recording_v18_replacement_finds_a_grounded_run_up_and_keeps_race_speed_on_an_incline() {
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
        game.schema = 18;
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

#[test]
fn living_riders_block_head_on_and_slide_past_at_a_glance() {
    let mut game = duel();
    let at = Vec3::new(0., 0.004, -18.);
    put(&mut game, 1, at - Vec3::Z * 2.);
    put(&mut game, 2, at + Vec3::Z * 2.);
    for (id, yaw, sign) in [(1, 0, 1.), (2, i16::MIN, -1.)] {
        let seat = game.seats.get_mut(&id).unwrap();
        seat.last = Input {
            view: 1,
            forward: 1,
            yaw,
            ..Default::default()
        };
        seat.r.vel = Vec3::Z * sign * 32.;
    }
    let mut old = game.clone();
    old.schema = 17;
    for _ in 0..65 {
        step(&mut game);
        step(&mut old);
        let a = game.rider(1).unwrap();
        let b = game.rider(2).unwrap();
        assert!(a.pos.z < b.pos.z && a.pos.distance(b.pos) > 1.70);
    }
    assert!(old.rider(1).unwrap().pos.z > old.rider(2).unwrap().pos.z);
    put(&mut game, 1, at - Vec3::new(0.64, 0., 1.0));
    put(&mut game, 2, at + Vec3::new(0.64, 0., 1.0));
    game.seats.get_mut(&1).unwrap().r.vel = Vec3::Z * 16.;
    game.seats.get_mut(&2).unwrap().r.vel = Vec3::NEG_Z * 16.;
    for _ in 0..26 {
        step(&mut game);
    }
    let a = game.rider(1).unwrap();
    let b = game.rider(2).unwrap();
    assert!(a.pos.z > b.pos.z && a.pos.x < -0.85 && b.pos.x > 0.85);
    let mut over = duel();
    put(&mut over, 1, at + Vec3::Y * 3.);
    put(&mut over, 2, at + Vec3::X * 0.1);
    step(&mut over);
    assert!(over.rider(1).unwrap().pos.x.abs() < 0.001);
}

#[test]
fn sights_follow_the_first_shootable_actor_and_ignore_temporary_birds() {
    let origin = Vec3::new(0., 0.006, -32.);
    for (schema, bird_z, kind, blocked) in [
        (VERSION, 4., ObjectKind::Bird, true),
        (VERSION, 4., ObjectKind::ReturningBird, true),
        (VERSION, 12., ObjectKind::Bird, false),
        (18, 4., ObjectKind::Bird, false),
    ] {
        let mut game = duel().past_opening();
        game.schema = schema;
        put(&mut game, 1, origin);
        put(&mut game, 2, origin + Vec3::Z * 9.);
        step(&mut game);
        game.field.add(weapons::object(
            kind,
            2,
            origin + Vec3::Z * bird_z,
            Vec3::ZERO,
            0,
        ));
        let s = game.snapshot(1).unwrap();
        let sight = s.primary_sight(Vec3::Z);
        let expected = if blocked {
            AimTarget::LooseBird(game.field.serial)
        } else {
            AimTarget::Rider(2)
        };
        assert_eq!(sight.target, Some(expected));
        game.shoot(weapons::Shot {
            id: 1,
            eye: s.own.eye(),
            dir: Vec3::Z,
            velocity: Vec3::ZERO,
            weapon: Weapon::Laser,
            damage: 25,
            view: game.tick_no,
            charge: 0,
        });
        assert!(sight.point.distance(game.rider(1).unwrap().beam) < 0.015);
        assert_eq!(game.rider(2).unwrap().hp, if blocked { 100 } else { 75 });
    }
}

#[test]
fn primary_fire_pecks_a_close_visible_rival_and_preserves_other_weapons() {
    let at = Vec3::new(0., 0.004, -18.);
    for (offset, expected) in [
        (Vec3::new(0., 0., 2.4), Weapon::Peck),
        (Vec3::new(0.68, 0., 1.8), Weapon::Peck),
        (Vec3::new(0., 0., 5.), Weapon::Laser),
        (Vec3::new(0., 0., -1.8), Weapon::Laser),
        (Vec3::new(1.8, 0., 0.08), Weapon::Laser),
        (Vec3::new(0., 4., 1.3), Weapon::Laser),
    ] {
        let mut game = duel().past_opening();
        // From v68 the trigger no longer pecks; right click does.
        game.schema = crate::matchplay::WEAPONS_VERSION - 1;
        put(&mut game, 1, at);
        put(&mut game, 2, at + offset);
        let mut preview = game.snapshot(1).unwrap();
        let sight = preview.primary_sight(Vec3::Z);
        assert_eq!(sight.weapon, expected);
        assert_eq!(preview.primary_pecks(Vec3::Z), expected == Weapon::Peck);
        preview.version = 17;
        assert!(!preview.primary_pecks(Vec3::Z));
        let shooter = game.seats.get_mut(&1).unwrap();
        shooter.last = Input {
            buttons: FIRE,
            view: 1,
            ..Default::default()
        };
        step(&mut game);
        let shooter = game.rider(1).unwrap();
        assert_eq!(shooter.kit.last_weapon, expected, "offset {offset}");
        if expected == Weapon::Peck {
            assert_eq!(sight.target, Some(AimTarget::Rider(2)));
            assert!(shooter.beam.distance(sight.point) < 0.02);
            assert_eq!(game.rider(2).unwrap().hp, 75);
            assert_eq!(shooter.heat, 0.);
        }
    }
    // The thin enamel stanchion by the start line blocks a peck.
    let mut covered = duel().past_opening();
    put(&mut covered, 1, Vec3::new(8.7, 1.11, -33.55));
    put(&mut covered, 2, Vec3::new(8.7, 1.11, -31.23));
    covered.seats.get_mut(&1).unwrap().last.buttons = FIRE;
    step(&mut covered);
    assert_eq!(covered.rider(1).unwrap().kit.last_weapon, Weapon::Laser);
    assert_eq!(covered.rider(2).unwrap().hp, 100);
    for weapon in [Weapon::Egg, Weapon::Seed, Weapon::Sling] {
        let mut game = duel().past_opening();
        put(&mut game, 1, at);
        put(&mut game, 2, at + Vec3::Z * 2.);
        let s = game.seats.get_mut(&1).unwrap();
        if weapon == Weapon::Sling {
            s.r.kit.foot_ticks = 10;
        } else {
            s.r.kit.collect(Slot { weapon, ammo: 3 }, true);
        }
        s.last.buttons = FIRE;
        step(&mut game);
        assert_eq!(game.rider(1).unwrap().kit.last_weapon, weapon);
    }
}

#[test]
fn dedicated_peck_follows_the_close_target_even_when_carrying_a_launcher() {
    let at = Vec3::new(0., 0.004, -18.);
    for schema in [27, VERSION] {
        for carrying_egg in [false, true] {
            let mut game = duel().past_opening();
            game.schema = schema;
            put(&mut game, 1, at);
            put(&mut game, 2, at + Vec3::new(0.8, 0., 1.8));
            let seat = game.seats.get_mut(&1).unwrap();
            if carrying_egg {
                seat.r.kit.collect(
                    Slot {
                        weapon: Weapon::Egg,
                        ammo: 3,
                    },
                    true,
                );
            }
            seat.last.buttons = MELEE;
            step(&mut game);
            let shooter = game.rider(1).unwrap();
            assert_eq!(shooter.kit.last_weapon, Weapon::Peck);
            assert_eq!(
                game.rider(2).unwrap().hp,
                match schema {
                    27 => 100,
                    // The light poke of v68.
                    WEAPONS_VERSION.. => 85,
                    _ => 75,
                }
            );
            let frame = game.snapshot(1).unwrap();
            assert_eq!(frame.confirmed_peck, schema == VERSION);
            if schema == VERSION {
                assert!(Snapshot::read(&encode(&frame)).unwrap().confirmed_peck);
                let restored =
                    Game::restore(&encode(&game.rules), &game.checkpoint().unwrap()).unwrap();
                assert!(restored.snapshot(1).unwrap().confirmed_peck);
            }
            if carrying_egg {
                assert_eq!(shooter.kit.handheld(), Weapon::Egg);
                assert_eq!(shooter.kit.slots[0].ammo, 3);
            }
        }
    }
}

#[test]
fn one_blast_credits_both_dismounted_jockeys_at_the_impact_tick() {
    let mut g = duel().past_opening();
    let at = Vec3::new(0., 0.004, -24.);
    g.seats.insert(3, g.start_seat(3, false));
    put(&mut g, 1, at - Vec3::Z * 10.);
    for (id, side) in [(2, -1.), (3, 1.)] {
        put(&mut g, id, at + Vec3::X * side);
        let rider = &mut g.seats.get_mut(&id).unwrap().r;
        rider.kit.foot_ticks = 60;
        rider.hp = 1;
    }
    g.field.add(weapons::object(
        ObjectKind::Egg,
        1,
        at + Vec3::Y,
        Vec3::ZERO,
        1,
    ));
    step(&mut g);
    let award = FragAward {
        tick: g.tick_no,
        points: 2,
    };
    let wire = encode(&g.snapshot(1).unwrap());
    assert_eq!(Snapshot::read(&wire).unwrap().last_frag, award);
    assert_eq!(g.rider(1).unwrap().score, 2);
    for target in [2, 3] {
        let victim = Snapshot::read(&encode(&g.snapshot(target).unwrap())).unwrap();
        assert_eq!(victim.last_frag, FragAward::default());
        assert_eq!(victim.eliminated_by, Some(1));
    }
    let mut restored = Game::restore(&encode(&g.rules), &g.checkpoint().unwrap()).unwrap();
    for _ in 0..80 {
        step(&mut restored);
    }
    assert_eq!(restored.snapshot(1).unwrap().last_frag, award);
    assert_eq!(restored.snapshot(2).unwrap().eliminated_by, Some(1));
    for _ in 0..42 {
        step(&mut restored);
    }
    assert_eq!(restored.snapshot(2).unwrap().eliminated_by, None);
}

#[test]
fn an_egg_landing_during_a_missed_peck_keeps_its_own_hit_feedback() {
    let mut game = duel().past_opening();
    let at = Vec3::new(0., 0.004, -24.);
    put(&mut game, 1, at - Vec3::Z * 10.);
    put(&mut game, 2, at);
    game.field.add(weapons::object(
        ObjectKind::Egg,
        1,
        at + Vec3::Y,
        Vec3::ZERO,
        1,
    ));
    game.seats.get_mut(&1).unwrap().last.buttons = MELEE;
    step(&mut game);
    let snapshot = game.snapshot(1).unwrap();
    assert_eq!(snapshot.own.kit.last_weapon, Weapon::Peck);
    assert_eq!(snapshot.own.shot, game.tick_no);
    assert_eq!(snapshot.own.confirmed_hit, game.tick_no);
    assert_eq!(game.rider(2).unwrap().hit_by, Weapon::Egg);
    assert!(!snapshot.confirmed_peck);
}

#[test]
fn a_rider_pinned_against_the_coop_rail_stays_in_bounds_and_blocks_the_chaser() {
    let mut game = duel();
    put(&mut game, 1, Vec3::new(62.8, 0.004, 22.));
    put(&mut game, 2, Vec3::new(67.13, 0.004, 22.));
    let s = game.seats.get_mut(&1).unwrap();
    s.last = Input {
        forward: 1,
        yaw: 16384,
        ..Default::default()
    };
    s.r.vel = Vec3::X * 25.;
    for _ in 0..120 {
        step(&mut game);
        let a = game.rider(1).unwrap();
        let b = game.rider(2).unwrap();
        assert!(
            b.pos.x <= 67.15 && b.pos.x - a.pos.x >= 1.715,
            "{} {}",
            a.pos,
            b.pos
        );
    }
    let a = game.rider(1).unwrap();
    let seat = game.seats.get_mut(&2).unwrap();
    seat.r.dead = 120;
    seat.r.hp = 0;
    for _ in 0..65 {
        step(&mut game);
    }
    assert!(game.rider(1).unwrap().pos.x > a.pos.x + 1.);
}

#[test]
fn a_remount_tap_waits_up_to_six_ticks_for_its_own_reachable_bird() {
    let origin = Vec3::new(0., 0.006, -32.);
    for (schema, arrival, should_mount) in
        [(23, 3, false), (24, 0, true), (24, 6, true), (24, 7, false)]
    {
        let mut game = duel();
        game.schema = schema;
        put(&mut game, 1, origin);
        let jockey = &mut game.seats.get_mut(&1).unwrap().r;
        jockey.hp = 1;
        jockey.kit.foot_ticks = 30;
        for (owner, distance) in [(1, 10.), (2, 1.8)] {
            game.field.add(weapons::object(
                ObjectKind::Bird,
                owner,
                origin + Vec3::X * distance,
                Vec3::ZERO,
                0,
            ));
        }
        for tick in 0..=arrival {
            assert!(game.rider(1).unwrap().kit.foot_ticks > 0);
            if tick == arrival {
                let pos = game.rider(1).unwrap().pos + Vec3::Z * 1.8;
                game.field
                    .objects
                    .iter_mut()
                    .find(|b| b.owner == 1 && b.kind.is_bird())
                    .unwrap()
                    .pos = pos;
            }
            game.seats.get_mut(&1).unwrap().last.buttons = if tick == 0 { JUMP } else { 0 };
            step(&mut game);
        }
        assert_eq!(
            game.rider(1).unwrap().kit.foot_ticks == 0,
            should_mount,
            "v{schema} arrival {arrival}"
        );
        assert!(
            game.field
                .objects
                .iter()
                .any(|b| b.owner == 2 && b.kind.is_bird())
        );
    }
}

#[test]
fn a_shot_looses_the_mount_and_only_the_next_hit_on_the_jockey_scores() {
    let mut g = duel().past_opening();
    g.seats.insert(3, g.start_seat(3, false));
    put(&mut g, 1, Vec3::new(0., 0.006, -32.));
    put(&mut g, 2, Vec3::new(0., 0.006, -24.));
    g.seats.get_mut(&2).unwrap().r.hp = 25;
    g.seats.get_mut(&1).unwrap().last.buttons = FIRE;
    step(&mut g);
    g.seats.get_mut(&1).unwrap().last.buttons = 0;
    let ejected = g.rider(2).unwrap();
    let unseat_tick = g.tick_no;
    let packet = encode(&g.snapshot(1).unwrap());
    assert_eq!(Snapshot::read(&packet).unwrap().last_unseat, unseat_tick);
    for observer in [2, 3] {
        assert_eq!(g.snapshot(observer).unwrap().last_unseat, 0);
    }
    let restored = Game::restore(&encode(&g.rules), &g.checkpoint().unwrap()).unwrap();
    assert_eq!(restored.snapshot(1).unwrap().last_unseat, unseat_tick);
    assert!(ejected.kit.foot_ticks > 0 && ejected.vel.y > 4. && ejected.hp == 1);
    assert_eq!(g.rider(1).unwrap().score, 0);
    let bird_id = g.snapshot(2).unwrap().arena.own_bird;
    assert_ne!(bird_id, 0);
    for _ in 0..60 {
        let wire = encode(&g.snapshot(1).unwrap());
        let decoded = Snapshot::read(&wire).unwrap();
        let remote = decoded.others.iter().find(|other| other.id == 2).unwrap();
        assert_eq!(
            remote.motion.recovering_on_foot(),
            g.rider(2).unwrap().kit.recovering_on_foot(),
        );
        step(&mut g);
    }
    let bird = |g: &Game| {
        g.field
            .objects
            .iter()
            .find(|o| o.id == bird_id)
            .unwrap()
            .pos
    };
    let before = bird(&g);
    let eye = g.rider(1).unwrap().eye();
    let shoot = |g: &mut Game, at: Vec3| {
        g.shoot(weapons::Shot {
            id: 1,
            eye,
            dir: (at - eye).normalize(),
            velocity: Vec3::ZERO,
            weapon: Weapon::Laser,
            damage: 25,
            view: g.tick_no,
            charge: 0,
        });
    };
    shoot(&mut g, before + Vec3::Y);
    assert_eq!(g.snapshot(1).unwrap().last_unseat, unseat_tick);
    for _ in 0..90 {
        step(&mut g);
    }
    let ran = bird(&g).distance(before);
    assert!((4.5..12.).contains(&ran), "flee distance {ran}");
    assert_eq!(g.rider(2).unwrap().hp, 1);
    assert_eq!(g.rider(1).unwrap().score, 0);
    let target = g.rider(2).unwrap().pos + Vec3::Y;
    shoot(&mut g, target);
    assert_eq!(g.rider(2).unwrap().dead, 120);
    assert_eq!(g.snapshot(1).unwrap().last_unseat, unseat_tick);
    assert_eq!(g.rider(1).unwrap().score, 1);
    // Up to v38 the respawn is on foot and the ostrich runs to it. From v39
    // the respawn is mounted (see the saddle respawn tests).
    g.schema = 38;
    for _ in 0..120 {
        step(&mut g);
    }
    let spawn = g.rider(2).unwrap().pos;
    assert!(spawn.distance(target) > 15.);
    assert_eq!(g.snapshot(2).unwrap().arena.own_bird, bird_id);
    let mut top = 0.0_f32;
    for _ in 0..420 {
        let prior = bird(&g);
        step(&mut g);
        top = top.max(bird(&g).distance(prior) / DT);
        if g.field
            .objects
            .iter()
            .any(|o| o.id == bird_id && o.kind == ObjectKind::Bird)
        {
            break;
        }
    }
    assert!(top > MAX_RIDE_SPEED);
    assert!(g.rules.map.can_mount(&g.rider(2).unwrap(), bird(&g)));
    for _ in 0..30 {
        step(&mut g);
    }
    assert!(g.rider(2).unwrap().kit.foot_ticks > 0);
    g.seats.get_mut(&2).unwrap().last.buttons = JUMP;
    step(&mut g);
    let seated = g.rider(2).unwrap();
    assert_eq!((seated.kit.foot_ticks, seated.hp), (0, 100));
    assert_eq!(g.snapshot(2).unwrap().arena.own_bird, 0);
}

#[test]
fn a_shot_at_a_loose_bird_beside_a_rail_starts_a_chase() {
    for map in ArenaId::ALL {
        for (x, z, heading) in [
            (67.1, 0., Vec3::X),
            (-67.1, 0., Vec3::NEG_X),
            (67.1, 108.1, (Vec3::X + Vec3::Z).normalize()),
        ] {
            let mut game = duel();
            game.rules.map = map;
            step(&mut game);
            let start = map.scale_xz(Vec3::new(x, 0.006, z));
            // The Coop's corner, or its side, lies beyond a smaller arena's nets.
            if start.z.abs() >= map.half_length() || start.x.abs() >= map.half_width() {
                continue;
            }
            // Nor is the spot open floor in every data arena: a terrace may
            // stand there, or a banking's rail may pass behind it.
            let above = start.with_y(30.);
            if map.spec().is_some()
                && (map
                    .trace(above, Vec3::NEG_Y * 30., 0., 0.)
                    .is_some_and(|(t, _)| 30. - 30. * t > 0.1)
                    || map.trace(start + Vec3::Y, heading * -6., 0., 0.).is_some())
            {
                continue;
            }
            game.field
                .add(weapons::object(ObjectKind::Bird, 2, start, Vec3::ZERO, 0));
            game.shoot(weapons::Shot {
                id: 1,
                eye: start + Vec3::Y - heading * 2.,
                dir: heading,
                velocity: Vec3::ZERO,
                weapon: Weapon::Laser,
                damage: 25,
                view: game.tick_no,
                charge: 0,
            });
            assert!(
                game.field.objects.last().unwrap().ammo > 0,
                "{map:?} from {start:?}"
            );
            for _ in 0..34 {
                step(&mut game);
            }
            let end = game.field.objects.last().unwrap().pos;
            let ran = (end - start).with_y(0.).length();
            assert!(ran > 4.5, "{map:?} from {start:?} ran {ran:.3} m");
            assert!(end.x.abs() < map.half_width() && end.z.abs() < map.half_length());
        }
    }
}

#[test]
fn a_recalled_ostrich_reaches_every_arena_spawn_from_across_the_map() {
    let mut failures = vec![];
    for map in ArenaId::ALL {
        for goal in 1..=16 {
            for start in (1..=16).filter(|&s| s != goal) {
                let r = Rider::spawn_for(map, goal, 0);
                let from = Rider::spawn_for(map, start, 0).pos;
                let mut bird =
                    weapons::object(ObjectKind::ReturningBird, goal, from, Vec3::ZERO, 0);
                for _ in 0..420 {
                    let before = bird.pos;
                    companion::advance(map, &mut bird, Some(r));
                    assert!(bird.pos.distance(before) < 1.8);
                    assert!(
                        map.trace(before + Vec3::Y * 0.025, bird.pos - before, RADIUS, HEIGHT)
                            .is_none(),
                        "sweep {map:?} {start}->{goal}: {before} to {}",
                        bird.pos
                    );
                    if bird.kind == ObjectKind::Bird {
                        break;
                    }
                }
                // It has arrived once it stands to be mounted. Settling onto the
                // ground can then leave it a hair past the reach it stopped at.
                if bird.kind != ObjectKind::Bird && !map.can_mount(&r, bird.pos) {
                    failures.push((map, start, goal, bird.pos, r.pos));
                }
            }
        }
    }
    assert!(
        failures.is_empty(),
        "{} unreachable routes: {:?}",
        failures.len(),
        &failures[..failures.len().min(8)]
    );
}

#[test]
fn a_loose_bird_survives_shotgun_grain_and_explosions() {
    for kind in [ObjectKind::Seed, ObjectKind::Egg] {
        let mut g = duel();
        // From v70 shotgun grain is only a picture: the flying kind is older.
        g.schema = BRAWL_VERSION - 1;
        let p = Vec3::new(0., 0.006, -25.);
        put(&mut g, 1, p - Vec3::Z * 10.);
        put(&mut g, 2, p + Vec3::X * 8.);
        g.seats.get_mut(&2).unwrap().r.kit.foot_ticks = 70;
        g.field
            .add(weapons::object(ObjectKind::Bird, 2, p, Vec3::ZERO, 0));
        let bird_id = g.field.serial;
        g.field.add(weapons::object(
            kind,
            1,
            p + Vec3::Y - Vec3::Z * 2.,
            Vec3::Z * 40.,
            100,
        ));
        for _ in 0..60 {
            step(&mut g);
        }
        let bird = g.field.objects.iter().find(|o| o.id == bird_id).unwrap();
        assert!(
            bird.pos.distance(p) > 4.,
            "{kind:?} did not startle the bird"
        );
        assert_eq!(g.rider(2).unwrap().hp, 100);
        assert_eq!(g.rider(1).unwrap().score, 0);
    }
}

#[test]
fn short_gate_jumps_count_the_takeoff_until_landing() {
    let rules = Rules {
        practice: true,
        ..Rules::default()
    };
    for (gate, strafe, yaw_delta, buttons, airborne_start, run_up, should_pass) in [
        (0, 0, 0, JUMP, false, 1., true),
        (0, 0, 0, 0, false, 1., false),
        (0, 0, 0, EGG_JUMP, false, 1., false),
        (0, 0, 0, JUMP, true, 1., false),
        (0, 0, 0, JUMP, false, 13., false),
        (3, 1, 120, JUMP, false, 1., true),
        (3, -1, -120, JUMP, false, 1., true),
        (3, 1, -120, JUMP, false, 1., false),
        (3, 0, 0, JUMP, false, 1., false),
    ] {
        let mut game = Game::new(rules, 73);
        let mut seat = game.start_seat(1, false);
        let (x, z, _) = GATES[gate as usize];
        seat.r.pos = Vec3::new(
            x,
            if airborne_start { 2. } else { 0.001 },
            z - GATE_RADIUS_SQUARED.sqrt() - run_up,
        );
        seat.r.vel = Vec3::Z * 12.;
        seat.trial.gate = gate;
        seat.last = Input {
            forward: 1,
            side: strafe,
            yaw: yaw_delta,
            buttons,
            ..Input::default()
        };
        game.seats.insert(1, seat);
        step(&mut game);
        let seat = game.seats.get_mut(&1).unwrap();
        seat.last.buttons = 0;
        seat.last.side = 0;
        let mut entered = false;
        for _ in 0..160 {
            step(&mut game);
            let r = game.rider(1).unwrap();
            entered |= r.pos.with_y(0.).distance_squared(Vec3::new(x, 0., z)) < GATE_RADIUS_SQUARED;
        }
        assert!(entered);
        assert_eq!(
            game.snapshot(1).unwrap().trial.gate > gate,
            should_pass,
            "gate {gate}, side {strafe}, turn {yaw_delta}, buttons {buttons}, airborne {airborne_start}, run-up {run_up}"
        );
    }
}

/// A game under `schema` with two riders, rider 1 knocked out and due to
/// respawn on the next tick, and its loose ostrich left on the field.
fn knocked_out(schema: u8) -> Game {
    let mut g = Game::from_recorded_rules(Rules::default(), 19, schema).unwrap();
    if schema >= OPENING_VERSION {
        g = g.past_opening();
    }
    for id in [1, 2] {
        g.seats.insert(id, Seat::new(g.grid_start(id, 0), false));
    }
    put(&mut g, 2, Vec3::new(0., 0.006, -24.));
    let down = g.seats.get_mut(&1).unwrap();
    down.r.hp = 0;
    down.r.dead = 1;
    down.r.kit.foot_ticks = 40;
    let mut bird = weapons::object(ObjectKind::Bird, 1, Vec3::new(30., 0., 30.), Vec3::ZERO, 0);
    bird.livery = 7;
    g.field.add(bird);
    g
}

#[test]
fn a_respawn_is_mounted_at_full_health_from_v39_and_on_foot_before() {
    for schema in [38, VERSION] {
        let mut g = knocked_out(schema);
        step(&mut g);
        let r = g.rider(1).unwrap();
        let birds: Vec<_> = g
            .field
            .objects
            .iter()
            .filter(|o| o.owner == 1 && o.kind.is_bird())
            .map(|o| o.kind)
            .collect();
        assert_eq!(r.dead, 0, "v{schema}");
        assert_eq!(r.spawn_tick, g.tick_no);
        if schema >= SADDLE_RESPAWN_VERSION {
            assert_eq!((r.hp, r.kit.foot_ticks), (100, 0));
            assert!((r.speed() - 8.).abs() < 0.01, "rolling start");
            assert!(birds.is_empty(), "the old ostrich leaves the field");
            assert_eq!(g.snapshot(1).unwrap().arena.own_bird, 0);
        } else {
            assert_eq!(r.hp, 1);
            assert!(r.kit.foot_ticks > 0);
            assert_eq!(birds, [ObjectKind::ReturningBird]);
        }
    }
}

#[test]
fn spawn_protection_blocks_hits_until_two_seconds_pass_or_the_rider_fires() {
    let laser = |g: &mut Game| {
        let target = g.rider(1).unwrap().pos + Vec3::Y;
        let eye = g.rider(2).unwrap().eye();
        g.shoot(weapons::Shot {
            id: 2,
            eye,
            dir: (target - eye).normalize(),
            velocity: Vec3::ZERO,
            weapon: Weapon::Laser,
            damage: 25,
            view: g.tick_no,
            charge: 0,
        });
    };
    // v38 has no protection: the jockey on foot falls to the first hit.
    let mut old = knocked_out(38);
    step(&mut old);
    for _ in 0..18 {
        step(&mut old);
    }
    // Keep the returning ostrich out of the line of fire.
    old.field.objects.retain(|o| !o.kind.is_bird());
    put(&mut old, 1, Vec3::new(0., 0.006, -32.));
    // Lag compensation reads the rewind history, so record the new spot.
    step(&mut old);
    assert_eq!(old.rider(1).unwrap().hp, 1);
    assert!(old.snapshot(1).unwrap().spawn_shield().is_none());
    laser(&mut old);
    assert_eq!(old.rider(1).unwrap().dead, 120);

    for fire in [false, true] {
        let mut g = knocked_out(VERSION);
        step(&mut g);
        let spawned = g.tick_no;
        put(&mut g, 1, Vec3::new(0., 0.006, -32.));
        assert_eq!(g.snapshot(1).unwrap().spawn_shield(), Some(1.));
        let seen = g.snapshot(2).unwrap();
        let remote = seen.others.iter().find(|o| o.id == 1).unwrap();
        assert!(remote.motion.shielded());
        let shooter = g.rider(2).unwrap();
        laser(&mut g);
        let r = g.rider(1).unwrap();
        assert_eq!((r.hp, r.hurt_tick), (100, 0), "fire {fire}");
        // A blocked hit confirms nothing for the shooter and records nothing.
        assert_eq!(g.rider(2).unwrap().confirmed_hit, shooter.confirmed_hit);
        assert!(g.team_audit().hits.is_empty());
        assert_eq!(g.kill_records().count(), 0);
        if fire {
            // Aimed in this life, so the respawn does not discard the press.
            let seat = g.seats.get_mut(&1).unwrap();
            seat.last.view = g.tick_no;
            seat.last.buttons = FIRE;
            step(&mut g);
            g.seats.get_mut(&1).unwrap().last.buttons = 0;
            assert!(g.tick_no - spawned < SPAWN_SHIELD_TICKS);
        } else {
            while g.tick_no < spawned + SPAWN_SHIELD_TICKS - 1 {
                step(&mut g);
                put(&mut g, 1, Vec3::new(0., 0.006, -32.));
            }
            assert!(g.snapshot(1).unwrap().spawn_shield().is_some());
            laser(&mut g);
            assert_eq!(g.rider(1).unwrap().hp, 100, "still shielded");
            step(&mut g);
            put(&mut g, 1, Vec3::new(0., 0.006, -32.));
        }
        assert!(
            g.snapshot(1).unwrap().spawn_shield().is_none(),
            "fire {fire}"
        );
        let seen = g.snapshot(2).unwrap();
        assert!(!seen.others.iter().any(|o| o.id == 1 && o.motion.shielded()));
        laser(&mut g);
        assert!(g.rider(1).unwrap().hp < 100, "fire {fire}");
    }
}

#[test]
fn bots_respawn_mounted_and_do_not_wait_for_a_missing_bird_from_v39() {
    for schema in [38, VERSION] {
        let rules = Rules {
            bots: 1,
            seats: 2,
            ..Rules::default()
        };
        let mut g = Game::from_recorded_rules(rules, 19, schema).unwrap();
        step(&mut g);
        let bot = 1001;
        let seat = g.seats.get_mut(&bot).unwrap();
        seat.r.hp = 0;
        seat.r.dead = 1;
        seat.r.kit.foot_ticks = 40;
        let mut bird = weapons::object(
            ObjectKind::Bird,
            bot,
            Vec3::new(30., 0., 30.),
            Vec3::ZERO,
            0,
        );
        bird.livery = 7;
        g.field.add(bird);
        step(&mut g);
        let mut on_foot = 0;
        for _ in 0..600 {
            step(&mut g);
            let r = g.rider(bot).unwrap();
            if r.kit.foot_ticks > 0 {
                on_foot += 1;
            }
            if schema >= SADDLE_RESPAWN_VERSION {
                assert!(
                    !g.field
                        .objects
                        .iter()
                        .any(|o| o.owner == bot && o.kind.is_bird()),
                    "no bird to fetch at tick {}",
                    g.tick_no
                );
                // Mounted, so the brain neither presses use for a saddle nor heads for a bird.
                assert_eq!(g.seats[&bot].last.buttons & USE, 0);
            }
        }
        if schema >= SADDLE_RESPAWN_VERSION {
            assert_eq!(on_foot, 0);
        } else {
            assert!(on_foot > 0, "v38 respawns on foot and waits for the bird");
        }
    }
}

#[test]
fn v39_pickups_carry_more_return_sooner_and_eggs_reach_further() {
    for (schema, egg, seed, zap, pad, zap_pad, charge) in [
        (38, 6, 8, 3, 20, 45, 60),
        // The last rules with the charged Zap.
        (crate::matchplay::WEAPONS_VERSION - 1, 10, 12, 4, 8, 12, 36),
    ] {
        assert_eq!(Balance::at(schema).ammo(Weapon::Egg), egg);
        assert_eq!(Balance::at(schema).ammo(Weapon::Seed), seed);
        assert_eq!(Balance::at(schema).ammo(Weapon::Zap), zap);
        assert_eq!(Balance::at(schema).pad_cooldown(Item::Egg), pad * HZ);
        assert_eq!(Balance::at(schema).pad_cooldown(Item::Seed), pad * HZ);
        assert_eq!(Balance::at(schema).pad_cooldown(Item::Zap), zap_pad * HZ);
        assert_eq!(Balance::at(schema).pad_cooldown(Item::Health), 15 * HZ);
        assert_eq!(Balance::at(schema).charge_ticks(0.), charge);
        let mut g = duel().past_opening();
        g.schema = schema;
        put(&mut g, 1, PADS[0].1);
        step(&mut g);
        let r = g.rider(1).unwrap();
        assert_eq!(r.kit.slots[0].ammo, egg, "v{schema}");
        assert_eq!(g.field.pads[0], g.tick_no + pad * HZ);
        // An egg bursting three metres from a rival: splash only from v39.
        let rival = Vec3::new(0., 0.006, -24.);
        put(&mut g, 2, rival);
        let egg = weapons::object(
            ObjectKind::Egg,
            1,
            rival + Vec3::new(3., 1., 0.),
            Vec3::ZERO,
            0,
        );
        g.explode(&egg, None);
        let hurt = g.rider(2).unwrap().hp < 100;
        assert_eq!(hurt, schema >= SADDLE_RESPAWN_VERSION, "v{schema}");
    }
    // A rider hopping over a pad collects from v39.
    let pad = PADS[2].1;
    for (offset, old, new) in [
        (Vec3::Y * 1.5, true, true),
        (Vec3::Y * 3., false, true),
        (Vec3::new(2., 0.5, 0.), false, true),
        (Vec3::Y * 4., false, false),
        (Vec3::X * 2.5, false, false),
    ] {
        assert_eq!(Balance::at(38).on_pad(pad + offset, pad), old, "{offset}");
        assert_eq!(
            Balance::current().on_pad(pad + offset, pad),
            new,
            "{offset}"
        );
    }
}

#[test]
fn from_v39_a_direct_egg_unseats_and_a_frag_drops_every_loaded_slot() {
    for schema in [38, VERSION] {
        let v39 = schema >= SADDLE_RESPAWN_VERSION;
        let mut g = duel().past_opening();
        g.schema = schema;
        let rival = Vec3::new(0., 0.006, -24.);
        put(&mut g, 2, rival);
        // A slow direct hit on a full-health mounted rider.
        let egg = weapons::object(ObjectKind::Egg, 1, rival + Vec3::Y, Vec3::ZERO, 0);
        g.explode(&egg, Some(2));
        let r = g.rider(2).unwrap();
        assert_eq!(r.kit.foot_ticks > 0, v39, "v{schema}");
        assert_eq!(r.hp, if v39 { 1 } else { 20 }, "v{schema}");
        // A frag with both slots loaded.
        let seat = g.seats.get_mut(&2).unwrap();
        seat.r.hp = 1;
        seat.r.kit.foot_ticks = 40;
        seat.r.kit.slots = [
            Slot {
                weapon: Weapon::Egg,
                ammo: 3,
            },
            Slot {
                weapon: Weapon::Seed,
                ammo: 5,
            },
            Slot::default(),
        ];
        seat.r.kit.selected = 1;
        g.field.objects.clear();
        g.damage(1, 2, 25, false, Weapon::Laser, rival, false);
        assert_eq!(g.rider(2).unwrap().dead, 120);
        let drops = g
            .field
            .objects
            .iter()
            .filter(|o| o.kind.dropped_weapon().is_some())
            .count();
        assert_eq!(drops, if v39 { 2 } else { 1 }, "v{schema}");
    }
}

/// Rider 1 freshly respawned under `schema` at the middle of a line from
/// rider 2 (the shooter) to rider 3, eight metres on each side.
fn shield_in_the_middle(schema: u8) -> Game {
    let mut g = knocked_out(schema);
    g.seats.insert(3, Seat::new(g.grid_start(3, 0), false));
    step(&mut g);
    for _ in 0..2 {
        put(&mut g, 1, Vec3::new(0., 0.006, -32.));
        put(&mut g, 2, Vec3::new(0., 0.006, -24.));
        put(&mut g, 3, Vec3::new(0., 0.006, -40.));
        // Lag compensation reads the rewind history, so record the spots.
        step(&mut g);
    }
    put(&mut g, 1, Vec3::new(0., 0.006, -32.));
    g
}

#[test]
fn a_shot_passes_through_a_shielded_rider_to_the_rival_behind() {
    for weapon in [Weapon::Laser, Weapon::Zap] {
        for shielded in [true, false] {
            // The straight Zap shot, before the arc of v68.
            let mut g = shield_in_the_middle(crate::matchplay::WEAPONS_VERSION - 1);
            if !shielded {
                // Firing ends the protection; the rider is then an ordinary body.
                g.seats.get_mut(&1).unwrap().r.shot = g.tick_no;
            }
            assert_eq!(g.shielded_id(1), shielded);
            let eye = g.rider(2).unwrap().eye();
            let target = g.rider(3).unwrap().pos + Vec3::Y;
            g.shoot(weapons::Shot {
                id: 2,
                eye,
                dir: (target - eye).normalize(),
                velocity: Vec3::ZERO,
                weapon,
                damage: 25,
                view: g.tick_no,
                charge: 0,
            });
            let (middle, behind) = (g.rider(1).unwrap().hp, g.rider(3).unwrap().hp);
            if shielded {
                assert_eq!((middle, behind), (100, 75), "{weapon:?}");
            } else {
                assert_eq!((middle, behind), (75, 100), "{weapon:?}");
            }
        }
    }
}

#[test]
fn an_egg_flies_through_a_shielded_rider_without_bursting() {
    let mut g = shield_in_the_middle(VERSION);
    assert!(g.shielded_id(1));
    let mut egg = weapons::object(
        ObjectKind::Egg,
        2,
        Vec3::new(0., 1.006, -30.5),
        Vec3::new(0., 0., -36.),
        g.tick_no + 180,
    );
    egg.launch = Vec3::ZERO;
    g.field.add(egg);
    let bursts = |g: &Game| {
        g.field
            .objects
            .iter()
            .filter(|o| o.kind == ObjectKind::Explosion)
            .count()
    };
    // 0.6 m a tick: clear through the shielded body after five ticks.
    for _ in 0..5 {
        step(&mut g);
        put(&mut g, 1, Vec3::new(0., 0.006, -32.));
        put(&mut g, 3, Vec3::new(0., 0.006, -40.));
    }
    let flying = g.field.objects.iter().find(|o| o.kind == ObjectKind::Egg);
    assert!(flying.is_some_and(|o| o.pos.z < -33.), "past the shield");
    assert_eq!(bursts(&g), 0);
    while g.field.objects.iter().any(|o| o.kind == ObjectKind::Egg) {
        step(&mut g);
        put(&mut g, 1, Vec3::new(0., 0.006, -32.));
        put(&mut g, 3, Vec3::new(0., 0.006, -40.));
    }
    assert_eq!(bursts(&g), 1);
    assert_eq!(g.rider(1).unwrap().hp, 100);
    // A direct egg on the rival behind: from v39 it always unseats.
    let behind = g.rider(3).unwrap();
    assert_eq!((behind.hp, behind.kit.foot_ticks > 0), (1, true));
}

#[test]
fn rules_63_standard_collects_all_three_pads_and_cycles_the_full_kit() {
    for map in [ArenaId::Coop, ArenaId::RedGorge, ArenaId::Thornwatch] {
        let mut game = duel();
        game.schema = INVENTORY_VERSION;
        game.rules.map = map;
        game.rules.twists = Twists::STANDARD;
        game.twists = Some(Twists::STANDARD);
        game.started = Some(0);
        game.tick_no = 1000;
        game.run_breakaway();
        for item in [Item::Seed, Item::Egg, Item::Zap] {
            let (_, pos) = map.pads().iter().find(|(kind, _)| *kind == item).unwrap();
            put(&mut game, 1, *pos);
            game.interact(&[]);
            assert_eq!(
                game.rider(1).unwrap().kit.handheld(),
                item.weapon().unwrap()
            );
        }
        let mut kit = game.snapshot(1).unwrap().own.kit;
        assert_eq!(kit.selected, 3);
        assert_eq!(decode::<Loadout>(&encode(&kit), 128), Some(kit));
        for expected in [Weapon::Laser, Weapon::Seed, Weapon::Egg, Weapon::Zap] {
            kit.choose(0, true, false);
            assert_eq!(kit.handheld(), expected);
        }
        kit.choose(1, false, false);
        kit.choose(4, false, false);
        assert_eq!(kit.handheld(), Weapon::Zap);
        kit.slots[2].ammo = 1;
        let top_up = Slot {
            weapon: Weapon::Zap,
            ammo: Balance::current().ammo(Weapon::Zap),
        };
        assert_eq!(kit.collect(top_up, false), Some(Slot::default()));
        assert_eq!(kit.slots[2], top_up);
        assert_eq!(kit.collect(top_up, false), None);
        let mut legacy = kit;
        legacy.slots[2] = Slot::default();
        let old_slots = [legacy.slots[0], legacy.slots[1]];
        assert!(encode(&legacy).starts_with(&encode(&old_slots)));
        assert_eq!(encode(&legacy).len(), encode(&kit).len());
    }
}

#[test]
fn the_map_can_place_every_living_rider_in_a_full_room() {
    let mut game = Game::new(Rules::default(), 19);
    for id in 1..=16 {
        game.seats
            .insert(id, Seat::new(game.grid_start(id, 0), id > 1));
    }
    for _ in 0..600 {
        step(&mut game);
        let frame = game.snapshot(1).unwrap();
        assert!(encode(&frame).len() <= 1023);
        for (&id, seat) in &game.seats {
            let full = frame.others.iter().filter(|o| o.id == id).count();
            let spot = frame.spotted.iter().filter(|o| o.id == id).count();
            let wanted = usize::from(id != 1 && (full == 1 || seat.r.dead == 0));
            assert_eq!(full + spot, wanted, "rider {id} at tick {}", frame.tick);
        }
    }
    // Somebody was out of sight at some point, or this proves nothing.
    assert!(
        !game.snapshot(1).unwrap().spotted.is_empty() || {
            (0..2400).any(|_| {
                step(&mut game);
                !game.snapshot(1).unwrap().spotted.is_empty()
            })
        }
    );
}

/// A duel on open ground under rules `schema`: rider 1 holds a full Bag of
/// Seed `range` metres short of rider 2, both standing, shields gone.
fn shotgun_duel(schema: u8, range: f32) -> Game {
    let mut g = duel();
    g.schema = schema;
    g.tick_no = 31 + SPAWN_SHIELD_TICKS;
    let p = Vec3::new(0., 0.006, -32.);
    put(&mut g, 1, p);
    put(&mut g, 2, p + Vec3::Z * range);
    let seat = g.seats.get_mut(&1).unwrap();
    seat.r.kit.collect(
        Slot {
            weapon: Weapon::Seed,
            ammo: Balance::at(schema).ammo(Weapon::Seed),
        },
        false,
    );
    // Long enough for the shot's rewind to see both standing.
    for _ in 0..MAX_REWIND_TICKS + 2 {
        put(&mut g, 1, p);
        put(&mut g, 2, p + Vec3::Z * range);
        step(&mut g);
    }
    g
}

/// Hold the trigger with rider 1's eyes on rider 2's middle.
fn hold_fire_at_rival(g: &mut Game) {
    let target = g.rider(2).unwrap().pos + Vec3::Y * 1.3;
    let seat = g.seats.get_mut(&1).unwrap();
    let to = target - seat.r.eye();
    seat.last.yaw = (libm::atan2f(to.x, to.z) * 10430.378) as i16;
    seat.last.pitch = (libm::atan2f(to.y, to.with_y(0.).length()) * 20860.) as i16;
    seat.last.buttons = FIRE;
    seat.last.view = g.tick_no;
    seat.seen = g.tick_no;
}

fn finished(g: &Game) -> bool {
    let r = g.rider(2).unwrap();
    r.hp <= 0 || r.dead > 0 || r.kit.foot_ticks > 0
}

#[test]
fn a_point_blank_pair_of_seed_blasts_finishes_a_slow_rider_from_v70() {
    let mut g = shotgun_duel(VERSION, 3.);
    hold_fire_at_rival(&mut g);
    step(&mut g);
    let first = g.rider(2).unwrap();
    // Most of one blast's eight pellets: hurt, staggered, not finished.
    assert!(first.hp <= 100 - 6 * SEED_PELLET_DAMAGE, "{}", first.hp);
    assert!(!finished(&g));
    assert!(first.recharge >= SEED_STAGGER_TICKS - 1);
    assert!(first.vel.z > 3., "pushed back: {:?}", first.vel);
    // The bird is nudged back a little.
    assert!(
        g.rider(1).unwrap().vel.z < -0.4,
        "{:?}",
        g.rider(1).unwrap().vel
    );
    // The second blast 0.3 s later finishes them.
    for _ in 0..SEED_BLAST_TICKS {
        hold_fire_at_rival(&mut g);
        step(&mut g);
    }
    assert!(finished(&g), "{:?}", g.rider(2).unwrap());
}

#[test]
fn seed_blasts_cannot_chain_staggers_into_a_lock_from_v70() {
    let mut g = shotgun_duel(VERSION, 3.);
    let p = Vec3::new(0., 0.006, -32.);
    let start = g.tick_no + 1;
    // (tick, staggered) for every blast that landed on rider 2.
    let mut blasts: Vec<(u32, bool)> = Vec::new();
    for _ in 0..240 {
        // Both held in place at point range, the target kept alive.
        put(&mut g, 1, p);
        put(&mut g, 2, p + Vec3::Z * 3.);
        g.seats.get_mut(&2).unwrap().r.hp = 100;
        hold_fire_at_rival(&mut g);
        let held = g.rider(2).unwrap().recharge;
        step(&mut g);
        let r = g.rider(2).unwrap();
        if r.hp < 100 {
            let staggered = r.recharge >= SEED_STAGGER_TICKS - 1 && r.recharge > held;
            blasts.push((g.tick_no - start, staggered));
        }
    }
    // Every blast of the first mouthful and a few of the next landed.
    assert!(blasts.len() >= 6, "{blasts:?}");
    assert_eq!(
        &blasts[..4].iter().map(|b| b.0).collect::<Vec<_>>(),
        &[0, 18, 36, 54]
    );
    // The first blast staggers; the rest of the mouthful only hurts.
    assert_eq!(
        blasts[..4].iter().map(|b| b.1).collect::<Vec<_>>(),
        [true, false, false, false]
    );
    // Staggers are a stagger plus a second of immunity apart, so no
    // 1.5 s holds more than two of them.
    let staggers: Vec<u32> = blasts.iter().filter(|b| b.1).map(|b| b.0).collect();
    let apart = u32::from(SEED_STAGGER_TICKS + SEED_STAGGER_IMMUNE_TICKS);
    assert!(staggers.len() >= 2, "{blasts:?}");
    assert!(
        staggers.windows(2).all(|w| w[1] - w[0] >= apart),
        "{staggers:?}"
    );
    for &t in &staggers {
        assert!(staggers.iter().filter(|&&u| u >= t && u < t + 90).count() <= 2);
    }
}

#[test]
fn one_seed_blast_at_eight_metres_hurts_but_does_not_finish_from_v70() {
    let mut g = shotgun_duel(VERSION, 8.);
    hold_fire_at_rival(&mut g);
    step(&mut g);
    let r = g.rider(2).unwrap();
    assert!(r.hp < 100 && !finished(&g), "{}", r.hp);
}

#[test]
fn seed_pellets_do_nothing_past_sixteen_metres_from_v70() {
    assert_eq!(seed_pellet_damage(0.5), SEED_PELLET_DAMAGE);
    assert_eq!(seed_pellet_damage(SEED_FULL_RANGE), SEED_PELLET_DAMAGE);
    assert_eq!(seed_pellet_damage(12.), SEED_PELLET_DAMAGE / 2);
    assert_eq!(seed_pellet_damage(SEED_RANGE), 0);
    assert_eq!(seed_pellet_damage(40.), 0);
    let mut g = shotgun_duel(VERSION, 17.);
    hold_fire_at_rival(&mut g);
    step(&mut g);
    assert_eq!(g.rider(1).unwrap().shot, g.tick_no, "it fired");
    assert_eq!(g.rider(2).unwrap().hp, 100);
}

#[test]
fn the_seed_cone_widens_with_the_riders_speed_from_v70() {
    let widest = |speed: f32| {
        seed_pellets(Vec3::Z, speed, 7)
            .iter()
            .map(|p| p.angle_between(Vec3::Z))
            .fold(0., f32::max)
    };
    let walk = widest(5.);
    assert!((walk - SEED_SPREAD_SLOW).abs() < 1e-3, "{walk}");
    assert_eq!(widest(10.), walk, "a trot is as tight as a walk");
    let sprint = widest(30.);
    assert!(
        sprint > 1.9 * walk && sprint < 2.1 * walk,
        "{walk} {sprint}"
    );
}

#[test]
fn a_bag_of_seed_blasts_mouthfuls_of_four_then_refills_from_v70() {
    // Far from the rival, so nothing staggers anyone.
    let mut g = shotgun_duel(VERSION, 40.);
    assert_eq!(Balance::at(VERSION).ammo(Weapon::Seed), SEED_BAG);
    assert_eq!((SEED_BAG, SEED_MOUTHFUL), (12, 4));
    assert_eq!(g.rider(1).unwrap().kit.slots[0].ammo, 12);
    let mouth = |g: &Game| SeedMouth::held(&g.rider(1).unwrap(), g.tick_no, VERSION);
    assert_eq!(
        mouth(&g),
        Some(SeedMouth {
            blasts: 4,
            mouthfuls: 2,
            refill: 0
        })
    );
    let start = g.tick_no + 1;
    let mut shots = Vec::new();
    let mut refills = Vec::new();
    for _ in 0..400 {
        hold_fire_at_rival(&mut g);
        // Keep the bird still: the blasts nudge it back.
        put(&mut g, 1, Vec3::new(0., 0.006, -32.));
        hold_fire_at_rival(&mut g);
        step(&mut g);
        let r = g.rider(1).unwrap();
        // Once the bag is empty, the held trigger fires Laser Eyes.
        if r.shot == g.tick_no && r.kit.last_weapon == Weapon::Seed {
            shots.push(g.tick_no - start);
            if let Some(m) = mouth(&g) {
                refills.push((m.blasts, m.mouthfuls, m.refill));
            }
        }
    }
    let gap = u32::from(SEED_BLAST_TICKS);
    let mouthful = 3 * gap + u32::from(SEED_RELOAD_TICKS);
    let expected: Vec<u32> = (0..3)
        .flat_map(|m| (0..4).map(move |b| m * mouthful + b * gap))
        .collect();
    assert_eq!(shots, expected);
    // After each fourth blast the beak is empty and refilling, with one
    // mouthful fewer in the bag; the bag's last blast leaves nothing.
    assert_eq!(refills[3], (0, 1, SEED_RELOAD_TICKS));
    assert_eq!(refills[4], (3, 1, 0));
    assert_eq!(refills[7], (0, 0, SEED_RELOAD_TICKS));
    assert_eq!(refills.len(), 11, "the last blast empties the bag");
    // An empty bag is gone: Laser Eyes are back.
    let r = g.rider(1).unwrap();
    assert_eq!(r.kit.slots[0].ammo, 0);
    assert_eq!(r.kit.handheld(), Weapon::Laser);
}

#[test]
fn a_rivals_bag_of_seed_travels_in_the_charge_byte_from_v70() {
    let mut g = shotgun_duel(VERSION, 40.);
    hold_fire_at_rival(&mut g);
    step(&mut g);
    let fired = g.tick_no;
    let seen = g.snapshot(2).unwrap();
    let rival = seen.others.iter().find(|o| o.id == 1).unwrap();
    assert_eq!(rival.held, Weapon::Seed);
    assert_eq!(rival.last_shot, fired);
    assert_eq!(
        rival.seed_mouth(seen.version, seen.tick),
        SeedMouth::held(&g.rider(1).unwrap(), g.tick_no, VERSION)
    );
    assert_eq!(rival.seed_mouth(seen.version, seen.tick).unwrap().blasts, 3);
    for (blasts, mouthfuls, refill) in [(4, 2, 0), (0, 1, 30), (1, 0, 0), (0, 0, 90)] {
        let m = SeedMouth {
            blasts,
            mouthfuls,
            refill,
        };
        let shot = 1000 - u32::from(SEED_RELOAD_TICKS - refill.max(1)) * u32::from(refill > 0);
        let back = SeedMouth::unpack(m.pack(), shot, 1000);
        assert_eq!((back.blasts, back.mouthfuls), (blasts, mouthfuls));
        assert_eq!(back.refill > 0, refill > 0);
    }
    assert!(encode(&seen).len() <= 1023);
    // Older rules keep the byte for the Zap and the egg.
    assert_eq!(rival.seed_mouth(BRAWL_VERSION - 1, seen.tick), None);
}

#[test]
fn the_v69_shotgun_still_flies_its_grain() {
    let schema = BRAWL_VERSION - 1;
    assert_eq!(Balance::at(schema).ammo(Weapon::Seed), 12);
    let mut g = shotgun_duel(schema, 3.);
    hold_fire_at_rival(&mut g);
    step(&mut g);
    // No pellet has landed yet: ten grains are in the air.
    assert_eq!(g.rider(2).unwrap().hp, 100);
    let grain = || {
        g.field
            .objects
            .iter()
            .filter(|o| o.kind == ObjectKind::Seed)
            .count()
    };
    assert_eq!(grain(), 10);
    assert_eq!(g.rider(1).unwrap().recharge, Weapon::Seed.refire_ticks());
    for _ in 0..4 {
        g.seats.get_mut(&1).unwrap().last.buttons = 0;
        step(&mut g);
    }
    let hurt = 100 - g.rider(2).unwrap().hp;
    assert!(hurt > 0 && hurt % 9 == 0, "{hurt}");
}
