//! The newcomer's fields: the mixed field and Basic training's Rookie.
use super::*;
use fray_session::authority::Time;

#[test]
fn a_mixed_field_takes_turns_rookie_first_and_plays_to_its_own_target() {
    let rules = Rules {
        bots: 5,
        difficulty: MIXED_FIELD,
        twists: Twists::STANDARD,
        ..Rules::default()
    };
    let game = Game::new(rules, 3);
    let skills: Vec<u32> = (1001..1006).map(|id| game.bot_skill(id)).collect();
    assert_eq!(skills, [0, 1, 0, 1, 0]);
    assert_eq!(game.bot_level(), Some(MIXED_LEVEL));
    // Between the Rookie and Club targets for six riders.
    let target = |level| score_target_at(BRAWL_VERSION - 1, Twists::STANDARD, 6, Some(level));
    assert!(target(0) < target(MIXED_LEVEL) && target(MIXED_LEVEL) < target(1));
    assert_eq!(target(MIXED_LEVEL), 17);
    assert_eq!(
        score_target_at(COOP_XL_VERSION, Twists::STANDARD, 6, Some(MIXED_LEVEL)),
        13
    );
    // The three levels are untouched.
    for d in 0..=2u8 {
        let game = Game::new(
            Rules {
                bots: 3,
                difficulty: d,
                ..rules
            },
            3,
        );
        assert!((1001..1004).all(|id| game.bot_skill(id) == u32::from(d)));
        assert_eq!(game.bot_level(), Some(d));
    }
    // A course keeps reading its byte as before.
    assert_eq!(field_level(ArenaId::GorgeRun, MIXED_FIELD), 2);
}

#[test]
fn the_trainer_trots_never_pecks_jousts_or_grabs_and_spares_a_rider_on_foot() {
    let rules = Rules {
        bots: 1,
        difficulty: TRAINER,
        twists: Twists(Twists::STANDARD.0 | Twists::JOUST),
        ..Rules::default()
    };
    // Seed 9 started the player behind the infield wall from the trainer
    // once v59 turned starts down the straights: a player who never moves
    // stays out of its sight (seeds 3 and 9 of 1–12). The flow test covers a
    // newcomer who rides.
    let mut game = Game::new(rules, 7);
    let seat = game.start_seat(1, false);
    game.seats.insert(1, seat);
    let (mut top, mut fired, mut mounted) = (0f32, 0, 0);
    for tick in 1..=4800 {
        game.tick(Time::at_tick(tick, HZ).unwrap()).unwrap();
        let bot = game.rider(1001).unwrap();
        if bot.kit.foot_ticks == 0 && bot.dead == 0 {
            mounted += 1;
            top = top.max(bot.speed());
        }
        let last = game.seats[&1001].last;
        assert_eq!(last.buttons & (MELEE | USE | JUMP), 0, "tick {tick}");
        if last.buttons & FIRE != 0 {
            fired += 1;
            let player = game.rider(1).unwrap();
            assert_eq!(player.kit.foot_ticks, 0, "tick {tick}");
        }
        assert!(!game.couched(1001));
    }
    assert!(mounted > 2000, "{mounted}");
    assert!(top < SpeedBand::GALLOP, "top {top}");
    assert!(fired > 0 && fired < mounted / 2, "{fired} of {mounted}");
}

#[test]
fn a_club_heavy_field_runs_club_club_rookie_and_plays_to_the_club_target() {
    let rules = Rules {
        bots: 6,
        difficulty: MIXED_HEAVY,
        twists: Twists::STANDARD,
        ..Rules::default()
    };
    let game = Game::new(rules, 3);
    let skills: Vec<u32> = (1001..1007).map(|id| game.bot_skill(id)).collect();
    assert_eq!(skills, [1, 1, 0, 1, 1, 0]);
    assert_eq!(game.bot_level(), Some(1));
    assert_eq!(field_level(ArenaId::GorgeRun, MIXED_HEAVY), 2);
    for (step, &(bots, difficulty)) in RIDE_RAMP.iter().enumerate() {
        let matchplay = Game::new(
            Rules {
                bots,
                difficulty,
                ..rules
            },
            3,
        );
        let clubs = (1001..1001 + u64::from(bots))
            .filter(|id| matchplay.bot_skill(*id) == 1)
            .count();
        assert_eq!(clubs, if step + 1 == RIDE_RAMP.len() { 7 } else { step });
    }
    // The ramp never drops a bot on the way up.
    for pair in RIDE_RAMP.windows(2) {
        assert!(pair[1].0 >= pair[0].0, "{pair:?}");
    }
}
