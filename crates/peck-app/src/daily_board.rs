//! The daily gorge's friends board: your best daily time, and your friends',
//! with "Ride against Sam" to race a friend's ghost.
//!
//! **Opt-in, signed-in only.** Nothing is published or fetched until a
//! signed-in rider turns the board on (the Daily gorge card on the Courses
//! page). The choice is kept per persona, on this computer, and is off for
//! every persona until that persona turns it on. Turning it off publishes
//! nothing more and takes back what this install published (below).
//!
//! **Who counts as a friend.** Only riders this player already chose: the
//! friends in the played-with book (Add friend, a friend link), and My
//! Signet contacts the game has met in a room (Played with). Blocked
//! contacts never count. Nobody becomes a friend through the board.
//!
//! **The event.** One addressable ("parameterized replaceable", NIP-01)
//! event per rider per day, replaced by each new best:
//!
//! ```text
//! kind 30913, content: the ghost, or "" (see below)
//! ["d", "peck-daily-2026-12-09"]       the UTC day: one event per day
//! ["expiration", "<created_at + 3 days>"]   NIP-40
//! ["alt", "Pecking Order daily gorge time"]
//! ["rules", "61"]                      the rules VERSION
//! ["setup", "GorgeRun/5"]              the day's course and setup byte
//! ["score", "1234"]
//! ["ticks", "5400"]                    the run's length at 60 Hz
//! ["ghost", "10"]                      only with a ghost: its samples a second
//! ```
//!
//! The ghost is the run sampled at [`GHOST_HZ`], packed in columns of
//! differences, deflated and base64'd, at most [`MAX_GHOST`] bytes; a run too
//! long for that goes out with its time alone. A withdrawn day is the same
//! address with empty content and `["status", "withdrawn"]` and no time.
//!
//! **What signs it.** The install's runtime key, the key the persona's My
//! Signet attestation vouches for: the same key and the same check as the
//! "I have added you" statement (`added_me`, kind 20420). The attestation
//! itself is never published (the decented-signet kit rules: no
//! persona-to-game link on a relay). A reader already holds each friend's
//! attestation, from the played-with book or the Played with list, and
//! accepts an event only when its signature verifies, its author is a
//! runtime key such an attestation names, and that attestation verifies for
//! this game, in date, for that key. So a relay sees a runtime key's daily
//! time, never whose it is; a friend sees it is Sam's. The persona's remote
//! signer is not asked to sign: that would publish the persona's own key
//! beside this game's name, and asks My Signet for every new best.
//!
//! **What is read.** One request for the day's `d` tag on the player's
//! relays (not a list of friends' keys, which would tell a relay who plays
//! with whom), capped, then everything is checked here: the kind, the day,
//! the rules VERSION, the day's setup, a time no rider could beat (below
//! [`floor_ticks`]), a creation time inside that day, the size, the
//! signature and the attestation. Other days', other setups' and strangers'
//! events are dropped.
//!
//! **Taking it back.** Turning the board off replaces each day this install
//! published (the last three days) with the withdrawn event, then sends one
//! NIP-09 deletion (kind 5) naming those addresses and event ids. A relay
//! may ignore a deletion; the withdrawn replacement and the 3-day expiry
//! limit what one that does can still show. Events from an earlier runtime
//! key (before a sign-out) can't be signed for any more and run out by
//! their expiry.
//!
//! Nothing here touches the game link, and nothing here logs a key.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use decented_signet::relay::{Connector, FetchReport};
use decented_signet::{Task, verify_attestation};
use nostr::{
    Event, EventBuilder, EventId, Filter, JsonUtil, Keys, Kind, PublicKey, Tag, Timestamp,
};
use peck_session::{HZ, Remote};
use serde::{Deserialize, Serialize};

use crate::ghost::{self, GHOST_ID, Ghost};

/// The event's kind: addressable, Pecking Order's own (public room
/// listings are 30912).
pub const KIND: u16 = 30913;
/// The `d` tag's prefix; the UTC date follows.
pub const D_PREFIX: &str = "peck-daily-";
/// How long an event is good for (NIP-40).
pub const LIFETIME: u64 = 3 * 86_400;
/// The ghost's samples a second.
pub const GHOST_HZ: u32 = 10;
/// The longest ghost carried, as base64 text.
pub const MAX_GHOST: usize = 32 * 1024;
/// The longest event read, as JSON.
pub const MAX_EVENT: usize = MAX_GHOST + 4 * 1024;
/// Friends listed on the card (you are listed besides).
pub const SHOWN: usize = 5;
/// Most events one look takes from the relays.
const FETCH_LIMIT: usize = 300;
/// A look at most this often while the card is open.
pub const LOOK_EVERY: Duration = Duration::from_secs(60);
/// A failed take-back is tried again this often while the board is off.
const RETRACT_EVERY: Duration = Duration::from_secs(60);
/// How far a creation time may lie outside its day, or ahead of this clock.
const SKEW: u64 = 60 * 60;
/// Faster than this over a course's length is no ride: metres a second.
const FASTEST: f32 = 40.;
/// A packed ghost's version.
const PACK_VERSION: u8 = 1;
/// Ticks between samples.
const STEP: usize = (HZ / GHOST_HZ) as usize;
/// The longest run kept, in ticks (as `ghost`): ten minutes.
const LONGEST: usize = 10 * 60 * HZ as usize;
/// The largest unpacked ghost read.
const MAX_UNPACKED: u64 = 160 * 1024;
const FILE_VERSION: u32 = 1;
/// Most results remembered, to take back (each day's bests within its lifetime).
const KEEP_SENT: usize = 32;

/// The `d` tag of `day` (days since 1970, UTC).
pub fn d_tag(day: u64) -> String {
    format!("{D_PREFIX}{}", ghost::day_date(day))
}

