//! Desktop controls around a hash-verified match recording.
use peck_session::{
    CombatMoment, Playback, PlaybackMark, PlaybackStep, RecordingLength, Result, Snapshot,
};
use std::{
    collections::{BTreeMap, BTreeSet},
    path::{Path, PathBuf},
    sync::{Arc, Mutex, Weak},
    thread,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};

pub struct SavedReplay {
    pub path: PathBuf,
    pub arena: peck_session::ArenaId,
    pub kind: ReplayKind,
    /// The rules' name ("Speed kills"), for a match.
    pub mode: Option<String>,
    pub duration: Option<u32>,
    pub interrupted: bool,
    /// The card beside it, once written or worked out.
    pub meta: Option<crate::replay_files::ReplayMeta>,
    pub modified: SystemTime,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, serde::Serialize, serde::Deserialize)]
pub enum ReplayKind {
    Practice,
    TargetPractice,
    Solo,
    Lan,
}

impl ReplayKind {
    pub fn label(self) -> &'static str {
        match self {
            Self::Practice => "Movement course",
            Self::TargetPractice => "Firing range",
            Self::Solo => "Solo match",
            Self::Lan => "LAN match",
        }
    }
}

/// How long ago a file was saved, for a list.
pub fn age(modified: SystemTime, now: SystemTime) -> String {
    if modified == UNIX_EPOCH {
        return String::new();
    }
    match now.duration_since(modified).unwrap_or_default().as_secs() {
        0..=59 => "Just now".into(),
        seconds @ 60..=3599 => format!("{} min ago", seconds / 60),
        seconds @ 3600..=86399 => format!("{} h ago", seconds / 3600),
        seconds => format!("{} d ago", seconds / 86400),
    }
}

impl SavedReplay {
    pub fn age(&self, now: SystemTime) -> String {
        age(self.modified, now)
    }
    pub fn starred(&self) -> bool {
        self.meta.as_ref().is_some_and(|m| m.starred)
    }
    /// The row's second line: "LAN match · Speed kills · 2nd of 4 · 6 frags".
    pub fn summary(&self) -> String {
        let mut parts = vec![self.kind.label().to_owned()];
        if let Some(mode) = &self.mode {
            parts.push(mode.clone());
        }
        let result = self
            .meta
            .as_ref()
            .map(crate::replay_files::ReplayMeta::result_line)
            .unwrap_or_default();
        if !result.is_empty() {
            parts.push(result);
        }
        parts.join("  ·  ")
    }
    /// A card for this recording from what the list knows, for a Keep on a
    /// recording that has none yet.
    pub fn fallback_meta(&self) -> crate::replay_files::ReplayMeta {
        crate::replay_files::ReplayMeta {
            kind: Some(self.kind),
            mode: self.mode.clone(),
            arena: Some(self.arena.title().to_owned()),
            date: self
                .modified
                .duration_since(UNIX_EPOCH)
                .map_or(0, |d| d.as_secs()),
            derived: true,
            ..Default::default()
        }
    }
}

/// What a library scan finds, in order: each readable recording, then the
/// unreadable ones, then cards worked out for older recordings.
pub enum ScanItem {
    Replay(SavedReplay),
    Unreadable(crate::replay_files::Unreadable),
    /// Every recording is listed; cards may follow.
    Listed,
    Meta(PathBuf, crate::replay_files::ReplayMeta),
}

/// A recording's kind from its first tick, for one with no card. A room
/// with two people in it at the start is a LAN match; with one, bots mean
/// a solo match. (A LAN host alone with bots looks like a solo match here:
/// the card written as it was played says which.)
pub fn kind_at_start(game: &peck_session::Game) -> ReplayKind {
    let bots = usize::from(game.bot_count());
    let people = game.scores().count().saturating_sub(bots);
    if game.is_target_practice() {
        ReplayKind::TargetPractice
    } else if game.is_practice() {
        ReplayKind::Practice
    } else if people >= 2 || bots == 0 {
        ReplayKind::Lan
    } else {
        ReplayKind::Solo
    }
}

/// The rules' name for a match ("Speed kills"); none for a course.
pub fn mode_name(game: &peck_session::Game) -> Option<String> {
    (!game.is_practice() && !game.is_target_practice())
        .then(|| peck_session::public_rooms::mode_label(&game.rules()).to_owned())
}

pub fn scan_saved_replays(folder: &Path, mut publish: impl FnMut(ScanItem) -> bool) {
    let mut files: Vec<_> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter_map(|entry| {
            let path = entry.path();
            if path.extension().is_none_or(|ext| ext != "peck") {
                return None;
            }
            let metadata = entry.metadata().ok();
            let modified = metadata
                .as_ref()
                .and_then(|meta| meta.modified().ok())
                .unwrap_or(UNIX_EPOCH);
            let bytes = metadata.map_or(0, |meta| meta.len());
            Some((modified, path, bytes))
        })
        .collect();
    files.sort_unstable_by(|a, b| b.cmp(a));
    let mut unreadable = crate::replay_files::Unreadable::default();
    let mut uncarded = Vec::new();
    for (modified, path, bytes) in files {
        let Ok(mut track) = Playback::open(&path) else {
            unreadable.paths.push(path);
            unreadable.bytes += bytes;
            continue;
        };
        if !track.advance().unwrap_or(false) {
            unreadable.paths.push(path);
            unreadable.bytes += bytes;
            continue;
        }
        let meta = crate::replay_files::read_meta(&path);
        if meta.is_none() {
            uncarded.push(path.clone());
        }
        let kind = meta
            .as_ref()
            .and_then(|meta| meta.kind)
            .unwrap_or_else(|| kind_at_start(&track.game));
        let extent = track.mark().and_then(|mark| {
            let mut scan = RecordingLength::open(&path, &mark)?;
            loop {
                if let Some(mut extent) = scan.poll()? {
                    extent.ticks = extent.ticks.saturating_add(mark.tick());
                    break Ok(extent);
                }
            }
        });
        if !publish(ScanItem::Replay(SavedReplay {
            path,
            arena: track.game.arena(),
            kind,
            mode: mode_name(&track.game),
            duration: extent.as_ref().ok().map(|extent| extent.ticks),
            interrupted: extent.is_err() || extent.is_ok_and(|extent| extent.interrupted),
            meta,
            modified,
        })) {
            return;
        }
    }
    if !unreadable.paths.is_empty() && !publish(ScanItem::Unreadable(unreadable)) {
        return;
    }
    if !publish(ScanItem::Listed) {
        return;
    }
    // Older recordings: work out each one's card once, newest first, and
    // keep it beside the recording for next time.
    let alive = std::cell::Cell::new(true);
    for path in uncarded {
        let Some(meta) = crate::replay_files::derive_meta(&path, || alive.get()) else {
            continue;
        };
        // Written only if none appeared meanwhile (a Keep, say).
        if crate::replay_files::read_meta(&path).is_none() {
            let _ = crate::replay_files::write_meta(&path, &meta);
        }
        if !publish(ScanItem::Meta(path, meta)) {
            alive.set(false);
            return;
        }
    }
}

