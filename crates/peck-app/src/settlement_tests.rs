use super::*;
use crate::progression::{PlayMode, ScoreUnit};

#[test]
fn results_and_replay_award_once_across_modes() -> Result<()> {
    isolated("results_and_replay_award_once_across_modes", local_results)
}

#[test]
fn lan_result_in_relays_survives_the_next_lobby() -> Result<()> {
    isolated("lan_result_in_relays_survives_the_next_lobby", lan_result)
}

#[test]
fn real_matches_in_every_mode_survive_a_restart() -> Result<()> {
    isolated("real_matches_in_every_mode_survive_a_restart", real_matches)
}

#[test]
fn a_persistent_write_failure_keeps_one_award_until_the_disk_recovers() -> Result<()> {
    isolated(
        "a_persistent_write_failure_keeps_one_award_until_the_disk_recovers",
        persistent_write_failure,
    )
}

fn isolated(name: &str, check: fn(&mut GameApp) -> Result<()>) -> Result<()> {
    // GameApp saves through PECK_DATA_DIR. Isolate it from the profile and
    // the other desktop tests without changing this process's environment.
    const CHILD: &str = "PECK_SETTLEMENT_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let dir = std::env::temp_dir().join(format!(
            "peck-settlement-{}-{}",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)?
                .as_nanos()
        ));
        std::fs::create_dir(&dir)?;
        let result = std::process::Command::new(std::env::current_exe()?)
            .args([
                "--exact",
                &format!("settlement_tests::{name}"),
                "--nocapture",
                "--include-ignored",
            ])
            .env(CHILD, "1")
            .env("PECK_DATA_DIR", &dir)
            .env("PECK_FAKE_SIGNET", "")
            .env_remove("PECK_INPUT_SCRIPT")
            .env_remove("PECK_QA_SPEED")
            .status();
        std::fs::remove_dir_all(dir)?;
        assert!(result?.success());
        return Ok(());
    }

    let mut app = GameApp::new();
    app.account = account::Account::with_fake_network(
        &data_dir(),
        decented_signet::relay::FakeNetwork::new(),
        None,
    );
    check(&mut app)
}

/// One app, many complete matches. Run without a window or network. Set
/// PECK_ENDURANCE_SECONDS for a longer run, e.g. 7200 for the two-hour check.
#[test]
#[ignore = "plays, saves and verifies full matches in an isolated profile"]
fn local_match_endurance() -> Result<()> {
    isolated("local_match_endurance", endurance)
}

