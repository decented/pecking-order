//! The replay library's files: a small result card beside each recording
//! (`match-….peck.json`), Keep and Delete, the start-up trim, and clearing
//! recordings that no longer open.
//!
//! The card is the app's own note. The recording stays exactly as the
//! simulation wrote it, so it replays the same with or without one. A
//! recording made before cards existed gets one the first time the library
//! lists it, worked out by replaying it to the end.
use crate::viewer::ReplayKind;
use serde::{Deserialize, Serialize};
use std::{
    fs,
    path::{Path, PathBuf},
    time::{Duration, SystemTime, UNIX_EPOCH},
};

/// The library keeps at most this many recordings…
pub const MAX_FILES: usize = 50;
/// …taking up at most this much room. Kept (starred) ones are never
/// trimmed, even past either limit.
pub const MAX_BYTES: u64 = 1 << 30;

/// How the match went for the rider who recorded it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReplayResult {
    pub place: u8,
    pub field: u8,
    pub tied: bool,
    pub won: bool,
    /// Team Frag: `won` is the side's result, and the place isn't shown.
    pub team: bool,
    pub frags: u32,
    /// Medals earned, counting repeats.
    pub medals: u32,
}

/// The card beside a recording. Every field is optional on read, so a card
/// from a later build (or a half-written one) still opens.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct ReplayMeta {
    pub kind: Option<ReplayKind>,
    /// "Speed kills", "Team Frag", "King of the Cake" or "House rules".
    pub mode: Option<String>,
    pub arena: Option<String>,
    /// Unix seconds when the match began.
    pub date: u64,
    pub result: Option<ReplayResult>,
    /// Kept: the trim never removes it.
    pub starred: bool,
    /// Worked out from an older recording, not written as it was played.
    pub derived: bool,
}

impl ReplayMeta {
    /// "2nd of 4 · 6 frags · 2 medals", "Won · 6 frags", or empty.
    pub fn result_line(&self) -> String {
        let Some(r) = self.result else {
            return String::new();
        };
        let mut parts = Vec::new();
        if r.team {
            parts.push(if r.won { "Won" } else { "Lost" }.to_owned());
        } else if r.field > 1 {
            let tie = if r.tied { "=" } else { "" };
            parts.push(format!("{tie}{} of {}", ordinal(r.place), r.field));
        }
        parts.push(match r.frags {
            1 => "1 frag".to_owned(),
            n => format!("{n} frags"),
        });
        match r.medals {
            0 => {}
            1 => parts.push("1 medal".into()),
            n => parts.push(format!("{n} medals")),
        }
        parts.join("  ·  ")
    }
}

/// "2nd", "3rd", "11th", "21st".
pub fn ordinal(place: u8) -> String {
    let suffix = match (place % 10, place % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{place}{suffix}")
}

/// Where a recording's card lives: beside it, `name.peck.json`.
pub fn sidecar(recording: &Path) -> PathBuf {
    let mut name = recording.as_os_str().to_owned();
    name.push(".json");
    PathBuf::from(name)
}

pub fn read_meta(recording: &Path) -> Option<ReplayMeta> {
    let bytes = fs::read(sidecar(recording)).ok()?;
    serde_json::from_slice(&bytes).ok()
}

/// Write `meta` beside `recording`, whole or not at all.
pub fn write_meta(recording: &Path, meta: &ReplayMeta) -> std::io::Result<()> {
    let path = sidecar(recording);
    let mut temporary = path.as_os_str().to_owned();
    temporary.push(".tmp");
    let temporary = PathBuf::from(temporary);
    fs::write(&temporary, serde_json::to_vec_pretty(meta)?)?;
    fs::rename(&temporary, &path)
}

/// Change the card beside `recording` with `edit`, starting from `fallback`
/// when it has none yet.
pub fn update_meta(
    recording: &Path,
    fallback: impl FnOnce() -> ReplayMeta,
    edit: impl FnOnce(&mut ReplayMeta),
) -> std::io::Result<ReplayMeta> {
    let mut meta = read_meta(recording).unwrap_or_else(fallback);
    edit(&mut meta);
    write_meta(recording, &meta)?;
    Ok(meta)
}

pub fn unix_now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Remove a recording and its card: the player's confirmed Delete, or the
/// trim. Only `.peck` files.
pub fn delete_recording(recording: &Path) -> std::io::Result<()> {
    if recording.extension().is_none_or(|ext| ext != "peck") {
        return Err(std::io::Error::other("not a recording"));
    }
    fs::remove_file(recording)?;
    match fs::remove_file(sidecar(recording)) {
        Err(error) if error.kind() != std::io::ErrorKind::NotFound => Err(error),
        _ => Ok(()),
    }
}

/// Whether a recording opens and holds at least one verified tick: what the
/// library lists.
pub fn readable(recording: &Path) -> bool {
    peck_session::Playback::open(recording).is_ok_and(|mut track| track.advance().unwrap_or(false))
}

/// Recordings that don't open: older formats, empty or broken files.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Unreadable {
    pub paths: Vec<PathBuf>,
    pub bytes: u64,
}

