//! The newcomer's Ride ramp gate (`PROBE=ramp` in the design probe). It
//! plays 63 bot matches, so it is ignored by default: re-run it after any
//! rules change that touches movement, bots or targets:
//!
//! ```sh
//! cargo test --release -p peck-session --test ramp -- --ignored
//! ```

#[test]
#[ignore = "plays 63 matches; run after rules changes"]
fn the_ride_ramp_rises_gently_and_every_rung_ends_on_target() {
    let status = std::process::Command::new(env!("CARGO"))
        .args([
            "run",
            "--release",
            "-q",
            "-p",
            "peck-session",
            "--example",
            "design",
        ])
        .env("PROBE", "ramp")
        .current_dir(env!("CARGO_MANIFEST_DIR"))
        .status()
        .expect("run the design probe");
    assert!(status.success(), "PROBE=ramp failed: see its output above");
}
