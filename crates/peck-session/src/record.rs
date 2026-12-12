use peck_core::{authority::*, *};
use serde::{Deserialize, Serialize};
use std::{
    fs::{self, File},
    io::{BufReader, BufWriter, ErrorKind, Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
#[derive(Clone, Serialize, Deserialize)]
pub enum Action {
    Join(u64),
    Leave(u64, String),
    Input(u64, Vec<u8>),
}
impl Action {
    fn event(&self) -> Event {
        match self {
            Self::Join(id) => Event::Joined(Player {
                id: PlayerId(*id),
                identity: None,
                metadata: vec![],
            }),
            Self::Leave(id, reason) => Event::Left {
                player: PlayerId(*id),
                reason: reason.clone(),
            },
            Self::Input(id, b) => Event::Message {
                player: PlayerId(*id),
                delivery: Delivery::Lossy,
                bytes: b.clone(),
            },
        }
    }
}
pub fn data_dir() -> PathBuf {
    let path_var = |name| {
        std::env::var_os(name)
            .filter(|path| !path.is_empty())
            .map(PathBuf::from)
    };
    if let Some(path) = path_var("PECK_DATA_DIR") {
        return path;
    }
    let absolute_path_var = |name| path_var(name).filter(|path| path.is_absolute());
    #[cfg(windows)]
    let base = absolute_path_var("LOCALAPPDATA")
        .or_else(|| absolute_path_var("APPDATA"))
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(windows))]
    let base = absolute_path_var("XDG_DATA_HOME")
        .or_else(|| absolute_path_var("HOME").map(|home| home.join(".local/share")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("pecking-order")
}
/// From v43 the header names the rules version. Versions 40 to 42 all wrote
/// `PECKRE40`; only v40 was released with it, so that header replays as v40.
const MAGIC: &[u8; 8] = b"PECKRE66";
const MAX_FRAME_BYTES: usize = 1024 * 1024;

fn frame_size(bytes: [u8; 4]) -> Result<usize> {
    let size = u32::from_le_bytes(bytes) as usize;
    if !(48..=MAX_FRAME_BYTES).contains(&size) {
        return Err("invalid record length".into());
    }
    Ok(size)
}

fn open_recording(path: &Path) -> Result<File> {
    // Opening a named pipe can block until another process writes to it.
    if !fs::metadata(path)?.is_file() {
        return Err("A replay must be a regular recording file.".into());
    }
    Ok(File::open(path)?)
}

/// Select the newest readable record that contains at least one verified tick.
pub fn latest_record(folder: &Path) -> Option<PathBuf> {
    let mut paths: Vec<_> = fs::read_dir(folder)
        .ok()?
        .flatten()
        .map(|entry| entry.path())
        .filter(|p| p.extension().is_some_and(|ext| ext == "peck"))
        .collect();
    paths.sort_unstable_by(|a, b| b.cmp(a));
    paths.into_iter().find(|path| {
        Playback::open(path)
            .and_then(|mut p| p.advance())
            .unwrap_or(false)
    })
}
pub struct Runner {
    pub game: Game,
    pub events: Vec<Action>,
    log: Option<BufWriter<File>>,
    optional_recording: bool,
    recording_error: Option<String>,
    pub path: PathBuf,
}
impl Runner {
    pub fn new(dir: &Path, rules: Rules, seed: u64) -> Result<Self> {
        Self::open(dir, rules, seed, false)
    }
    pub fn new_optional(dir: &Path, rules: Rules, seed: u64) -> Result<Self> {
        Self::open(dir, rules, seed, true)
    }
    fn open(dir: &Path, rules: Rules, seed: u64, optional_recording: bool) -> Result<Self> {
        let game = Game::init(&encode(&rules), seed)?;
        let folder = dir.join("records");
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = folder.join(format!("match-{stamp}-{}.peck", std::process::id()));
        let opened = (|| -> Result<_> {
            fs::create_dir_all(&folder)?;
            let mut log = BufWriter::new(File::create_new(&path)?);
            log.write_all(MAGIC)?;
            bincode::serialize_into(&mut log, &(rules, seed))?;
            Ok(log)
        })();
        let (log, recording_error) = match opened {
            Ok(log) => (Some(log), None),
            Err(error) if optional_recording => (None, Some(error.to_string())),
            Err(error) => return Err(error),
        };
        Ok(Self {
            game,
            events: vec![],
            log,
            optional_recording,
            recording_error,
            path,
        })
    }
    pub fn recording_error(&self) -> Option<&str> {
        self.recording_error.as_deref()
    }

    fn write_record(
        &mut self,
        write: impl FnOnce(&mut BufWriter<File>) -> std::io::Result<()>,
    ) -> Result<()> {
        if let Some(log) = &mut self.log
            && let Err(error) = write(log)
        {
            if !self.optional_recording {
                return Err(error.into());
            }
            if let Some(log) = self.log.take() {
                let _ = log.into_parts();
            }
            self.recording_error = Some(error.to_string());
        }
        Ok(())
    }
    pub fn step(&mut self) -> Result<Vec<Command>> {
        self.step_with_snapshots(|_, _| true)
    }

    pub(crate) fn step_with_snapshots(
        &mut self,
        send_to: impl FnMut(&Game, u64) -> bool,
    ) -> Result<Vec<Command>> {
        let t = Time::at_tick(self.game.tick_no as u64 + 1, HZ)?;
        let mut out = vec![];
        for action in &self.events {
            out.extend(self.game.on_event(t, action.event())?);
        }
        out.extend(self.game.tick_with_snapshots(t, send_to)?);
        if self.log.is_some() {
            let bytes = encode(&(t.tick, &self.events, self.game.state_hash()?));
            self.write_record(|log| {
                log.write_all(&(bytes.len() as u32).to_le_bytes())?;
                log.write_all(&bytes)?;
                if t.tick.is_multiple_of(u64::from(HZ)) {
                    log.flush()?;
                }
                Ok(())
            })?;
        }
        self.events.clear();
        Ok(out)
    }
    pub fn flush(&mut self) -> Result<()> {
        self.write_record(BufWriter::flush)
    }
}

#[cfg(test)]
mod recorder_tests {
    use super::*;

    #[test]
    fn club_recordings_keep_the_bot_rules_they_were_written_with() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-record-club-{}", std::process::id()));
        let rules = Rules {
            bots: 8,
            seats: 8,
            difficulty: 1,
            twists: Twists::STANDARD,
            ..Rules::default()
        };
        let mut runner = Runner::new(&dir, rules, 19)?;
        runner.flush()?;
        let path = runner.path.clone();
        drop(runner);
        let header = fs::read(&path)?;
        assert_eq!(&header[..8], format!("PECKRE{VERSION}").as_bytes());
        for (magic, schema) in [(b"PECKRE60", 60), (b"PECKRE61", 61), (b"PECKRE64", 64)] {
            let mut record = header.clone();
            record[..8].copy_from_slice(magic);
            let mut expected = Game::from_recorded_rules(rules, 19, schema)?;
            let time = Time::at_tick(1, HZ)?;
            expected.tick_replay(time)?;
            let frame = encode(&(time.tick, Vec::<Action>::new(), expected.state_hash()?));
            record.extend_from_slice(&(frame.len() as u32).to_le_bytes());
            record.extend_from_slice(&frame);
            fs::write(&path, record)?;
            assert_eq!(replay(&path)?, 1);
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn coop_xl_requires_rules_65() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-record-xl-{}", std::process::id()));
        let rules = Rules {
            map: ArenaId::CoopXl,
            ..Rules::default()
        };
        let mut runner = Runner::new(&dir, rules, 19)?;
        runner.flush()?;
        let path = runner.path.clone();
        drop(runner);
        assert_eq!(Playback::open(&path)?.game.arena(), ArenaId::CoopXl);
        let mut header = fs::read(&path)?;
        for magic in [b"PECKRE44", b"PECKRE63", b"PECKRE64"] {
            header[..8].copy_from_slice(magic);
            fs::write(&path, &header)?;
            assert!(Playback::open(&path).is_err());
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn arena_control_inputs_survive_recording_and_playback() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-record-arena-{}", std::process::id()));
        let rules = Rules {
            twists: Twists::STANDARD,
            ..Rules::default()
        };
        let mut runner = Runner::new(&dir, rules, 19)?;
        let mut client = crate::ClientView::default();
        let input = Input {
            forward: 100,
            side: 60,
            slot: ARENA_MOVEMENT | ANALOG_MOVEMENT | 4,
            ..Input::default()
        };
        runner.events.push(Action::Join(1));
        runner.events.push(Action::Input(1, client.packet(input)));
        runner.step()?;
        runner.step()?;
        runner.flush()?;

        let mut playback = Playback::open(&runner.path)?;
        assert!(playback.advance()?);
        assert!(playback.advance()?);
        assert!(!playback.advance()?);
        let (last, _) = playback.game.seat_input(1).unwrap();
        assert_eq!(last.seq, 1);
        assert_eq!(last.slot, input.slot);
        drop(playback);
        drop(runner);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_rules_62_arena_recording_keeps_its_original_hashes() -> Result<()> {
        // Four complete ticks from a rules 62 couch recording, including an
        // arena movement input. The hashes were written by the rules 62 build.
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/rules62-arena.peck"
        ));
        let mut playback = Playback::open(path)?;
        while playback.advance()? {}
        assert_eq!(playback.game.tick_no, 4);
        let (last, _) = playback.game.seat_input(1).unwrap();
        assert!(last.seq > 0);
        assert_eq!(last.slot, ARENA_MOVEMENT);
        Ok(())
    }

    #[test]
    fn a_rules_63_standard_recording_keeps_its_original_hashes() -> Result<()> {
        // Four complete ticks from a rules 63 couch match with Standard rules.
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/rules63-standard.peck"
        ));
        let mut playback = Playback::open(path)?;
        while playback.advance()? {}
        assert_eq!(playback.game.tick_no, 4);
        assert_eq!(playback.game.twists(), Twists::STANDARD);
        assert_eq!(playback.game.broadcast_frame(1).unwrap().version, 63);
        assert!(playback.game.seat_input(1).unwrap().0.seq > 0);
        Ok(())
    }

    #[test]
    fn a_rules_65_xl_recording_keeps_its_original_hashes() -> Result<()> {
        // Synthetic rules 65 match, seed 19, seven Rookie bots and one local
        // rider sending a movement packet every 30 ticks starting at tick 1.
        let path = Path::new(concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/tests/fixtures/rules65-xl.peck"
        ));
        assert_eq!(&fs::read(path)?[..8], b"PECKRE65");
        let mut playback = Playback::open(path)?;
        for tick in 1..=120 {
            assert!(playback.advance()?);
            assert_eq!(playback.game.tick_no, tick);
        }
        assert!(!playback.advance()?);
        assert_eq!(playback.game.arena(), ArenaId::CoopXl);
        assert_eq!(playback.game.twists(), Twists::STANDARD);
        assert_eq!(playback.game.broadcast_frame(1).unwrap().version, 65);
        assert_eq!(playback.game.seat_input(1).unwrap().0.seq, 4);
        Ok(())
    }

    #[test]
    fn airdrops_survive_recording_and_playback() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-record-airdrops-{}", std::process::id()));
        for twists in [
            Twists::STANDARD,
            Twists(Twists::BREAKAWAY | Twists::NOBODY_DIES),
        ] {
            let rules = Rules {
                twists,
                ..Rules::default()
            };
            let mut runner = Runner::new(&dir, rules, 19)?;
            runner.events.extend([Action::Join(1), Action::Join(2)]);
            // Advance past the first scheduled drop, while the crates are falling.
            for _ in 0..9 * HZ {
                runner.step()?;
            }
            runner.flush()?;

            let live = runner.game.broadcast_frame(1).unwrap();
            assert!(
                live.arena
                    .objects
                    .iter()
                    .any(|o| o.kind == ObjectKind::Crate),
                "{twists:?}"
            );
            let mut playback = Playback::open(&runner.path)?;
            while playback.advance()? {}
            assert_eq!(playback.game.tick_no, live.tick);
            let replayed = playback.game.broadcast_frame(1).unwrap();
            assert_eq!(replayed.version, VERSION);
            assert_eq!(encode(&replayed.arena), encode(&live.arena));
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn desktop_simulation_continues_when_a_recording_cannot_be_created() -> Result<()> {
        let file = std::env::temp_dir().join(format!("peck-profile-file-{}", std::process::id()));
        File::create_new(&file)?;
        assert!(Runner::new(&file, Rules::default(), 42).is_err());
        let mut runner = Runner::new_optional(&file, Rules::default(), 42)?;
        assert!(runner.recording_error().is_some());
        runner.events.push(Action::Join(1));
        runner.step()?;
        runner.flush()?;
        assert!(runner.game.rider(1).is_some());
        assert_eq!(runner.game.tick_no, 1);
        fs::remove_file(file)?;
        Ok(())
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn a_full_disk_stops_writing_without_stopping_the_match() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-record-full-{}", std::process::id()));
        let mut runner = Runner::new_optional(&dir, Rules::default(), 42)?;
        runner.events.push(Action::Join(1));
        runner.step()?;
        runner.log = Some(BufWriter::new(
            File::options().write(true).open("/dev/full")?,
        ));
        for _ in 1..65 {
            runner.step()?;
        }
        assert_eq!(runner.game.tick_no, 65);
        assert!(runner.recording_error().is_some());
        assert!(runner.log.is_none());
        drop(runner);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_team_frag_recording_carries_its_mode_and_replays() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-record-teams-{}", std::process::id()));
        let rules = Rules {
            map: ArenaId::Thornwatch,
            bots: 5,
            mode: Mode::Teams,
            ..Rules::default()
        };
        let mut runner = Runner::new(&dir, rules, 77)?;
        runner.events.push(Action::Join(1));
        for _ in 0..900 {
            runner.step()?;
        }
        runner.flush()?;
        assert_eq!(runner.game.team(1), Some(Team::Mint));
        let playback = Playback::open(&runner.path)?;
        assert_eq!(playback.game.rules(), rules);
        assert_eq!(replay(&runner.path)?, 900);
        drop(runner);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_cake_recording_carries_its_mode_and_replays() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-record-cake-{}", std::process::id()));
        let rules = Rules {
            map: ArenaId::RedGorge,
            bots: 7,
            mode: Mode::Cake,
            ..Rules::default()
        };
        let mut runner = Runner::new(&dir, rules, 91)?;
        runner.events.push(Action::Join(1));
        for _ in 0..1800 {
            runner.step()?;
        }
        runner.flush()?;
        let playback = Playback::open(&runner.path)?;
        assert_eq!(playback.game.rules(), rules);
        let mut changes = 0;
        assert_eq!(
            replay_with(&runner.path, |game| {
                changes = game.cake_view().map_or(0, |c| c.changes);
            })?,
            1800
        );
        assert_eq!(changes, runner.game.cake_view().unwrap().changes);
        drop(runner);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_nobody_dies_recording_carries_its_twists_and_replays() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-record-twists-{}", std::process::id()));
        let rules = Rules {
            map: ArenaId::Coop,
            bots: 7,
            twists: Twists::default().with(Twists::NOBODY_DIES, true),
            ..Rules::default()
        };
        let mut runner = Runner::new(&dir, rules, 19)?;
        runner.events.push(Action::Join(1));
        for _ in 0..3600 {
            runner.step()?;
        }
        runner.flush()?;
        assert!(
            runner.game.kills.iter().sum::<u32>() > 0,
            "a minute of bots knocks someone off"
        );
        let playback = Playback::open(&runner.path)?;
        assert_eq!(playback.game.rules(), rules);
        let mut deaths = 0;
        assert_eq!(
            replay_with(&runner.path, |game| {
                deaths += game
                    .scores()
                    .filter(|s| game.rider(s.id).is_some_and(|r| r.dead > 0))
                    .count();
            })?,
            3600
        );
        assert_eq!(deaths, 0, "nobody dies");
        drop(runner);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn twists_are_refused_before_version_44_and_in_practice() {
        let twists = Twists::default().with(Twists::NOBODY_DIES, true);
        let rules = Rules {
            twists,
            ..Rules::default()
        };
        assert!(Game::from_recorded_rules(rules, 1, 43).is_err());
        assert!(Game::from_recorded_rules(rules, 1, TWISTS_VERSION).is_ok());
        let practice = Rules {
            practice: true,
            ..rules
        };
        assert!(Game::from_recorded_rules(practice, 1, TWISTS_VERSION).is_err());
        let unknown = Rules {
            twists: Twists(0x8000),
            ..Rules::default()
        };
        assert!(Game::from_recorded_rules(unknown, 1, TWISTS_VERSION).is_err());
        let saddle = Rules {
            twists: twists.with(Twists::ANY_SADDLE, true),
            ..Rules::default()
        };
        assert!(Game::from_recorded_rules(saddle, 1, 44).is_err());
        assert!(Game::from_recorded_rules(saddle, 1, MISCHIEF_VERSION).is_ok());
        let furthest = Rules {
            twists: twists.with(Twists::FURTHEST_RUN, true),
            ..Rules::default()
        };
        assert!(Game::from_recorded_rules(furthest, 1, MISCHIEF_VERSION).is_err());
        assert!(Game::from_recorded_rules(furthest, 1, FURTHEST_VERSION).is_ok());
    }

    #[cfg(target_os = "linux")]
    #[test]
    fn replay_rejects_special_files_before_reading() {
        let error = open_recording(Path::new("/dev/null")).unwrap_err();
        assert_eq!(
            error.to_string(),
            "A replay must be a regular recording file."
        );
    }
}

pub fn replay(path: &Path) -> Result<u32> {
    replay_with(path, |_| {})
}
pub fn replay_with(path: &Path, mut observe: impl FnMut(&Game)) -> Result<u32> {
    let mut playback = Playback::open(path)?;
    while playback.advance()? {
        observe(&playback.game);
    }
    Ok(playback.game.tick_no)
}
/// Reads one verified game tick per call, shared by the desktop viewer and headless replay.
pub struct Playback {
    file: BufReader<File>,
    pub game: Game,
    pub rider: Option<u64>,
}
/// A verified tick and the next input record in this recording.
pub struct PlaybackMark {
    offset: u64,
    game: Game,
    rider: Option<u64>,
}
/// Counts framed ticks without stepping the simulation. The desktop spreads
/// this work across frames while playback verifies each tick it visits.
pub struct RecordingLength {
    file: BufReader<File>,
    remaining: u64,
    ticks: u32,
}
pub struct RecordingExtent {
    pub ticks: u32,
    pub interrupted: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlaybackStep {
    Advanced,
    End,
    Interrupted,
}

impl RecordingLength {
    pub fn open(path: &Path, first: &PlaybackMark) -> Result<Self> {
        let mut file = open_recording(path)?;
        let remaining = file
            .metadata()?
            .len()
            .checked_sub(first.offset)
            .ok_or("truncated recording header")?;
        file.seek(SeekFrom::Start(first.offset))?;
        Ok(Self {
            file: BufReader::new(file),
            remaining,
            ticks: 0,
        })
    }
    pub fn poll(&mut self) -> Result<Option<RecordingExtent>> {
        for _ in 0..512 {
            if self.remaining < 4 {
                return Ok(Some(RecordingExtent {
                    ticks: self.ticks,
                    interrupted: self.remaining != 0,
                }));
            }
            let mut prefix = [0; 4];
            self.file.read_exact(&mut prefix)?;
            let bytes = match frame_size(prefix) {
                Ok(bytes) if 4 + bytes as u64 <= self.remaining => bytes,
                _ => {
                    return Ok(Some(RecordingExtent {
                        ticks: self.ticks,
                        interrupted: true,
                    }));
                }
            };
            self.remaining -= 4 + bytes as u64;
            self.file.seek_relative(bytes as i64)?;
            self.ticks = self.ticks.checked_add(1).ok_or("recording too long")?;
        }
        Ok(None)
    }
}
impl PlaybackMark {
    pub fn tick(&self) -> u32 {
        self.game.tick_no
    }
}
impl Playback {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = BufReader::new(open_recording(path)?);
        let mut magic = [0; 8];
        file.read_exact(&mut magic)?;
        if &magic != MAGIC
            && &magic != b"PECKRE65"
            && &magic != b"PECKRE64"
            && &magic != b"PECKRE63"
            && &magic != b"PECKRE62"
            && &magic != b"PECKRE61"
            && &magic != b"PECKRE60"
            && &magic != b"PECKRE59"
            && &magic != b"PECKRE58"
            && &magic != b"PECKRE51"
            && &magic != b"PECKRE50"
            && &magic != b"PECKRE49"
            && &magic != b"PECKRE48"
            && &magic != b"PECKRE47"
            && &magic != b"PECKRE46"
            && &magic != b"PECKRE45"
            && &magic != b"PECKRE44"
            && &magic != b"PECKRE43"
            && &magic != b"PECKRE40"
            && &magic != b"PECKRE39"
            && &magic != b"PECKRE38"
            && &magic != b"PECKRE37"
            && &magic != b"PECKRE36"
            && &magic != b"PECKRE35"
            && &magic != b"PECKRE34"
            && &magic != b"PECKRE33"
            && &magic != b"PECKRE32"
            && &magic != b"PECKRE31"
            && &magic != b"PECKRE30"
            && &magic != b"PECKRE29"
            && &magic != b"PECKRE28"
            && &magic != b"PECKRE27"
            && &magic != b"PECKRE26"
            && &magic != b"PECKRE25"
            && &magic != b"PECKRE24"
            && &magic != b"PECKREC8"
            && &magic != b"PECKREC9"
            && &magic != b"PECKRE10"
            && &magic != b"PECKRE11"
            && &magic != b"PECKRE12"
            && &magic != b"PECKRE13"
            && &magic != b"PECKRE14"
            && &magic != b"PECKRE20"
            && &magic != b"PECKRE23"
            && &magic != b"PECKRE22"
            && &magic != b"PECKRE21"
            && &magic != b"PECKRE19"
            && &magic != b"PECKRE18"
            && &magic != b"PECKRE17"
            && &magic != b"PECKRE16"
            && &magic != b"PECKRE15"
        {
            return Err(if &magic == b"PECKREC7" {
                "Version 7 recording: replay using the 0.8.0 package"
            } else if &magic == b"PECKREC6" {
                "Version 6 recording: replay using the 0.6 or 0.7 package"
            } else if &magic == b"PECKREC5" {
                "Version 5 recording: replay using peck-host from the 0.5.0 package"
            } else if &magic == b"PECKREC4" {
                "Version 4 recording: replay using peck-host from the 0.4.0 package"
            } else if &magic == b"PECKREC3" {
                "Version 3 recording: replay using peck-host from the 0.3.0 package"
            } else if &magic == b"PECKREC2" {
                "Version 2 recording: replay using peck-host from the 0.2.0 package"
            } else if &magic == b"PECKREC1" {
                "Version 1 recording: replay using peck-host from the 0.1.0 package"
            } else {
                "Unknown recording format"
            }
            .into());
        }
        // v38 added the match mode to the header's rules; v40 added King of
        // the Cake; v44 added the twists. v45 to v66 kept the v44 layout.
        let (rules, seed): (Rules, u64) = if [
            MAGIC,
            b"PECKRE65",
            b"PECKRE64",
            b"PECKRE63",
            b"PECKRE62",
            b"PECKRE61",
            b"PECKRE60",
            b"PECKRE59",
            b"PECKRE58",
            b"PECKRE51",
            b"PECKRE50",
            b"PECKRE49",
            b"PECKRE48",
            b"PECKRE47",
            b"PECKRE46",
            b"PECKRE45",
            b"PECKRE44",
        ]
        .contains(&&magic)
        {
            bincode::deserialize_from(&mut file)?
        } else if &magic == b"PECKRE43"
            || &magic == b"PECKRE40"
            || &magic == b"PECKRE39"
            || &magic == b"PECKRE38"
        {
            let (rules, seed): (Rules43, u64) = bincode::deserialize_from(&mut file)?;
            (rules.into(), seed)
        } else {
            let (rules, seed): (LegacyRules, u64) = bincode::deserialize_from(&mut file)?;
            (rules.into(), seed)
        };
        let game = Game::from_recorded_rules(
            rules,
            seed,
            match &magic {
                b"PECKREC8" => 8,
                b"PECKREC9" => 9,
                b"PECKRE10" => 10,
                b"PECKRE11" => 11,
                b"PECKRE12" => 12,
                b"PECKRE13" => 13,
                b"PECKRE14" => 14,
                b"PECKRE15" => 15,
                b"PECKRE16" => 16,
                b"PECKRE17" => 17,
                b"PECKRE18" => 18,
                b"PECKRE19" => 19,
                b"PECKRE20" => 20,
                b"PECKRE21" => 21,
                b"PECKRE22" => 22,
                b"PECKRE23" => 23,
                b"PECKRE24" => 24,
                b"PECKRE25" => 25,
                b"PECKRE26" => 26,
                b"PECKRE27" => 27,
                b"PECKRE28" => 28,
                b"PECKRE29" => 29,
                b"PECKRE30" => 30,
                b"PECKRE31" => 31,
                b"PECKRE32" => 32,
                b"PECKRE33" => 33,
                b"PECKRE34" => 34,
                b"PECKRE35" => 35,
                b"PECKRE36" => 36,
                b"PECKRE37" => 37,
                b"PECKRE38" => 38,
                b"PECKRE39" => 39,
                b"PECKRE40" => 40,
                b"PECKRE43" => 43,
                b"PECKRE44" => 44,
                b"PECKRE45" => 45,
                b"PECKRE46" => 46,
                b"PECKRE47" => 47,
                b"PECKRE48" => 48,
                b"PECKRE49" => 49,
                b"PECKRE50" => 50,
                // v51 to v57 all wrote `PECKRE51`; only the last, v57, replays.
                b"PECKRE51" => 57,
                b"PECKRE58" => 58,
                b"PECKRE59" => 59,
                b"PECKRE60" => 60,
                b"PECKRE61" => 61,
                b"PECKRE62" => 62,
                b"PECKRE63" => 63,
                b"PECKRE64" => 64,
                b"PECKRE65" => 65,
                _ => VERSION,
            },
        )?;
        Ok(Self {
            file,
            game,
            rider: None,
        })
    }
    /// A second reader at the same verified tick, with an independent file offset.
    pub fn fork(&mut self, path: &Path) -> Result<Self> {
        let mut file = open_recording(path)?;
        if same_file::Handle::from_file(file.try_clone()?)?
            != same_file::Handle::from_file(self.file.get_ref().try_clone()?)?
        {
            return Err("recording was replaced".into());
        }
        file.seek(SeekFrom::Start(self.file.stream_position()?))?;
        Ok(Self {
            file: BufReader::new(file),
            game: self.game.clone(),
            rider: self.rider,
        })
    }
    pub fn mark(&mut self) -> Result<PlaybackMark> {
        Ok(PlaybackMark {
            offset: self.file.stream_position()?,
            game: self.game.clone(),
            rider: self.rider,
        })
    }
    pub fn restore(&mut self, mark: &PlaybackMark) -> Result<()> {
        self.file.seek(SeekFrom::Start(mark.offset))?;
        self.game.clone_from(&mark.game);
        self.rider = mark.rider;
        Ok(())
    }
    pub fn advance(&mut self) -> Result<bool> {
        match self.step()? {
            PlaybackStep::Advanced => Ok(true),
            PlaybackStep::End => Ok(false),
            PlaybackStep::Interrupted => Err(std::io::Error::new(
                ErrorKind::UnexpectedEof,
                format!("incomplete recording after tick {}", self.game.tick_no),
            )
            .into()),
        }
    }
    /// A partial final frame can leave a playable prefix. Complete frames still
    /// have to decode and pass the same simulation hash check as strict replay.
    pub fn step(&mut self) -> Result<PlaybackStep> {
        let mut len = [0; 4];
        match self.file.read_exact(&mut len[..1]) {
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(PlaybackStep::End),
            r => r?,
        }
        match self.file.read_exact(&mut len[1..]) {
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(PlaybackStep::Interrupted),
            r => r?,
        }
        let mut buf = vec![0; frame_size(len)?];
        match self.file.read_exact(&mut buf) {
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(PlaybackStep::Interrupted),
            r => r?,
        }
        let (step, events, expected): (u64, Vec<Action>, [u8; 32]) =
            decode(&buf, MAX_FRAME_BYTES as u64).ok_or("invalid record")?;
        let time = Time::at_tick(step, HZ)?;
        for action in events {
            if let Action::Join(id) = &action {
                self.rider.get_or_insert(*id);
            }
            self.game.on_event(time, action.event())?;
        }
        self.game.tick_replay(time)?;
        if expected != self.game.state_hash()? {
            return Err(format!("state mismatch at tick {step}").into());
        }
        Ok(PlaybackStep::Advanced)
    }
}
pub struct Exhibition {
    pub game: Game,
}
impl Default for Exhibition {
    fn default() -> Self {
        Self::new()
    }
}

impl Exhibition {
    pub fn new() -> Self {
        Self {
            game: Game::new(
                Rules {
                    seats: 8,
                    bots: 8,
                    ..Default::default()
                },
                835,
            ),
        }
    }
    pub fn frame(&self) -> Option<Snapshot> {
        let preferred = if self.game.tick_no < 153 { 1001 } else { 1002 };
        let subject = std::iter::once(preferred)
            .chain(self.game.scores().map(|s| s.id))
            .find(|id| self.game.rider(*id).is_some_and(|r| r.hp > 0))?;
        self.game.broadcast_frame(subject)
    }
    pub fn step(&mut self) -> Result<()> {
        self.game
            .tick(Time::at_tick(u64::from(self.game.tick_no) + 1, HZ)?)?;
        Ok(())
    }
}
