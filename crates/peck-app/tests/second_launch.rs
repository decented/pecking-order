//! A second plain launch while the game is open: it hands the open window a
//! "raise" through the link inbox, says so and exits 0, and no second game
//! opens on the same data folder.

use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const RAISE: &str = "pecking-order:raise";

fn temp_dir(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("peck-second-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Muted, should a window open at all.
    std::fs::write(
        dir.join("settings.json"),
        r#"{"master_volume":0.0,"seen_opening":true}"#,
    )
    .unwrap();
    dir
}

/// Run a plain launch on `dir`; its exit code and output, or `None` if it
/// was still running after `limit` (then killed).
fn plain_launch(dir: &Path, limit: Duration) -> Option<(i32, String)> {
    let mut child = Command::new(env!("CARGO_BIN_EXE_pecking-order"))
        .env("PECK_DATA_DIR", dir)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let started = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            let mut out = String::new();
            std::io::Read::read_to_string(child.stdout.as_mut().unwrap(), &mut out).unwrap();
            return Some((status.code().unwrap_or(-1), out));
        }
        if started.elapsed() > limit {
            let _ = child.kill();
            let _ = child.wait();
            return None;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// With the data folder's lock held (as an open game holds it), a plain
/// launch leaves a raise in the inbox, prints the notice and exits 0 at once.
/// Needs no display: the second launch never opens a window.
#[test]
fn a_second_plain_launch_raises_the_open_game_and_exits() {
    let dir = temp_dir("lock");
    let lock = std::fs::File::create(dir.join("instance.lock")).unwrap();
    lock.try_lock().unwrap();
    let (code, out) =
        plain_launch(&dir, Duration::from_secs(3)).expect("the second launch kept running");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Pecking Order is already open"), "{out}");
    assert_eq!(
        std::fs::read_to_string(dir.join("open-link"))
            .unwrap()
            .trim(),
        RAISE
    );
    drop(lock);
    let _ = std::fs::remove_dir_all(&dir);
}

/// The same against a real open game on a display (Xvfb): the second launch
/// exits 0 within 3 s, the open game takes the raise from its inbox, and one
/// window remains.
/// `DISPLAY=:85 cargo test --release -p pecking-order --test second_launch -- --ignored`
#[test]
#[ignore = "needs a display (Xvfb) and a GPU or software adapter"]
fn a_second_plain_launch_leaves_one_window() {
    let dir = temp_dir("live");
    let mut first = Command::new(env!("CARGO_BIN_EXE_pecking-order"))
        .env("PECK_DATA_DIR", &dir)
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    // The first game holds the lock once it is up.
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        assert!(
            Instant::now() < deadline,
            "the first game never took the lock"
        );
        assert!(first.try_wait().unwrap().is_none(), "the first game quit");
        let probe = std::fs::File::create(dir.join("instance.lock")).unwrap();
        if probe.try_lock().is_err() {
            break;
        }
        drop(probe);
        std::thread::sleep(Duration::from_millis(100));
    }
    // Give it time to open its window.
    std::thread::sleep(Duration::from_secs(3));
    let (code, out) =
        plain_launch(&dir, Duration::from_secs(3)).expect("the second launch kept running");
    assert_eq!(code, 0, "{out}");
    assert!(out.contains("Pecking Order is already open"), "{out}");
    // The open game polls its inbox about once a second.
    let deadline = Instant::now() + Duration::from_secs(5);
    while dir.join("open-link").exists() {
        assert!(
            Instant::now() < deadline,
            "the open game never took the raise"
        );
        std::thread::sleep(Duration::from_millis(100));
    }
    assert!(first.try_wait().unwrap().is_none(), "the first game quit");
    if let Ok(found) = Command::new("xdotool")
        .args(["search", "--onlyvisible", "--name", "^Pecking Order$"])
        .output()
    {
        let windows = String::from_utf8_lossy(&found.stdout).lines().count();
        assert_eq!(windows, 1, "one window, not two");
    }
    let _ = first.kill();
    let _ = first.wait();
    let _ = std::fs::remove_dir_all(&dir);
}
