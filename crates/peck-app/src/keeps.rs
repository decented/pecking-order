//! Keeps a player has joined with a pass, and the text around a pass link.
//!
//! A Keep is a player's own game, hosting an internet room: its key is this
//! install's key, kept in the data folder, so the same Keep comes back after a
//! restart. The host hands out passes (see `crate::passes`), each a link
//! `pecking-order://keep/<host key>/<secret>`. A player joins with one, and
//! afterwards rejoins from My Keeps with no link and no room code.
//!
//! The link format, the saved list and its file rules are Fray's
//! (`fray-keep`, shared with Stampede and Twang Thang); this module only gives
//! them Pecking Order's prefix and words. The list lives in `keeps.json` in the
//! data folder: the secrets are the way in, so the file is mode 0600 and is
//! replaced atomically. Nothing here logs a secret.

use fray_keep::Keeps;
use std::path::{Path, PathBuf};

pub use fray_keep::{Keep, ago};

/// The file in the data folder.
pub const FILE: &str = "keeps.json";
/// Every pass link starts with this.
pub const LINK_PREFIX: &str = "pecking-order://keep/";

/// What a pass join says when the Keep cannot be reached. The pass may have
/// expired, been cancelled or belong to someone else (a Keep answers none of
/// those), or the Keep may be closed: the player cannot tell which.
pub const UNREACHABLE: &str = "Couldn't reach that Keep. The pass may be someone else's, cancelled or expired, or the host has no room open.";
/// A `pecking-order://keep/` link that is not a whole pass.
pub const NOT_A_PASS: &str = "That isn't a whole Pecking Order pass link.";

/// A key as lowercase hex.
pub fn hex(key: &[u8]) -> String {
    fray_keep::hex_encode(key)
}

/// The shareable link for a pass.
pub fn link(host_key: &[u8; 32], secret: &[u8; 32]) -> String {
    fray_keep::format_invite_link(LINK_PREFIX, host_key, secret)
}

/// A pass found in a launch link or pasted text. `Debug` never shows the secret.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Pass {
    Join { host_key: [u8; 32], secret: [u8; 32] },
    /// Starts like a pass link but is not a whole one.
    Bad,
}

impl std::fmt::Debug for Pass {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Pass::Join { host_key, .. } => write!(f, "Pass(Keep {})", fray_keep::describe(host_key)),
            Pass::Bad => write!(f, "Pass(bad)"),
        }
    }
}

fn pass_from(word: &str) -> Pass {
    match fray_keep::parse_invite_link(LINK_PREFIX, word) {
        Some(i) => Pass::Join {
            host_key: i.host_key,
            secret: i.secret,
        },
        None => Pass::Bad,
    }
}

/// Is this launch argument a pass link (whole or not)?
pub fn is_pass_link(arg: &str) -> bool {
    fray_keep::is_link_word(LINK_PREFIX, arg.trim())
}

/// The pass in pasted text: the first word that starts with the pass prefix,
/// so "Come to my Keep: pecking-order://keep/…" works. `None` with no such word.
pub fn pass_in_text(text: &str) -> Option<Pass> {
    fray_keep::invite_in_text(LINK_PREFIX, text).map(pass_from)
}

/// For a log line: names the Keep, never the secret.
pub fn describe(host_key: &[u8; 32]) -> String {
    format!("Keep {}", fray_keep::describe(host_key))
}

fn path(dir: &Path) -> PathBuf {
    dir.join(FILE)
}

fn open(dir: &Path) -> std::io::Result<Keeps> {
    let keeps = Keeps::load(path(dir));
    if let Some(moved) = keeps.as_ref().ok().and_then(|k| k.set_aside()) {
        eprintln!(
            "keeps: {} was unreadable; kept as {}, starting an empty list",
            path(dir).display(),
            moved.display()
        );
    }
    keeps
}

/// My Keeps, newest play first. A missing or unreadable file is an empty list
/// (an unreadable one is kept aside as `keeps.json.bad`, never lost).
pub fn load(dir: &Path) -> Vec<Keep> {
    match open(dir) {
        Ok(k) => k.list().to_vec(),
        Err(e) => {
            eprintln!("keeps: {} is unreadable ({e})", path(dir).display());
            Vec::new()
        }
    }
}

/// Note a successful join: `Ok(true)` when the file was written.
pub fn record_join(
    dir: &Path,
    host_key: &[u8; 32],
    secret: &[u8; 32],
    host_name: Option<&str>,
    now: u64,
) -> Result<bool, String> {
    let mut keeps = open(dir).map_err(|e| e.to_string())?;
    keeps
        .record_join(host_key, secret, host_name, now)
        .map_err(|e| e.to_string())
}