impl Unreadable {
    /// "3 old or unreadable recordings · 21 MB".
    pub fn label(&self) -> String {
        let count = self.paths.len();
        let noun = if count == 1 {
            "recording"
        } else {
            "recordings"
        };
        format!(
            "{count} old or unreadable {noun}  ·  {}",
            size_label(self.bytes)
        )
    }
}

/// "21 MB", "840 KB", "1.2 GB".
pub fn size_label(bytes: u64) -> String {
    const MB: u64 = 1 << 20;
    if bytes >= 1 << 30 {
        format!("{:.1} GB", bytes as f64 / f64::from(1u32 << 30))
    } else if bytes >= MB {
        format!("{} MB", bytes.div_ceil(MB))
    } else {
        format!("{} KB", bytes.div_ceil(1024).max(1))
    }
}

/// Remove the recordings the library reported unreadable, after the
/// player confirmed. Each is checked again first: one that now opens (or is
/// no longer a recording in this folder) stays. Returns how many went.
pub fn remove_unreadable(folder: &Path, unreadable: &Unreadable) -> usize {
    unreadable
        .paths
        .iter()
        .filter(|path| path.parent() == Some(folder) && !readable(path))
        .filter(|path| delete_recording(path).is_ok())
        .count()
}

/// How old a recording with no header must be before the start-up sweep
/// removes it: a match just started may not have flushed its first bytes.
pub const EMPTY_AFTER: Duration = Duration::from_secs(10 * 60);

/// Whether `recording` never got its header: empty (a session killed
/// before its first write reached the disk), cut short of the 8-byte
/// magic, or not starting with a recording's "PECKRE".
fn headerless(recording: &Path) -> bool {
    use std::io::Read;
    let Ok(file) = fs::File::open(recording) else {
        return false;
    };
    let mut magic = Vec::with_capacity(8);
    if file.take(8).read_to_end(&mut magic).is_err() {
        return false;
    }
    magic.len() < 8 || !magic.starts_with(b"PECKRE")
}

/// The start-up sweep: remove the recordings in `folder` that never got a
/// header ([`headerless`]) and were last written over [`EMPTY_AFTER`] ago.
/// Never one with a card beside it (a kept one's star lives there), nor
/// one named in `keep`. Run it only while this game holds the data
/// folder's instance lock, so no other game is writing here. Returns how
/// many went.
pub fn sweep_empty(folder: &Path, keep: &[&str]) -> usize {
    sweep_empty_at(folder, keep, SystemTime::now(), EMPTY_AFTER)
}

pub fn sweep_empty_at(folder: &Path, keep: &[&str], now: SystemTime, after: Duration) -> usize {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    entries
        .flatten()
        .filter(|entry| {
            let path = entry.path();
            // Not following links: only a regular file of its own.
            let regular = entry.metadata().ok().filter(fs::Metadata::is_file);
            path.extension().is_some_and(|ext| ext == "peck")
                && path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .is_some_and(|n| !keep.contains(&n))
                && !sidecar(&path).exists()
                && regular
                    .and_then(|m| m.modified().ok())
                    .and_then(|at| now.duration_since(at).ok())
                    .is_some_and(|age| age >= after)
                && headerless(&path)
        })
        .filter(|entry| fs::remove_file(entry.path()).is_ok())
        .count()
}