#[derive(Copy, Clone, PartialEq, Eq)]
pub enum Transport {
    Playing,
    Paused,
    Finished,
}

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct RiderNumber {
    pub index: usize,
    pub count: usize,
    pub shared_character: bool,
}

pub struct Controls {
    pub state: Transport,
    pub tick: u32,
    pub duration: Option<u32>,
    pub interrupted: bool,
    pub verified_through: u32,
    pub next_match_finish: Option<u32>,
    pub rider_number: Option<RiderNumber>,
    pub half_speed: bool,
    pub chase: bool,
    pub photo: bool,
    pub shutter: bool,
    /// How far a clip export has got, while one runs.
    pub exporting: Option<f32>,
    pub seeking: bool,
    pub scrubbing: bool,
    pub fights: Vec<(u32, CombatMoment)>,
    /// Killer's view is on: a knockout's lead-in follows the eliminator.
    pub killer_view: bool,
    /// The camera follows the eliminator now, in a knockout's lead-in.
    pub following_killer: bool,
}

/// A fight is watched from this far before it: its lead-in, 3 s.
pub const LEAD_IN: u32 = 3 * peck_session::HZ;

impl Controls {
    /// The fight Next or Previous goes to. Next skips a fight whose lead-in
    /// has begun; Previous goes to the last fight already seen.
    pub fn adjacent_fight(&self, forward: bool) -> Option<u32> {
        if forward {
            self.fights
                .iter()
                .find(|(tick, _)| tick.saturating_sub(LEAD_IN) > self.tick)
        } else {
            self.fights.iter().rev().find(|(tick, _)| *tick < self.tick)
        }
        .map(|(tick, _)| *tick)
    }
}
const CHECKPOINT_INTERVAL: u32 = 60;
struct Checkpoints {
    marks: Vec<PlaybackMark>,
    spacing: u32,
    verified_through: u32,
    finishes: BTreeSet<u32>,
    fights: BTreeMap<u64, BTreeMap<u32, CombatMoment>>,
    /// Every frag and unseat seen so far, by sequence number.
    kills: peck_session::KillLog,
}

impl Checkpoints {
    fn new(first: PlaybackMark) -> Self {
        Self {
            verified_through: first.tick(),
            marks: vec![first],
            spacing: CHECKPOINT_INTERVAL,
            finishes: BTreeSet::new(),
            fights: BTreeMap::new(),
            kills: Default::default(),
        }
    }
    fn record(&mut self, track: &mut Playback) -> Result<()> {
        let tick = track.game.tick_no;
        if tick.is_multiple_of(self.spacing) && tick > self.marks.last().unwrap().tick() {
            self.marks.push(track.mark()?);
            if self.marks.len() >= 128 {
                self.spacing = self.spacing.saturating_mul(2);
                self.marks
                    .retain(|mark| mark.tick().is_multiple_of(self.spacing));
            }
        }
        Ok(())
    }

    fn preceding(&self, target: u32) -> &PlaybackMark {
        let end = self.marks.partition_point(|mark| mark.tick() <= target);
        &self.marks[end - 1] // The initial mark at tick zero is always retained.
    }

    fn advance(track: &mut Playback, index: &Mutex<Self>) -> Result<PlaybackStep> {
        let was_playing = track.game.outcome().is_none();
        let step = track.step()?;
        let advanced = step == PlaybackStep::Advanced;
        let tick = track.game.tick_no;
        let finish = advanced && was_playing && track.game.outcome().is_some();
        let mut fights = track.game.combat_moments().peekable();
        let has_fight = advanced && fights.peek().is_some();
        let new_kill = advanced
            && track
                .game
                .kill_records()
                .last()
                .is_some_and(|r| r.tick == tick);
        if !advanced || finish || has_fight || new_kill || tick.is_multiple_of(CHECKPOINT_INTERVAL)
        {
            let mut index = index.lock().unwrap();
            index.verified_through = index.verified_through.max(tick);
            if finish {
                index.finishes.insert(tick);
            }
            if advanced {
                for (id, event) in fights {
                    index.fights.entry(id).or_default().insert(tick, event);
                }
                // Both readers insert by sequence number, so either may get there first.
                index.kills.merge(track.game.kill_records().copied());
                index.record(track)?;
            }
        }
        Ok(step)
    }