/// Take a Keep out of My Keeps.
pub fn forget(dir: &Path, host_key_hex: &str) -> Result<(), String> {
    let Some(key) = fray_keep::parse_hex32(host_key_hex) else {
        return Ok(());
    };
    let mut keeps = open(dir).map_err(|e| e.to_string())?;
    keeps.forget(&key).map(|_| ()).map_err(|e| e.to_string())
}

/// How a pass join failed, in the player's words: before a seat, a Keep that
/// is not found, never answers or turns the joiner away all look alike.
pub fn failure_text(why: &str) -> String {
    const LIKE_NOT_FOUND: [&str; 6] = [
        "No room answered",
        "Invite declined",
        "The host closed the room.",
        "The host removed you",
        "timed out",
        "Couldn’t connect to the host",
    ];
    if LIKE_NOT_FOUND.iter().any(|m| why.contains(m)) {
        UNREACHABLE.into()
    } else {
        why.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: [u8; 32] = [0xab; 32];
    const SECRET: [u8; 32] = [0x01; 32];

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("peck-keeps-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_pass_link_round_trips_and_is_found_in_a_message() {
        let l = link(&HOST, &SECRET);
        assert_eq!(l, format!("pecking-order://keep/{}/{}", "ab".repeat(32), "01".repeat(32)));
        assert!(is_pass_link(&l));
        assert_eq!(pass_in_text(&l), Some(Pass::Join { host_key: HOST, secret: SECRET }));
        let msg = format!("Come to my Keep: {l} see you there");
        assert_eq!(pass_in_text(&msg), Some(Pass::Join { host_key: HOST, secret: SECRET }));
        assert_eq!(pass_in_text(&l.to_uppercase().replace("PECKING-ORDER://KEEP/", "pecking-order://keep/")), Some(Pass::Join { host_key: HOST, secret: SECRET }));
        assert_eq!(pass_in_text("pecking-order://keep/abc/def"), Some(Pass::Bad));
        assert_eq!(pass_in_text(&l[..l.len() - 2]), Some(Pass::Bad));
        assert_eq!(pass_in_text("KMT RWX"), None);
        assert!(!is_pass_link("pecking-order://signin"));
    }

    #[test]
    fn debug_and_describe_never_show_the_secret() {
        let p = Pass::Join { host_key: HOST, secret: [0xcd; 32] };
        let shown = format!("{p:?} {}", describe(&HOST));
        assert!(!shown.contains("cdcd"), "{shown}");
        assert!(shown.contains("Keep"));
    }

    #[test]
    fn keeps_json_is_private_and_round_trips() {
        let d = dir("file");
        assert!(load(&d).is_empty());
        assert_eq!(record_join(&d, &HOST, &SECRET, Some("Sam's Keep"), 100), Ok(true));
        assert_eq!(record_join(&d, &HOST, &SECRET, Some("Sam's Keep"), 100), Ok(false));
        let list = load(&d);
        assert_eq!(list.len(), 1);
        assert_eq!(list[0].keys(), Some((HOST, SECRET)));
        assert_eq!(list[0].name, "Sam's Keep");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(d.join(FILE)).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600, "keeps.json is private");
        }
        // A second Keep comes first once played more recently.
        record_join(&d, &[7; 32], &[8; 32], None, 200).unwrap();
        let list = load(&d);
        assert_eq!(list[0].keys(), Some(([7; 32], [8; 32])));
        assert_eq!(list[0].name, "Keep 070707");
        forget(&d, &hex(&[7; 32])).unwrap();
        assert_eq!(load(&d).len(), 1);
        forget(&d, "not hex").unwrap();
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn an_unreadable_file_is_set_aside_not_lost() {
        let d = dir("bad");
        std::fs::write(d.join(FILE), "{ not json").unwrap();
        assert!(load(&d).is_empty());
        assert!(d.join("keeps.json.bad").exists());
        record_join(&d, &HOST, &SECRET, None, 5).unwrap();
        assert_eq!(load(&d).len(), 1);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn failures_before_a_seat_read_alike() {
        assert_eq!(failure_text("No room answered that code. Check it."), UNREACHABLE);
        assert_eq!(failure_text("The host closed the room."), UNREACHABLE);
        assert_eq!(failure_text("Room full: no seat is free."), "Room full: no seat is free.");
        assert_eq!(failure_text("Incompatible Pecking Order build"), "Incompatible Pecking Order build");
    }
}
