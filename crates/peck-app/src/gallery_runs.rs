//! Finished Gallop Gallery runs, kept with the steering setup they were
//! ridden on so the setups can be compared. The newest runs live in the
//! settings; every run is also appended to `gallery-runs.csv` in the data
//! folder for a spreadsheet.
use crate::steering::{Drift, Scheme};
use peck_session::{ArenaId, GalleryView};
use serde::{Deserialize, Serialize};

/// Runs kept in the settings.
const KEEP: usize = 120;

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    /// The course ridden; runs saved before the Gorge Run were the Gallery.
    #[serde(default = "gallery")]
    pub course: ArenaId,
    /// The level and twist: older runs were Club with none.
    #[serde(default)]
    pub setup: peck_session::gallery::Setup,
    pub scheme: Scheme,
    pub drift: Drift,
    pub pad: bool,
    pub seconds: f32,
    pub hits: u16,
    pub targets: u16,
    pub score: i32,
    pub time_to_hit: f32,
    pub average_speed: f32,
    pub slow_seconds: f32,
    pub fast_seconds: f32,
    pub off_seconds: f32,
    pub line_error: f32,
    pub bumps: u16,
    pub section_hits: [u8; 12],
    /// Seconds since the Unix epoch.
    pub when: u64,
    /// Rockfalls broken, and whether the run reached the finish.
    #[serde(default)]
    pub smashed: u8,
    #[serde(default = "yes")]
    pub cleared: bool,
    /// Hits and targets by drill: ahead, aim off line, turn and hold, high.
    #[serde(default)]
    pub drill_hits: [u8; 4],
    #[serde(default)]
    pub drill_targets: [u8; 4],
    /// Speed gates made, crashes, prospectors hit, and the share of the run
    /// at a gallop.
    #[serde(default)]
    pub gates_made: u8,
    #[serde(default)]
    pub crashes: u8,
    #[serde(default)]
    pub innocents: u8,
    #[serde(default)]
    pub momentum: f32,
    /// Fuses lit, shots taken from feds, and whether the storm caught them.
    #[serde(default)]
    pub fuses: u8,
    #[serde(default)]
    pub shot_hits: u8,
    #[serde(default)]
    pub caught: bool,
}
fn gallery() -> ArenaId {
    ArenaId::Gallery
}
fn yes() -> bool {
    true
}
impl Run {
    pub fn from_view(view: &GalleryView, scheme: Scheme, drift: Drift, pad: bool) -> Self {
        let s = view.stats;
        let dt = 1. / peck_session::HZ as f32;
        Self {
            course: view.map,
            setup: view.setup,
            scheme,
            drift,
            pad,
            seconds: view.elapsed(),
            hits: s.hits,
            targets: s.hits + s.missed,
            score: view.score(),
            time_to_hit: s.time_to_hit(),
            average_speed: s.average_speed(),
            slow_seconds: s.slow_ticks as f32 * dt,
            fast_seconds: s.fast_ticks as f32 * dt,
            off_seconds: s.off_ticks as f32 * dt,
            line_error: s.line_error_m(),
            bumps: s.bumps,
            section_hits: s.section_hits,
            when: std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            smashed: s.smashed,
            cleared: view.cleared(),
            drill_hits: s.drill_hits,
            drill_targets: s.drill_targets,
            gates_made: s.gates_made,
            crashes: s.crashes,
            innocents: s.innocents,
            momentum: s.momentum(),
            fuses: s.fuses,
            shot_hits: s.shot_hits,
            caught: view.caught,
        }
    }
    fn csv_header() -> &'static str {
        "when,scheme,drift,pad,seconds,hits,targets,score,time_to_hit,average_speed,slow_seconds,fast_seconds,off_seconds,line_error,bumps,s1,s2,s3,s4,s5,s6,s7,s8,s9,s10,s11,s12,course,cleared,rockfalls,ahead,off_line,turn_hold,high,gates,crashes,prospectors,momentum,level,twist,fuses,shot,caught\n"
    }
    fn csv(&self) -> String {
        let sections: Vec<String> = self.section_hits.iter().map(u8::to_string).collect();
        format!(
            "{},\"{}\",{},{},{:.2},{},{},{},{:.2},{:.1},{:.2},{:.2},{:.2},{:.2},{},{},\"{}\",{},{},{},{},{},{},{:.2},{},\"{}\",{},{},{}\n",
            self.when,
            self.scheme.label(),
            self.drift.label(),
            self.pad,
            self.seconds,
            self.hits,
            self.targets,
            self.score,
            self.time_to_hit,
            self.average_speed,
            self.slow_seconds,
            self.fast_seconds,
            self.off_seconds,
            self.line_error,
            self.bumps,
            sections.join(","),
            self.course.title(),
            self.cleared,
            self.smashed,
            (0..4)
                .map(|i| format!("{}/{}", self.drill_hits[i], self.drill_targets[i]))
                .collect::<Vec<_>>()
                .join(","),
            self.gates_made,
            self.crashes,
            self.innocents,
            self.momentum,
            self.setup.level.label(),
            self.setup.twist.label(),
            self.fuses,
            self.shot_hits,
            self.caught
        )
    }
}

/// The key a course's best medal is kept under: course and level.
pub fn medal_key(g: &peck_session::GalleryView) -> String {
    format!("{:?}/{:?}", g.map, g.setup.level)
}

/// Keep `run` and append it to the CSV beside the settings.
pub fn record(runs: &mut Vec<Run>, run: Run, dir: &std::path::Path) {
    runs.push(run);
    if runs.len() > KEEP {
        runs.drain(..runs.len() - KEEP);
    }
    let path = dir.join("gallery-runs.csv");
    upgrade_header(&path);
    let fresh = !path.exists();
    if let Ok(mut file) = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
    {
        use std::io::Write;
        if fresh {
            let _ = file.write_all(Run::csv_header().as_bytes());
        }
        let _ = file.write_all(run.csv().as_bytes());
    }
}