/// One recording as the trim sees it.
struct Held {
    path: PathBuf,
    modified: SystemTime,
    bytes: u64,
    starred: bool,
}

/// Trim `folder` to [`MAX_FILES`] recordings and [`MAX_BYTES`], removing
/// the oldest first. Never a kept one, nor one named in `keep` (the movement
/// course's best lap, which its pace marker reads). Only recordings this
/// build wrote a card for as they were played are trimmed or counted: ones
/// that were there before (no card, or a card worked out afterwards) are the
/// player's to remove, never the trim's. Returns how many went.
pub fn trim(folder: &Path, keep: &[&str]) -> usize {
    trim_to(folder, keep, MAX_FILES, MAX_BYTES)
}

pub fn trim_to(folder: &Path, keep: &[&str], max_files: usize, max_bytes: u64) -> usize {
    let Ok(entries) = fs::read_dir(folder) else {
        return 0;
    };
    let mut held: Vec<Held> = entries
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "peck") {
                return None;
            }
            let meta = entry.metadata().ok().filter(fs::Metadata::is_file)?;
            let name = path.file_name()?.to_str()?;
            // Older recordings stay out of the trim altogether.
            let card = read_meta(&path).filter(|m| !m.derived)?;
            let starred = keep.contains(&name) || card.starred;
            Some(Held {
                modified: meta.modified().unwrap_or(UNIX_EPOCH),
                bytes: meta.len(),
                starred,
                path,
            })
        })
        .collect();
    // Oldest first; the file name (which carries the start time) breaks ties.
    held.sort_by(|a, b| a.modified.cmp(&b.modified).then(a.path.cmp(&b.path)));
    let mut count = held.len();
    let mut bytes: u64 = held.iter().map(|h| h.bytes).sum();
    let mut removed = 0;
    for h in held.iter().filter(|h| !h.starred) {
        if count <= max_files && bytes <= max_bytes {
            break;
        }
        if delete_recording(&h.path).is_ok() {
            count -= 1;
            bytes = bytes.saturating_sub(h.bytes);
            removed += 1;
        }
    }
    removed
}

/// Work out the card for a recording made before cards existed: its kind
/// from who joined at the start, and the result for the first rider (the
/// one who recorded it) by replaying it to the end. `None` if it doesn't
/// open. A match that never finished gets a card with no result.
pub fn derive_meta(recording: &Path, keep_going: impl Fn() -> bool) -> Option<ReplayMeta> {
    let mut track = peck_session::Playback::open(recording).ok()?;
    if !track.advance().ok()? {
        return None;
    }
    let kind = crate::viewer::kind_at_start(&track.game);
    let rules = track.game.rules();
    let mut meta = ReplayMeta {
        kind: Some(kind),
        mode: crate::viewer::mode_name(&track.game),
        arena: Some(rules.map.title().to_owned()),
        date: fs::metadata(recording)
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map_or(0, |d| d.as_secs()),
        derived: true,
        ..Default::default()
    };
    if matches!(kind, ReplayKind::Practice | ReplayKind::TargetPractice) {
        return Some(meta);
    }
    let mut log = peck_session::KillLog::default();
    let mut tick = 0u32;
    while track.advance().unwrap_or(false) {
        log.merge(track.game.kill_records().copied());
        tick += 1;
        if tick.is_multiple_of(600) && !keep_going() {
            return None;
        }
    }
    let me = track.rider?;
    if track.game.outcome().is_none() {
        return Some(meta);
    }
    let scores: Vec<_> = track.game.scores().collect();
    let summary = crate::progression::MatchSummary::new(rules.map, me, &scores, log.records(), 0.)?;
    meta.result = Some(ReplayResult::from_summary(
        &summary,
        rules.mode == peck_session::Mode::Cake,
    ));
    Some(meta)
}

