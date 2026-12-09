//! What the player's last "Test relays" (Settings → Relays) found, kept in
//! the data folder, and the relays each feature skips because of it.
//!
//! The test itself lives in the app (it sends throwaway events only when the
//! player presses the button). This side only reads and writes its record,
//! one line per relay and kind:
//!
//! ```text
//! # unix-time relay kind verdict
//! 1765300000 wss://relay.example.com 30912 works
//! 1765300000 wss://relay.example.com 24133 lost
//! ```
//!
//! A relay that **refused** a kind (answered "not accepted") or **lost** it
//! (said OK but never gave it back) is skipped for that kind by the features
//! that read this: public rooms and the daily friends board. A relay that
//! could not be reached is not skipped: that is usually the network, not the
//! relay. A record older than [`TEST_FRESH`] is forgotten, and a feature never
//! skips every relay it has: with all of them refusing it keeps the list.

use std::path::Path;

/// The record's file in the data folder.
pub const TEST_FILE: &str = "relay-test.txt";
/// How long a test's findings hold.
pub const TEST_FRESH: u64 = 14 * 86_400;

/// What one relay did with one kind.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KindVerdict {
    /// Accepted it and gave it back.
    Works,
    /// Answered "not accepted".
    Refused,
    /// Said OK (or nothing) but never gave it back.
    Lost,
    /// A deletion it accepted but did not carry out.
    Ignored,
    /// Couldn't be reached, or didn't answer in time.
    NoAnswer,
}

impl KindVerdict {
    pub fn as_str(self) -> &'static str {
        match self {
            KindVerdict::Works => "works",
            KindVerdict::Refused => "refused",
            KindVerdict::Lost => "lost",
            KindVerdict::Ignored => "ignored",
            KindVerdict::NoAnswer => "no-answer",
        }
    }

    pub fn parse(s: &str) -> Option<KindVerdict> {
        Some(match s {
            "works" => KindVerdict::Works,
            "refused" => KindVerdict::Refused,
            "lost" => KindVerdict::Lost,
            "ignored" => KindVerdict::Ignored,
            "no-answer" => KindVerdict::NoAnswer,
            _ => return None,
        })
    }

    /// The relay can't be used for this kind.
    pub fn refuses(self) -> bool {
        matches!(self, KindVerdict::Refused | KindVerdict::Lost)
    }
}

/// One line of the record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct KindResult {
    pub url: String,
    pub kind: u16,
    pub verdict: KindVerdict,
    /// When it was tested (unix seconds).
    pub at: u64,
}

fn same(a: &str, b: &str) -> bool {
    fray_relays::normalize_relay_url(a) == fray_relays::normalize_relay_url(b)
}

fn unix_now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// The record in `text`; lines it can't read are skipped.
pub fn parse_relay_tests(text: &str) -> Vec<KindResult> {
    text.lines()
        .filter_map(|line| {
            let line = line.split('#').next()?.trim();
            let mut parts = line.split_whitespace();
            let at = parts.next()?.parse().ok()?;
            let url = parts.next()?;
            let kind = parts.next()?.parse().ok()?;
            let verdict = KindVerdict::parse(parts.next()?)?;
            (url.starts_with("wss://") || url.starts_with("ws://")).then(|| KindResult {
                url: url.to_owned(),
                kind,
                verdict,
                at,
            })
        })
        .collect()
}

/// The record in the data folder (none if there is no file).
pub fn load_relay_tests(dir: &Path) -> Vec<KindResult> {
    std::fs::read_to_string(dir.join(TEST_FILE))
        .map(|t| parse_relay_tests(&t))
        .unwrap_or_default()
}

/// Keep `fresh` in the record: every older line for a relay it names is
/// replaced, other relays' lines stay (until they are stale).
pub fn save_relay_tests(dir: &Path, fresh: &[KindResult]) -> std::io::Result<()> {
    let now = unix_now();
    let mut all: Vec<KindResult> = load_relay_tests(dir)
        .into_iter()
        .filter(|old| old.at + TEST_FRESH > now && !fresh.iter().any(|f| same(&f.url, &old.url)))
        .collect();
    all.extend(fresh.iter().cloned());
    let mut text = String::from(
        "# Pecking Order writes this file from Settings → Relays → Test relays.\n# unix-time relay kind verdict\n",
    );
    for r in &all {
        text.push_str(&format!(
            "{} {} {} {}\n",
            r.at,
            r.url,
            r.kind,
            r.verdict.as_str()
        ));
    }
    std::fs::create_dir_all(dir)?;
    let path = dir.join(TEST_FILE);
    let tmp = path.with_extension("txt.tmp");
    std::fs::write(&tmp, text)?;
    std::fs::rename(&tmp, &path)
}