    fn build(mut track: Playback, index: Weak<Mutex<Self>>) -> Result<()> {
        loop {
            // Closing the viewer releases its index and stops verification after this batch.
            let Some(batch) = index.upgrade() else {
                return Ok(());
            };
            for _ in 0..CHECKPOINT_INTERVAL {
                if Self::advance(&mut track, &batch)? != PlaybackStep::Advanced {
                    return Ok(());
                }
            }
        }
    }
}

/// Photo mode's free camera: an orbit around the followed rider.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PhotoRig {
    /// Radians about the vertical, 0 behind the rider's heading.
    pub yaw: f32,
    /// Radians above the horizon.
    pub pitch: f32,
    /// Metres out from the rider.
    pub radius: f32,
}

impl Default for PhotoRig {
    fn default() -> Self {
        Self {
            yaw: 0.7,
            pitch: 0.22,
            radius: 6.,
        }
    }
}

impl PhotoRig {
    pub const NEAR: f32 = 2.5;
    pub const FAR: f32 = 30.;
    /// Swing round by `yaw` and up by `pitch` radians, and move out by `zoom`
    /// (a factor: below 1 moves in).
    pub fn nudge(&mut self, yaw: f32, pitch: f32, zoom: f32) {
        self.yaw = (self.yaw + yaw).rem_euclid(std::f32::consts::TAU);
        self.pitch = (self.pitch + pitch).clamp(-0.12, 1.35);
        self.radius = (self.radius * zoom).clamp(Self::NEAR, Self::FAR);
    }
    /// The camera arm from the rider, in world coordinates, for a rider
    /// facing `heading` radians.
    pub fn offset(&self, heading: f32) -> glam::Vec3 {
        let around = heading + std::f32::consts::PI + self.yaw;
        let flat = self.radius * self.pitch.cos();
        glam::Vec3::new(
            around.sin() * flat,
            self.radius * self.pitch.sin(),
            around.cos() * flat,
        )
    }
}

/// A clip being captured for export: the replay steps three ticks per drawn
/// frame (20 frames a second) from a few seconds before the moment to just
/// after it.
pub struct ClipExport {
    /// The frame the export was asked for, returned to afterwards.
    pub moment: u32,
    pub start: u32,
    pub end: u32,
    pub frames: Vec<image::RgbaImage>,
}

impl ClipExport {
    /// Seconds kept before and after the moment.
    pub const BEFORE: u32 = 180;
    pub const AFTER: u32 = 90;
    pub const STEP: u32 = 3;
    /// How far through the capture is, 0 to 1.
    pub fn progress(&self, tick: u32) -> f32 {
        (tick.saturating_sub(self.start) as f32 / (self.end - self.start).max(1) as f32).min(1.)
    }
}

