//! Team Frag: rules, versioning and bot discipline.
use super::*;
use authority::Authority;

fn step(g: &mut Game) {
    let time = Time::at_tick(g.tick_no as u64 + 1, HZ).unwrap();
    g.tick(time).unwrap();
}
fn teams(map: ArenaId, bots: u8, difficulty: u8) -> Rules {
    Rules {
        map,
        bots,
        seats: 16,
        difficulty,
        mode: Mode::Teams,
        ..Rules::default()
    }
}

#[test]
fn the_team_target_scales_with_small_fields() {
    assert_eq!(team_frag_target(2), 20);
    assert_eq!(team_frag_target(8), 24);
    assert_eq!(team_frag_target(12), 36);
    assert_eq!(team_frag_target(16), 48);
    assert_eq!(team_frag_target(40), 50);
}

#[test]
fn teams_split_evenly_and_the_skirmish_player_rides_for_mint() {
    for bots in 1..=15 {
        let mut g = Game::new(teams(ArenaId::Coop, bots, 1), 5);
        let time = Time::at_tick(1, HZ).unwrap();
        g.on_event(
            time,
            Event::Joined(Player {
                id: PlayerId(1),
                identity: None,
                metadata: vec![],
            }),
        )
        .unwrap();
        assert_eq!(g.team(1), Some(Team::Mint), "{bots} bots");
        let mint = g.scores().filter(|e| e.team() == Some(Team::Mint)).count();
        let copper = g
            .scores()
            .filter(|e| e.team() == Some(Team::Copper))
            .count();
        assert!(mint.abs_diff(copper) <= 1, "{bots} bots: {mint} v {copper}");
    }
}

#[test]
fn the_mode_needs_v38_and_survives_a_checkpoint() {
    let rules = teams(ArenaId::RedGorge, 8, 1);
    assert!(Game::from_recorded_rules(rules, 3, 37).is_err());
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
    for _ in 0..30 {
        step(&mut g);
    }
    let restored = Game::restore(&encode(&rules), &g.checkpoint().unwrap()).unwrap();
    assert_eq!(restored.rules(), rules);
    assert_eq!(restored.state_hash().unwrap(), g.state_hash().unwrap());
    assert!(Game::restore(&encode(&Rules::default()), &g.checkpoint().unwrap()).is_err());
    // A v38 free-for-all game round-trips too.
    let mut ffa = Game::new(Rules::default(), 3);
    step(&mut ffa);
    let back = Game::restore(&encode(&Rules::default()), &ffa.checkpoint().unwrap()).unwrap();
    assert_eq!(back.mode(), Mode::FreeForAll);
    assert!(ffa.scores().all(|e| e.team().is_none()));
}

#[test]
fn a_teammate_cannot_hurt_unseat_or_frag() {
    let mut g = Game::new(teams(ArenaId::Coop, 4, 1), 7).past_opening();
    step(&mut g);
    let ids: Vec<u64> = g.seats.keys().copied().collect();
    let shooter = ids[0];
    let mate = *ids.iter().find(|&&id| g.allies(shooter, id)).unwrap();
    let rival = *ids
        .iter()
        .find(|&&id| id != shooter && !g.allies(shooter, id))
        .unwrap();
    for (target, hurt) in [(mate, false), (rival, true)] {
        let eye = Vec3::new(0., 3., -20.);
        let body = eye + Vec3::Z * 2.;
        for (id, pos) in [
            (shooter, eye - Vec3::Y * 1.5),
            (target, body - Vec3::Y * 1.5),
        ] {
            let seat = g.seats.get_mut(&id).unwrap();
            seat.r.pos = pos;
            seat.r.vel = Vec3::ZERO;
            seat.r.hp = 100;
            seat.r.kit.foot_ticks = 0;
        }
        g.history.push_back((
            g.tick_no,
            g.seats
                .iter()
                .filter(|(_, s)| s.r.hp > 0)
                .map(|(&id, s)| weapons::hit_body(id, s.r))
                .collect(),
        ));
        for weapon in [Weapon::Peck, Weapon::Egg] {
            g.shoot(weapons::Shot {
                id: shooter,
                eye,
                dir: Vec3::Z,
                velocity: Vec3::Z * 30.,
                weapon,
                damage: 80,
                view: g.tick_no,
                charge: 0,
            });
        }
        // The egg bursts on the body within a few ticks.
        for _ in 0..6 {
            g.advance_field();
        }
        let r = g.rider(target).unwrap();
        assert_eq!(r.hp < 100, hurt, "target {target}");
        assert_eq!(r.kit.foot_ticks > 0 || r.hp == 0, hurt);
    }
    assert!(g.team_audit().blocked >= 2);
}