/// `list` without the relays `record` says refuse or lose `kind` (as of
/// `now`), unless that would leave none.
pub fn skip_refusing_in(
    record: &[KindResult],
    kind: u16,
    list: Vec<String>,
    now: u64,
) -> Vec<String> {
    let refuses = |url: &str| {
        record
            .iter()
            .filter(|r| r.kind == kind && same(&r.url, url) && r.at + TEST_FRESH > now)
            .max_by_key(|r| r.at)
            .is_some_and(|r| r.verdict.refuses())
    };
    let kept: Vec<String> = list.iter().filter(|u| !refuses(u)).cloned().collect();
    if kept.is_empty() { list } else { kept }
}

/// [`skip_refusing_in`] with the record in the data folder `dir`.
pub fn skip_refusing(dir: &Path, kind: u16, list: Vec<String>) -> Vec<String> {
    skip_refusing_in(&load_relay_tests(dir), kind, list, unix_now())
}

/// This player's relays ([`relays`](super::relays)) for `kind`: the ones the
/// last test didn't find refusing it.
pub fn relays_for(dir: &Path, kind: u16) -> Vec<String> {
    skip_refusing(dir, kind, super::relays(dir))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(url: &str, kind: u16, verdict: KindVerdict, at: u64) -> KindResult {
        KindResult {
            url: url.into(),
            kind,
            verdict,
            at,
        }
    }

    fn list(urls: &[&str]) -> Vec<String> {
        urls.iter().map(|u| (*u).to_owned()).collect()
    }

    /// A stubbed test result: the relay that refused public rooms and the one
    /// that lost the board are skipped for those kinds only; an unreachable
    /// one, a stale finding and a relay refusing everything are not.
    #[test]
    fn relays_known_to_refuse_a_kind_are_skipped_for_it() {
        let now = 2_000_000_000;
        let record = [
            r("wss://a.example", 30912, KindVerdict::Refused, now - 60),
            r("wss://a.example", 30913, KindVerdict::Works, now - 60),
            r("wss://b.example/", 30913, KindVerdict::Lost, now - 60),
            r("wss://b.example", 30912, KindVerdict::Works, now - 60),
            r("wss://c.example", 30912, KindVerdict::NoAnswer, now - 60),
            r(
                "wss://d.example",
                30912,
                KindVerdict::Refused,
                now - TEST_FRESH - 1,
            ),
        ];
        let all = list(&[
            "wss://a.example",
            "wss://b.example",
            "wss://c.example",
            "wss://d.example",
        ]);
        assert_eq!(
            skip_refusing_in(&record, 30912, all.clone(), now),
            list(&["wss://b.example", "wss://c.example", "wss://d.example"]),
            "rooms skip a (refused); c (unreachable) and d (stale) stay"
        );
        assert_eq!(
            skip_refusing_in(&record, 30913, all.clone(), now),
            list(&["wss://a.example", "wss://c.example", "wss://d.example"]),
            "the board skips b (lost)"
        );
        assert_eq!(
            skip_refusing_in(&record, 20910, all.clone(), now),
            all,
            "untested kinds skip nothing"
        );
        // A later test that found it working wins.
        let mut again = record.to_vec();
        again.push(r("wss://A.example:443", 30912, KindVerdict::Works, now - 5));
        assert_eq!(skip_refusing_in(&again, 30912, all.clone(), now).len(), 4);
        // Never down to nothing.
        let one = list(&["wss://a.example"]);
        assert_eq!(skip_refusing_in(&record, 30912, one.clone(), now), one);
    }

    #[test]
    fn the_record_saves_merges_and_reads_back() {
        let dir = std::env::temp_dir().join(format!("peck-relay-tests-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let now = unix_now();
        save_relay_tests(
            &dir,
            &[
                r("wss://a.example", 30912, KindVerdict::Refused, now),
                r("wss://b.example", 30912, KindVerdict::Works, now),
            ],
        )
        .unwrap();
        // Testing a again replaces a's lines and keeps b's.
        save_relay_tests(&dir, &[r("wss://a.example", 30913, KindVerdict::Lost, now)]).unwrap();
        let back = load_relay_tests(&dir);
        assert_eq!(
            back,
            [
                r("wss://b.example", 30912, KindVerdict::Works, now),
                r("wss://a.example", 30913, KindVerdict::Lost, now),
            ]
        );
        std::fs::write(
            dir.join(TEST_FILE),
            "junk\n12 wss://x.example 30912 works\n",
        )
        .unwrap();
        assert_eq!(load_relay_tests(&dir).len(), 1, "junk lines are skipped");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