/// The day's course and setup, as its `setup` tag says them.
pub fn setup_tag(day: u64) -> String {
    let (map, setup) = ghost::daily(day);
    format!("{map:?}/{}", setup.byte())
}

/// The fewest ticks a run of `day`'s course could take.
pub fn floor_ticks(day: u64) -> u32 {
    let (map, _) = ghost::daily(day);
    let length = peck_session::gallery::layout(map).length;
    (length / FASTEST * HZ as f32) as u32
}

fn tag(parts: &[&str]) -> Tag {
    Tag::parse(parts.iter().copied()).expect("a tag with a name always parses")
}

fn first_tag<'a>(ev: &'a Event, name: &str) -> Option<&'a str> {
    ev.tags.iter().find_map(|t| {
        let s = t.as_slice();
        (s.len() >= 2 && s[0] == name).then(|| s[1].as_str())
    })
}

// ── The ghost, packed ──

fn put16(out: &mut Vec<u8>, v: u16) {
    out.extend_from_slice(&v.to_le_bytes());
}

/// A ghost sampled at [`GHOST_HZ`], packed for an event's content: `None`
/// when it is empty or too big for [`MAX_GHOST`].
pub fn pack(g: &Ghost) -> Option<String> {
    let frames = g.frames();
    if frames.is_empty() || frames.len() > LONGEST + 1 {
        return None;
    }
    let last = frames.len() - 1;
    let mut at: Vec<usize> = (0..=last).step_by(STEP).collect();
    if at.last() != Some(&last) {
        at.push(last);
    }
    let mut template = frames[0].1;
    template.id = GHOST_ID;
    let template = peck_session::encode(&template);
    let mut raw = vec![PACK_VERSION, GHOST_HZ as u8];
    raw.extend_from_slice(&(at.len() as u32).to_le_bytes());
    raw.extend_from_slice(&(last as u32).to_le_bytes());
    put16(&mut raw, template.len() as u16);
    raw.extend_from_slice(&template);
    let along = |i: usize| (frames[i].0 * 10.).round().clamp(0., 65_535.) as u16;
    let columns: [&dyn Fn(usize) -> u16; 7] = [
        &along,
        &|i| frames[i].1.xyz[0] as u16,
        &|i| frames[i].1.xyz[1] as u16,
        &|i| frames[i].1.xyz[2] as u16,
        &|i| frames[i].1.yaw as u16,
        &|i| frames[i].1.pitch as u16,
        &|i| frames[i].1.heading as u16,
    ];
    for column in columns {
        let mut before = 0u16;
        for &i in &at {
            let v = column(i);
            put16(&mut raw, v.wrapping_sub(before));
            before = v;
        }
    }
    for &i in &at {
        raw.push(frames[i].1.speed);
    }
    for &i in &at {
        raw.push(peck_session::encode(&frames[i].1.motion)[0]);
    }
    for &i in &at {
        raw.push(u8::from(frames[i].1.mounted));
    }
    let mut z = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    z.write_all(&raw).ok()?;
    let text = base64::engine::general_purpose::STANDARD.encode(z.finish().ok()?);
    (text.len() <= MAX_GHOST).then_some(text)
}

struct Reader<'a>(&'a [u8]);
impl Reader<'_> {
    fn take(&mut self, n: usize) -> Option<&[u8]> {
        if self.0.len() < n {
            return None;
        }
        let (a, b) = self.0.split_at(n);
        self.0 = b;
        Some(a)
    }
    fn u8(&mut self) -> Option<u8> {
        self.take(1).map(|b| b[0])
    }
    fn u16(&mut self) -> Option<u16> {
        self.take(2).map(|b| u16::from_le_bytes([b[0], b[1]]))
    }
    fn u32(&mut self) -> Option<u32> {
        self.take(4)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }
}

fn lerp16(a: i16, b: i16, f: f32) -> i16 {
    (a as f32 + (b as f32 - a as f32) * f).round() as i16
}

/// An angle between `a` and `b` the short way round (yaw units wrap).
fn turn16(a: i16, b: i16, f: f32) -> i16 {
    a.wrapping_add((b.wrapping_sub(a) as f32 * f).round() as i16)
}

/// A ghost from an event's content, back at the game's tick rate (the
/// samples in between drawn straight): `None` for anything malformed.
pub fn unpack(text: &str, score: i32, ticks: u32) -> Option<Ghost> {
    if text.is_empty() || text.len() > MAX_GHOST {
        return None;
    }
    let packed = base64::engine::general_purpose::STANDARD
        .decode(text.as_bytes())
        .ok()?;
    let mut raw = Vec::new();
    flate2::read::DeflateDecoder::new(packed.as_slice())
        .take(MAX_UNPACKED + 1)
        .read_to_end(&mut raw)
        .ok()?;
    if raw.len() as u64 > MAX_UNPACKED {
        return None;
    }
    let mut r = Reader(&raw);
    if r.u8()? != PACK_VERSION || u32::from(r.u8()?) != GHOST_HZ {
        return None;
    }
    let n = r.u32()? as usize;
    let last = r.u32()? as usize;
    if last > LONGEST || n != last / STEP + 1 + usize::from(last % STEP != 0) {
        return None;
    }
    let tl = usize::from(r.u16()?);
    let mut template: Remote = peck_session::decode(r.take(tl)?, 256)?;
    template.id = GHOST_ID;
    template.last_shot = 0;
    template.hurt_age = u8::MAX;
    let mut cols: Vec<Vec<u16>> = Vec::with_capacity(7);
    for _ in 0..7 {
        let mut v = Vec::with_capacity(n);
        let mut before = 0u16;
        for _ in 0..n {
            before = before.wrapping_add(r.u16()?);
            v.push(before);
        }
        cols.push(v);
    }
    let speed = r.take(n)?.to_vec();
    let motion = r.take(n)?.to_vec();
    let mounted = r.take(n)?.to_vec();
    if !r.0.is_empty() {
        return None;
    }
    let sample = |k: usize| -> Option<(f32, Remote)> {
        let mut m = template;
        m.xyz = [cols[1][k] as i16, cols[2][k] as i16, cols[3][k] as i16];
        m.yaw = cols[4][k] as i16;
        m.pitch = cols[5][k] as i16;
        m.heading = cols[6][k] as i16;
        m.speed = speed[k];
        m.motion = peck_session::decode(&motion[k..k + 1], 1)?;
        m.mounted = mounted[k] != 0;
        Some((cols[0][k] as f32 / 10., m))
    };
    let samples: Vec<(f32, Remote)> = (0..n).map(sample).collect::<Option<_>>()?;
    let mut frames = Vec::with_capacity(last + 1);
    for t in 0..=last {
        let k = t / STEP;
        let (a0, a) = samples[k];
        let Some(&(b0, b)) = samples.get(k + 1) else {
            frames.push((a0, a));
            continue;
        };
        let t1 = ((k + 1) * STEP).min(last);
        let f = (t - k * STEP) as f32 / (t1 - k * STEP).max(1) as f32;
        let mut m = a;
        for i in 0..3 {
            m.xyz[i] = lerp16(a.xyz[i], b.xyz[i], f);
        }
        m.yaw = turn16(a.yaw, b.yaw, f);
        m.pitch = lerp16(a.pitch, b.pitch, f);
        m.heading = turn16(a.heading, b.heading, f);
        frames.push((a0 + (b0 - a0) * f, m));
    }
    Some(Ghost::from_frames(score, ticks, frames))
}

