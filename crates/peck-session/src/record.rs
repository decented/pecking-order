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
    if let Some(path) = std::env::var_os("PECK_DATA_DIR") {
        return path.into();
    }
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("APPDATA"))
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    #[cfg(not(windows))]
    let base = std::env::var_os("XDG_DATA_HOME")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(std::env::var_os("HOME").unwrap_or_default()).join(".local/share")
        });
    base.join("pecking-order")
}
const MAGIC: &[u8; 8] = b"PECKRE14";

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
    log: BufWriter<File>,
    pub path: PathBuf,
}
impl Runner {
    pub fn new(dir: &Path, rules: Rules, seed: u64) -> Result<Self> {
        let folder = dir.join("records");
        fs::create_dir_all(&folder)?;
        let stamp = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
        let path = folder.join(format!("match-{stamp}-{}.peck", std::process::id()));
        let mut log = BufWriter::new(File::create_new(&path)?);
        log.write_all(MAGIC)?;
        bincode::serialize_into(&mut log, &(rules, seed))?;
        Ok(Self {
            game: Game::init(&encode(&rules), seed)?,
            events: vec![],
            log,
            path,
        })
    }
    pub fn step(&mut self) -> Result<Vec<Command>> {
        let t = Time::at_tick(self.game.tick_no as u64 + 1, HZ)?;
        let mut out = vec![];
        for action in &self.events {
            out.extend(self.game.on_event(t, action.event())?);
        }
        out.extend(self.game.tick(t)?);
        let bytes = encode(&(t.tick, &self.events, self.game.state_hash()?));
        self.log.write_all(&(bytes.len() as u32).to_le_bytes())?;
        self.log.write_all(&bytes)?;
        if t.tick % 60 == 0 {
            self.log.flush()?;
        }
        self.events.clear();
        Ok(out)
    }
    pub fn flush(&mut self) -> Result<()> {
        self.log.flush()?;
        Ok(())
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
impl PlaybackMark {
    pub fn tick(&self) -> u32 {
        self.game.tick_no
    }
}
impl Playback {
    pub fn open(path: &Path) -> Result<Self> {
        let mut file = BufReader::new(File::open(path)?);
        let mut magic = [0; 8];
        file.read_exact(&mut magic)?;
        if &magic != MAGIC
            && &magic != b"PECKREC8"
            && &magic != b"PECKREC9"
            && &magic != b"PECKRE10"
            && &magic != b"PECKRE11"
            && &magic != b"PECKRE12"
            && &magic != b"PECKRE13"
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
        let (rules, seed): (Rules, u64) = bincode::deserialize_from(&mut file)?;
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
                _ => VERSION,
            },
        )?;
        Ok(Self {
            file,
            game,
            rider: None,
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
        let mut len = [0; 4];
        match self.file.read_exact(&mut len[..1]) {
            Err(e) if e.kind() == ErrorKind::UnexpectedEof => return Ok(false),
            r => r?,
        }
        self.file.read_exact(&mut len[1..])?;
        let n = u32::from_le_bytes(len) as usize;
        if n > 1024 * 1024 {
            return Err("invalid record length".into());
        }
        let mut buf = vec![0; n];
        self.file.read_exact(&mut buf)?;
        let (step, events, expected): (u64, Vec<Action>, [u8; 32]) =
            decode(&buf, 1024 * 1024).ok_or("invalid record")?;
        let time = Time::at_tick(step, HZ)?;
        for action in events {
            if let Action::Join(id) = &action {
                self.rider.get_or_insert(*id);
            }
            self.game.on_event(time, action.event())?;
        }
        self.game.tick(time)?;
        if expected != self.game.state_hash()? {
            return Err(format!("state mismatch at tick {step}").into());
        }
        Ok(true)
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