fn endurance(app: &mut GameApp) -> Result<()> {
    use peck_session::{Mode, Twists};

    let seconds = std::env::var("PECK_ENDURANCE_SECONDS").map_or(Ok(0), |v| v.parse::<u64>())?;
    let start = Instant::now();
    app.settings.training.offered = true;
    app.settings.bots = 5;
    app.settings.difficulty = 1;
    app.set_page(Page::Home);
    let cases = [
        (ArenaId::CoopXl, Mode::FreeForAll, Twists::STANDARD),
        (ArenaId::Coop, Mode::Teams, Twists::STANDARD),
        (
            ArenaId::RedGorge,
            Mode::FreeForAll,
            Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
        ),
        (ArenaId::Thornwatch, Mode::Cake, Twists::default()),
        (ArenaId::Clover, Mode::FreeForAll, Twists::STANDARD),
        (ArenaId::Serpent, Mode::Teams, Twists::STANDARD),
        (ArenaId::Quarry, Mode::FreeForAll, Twists::STANDARD),
        (ArenaId::Polder, Mode::Cake, Twists::STANDARD),
        (ArenaId::Cinder, Mode::FreeForAll, Twists::STANDARD),
    ];
    let mut total_ticks = 0_u64;
    for round in 0.. {
        let (map, mode, twists) = cases[(round / 2) % cases.len()];
        let rematch = round % 2 != 0;
        if rematch {
            app.choose_quietly(Choice::Rematch)?;
        } else {
            app.settings.map = map;
            app.settings.skirmish_mode = mode;
            app.settings.twists = twists;
            if map == ArenaId::CoopXl {
                app.choose_quietly(Choice::Ride)?;
            } else {
                app.standard_ride = false;
                app.set_page(Page::SkirmishSelect);
                app.choose_quietly(Choice::Bots)?;
            }
        }
        assert_eq!(app.page, Page::Play);
        let expected_matches = app.settings.matches + 1;
        app.controls.set(0, true);
        for frame in 0..=2600 {
            app.yaw += 0.31;
            app.controls.set(4, frame % 12 == 0);
            app.controls.set(3, frame % 36 < 6);
            app.advance(0.25)?;
            if app.page == Page::Results {
                break;
            }
        }
        assert_eq!(app.page, Page::Results, "{map:?} {mode:?}");
        assert_eq!(app.settings.matches, expected_matches);
        let Some(Link::Local(local)) = &app.link else {
            panic!("missing match")
        };
        let game = &local.runner.game;
        assert_eq!(
            (game.rules().map, game.mode(), game.twists()),
            (map, mode, twists)
        );
        let ticks = game.tick_no;
        let path = local.runner.path.clone();
        let card = replay_files::read_meta(&path).ok_or("missing replay card")?;
        assert!(card.result.is_some());
        total_ticks += u64::from(ticks);

        let (saved, warning) = profile::load(&data_dir());
        assert!(warning.is_empty(), "{warning}");
        assert_eq!(saved.matches, expected_matches);
        assert_eq!(saved.progress.xp, app.settings.progress.xp);
        assert_eq!(saved.frags, app.settings.frags);
        if rematch {
            app.choose_quietly(Choice::Replay)?;
            assert_eq!(app.page, Page::Replay);
            app.advance(0.25)?;
            app.go_back()?;
            app.advance(0.)?;
            assert_eq!(app.page, Page::Home);
            assert_eq!(app.settings.matches, expected_matches);
            assert_eq!(app.settings.progress.xp, saved.progress.xp);
        }
        assert_eq!(peck_session::replay(&path)?, ticks);
        if rematch {
            replay_files::trim(&data_dir().join("records"), &[]);
        }
        let rss = std::fs::read_to_string("/proc/self/status")
            .ok()
            .and_then(|s| {
                s.lines().find_map(|line| {
                    line.strip_prefix("VmRSS:")
                        .map(str::trim)
                        .map(str::to_owned)
                })
            })
            .unwrap_or_else(|| "unavailable".to_owned());
        let elapsed = start.elapsed();
        println!(
            "match={} map={map:?} mode={mode:?} ticks={ticks} total_ticks={total_ticks} elapsed_s={:.2} rss={rss}",
            round + 1,
            elapsed.as_secs_f64()
        );
        if rematch && round + 1 >= 2 * cases.len() && elapsed.as_secs() >= seconds {
            break;
        }
    }
    Ok(())
}