// ── Events ──

/// `day`'s result, signed by `runtime`: the score, the ticks and the ghost
/// when it packs small enough.
pub fn result_event(runtime: &Keys, day: u64, best: &Ghost, created: u64) -> Option<Event> {
    let ghost = pack(best);
    let mut tags = vec![
        tag(&["d", &d_tag(day)]),
        Tag::expiration(Timestamp::from(created + LIFETIME)),
        tag(&["alt", "Pecking Order daily gorge time"]),
        tag(&["rules", &peck_session::VERSION.to_string()]),
        tag(&["setup", &setup_tag(day)]),
        tag(&["score", &best.score.to_string()]),
        tag(&["ticks", &best.ticks.to_string()]),
    ];
    if ghost.is_some() {
        tags.push(tag(&["ghost", &GHOST_HZ.to_string()]));
    }
    EventBuilder::new(Kind::Custom(KIND), ghost.unwrap_or_default())
        .tags(tags)
        .custom_created_at(Timestamp::from(created))
        .sign_with_keys(runtime)
        .ok()
}

/// The day at `d` taken back: same address, no time, no ghost.
pub fn withdrawn_event(runtime: &Keys, d: &str, created: u64) -> Option<Event> {
    EventBuilder::new(Kind::Custom(KIND), "")
        .tags([
            tag(&["d", d]),
            Tag::expiration(Timestamp::from(created + LIFETIME)),
            tag(&["status", "withdrawn"]),
        ])
        .custom_created_at(Timestamp::from(created))
        .sign_with_keys(runtime)
        .ok()
}

/// A NIP-09 deletion of the days at `ds` and the events `ids`.
pub fn deletion_event(
    runtime: &Keys,
    ds: &[String],
    ids: &[EventId],
    created: u64,
) -> Option<Event> {
    let me = runtime.public_key().to_hex();
    let mut tags: Vec<Tag> = ds
        .iter()
        .map(|d| tag(&["a", &format!("{KIND}:{me}:{d}")]))
        .collect();
    tags.extend(ids.iter().map(|id| tag(&["e", &id.to_hex()])));
    tags.push(tag(&["k", &KIND.to_string()]));
    EventBuilder::new(Kind::EventDeletion, "")
        .tags(tags)
        .custom_created_at(Timestamp::from(created))
        .sign_with_keys(runtime)
        .ok()
}

/// A rider whose events may be read: a runtime key and the attestation that
/// names it, from the book or the Played with list.
#[derive(Clone, Debug)]
pub struct Known {
    pub runtime: PublicKey,
    pub persona: PublicKey,
    pub attestation: String,
}

/// A friend's verified result.
#[derive(Clone)]
pub struct Entry {
    pub persona: PublicKey,
    pub score: i32,
    pub ticks: u32,
    pub ghost: Option<Ghost>,
}

/// Check one event against `day`, this clock and the riders this player
/// knows: the friend's result, or `None`.
pub fn read(ev: &Event, day: u64, now: u64, known: &[Known]) -> Option<Entry> {
    if ev.as_json().len() > MAX_EVENT || ev.kind != Kind::Custom(KIND) {
        return None;
    }
    if first_tag(ev, "d") != Some(d_tag(day).as_str())
        || first_tag(ev, "status").is_some()
        || first_tag(ev, "rules") != Some(peck_session::VERSION.to_string().as_str())
        || first_tag(ev, "setup") != Some(setup_tag(day).as_str())
    {
        return None;
    }
    let score: i32 = first_tag(ev, "score")?.parse().ok()?;
    let ticks: u32 = first_tag(ev, "ticks")?.parse().ok()?;
    if !(0..=100_000).contains(&score) || ticks < floor_ticks(day) || ticks as usize > LONGEST {
        return None;
    }
    let at = ev.created_at.as_secs();
    let start = day * 86_400;
    if at + SKEW < start || at > start + 86_400 + SKEW || at > now + SKEW {
        return None;
    }
    if ev.tags.expiration().is_some_and(|e| e.as_secs() < now) {
        return None;
    }
    let k = known.iter().find(|k| k.runtime == ev.pubkey)?;
    ev.verify().ok()?;
    let info = verify_attestation(
        crate::account::APP_ID,
        k.attestation.as_bytes(),
        &ev.pubkey,
        now,
    )
    .ok()?;
    if info.persona != k.persona {
        return None;
    }
    let ghost = first_tag(ev, "ghost")
        .filter(|hz| *hz == GHOST_HZ.to_string())
        .and_then(|_| unpack(&ev.content, score, ticks))
        .filter(|g| g.frames().len() <= ticks as usize + 1);
    Some(Entry {
        persona: info.persona,
        score,
        ticks,
        ghost,
    })
}