/// Acceptance: 4v4 bot matches on every arena finish on the team target or
/// the clock, with no damage between teammates and no bot shot at one.
#[test]
fn bot_team_matches_finish_without_friendly_fire() {
    let mut shots = 0;
    // One seed an arena, in the order they are offered.
    const SEEDS: [u64; 10] = [523, 617, 733, 811, 907, 1013, 1109, 1201, 1307, 1409];
    const { assert!(ArenaId::ALL.len() <= SEEDS.len()) };
    for (map, seed) in ArenaId::ALL.into_iter().zip(SEEDS) {
        for difficulty in [1u8, 2] {
            let mut g = Game::new(teams(map, 8, difficulty), seed + u64::from(difficulty));
            let target = g.team_target().unwrap();
            assert_eq!(target, 24);
            while g.outcome().is_none() && g.tick_no <= MATCH_TICKS + 1 {
                step(&mut g);
                for &(attacker, victim) in &g.team_audit().hits {
                    assert!(
                        !g.allies(attacker, victim),
                        "{map:?}: {attacker} hit teammate {victim} at {}",
                        g.tick_no
                    );
                }
            }
            let winner = g.outcome().expect("match ends");
            let (mint, copper) = g.team_scores();
            let on_target = mint.max(copper) >= i32::from(target);
            let on_time = g.tick_no >= MATCH_TICKS;
            assert!(on_target || on_time, "{map:?} {mint}-{copper}");
            if mint != copper {
                let leader = if mint > copper {
                    Team::Mint
                } else {
                    Team::Copper
                };
                assert_eq!(g.team(winner), Some(leader));
            }
            let audit = g.team_audit();
            assert_eq!(
                audit.bot_shots_at_teammates, 0,
                "{map:?} difficulty {difficulty}: {audit:?}"
            );
            shots += audit.bot_shots;
            println!(
                "{map:?} skill {difficulty}: Mint {mint} - {copper} Copper at tick {}, {} bot shots, {} friendly hits blocked",
                g.tick_no, audit.bot_shots, audit.blocked
            );
        }
    }
    assert!(shots > 1000);
}

/// Three riders on one line: a bot, a rival `rival_at` metres ahead and a
/// teammate `mate_at` metres ahead. Returns the bot's input and the game.
fn line_up(rival_at: f32, mate_at: f32) -> (Input, Game, u64, u64) {
    let mut g = Game::new(teams(ArenaId::Coop, 3, 1), 7);
    step(&mut g);
    // After the v43 opening shield.
    g.tick_no = 31 + SPAWN_SHIELD_TICKS;
    let bot = 1001;
    let mate = *g.seats.keys().find(|&&id| g.allies(bot, id)).unwrap();
    let rival = *g
        .seats
        .keys()
        .find(|&&id| id != bot && !g.allies(bot, id))
        .unwrap();
    let base = Vec3::new(0., 1.5, -20.);
    for (id, pos) in [
        (bot, base),
        (rival, base + Vec3::Z * rival_at),
        (mate, base + Vec3::Z * mate_at),
    ] {
        let seat = g.seats.get_mut(&id).unwrap();
        seat.r.pos = pos;
        seat.r.vel = Vec3::ZERO;
        seat.r.yaw = 0;
        seat.r.hp = 100;
        seat.r.kit.foot_ticks = 0;
    }
    let mut seat = g.seats[&bot].clone();
    seat.mind = brains::Mind::sighted(rival, g.seats[&rival].r.eye(), g.tick_no);
    seat.sight = Some(brains::Sight::ready(rival));
    let eye = seat.r.eye();
    assert!(!g.rules.map.occluded(eye, g.seats[&mate].r.eye()));
    let (input, _) = g.think(bot, &seat);
    (input, g, bot, mate)
}

#[test]
fn a_bot_fires_at_a_rival_standing_in_front_of_its_teammate() {
    // The rival at 5 m is nearer than the teammate at 12 m: its body takes the shot.
    let (input, g, bot, _) = line_up(5., 12.);
    assert_ne!(input.buttons & (FIRE | MELEE), 0);
    let seat = &g.seats[&bot];
    let target = Some(seat.r.eye() + Vec3::Z * 5.);
    // The audit's rule agrees: no teammate is in the way.
    assert!(!g.ally_in_line(bot, seat.r.eye(), Vec3::Z, target, 20., 0.));
    // With the teammate in front of the rival the bot holds fire, and the
    // audit would count a shot through the teammate.
    let (input, g, bot, _) = line_up(12., 5.);
    assert_eq!(input.buttons & (FIRE | MELEE), 0);
    let eye = g.seats[&bot].r.eye();
    assert!(g.ally_in_line(bot, eye, Vec3::Z, Some(eye + Vec3::Z * 12.), 20., 0.));
}