fn local_results(app: &mut GameApp) -> Result<()> {
    let standard = Twists::STANDARD;
    let throws = Twists(Twists::NOBODY_DIES);
    let distance = Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN);
    for (mode, twists, play_mode, own, rival, score, unit, frags, won, tied) in [
        (
            Mode::FreeForAll,
            standard,
            PlayMode::SpeedKills,
            3,
            3,
            3,
            ScoreUnit::Frags,
            3,
            false,
            true,
        ),
        (
            Mode::Teams,
            standard,
            PlayMode::TeamFrag,
            2,
            2,
            2,
            ScoreUnit::Frags,
            2,
            false,
            true,
        ),
        (
            Mode::Cake,
            standard,
            PlayMode::Cake,
            1,
            2,
            0,
            ScoreUnit::CakePoints,
            1,
            false,
            true,
        ),
        (
            Mode::FreeForAll,
            throws,
            PlayMode::HouseRules,
            2,
            1,
            2,
            ScoreUnit::KnockOffs,
            2,
            true,
            false,
        ),
        (
            Mode::FreeForAll,
            distance,
            PlayMode::HouseRules,
            1200,
            1100,
            1200,
            ScoreUnit::Metres,
            1,
            true,
            false,
        ),
        (
            Mode::FreeForAll,
            throws,
            PlayMode::HouseRules,
            2,
            2,
            2,
            ScoreUnit::KnockOffs,
            2,
            false,
            true,
        ),
        (
            Mode::FreeForAll,
            distance,
            PlayMode::HouseRules,
            3100,
            3100,
            3100,
            ScoreUnit::Metres,
            1,
            false,
            true,
        ),
    ] {
        reset_profile(app);
        app.mode = Choice::Bots;
        app.standard_ride = twists == standard && mode == Mode::FreeForAll;
        let mut local = Offline::new(Rules {
            mode,
            twists,
            ..Default::default()
        })?;
        local.join(2)?;
        local.step(Input::default())?;
        let path = local.runner.path.clone();

        // Inject the authority's final standings at the desktop boundary.
        // The compatible recording contains only the opening ticks.
        local.view.scores.get_mut(&1).unwrap().frags = own;
        local.view.scores.get_mut(&2).unwrap().frags = rival;
        local.view.finished = Some(if mode != Mode::Cake && rival > own {
            2
        } else {
            1
        });
        local.view.latest.as_mut().unwrap().outcome = local.view.finished;
        if twists == distance {
            local.view.kills.merge([KillRecord {
                seq: 0,
                tick: 2,
                killer: 1,
                victim: 2,
                killer_rider: 0,
                victim_rider: 1,
                weapon: Weapon::Laser,
                flags: 0,
                speed: 0,
                distance: 0,
            }]);
        }
        app.link = Some(Link::Local(Box::new(local)));
        app.reset();
        app.set_page(Page::Pause);
        // Block just the first result write, then restore the path before exit.
        let blocked = data_dir().join("settings.json");
        if app.standard_ride {
            std::fs::create_dir(&blocked)?;
        }
        app.advance(0.)?;
        if app.standard_ride {
            assert_eq!(app.page, Page::Results);
            assert!(!app.profile_warning.is_empty());
            std::fs::remove_dir(&blocked)?;
            app.save_unsaved(&data_dir());
            assert!(app.profile_warning.is_empty(), "{}", app.profile_warning);
        }

        assert_eq!(app.next_ride.is_some(), app.standard_ride);
        if app.standard_ride {
            assert_eq!(app.settings.ride_rung(), 1, "joint first still promotes");
        }
        assert_eq!(
            app.settings.career.mode(play_mode).frags,
            frags,
            "{play_mode:?}"
        );
        let card = replay_files::read_meta(&path).unwrap().result.unwrap();
        assert_eq!(
            (card.score, card.unit, card.frags),
            (Some(score), unit, frags)
        );
        assert_eq!((card.won, card.tied), (won, tied));
        assert_eq!(card.team_draw, mode == Mode::Teams);
        assert_eq!(app.xp_report.as_ref().unwrap().breakdown.frag_count, frags);
        assert_stays_settled(app, &path, frags, won, Page::Home)?;
    }

    reset_profile(app);
    let id = app.settings.pick();
    let def = cup::def(id);
    let cup = app.settings.cup_mut(id);
    for frags in [0, 1] {
        cup.finish(
            def,
            cup.next_map(def),
            cup::Finish {
                frags,
                peak_tenths: 0,
                standing: None,
            },
        );
    }
    assert!(cup.behind_pace(def));
    app.set_page(Page::Results);
    app.choose_quietly(Choice::RetryHeat)?;
    assert_eq!(app.settings.cup_at(id).stage(), 1);
    app.grid_ticks = 0;
    for _ in 0..def.heat_ticks().div_ceil(15) + 1 {
        app.advance(0.25)?;
        if app.page == Page::Results {
            break;
        }
    }
    assert_eq!(app.page, Page::Results);
    let cup = app.settings.cup_at(id);
    assert_eq!(cup.stage(), 2);
    assert_eq!(cup.credited[1], cup.total().max(1));
    let raw = u32::from(cup.total());
    assert_eq!(
        app.xp_report.as_ref().unwrap().breakdown.frag_count,
        raw.saturating_sub(1)
    );
    assert_eq!(app.settings.career.mode(PlayMode::CupHeat).frags, raw);
    let path = app.link.as_ref().unwrap().recording().unwrap().0.to_owned();
    let card = replay_files::read_meta(&path).unwrap().result.unwrap();
    assert_eq!(
        (card.score, card.unit, card.frags),
        (Some(raw), ScoreUnit::Frags, raw)
    );
    assert_stays_settled(app, &path, raw, card.won, Page::Cup)?;
    // A previous heat's speed must not count towards a new Ride's live challenges.
    app.settings.training.offered = true;
    app.choose_quietly(Choice::Ride)?;
    assert_eq!(app.page, Page::Play);
    assert_eq!(app.match_peak.max(app.cup_peak), 0.);
    Ok(())
}

