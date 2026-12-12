//! Recent course runs live in the profile. The full history is appended
//! to gallery-runs.csv beside the settings.
use peck_session::{ArenaId, GalleryView};
use serde::{Deserialize, Serialize};
use std::{
    fs::File,
    io::{self, BufRead, BufReader, Read, Seek, SeekFrom, Write},
    path::Path,
};

/// Runs kept in the settings.
const KEEP: usize = 120;

// Preserve the original profile values and spreadsheet columns for old runs.
// New runs always record Arena FPS with drift off.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum RecordedScheme {
    Keys,
    SteadyAim,
    LookToSteer,
    #[default]
    Arena,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
enum RecordedDrift {
    #[default]
    Off,
    Gentle,
    Firm,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Run {
    /// The course ridden; runs saved before the Gorge Run were the Gallery.
    #[serde(default = "gallery")]
    pub course: ArenaId,
    /// The level and twist: older runs were Club with none.
    #[serde(default)]
    pub setup: peck_session::gallery::Setup,
    #[serde(default)]
    scheme: RecordedScheme,
    #[serde(default)]
    drift: RecordedDrift,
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
    pub fn from_view(view: &GalleryView, pad: bool) -> Self {
        let s = view.stats;
        let dt = 1. / peck_session::HZ as f32;
        Self {
            course: view.map,
            setup: view.setup,
            scheme: RecordedScheme::Arena,
            drift: RecordedDrift::Off,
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
            match self.scheme {
                RecordedScheme::Arena => "Arena FPS",
                RecordedScheme::Keys => "Keys steer",
                RecordedScheme::SteadyAim => "Keys steer, steady aim",
                RecordedScheme::LookToSteer => "Look to steer",
            },
            match (self.scheme, self.drift) {
                (RecordedScheme::Arena, _) | (_, RecordedDrift::Off) => "Off",
                (_, RecordedDrift::Gentle) => "Gentle",
                (_, RecordedDrift::Firm) => "Firm",
            },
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
pub fn record(runs: &mut Vec<Run>, run: Run, dir: &Path) -> io::Result<()> {
    runs.push(run);
    if runs.len() > KEEP {
        runs.drain(..runs.len() - KEEP);
    }
    // A stable lock also covers replacing the CSV during migration.
    let lock = File::options()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(dir.join("gallery-runs.csv.lock"))?;
    lock.try_lock().map_err(io::Error::other)?;
    let path = dir.join("gallery-runs.csv");
    let row = run.csv();
    let file = match File::options().read(true).write(true).open(&path) {
        Ok(file) => file,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            return migrate(&path, io::empty(), &row);
        }
        Err(error) => return Err(error),
    };
    let mut reader = BufReader::new(file);
    let mut first = Vec::new();
    let header = Run::csv_header().trim_end_matches('\n');
    if (&mut reader)
        .take((header.len() + 2) as u64)
        .read_until(b'\n', &mut first)?
        == 0
    {
        return migrate(&path, reader, &row);
    }
    let first = first.strip_suffix(b"\n").unwrap_or(&first);
    let first = first.strip_suffix(b"\r").unwrap_or(first);
    if first == header.as_bytes() {
        return append_row(&mut reader.into_inner(), &row);
    }
    // Each released schema added columns at the end of the previous one.
    const LEGACY_LAST_COLUMNS: [&[u8]; 5] =
        [b",s12", b",rockfalls", b",high", b",momentum", b",twist"];
    if header.as_bytes().starts_with(first)
        && LEGACY_LAST_COLUMNS
            .iter()
            .any(|suffix| first.ends_with(suffix))
    {
        return migrate(&path, reader, &row);
    }
    Err(io::Error::new(
        io::ErrorKind::InvalidData,
        "gallery-runs.csv has an unrecognized header",
    ))
}

/// A log written by an older build keeps its rows, which leave the newer
/// columns empty, under the current header.
fn migrate(path: &Path, mut rows: impl Read, row: &str) -> io::Result<()> {
    crate::clip_export::write_export(path, true, move |file| {
        file.write_all(Run::csv_header().as_bytes())?;
        io::copy(&mut rows, file)?;
        append_row(file, row)
    })
}

fn append_row(file: &mut File, row: &str) -> io::Result<()> {
    let len = file.seek(SeekFrom::End(-1))? + 1;
    let mut tail = [0];
    file.read_exact(&mut tail)?;
    let result = if tail[0] == b'\n' {
        file.write_all(row.as_bytes())
    } else {
        file.write_all(format!("\n{row}").as_bytes())
    };
    if let Err(error) = result {
        // The export lock is still held, so undo a short append if possible.
        file.set_len(len)?;
        return Err(error);
    }
    Ok(())
}

/// Course history at the same level, twist and pair mode.
pub struct Summary {
    pub runs: usize,
    pub clears: usize,
    pub last_score: i32,
    pub best_score: i32,
    pub median_score: i32,
}

pub fn summary(
    runs: &[Run],
    course: ArenaId,
    setup: peck_session::gallery::Setup,
) -> Option<Summary> {
    let matching = runs
        .iter()
        .rev()
        .filter(|r| r.course == course && r.setup == setup);
    let mut scores = [0; 5];
    let mut count = 0;
    let mut clears = 0;
    let mut best_score = i32::MIN;
    for run in matching {
        if count < scores.len() {
            scores[count] = run.score;
        }
        count += 1;
        clears += usize::from(run.cleared);
        best_score = best_score.max(run.score);
    }
    if count == 0 {
        return None;
    }
    let last_score = scores[0];
    let n = count.min(scores.len());
    scores[..n].sort_unstable();
    let middle = f64::from(scores[(n - 1) / 2]) + f64::from(scores[n / 2]);
    Some(Summary {
        runs: count,
        clears,
        last_score,
        best_score,
        median_score: (middle * 0.5).round() as i32,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn folder(tag: &str) -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("peck-gallery-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn run(score: i32) -> Run {
        let view = GalleryView {
            map: ArenaId::Gallery,
            started: Some(0),
            finished: Some(50 * peck_session::HZ),
            ..Default::default()
        };
        Run {
            when: 0,
            score,
            ..Run::from_view(&view, false)
        }
    }

    #[test]
    fn old_profile_metadata_round_trips_and_new_runs_keep_the_csv_layout() {
        let mut saved = serde_json::to_value(run(100)).unwrap();
        for field in ["course", "setup", "scheme", "drift"] {
            saved.as_object_mut().unwrap().remove(field);
        }
        let current: Run = serde_json::from_value(saved.clone()).unwrap();
        assert_eq!(current, run(100));
        assert!(current.csv().starts_with("0,\"Arena FPS\",Off,false,"));
        assert_eq!(
            current.csv().split(',').count(),
            Run::csv_header().split(',').count()
        );
        for (scheme, drift, label) in [
            ("Keys", "Gentle", "Keys steer"),
            ("SteadyAim", "Firm", "Keys steer, steady aim"),
            ("LookToSteer", "Off", "Look to steer"),
        ] {
            saved["scheme"] = scheme.into();
            saved["drift"] = drift.into();
            let old: Run = serde_json::from_value(saved.clone()).unwrap();
            let restored = serde_json::to_value(old).unwrap();
            assert_eq!(restored["scheme"], scheme);
            assert_eq!(restored["drift"], drift);
            assert!(
                old.csv()
                    .starts_with(&format!("0,\"{label}\",{drift},false,"))
            );
        }
    }

    #[test]
    fn course_history_includes_old_controls_and_uses_the_last_five_scores() {
        let mut runs = vec![Run {
            scheme: RecordedScheme::Keys,
            drift: RecordedDrift::Gentle,
            ..run(900)
        }];
        runs.extend([100, 200, 300, 400, 500].map(run));
        runs[1].cleared = false;
        runs.push(Run {
            course: ArenaId::GorgeRun,
            ..run(5000)
        });
        let mut other = run(3000);
        other.setup.level = peck_session::gallery::Level::Pro;
        runs.push(other);
        let mut twist = run(3000);
        twist.setup.twist = peck_session::gallery::RunTwist::Glass;
        runs.push(twist);
        let mut pair = run(3000);
        pair.setup.pair = peck_session::gallery::Pair::Versus;
        runs.push(pair);
        let s = summary(&runs, ArenaId::Gallery, Default::default()).unwrap();
        assert_eq!((s.runs, s.clears), (6, 5));
        assert_eq!(s.best_score, 900);
        assert_eq!(s.last_score, 500);
        assert_eq!(s.median_score, 300);
        assert!(summary(&runs, ArenaId::Narrows, Default::default()).is_none());
    }

    #[test]
    fn an_old_header_is_brought_up_to_date() {
        let dir = folder("old");
        let path = dir.join("gallery-runs.csv");
        let header = Run::csv_header();
        let row = "1,\"Keys steer\",Gentle,false,50,20,36,900";
        for suffix in [",course", ",ahead", ",gates", ",level", ",fuses"] {
            let (legacy, _) = header.split_once(suffix).unwrap();
            fs::write(&path, format!("{legacy}\r\n{row}\r\n")).unwrap();
            let new_run = run(1000);
            record(&mut Vec::new(), new_run, &dir).unwrap();
            assert_eq!(
                fs::read_to_string(&path).unwrap(),
                format!("{header}{row}\r\n{}", new_run.csv()),
            );
        }
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn the_csv_gets_a_header_once() {
        let dir = folder("fresh");
        let mut runs = vec![];
        record(&mut runs, run(1), &dir).unwrap();
        record(&mut runs, run(2), &dir).unwrap();
        let text = std::fs::read_to_string(dir.join("gallery-runs.csv")).unwrap();
        assert_eq!(text.lines().count(), 3);
        assert_eq!(
            text,
            format!("{}{}{}", Run::csv_header(), run(1).csv(), run(2).csv())
        );
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn current_header_appends_to_a_large_history() {
        let dir = folder("large");
        let path = dir.join("gallery-runs.csv");
        let old_run = run(1);
        let history = format!("{}{}", Run::csv_header(), old_run.csv().repeat(25_000));
        fs::write(&path, &history).unwrap();
        let new_run = run(2);
        record(&mut vec![old_run; KEEP], new_run, &dir).unwrap();
        assert_eq!(fs::read_to_string(path).unwrap(), history + &new_run.csv());
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn interrupted_migration_preserves_the_original_and_removes_the_temporary_file() {
        struct Interrupted;
        impl Read for Interrupted {
            fn read(&mut self, _: &mut [u8]) -> io::Result<usize> {
                Err(io::Error::other("simulated read failure"))
            }
        }
        let dir = folder("interrupted");
        let path = dir.join("gallery-runs.csv");
        let (legacy, _) = Run::csv_header().split_once(",course").unwrap();
        let original = format!("{legacy}\n1,Keys\n");
        fs::write(&path, &original).unwrap();
        let rows = b"1,Keys\n".as_slice().chain(Interrupted);
        assert!(migrate(&path, rows, &run(1).csv()).is_err());
        assert_eq!(fs::read_to_string(path).unwrap(), original);
        assert_eq!(fs::read_dir(&dir).unwrap().count(), 1);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unknown_header_is_preserved_and_the_run_stays_in_the_profile() {
        let dir = folder("unknown");
        let path = dir.join("gallery-runs.csv");
        let original = b"when,scheme,extra_column\n1,Keys,custom\n";
        fs::write(&path, original).unwrap();
        let mut runs = vec![];
        let new_run = run(1);
        let error = record(&mut runs, new_run, &dir).unwrap_err();
        assert_eq!(error.kind(), io::ErrorKind::InvalidData);
        assert_eq!(runs, [new_run]);
        assert_eq!(fs::read(path).unwrap(), original);
        fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn an_unwritable_export_keeps_the_newest_profile_runs() {
        let dir = folder("unwritable");
        let path = dir.join("gallery-runs.csv");
        fs::create_dir(&path).unwrap();
        let old_run = run(1);
        let new_run = run(2);
        let mut runs = vec![old_run; KEEP];
        assert!(record(&mut runs, new_run, &dir).is_err());
        assert_eq!(runs.len(), KEEP);
        assert_eq!(runs.last(), Some(&new_run));
        assert!(path.is_dir());
        fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn a_read_only_folder_preserves_the_legacy_csv() {
        use std::os::unix::fs::PermissionsExt;

        let dir = folder("read-only");
        let path = dir.join("gallery-runs.csv");
        let (legacy, _) = Run::csv_header().split_once(",course").unwrap();
        let original = format!("{legacy}\n1,Keys\n");
        fs::write(&path, &original).unwrap();
        File::create(dir.join("gallery-runs.csv.lock")).unwrap();
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o555)).unwrap();
        let mut runs = vec![];
        let new_run = run(1);
        let result = record(&mut runs, new_run, &dir);
        fs::set_permissions(&dir, fs::Permissions::from_mode(0o700)).unwrap();
        let contents = fs::read_to_string(path).unwrap();
        fs::remove_dir_all(dir).unwrap();

        assert_eq!(runs, [new_run]);
        // Privileged test runners may bypass write permissions.
        if let Err(error) = result {
            assert_eq!(error.kind(), io::ErrorKind::PermissionDenied);
            assert_eq!(contents, original);
        }
    }
}