#[test]
fn a_teammates_shot_or_egg_never_startles_a_teammates_ostrich() {
    for (mates, spooked) in [(true, false), (false, true)] {
        let mut g = Game::new(teams(ArenaId::Coop, 4, 1), 7);
        step(&mut g);
        let shooter = 1001;
        let owner = *g
            .seats
            .keys()
            .find(|&&id| id != shooter && g.allies(shooter, id) == mates)
            .unwrap();
        let eye = Vec3::new(0., 3., -20.);
        let at = eye + Vec3::Z * 6. - Vec3::Y * 1.5;
        g.seats.get_mut(&shooter).unwrap().r.pos = eye - Vec3::Y * 1.5;
        g.field
            .add(weapons::object(ObjectKind::Bird, owner, at, Vec3::ZERO, 0));
        let bird = g.field.serial;
        let ammo = |g: &Game| g.field.objects.iter().find(|o| o.id == bird).unwrap().ammo;
        g.history.push_back((g.tick_no, Vec::new()));
        g.shoot(weapons::Shot {
            id: shooter,
            eye,
            dir: Vec3::Z,
            velocity: Vec3::ZERO,
            weapon: Weapon::Laser,
            damage: 10,
            view: g.tick_no,
            charge: 0,
        });
        assert_eq!(ammo(&g) > 0, spooked, "laser, teammates {mates}");
        if let Some(o) = g.field.objects.iter_mut().find(|o| o.id == bird) {
            o.ammo = 0;
        }
        // An egg bursting beside the ostrich.
        g.field.add(weapons::object(
            ObjectKind::Egg,
            shooter,
            at + Vec3::Y * 1.5 + Vec3::X * 0.5,
            Vec3::NEG_Y * 30.,
            g.tick_no + 1,
        ));
        g.advance_field();
        assert_eq!(ammo(&g) > 0, spooked, "egg, teammates {mates}");
    }
}

#[test]
fn the_free_for_all_target_follows_the_field_from_v42_only() {
    for riders in [2, 4, 8, 16] {
        assert_eq!(frag_target(FRAG_TARGET_VERSION - 1, riders), FRAG_LIMIT);
    }
    assert_eq!(
        [2, 3, 4, 5, 6, 7, 8, 16].map(|n| frag_target(FRAG_TARGET_VERSION, n)),
        [7, 10, 13, 17, 20, 23, 25, 25]
    );
    // A duel ends on its seventh frag in v42; a v41 recording plays on to 25.
    for (schema, ends) in [
        (FRAG_TARGET_VERSION, true),
        (FRAG_TARGET_VERSION - 1, false),
    ] {
        let rules = Rules {
            bots: 2,
            seats: 2,
            ..Rules::default()
        };
        let mut g = Game::from_recorded_rules(rules, 7, schema).unwrap();
        g.tick(Time::at_tick(1, HZ).unwrap()).unwrap();
        let id = *g.seats.keys().next().unwrap();
        g.seats.get_mut(&id).unwrap().r.score = 7;
        g.tick(Time::at_tick(2, HZ).unwrap()).unwrap();
        assert_eq!(g.outcome().is_some(), ends, "v{schema}");
    }
}

#[test]
fn from_v43_every_rider_opens_shielded_until_two_seconds_or_their_first_shot() {
    for schema in [42, OPENING_VERSION] {
        let rules = Rules {
            bots: 3,
            ..Rules::default()
        };
        let mut g = Game::from_recorded_rules(rules, 9, schema).unwrap();
        step(&mut g);
        let opened = schema >= OPENING_VERSION;
        for id in 1001..=1003 {
            assert_eq!(g.shielded_id(id), opened, "v{schema} {id}");
        }
        if opened {
            g.seats.get_mut(&1001).unwrap().r.shot = g.tick_no;
            assert!(!g.shielded_id(1001), "firing ends the opening shield");
            g.tick_no = SPAWN_SHIELD_TICKS;
            assert!(!g.shielded_id(1002), "the shield lasts two seconds");
        }
    }
}

#[test]
fn from_v43_team_frag_opens_on_opposite_halves_heading_around_the_arena() {
    for map in [ArenaId::RedGorge, ArenaId::Thornwatch] {
        let g = Game::new(teams(map, 8, 1), 3);
        for (&id, seat) in &g.seats {
            let mint = g.team(id) == Some(Team::Mint);
            assert!(
                if mint {
                    seat.r.pos.z < 0.
                } else {
                    seat.r.pos.z > 0.
                },
                "{map:?} {id} at {}",
                seat.r.pos
            );
        }
        let legacy = Game::from_recorded_rules(teams(map, 8, 1), 3, 42).unwrap();
        assert!(
            legacy
                .seats
                .iter()
                .any(|(&id, s)| (legacy.team(id) == Some(Team::Mint)) != (s.r.pos.z < 0.)),
            "v42 keeps the mixed slots"
        );
    }
    // In a free-for-all nobody opens heading at the middle of the arena.
    let g = Game::new(
        Rules {
            map: ArenaId::RedGorge,
            bots: 8,
            ..Rules::default()
        },
        3,
    );
    for seat in g.seats.values() {
        let inward = -seat.r.pos.with_y(0.).normalize();
        assert!(seat.r.vel.normalize().dot(inward) < 0.9, "{}", seat.r.pos);
    }
}

#[test]
fn from_v43_the_coop_grid_bots_start_on_the_far_straight() {
    let rules = Rules {
        bots: 7,
        ..Rules::default()
    };
    for (schema, far) in [(42, false), (OPENING_VERSION, true)] {
        let g = Game::from_recorded_rules(rules, 5, schema).unwrap();
        for id in 1001..=1003 {
            let r = g.seats[&id].r;
            assert_eq!(
                r.pos.x < 0. && r.pos.z > 0.,
                far,
                "v{schema} {id} {}",
                r.pos
            );
        }
    }
}
