//! Knowing that a newer Pecking Order is out, and saying so on Home.
//!
//! Two things tell the game of a newer build:
//! - **Public listings.** A room listed on newer rules names its build (see
//!   [`peck_session::public_rooms::NewerRoom`]). Hearing one costs nothing
//!   extra: Join a match is listening anyway.
//! - **"Check for new versions"** (Game options › Gameplay), off by default.
//!   While it is on, the game makes one plain HTTPS GET per session of
//!   GitHub's public "latest release" JSON for this repository. It sends no
//!   cookie, key, name or setting: only a generic `pecking-order/<version>`
//!   User-Agent, which GitHub's API requires. While it is off, no request is
//!   made at all.
//!
//! The highest build seen is kept in the profile. When it is newer than this
//! build, Home shows a quiet chip that opens the release page, or, on an
//! install from the apt repository, says to run the software updates.

use std::sync::mpsc;
use std::time::Duration;

/// GitHub's public JSON for the newest release (no drafts or pre-releases).
pub const RELEASES_API: &str =
    "https://api.github.com/repos/decented/pecking-order/releases/latest";
/// Where a player downloads it.
pub const RELEASE_PAGE: &str = "https://github.com/decented/pecking-order/releases/latest";
/// This build.
pub const THIS: &str = env!("CARGO_PKG_VERSION");
/// Most of the reply read: the release JSON is a few kilobytes.
const MOST: u64 = 1 << 20;

/// A release's number, as `0.9.60` or a tag's `v0.9.60`. Anything else
/// (a suffix, a fourth part, letters) isn't a release.
pub fn parse(text: &str) -> Option<[u32; 3]> {
    let text = text.trim();
    let text = text.strip_prefix('v').unwrap_or(text);
    let mut parts = text.split('.');
    let mut out = [0; 3];
    for slot in &mut out {
        let part = parts.next()?;
        if part.is_empty() || part.len() > 6 || !part.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        *slot = part.parse().ok()?;
    }
    parts.next().is_none().then_some(out)
}

/// Whether `theirs` is a release newer than `mine`. A build of this game
/// with a suffix (`0.9.58-dev`) counts as its release (`0.9.58`); `theirs`
/// must be a plain release.
pub fn newer(mine: &str, theirs: &str) -> bool {
    let core = mine.split(['-', '+']).next().unwrap_or(mine);
    match (parse(core), parse(theirs)) {
        (Some(mine), Some(theirs)) => theirs > mine,
        _ => false,
    }
}

/// What Home's chip says.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    /// The newer build, as `0.9.60`.
    pub version: String,
    /// Installed from the apt repository: the system updates bring it.
    pub apt: bool,
}

/// The chip for the highest build seen, if it is newer than this one.
pub fn notice(seen: &str) -> Option<Notice> {
    newer(THIS, seen).then(|| Notice {
        version: seen.trim().trim_start_matches('v').to_owned(),
        apt: from_apt(),
    })
}

/// Whether this copy came from the apt repository: it runs from
/// `/usr/games` and the repository is in apt's sources.
fn from_apt() -> bool {
    static APT: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *APT.get_or_init(|| {
        if !cfg!(target_os = "linux") {
            return false;
        }
        let installed = std::env::current_exe()
            .is_ok_and(|exe| exe.starts_with("/usr/games") || exe.starts_with("/usr/bin"));
        installed
            && std::fs::read_dir("/etc/apt/sources.list.d").is_ok_and(|dir| {
                dir.flatten().any(|entry| {
                    std::fs::read_to_string(entry.path())
                        .is_ok_and(|t| t.contains("decented.github.io/pecking-order/apt"))
                })
            })
    })
}

/// Where the newest release's number comes from: GitHub, or a stub in tests.
pub trait Source: Send + 'static {
    fn latest(&self) -> Result<String, String>;
}

/// GitHub's public releases API, over HTTPS.
pub struct GitHub;

impl Source for GitHub {
    fn latest(&self) -> Result<String, String> {
        let reply = attohttpc::get(RELEASES_API)
            .header("User-Agent", format!("pecking-order/{THIS}"))
            .header("Accept", "application/vnd.github+json")
            .timeout(Duration::from_secs(10))
            .send()
            .map_err(|e| e.to_string())?;
        if !reply.is_success() {
            return Err(format!("GitHub answered {}", reply.status()));
        }
        let (_, _, body) = reply.split();
        let mut text = Vec::new();
        std::io::Read::read_to_end(&mut std::io::Read::take(body, MOST), &mut text)
            .map_err(|e| e.to_string())?;
        tag(&text)
    }
}

/// The release number in GitHub's release JSON.
fn tag(json: &[u8]) -> Result<String, String> {
    let value: serde_json::Value = serde_json::from_slice(json).map_err(|e| e.to_string())?;
    let tag = value
        .get("tag_name")
        .and_then(serde_json::Value::as_str)
        .ok_or("no tag_name in the release")?;
    parse(tag)
        .map(|[a, b, c]| format!("{a}.{b}.{c}"))
        .ok_or_else(|| "the latest release isn't named like a version".to_owned())
}

