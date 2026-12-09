//! Ghost riders: your best clean run on a course, ridden beside you, and
//! the daily gorge, a course, level and twist picked by the date.
//!
//! The ghost lives only on this machine. Each tick of a run keeps the
//! rider as other riders are sent ([`Remote`]); the best-scoring clean run
//! at a course, level and twist is saved beside the settings, and the next
//! run there draws it as one more rider who can't be hit.

use std::path::{Path, PathBuf};

use peck_session::gallery::{Level, RunTwist, Setup};
use peck_session::{ArenaId, GalleryView, HZ, Remote, Snapshot};
use serde::{Deserialize, Serialize};

/// The ghost's rider id: below the course's target seats, above any player.
pub const GHOST_ID: u64 = 999;
/// The longest run kept, in ticks: ten minutes.
const LONGEST: usize = 10 * 60 * HZ as usize;
/// Closer than this to you, the ghost hides, so it never fills the view.
const HIDE_WITHIN: f32 = 2.5;

#[derive(Clone, Serialize, Deserialize)]
pub struct Ghost {
    pub score: i32,
    pub ticks: u32,
    /// Each tick: how far down the course, and the rider.
    frames: Vec<(f32, Remote)>,
}

/// The ghost for this course, and the run being kept.
#[derive(Default)]
pub struct Ghosts {
    key: Option<String>,
    best: Option<Ghost>,
    taking: Vec<(f32, Remote)>,
    /// The run being kept: (run number, start tick).
    run: Option<(u16, u32)>,
    saved: Option<(u16, u32)>,
    /// A new best was just saved, for the results.
    pub beaten: bool,
    /// ...and it beat an earlier ghost here, not just the first run.
    pub beat_previous: bool,
}

impl Ghosts {
    /// Keep the run so far and put the ghost in `frame`. Returns how far
    /// behind the ghost you are, in seconds (less than nothing is ahead).
    pub fn observe(&mut self, frame: &mut Snapshot, key: &str, dir: &Path) -> Option<f32> {
        let g = frame.gallery.as_ref()?;
        // Riders sharing a course race each other, not a ghost.
        if g.shared() {
            return None;
        }
        if self.key.as_deref() != Some(key) {
            self.key = Some(key.to_owned());
            self.best = load(&path(dir, key));
            self.taking.clear();
            self.run = None;
            self.saved = None;
            self.beaten = false;
            self.beat_previous = false;
        }
        let start = g.started?;
        let run = (g.runs, start);
        if self.run != Some(run) {
            self.run = Some(run);
            self.taking.clear();
            self.beaten = false;
            self.beat_previous = false;
        }
        let now = g.finished.unwrap_or(g.tick).saturating_sub(start) as usize;
        if g.finished.is_none() && self.taking.len() < LONGEST {
            while self.taking.len() <= now {
                let mut remote = Remote::from_rider(GHOST_ID, frame.own, g.tick);
                remote.last_shot = 0;
                self.taking.push((g.along, remote));
            }
        }
        if g.finished.is_some() && self.saved != Some(run) {
            self.saved = Some(run);
            if clean(g)
                && self.best.as_ref().is_none_or(|b| g.score() > b.score)
                && !self.taking.is_empty()
            {
                let ghost = Ghost {
                    score: g.score(),
                    ticks: now as u32,
                    frames: std::mem::take(&mut self.taking),
                };
                save(&path(dir, key), &ghost);
                self.beat_previous = self.best.is_some();
                self.best = Some(ghost);
                self.beaten = true;
            }
        }
        let best = self.best.as_ref()?;
        // The ghost rides on until its own finish, then waits there.
        let at = now.min(best.frames.len().saturating_sub(1));
        if g.finished.is_none()
            && let Some((_, remote)) = best.frames.get(at)
            && remote.position().distance(frame.own.pos) > HIDE_WITHIN
        {
            // Bands of light sweep up it, so it reads as a ghost.
            let mut ghost = *remote;
            ghost.motion = ghost.motion.with_shield();
            frame.others.push(ghost);
        }
        // When the ghost was where you are now.
        let along = g.along;
        let then = best
            .frames
            .iter()
            .position(|(a, _)| *a >= along)
            .unwrap_or(best.frames.len());
        Some((now as f32 - then as f32) / HZ as f32)
    }

    /// The ghost's score at this course, if there is one.
    pub fn best_score(&self) -> Option<i32> {
        self.best.as_ref().map(|b| b.score)
    }
}

/// A run worth keeping as a ghost: it reached the end.
fn clean(g: &GalleryView) -> bool {
    g.blocked_by.is_none() && !g.caught && !g.shattered
}

/// Where a course's ghost is kept.
fn path(dir: &Path, key: &str) -> PathBuf {
    let name: String = key
        .chars()
        .map(|c| if c.is_ascii_alphanumeric() { c } else { '-' })
        .collect();
    dir.join("ghosts").join(format!("{name}.ghost"))
}

fn load(path: &Path) -> Option<Ghost> {
    let bytes = std::fs::read(path).ok()?;
    peck_session::decode(&bytes, bytes.len() as u64 + 1)
}

fn save(path: &Path, ghost: &Ghost) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, peck_session::encode(ghost));
}

/// The key a ghost is kept under: the course, level and twist, or the day.
pub fn key(g: &GalleryView, daily: Option<u64>) -> String {
    match daily {
        Some(day) => format!("daily/{day}"),
        None => format!("{:?}/{:?}/{:?}", g.map, g.setup.level, g.setup.twist),
    }
}

/// Today, as days since 1970 (UTC).
pub fn today() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() / 86_400)
}

/// The daily gorge on `day`: one of the gorges, at a level and twist the
/// date picks, the same for everyone.
pub fn daily(day: u64) -> (ArenaId, Setup) {
    // A small mix, so neighbouring days differ in more than one way.
    let mut h = day.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    h ^= h >> 29;
    let map = peck_session::gallery::SERIES[(h % 2) as usize];
    let level = Level::ALL[((h >> 8) % Level::ALL.len() as u64) as usize];
    let twist = RunTwist::ALL[((h >> 16) % RunTwist::ALL.len() as u64) as usize];
    (
        map,
        Setup {
            level,
            twist,
            ..Setup::default()
        },
    )
}

/// The day as the HUD shows it, such as "6 Dec".
pub fn day_label(day: u64) -> String {
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = day as i64 + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    const MONTHS: [&str; 12] = [
        "Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec",
    ];
    format!("{d} {}", MONTHS[(m - 1) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_daily_gorge_is_the_same_all_day_and_varies_by_day() {
        let a = daily(20_428);
        let b = daily(20_428);
        assert_eq!(a.0, b.0);
        assert_eq!(a.1.byte(), b.1.byte());
        let week: std::collections::HashSet<_> = (20_400..20_414)
            .map(|d| (daily(d).0 as u8, daily(d).1.byte()))
            .collect();
        assert!(week.len() > 4, "a fortnight has {} setups", week.len());
        let maps: std::collections::HashSet<_> =
            (20_400..20_414).map(|d| daily(d).0 as u8).collect();
        assert_eq!(maps.len(), 2, "both gorges come up");
    }

    #[test]
    fn day_labels_read_as_dates() {
        assert_eq!(day_label(0), "1 Jan");
        // 2026-12-06.
        assert_eq!(day_label(20_793), "6 Dec");
    }
}
