//! King of the Cake: pickup, drops, immunity, resets, scoring and limits.
use super::*;
use authority::Authority;

fn step(g: &mut Game) {
    let time = Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
    g.tick(time).unwrap();
}
fn cake_rules(map: ArenaId) -> Rules {
    Rules {
        map,
        bots: 0,
        seats: 16,
        mode: Mode::Cake,
        ..Rules::default()
    }
}
/// A cake match with two idle riders, 1 and 2, parked away from the cake.
fn duel(map: ArenaId) -> Game {
    let mut g = Game::new(cake_rules(map), 11).past_opening();
    for id in [1, 2] {
        let seat = g.start_seat(id, false);
        g.seats.insert(id, seat);
    }
    park(&mut g, 1, Vec3::new(-30., 0., 80.));
    park(&mut g, 2, Vec3::new(30., 0., 80.));
    g
}
fn park(g: &mut Game, id: u64, at: Vec3) {
    let floor = g
        .rules
        .map
        .trace(at + Vec3::Y * 3., Vec3::NEG_Y * 20., 0., 0.)
        .map_or(at, |(t, _)| at + Vec3::Y * (3. - 20. * t + 0.01));
    let seat = g.seats.get_mut(&id).unwrap();
    seat.r.pos = floor;
    seat.r.vel = Vec3::ZERO;
    seat.last = Input {
        yaw: seat.r.yaw,
        ..Input::default()
    };
}
fn cake(g: &Game) -> CakeView {
    g.cake_view().expect("a cake match")
}
fn kinds(g: &Game) -> Vec<CakeEventKind> {
    cake(g).events.iter().map(|e| e.kind).collect()
}
/// Rider 1 takes the cake from its spawn point.
fn taken(map: ArenaId) -> Game {
    let mut g = duel(map);
    let at = cake(&g).pos;
    park(&mut g, 1, at);
    step(&mut g);
    assert_eq!(cake(&g).carrier, Some(1));
    g
}

#[test]
fn the_mode_needs_v40_and_survives_a_checkpoint() {
    let rules = Rules {
        bots: 7,
        ..cake_rules(ArenaId::Thornwatch)
    };
    assert!(Game::from_recorded_rules(rules, 3, 39).is_err());
    assert!(
        Game::from_recorded_rules(
            Rules {
                practice: true,
                ..rules
            },
            3,
            VERSION
        )
        .is_err()
    );
    let mut g = Game::from_recorded_rules(rules, 3, VERSION).unwrap();
    for _ in 0..600 {
        step(&mut g);
    }
    let restored = Game::restore(&encode(&rules), &g.checkpoint().unwrap()).unwrap();
    assert_eq!(restored.rules(), rules);
    assert_eq!(restored.state_hash().unwrap(), g.state_hash().unwrap());
    // A v40 free-for-all game carries no cake and round-trips too.
    let mut ffa = Game::new(Rules::default(), 3);
    step(&mut ffa);
    assert!(ffa.cake_view().is_none());
    let back = Game::restore(&encode(&Rules::default()), &ffa.checkpoint().unwrap()).unwrap();
    assert_eq!(back.state_hash().unwrap(), ffa.state_hash().unwrap());
}

#[test]
fn every_spawn_point_is_open_level_floor() {
    for map in ArenaId::ALL {
        for (index, at) in cake_spawns(map).into_iter().enumerate() {
            let floor = cake::Cake::new(map, index as u64).pos;
            assert!(floor.y.abs() < 1., "{map:?} {index}: floor at {floor}");
            for k in 0..8 {
                let angle = k as f32 * std::f32::consts::FRAC_PI_4;
                let dir = Vec3::new(libm::sinf(angle), 0., libm::cosf(angle));
                assert!(
                    map.trace(floor + Vec3::Y * 0.4, dir * 6., RADIUS, 1.6)
                        .is_none(),
                    "{map:?} {index} at {at}: wall within 6 m"
                );
            }
        }
    }
}