/// Best first: the higher score, then the quicker run.
pub fn rank(entries: &mut Vec<Entry>) {
    entries.sort_by(|a, b| b.score.cmp(&a.score).then(a.ticks.cmp(&b.ticks)));
    let mut seen = Vec::new();
    entries.retain(|e| {
        let first = !seen.contains(&e.persona);
        seen.push(e.persona);
        first
    });
}

// ── What this persona chose and sent (this computer only) ──

#[derive(Clone, Serialize, Deserialize)]
struct Sent {
    d: String,
    /// The runtime key that signed it, hex: only it can take it back.
    runtime: String,
    id: String,
    at: u64,
}

#[derive(Default, Serialize, Deserialize)]
struct File {
    version: u32,
    on: bool,
    sent: Vec<Sent>,
}

// ── The board ──

/// One row of the card.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Row {
    pub name: String,
    pub score: i32,
    pub ticks: u32,
    pub you: bool,
    /// Their ghost came along: "Ride against" is offered.
    pub ghost: bool,
}

/// What the Daily gorge card shows.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct View {
    /// Signed in with a live attestation: the board may be turned on.
    pub available: bool,
    pub on: bool,
    /// Best first: up to [`SHOWN`] friends, and you.
    pub rows: Vec<Row>,
    /// A look is under way and nothing has come yet.
    pub looking: bool,
    pub note: Option<String>,
}

/// The board's state for the signed-in persona.
#[derive(Default)]
pub struct Board {
    path: Option<PathBuf>,
    file: File,
    publish: Option<Task<bool>>,
    /// A result not yet confirmed by a relay: sent again at the next look.
    unsent: Option<Event>,
    retract: Option<Task<bool>>,
    retract_at: Option<Instant>,
    fetch: Option<(u64, Task<FetchReport>)>,
    looked: Option<(u64, Instant)>,
    /// Friends' results for a day, checked, best first.
    entries: (u64, Vec<Entry>),
    /// Your own best on a day.
    mine: Option<(u64, Option<(i32, u32)>)>,
    pub note: Option<String>,
}

/// Where the board sends and reads.
pub struct Net {
    pub connector: Arc<dyn Connector>,
    pub relays: Vec<String>,
    pub timeout: Duration,
}

impl Board {
    fn file_path(dir: &Path, owner: &str) -> PathBuf {
        dir.join("daily-board").join(format!("{owner}.json"))
    }