#[test]
fn rejoin_before_a_distance_draw_settles_the_held_seat_once() -> Result<()> {
    isolated(
        "rejoin_before_a_distance_draw_settles_the_held_seat_once",
        |app| {
            reset_profile(app);
            let game = Game::new(
                Rules {
                    bots: 2,
                    twists: Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
                    ..Default::default()
                },
                42,
            );
            let mut old = ClientView::default();
            old.latest = game.snapshot(1001);
            old.latest.as_mut().unwrap().tick = 60;
            old.latest.as_mut().unwrap().last_frag = peck_session::FragAward {
                tick: 40,
                points: 1,
            };
            let record = |seq| KillRecord {
                seq,
                tick: 10 + seq * 30,
                killer: if seq < 2 { 1001 } else { 1002 },
                victim: 3,
                killer_rider: 0,
                victim_rider: 1,
                weapon: Weapon::Laser,
                flags: 0,
                speed: 0,
                distance: 0,
            };
            old.kills.merge((0..2).map(record));
            let room = rejoin::LastRoom {
                door: rejoin::Door::Dial("127.0.0.1:9".parse()?, "0".repeat(64)),
                identity: Some(Identity::ephemeral()),
            };
            let held =
                rejoin::Rejoin::after_drop(room.clone(), Instant::now(), &mut old, 35., None);
            // A second break after the seat reply but before any score data.
            app.rejoin = Some(rejoin::Rejoin::after_drop(
                room,
                Instant::now(),
                &mut ClientView::default(),
                0.,
                Some(held),
            ));
            app.set_page(Page::Join);
            app.choose_quietly(Choice::Rejoin)?;
            let Some(Link::Lan {
                client: Some(c), ..
            }) = &mut app.link
            else {
                panic!("expected a guest");
            };
            // Seat reply alone. Supply post-poll state as in lan_result below.
            c.closed = Some("fixture".into());
            c.id = Some(1001);
            app.advance(0.)?;
            let Some(Link::Lan {
                client: Some(c), ..
            }) = &mut app.link
            else {
                panic!("expected a guest");
            };
            c.view.latest = game.snapshot(1001);
            c.view.latest.as_mut().unwrap().tick = 600;
            c.view.latest.as_mut().unwrap().last_frag = peck_session::FragAward {
                tick: 40,
                points: 1,
            };
            c.view.latest.as_mut().unwrap().outcome = Some(1001);
            c.view.finished = Some(1001);
            c.view.scores.extend(game.scores().map(|mut row| {
                row.frags = 3100;
                (row.id, row)
            }));
            // Record 0 aged out. Record 1 is present on both sides of the break.
            c.view.kills.merge((1..17).map(record));
            app.advance(0.)?;
            assert_eq!(app.page, Page::Results);
            assert_eq!(app.xp_report.as_ref().unwrap().breakdown.frag_count, 2);
            assert_eq!(app.match_peak, 35.);
            assert!(app.rejoin.is_none());
            let xp = app.settings.progress.xp;
            app.advance(0.)?;
            assert_eq!(app.settings.progress.xp, xp);
            let (saved, warning) = profile::load(&data_dir());
            assert!(warning.is_empty(), "{warning}");
            assert_eq!((saved.matches, saved.wins, saved.frags), (1, 0, 2));
            assert_eq!(saved.career.mode(PlayMode::HouseRules).frags, 2);
            Ok(())
        },
    )
}