#[test]
fn touching_takes_the_cake_and_an_unseat_drops_it_where_the_carrier_fell() {
    let mut g = taken(ArenaId::Coop);
    assert_eq!(kinds(&g), [CakeEventKind::Take]);
    // The carrier rides on with it.
    park(&mut g, 1, Vec3::new(10., 0., -42.));
    step(&mut g);
    assert!(cake(&g).pos.distance(g.rider(1).unwrap().pos) < 0.01);
    // Rider 2 unseats the carrier.
    let at = g.rider(1).unwrap().pos;
    g.damage(2, 1, 200, false, Weapon::Laser, at + Vec3::X, false);
    let record = *g.kill_records().last().unwrap();
    assert!(record.has(kill_flags::UNSEAT) && record.has(kill_flags::CAKE));
    step(&mut g);
    let view = cake(&g);
    assert_eq!(view.carrier, None);
    assert!(!view.on_spawn);
    assert!(view.pos.with_y(0.).distance(at.with_y(0.)) < 0.5);
    assert_eq!(kinds(&g), [CakeEventKind::Take, CakeEventKind::Drop]);
    assert_eq!(view.immune, Some(1));
    // A jockey on foot takes it too, and a frag drops it.
    let mut g = duel(ArenaId::RedGorge);
    g.seats.get_mut(&1).unwrap().r.kit.foot_ticks = 40;
    let at = cake(&g).pos;
    park(&mut g, 1, at);
    step(&mut g);
    assert_eq!(cake(&g).carrier, Some(1), "taken on foot");
    step(&mut g);
    assert_eq!(cake(&g).carrier, Some(1), "held on foot");
    let at = g.rider(1).unwrap().pos;
    g.damage(2, 1, 200, false, Weapon::Laser, at + Vec3::X, false);
    assert!(g.rider(1).unwrap().dead > 0);
    let record = *g.kill_records().last().unwrap();
    assert!(record.is_frag() && record.has(kill_flags::CAKE));
    step(&mut g);
    assert_eq!(cake(&g).carrier, None);
    assert_eq!(
        crate::medals(&g.kill_records().copied().collect::<Vec<_>>(), 2)
            .iter()
            .filter(|m| m.medal == Medal::CakeThief)
            .count(),
        1
    );
}

#[test]
fn the_dropper_waits_a_second_and_a_half_but_anyone_else_may_take_it() {
    let mut g = taken(ArenaId::Thornwatch);
    let at = g.rider(1).unwrap().pos;
    g.damage(2, 1, 200, false, Weapon::Laser, at + Vec3::X, false);
    step(&mut g);
    let dropped = g.tick_no;
    let loose = cake(&g).pos;
    // The dropper stands on the cake for the whole immunity.
    while g.tick_no < dropped + CAKE_IMMUNITY_TICKS - 1 {
        park(&mut g, 1, loose);
        step(&mut g);
        assert_eq!(cake(&g).carrier, None, "tick {}", g.tick_no);
    }
    park(&mut g, 1, loose);
    step(&mut g);
    assert_eq!(cake(&g).carrier, Some(1));
    assert_eq!(*kinds(&g).last().unwrap(), CakeEventKind::Recover);
    // Another rider may take it at once.
    let mut g = taken(ArenaId::Thornwatch);
    let at = g.rider(1).unwrap().pos;
    g.damage(2, 1, 200, false, Weapon::Laser, at + Vec3::X, false);
    step(&mut g);
    let loose = cake(&g).pos;
    park(&mut g, 1, loose - Vec3::X);
    park(&mut g, 2, loose + Vec3::X);
    step(&mut g);
    assert_eq!(cake(&g).carrier, Some(2));
    assert_eq!(*kinds(&g).last().unwrap(), CakeEventKind::Steal);
    assert_eq!(cake(&g).changes, 2);
}

#[test]
fn a_loose_cake_resets_to_the_next_spawn_after_five_seconds() {
    let mut g = taken(ArenaId::Coop);
    let first = g.cake_state().unwrap().spawn;
    park(&mut g, 1, Vec3::new(10., 0., -42.));
    step(&mut g);
    let at = g.rider(1).unwrap().pos;
    g.damage(2, 1, 200, false, Weapon::Laser, at + Vec3::X, false);
    step(&mut g);
    let dropped = g.tick_no;
    park(&mut g, 1, Vec3::new(-30., 0., 80.));
    assert_eq!(cake_reset_ticks(VERSION), 5 * HZ);
    while g.tick_no < dropped + cake_reset_ticks(VERSION) - 1 {
        step(&mut g);
        assert!(!cake(&g).on_spawn, "tick {}", g.tick_no);
    }
    assert_eq!(cake(&g).reset_in, 1);
    step(&mut g);
    let view = cake(&g);
    assert!(view.on_spawn);
    assert_eq!(view.carrier, None);
    let next = (first + 1) % 3;
    assert_eq!(g.cake_state().unwrap().spawn, next);
    let spawn = cake_spawns(ArenaId::Coop)[usize::from(next)];
    assert!(view.pos.with_y(0.).distance(spawn.with_y(0.)) < 0.01);
    assert_eq!(*kinds(&g).last().unwrap(), CakeEventKind::Reset);
    // The dropper may take a reset cake at once.
    park(&mut g, 1, view.pos);
    step(&mut g);
    assert_eq!(cake(&g).carrier, Some(1));
}