impl ReplayResult {
    /// From the match's summary. King of the Cake places by cake points,
    /// which the summary's caller sets.
    pub fn from_summary(summary: &crate::progression::MatchSummary, cake_unplaced: bool) -> Self {
        Self {
            place: if cake_unplaced { 0 } else { summary.place },
            field: if cake_unplaced { 0 } else { summary.field },
            tied: summary.tied,
            won: summary.won,
            team: summary.team_match,
            frags: summary.frags,
            medals: summary.medals.iter().map(|(_, n)| n).sum(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Action, Rules, Runner};
    use std::fs::{File, FileTimes};
    use std::time::Duration;

    fn folder(tag: &str) -> PathBuf {
        let dir =
            std::env::temp_dir().join(format!("peck-replay-files-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("records")).unwrap();
        dir
    }

    fn aged(path: &Path, seconds: u64) {
        File::options()
            .write(true)
            .open(path)
            .unwrap()
            .set_times(FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(seconds)))
            .unwrap();
    }

    /// A short real recording, renamed to `name`.
    fn record(dir: &Path, name: &str, rules: Rules, ticks: u32) -> PathBuf {
        let mut runner = Runner::new(dir, rules, 7).unwrap();
        runner.events.push(Action::Join(1));
        for _ in 0..ticks {
            runner.step().unwrap();
        }
        runner.flush().unwrap();
        let recorded = runner.path.clone();
        drop(runner);
        let path = dir.join("records").join(name);
        fs::rename(recorded, &path).unwrap();
        path
    }

    #[test]
    fn sixty_recordings_trim_to_fifty_and_keep_both_starred() {
        let dir = folder("trim");
        let records = dir.join("records");
        for i in 0..60u64 {
            let path = records.join(format!("match-{i:03}.peck"));
            fs::write(&path, vec![0u8; 64]).unwrap();
            // Each written by this build, with its card as it was played.
            fs::write(sidecar(&path), b"{}").unwrap();
            aged(&path, 1_000 + i);
        }
        // The two oldest are kept: the trim must step past them.
        for i in [0, 1] {
            let path = records.join(format!("match-{i:03}.peck"));
            write_meta(
                &path,
                &ReplayMeta {
                    starred: true,
                    ..Default::default()
                },
            )
            .unwrap();
        }
        assert_eq!(trim(&records, &[]), 10);
        let left: Vec<String> = fs::read_dir(&records)
            .unwrap()
            .flatten()
            .map(|e| e.file_name().to_string_lossy().into_owned())
            .filter(|n| n.ends_with(".peck"))
            .collect();
        assert_eq!(left.len(), 50);
        for kept in ["match-000.peck", "match-001.peck"] {
            assert!(left.iter().any(|n| n == kept), "{kept} was trimmed");
            assert!(records.join(format!("{kept}.json")).exists());
        }
        // The oldest unkept ones went, the newest stayed.
        assert!(!left.iter().any(|n| n == "match-002.peck"));
        assert!(!left.iter().any(|n| n == "match-011.peck"));
        assert!(left.iter().any(|n| n == "match-012.peck"));
        assert!(left.iter().any(|n| n == "match-059.peck"));
        // Already within the limits: nothing more goes.
        assert_eq!(trim(&records, &[]), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_trim_never_touches_or_counts_recordings_from_before_cards() {
        let dir = folder("older");
        let records = dir.join("records");
        // 55 older recordings: 50 with no card, 5 with a card worked out later.
        for i in 0..55u64 {
            let path = records.join(format!("old-{i:03}.peck"));
            fs::write(&path, vec![0u8; 100]).unwrap();
            if i >= 50 {
                fs::write(sidecar(&path), br#"{"derived":true}"#).unwrap();
            }
            aged(&path, 10 + i);
        }
        // Three new ones with their own cards, well within the limits.
        for i in 0..3u64 {
            let path = records.join(format!("new-{i}.peck"));
            fs::write(&path, vec![0u8; 100]).unwrap();
            fs::write(sidecar(&path), b"{}").unwrap();
            aged(&path, 100 + i);
        }
        assert_eq!(trim(&records, &[]), 0, "the older ones don't count");
        assert_eq!(fs::read_dir(&records).unwrap().count(), 55 + 5 + 3 + 3);
        // Over the limit, only new ones go, oldest first.
        assert_eq!(trim_to(&records, &[], 2, u64::MAX), 1);
        assert!(!records.join("new-0.peck").exists());
        assert!((0..55).all(|i| records.join(format!("old-{i:03}.peck")).exists()));
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_trim_holds_the_size_limit_and_spares_named_files() {
        let dir = folder("bytes");
        let records = dir.join("records");
        for i in 0..5u64 {
            let path = records.join(format!("match-{i}.peck"));
            fs::write(&path, vec![0u8; 1000]).unwrap();
            fs::write(sidecar(&path), b"{}").unwrap();
            aged(&path, 10 + i);
        }
        // 5000 bytes against a 2500-byte cap: three go, but not match-0,
        // the best lap.
        assert_eq!(trim_to(&records, &["match-0.peck"], 50, 2500), 3);
        assert!(records.join("match-0.peck").exists());
        assert!(!records.join("match-1.peck").exists());
        assert!(
            !records.join("match-1.peck.json").exists(),
            "its card goes too"
        );
        assert!(!records.join("match-3.peck").exists());
        assert!(records.join("match-4.peck").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn three_broken_files_are_reported_and_only_they_are_removed() {
        let dir = folder("unreadable");
        let records = dir.join("records");
        let good = [
            record(&dir, "match-a.peck", Rules::default(), 30),
            record(
                &dir,
                "match-b.peck",
                Rules {
                    bots: 2,
                    ..Default::default()
                },
                30,
            ),
        ];
        fs::write(records.join("match-x.peck"), b"not a recording").unwrap();
        fs::write(records.join("match-y.peck"), b"").unwrap();
        fs::write(records.join("match-z.peck"), b"PECKREC3 an old one").unwrap();
        let mut unreadable = None;
        let mut listed = 0;
        crate::viewer::scan_saved_replays(&records, |item| {
            match item {
                crate::viewer::ScanItem::Replay(_) => listed += 1,
                crate::viewer::ScanItem::Unreadable(u) => unreadable = Some(u),
                crate::viewer::ScanItem::Listed | crate::viewer::ScanItem::Meta(..) => {}
            }
            true
        });
        assert_eq!(listed, 2);
        let unreadable = unreadable.expect("the scan reports unreadable files");
        assert_eq!(unreadable.paths.len(), 3);
        assert!(
            unreadable
                .label()
                .starts_with("3 old or unreadable recordings")
        );
        assert_eq!(remove_unreadable(&records, &unreadable), 3);
        for path in &good {
            assert!(path.exists());
            assert!(readable(path));
        }
        let left = fs::read_dir(&records)
            .unwrap()
            .flatten()
            .filter(|e| e.path().extension().is_some_and(|x| x == "peck"))
            .count();
        assert_eq!(left, 2);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_recording_that_opens_again_is_not_removed() {
        let dir = folder("recheck");
        let records = dir.join("records");
        let good = record(&dir, "match-a.peck", Rules::default(), 10);
        let stale = Unreadable {
            paths: vec![good.clone(), dir.join("elsewhere.peck")],
            bytes: 1,
        };
        fs::write(dir.join("elsewhere.peck"), b"x").unwrap();
        assert_eq!(remove_unreadable(&records, &stale), 0);
        assert!(good.exists() && dir.join("elsewhere.peck").exists());
        fs::remove_dir_all(dir).unwrap();
    }

    /// Round 20: killed sessions leave empty recordings. The start-up
    /// sweep removes old ones with no header, and keeps fresh ones (a match
    /// may be about to write), starred and card-backed ones, named ones,
    /// real recordings however old, and anything not a recording.
    #[test]
    fn the_sweep_removes_old_empty_recordings_only() {
        let dir = folder("sweep");
        let records = dir.join("records");
        let now = SystemTime::now();
        let hour = 3600;
        let ago = now.duration_since(UNIX_EPOCH).unwrap().as_secs() - hour;
        let empty = |name: &str, bytes: &[u8], old: bool| {
            let path = records.join(name);
            fs::write(&path, bytes).unwrap();
            if old {
                aged(&path, ago);
            }
            path
        };
        let gone = [
            empty("match-empty.peck", b"", true),
            empty("match-short.peck", b"PECK", true),
            empty("match-junk.peck", b"not a recording at all", true),
        ];
        let fresh = empty("match-fresh.peck", b"", false);
        let starred = empty("match-starred.peck", b"", true);
        fs::write(sidecar(&starred), br#"{"starred":true}"#).unwrap();
        let carded = empty("match-carded.peck", b"", true);
        fs::write(sidecar(&carded), b"{}").unwrap();
        let named = empty("match-best-lap.peck", b"", true);
        let other = empty("notes.txt", b"", true);
        let real = record(&dir, "match-real.peck", Rules::default(), 10);
        aged(&real, ago);
        assert_eq!(
            sweep_empty_at(&records, &["match-best-lap.peck"], now, EMPTY_AFTER),
            3
        );
        for path in &gone {
            assert!(!path.exists(), "{path:?} stayed");
        }
        for path in [&fresh, &starred, &carded, &named, &other, &real] {
            assert!(path.exists(), "{path:?} went");
        }
        assert!(sidecar(&starred).exists() && sidecar(&carded).exists());
        assert!(readable(&real));
        // Once the fresh one is old too, it goes; a second sweep finds
        // nothing more.
        let later = now + EMPTY_AFTER + Duration::from_secs(1);
        assert_eq!(
            sweep_empty_at(&records, &["match-best-lap.peck"], later, EMPTY_AFTER),
            1
        );
        assert!(!fresh.exists());
        assert_eq!(sweep_empty(&records, &["match-best-lap.peck"]), 0);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn cards_round_trip_and_read_leniently() {
        let dir = folder("cards");
        let path = dir.join("records").join("match-1.peck");
        fs::write(&path, b"x").unwrap();
        let meta = ReplayMeta {
            kind: Some(ReplayKind::Lan),
            mode: Some("Speed kills".into()),
            arena: Some("The Coop".into()),
            date: 1_800_000_000,
            result: Some(ReplayResult {
                place: 2,
                field: 4,
                frags: 6,
                medals: 2,
                ..Default::default()
            }),
            starred: false,
            derived: false,
        };
        write_meta(&path, &meta).unwrap();
        assert_eq!(read_meta(&path), Some(meta.clone()));
        assert_eq!(meta.result_line(), "2nd of 4  ·  6 frags  ·  2 medals");
        fs::write(sidecar(&path), br#"{"starred": true, "later": 3}"#).unwrap();
        assert!(read_meta(&path).unwrap().starred);
        let kept = update_meta(&path, ReplayMeta::default, |m| m.starred = false).unwrap();
        assert!(!kept.starred);
        delete_recording(&path).unwrap();
        assert!(!path.exists() && !sidecar(&path).exists());
        assert!(
            delete_recording(&sidecar(&path)).is_err(),
            "only recordings"
        );
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_old_finished_match_gets_its_result_worked_out() {
        let dir = folder("derive");
        // A short match against bots, played out to its end.
        let mut runner = Runner::new(
            &dir,
            Rules {
                bots: 3,
                seats: 4,
                ..Default::default()
            },
            5,
        )
        .unwrap();
        runner.events.push(Action::Join(1));
        let mut ticks = 0;
        while runner.game.outcome().is_none() && ticks < 60 * 60 * 15 {
            runner.step().unwrap();
            ticks += 1;
        }
        runner.flush().unwrap();
        let path = runner.path.clone();
        let finished = runner.game.outcome().is_some();
        let own = runner.game.scores().find(|s| s.id == 1).unwrap().frags;
        drop(runner);
        let meta = derive_meta(&path, || true).unwrap();
        assert_eq!(meta.kind, Some(ReplayKind::Solo));
        assert!(meta.derived);
        if finished {
            let result = meta.result.expect("a finished match has a result");
            assert_eq!(result.field, 4);
            assert_eq!(result.frags, own.max(0) as u32);
        }
        fs::remove_dir_all(dir).unwrap();
    }
}