fn lan_result(app: &mut GameApp) -> Result<()> {
    reset_profile(app);
    app.mode = Choice::Address;
    app.reset();
    let rules = Rules {
        bots: 1,
        twists: Twists::STANDARD,
        ..Default::default()
    };
    let game = Game::new(rules, 42);
    let mut view = ClientView::default();
    view.latest = game.snapshot(1001);
    view.scores.extend(game.scores().map(|row| (row.id, row)));
    view.scores.get_mut(&1001).unwrap().frags = 3;
    view.finished = Some(1001);
    view.latest.as_mut().unwrap().outcome = view.finished;

    // Supply the session's post-poll view. The closed link skips I/O in advance.
    let mut client = Client::dial(&data_dir(), "127.0.0.1:9".parse()?, &"0".repeat(64));
    client.closed = Some("fixture".into());
    client.id = Some(1001);
    client.view = view;
    app.link = Some(Link::Lan {
        host: None,
        client: Some(client),
    });
    app.set_page(Page::Relays);
    app.advance(0.)?;
    assert_eq!(app.page, Page::Results);
    assert_eq!((app.settings.matches, app.settings.frags), (1, 3));
    let settled_xp = app.settings.progress.xp;
    app.advance(0.)?;
    assert_eq!(app.settings.progress.xp, settled_xp);

    let Some(Link::Lan {
        client: Some(client),
        ..
    }) = &mut app.link
    else {
        panic!("expected a LAN room");
    };
    let finished_view = std::mem::take(&mut client.view);
    client.lobby = Some(LobbyStatus {
        arena: ArenaId::Coop,
        riders: Vec::new(),
        seats: 16,
        countdown: None,
        mode: Mode::FreeForAll,
        bots: 1,
        difficulty: 1,
        round: 2,
    });
    // The real client consumes the lobby packet before the desktop sees it.
    app.set_page(Page::Relays);
    app.advance(0.)?;
    assert_eq!(app.page, Page::Waiting);
    assert!(app.xp_report.is_none());
    assert_eq!(
        (app.settings.matches, app.settings.progress.xp),
        (1, settled_xp)
    );
    let (saved, warning) = profile::load(&data_dir());
    assert!(warning.is_empty(), "{warning}");
    assert_eq!(
        (saved.matches, saved.frags, saved.progress.xp),
        (1, 3, settled_xp)
    );

    let Some(Link::Lan {
        client: Some(client),
        ..
    }) = &mut app.link
    else {
        panic!("expected the same LAN room");
    };
    client.lobby = None;
    client.view = finished_view;
    app.advance(0.)?;
    assert_eq!(app.page, Page::Results);
    assert_eq!((app.settings.matches, app.settings.frags), (2, 6));
    Ok(())
}