/// The opt-in check: at most once a session, and only while it is on.
#[derive(Default)]
pub struct Check {
    asked: bool,
    reply: Option<mpsc::Receiver<Result<String, String>>>,
}

impl Check {
    /// Once a frame. With `on`, the first call asks `source` (made only
    /// then) on a thread of its own; a later call hands back what it said.
    /// With `on` false nothing is asked, and an answer still on its way is
    /// dropped.
    pub fn tick<S: Source>(&mut self, on: bool, source: impl FnOnce() -> S) -> Option<String> {
        if !on {
            self.reply = None;
            return None;
        }
        if !self.asked {
            self.asked = true;
            let source = source();
            let (tx, rx) = mpsc::channel();
            let spawned = std::thread::Builder::new()
                .name("update-check".into())
                .spawn(move || {
                    let _ = tx.send(source.latest());
                });
            if spawned.is_ok() {
                self.reply = Some(rx);
            }
        }
        let answer = match self.reply.as_ref()?.try_recv() {
            Ok(answer) => answer,
            Err(mpsc::TryRecvError::Empty) => return None,
            Err(mpsc::TryRecvError::Disconnected) => Err("the check stopped".into()),
        };
        self.reply = None;
        match answer {
            Ok(version) => Some(version),
            Err(e) => {
                crate::diag!("update check: {e}");
                None
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn newer_compares_releases_only() {
        assert!(newer("0.9.58", "0.9.60"));
        assert!(newer("0.9.58", "v0.10.0"));
        assert!(newer("0.9.58", "1.0.0"));
        assert!(!newer("0.9.58", "0.9.58"));
        assert!(!newer("0.9.60", "0.9.58"));
        // A dev build of a release isn't behind that release.
        assert!(!newer("0.9.58-dev", "0.9.58"));
        assert!(newer("0.9.58-dev", "0.9.59"));
        // Only a plain release counts as "out".
        assert!(!newer("0.9.58", "0.9.60-rc1"));
        for bad in [
            "", "latest", "0.9", "0.9.60.1", "0.9.x", "-1.0.0", "0..60", " v ",
        ] {
            assert!(!newer("0.9.58", bad), "{bad:?}");
            assert!(!newer(bad, "0.9.60"), "{bad:?}");
        }
        assert!(!newer("garbage", "0.9.60"));
    }

    #[test]
    fn the_release_json_names_its_tag() {
        let json = br#"{"tag_name":"v0.9.60","name":"Pecking Order 0.9.60","draft":false}"#;
        assert_eq!(tag(json).unwrap(), "0.9.60");
        assert!(tag(br#"{"tag_name":"nightly"}"#).is_err());
        assert!(tag(b"not json").is_err());
        assert!(tag(br#"{"message":"Not Found"}"#).is_err());
    }

    #[test]
    fn the_notice_shows_only_for_a_newer_build() {
        assert_eq!(notice(""), None);
        assert_eq!(notice(THIS), None);
        assert_eq!(notice("0.0.1"), None);
        assert_eq!(notice("999.0.0").map(|n| n.version), Some("999.0.0".into()));
    }

    struct Stub(Arc<AtomicUsize>, &'static str);
    impl Source for Stub {
        fn latest(&self) -> Result<String, String> {
            self.0.fetch_add(1, Ordering::SeqCst);
            Ok(self.1.into())
        }
    }

    fn wait_for(check: &mut Check, on: bool, calls: &Arc<AtomicUsize>) -> Option<String> {
        for _ in 0..500 {
            let c = calls.clone();
            if let Some(v) = check.tick(on, move || Stub(c, "0.9.60")) {
                return Some(v);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        None
    }

    /// Off (the default): no request, however long the game runs. On: one
    /// request a session, its answer handed back once.
    #[test]
    fn with_the_setting_off_no_request_is_made() {
        assert!(
            !crate::ui::Settings::default().check_updates,
            "off by default"
        );
        let calls = Arc::new(AtomicUsize::new(0));
        let made = Arc::new(AtomicUsize::new(0));
        let mut check = Check::default();
        for _ in 0..200 {
            let (c, m) = (calls.clone(), made.clone());
            assert_eq!(
                check.tick(false, move || {
                    m.fetch_add(1, Ordering::SeqCst);
                    Stub(c, "0.9.60")
                }),
                None
            );
        }
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(calls.load(Ordering::SeqCst), 0);
        assert_eq!(made.load(Ordering::SeqCst), 0, "no source was even made");
        assert_eq!(
            wait_for(&mut check, true, &calls).as_deref(),
            Some("0.9.60")
        );
        assert_eq!(wait_for(&mut check, true, &calls), None, "once a session");
        assert_eq!(calls.load(Ordering::SeqCst), 1);
    }
}
