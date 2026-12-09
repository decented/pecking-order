//! Couch play on this machine: riders 2 to 4 seated in an offline game.

use super::*;

/// One data folder for these tests, which run side by side in one process
/// and so share `PECK_DATA_DIR`.
fn scratch() -> std::path::PathBuf {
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