    /// The board for this persona (hex), or a closed one while signed out.
    pub fn open(dir: &Path, owner: Option<&str>) -> Board {
        let Some(owner) =
            owner.filter(|o| o.len() == 64 && o.bytes().all(|b| b.is_ascii_hexdigit()))
        else {
            return Board::default();
        };
        let path = Self::file_path(dir, owner);
        let file = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<File>(&t).ok())
            .filter(|f| f.version == FILE_VERSION)
            .unwrap_or_default();
        Board {
            path: Some(path),
            file,
            ..Board::default()
        }
    }

    pub fn is_open_for(&self, dir: &Path, owner: Option<&str>) -> bool {
        match (owner, &self.path) {
            (Some(o), Some(p)) => *p == Self::file_path(dir, o),
            (None, None) => true,
            _ => false,
        }
    }

    pub fn on(&self) -> bool {
        self.path.is_some() && self.file.on
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let file = File {
            version: FILE_VERSION,
            on: self.file.on,
            sent: self.file.sent.clone(),
        };
        match serde_json::to_string_pretty(&file) {
            Ok(text) => {
                if let Err(e) = crate::passes::write_private_atomic(path, &text) {
                    crate::diag!("daily board: not saved ({})", e.kind());
                }
            }
            Err(_) => crate::diag!("daily board: not saved"),
        }
    }

    /// Turn the board on (`true`) or off. Off takes back what `runtime`
    /// published and forgets the friends' times.
    pub fn set_on(&mut self, on: bool, runtime: &Keys, net: &Net, now: u64) {
        if self.path.is_none() || self.file.on == on {
            return;
        }
        self.file.on = on;
        self.save();
        if on {
            self.note = None;
            self.looked = None;
        } else {
            self.publish = None;
            self.unsent = None;
            self.fetch = None;
            self.looked = None;
            self.entries = (0, Vec::new());
            self.note = Some("Board off. Taking back your daily times…".into());
            self.take_back(runtime, net, now);
        }
    }

    /// Send the withdrawn days and the deletion for what `runtime` sent.
    fn take_back(&mut self, runtime: &Keys, net: &Net, now: u64) {
        let me = runtime.public_key().to_hex();
        let mine: Vec<&Sent> = self.file.sent.iter().filter(|s| s.runtime == me).collect();
        if mine.is_empty() {
            // Nothing this key can sign for; the rest runs out by expiry.
            if !self.file.sent.is_empty() {
                self.file.sent.clear();
                self.save();
            }
            self.note = Some("Board off. Nothing more is shared.".into());
            return;
        }
        // After every result sent, so a relay keeps the withdrawal.
        let created = mine.iter().map(|s| s.at + 1).max().unwrap_or(now).max(now);
        let mut ds: Vec<String> = mine.iter().map(|s| s.d.clone()).collect();
        ds.sort();
        ds.dedup();
        let ids: Vec<EventId> = mine
            .iter()
            .filter_map(|s| EventId::from_hex(&s.id).ok())
            .collect();
        let mut events: Vec<Event> = ds
            .iter()
            .filter_map(|d| withdrawn_event(runtime, d, created))
            .collect();
        events.extend(deletion_event(runtime, &ds, &ids, created));
        let relay = net.connector.connect(&net.relays);
        let timeout = net.timeout;
        self.retract = Some(Task::spawn(async move {
            let mut ok = true;
            for ev in &events {
                ok &= relay.publish_acked(ev).wait(timeout).await.succeeded();
            }
            ok
        }));
        self.retract_at = Some(Instant::now());
    }

    /// A new best on `day`'s daily gorge: publish it when the board is on.
    pub fn publish(&mut self, day: u64, best: &Ghost, runtime: &Keys, net: &Net, now: u64) {
        self.mine = Some((day, Some((best.score, best.ticks))));
        if !self.on() {
            return;
        }
        // Never older than what this key sent for the day, so it replaces it.
        let d = d_tag(day);
        let me = runtime.public_key().to_hex();
        let after = self
            .file
            .sent
            .iter()
            .filter(|s| s.d == d && s.runtime == me)
            .map(|s| s.at + 1)
            .max()
            .unwrap_or(0);
        let Some(ev) = result_event(runtime, day, best, now.max(after)) else {
            return;
        };
        // Noted before it goes, so turning the board off takes it back
        // even if it lands late.
        self.file.sent.push(Sent {
            d,
            runtime: me,
            id: ev.id.to_hex(),
            at: ev.created_at.as_secs(),
        });
        // What has run out on the relays needs no taking back.
        self.file.sent.retain(|s| s.at + LIFETIME + SKEW > now);
        let keep_from = self.file.sent.len().saturating_sub(KEEP_SENT);
        self.file.sent.drain(..keep_from);
        self.save();
        self.send(ev, net);
    }

    fn send(&mut self, ev: Event, net: &Net) {
        let relay = net.connector.connect(&net.relays);
        let timeout = net.timeout;
        self.unsent = Some(ev.clone());
        self.publish = Some(Task::spawn(async move {
            relay.publish_acked(&ev).wait(timeout).await.succeeded()
        }));
    }

    /// The card is showing `day`: look for friends' times now and then,
    /// and send a result that didn't go out.
    pub fn look(&mut self, day: u64, dir: &Path, net: &Net) {
        if self.mine.is_none_or(|(d, _)| d != day) {
            self.mine = Some((day, ghost::load_daily(dir, day).map(|g| (g.score, g.ticks))));
        }
        if !self.on() || self.fetch.is_some() {
            return;
        }
        if self
            .looked
            .is_some_and(|(d, at)| d == day && at.elapsed() < LOOK_EVERY)
        {
            return;
        }
        if self.publish.is_none()
            && let Some(ev) = self.unsent.clone()
            && first_tag(&ev, "d") == Some(d_tag(day).as_str())
        {
            self.send(ev, net);
        }
        self.looked = Some((day, Instant::now()));
        let relay = net.connector.connect(&net.relays);
        let timeout = net.timeout;
        let filter = Filter::new()
            .kind(Kind::Custom(KIND))
            .identifier(d_tag(day))
            .limit(FETCH_LIMIT);
        self.fetch = Some((
            day,
            Task::spawn(async move {
                decented_signet::relay::fetch_report(relay.as_ref(), vec![filter], timeout).await
            }),
        ));
    }

    /// Drive the work under way. `known` is asked for only when a look has
    /// answered; `runtime` and `net` retry a take-back.
    pub fn poll(
        &mut self,
        now: u64,
        known: impl FnOnce() -> Vec<Known>,
        runtime: &Keys,
        net: &Net,
    ) {
        if let Some(t) = &self.publish
            && let Some(ok) = t.poll()
        {
            self.publish = None;
            if ok {
                self.unsent = None;
                self.note = None;
                // Friends' times again, with yours among them.
                self.looked = None;
            } else {
                self.note =
                    Some("Couldn't reach the relays. Your time goes out at the next look.".into());
            }
        }
        if let Some(t) = &self.retract
            && let Some(ok) = t.poll()
        {
            self.retract = None;
            if self.on() {
                // Turned on again meanwhile: what it sent since stays noted.
            } else if ok {
                self.file.sent.clear();
                self.save();
                self.note = Some("Board off. Your daily times were taken back.".into());
            } else {
                self.note = Some(
                    "Board off. Couldn't reach the relays to take your times back; trying again."
                        .into(),
                );
            }
        }
        if !self.on()
            && self.retract.is_none()
            && !self.file.sent.is_empty()
            && self
                .retract_at
                .is_some_and(|at| at.elapsed() >= RETRACT_EVERY)
        {
            self.take_back(runtime, net, now);
        }
        if let Some((day, t)) = &self.fetch
            && let Some(report) = t.poll()
        {
            let day = *day;
            self.fetch = None;
            if !self.on() {
                return;
            }
            let known = known();
            let mut entries: Vec<Entry> = report
                .events
                .iter()
                .filter_map(|ev| read(ev, day, now, &known))
                .collect();
            rank(&mut entries);
            self.entries = (day, entries);
            self.note = (!report.reached())
                .then(|| "Couldn't reach the relays. Trying again in a minute.".into());
        }
    }

    /// Look again at once, the next time the card asks.
    #[cfg(test)]
    pub fn look_again(&mut self) {
        self.looked = None;
    }

    /// Friends' checked results on `day`, best first.
    pub fn entries(&self, day: u64) -> &[Entry] {
        if self.entries.0 == day {
            &self.entries.1
        } else {
            &[]
        }
    }

    /// The card's view, naming each friend with `name`.
    pub fn view(
        &self,
        day: u64,
        available: bool,
        mut name: impl FnMut(&PublicKey) -> String,
    ) -> View {
        let on = available && self.on();
        let mut rows: Vec<Row> = Vec::new();
        if on {
            rows = self
                .entries(day)
                .iter()
                .take(SHOWN)
                .map(|e| Row {
                    name: name(&e.persona),
                    score: e.score,
                    ticks: e.ticks,
                    you: false,
                    ghost: e.ghost.is_some(),
                })
                .collect();
            if let Some((d, Some((score, ticks)))) = self.mine
                && d == day
            {
                let at = rows
                    .iter()
                    .position(|r| {
                        (r.score, std::cmp::Reverse(r.ticks)) < (score, std::cmp::Reverse(ticks))
                    })
                    .unwrap_or(rows.len());
                rows.insert(
                    at,
                    Row {
                        name: "You".into(),
                        score,
                        ticks,
                        you: true,
                        ghost: false,
                    },
                );
            }
        }
        View {
            available,
            on,
            looking: on && self.fetch.is_some() && self.entries.0 != day,
            rows,
            note: self.note.clone(),
        }
    }

    /// The ghost of the friend in row `row` of [`Board::view`] on `day`.
    pub fn ghost(&self, day: u64, row: usize) -> Option<(PublicKey, Ghost)> {
        let shown = self.view(day, true, |_| String::new());
        let r = shown.rows.get(row).filter(|r| !r.you)?;
        // Rows other than yours are the friends' entries in order.
        let k = shown.rows[..row].iter().filter(|r| !r.you).count();
        let e = self.entries(day).get(k)?;
        debug_assert_eq!(e.score, r.score);
        Some((e.persona, e.ghost.clone()?))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::account::{Account, SignInStage, fake_signer};
    use decented_signet::relay::{FakeNetwork, FakeRelayHub};
    use peck_session::PeerPersona;

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("peck-daily-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    fn sign_in(a: &mut Account) {
        a.begin_sign_in(false);
        let deadline = Instant::now() + Duration::from_secs(20);
        let mut approved = false;
        while !matches!(a.stage, SignInStage::Done { .. } | SignInStage::Failed(_)) {
            a.poll();
            if a.stage == SignInStage::Approve && !approved {
                approved = a.fake_approve();
            }
            assert!(Instant::now() < deadline, "sign-in stuck");
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(a.attested());
    }

    fn shown(a: &Account) -> PeerPersona {
        let id = a.identity_for_play().unwrap();
        PeerPersona {
            pubkey: id.pubkey().to_bytes(),
            attestation: id.attestation().map(str::to_owned),
            inbox_relays: vec![],
        }
    }

    /// A run down a bending line at gallop speed, `secs` long.
    fn run(score: i32, secs: f32) -> Ghost {
        let ticks = (secs * HZ as f32) as u32;
        let rider = peck_session::Rider::spawn(1, 0);
        let frames = (0..=ticks)
            .map(|t| {
                let s = t as f32 / HZ as f32;
                let along = s * 22.;
                let pos = glam::Vec3::new((s * 0.7).sin() * 9., 1. + (s * 2.).sin() * 0.4, along);
                let mut r = Remote::from_rider(GHOST_ID, rider, t);
                r.xyz = peck_session::pack(pos);
                r.yaw = (s * 3000.) as i16;
                r.heading = r.yaw;
                r.speed = 150;
                r.mounted = true;
                (along, r)
            })
            .collect();
        Ghost::from_frames(score, ticks, frames)
    }

    fn today() -> u64 {
        ghost::today()
    }

    /// Poll and check with `step` until it says done.
    fn until(what: &str, mut step: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !step() {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    fn a_ghost_round_trips_small_and_close() {
        let g = run(4321, 95.);
        let text = pack(&g).expect("packs");
        assert!(text.len() <= MAX_GHOST, "{} bytes", text.len());
        let back = unpack(&text, g.score, g.ticks).expect("unpacks");
        assert_eq!((back.score, back.ticks), (g.score, g.ticks));
        assert_eq!(back.frames().len(), g.frames().len());
        for (t, ((a0, a), (b0, b))) in g.frames().iter().zip(back.frames()).enumerate() {
            let gap = a.position().distance(b.position());
            assert!(gap < 0.5, "tick {t}: {gap} m apart");
            assert!((a0 - b0).abs() < 0.5, "tick {t}: along {a0} vs {b0}");
            if t % STEP == 0 {
                assert!(gap < 0.01, "a sample is kept as it was");
            }
            assert!(b.mounted && b.speed == 150 && b.id == GHOST_ID);
        }
        // Garbage, or too big, is nothing.
        assert!(unpack("not base64!", 1, 1).is_none());
        assert!(unpack(&"A".repeat(MAX_GHOST + 4), 1, 1).is_none());
        let mut cut = text.clone();
        cut.truncate(text.len() / 2);
        assert!(unpack(&cut, 1, 1).is_none());
        // Ten minutes at full gallop still fits, or goes out without a ghost.
        let long = run(1, 600.);
        assert!(pack(&long).is_none_or(|t| t.len() <= MAX_GHOST));
    }

    #[test]
    fn events_for_another_day_setup_or_rules_are_ignored() {
        let day = today();
        let now = account_now();
        let sam = Keys::generate();
        let persona = Keys::generate();
        let att = decented_signet::attestation::unsigned_attestation(
            crate::account::APP_ID,
            &persona.public_key(),
            &sam.public_key(),
            now,
        )
        .sign_with_keys(&persona)
        .unwrap()
        .as_json();
        let known = [Known {
            runtime: sam.public_key(),
            persona: persona.public_key(),
            attestation: att.clone(),
        }];
        let g = run(900, 80.);
        let ev = result_event(&sam, day, &g, now).unwrap();
        let e = read(&ev, day, now, &known).expect("today's counts");
        assert_eq!((e.score, e.ticks), (900, g.ticks));
        assert!(e.ghost.is_some());
        // Yesterday's event, read today: its d tag and setup are yesterday's.
        let old = result_event(&sam, day - 1, &g, now - 86_400).unwrap();
        assert!(read(&old, day, now, &known).is_none());
        // Today's d tag with yesterday's setup (or another rules VERSION).
        let forge = |tags: Vec<Tag>| {
            EventBuilder::new(Kind::Custom(KIND), "")
                .tags(tags)
                .custom_created_at(Timestamp::from(now))
                .sign_with_keys(&sam)
                .unwrap()
        };
        let base = |setup: &str, rules: &str, ticks: u32| {
            vec![
                tag(&["d", &d_tag(day)]),
                tag(&["rules", rules]),
                tag(&["setup", setup]),
                tag(&["score", "900"]),
                tag(&["ticks", &ticks.to_string()]),
            ]
        };
        let current = peck_session::VERSION.to_string();
        let previous = (peck_session::VERSION - 1).to_string();
        let good = forge(base(&setup_tag(day), &current, g.ticks));
        assert!(
            read(&good, day, now, &known).is_some(),
            "a time alone counts"
        );
        if setup_tag(day - 1) != setup_tag(day) {
            assert!(
                read(
                    &forge(base(&setup_tag(day - 1), &current, g.ticks)),
                    day,
                    now,
                    &known
                )
                .is_none()
            );
        }
        assert!(
            read(
                &forge(base("GorgeRun/99", &current, g.ticks)),
                day,
                now,
                &known
            )
            .is_none()
        );
        assert!(
            read(
                &forge(base(&setup_tag(day), &previous, g.ticks)),
                day,
                now,
                &known
            )
            .is_none()
        );
        // Faster than anyone could ride it.
        assert!(
            read(
                &forge(base(&setup_tag(day), &current, 10)),
                day,
                now,
                &known
            )
            .is_none()
        );
        // A stranger's, or a key passing off Sam's attestation as its own.
        let kim = Keys::generate();
        let theirs = result_event(&kim, day, &g, now).unwrap();
        assert!(read(&theirs, day, now, &known).is_none());
        let stolen = [Known {
            runtime: kim.public_key(),
            ..known[0].clone()
        }];
        assert!(read(&theirs, day, now, &stolen).is_none());
        // Changed after signing.
        let mut tampered = ev.clone();
        tampered.content.clear();
        assert!(read(&tampered, day, now, &known).is_none());
        // A withdrawn day says nothing.
        let gone = withdrawn_event(&sam, &d_tag(day), now).unwrap();
        assert!(read(&gone, day, now, &known).is_none());
    }

    fn account_now() -> u64 {
        crate::account::unix_now()
    }

    #[test]
    fn friends_see_each_others_daily_and_strangers_and_opted_out_riders_are_not_listed() {
        let net = FakeNetwork::new();
        let (d1, d2, d3) = (dir("alex"), dir("sam"), dir("kim"));
        let mut alex = Account::with_fake_network(&d1, net.clone(), Some("Alex"));
        let mut sam = Account::with_fake_network(&d2, net.clone(), Some("Sam"));
        let mut kim = Account::with_fake_network(&d3, net.clone(), Some("Kim"));
        for a in [&mut alex, &mut sam, &mut kim] {
            sign_in(a);
        }
        alex.add_friend(&shown(&sam)).unwrap();
        sam.add_friend(&shown(&alex)).unwrap();
        // Kim rode with Alex once, but nobody added anybody.
        alex.record_played(&[shown(&kim)]);
        let day = today();
        let hub = net.hub(fake_signer::FAKE_RELAY);
        let ours = |hub: &FakeRelayHub| {
            hub.published()
                .into_iter()
                .filter(|e| e.kind == Kind::Custom(KIND) || e.kind == Kind::EventDeletion)
                .count()
        };
        // Off by default: a new best publishes nothing, and nothing is read.
        assert!(!alex.daily_board_view(day).on);
        alex.daily_publish(day, &run(700, 90.));
        alex.daily_look(day);
        alex.poll();
        assert_eq!(ours(&hub), 0, "opted out publishes nothing");
        // All three turn it on and ride.
        for a in [&mut alex, &mut sam, &mut kim] {
            a.set_daily_board(true);
        }
        alex.daily_publish(day, &run(700, 90.));
        sam.daily_publish(day, &run(950, 85.));
        kim.daily_publish(day, &run(2000, 70.));
        until("three results stored", || {
            alex.poll();
            sam.poll();
            kim.poll();
            ours(&hub) == 3
        });
        for a in [&mut alex, &mut sam] {
            a.daily_look(day);
        }
        let sam_name = sam.display_name().unwrap();
        let alex_name = alex.display_name().unwrap();
        until("each lists the other", || {
            alex.poll();
            sam.poll();
            alex.daily_board_view(day).rows.len() == 2 && sam.daily_board_view(day).rows.len() == 2
        });
        // Best first, you among them; Kim (not a friend) is not listed.
        let rows = alex.daily_board_view(day).rows;
        assert_eq!(rows[0].name, sam_name);
        assert_eq!(rows[0].score, 950);
        assert!(rows[0].ghost && !rows[0].you);
        assert!(rows[1].you && rows[1].score == 700);
        let rows = sam.daily_board_view(day).rows;
        assert!(rows[0].you && rows[0].score == 950);
        assert_eq!(rows[1].name, alex_name);
        // Ride against Sam: Sam's ghost, the same run.
        let (who, g) = alex.daily_ghost(day, 0).expect("Sam's ghost");
        assert_eq!(who, sam_name);
        assert_eq!((g.score, g.ticks), (950, run(950, 85.).ticks));
        assert!(
            alex.daily_ghost(day, 1).is_none(),
            "your own row has none to ride"
        );
        // A My Signet contact met in a room would count; Kim is neither.
        assert!(rows.iter().all(|r| r.score != 2000));
        // Alex turns it off: the time and ghost are taken back.
        alex.set_daily_board(false);
        until("taken back", || {
            alex.poll();
            alex.daily_board_view(day)
                .note
                .as_deref()
                .is_some_and(|n| n.contains("taken back"))
        });
        let alex_runtime = PublicKey::from_slice(&shown(&alex).pubkey).unwrap();
        let held = hub.query(&[Filter::new().kind(Kind::Custom(KIND)).author(alex_runtime)]);
        assert!(
            held.iter()
                .all(|e| e.content.is_empty() && first_tag(e, "score").is_none()),
            "the relay keeps no time or ghost of Alex's"
        );
        let before = ours(&hub);
        alex.daily_publish(day, &run(990, 80.));
        alex.daily_look(day);
        alex.poll();
        assert_eq!(ours(&hub), before, "off publishes nothing");
        assert!(alex.daily_board_view(day).rows.is_empty());
        // And Sam no longer sees Alex.
        sam.daily_look_again();
        sam.daily_look(day);
        until("Alex gone from Sam's board", || {
            sam.poll();
            sam.daily_board_view(day).rows.len() == 1
        });
        for d in [d1, d2, d3] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }

    /// The board on a real relay (rust-nostr's relay builder on 127.0.0.1),
    /// through the game's websocket client: publish a best → a friend's look
    /// finds it, ghost and all → a better run replaces it on the relay (one
    /// event per rider per day) → turning the board off leaves nothing.
    #[test]
    fn the_board_round_trips_on_a_real_relay() {
        use decented_signet::relay::{WsConnector, fetch_unless_refused};
        let (_relay, url) = crate::relay_test::local_relay::start(&[]);
        let net = Net {
            connector: Arc::new(WsConnector),
            relays: vec![url.clone()],
            timeout: Duration::from_secs(8),
        };
        let now = account_now();
        let day = today();
        let (alex_persona, alex_runtime) = (Keys::generate(), Keys::generate());
        let sam_runtime = Keys::generate();
        let att = decented_signet::attestation::unsigned_attestation(
            crate::account::APP_ID,
            &alex_persona.public_key(),
            &alex_runtime.public_key(),
            now,
        )
        .sign_with_keys(&alex_persona)
        .unwrap()
        .as_json();
        let alex_known = vec![Known {
            runtime: alex_runtime.public_key(),
            persona: alex_persona.public_key(),
            attestation: att,
        }];
        let (d1, d2) = (dir("real-alex"), dir("real-sam"));
        let mut alex = Board::open(&d1, Some(&alex_persona.public_key().to_hex()));
        let mut sam = Board::open(&d2, Some(&Keys::generate().public_key().to_hex()));
        alex.set_on(true, &alex_runtime, &net, now);
        sam.set_on(true, &sam_runtime, &net, now);
        // Alex's time and ghost go out; the relay says OK.
        alex.publish(day, &run(800, 88.), &alex_runtime, &net, now);
        until("the relay took Alex's time", || {
            alex.poll(now, Vec::new, &alex_runtime, &net);
            alex.publish.is_none() && alex.unsent.is_none()
        });
        // Sam's look finds it, checked against Alex's attestation.
        sam.look(day, &d2, &net);
        until("Sam's look found Alex", || {
            sam.poll(now, || alex_known.clone(), &sam_runtime, &net);
            sam.entries(day).len() == 1
        });
        let e = &sam.entries(day)[0];
        assert_eq!((e.persona, e.score), (alex_persona.public_key(), 800));
        assert!(e.ghost.is_some(), "the ghost came through the relay");
        // A better run replaces it: the relay keeps one event for the day.
        alex.publish(day, &run(950, 84.), &alex_runtime, &net, now);
        until("the relay took the better time", || {
            alex.poll(now, Vec::new, &alex_runtime, &net);
            alex.publish.is_none() && alex.unsent.is_none()
        });
        let held = |net: &Net| {
            let relay = net.connector.connect(&net.relays);
            let filter = Filter::new()
                .kind(Kind::Custom(KIND))
                .author(alex_runtime.public_key());
            Task::spawn(async move {
                fetch_unless_refused(relay.as_ref(), vec![filter], Duration::from_secs(8)).await
            })
            .wait(Duration::from_secs(20))
            .unwrap()
        };
        let report = held(&net);
        assert!(report.reached());
        assert_eq!(report.events.len(), 1, "replaced, not added to");
        assert_eq!(first_tag(&report.events[0], "score"), Some("950"));
        sam.look_again();
        sam.look(day, &d2, &net);
        until("Sam sees the better time", || {
            sam.poll(now, || alex_known.clone(), &sam_runtime, &net);
            sam.entries(day).first().is_some_and(|e| e.score == 950)
        });
        // Off: withdrawn and deleted; the relay keeps no time of Alex's.
        alex.set_on(false, &alex_runtime, &net, now);
        until("taken back", || {
            alex.poll(now, Vec::new, &alex_runtime, &net);
            alex.note
                .as_deref()
                .is_some_and(|n| n.contains("taken back"))
        });
        let report = held(&net);
        assert!(report.reached());
        assert!(
            report
                .events
                .iter()
                .all(|e| e.content.is_empty() && first_tag(e, "score").is_none()),
            "{:?}",
            report.events
        );
        sam.look_again();
        sam.look(day, &d2, &net);
        until("Alex gone from Sam's board", || {
            sam.poll(now, || alex_known.clone(), &sam_runtime, &net);
            sam.fetch.is_none() && sam.entries(day).is_empty()
        });
        for d in [d1, d2] {
            let _ = std::fs::remove_dir_all(&d);
        }
    }
}