fn persistent_write_failure(app: &mut GameApp) -> Result<()> {
    reset_profile(app);
    app.mode = Choice::Bots;
    app.standard_ride = true;
    let mut local = Offline::new(Rules {
        twists: Twists::STANDARD,
        ..Default::default()
    })?;
    local.join(2)?;
    local.step(Input::default())?;
    local.view.scores.get_mut(&1).unwrap().frags = 3;
    local.view.finished = Some(1);
    local.view.latest.as_mut().unwrap().outcome = local.view.finished;
    app.link = Some(Link::Local(Box::new(local)));
    app.reset();
    app.set_page(Page::Pause);

    // A directory in the profile's place makes every write fail.
    let blocked = data_dir().join("settings.json");
    std::fs::create_dir_all(&blocked)?;
    app.advance(0.)?;
    assert_eq!(app.page, Page::Results);
    let awarded = serde_json::to_value(&app.settings)?;
    for _ in 0..3 {
        app.choose_quietly(Choice::PlayedWith)?;
        app.advance(0.)?;
        app.go_back()?;
        app.advance(0.)?;
        app.save_unsaved(&data_dir());
        assert!(!app.profile_warning.is_empty());
        assert_eq!((app.settings.matches, app.settings.frags), (1, 3));
    }
    assert_eq!(serde_json::to_value(&app.settings)?, awarded);

    std::fs::remove_dir(&blocked)?;
    app.save_unsaved(&data_dir());
    assert!(app.profile_warning.is_empty(), "{}", app.profile_warning);
    let (saved, warning) = profile::load(&data_dir());
    assert!(warning.is_empty(), "{warning}");
    assert_eq!((saved.matches, saved.wins, saved.frags), (1, 1, 3));
    assert_eq!(saved.progress.xp, app.settings.progress.xp);
    Ok(())
}

/// Bots play each mode to its own finish, then a second app reads back what
/// the first one saved.
fn real_matches(app: &mut GameApp) -> Result<()> {
    let throws = Twists(Twists::NOBODY_DIES);
    let distance = Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN);
    for (map, mode, twists, play_mode) in [
        (
            ArenaId::CoopXl,
            Mode::FreeForAll,
            Twists::STANDARD,
            PlayMode::SpeedKills,
        ),
        (
            ArenaId::Coop,
            Mode::Teams,
            Twists::STANDARD,
            PlayMode::TeamFrag,
        ),
        (
            ArenaId::Thornwatch,
            Mode::Cake,
            Twists::default(),
            PlayMode::Cake,
        ),
        (
            ArenaId::Coop,
            Mode::FreeForAll,
            throws,
            PlayMode::HouseRules,
        ),
        (
            ArenaId::RedGorge,
            Mode::FreeForAll,
            distance,
            PlayMode::HouseRules,
        ),
    ] {
        reset_profile(app);
        app.settings.training.offered = true;
        app.settings.rider_name = "Wren Tally".into();
        app.settings.bots = 5;
        app.settings.difficulty = 1;
        app.settings.map = map;
        app.settings.skirmish_mode = mode;
        app.settings.twists = twists;
        app.set_page(Page::Home);
        if map == ArenaId::CoopXl {
            app.choose_quietly(Choice::Ride)?;
        } else {
            app.standard_ride = false;
            app.set_page(Page::SkirmishSelect);
            app.choose_quietly(Choice::Bots)?;
        }
        assert_eq!(app.page, Page::Play, "{map:?} {mode:?}");
        app.controls.set(0, true);
        for frame in 0..=2600 {
            app.yaw += 0.31;
            app.controls.set(4, frame % 12 == 0);
            app.controls.set(3, frame % 36 < 6);
            app.advance(0.25)?;
            if app.page == Page::Results {
                break;
            }
        }
        assert_eq!(app.page, Page::Results, "{map:?} {mode:?}");
        app.controls = Default::default();
        let path = app.link.as_ref().unwrap().recording().unwrap().0.to_owned();
        let meta = replay_files::read_meta(&path).unwrap();
        assert!(meta.names.values().any(|n| n == "Wren Tally"), "{meta:?}");
        let card = meta.result.unwrap();
        assert_eq!(app.settings.career.mode(play_mode).frags, card.frags);
        assert_stays_settled(app, &path, card.frags, card.won, Page::Home)?;
        assert_survives_restart(app, &path)?;
    }

    // A retried Cup heat, ridden to its time limit.
    reset_profile(app);
    app.set_page(Page::Home);
    let id = app.settings.pick();
    let def = cup::def(id);
    let cup = app.settings.cup_mut(id);
    for frags in [0, 1] {
        cup.finish(
            def,
            cup.next_map(def),
            cup::Finish {
                frags,
                peak_tenths: 0,
                standing: None,
            },
        );
    }
    app.set_page(Page::Results);
    app.choose_quietly(Choice::RetryHeat)?;
    app.grid_ticks = 0;
    for _ in 0..def.heat_ticks().div_ceil(15) + 1 {
        app.advance(0.25)?;
        if app.page == Page::Results {
            break;
        }
    }
    assert_eq!(app.page, Page::Results);
    let path = app.link.as_ref().unwrap().recording().unwrap().0.to_owned();
    assert_survives_restart(app, &path)
}