#[test]
fn spawn_protection_blocks_a_pickup() {
    let mut g = duel(ArenaId::RedGorge);
    for _ in 0..10 {
        step(&mut g);
    }
    let at = cake(&g).pos;
    park(&mut g, 1, at);
    // Just respawned, and not yet fired: shielded for two seconds.
    let tick = g.tick_no;
    g.seats.get_mut(&1).unwrap().r.spawn_tick = tick;
    while spawn_shield_left(&g.rider(1).unwrap(), g.tick_no + 1) > 0 {
        park(&mut g, 1, at);
        step(&mut g);
        assert_eq!(cake(&g).carrier, None, "tick {}", g.tick_no);
    }
    park(&mut g, 1, at);
    step(&mut g);
    assert_eq!(cake(&g).carrier, Some(1));
}

#[test]
fn the_carrier_keeps_movement_flags_when_equipment_is_locked() {
    let mut g = taken(ArenaId::Coop);
    let flags = ANALOG_MOVEMENT | ARENA_MOVEMENT;
    let input = Input {
        slot: flags | 2,
        ..Input::default()
    };
    let (input, edge) = g.restrain_carrier(1, input, CYCLE | FIRE);
    assert_eq!(input.slot, flags | 1);
    assert_eq!(input.equipment_slot(), 1);
    assert_eq!(edge, FIRE);
}

#[test]
fn the_carrier_fires_only_the_starter() {
    let mut g = taken(ArenaId::Coop);
    let full = Balance::current().ammo(Weapon::Egg);
    {
        let r = &mut g.seats.get_mut(&1).unwrap().r;
        r.kit.slots[0] = Slot {
            weapon: Weapon::Egg,
            ammo: full,
        };
        r.kit.selected = 1;
    }
    // Hold fire with the egg slot chosen.
    let seat = g.seats.get_mut(&1).unwrap();
    seat.last = Input {
        seq: 1,
        view: 0,
        yaw: seat.r.yaw,
        slot: 2,
        buttons: FIRE,
        ..Input::default()
    };
    let lasers = g.shots[Weapon::Laser as usize];
    for _ in 0..90 {
        let seat = g.seats.get_mut(&1).unwrap();
        seat.last.seq += 1;
        seat.last.view = g.tick_no;
        step(&mut g);
        let r = g.rider(1).unwrap();
        assert_eq!(r.kit.selected, 0);
        assert_eq!(r.kit.slots[0].ammo, full);
    }
    assert!(
        !g.field.objects.iter().any(|o| o.kind == ObjectKind::Egg),
        "no egg left the carrier"
    );
    assert_eq!(g.rider(1).unwrap().kit.last_weapon, Weapon::Laser);
    let _ = lasers;
    // Cycling can't reach the pickup either.
    let seat = g.seats.get_mut(&1).unwrap();
    seat.last.buttons = CYCLE;
    step(&mut g);
    assert_eq!(g.rider(1).unwrap().kit.selected, 0);
}

#[test]
fn the_carrier_scores_one_point_per_second_counted_in_ticks() {
    let mut g = taken(ArenaId::Thornwatch);
    // The pickup tick counts.
    assert_eq!(g.cake_ticks(1), 1);
    for n in 2..=150 {
        step(&mut g);
        assert_eq!(g.cake_ticks(1), n);
    }
    assert_eq!(cake(&g).points(1), 2);
    assert_eq!(cake(&g).streak, 150);
    assert_eq!(g.cake_ticks(2), 0);
    // Frags score nothing towards the cake and never end the match.
    g.seats.get_mut(&2).unwrap().r.score = FRAG_LIMIT + 5;
    step(&mut g);
    assert!(g.outcome().is_none());
    assert_eq!(g.cake_ticks(2), 0);
    // The target's last second wins: 45 points for this two-rider field.
    assert_eq!(g.cake_target_ticks(), 45 * HZ);
    g.seats.get_mut(&1).unwrap().cake.as_mut().unwrap().held = g.cake_target_ticks() - 2;
    step(&mut g);
    assert!(g.outcome().is_none());
    step(&mut g);
    assert_eq!(g.outcome(), Some(1));
}

