use super::*;
use crate::progression::{PlayMode, ScoreUnit};

#[test]
fn results_and_replay_award_once_across_modes() -> Result<()> {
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
                "settlement_tests::results_and_replay_award_once_across_modes",
                "--nocapture",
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
    ] {
        reset_profile(&mut app);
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
        app.advance(0.)?;

        assert_eq!(app.next_ride.is_some(), app.standard_ride);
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
        assert_stays_settled(&mut app, &path, frags, won, Page::Home)?;
    }

    reset_profile(&mut app);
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
    assert_stays_settled(&mut app, &path, raw, card.won, Page::Cup)?;
    lan_result_in_relays_survives_the_next_lobby(&mut app)
}

fn lan_result_in_relays_survives_the_next_lobby(app: &mut GameApp) -> Result<()> {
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
