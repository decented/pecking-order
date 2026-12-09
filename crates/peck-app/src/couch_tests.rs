//! Couch play on this machine: riders 2 to 4 seated in an offline game.

use super::*;

/// One data folder for these tests, which run side by side in one process
/// and so share `PECK_DATA_DIR`.
pub(crate) fn scratch() -> std::path::PathBuf {
    static DIR: std::sync::OnceLock<std::path::PathBuf> = std::sync::OnceLock::new();
    DIR.get_or_init(|| {
        let dir = std::env::temp_dir().join(format!("peck-couch-app-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        // SAFETY: set once, before any of these tests' games reads it.
        unsafe { std::env::set_var("PECK_DATA_DIR", &dir) };
        dir
    })
    .clone()
}

/// Degrees between two headings.
fn off_by(yaw: f32, want: f32) -> f32 {
    let d = (yaw - want).rem_euclid(std::f32::consts::TAU);
    d.min(std::f32::consts::TAU - d).to_degrees()
}

/// Round 18: a couch rider seated on a course looks down it at the start
/// of the run, after the join's retry and after each retry since.
#[test]
fn a_couch_rider_on_a_course_faces_down_it_after_each_retry() -> Result<()> {
    let dir = scratch();
    for (map, choice) in [
        (ArenaId::Narrows, Choice::Narrows),
        (ArenaId::GorgeRun, Choice::GorgeRun),
    ] {
        let mut app = GameApp::new();
        app.choose_quietly(choice)?;
        for _ in 0..20 {
            app.advance(DT)?;
        }
        let Some(Link::Local(o)) = &mut app.link else {
            panic!("a course on this machine");
        };
        o.join(2)?;
        app.guests.push(guest::Guest::join(
            &dir,
            None,
            &guest::Door::Local(2),
            app.settings.livery,
            2,
        )?);
        app.choose_quietly(Choice::RetryCourse)?;
        let want = peck_session::gallery::layout(map).spawn.3;
        for run in 0..3 {
            for _ in 0..30 {
                app.advance(DT)?;
            }
            let yaw = f32::from(app.guests[0].aim().yaw) / 10430.378;
            assert!(
                off_by(yaw, want) < 10.,
                "{map:?} run {run}: guest yaw {:.1}° wants {:.1}°",
                yaw.to_degrees(),
                want.to_degrees()
            );
            let p1 = off_by(app.yaw, want);
            assert!(p1 < 10., "{map:?} run {run}: player 1 off by {p1:.1}°");
            // Player 1 looks back up the canyon: a retry still faces them
            // down the course (it is a new run, not getting back on).
            app.yaw += std::f32::consts::PI;
            app.choose_quietly(Choice::RetryCourse)?;
        }
    }
    Ok(())
}

/// Getting back on the bird under Nobody dies keeps the view; a run that
/// starts over at the course start (also shown as Nobody dies) does not.
#[test]
fn only_getting_back_on_where_you_fell_counts_as_a_remount() {
    let mut frame = Game::new(
        Rules {
            bots: 1,
            twists: Twists(Twists::NOBODY_DIES),
            ..Default::default()
        },
        7,
    )
    .snapshot(1001)
    .unwrap();
    assert!(frame.twists.nobody_dies());
    let mut seen = LastSeen::default();
    assert!(
        !seen.remounted(&frame),
        "the first frame is never a remount"
    );
    // Thrown, then back on a few metres on.
    frame.own.kit.foot_ticks = 30;
    assert!(!seen.remounted(&frame));
    frame.own.kit.foot_ticks = 0;
    frame.own.pos += Vec3::X * 2.;
    assert!(seen.remounted(&frame));
    // Thrown, then Retry: back at the start, far away.
    frame.own.kit.foot_ticks = 30;
    assert!(!seen.remounted(&frame));
    frame.own.kit.foot_ticks = 0;
    frame.own.pos += Vec3::Z * 80.;
    assert!(!seen.remounted(&frame));
    // Riding along, then Retry or a couch rider joining: a new run.
    frame.own.pos -= Vec3::Z * 80.;
    assert!(!seen.remounted(&frame));
}

/// Round 18: a spare pad's rider joins an offline arena skirmish the way
/// courses seat one (no room, no sockets). On the grid the match starts
/// over with them in a bot's place; both riders get frames and scores, and
/// the recording replays and verifies.
#[test]
fn a_couch_rider_plays_an_offline_skirmish_and_the_recording_verifies() -> Result<()> {
    let dir = scratch();
    let mut app = GameApp::new();
    app.settings.training.offered = true;
    app.settings.bots = 3;
    app.set_page(Page::SkirmishSelect);
    assert!(
        app.couch_open(),
        "Y on a spare pad seats a rider on the Skirmish page"
    );
    app.choose_quietly(Choice::Bots)?;
    for _ in 0..10 {
        app.advance(DT)?;
    }
    assert!(app.couch_open(), "and during the match");
    assert!(app.grid_ticks > 0, "still on the grid");
    // What Y on a spare pad does on the grid: seat rider 2 and start over.
    let _ = &dir;
    assert!(app.join_couch(None)?);
    assert!(app.page == Page::Play && app.mode == Choice::Bots);
    assert_eq!(app.grid_ticks, GRID_TICKS, "a new grid");
    assert!(app.couch_waiting().is_empty());
    let Some(Link::Local(o)) = &app.link else {
        panic!("an offline match");
    };
    assert_eq!(o.locals, [2]);
    assert_eq!(o.runner.game.rules().bots, 2, "rider 2 takes a bot's place");
    let path = o.runner.path.clone();
    // The grid, then a few seconds of riding.
    for _ in 0..(usize::from(GRID_TICKS) + 6 * 60) {
        app.advance(DT)?;
    }
    let Some(Link::Local(o)) = &mut app.link else {
        panic!("still the offline match");
    };
    assert!(o.runner.game.rider(2).is_some(), "rider 2 is in the game");
    let ids: Vec<u64> = o.runner.game.scores().map(|s| s.id).collect();
    assert!(ids.contains(&1) && ids.contains(&2), "both score: {ids:?}");
    o.runner.flush()?;
    let frame = app.guests[0].frame().expect("rider 2 has frames");
    assert_eq!(frame.id, 2);
    let view = app.guests[0].view().unwrap();
    assert!(view.scores.contains_key(&1) && view.scores.contains_key(&2));
    let ticks = peck_session::replay(&path)?;
    assert!(ticks > 6 * 60, "the recording verifies: {ticks} ticks");
    // Leaving for Home keeps rider 2 seated for the next match.
    app.choose_quietly(Choice::Home)?;
    app.advance(DT)?;
    assert_eq!(app.guests.len(), 1);
    app.choose_quietly(Choice::Ride)?;
    let Some(Link::Local(o)) = &app.link else {
        panic!("a Ride match");
    };
    assert_eq!(o.locals, [2], "rider 2 comes along to Ride");
    app.link = None;
    Ok(())
}

/// Player 1's frags in the running offline match.
fn p1_frags(app: &GameApp) -> i16 {
    let Some(Link::Local(o)) = &app.link else {
        panic!("an offline match");
    };
    o.runner
        .game
        .scores()
        .find(|e| e.id == 1)
        .map_or(0, |e| e.frags)
}

/// Round 19: Y on a spare pad in a match under way doesn't throw player
/// 1's match away. The new rider waits, with a plate in their part, and is
/// seated at the next Rematch, or when player 1 picks Restart match.
#[test]
fn a_couch_rider_who_joins_mid_match_waits_for_the_next_one() -> Result<()> {
    scratch();
    for restart in [false, true] {
        let mut app = GameApp::new();
        app.settings.training.offered = true;
        app.settings.bots = 3;
        app.set_page(Page::SkirmishSelect);
        // Player 1 rides the Pro autopilot until they have a frag. Offline
        // matches are seeded from the clock, so a match where the autopilot
        // finds nobody in five minutes is dealt again, up to five times.
        let mut deals = 0;
        while deals == 0 || p1_frags(&app) == 0 {
            deals += 1;
            assert!(deals <= 5, "player 1 frags in one of five matches");
            app.choose_quietly(Choice::Bots)?;
            for _ in 0..usize::from(GRID_TICKS) + 2 {
                app.advance(DT)?;
            }
            assert_eq!(app.grid_ticks, 0, "past the grid");
            let mut ticks = 0;
            while p1_frags(&app) == 0 && ticks < 60 * 300 {
                let Some(Link::Local(o)) = &mut app.link else {
                    panic!("an offline match");
                };
                if o.view.finished.is_some() {
                    break;
                }
                let input = o.runner.game.autopilot_input(1, 2).unwrap_or_default();
                o.step(input)?;
                ticks += 1;
            }
        }
        let (tick, frags, path) = {
            let Some(Link::Local(o)) = &app.link else {
                panic!("an offline match");
            };
            (o.runner.game.tick_no, p1_frags(&app), o.runner.path.clone())
        };
        // A spare pad's Y, mid-match.
        assert!(app.couch_open());
        assert!(app.join_couch(None)?);
        assert_eq!(app.couch_waiting(), [2], "rider 2 waits");
        assert!(app.couch_note.is_some(), "player 1's note shows");
        assert!(app.status.is_empty(), "{}", app.status);
        let Some(Link::Local(o)) = &app.link else {
            panic!("the same offline match");
        };
        assert_eq!(o.runner.game.tick_no, tick, "the clock goes on");
        assert_eq!(p1_frags(&app), frags, "player 1 keeps their frags");
        assert_eq!(o.runner.path, path, "the same recording");
        assert!(o.locals.is_empty(), "rider 2 isn't in this match");
        assert_eq!(o.runner.game.rules().bots, 3);
        // The match rides on with rider 2 waiting; their pad sends nothing in.
        for _ in 0..30 {
            app.advance(DT)?;
        }
        let Some(Link::Local(o)) = &app.link else {
            panic!("the same offline match");
        };
        assert_eq!(o.runner.path, path);
        assert!(o.runner.game.tick_no > tick);
        assert!(o.runner.game.rider(2).is_none());
        assert!(app.guests[0].frame().is_none());
        assert_eq!(app.guests.len(), 1, "rider 2 stays on the screen");
        // Then Restart match from Pause, or Rematch from the results: the
        // next match seats them in a bot's place.
        if restart {
            app.set_page(Page::Pause);
        } else {
            app.set_page(Page::Results);
        }
        app.choose(Choice::Rematch)?;
        let Some(Link::Local(o)) = &app.link else {
            panic!("a new offline match");
        };
        assert_ne!(o.runner.path, path, "a new match");
        assert_eq!(o.locals, [2], "rider 2 rides now");
        assert_eq!(o.runner.game.rules().bots, 2);
        assert!(app.couch_waiting().is_empty());
        for _ in 0..usize::from(GRID_TICKS) + 30 {
            app.advance(DT)?;
        }
        let Some(Link::Local(o)) = &app.link else {
            panic!("the new offline match");
        };
        assert!(o.runner.game.rider(2).is_some(), "rider 2 is in the game");
        assert!(app.guests[0].frame().is_some(), "and has frames");
        app.link = None;
    }
    Ok(())
}