#[test]
fn the_carrier_never_rides_past_the_cap() {
    let mut g = taken(ArenaId::Coop);
    // A blast, a spring or a surf bank hands the carrier 40 m/s.
    g.seats.get_mut(&1).unwrap().r.vel = Vec3::new(40., 0., 0.);
    step(&mut g);
    let held = g.rider(1).unwrap().speed();
    assert!(
        (CAKE_SPEED_CAP - 0.5..=CAKE_SPEED_CAP + 1e-3).contains(&held),
        "{held}: held to the cap, not stopped"
    );
    // Full gallop for five seconds.
    let seat = g.seats.get_mut(&1).unwrap();
    seat.r.pos = Vec3::new(0., seat.r.pos.y, -42.);
    seat.last = Input {
        forward: 127,
        yaw: 16384,
        ..Input::default()
    };
    let mut fastest: f32 = 0.;
    let mut previous = g.rider(1).unwrap().pos;
    for _ in 0..300 {
        step(&mut g);
        if g.cake_view().unwrap().carrier != Some(1) {
            break;
        }
        let r = g.rider(1).unwrap();
        fastest = fastest.max(r.speed());
        let moved = (r.pos - previous).with_y(0.).length() * HZ as f32;
        assert!(
            moved <= CAKE_SPEED_CAP + 0.05,
            "{moved} m/s over the ground"
        );
        previous = r.pos;
    }
    assert!(fastest <= CAKE_SPEED_CAP + 1e-3, "{fastest}");
    assert!(
        fastest > GALLOP_SPEED - 3.,
        "{fastest}: the carrier still gallops"
    );
}

#[test]
fn the_time_limit_decides_on_held_ticks_and_names_one_rider_in_a_draw() {
    let mut g = duel(ArenaId::Coop);
    g.started = Some(0);
    g.seats.get_mut(&1).unwrap().cake.as_mut().unwrap().held = 600;
    g.seats.get_mut(&2).unwrap().cake.as_mut().unwrap().held = 900;
    g.seats.get_mut(&1).unwrap().r.score = 9;
    g.tick_no = MATCH_TICKS - 1;
    step(&mut g);
    assert_eq!(g.outcome(), Some(2));
    let mut g = duel(ArenaId::Coop);
    g.started = Some(0);
    for id in [1, 2] {
        g.seats.get_mut(&id).unwrap().cake.as_mut().unwrap().held = 600;
    }
    g.seats.get_mut(&2).unwrap().r.score = 3;
    g.tick_no = MATCH_TICKS - 1;
    step(&mut g);
    // Level on the cake: frags break the tie for the named rider.
    assert_eq!(g.outcome(), Some(2));
}

#[test]
fn a_carrier_who_leaves_drops_the_cake() {
    let mut g = taken(ArenaId::RedGorge);
    let at = g.rider(1).unwrap().pos;
    let time = Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
    g.on_event(
        time,
        Event::Left {
            player: PlayerId(1),
            reason: String::new(),
        },
    )
    .unwrap();
    step(&mut g);
    let view = cake(&g);
    assert_eq!(view.carrier, None);
    assert!(view.pos.with_y(0.).distance(at.with_y(0.)) < 0.5);
}

#[test]
fn the_cake_target_shrinks_with_the_field_from_v41_only() {
    // v40 recordings keep their 90-point target and eight-second reset.
    for riders in [2, 8, 16] {
        assert_eq!(cake_target_points(CAKE_VERSION, riders), 90);
    }
    assert_eq!(cake_reset_ticks(CAKE_VERSION), 8 * HZ);
    let points = |n| cake_target_points(CAKE_PACING_VERSION, n);
    assert_eq!(
        [1, 2, 4, 5, 6, 8, 10, 12, 16, 128].map(points),
        [45, 45, 45, 40, 40, 35, 30, 25, 25, 25]
    );
    assert_eq!(cake_target_ticks(CAKE_PACING_VERSION, 8), 35 * HZ);
}