pub struct Viewer {
    checkpoints: Arc<Mutex<Checkpoints>>,
    length_scan: Option<RecordingLength>,
    duration: Option<u32>,
    interrupted: bool,
    seek_to: Option<u32>,
    scrubbing: bool,
    held_frame: Option<(Snapshot, RiderNumber)>,
    pub half_speed: bool,
    pub chase: bool,
    /// Photo mode: the replay holds still and the camera is free.
    pub photo: Option<PhotoRig>,
    /// The next frame is a photo: draw it without the HUD.
    pub shutter: bool,
    /// A clip export in progress.
    pub export: Option<ClipExport>,
    track: Playback,
    followed: Option<u64>,
    /// The riders' own names, as the card beside the recording kept them.
    pub names: std::collections::BTreeMap<u64, String>,
    /// Killer's view: a knockout's lead-in follows whoever eliminated the
    /// followed rider, then the camera comes back.
    pub killer_view: bool,
    pub transport: Transport,
}
impl Viewer {
    pub fn open(path: &Path) -> Result<Self> {
        let mut track = Playback::open(path)?;
        let first = track.mark()?;
        let length_scan = Some(RecordingLength::open(path, &first)?);
        let checkpoints = Arc::new(Mutex::new(Checkpoints::new(first)));
        if let Ok(reader) = track.fork(path) {
            let index = Arc::downgrade(&checkpoints);
            // Playback also records checkpoints if read-ahead is unavailable.
            let _ = thread::Builder::new()
                .name("replay-index".into())
                .spawn(move || {
                    let _ = Checkpoints::build(reader, index);
                });
        }
        Ok(Self {
            track,
            names: crate::replay_files::read_meta(path)
                .map(|meta| meta.names)
                .unwrap_or_default(),
            length_scan,
            duration: None,
            interrupted: false,
            checkpoints,
            seek_to: None,
            scrubbing: false,
            held_frame: None,
            half_speed: false,
            chase: false,
            photo: None,
            shutter: false,
            export: None,
            followed: None,
            killer_view: false,
            transport: Transport::Playing,
        })
    }
    pub fn tick(&self) -> u32 {
        self.track.game.tick_no
    }
    pub fn arena(&self) -> peck_session::ArenaId {
        self.track.game.arena()
    }
    pub fn target_practice(&self) -> bool {
        self.track.game.is_target_practice()
    }
    pub fn seeking(&self) -> bool {
        self.seek_to.is_some()
    }
    pub fn resting(&self) -> bool {
        self.transport != Transport::Playing && !self.seeking() && self.length_scan.is_none()
    }
    pub fn advance(&mut self) -> Result<()> {
        if let Some(scan) = &mut self.length_scan {
            match scan.poll() {
                Ok(None) => {}
                Ok(Some(extent)) => {
                    self.duration = Some(extent.ticks);
                    self.interrupted = extent.interrupted;
                    if let Some(tick) = &mut self.seek_to {
                        *tick = (*tick).min(extent.ticks);
                    }
                    self.length_scan = None;
                }
                Err(_) => self.length_scan = None,
            }
        }
        if let Some(target) = self.seek_to {
            let deadline = Instant::now() + Duration::from_millis(5);
            self.restore_nearest(target)?;
            for _ in 0..32 {
                if self.tick() >= target {
                    break;
                }
                if !self.step()? {
                    self.transport = Transport::Finished;
                    break;
                }
                if Instant::now() >= deadline {
                    break;
                }
            }
            if self.tick() >= target {
                self.seek_to = None;
            }
            if self.seek_to.is_none() {
                self.held_frame = None;
            }
        } else if !self.scrubbing && self.transport == Transport::Playing && !self.step()? {
            self.transport = Transport::Finished;
        }
        Ok(())
    }
    fn step(&mut self) -> Result<bool> {
        let last_verified = self.tick();
        let step = match Checkpoints::advance(&mut self.track, &self.checkpoints) {
            Ok(step) => step,
            Err(_) if last_verified > 0 => {
                // A failed hash check may have already changed the simulation.
                // Resume from a verified checkpoint and rebuild only the saved prefix.
                self.interrupted = true;
                self.duration = Some(last_verified);
                self.length_scan = None;
                let mut index = self.checkpoints.lock().unwrap();
                index.verified_through = index.verified_through.max(last_verified);
                self.track.restore(index.preceding(last_verified))?;
                self.seek_to = (self.track.game.tick_no < last_verified).then_some(last_verified);
                return Ok(false);
            }
            Err(error) => return Err(error),
        };
        if step != PlaybackStep::Advanced {
            self.interrupted |= step == PlaybackStep::Interrupted;
            self.duration = Some(self.tick());
            self.length_scan = None;
            self.seek_to = None;
            return Ok(false);
        }
        if let Some(duration) = &mut self.duration {
            *duration = (*duration).max(self.track.game.tick_no);
        }
        Ok(true)
    }
    pub fn rewind(&mut self) -> Result<()> {
        self.seek(
            self.seek_to
                .unwrap_or_else(|| self.tick())
                .saturating_sub(300),
        )
    }
    pub fn scrub(&mut self, tick: u32, held: bool) -> Result<bool> {
        let moved = self.seek_to.unwrap_or_else(|| self.tick()) != tick;
        if moved {
            self.seek(tick)?;
        }
        self.scrubbing = held;
        Ok(moved)
    }
    pub fn seek(&mut self, tick: u32) -> Result<()> {
        self.scrubbing = false;
        let target = tick.min(self.duration.unwrap_or(u32::MAX));
        let held = self.frame().zip(self.rider_number());
        self.restore_nearest(target)?;
        self.seek_to = (self.tick() < target).then_some(target);
        self.held_frame = held.filter(|_| self.seek_to.is_some());
        if self.transport == Transport::Finished && self.duration != Some(target) {
            self.transport = Transport::Playing;
        }
        Ok(())
    }
    /// Watch the fight at `tick` from its lead-in, 3 s before, playing.
    pub fn seek_fight(&mut self, tick: u32) -> Result<()> {
        self.photo = None;
        self.transport = Transport::Playing;
        self.seek(tick.saturating_sub(LEAD_IN))
    }
    fn restore_nearest(&mut self, target: u32) -> Result<()> {
        let index = self.checkpoints.lock().unwrap();
        let mark = index.preceding(target);
        if self.tick() > target || mark.tick() > self.tick() {
            self.track.restore(mark)?;
        }
        Ok(())
    }
    pub fn audible(&self) -> bool {
        !self.scrubbing && self.transport == Transport::Playing && self.seek_to.is_none()
    }
    /// Step from the requested playhead even if a previous seek is still catching up.
    pub fn step_frame(&mut self, forward: bool) -> Result<()> {
        self.scrubbing = false;
        let tick = self.seek_to.unwrap_or_else(|| self.tick());
        self.transport = Transport::Paused;
        if forward && self.seek_to.is_none() {
            if self.duration == Some(tick) || !self.step()? {
                self.transport = Transport::Finished;
            }
        } else {
            self.seek(if forward {
                tick.saturating_add(1)
            } else {
                tick.saturating_sub(1)
            })?;
        }
        Ok(())
    }
    pub fn controls(&self) -> Controls {
        let frame_tick = self
            .held_frame
            .as_ref()
            .map_or_else(|| self.tick(), |(s, _)| s.tick);
        // The timeline marks the chosen rider's fights, even while the
        // camera follows their eliminator.
        let rider = self.chosen();
        let following_killer = self.killer_in_lead_in().is_some();
        let rider_number = self.rider_number();
        let index = self.checkpoints.lock().unwrap();
        Controls {
            state: self.transport,
            tick: self.seek_to.unwrap_or_else(|| self.tick()),
            duration: self.duration,
            interrupted: self.interrupted,
            verified_through: index.verified_through,
            next_match_finish: index.finishes.range(frame_tick..).next().copied(),
            rider_number,
            half_speed: self.half_speed,
            chase: self.chase,
            photo: self.photo.is_some(),
            shutter: self.shutter,
            exporting: self
                .export
                .as_ref()
                .map(|clip| clip.progress(self.seek_to.unwrap_or_else(|| self.tick()))),
            seeking: self.seek_to.is_some(),
            scrubbing: self.scrubbing,
            fights: rider
                .and_then(|id| index.fights.get(&id))
                .map(|fights| fights.iter().map(|(&tick, &event)| (tick, event)).collect())
                .unwrap_or_default(),
            killer_view: self.killer_view,
            following_killer,
        }
    }
    /// Frags and unseats up to the displayed frame, for the feed and medals.
    pub fn kill_records(&self) -> Vec<peck_session::KillRecord> {
        let tick = self
            .held_frame
            .as_ref()
            .map_or_else(|| self.tick(), |(s, _)| s.tick);
        let mut log = self.checkpoints.lock().unwrap().kills.clone();
        log.merge(self.track.game.kill_records().copied());
        log.until(tick).to_vec()
    }
    /// Every seat in the recording, for naming riders in the feed.
    pub fn roster(&self) -> Vec<peck_session::ScoreEntry> {
        self.track.game.scores().collect()
    }
    /// Capture a clip around the frame on screen: rewind a few seconds, then
    /// step through it a frame at a time.
    pub fn start_export(&mut self) -> Result<()> {
        let moment = self.seek_to.unwrap_or_else(|| self.tick());
        let start = moment.saturating_sub(ClipExport::BEFORE);
        let mut end = moment + ClipExport::AFTER;
        if let Some(duration) = self.duration {
            end = end.min(duration);
        }
        if end <= start + ClipExport::STEP {
            return Err("There's no clip to save here.".into());
        }
        self.photo = None;
        self.scrubbing = false;
        self.transport = Transport::Paused;
        self.seek(start)?;
        self.export = Some(ClipExport {
            moment,
            start,
            end,
            frames: Vec::new(),
        });
        Ok(())
    }
    /// Move a clip export on by one frame. Returns the frames once it has
    /// reached the end.
    pub fn step_export(&mut self) -> Result<Option<Vec<image::RgbaImage>>> {
        let Some(clip) = &self.export else {
            return Ok(None);
        };
        let (end, moment) = (clip.end, clip.moment);
        for _ in 0..ClipExport::STEP {
            if self.tick() >= end || !self.step()? {
                break;
            }
        }
        if self.tick() >= end || self.transport == Transport::Finished {
            let frames = self.export.take().map(|clip| clip.frames);
            self.transport = Transport::Paused;
            self.seek(moment)?;
            return Ok(frames);
        }
        Ok(None)
    }
    /// Enter photo mode, pausing the replay, or leave it.
    pub fn toggle_photo(&mut self) {
        self.shutter = false;
        self.export = None;
        if self.photo.take().is_none() {
            if self.transport == Transport::Playing {
                self.transport = Transport::Paused;
            }
            self.photo = Some(PhotoRig::default());
        }
    }
    pub fn toggle(&mut self) -> Result<()> {
        // Playing on leaves photo mode and cancels a clip export.
        self.photo = None;
        self.export = None;
        self.scrubbing = false;
        self.transport = match self.transport {
            Transport::Playing => Transport::Paused,
            Transport::Paused => Transport::Playing,
            Transport::Finished => {
                self.restore_nearest(0)?;
                self.seek_to = None;
                self.held_frame = None;
                Transport::Playing
            }
        };
        Ok(())
    }
    /// The rider the viewer chose to follow: the recording's own rider
    /// unless Next rider moved on.
    fn chosen(&self) -> Option<u64> {
        let game = &self.track.game;
        self.followed
            .filter(|id| game.rider(*id).is_some())
            .or_else(|| self.track.rider.filter(|id| game.rider(*id).is_some()))
            .or_else(|| game.scores().next().map(|r| r.id))
    }
    /// The rider the camera follows: the chosen one, or under Killer's view
    /// in a knockout's lead-in, their eliminator.
    fn current(&self) -> Option<u64> {
        self.killer_in_lead_in().or_else(|| self.chosen())
    }
    /// The rider on screen, for a test.
    #[cfg(test)]
    pub fn followed_id(&self) -> Option<u64> {
        self.current()
    }
    /// Under Killer's view, within the 3 s up to the chosen rider's next
    /// knockout: who eliminated them, by the recording's kill records.
    fn killer_in_lead_in(&self) -> Option<u64> {
        if !self.killer_view {
            return None;
        }
        let chosen = self.chosen()?;
        let tick = self.tick();
        let index = self.checkpoints.lock().unwrap();
        let (&knockout, _) = index
            .fights
            .get(&chosen)?
            .range(tick..=tick.saturating_add(LEAD_IN))
            .find(|(_, moment)| moment.knocked_out)?;
        let record = index
            .kills
            .records()
            .iter()
            .chain(self.track.game.kill_records())
            .find(|r| r.victim == chosen && r.is_frag() && r.tick.abs_diff(knockout) <= 2)?;
        let killer = record.killer;
        (killer != chosen && self.track.game.rider(killer).is_some()).then_some(killer)
    }
    pub fn next_rider(&mut self) {
        if let Some(current) = self.chosen() {
            let mut seats = self.track.game.scores().map(|row| row.id);
            self.followed = seats
                .find(|id| *id > current)
                .or_else(|| self.track.game.scores().next().map(|r| r.id));
        }
    }
    pub fn frame(&self) -> Option<Snapshot> {
        if let Some((frame, _)) = &self.held_frame {
            return Some(frame.clone());
        }
        // The chase camera and photo mode look at the rider from outside,
        // so they need the full field with the followed rider in it.
        if self.chase || self.photo.is_some() {
            self.track.game.broadcast_frame(self.current()?)
        } else {
            self.track.game.snapshot(self.current()?)
        }
    }
    fn rider_number(&self) -> Option<RiderNumber> {
        if let Some((_, number)) = &self.held_frame {
            return Some(*number);
        }
        let current = self.current()?;
        let mut seats = self.track.game.scores();
        let number = seats.position(|r| r.id == current)? + 1;
        let count = number + seats.count();
        let character =
            peck_session::Appearance::unpack(self.track.game.rider(current)?.livery).rider;
        let shared_character = self
            .track
            .game
            .scores()
            .any(|r| r.id != current && usize::from(r.rider) == character);
        Some(RiderNumber {
            index: number,
            count,
            shared_character,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Action, Rules, Runner};

    #[test]
    fn the_photo_camera_orbits_within_its_limits() {
        let mut rig = PhotoRig {
            yaw: 0.,
            pitch: 0.,
            radius: 6.,
        };
        // Yaw 0 sits straight behind a rider facing +z.
        let behind = rig.offset(0.);
        assert!(behind.z < -5.9 && behind.x.abs() < 1e-4, "{behind}");
        rig.nudge(0., 9., 0.01);
        assert_eq!((rig.pitch, rig.radius), (1.35, PhotoRig::NEAR));
        rig.nudge(0., -9., 100.);
        assert_eq!((rig.pitch, rig.radius), (-0.12, PhotoRig::FAR));
        assert!((rig.offset(1.).length() - PhotoRig::FAR).abs() < 1e-3);
    }

    #[test]
    fn replay_library_sorts_verified_records_by_save_time() -> Result<()> {
        use std::{
            fs::{self, File, FileTimes},
            io::Write,
            time::Duration,
        };
        let dir = std::env::temp_dir().join(format!("peck-library-{}", std::process::id()));
        let folder = dir.join("records");
        for (name, arena, practice, bots, seconds) in [
            ("zzz-older.peck", peck_session::ArenaId::Coop, true, 0, 120),
            (
                "aaa-newer.peck",
                peck_session::ArenaId::Thornwatch,
                false,
                3,
                180,
            ),
            (
                "bbb-lan.peck",
                peck_session::ArenaId::RedGorge,
                false,
                0,
                160,
            ),
        ] {
            let mut runner = Runner::new(
                &dir,
                Rules {
                    map: arena,
                    practice,
                    bots,
                    ..Default::default()
                },
                7,
            )?;
            runner.events.push(Action::Join(1));
            for _ in 0..seconds {
                runner.step()?;
            }
            runner.flush()?;
            let recorded = runner.path.clone();
            drop(runner);
            let path = folder.join(name);
            fs::rename(recorded, &path)?;
            if bots != 0 {
                File::options()
                    .append(true)
                    .open(&path)?
                    .write_all(&[0, 0])?;
            }
            File::options().write(true).open(path)?.set_times(
                FileTimes::new().set_modified(UNIX_EPOCH + Duration::from_secs(seconds)),
            )?;
        }
        fs::write(folder.join("broken.peck"), b"not a recording")?;
        let mut list = Vec::new();
        let mut unreadable = 0;
        scan_saved_replays(&folder, |item| {
            match item {
                ScanItem::Replay(entry) => list.push(entry),
                ScanItem::Unreadable(u) => unreadable = u.paths.len(),
                ScanItem::Listed | ScanItem::Meta(..) => {}
            }
            true
        });
        assert_eq!(unreadable, 1, "broken.peck");
        assert_eq!(list.len(), 3);
        assert_eq!(list[0].path.file_name().unwrap(), "aaa-newer.peck");
        assert_eq!(list[0].arena, peck_session::ArenaId::Thornwatch);
        assert_eq!(list[0].kind, ReplayKind::Solo);
        assert_eq!(list[0].duration, Some(180));
        assert!(list[0].interrupted);
        assert_eq!(list[1].kind, ReplayKind::Lan);
        assert_eq!(list[2].kind, ReplayKind::Practice);
        assert!(!list[2].interrupted);
        assert_eq!(
            list[2].age(UNIX_EPOCH + Duration::from_secs(240)),
            "2 min ago"
        );
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn verified_fight_index_follows_the_selected_rider_and_seeks_exactly() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-fights-{}", std::process::id()));
        let mut runner = Runner::new(
            &dir,
            Rules {
                bots: 8,
                ..Default::default()
            },
            19,
        )?;
        let mut previous = BTreeMap::new();
        let mut expected = BTreeMap::<u64, BTreeMap<u32, CombatMoment>>::new();
        for tick in 1..=800 {
            runner.step()?;
            for entry in runner.game.scores() {
                let rider = runner.game.rider(entry.id).unwrap();
                let (last_score, was_dead) = previous
                    .insert(entry.id, (entry.frags, rider.dead > 0))
                    .unwrap_or_default();
                let frags = (entry.frags - last_score).max(0) as u8;
                let knocked_out = rider.dead > 0 && !was_dead;
                if frags > 0 || knocked_out {
                    expected
                        .entry(entry.id)
                        .or_default()
                        .insert(tick, CombatMoment { frags, knocked_out });
                }
            }
        }
        runner.flush()?;
        let mut reader = Playback::open(&runner.path)?;
        let index = Arc::new(Mutex::new(Checkpoints::new(reader.mark()?)));
        Checkpoints::build(reader, Arc::downgrade(&index))?;
        assert!(
            expected
                .values()
                .flatten()
                .any(|(_, result)| result.frags > 0)
        );
        assert!(
            expected
                .values()
                .flatten()
                .any(|(_, result)| result.knocked_out)
        );
        assert_eq!(index.lock().unwrap().fights, expected);

        let mut viewer = Viewer::open(&runner.path)?;
        viewer.checkpoints = index;
        let (&id, events) = expected
            .iter()
            .find(|(_, events)| events.len() >= 2)
            .unwrap();
        viewer.followed = Some(id);
        viewer.advance()?;
        let first = *events.first_key_value().unwrap().0;
        let second = *events.keys().nth(1).unwrap();
        assert!(first >= LEAD_IN, "a fight after the first 3 s: {first}");
        assert_eq!(viewer.controls().adjacent_fight(true), Some(first));
        // Round 20: a fight is watched from 3 s before it, playing.
        viewer.seek_fight(first)?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        assert_eq!(viewer.tick(), first - 180);
        assert!(viewer.transport == Transport::Playing);
        assert_eq!(viewer.controls().adjacent_fight(false), None);
        assert_eq!(viewer.controls().adjacent_fight(true), Some(second));
        viewer.next_rider();
        let next = viewer.current().unwrap();
        assert_ne!(next, id);
        let next_events: Vec<_> = expected
            .get(&next)
            .into_iter()
            .flatten()
            .map(|(&tick, &result)| (tick, result))
            .collect();
        assert_eq!(viewer.controls().fights, next_events);
        drop(viewer);
        drop(runner);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    /// Round 20: with Killer's view on, a knockout's 3 s lead-in follows the
    /// rider who eliminated the chosen one, then the camera comes back; the
    /// timeline keeps the chosen rider's fights. Off, it never leaves them.
    #[test]
    fn killers_view_follows_the_eliminator_through_the_lead_in() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-killer-view-{}", std::process::id()));
        let mut runner = Runner::new(
            &dir,
            Rules {
                bots: 8,
                ..Default::default()
            },
            19,
        )?;
        for _ in 0..1500 {
            runner.step()?;
        }
        runner.flush()?;
        let reader = Playback::open(&runner.path)?;
        let mut first = Playback::open(&runner.path)?;
        let index = Arc::new(Mutex::new(Checkpoints::new(first.mark()?)));
        Checkpoints::build(reader, Arc::downgrade(&index))?;
        let record = {
            let index = index.lock().unwrap();
            *index
                .kills
                .records()
                .iter()
                .find(|r| {
                    r.is_frag()
                        && r.killer != r.victim
                        && r.tick >= LEAD_IN
                        && index
                            .fights
                            .get(&r.victim)
                            .and_then(|f| f.get(&r.tick))
                            .is_some_and(|m| m.knocked_out)
                })
                .expect("a knockout by a rival")
        };
        let (victim, killer, knockout) = (record.victim, record.killer, record.tick);
        let mut viewer = Viewer::open(&runner.path)?;
        viewer.checkpoints = index;
        viewer.followed = Some(victim);
        viewer.killer_view = true;
        viewer.advance()?;
        assert_eq!(viewer.followed_id(), Some(victim));
        viewer.seek_fight(knockout)?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        assert_eq!(viewer.tick(), knockout - LEAD_IN);
        assert!(viewer.transport == Transport::Playing);
        // Through the lead-in, the eliminator's saddle.
        let victim_fights = viewer.controls().fights;
        while viewer.tick() <= knockout {
            assert_eq!(viewer.followed_id(), Some(killer), "tick {}", viewer.tick());
            assert_eq!(viewer.frame().map(|s| s.id), Some(killer));
            let controls = viewer.controls();
            assert!(controls.following_killer && controls.killer_view);
            assert_eq!(controls.fights, victim_fights);
            viewer.advance()?;
        }
        // After it, back to the chosen rider.
        assert_eq!(viewer.tick(), knockout + 1);
        assert_eq!(viewer.followed_id(), Some(victim));
        assert!(!viewer.controls().following_killer);
        for _ in 0..60 {
            viewer.advance()?;
            assert_eq!(viewer.followed_id(), Some(victim));
        }
        // Off: the lead-in stays with the chosen rider.
        viewer.killer_view = false;
        viewer.seek_fight(knockout)?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        assert_eq!(viewer.tick(), knockout - LEAD_IN);
        assert_eq!(viewer.followed_id(), Some(victim));
        drop(viewer);
        drop(runner);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn interrupted_replays_keep_a_seekable_verified_prefix() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-interrupted-{}", std::process::id()));
        let mut runner = Runner::new(&dir, Rules::default(), 72)?;
        runner.events.push(Action::Join(1));
        for _ in 0..92 {
            runner.step()?;
        }
        runner.flush()?;
        let prefix = std::fs::read(&runner.path)?;
        runner.step()?;
        runner.flush()?;
        let complete = std::fs::read(&runner.path)?;
        drop(runner);

        let mut bad_length = complete.clone();
        bad_length[prefix.len()..prefix.len() + 4].fill(0);
        let mut bad_hash = complete.clone();
        *bad_hash.last_mut().unwrap() ^= 1;
        for (label, bytes, strict_error) in [
            (
                "prefix",
                &complete[..prefix.len() + 2],
                "incomplete recording after tick 92",
            ),
            (
                "payload",
                &complete[..complete.len() - 1],
                "incomplete recording after tick 92",
            ),
            ("length", &bad_length, "invalid record length"),
            ("hash", &bad_hash, "state mismatch at tick 93"),
        ] {
            let path = dir.join(format!("{label}.peck"));
            std::fs::write(&path, bytes)?;
            let mut viewer = Viewer::open(&path)?;
            viewer.seek(u32::MAX)?;
            for _ in 0..10 {
                viewer.advance()?;
            }
            let controls = viewer.controls();
            assert_eq!(controls.duration, Some(92));
            assert_eq!(controls.verified_through, 92);
            assert!(controls.interrupted && !controls.seeking);
            assert!(controls.state == Transport::Finished);
            assert_eq!(viewer.frame().unwrap().tick, 92);
            viewer.toggle()?;
            viewer.advance()?;
            assert_eq!(viewer.frame().unwrap().tick, 1);
            assert!(
                peck_session::replay(&path)
                    .unwrap_err()
                    .to_string()
                    .contains(strict_error)
            );
        }
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn read_ahead_indexes_only_verified_ticks_within_the_checkpoint_limit() -> Result<()> {
        use peck_session::authority::Authority;
        use std::{
            fs::OpenOptions,
            io::{Read, Seek, SeekFrom, Write},
        };

        let dir = std::env::temp_dir().join(format!("peck-index-{}", std::process::id()));
        let mut runner = Runner::new(&dir, Rules::default(), 51)?;
        runner.events.push(Action::Join(1));
        let mut damaged_byte = 0;
        let mut expected = [0; 32];
        for tick in 1..=7800 {
            runner.step()?;
            if tick == 7643 {
                expected = runner.game.state_hash()?;
            }
            if tick == 7739 {
                runner.flush()?;
                damaged_byte = runner.path.metadata()?.len() - 1;
            }
        }
        runner.flush()?;
        let mut damaged = OpenOptions::new()
            .read(true)
            .write(true)
            .open(&runner.path)?;
        damaged.seek(SeekFrom::Start(damaged_byte))?;
        let mut byte = [0];
        damaged.read_exact(&mut byte)?;
        damaged.seek(SeekFrom::Start(damaged_byte))?;
        damaged.write_all(&[byte[0] ^ 1])?;
        drop(damaged);

        let mut track = Playback::open(&runner.path)?;
        let index = Arc::new(Mutex::new(Checkpoints::new(track.mark()?)));
        let reader = track.fork(&runner.path)?;
        track.advance()?;
        let error = Checkpoints::build(reader, Arc::downgrade(&index)).unwrap_err();
        assert!(error.to_string().contains("state mismatch at tick 7739"));
        assert_eq!(track.game.tick_no, 1);
        let index = index.lock().unwrap();
        assert!(index.verified_through < 7739);
        assert!(index.marks.len() < 128 && index.spacing == 120);
        assert_eq!(index.preceding(7800).tick(), 7680);
        let mark = index.preceding(7643);
        track.restore(mark)?;
        while track.game.tick_no < 7643 {
            assert!(track.advance()?);
        }
        assert_eq!(track.game.state_hash()?, expected);
        drop(track);
        std::fs::remove_file(&runner.path)?;
        Ok(())
    }

    #[test]
    fn rewind_restores_the_exact_paused_tick_and_full_chase_field() -> Result<()> {
        use peck_session::authority::Authority;
        let dir = std::env::temp_dir().join(format!("peck-viewer-rewind-{}", std::process::id()));
        let mut runner = Runner::new(
            &dir,
            Rules {
                bots: 5,
                ..Default::default()
            },
            86,
        )?;
        runner.events.push(Action::Join(7));
        let mut expected = [0; 32];
        for tick in 1..=637 {
            runner.step()?;
            if tick == 337 {
                expected = runner.game.state_hash()?;
            }
        }
        runner.flush()?;
        let mut viewer = Viewer::open(&runner.path)?;
        viewer.advance()?;
        viewer.advance()?;
        assert_eq!(viewer.controls().duration, Some(637));
        viewer.scrub(337, true)?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        for _ in 0..8 {
            viewer.advance()?;
        }
        assert_eq!(viewer.frame().unwrap().tick, 337);
        assert_eq!(viewer.track.game.state_hash()?, expected);
        assert!(!viewer.audible());
        viewer.scrub(337, false)?;
        assert!(viewer.audible());
        viewer.advance()?;
        assert_eq!(viewer.tick(), 338);
        viewer.toggle()?;
        viewer.seek(520)?;
        viewer.advance()?;
        assert!(viewer.controls().seeking);
        viewer.seek(337)?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        assert_eq!(viewer.track.game.state_hash()?, expected);
        assert!(viewer.transport == Transport::Paused);
        viewer.seek(u32::MAX)?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        assert_eq!(viewer.tick(), 637);
        viewer.chase = true;
        viewer.rewind()?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        assert_eq!(viewer.tick(), 337);
        assert_eq!(viewer.track.game.state_hash()?, expected);
        assert!(viewer.transport == Transport::Paused);
        let shot = viewer.frame().unwrap();
        assert_eq!(shot.others.len(), 6);
        assert!(shot.others.iter().any(|r| r.id == shot.id));
        viewer.step_frame(true)?;
        assert_eq!(viewer.tick(), 338);
        viewer.step_frame(false)?;
        while viewer.controls().seeking {
            viewer.advance()?;
        }
        assert_eq!(viewer.track.game.state_hash()?, expected);
        assert!(viewer.transport == Transport::Paused);
        viewer.rewind()?;
        viewer.rewind()?;
        assert_eq!(viewer.tick(), 0);
        drop(runner);
        drop(viewer);
        std::fs::remove_dir_all(dir)?;
        Ok(())
    }
    #[test]
    fn pause_switch_disconnect_finish_and_rewatch_the_same_file() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-viewer-test-{}", std::process::id()));
        let mut runner = Runner::new(&dir, Rules::default(), 42)?;
        runner.events.extend([Action::Join(14), Action::Join(27)]);
        runner.step()?;
        runner.events.push(Action::Leave(14, "Left".into()));
        runner.step()?;
        runner.flush()?;
        let mut viewer = Viewer::open(&runner.path)?;
        viewer.advance()?;
        assert_eq!(viewer.frame().unwrap().id, 14);
        assert_eq!(
            viewer.rider_number(),
            Some(RiderNumber {
                index: 1,
                count: 2,
                shared_character: true
            })
        );
        viewer.toggle()?;
        viewer.next_rider();
        viewer.advance()?;
        assert_eq!((viewer.tick(), viewer.frame().unwrap().id), (1, 27));
        assert_eq!(
            viewer.rider_number(),
            Some(RiderNumber {
                index: 2,
                count: 2,
                shared_character: true
            })
        );
        viewer.next_rider();
        assert_eq!(viewer.frame().unwrap().id, 14);
        viewer.toggle()?;
        viewer.advance()?;
        assert_eq!(viewer.frame().unwrap().id, 27);
        assert_eq!(
            viewer.rider_number(),
            Some(RiderNumber {
                index: 1,
                count: 1,
                shared_character: false
            })
        );
        viewer.advance()?;
        assert!(viewer.transport == Transport::Finished);
        let _newer = Runner::new(&dir, Rules::default(), 66)?;
        viewer.toggle()?;
        viewer.advance()?;
        assert_eq!((viewer.tick(), viewer.frame().unwrap().id), (1, 14));
        std::fs::remove_file(&runner.path)?;
        std::fs::remove_file(&_newer.path)?;
        Ok(())
    }
}