fn assert_survives_restart(app: &GameApp, path: &Path) -> Result<()> {
    let card = std::fs::read(replay_files::sidecar(path))?;
    let ticks = peck_session::replay(path)?;
    assert!(ticks > 0);
    let restarted = GameApp::new();
    assert!(
        restarted.profile_warning.is_empty(),
        "{}",
        restarted.profile_warning
    );
    let mut expected: Settings = serde_json::from_value(serde_json::to_value(&app.settings)?)?;
    expected.migrate();
    assert_eq!(
        serde_json::to_value(&restarted.settings)?,
        serde_json::to_value(expected)?
    );
    assert_eq!(std::fs::read(replay_files::sidecar(path))?, card);
    Ok(())
}

fn reset_profile(app: &mut GameApp) {
    app.settings = Settings::default();
    app.settings.migrate();
    app.settings.check_updates = false;
    app.settings.accessibility.reduce_motion = true;
}

fn assert_stays_settled(
    app: &mut GameApp,
    path: &Path,
    frags: u32,
    won: bool,
    replay_back: Page,
) -> Result<()> {
    assert_eq!(app.page, Page::Results);
    assert_eq!(
        (app.settings.matches, app.settings.wins, app.settings.frags),
        (1, u32::from(won), frags)
    );
    let Some(Link::Local(local)) = &app.link else {
        panic!("expected a local recording");
    };
    let recorded_ticks = local.runner.game.tick_no;
    // Check the Results save before any later navigation can save again.
    let (saved, warning) = profile::load(&data_dir());
    assert!(warning.is_empty(), "{warning}");
    assert_eq!(
        (saved.matches, saved.wins, saved.frags),
        (1, u32::from(won), frags)
    );
    assert_eq!(saved.progress.xp, app.settings.progress.xp);
    let settled = serde_json::to_value(&app.settings)?;
    let card = std::fs::read(replay_files::sidecar(path))?;
    for _ in 0..2 {
        app.choose_quietly(Choice::PlayedWith)?;
        app.advance(0.)?;
        app.go_back()?;
        app.advance(0.)?;
        assert_eq!(app.page, Page::Results);
        assert_eq!(serde_json::to_value(&app.settings)?, settled);
    }
    app.choose_quietly(Choice::Replay)?;
    assert_eq!(app.page, Page::Replay);
    for _ in 0..recorded_ticks.div_ceil(15) + 2 {
        app.advance(0.25)?;
        if matches!(&app.link, Some(Link::Playback(viewer)) if viewer.transport == viewer::Transport::Finished)
        {
            break;
        }
    }
    let Some(Link::Playback(viewer)) = &app.link else {
        panic!("expected replay playback");
    };
    assert!(viewer.transport == viewer::Transport::Finished);
    assert_eq!(viewer.tick(), recorded_ticks);
    app.go_back()?;
    app.advance(0.)?;
    assert_eq!(app.page, replay_back);
    assert_eq!(serde_json::to_value(&app.settings)?, settled);
    let (saved, warning) = profile::load(&data_dir());
    assert!(warning.is_empty(), "{warning}");
    let mut expected: Settings = serde_json::from_value(settled)?;
    expected.migrate();
    assert_eq!(
        serde_json::to_value(saved)?,
        serde_json::to_value(expected)?
    );
    assert_eq!(std::fs::read(replay_files::sidecar(path))?, card);
    Ok(())
}