/// A log written by an older build keeps its rows, which leave the newer
/// columns empty, under the current header.
fn upgrade_header(path: &std::path::Path) {
    let Ok(text) = std::fs::read_to_string(path) else {
        return;
    };
    let header = Run::csv_header();
    let Some((first, rest)) = text.split_once('\n') else {
        return;
    };
    if first.starts_with("when,") && format!("{first}\n") != header {
        let _ = std::fs::write(path, format!("{header}{rest}"));
    }
}

/// One setup's record: its runs, its best and the median of its last five.
#[derive(Clone, Debug, PartialEq)]
pub struct Summary {
    pub scheme: Scheme,
    pub drift: Drift,
    pub runs: usize,
    pub last: Run,
    pub best_score: i32,
    pub median_score: i32,
    pub median_seconds: f32,
    pub median_hits: f32,
    pub median_time_to_hit: f32,
    pub median_bumps: f32,
}

fn median(mut values: Vec<f32>) -> f32 {
    if values.is_empty() {
        return 0.;
    }
    values.sort_by(f32::total_cmp);
    let n = values.len();
    if n % 2 == 1 {
        values[n / 2]
    } else {
        (values[n / 2 - 1] + values[n / 2]) * 0.5
    }
}

/// A summary for every scheme and drift ridden on `course`, steering
/// schemes in their menu order.
pub fn summaries(
    runs: &[Run],
    course: ArenaId,
    setup: peck_session::gallery::Setup,
) -> Vec<Summary> {
    let mut out = Vec::new();
    for scheme in Scheme::ALL {
        for drift in Drift::ALL {
            let mine: Vec<&Run> = runs
                .iter()
                .filter(|r| {
                    r.course == course && r.setup == setup && r.scheme == scheme && r.drift == drift
                })
                .collect();
            let Some(last) = mine.last() else { continue };
            let recent: Vec<&Run> = mine.iter().rev().take(5).copied().collect();
            let m = |f: fn(&Run) -> f32| median(recent.iter().map(|r| f(r)).collect());
            out.push(Summary {
                scheme,
                drift,
                runs: mine.len(),
                last: **last,
                best_score: mine.iter().map(|r| r.score).max().unwrap_or(0),
                median_score: m(|r| r.score as f32).round() as i32,
                median_seconds: m(|r| r.seconds),
                median_hits: m(|r| f32::from(r.hits)),
                median_time_to_hit: m(|r| r.time_to_hit),
                median_bumps: m(|r| f32::from(r.bumps)),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(scheme: Scheme, score: i32) -> Run {
        Run {
            course: ArenaId::Gallery,
            setup: Default::default(),
            scheme,
            drift: Drift::Gentle,
            pad: false,
            seconds: 50.,
            hits: 20,
            targets: 36,
            score,
            time_to_hit: 1.,
            average_speed: 20.,
            slow_seconds: 0.,
            fast_seconds: 0.,
            off_seconds: 0.,
            line_error: 1.,
            bumps: 0,
            section_hits: [0; 12],
            when: 0,
            smashed: 0,
            cleared: true,
            drill_hits: [0; 4],
            drill_targets: [0; 4],
            gates_made: 0,
            crashes: 0,
            innocents: 0,
            momentum: 0.,
            fuses: 0,
            shot_hits: 0,
            caught: false,
        }
    }

    #[test]
    fn summaries_group_by_setup_with_the_median_of_the_last_five() {
        let mut runs = vec![];
        for score in [100, 900, 200, 300, 400, 500] {
            runs.push(run(Scheme::Keys, score));
        }
        runs.push(run(Scheme::LookToSteer, 700));
        runs.push(Run {
            course: ArenaId::GorgeRun,
            ..run(Scheme::Keys, 5000)
        });
        let s = summaries(&runs, ArenaId::Gallery, Default::default());
        assert_eq!(s.len(), 2);
        assert_eq!(s[0].scheme, Scheme::Keys);
        assert_eq!(s[0].runs, 6);
        assert_eq!(s[0].best_score, 900);
        assert_eq!(s[0].median_score, 400);
        assert_eq!(s[1].last.score, 700);
    }

    #[test]
    fn an_old_header_is_brought_up_to_date() {
        let dir = std::env::temp_dir().join(format!("peck-runs-old-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&dir);
        let path = dir.join("gallery-runs.csv");
        std::fs::write(&path, "when,scheme,score\n1,\"Keys steer\",900\n").unwrap();
        record(&mut Vec::new(), run(Scheme::Keys, 1000), &dir);
        let text = std::fs::read_to_string(&path).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(format!("{}\n", lines[0]), Run::csv_header());
        assert_eq!(lines[1], "1,\"Keys steer\",900");
        assert_eq!(lines.len(), 3);
    }

    #[test]
    fn the_csv_gets_a_header_once() {
        let dir = std::env::temp_dir().join(format!("peck-gallery-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let mut runs = vec![];
        record(&mut runs, run(Scheme::Keys, 1), &dir);
        record(&mut runs, run(Scheme::SteadyAim, 2), &dir);
        let text = std::fs::read_to_string(dir.join("gallery-runs.csv")).unwrap();
        assert_eq!(text.lines().count(), 3);
        assert!(
            text.lines()
                .nth(2)
                .unwrap()
                .contains("Keys steer, steady aim")
        );
        std::fs::remove_dir_all(dir).unwrap();
    }
}
