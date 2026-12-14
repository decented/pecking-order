//! The command line a bug report starts from: `--version` names the build
//! and its rules, and `--help` lists every option, the environment
//! variables and the data folder. Neither opens a window.

use std::process::Command;

fn run(arg: &str) -> (i32, String) {
    let dir = std::env::temp_dir().join(format!("peck-cli-{}", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_pecking-order"))
        .arg(arg)
        .env("PECK_DATA_DIR", &dir)
        .output()
        .unwrap();
    (
        out.status.code().unwrap_or(-1),
        String::from_utf8_lossy(&out.stdout).into_owned(),
    )
}

#[test]
fn version_names_the_build_and_its_rules() {
    for arg in ["--version", "-V"] {
        let (code, out) = run(arg);
        assert_eq!(code, 0, "{arg}: {out}");
        assert!(out.contains(env!("CARGO_PKG_VERSION")), "{arg}: {out}");
        let rules = format!("rules {}", peck_session::VERSION);
        assert!(out.contains(&rules), "{arg}: {out}");
    }
}

#[test]
fn help_lists_the_options_the_environment_and_the_data_folder() {
    let (code, out) = run("--help");
    assert_eq!(code, 0, "{out}");
    for want in [
        "--join CODE",
        "--version",
        "--software",
        "--benchmark",
        "--views N",
        "--warmup SECONDS",
        "--preset NAME",
        "--replay",
        "--daily",
        "PECK_DATA_DIR",
        "PECK_RELAYS",
        "pecking-order://",
        "Data folder",
        ".local/share/pecking-order",
    ] {
        assert!(out.contains(want), "no {want} in:\n{out}");
    }
    // One line per option, each with its description.
    let flag = out
        .lines()
        .find(|l| l.trim_start().starts_with("--host"))
        .expect("--host line");
    assert!(flag.split_whitespace().count() > 2, "{flag}");
}

/// The README tells a player what reaches the internet and what helps them
/// play: the friends board's kind, the update check, Accessibility and the
/// Windows firewall prompt.
#[test]
fn the_readme_documents_what_goes_online_and_accessibility() {
    let readme = include_str!("../../../README.md");
    for want in [
        "30913",
        "30912",
        "api.github.com",
        "Cruise",
        "Text size",
        "Hold or toggle",
        "firewall",
        "Service record",
        "--version",
    ] {
        assert!(readme.contains(want), "the README never mentions {want}");
    }
}

/// Round 19: a launch argument the game can't use is one plain line on
/// stderr (no Debug quotes) and exit status 2.
#[test]
fn a_bad_argument_prints_a_plain_error_and_exits_2() {
    let dir = std::env::temp_dir().join(format!("peck-cli-bad-{}", std::process::id()));
    let out = Command::new(env!("CARGO_BIN_EXE_pecking-order"))
        .arg("--bogus")
        .env("PECK_DATA_DIR", &dir)
        .output()
        .unwrap();
    let err = String::from_utf8_lossy(&out.stderr);
    assert_eq!(out.status.code(), Some(2), "{err}");
    assert_eq!(
        err.trim_end(),
        "Error: Invalid launch arguments for --bogus. See --help."
    );
}
