use crate::{
    authority::{Command, Delivery, Target},
    snapshot_wire, *,
};
use fray_net::{self as net, ClientEvent, HostEvent, PeerId};
pub use fray_net::{Identity, InviteId, LanRoom, generate_invite_secret};
use std::{
    collections::BTreeMap,
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};
mod held;
mod keep_net;
pub mod public_rooms;
mod reconnect;
mod relay_tests;
mod room_rules;
mod seats;
pub use held::{REMOVED, SEAT_HOLD, SeatChange, SeatEvent};
pub use keep_net::{NoRelay, Probe, Probed, Seen, pass_days, utc_day};
pub use reconnect::{HistoryRecovery, REDIAL_EVERY, Reconnecting};
pub use relay_tests::{
    KindResult, KindVerdict, TEST_FILE, TEST_FRESH, load_relay_tests, parse_relay_tests,
    relays_for, save_relay_tests, skip_refusing, skip_refusing_in,
};
pub use room_rules::{RoomRules, RulesRefused};
mod names;
pub use names::{RIDER_NAME_CHARS, clean_rider_name};
pub use seats::{MAX_SEATS_SHARED, SeatLink};
const HELLO: &[u8] = &[b'P', b'E', b'C', b'K', VERSION, b'J', b'O', b'I', b'N'];
const FINAL_FRAME: &[u8] = b"PECKFIN";
const GRID_STATUS: &[u8] = b"PECKGRD";
/// Host to guest, from 0.9.57: the runtime keys of the other signed-in riders
/// seated now ([`RoomRiders`]). Sent to every guest when it gets its seat (an
/// empty list too: it tells the guest this host understands [`ADDED_YOU`]) and
/// whenever the riders change. A 0.9.56 guest hands anything it doesn't know
/// to its standings, which want the version byte first: `P` is not it, so it
/// is ignored.
const ROOM_RIDERS: &[u8] = b"PECKRDR";
/// Host to guest, from 0.9.57: one piece of what a rider showed of itself
/// ([`PersonaPart`]), sent before the [`ROOM_RIDERS`] list that names it.
const PERSONA_PART: &[u8] = b"PECKPSN";
/// From 0.9.57, both ways. Guest to host: a signed "I have added you"
/// statement and the runtime key it is for ([`AddedYouTo`]). Host to guest:
/// the statement alone. A guest only ever sends it to a host that has sent it
/// [`ROOM_RIDERS`]: a 0.9.56 host turns away any message it doesn't know.
const ADDED_YOU: &[u8] = b"PECKADD";
/// Largest reliable message either end carries: the transport's default, which
/// a 0.9.56 build keeps (a longer one is dropped by the sender).
const RELIABLE_MAX: usize = net::MAX_RELIABLE_LEN;
/// Bytes of a persona in one [`PersonaPart`]: with the key and framing the
/// message stays under [`RELIABLE_MAX`].
const PART_BYTES: usize = 900;
/// Most pieces one persona may take, and so its largest encoded size.
const MAX_PARTS: u8 = 4;
/// Longest attestation passed on (Fray's own cap).
pub const MAX_SHARED_ATTESTATION: usize = 2048;
/// Inbox relays passed on per rider, and the longest address.
const MAX_SHARED_RELAYS: usize = 3;
const MAX_RELAY_URL: usize = 256;
/// Most riders a [`RoomRiders`] list names.
pub const MAX_ROOM_RIDERS: usize = 24;
/// Longest "I have added you" statement carried.
pub const MAX_ADDED_YOU: usize = 900;
/// Statements a seat may pass through the host while it is seated, and
/// statements waiting for either app to take them.
const ADDED_YOU_PER_SEAT: u16 = 64;
const ADDED_YOU_QUEUE: usize = 32;
const COMPACT_INPUT: u8 = 0xf0;
// One version byte, one received tick and four 24-byte commands. Rules 63
// adds an equipment choice within the existing slot byte.
const INPUT_BYTES: usize = 1 + 4 + 4 * 24;

/// The hello is [`HELLO`] then the rider's character index.
fn hello(character: u8) -> Vec<u8> {
    let mut bytes = HELLO.to_vec();
    bytes.push(character);
    bytes
}
fn hello_character(bytes: &[u8]) -> Option<u8> {
    match bytes.strip_prefix(HELLO)? {
        [character] if usize::from(*character) < RIDERS => Some(*character),
        _ => None,
    }
}

fn input_on_wire(bytes: Vec<u8>) -> Vec<u8> {
    let mut compressed = lz4_flex::block::compress(&bytes);
    if compressed.len() + 1 < bytes.len() {
        compressed.insert(0, COMPACT_INPUT);
        compressed
    } else {
        bytes
    }
}

fn input_from_wire(bytes: &[u8]) -> Option<Vec<u8>> {
    if let Some(compressed) = bytes.strip_prefix(&[COMPACT_INPUT]) {
        let mut output = [0; INPUT_BYTES];
        let len = lz4_flex::block::decompress_into(compressed, &mut output).ok()?;
        (len == INPUT_BYTES && output[0] == VERSION).then(|| output.to_vec())
    } else {
        (bytes.len() == INPUT_BYTES && bytes[0] == VERSION).then(|| bytes.to_vec())
    }
}

/// The room as every guest sees it before the grid. From v41 it names each
/// rider's character and carries the host's mode and bot fill.
#[derive(Clone, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct LobbyStatus {
    pub arena: ArenaId,
    pub riders: Vec<LobbyRider>,
    /// Human seats in the room.
    pub seats: u8,
    pub countdown: Option<u8>,
    pub mode: Mode,
    pub bots: u8,
    pub difficulty: u8,
    /// Matches this room has started, counting the one about to start.
    pub round: u16,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct LobbyRider {
    pub id: u64,
    /// The rider's character index, as chosen in the garage.
    pub character: u8,
}

/// What a peer showed of itself when it connected: the key its handshake
/// proved, the persona attestation it carried (event JSON, unverified: the
/// transport does not check it) and where it reads invites. The game checks
/// the attestation itself.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PeerPersona {
    pub pubkey: [u8; 32],
    pub attestation: Option<String>,
    pub inbox_relays: Vec<String>,
}
impl PeerPersona {
    fn new(
        pubkey: &net::PublicKey,
        attestation: Option<String>,
        inbox_relays: Vec<String>,
    ) -> Self {
        Self {
            pubkey: pubkey.to_bytes(),
            attestation,
            inbox_relays,
        }
    }
}

/// The other signed-in riders in the room, by runtime key (see [`ROOM_RIDERS`]).
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RoomRiders {
    pub keys: Vec<[u8; 32]>,
}
/// A piece of one rider's encoded `(attestation, inbox relays)`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct PersonaPart {
    key: [u8; 32],
    part: u8,
    parts: u8,
    bytes: Vec<u8>,
}
/// A guest's "I have added you" for the rider with runtime key `to`.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
struct AddedYouTo {
    to: [u8; 32],
    statement: String,
}

/// The messages that tell a guest about `persona`: its pieces, each under
/// [`RELIABLE_MAX`]. `None` for an unsigned or oversized persona.
fn persona_parts(persona: &PeerPersona) -> Option<Vec<Vec<u8>>> {
    let attestation = persona
        .attestation
        .as_ref()
        .filter(|a| !a.is_empty() && a.len() <= MAX_SHARED_ATTESTATION)?;
    let relays: Vec<&String> = persona
        .inbox_relays
        .iter()
        .filter(|r| r.len() <= MAX_RELAY_URL)
        .take(MAX_SHARED_RELAYS)
        .collect();
    let body = encode(&(attestation, relays));
    let chunks: Vec<&[u8]> = body.chunks(PART_BYTES).collect();
    let parts = u8::try_from(chunks.len())
        .ok()
        .filter(|&n| n <= MAX_PARTS)?;
    Some(
        chunks
            .into_iter()
            .enumerate()
            .map(|(i, chunk)| {
                let mut message = PERSONA_PART.to_vec();
                message.extend(encode(&PersonaPart {
                    key: persona.pubkey,
                    part: i as u8,
                    parts,
                    bytes: chunk.to_vec(),
                }));
                message
            })
            .collect(),
    )
}
fn room_riders_message(keys: &[[u8; 32]]) -> Vec<u8> {
    let mut message = ROOM_RIDERS.to_vec();
    message.extend(encode(&RoomRiders {
        keys: keys.to_vec(),
    }));
    message
}
fn added_you_message(statement: &str) -> Option<Vec<u8>> {
    let mut message = ADDED_YOU.to_vec();
    message.extend(encode(&statement));
    (statement.len() <= MAX_ADDED_YOU && message.len() <= RELIABLE_MAX).then_some(message)
}

/// What a guest has heard of the other riders: pieces being put together and
/// the riders complete, by runtime key.
#[derive(Default)]
struct RiderBook {
    pieces: BTreeMap<[u8; 32], Vec<Option<Vec<u8>>>>,
    known: BTreeMap<[u8; 32], PeerPersona>,
    roster: Vec<[u8; 32]>,
}
impl RiderBook {
    /// Most riders remembered or being assembled at once.
    const MAX_KEYS: usize = 2 * MAX_ROOM_RIDERS;
    fn part(&mut self, bytes: &[u8]) {
        let Some(part) = decode::<PersonaPart>(bytes, RELIABLE_MAX as u64) else {
            return;
        };
        if part.parts == 0
            || part.parts > MAX_PARTS
            || part.part >= part.parts
            || part.bytes.len() > PART_BYTES
        {
            return;
        }
        if !self.pieces.contains_key(&part.key) && self.pieces.len() >= Self::MAX_KEYS {
            return;
        }
        let slots = self
            .pieces
            .entry(part.key)
            .or_insert_with(|| vec![None; usize::from(part.parts)]);
        if slots.len() != usize::from(part.parts) {
            // A new set of pieces for this rider: start again.
            *slots = vec![None; usize::from(part.parts)];
        }
        slots[usize::from(part.part)] = Some(part.bytes);
        if slots.iter().all(Option::is_some) {
            let body: Vec<u8> = self
                .pieces
                .remove(&part.key)
                .into_iter()
                .flatten()
                .flatten()
                .flatten()
                .collect();
            let limit = PART_BYTES as u64 * u64::from(MAX_PARTS);
            if let Some((attestation, relays)) = decode::<(String, Vec<String>)>(&body, limit)
                && attestation.len() <= MAX_SHARED_ATTESTATION
                && relays.len() <= MAX_SHARED_RELAYS
            {
                if !self.known.contains_key(&part.key) && self.known.len() >= Self::MAX_KEYS {
                    // Forget riders who have left to make room.
                    let roster = &self.roster;
                    self.known.retain(|k, _| roster.contains(k));
                }
                if self.known.len() < Self::MAX_KEYS || self.known.contains_key(&part.key) {
                    self.known.insert(
                        part.key,
                        PeerPersona {
                            pubkey: part.key,
                            attestation: Some(attestation),
                            inbox_relays: relays,
                        },
                    );
                }
            }
        }
    }
    fn roster(&mut self, bytes: &[u8]) -> bool {
        let Some(list) = decode::<RoomRiders>(bytes, RELIABLE_MAX as u64) else {
            return false;
        };
        if list.keys.len() > MAX_ROOM_RIDERS {
            return false;
        }
        self.roster = list.keys;
        true
    }
    fn riders(&self) -> Vec<PeerPersona> {
        self.roster
            .iter()
            .filter_map(|k| self.known.get(k).cloned())
            .collect()
    }
}

#[derive(Default)]
struct GridLobby {
    ticks_left: Option<u32>,
}
/// Public Nostr relays an internet room's code is announced on. Each took
/// every kind the game sends (rooms, board, joins, sign-in, deletion, a
/// 32 KB ghost) in three live probes on 2026-12-09. relay.primal.net is also
/// in every list since 0.9.55, so older players still meet newer ones there.
/// Only the encrypted offer and answer pass through them, never the game.
pub const DEFAULT_RELAYS: [&str; 3] = [
    "wss://relay.primal.net",
    "wss://relay.nostrcheck.me",
    "wss://relay.ditto.pub",
];
/// The relay file in the data folder: one `wss://` address per line, `#`
/// starts a comment. It replaces the defaults.
pub const RELAY_FILE: &str = "relays.txt";

/// The relay list in `text` (a relays.txt or a comma-separated list): every
/// `wss://` or `ws://` address, in order, without repeats.
pub fn parse_relays(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    for line in text.lines() {
        let line = line.split('#').next().unwrap_or("");
        for item in line.split(',') {
            let url = item.trim().trim_end_matches('/');
            if (url.starts_with("wss://") || url.starts_with("ws://"))
                && !url.ends_with("://")
                && !is_private_relay(url)
                && !out.iter().any(|u| u == url)
            {
                out.push(url.to_owned());
            }
        }
    }
    out
}
/// The owner's private signer relay takes only the signer's own kinds: it
/// must never be in a game's relay list, even a hand-edited one.
fn is_private_relay(url: &str) -> bool {
    let rest = url.split_once("://").map_or(url, |(_, r)| r);
    let authority = rest.split('/').next().unwrap_or(rest);
    let host = authority
        .rsplit_once(':')
        .map_or(authority, |(h, _)| h)
        .to_ascii_lowercase();
    host == "relay.decented.org" || host.ends_with(".relay.decented.org")
}
/// The relays to use: `PECK_RELAYS` (comma-separated), else `relays.txt` in
/// the data folder, else [`DEFAULT_RELAYS`].
pub fn relays(path: &Path) -> Vec<String> {
    if let Ok(list) = std::env::var("PECK_RELAYS") {
        let list = parse_relays(&list);
        if !list.is_empty() {
            return list;
        }
    }
    if let Ok(text) = std::fs::read_to_string(path.join(RELAY_FILE)) {
        let list = parse_relays(&text);
        if !list.is_empty() {
            return list;
        }
    }
    DEFAULT_RELAYS.iter().map(|s| (*s).to_owned()).collect()
}
/// A typed room code, cleaned to Fray's six letters, if it is one.
pub fn room_code(text: &str) -> Option<String> {
    net::room::normalize_code(text)
}
/// A room code as shown: two groups of three (`KMT RWX`).
pub fn show_code(code: &str) -> String {
    net::room::display_code(code)
}
/// [`config`] for an internet room: the code goes out on the relays (and the
/// LAN beacon too, if `beacon`), and STUN finds this machine's public address.
pub fn online_config(path: &Path, seats: u8, beacon: bool) -> net::NetConfig {
    let mut cfg = net::NetConfig::new(path, app_tag());
    cfg.relays = relays(path);
    cfg.relay_fallback = false;
    cfg.max_room_players = seats;
    cfg.lossy_send_queue_bytes = 2112;
    cfg.host_has_player = false;
    cfg.lan_beacon = beacon;
    cfg.inbox_relays = inbox_relays();
    cfg
}
/// Where a signed-in player reads game invites (at most three `wss://`
/// relays), sent in every hello and welcome from now on. Empty when signed out.
static INBOX_RELAYS: std::sync::Mutex<Vec<String>> = std::sync::Mutex::new(Vec::new());
pub fn set_inbox_relays(relays: Vec<String>) {
    *INBOX_RELAYS.lock().unwrap_or_else(|e| e.into_inner()) = relays;
}
fn inbox_relays() -> Vec<String> {
    INBOX_RELAYS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .clone()
}
fn app_tag() -> String {
    format!("pecking-order/{VERSION}")
}
pub fn config(path: &Path, seats: u8, beacon: bool) -> net::NetConfig {
    let mut cfg = net::NetConfig::new(path, app_tag()).lan_only();
    cfg.max_room_players = seats;
    cfg.lossy_send_queue_bytes = 2112;
    cfg.host_has_player = false;
    cfg.lan_beacon = beacon;
    cfg.inbox_relays = inbox_relays();
    cfg
}
/// Per-peer snapshot cadence. The echoed snapshot tick measures the full path,
/// including a bottleneck beyond the transport's local send queue.
struct SnapshotPace {
    interval: u32,
    min_age: u32,
    age_sum: u32,
    samples: u32,
    healthy_windows: u32,
    overflows: u64,
    initial_sent: Option<u32>,
}
pub(crate) const MAX_SNAPSHOT_INTERVAL: u32 = 12;

impl Default for SnapshotPace {
    fn default() -> Self {
        Self {
            interval: 1,
            min_age: u32::MAX,
            age_sum: 0,
            samples: 0,
            healthy_windows: 0,
            overflows: 0,
            initial_sent: None,
        }
    }
}
impl SnapshotPace {
    fn should_send(&mut self, tick: u32, echoed: Option<u32>, overflows: u64) -> bool {
        let Some(ack) = echoed else {
            // Send the first frame immediately. Allow time for it to reach the
            // client before filling a limited link with more complete frames.
            let due = self.initial_sent.is_none_or(|sent| tick - sent >= 3);
            if due {
                self.initial_sent = Some(tick);
            }
            return due;
        };
        if overflows > self.overflows {
            self.interval = self.interval.max(2);
            self.healthy_windows = 0;
        }
        self.overflows = overflows;
        let age = tick.saturating_sub(ack);
        if self.min_age == u32::MAX && age >= HZ / 5 {
            // Give a slow-starting peer room while the echo baseline settles.
            // Healthy feedback can bring the rate back up from 15 Hz.
            self.interval = 4;
        }
        self.min_age = self.min_age.min(age);
        self.age_sum += age.min(180);
        self.samples += 1;
        if self.samples >= HZ / 2 {
            let mean = self.age_sum / self.samples;
            // At a slower cadence an echoed snapshot can be up to one interval older.
            let baseline = self.min_age.saturating_add(self.interval / 2);
            if mean > baseline.saturating_add(5) && mean > 9 {
                self.interval = (self.interval
                    + if mean > baseline.saturating_add(9) {
                        2
                    } else {
                        1
                    })
                .min(MAX_SNAPSHOT_INTERVAL);
                self.healthy_windows = 0;
            } else if mean <= baseline.saturating_add(3) {
                self.healthy_windows += 1;
                if self.healthy_windows >= 20 {
                    self.interval = self.interval.saturating_sub(1).max(1);
                    self.healthy_windows = 0;
                }
            } else {
                self.healthy_windows = 0;
            }
            self.samples = 0;
            self.age_sum = 0;
        }
        tick.is_multiple_of(self.interval)
    }
}
#[derive(Default)]
struct PeerSnapshots {
    pace: SnapshotPace,
    encoder: snapshot_wire::Encoder,
    on_foot: bool,
    last_velocity: Option<Vec3>,
    last_impact: Option<u32>,
}

impl PeerSnapshots {
    fn due(
        &mut self,
        tick: u32,
        echoed: Option<u32>,
        overflows: u64,
        rider: Option<&Rider>,
    ) -> bool {
        // Both the throw and the catch of a moving bird change velocity on
        // the host. Send either edge now. Keep sampling congestion feedback
        // and leave the regular retry cadence intact.
        let on_foot = rider.is_some_and(|r| r.kit.foot_ticks > 0);
        let changed = on_foot != self.on_foot;
        self.on_foot = on_foot;
        // A rival can come around blind cover between snapshots. The local
        // client cannot forecast that bump from the riders it could see.
        // Send the affected rider's new trajectory without disclosing anyone
        // behind the wall. Limit repeated contacts to one extra frame per
        // 200 ms, and ignore jumps, landings and ordinary steering.
        let horizontal = rider.filter(|r| r.hp > 0).map(|r| r.vel.with_y(0.));
        let impact = self
            .last_velocity
            .zip(horizontal)
            .is_some_and(|(before, after)| before.distance_squared(after) >= 25.)
            && self
                .last_impact
                .is_none_or(|last| tick.saturating_sub(last) >= HZ / 5);
        self.last_velocity = horizontal;
        if impact {
            self.last_impact = Some(tick);
        }
        self.pace.should_send(tick, echoed, overflows) || changed || impact
    }
}
pub struct Host {
    pub runner: Runner,
    pub handle: net::HostHandle,
    pending: BTreeMap<PeerId, Instant>,
    /// What each connected peer showed of itself, until it has a seat.
    joining: BTreeMap<PeerId, PeerPersona>,
    /// What each seated rider showed of itself when it connected.
    personas: BTreeMap<u64, PeerPersona>,
    players: BTreeMap<u64, PeerId>,
    snapshots: BTreeMap<u64, PeerSnapshots>,
    next_id: u64,
    stop_after_finish: bool,
    grid: Option<GridLobby>,
    seats: u8,
    rules: Rules,
    /// Each player's chosen character, from their hello.
    characters: BTreeMap<u64, u8>,
    round: u16,
    pub notices: Vec<String>,
    /// An internet room: its code is announced on the relays.
    online: bool,
    /// The room code, once the host is listening.
    code: Option<String>,
    /// This room's runtime public key: what a Keep pass names.
    host_key: [u8; 32],
    /// Who decides on a joiner that proved a Keep pass. With none, such
    /// joiners are turned away.
    gate: Option<InviteGate>,
    /// The pass that let each connected peer in.
    admitted: BTreeMap<PeerId, net::InviteId>,
    /// Each seat's view of the other signed-in riders: the keys whose details
    /// it has been sent, and the last list sent to it.
    shared: BTreeMap<u64, SharedRiders>,
    /// Statements each seat has passed through this host.
    added_sent: BTreeMap<u64, u16>,
    names: names::HostNames,
    /// "I have added you" statements for this room's own player (the host's
    /// key), unchecked: the game checks them.
    pub added_you: Vec<String>,
    /// What goes in the seats message ([`seats::ROOM_SEATS`]).
    seat_share: seats::SeatShare,
    /// Seats held for dropped riders, seats taken back, and riders removed
    /// ([`held`]).
    holds: held::Holds,
    /// Seat news since the app last took it ([`Host::take_seat_events`]).
    seat_events: Vec<SeatEvent>,
}
/// What one seat has been told of the other riders.
#[derive(Default)]
struct SharedRiders {
    /// Each key sent, with the attestation sent for it.
    sent: BTreeMap<[u8; 32], String>,
    last: Option<Vec<[u8; 32]>>,
}
/// Decides on a joiner who proved the Keep pass with this id: `true` lets
/// them in. It sees what the joiner showed of itself (the attestation is
/// unchecked: the gate checks it). Runs on the room's own thread.
pub type InviteGate = Box<dyn FnMut(net::InviteId, &PeerPersona) -> bool + Send>;
impl Host {
    pub fn open(path: &Path, rules: Rules, beacon: bool, seed: u64) -> Result<Self> {
        let runner = Runner::new(path, rules, seed)?;
        let identity = net::Identity::load_or_create(path)?;
        Ok(Self::open_with_runner(
            path, rules, beacon, false, false, runner, &identity,
        ))
    }
    /// A room hosted from the game window, on the LAN, and with `online` on
    /// the internet too, by its room code.
    pub fn open_desktop(path: &Path, rules: Rules, seed: u64, online: bool) -> Result<Self> {
        Self::open_desktop_as(path, rules, seed, online, None)
    }
    /// [`Host::open_desktop`] as `identity` (a signed-in player's key, with
    /// its persona attestation), else this install's own key.
    pub fn open_desktop_as(
        path: &Path,
        rules: Rules,
        seed: u64,
        online: bool,
        identity: Option<net::Identity>,
    ) -> Result<Self> {
        Self::open_desktop_keep(path, rules, seed, online, identity, false)
    }
    /// [`Host::open_desktop_as`] for a Keep: with `passes`, a LAN room holds
    /// passes too (for joiners on the same network: see [`NoRelay`]). An
    /// internet room always can.
    pub fn open_desktop_keep(
        path: &Path,
        rules: Rules,
        seed: u64,
        online: bool,
        identity: Option<net::Identity>,
        passes: bool,
    ) -> Result<Self> {
        let runner = Runner::new_optional(path, rules, seed)?;
        let identity = identity.unwrap_or_else(|| {
            net::Identity::load_or_create(path).unwrap_or_else(|_| net::Identity::ephemeral())
        });
        Ok(
            Self::open_with_runner(path, rules, true, online, passes, runner, &identity)
                .single_match()
                .with_grid_lobby(),
        )
    }
    fn open_with_runner(
        path: &Path,
        rules: Rules,
        beacon: bool,
        online: bool,
        lan_passes: bool,
        runner: Runner,
        identity: &net::Identity,
    ) -> Self {
        // Bots fill seats too: only the rest are open to people. The
        // transport needs room for at least two.
        let humans = rules.seats.saturating_sub(rules.bots).max(2);
        let cfg = if online {
            online_config(path, humans, beacon)
        } else {
            config(path, humans, beacon)
        };
        let info = net::RoomInfo {
            name: rules.map.title().into(),
            max_players: humans,
        };
        let handle = if !online && lan_passes {
            net::host_with_relay(&cfg, identity, info, Some(Box::new(NoRelay)))
        } else {
            net::host(&cfg, identity, info)
        };
        let mut host = Self::with_handle(rules, runner, handle, online);
        host.host_key = identity.pubkey().to_bytes();
        host
    }
    fn with_handle(rules: Rules, runner: Runner, handle: net::HostHandle, online: bool) -> Self {
        let humans = rules.seats.saturating_sub(rules.bots).max(2);
        Self {
            runner,
            handle,
            pending: BTreeMap::new(),
            joining: BTreeMap::new(),
            personas: BTreeMap::new(),
            players: BTreeMap::new(),
            snapshots: BTreeMap::new(),
            next_id: 1,
            stop_after_finish: false,
            grid: None,
            seats: humans,
            rules,
            characters: BTreeMap::new(),
            round: 1,
            notices: vec![],
            online,
            code: None,
            host_key: [0; 32],
            gate: None,
            admitted: BTreeMap::new(),
            shared: BTreeMap::new(),
            added_sent: BTreeMap::new(),
            added_you: Vec::new(),
            names: Default::default(),
            seat_share: seats::SeatShare::default(),
            holds: held::Holds::default(),
            seat_events: Vec::new(),
        }
    }
    /// This room's runtime public key, as a Keep pass names it. It is this
    /// install's own key, kept in the data folder, so a pass outlives a restart.
    pub fn host_key(&self) -> [u8; 32] {
        self.host_key
    }
    /// Let `gate` decide on everyone who comes in with a Keep pass.
    pub fn set_invite_gate(&mut self, gate: InviteGate) {
        self.gate = Some(gate);
    }
    /// Listen for joiners holding this Keep pass secret: found on the relays
    /// in an internet room, and on this network in any room that holds
    /// passes.
    pub fn hold_invite(&self, secret: [u8; 32]) -> std::result::Result<net::InviteId, String> {
        self.handle.add_invite(secret)
    }
    /// Stop listening for a pass. With `kick`, the riders it let in leave too
    /// (a revoked pass); without, they stay (an expired one).
    pub fn drop_invite(&mut self, id: net::InviteId, kick: bool) {
        self.handle.remove_invite(id);
        if kick {
            let peers: Vec<PeerId> = self
                .admitted
                .iter()
                .filter(|(_, i)| **i == id)
                .map(|(p, _)| *p)
                .collect();
            for peer in peers {
                self.handle
                    .disconnect_with_reason(peer, "The host cancelled your pass.");
            }
        }
    }
    /// The pass that let rider `id` in, if one did.
    pub fn admitted_by(&self, id: u64) -> Option<net::InviteId> {
        self.admitted.get(self.players.get(&id)?).copied()
    }
    /// An internet room's code, once it is live.
    pub fn room_code(&self) -> Option<&str> {
        self.code.as_deref().filter(|_| self.online)
    }
    /// For an internet room: relays reached, of those tried.
    pub fn relays_connected(&self) -> Option<(usize, usize)> {
        self.online.then(|| self.handle.relays_connected())
    }
    /// Desktop rooms host one match. Dedicated rooms keep their existing lifecycle.
    pub fn single_match(mut self) -> Self {
        self.stop_after_finish = true;
        self
    }
    pub fn with_grid_lobby(mut self) -> Self {
        self.grid = Some(GridLobby::default());
        self
    }
    /// Riders needed on the grid: two people, or one beside at least one bot.
    pub fn can_start(&self) -> bool {
        self.players.len() + usize::from(self.rules.bots) >= 2 && !self.players.is_empty()
    }
    pub fn start_grid(&mut self) {
        if self.grid.as_ref().is_some_and(|g| g.ticks_left.is_none()) && self.can_start() {
            let grid = self.grid.as_mut().expect("checked above");
            grid.ticks_left = Some(3 * HZ);
            self.publish_grid();
        }
    }
    fn publish_grid(&self) {
        if let Some(grid) = &self.grid {
            let status = LobbyStatus {
                arena: self.runner.game.arena(),
                riders: self
                    .players
                    .keys()
                    .map(|&id| LobbyRider {
                        id,
                        character: self.characters.get(&id).copied().unwrap_or(0),
                    })
                    .collect(),
                seats: self.shown_seats(),
                countdown: grid.ticks_left.map(|ticks| ticks.div_ceil(HZ) as u8),
                mode: self.rules.mode,
                bots: self.rules.bots,
                difficulty: self.rules.difficulty,
                round: self.round,
            };
            let mut message = GRID_STATUS.to_vec();
            message.extend(encode(&status));
            // The twists too, for a 0.9.59+ guest; older ones ignore it.
            let rules = room_rules::room_rules_message(&self.rules.into());
            for &peer in self.players.values() {
                self.handle.send_reliable(peer, rules.clone().into());
                self.handle.send_reliable(peer, message.clone().into());
            }
        }
    }
    fn finished(&self) -> bool {
        self.stop_after_finish && self.runner.game.outcome().is_some()
    }
    /// After a finished match, bring every connected rider back to this
    /// room's lobby for another match with the same rules. A new recording
    /// starts. Returns `false` while the match is still running.
    pub fn rematch(&mut self, path: &Path, seed: u64) -> Result<bool> {
        if !self.finished() {
            return Ok(false);
        }
        self.runner.flush()?;
        self.runner = Runner::new_optional(path, self.rules, seed)?;
        self.snapshots.clear();
        // A new match numbers every seat's inputs from the start.
        self.holds.resumed.clear();
        self.release_held(true);
        self.grid = Some(GridLobby::default());
        self.round = self.round.saturating_add(1);
        self.handle.set_open(true);
        self.publish_grid();
        Ok(true)
    }
    /// Players connected to the room.
    pub fn riders(&self) -> usize {
        self.players.len()
    }
    pub fn invitation(&self) -> Option<(String, String)> {
        let bound = self.handle.local_addr()?;
        let port = bound.port();
        let token = self.handle.lan_token();
        let ip = if bound.ip().is_unspecified() {
            net::nat::candidates::local_outbound_v4().map(std::net::IpAddr::V4)
        } else {
            Some(bound.ip()).filter(|ip| !ip.is_loopback())
        };
        Some(match ip {
            Some(ip) => {
                let addr = SocketAddr::new(ip, port);
                (addr.to_string(), format!("{addr} {token}"))
            }
            None => (format!("Port {port} · add your LAN address"), token),
        })
    }
    pub fn poll(&mut self) -> Result<()> {
        let finished = self.finished();
        while let Some(event) = self.handle.poll() {
            match event {
                HostEvent::Ready { code } => {
                    self.notices.push(if self.online {
                        format!("Internet room open: code {}", show_code(&code))
                    } else {
                        "LAN room open".into()
                    });
                    self.code = Some(code);
                }
                HostEvent::Failed { reason } => return Err(format!("Host closed: {reason}").into()),
                HostEvent::PeerJoined { peer, .. } if finished => {
                    self.handle
                        .disconnect_with_reason(peer, "This match has finished.");
                }
                // Riders stay on the results while the host decides on a rematch.
                HostEvent::Reliable { .. } if finished => {}
                HostEvent::PeerJoined {
                    peer,
                    pubkey,
                    attestation,
                    inbox_relays,
                    admitted_by,
                    ..
                } => {
                    let persona = PeerPersona::new(&pubkey, attestation, inbox_relays);
                    if self.blocked(&persona.pubkey) {
                        // Removed and blocked: turned away before any pass is used.
                        self.handle.disconnect_with_reason(peer, REMOVED);
                        continue;
                    }
                    if let net::Admission::Invite(id) = admitted_by {
                        // A pass is checked (and its use written down) before
                        // the joiner gets a seat. The reason stays here: the
                        // joiner only sees the host leave.
                        let ok = self.gate.as_mut().is_some_and(|gate| gate(id, &persona));
                        if !ok {
                            self.handle.disconnect(peer);
                            continue;
                        }
                        self.admitted.insert(peer, id);
                    }
                    self.pending.insert(peer, Instant::now());
                    self.joining.insert(peer, persona);
                }
                HostEvent::PeerLeft { peer, reason } => {
                    self.admitted.remove(&peer);
                    self.pending.remove(&peer);
                    self.joining.remove(&peer);
                    let removed = self.holds.removed.remove(&peer);
                    if let Some(id) = self.id(peer) {
                        self.players.remove(&id);
                        self.shared.remove(&id);
                        self.snapshots.remove(&id);
                        // A link lost mid-match keeps the seat a while.
                        if !removed
                            && !finished
                            && self.grid.is_none()
                            && held::holds(&reason)
                            && self.hold(id, format!("{reason:?}"))
                        {
                            self.share_riders();
                            continue;
                        }
                        if !removed {
                            self.seat_event(id, SeatChange::Left);
                        }
                        self.personas.remove(&id);
                        self.name_left(id);
                        self.added_sent.remove(&id);
                        self.holds.resumed.remove(&id);
                        self.share_riders();
                        self.characters.remove(&id);
                        if let Some(grid) = &mut self.grid {
                            if self.players.is_empty()
                                || self.players.len() + usize::from(self.rules.bots) < 2
                            {
                                grid.ticks_left = None;
                            }
                            self.publish_grid();
                        } else if !finished {
                            self.runner
                                .events
                                .push(Action::Leave(id, format!("{reason:?}")));
                        }
                    }
                }
                HostEvent::Reliable { peer, bytes } => {
                    if let Some(character) = hello_character(&bytes)
                        && self.pending.remove(&peer).is_some()
                    {
                        let persona = self.joining.remove(&peer);
                        // The same runtime key as a held seat (or one still
                        // seated on a dead link): the seat it had.
                        let back = persona
                            .as_ref()
                            .and_then(|p| self.take_back(p.pubkey, peer));
                        if back.is_none() && self.match_full() {
                            // The bot fill grew since the room opened.
                            self.handle
                                .disconnect_with_reason(peer, "Room full: no seat is free.");
                            continue;
                        }
                        let id = back.unwrap_or_else(|| {
                            let id = self.next_id;
                            self.next_id += 1;
                            id
                        });
                        self.players.insert(id, peer);
                        self.characters.insert(id, character);
                        if let Some(persona) = persona {
                            self.personas.insert(id, persona);
                        }
                        self.handle
                            .send_reliable(peer, encode(&(VERSION, id)).into());
                        self.share_riders();
                        self.names_renew(id);
                        self.share_names();
                        if self.grid.is_some() {
                            self.publish_grid();
                        } else if back.is_some() {
                            self.catch_up(peer);
                        } else {
                            self.runner.events.push(Action::Join(id));
                        }
                        self.seat_event(
                            id,
                            if back.is_some() {
                                SeatChange::Back
                            } else {
                                SeatChange::Joined
                            },
                        );
                    } else if let Some(body) = bytes.strip_prefix(names::ROOM_NAMES)
                        && let Some(from) = self.id(peer)
                    {
                        self.take_name(from, body);
                    } else if let Some(rest) = bytes.strip_prefix(ADDED_YOU)
                        && let Some(from) = self.id(peer)
                    {
                        self.pass_added_you(from, rest);
                    } else {
                        self.handle
                            .disconnect_with_reason(peer, "Incompatible Pecking Order build");
                    }
                }
                HostEvent::Lossy { peer, bytes } => {
                    if !finished
                        && self.grid.is_none()
                        && let Some(id) = self.id(peer)
                        && bytes.len() <= 1024
                        && self.runner.events.len() < 4096
                        && let Some(bytes) = input_from_wire(&bytes)
                    {
                        // A seat taken back: its new link numbers inputs afresh.
                        let bytes = match self.holds.resumed.get(&id) {
                            Some(resumed) => match resumed.inputs(&bytes) {
                                Some(bytes) => bytes,
                                None => continue,
                            },
                            None => bytes,
                        };
                        self.runner.events.push(Action::Input(id, bytes));
                    }
                }
            }
        }
        self.release_held(finished);
        self.joining.retain(|p, _| self.pending.contains_key(p));
        self.share_seats();
        self.pending.retain(|&p, t| {
            if t.elapsed() > Duration::from_secs(5) {
                self.handle
                    .disconnect_with_reason(p, reconnect::JOIN_TIMED_OUT);
                false
            } else {
                true
            }
        });
        Ok(())
    }
    /// Tell each seated guest about the other signed-in riders: the details
    /// of any it hasn't had yet, then the list, when it changed. Never a
    /// guest's own key back to it; the host's own persona each guest already
    /// has from the welcome.
    fn share_riders(&mut self) {
        let seats: Vec<(u64, PeerId)> = self.players.iter().map(|(&id, &p)| (id, p)).collect();
        for (id, peer) in seats {
            let own = self.personas.get(&id).map(|p| p.pubkey);
            let mut keys = Vec::new();
            let shared = self.shared.entry(id).or_default();
            for (&other, persona) in &self.personas {
                if other == id
                    || Some(persona.pubkey) == own
                    || keys.contains(&persona.pubkey)
                    || keys.len() >= MAX_ROOM_RIDERS
                {
                    continue;
                }
                let Some(parts) = persona_parts(persona) else {
                    continue;
                };
                let attestation = persona.attestation.clone().unwrap_or_default();
                if shared.sent.get(&persona.pubkey) != Some(&attestation) {
                    shared.sent.insert(persona.pubkey, attestation);
                    for part in parts {
                        self.handle.send_reliable(peer, part.into());
                    }
                }
                keys.push(persona.pubkey);
            }
            if shared.last.as_ref() != Some(&keys) {
                self.handle
                    .send_reliable(peer, room_riders_message(&keys).into());
                shared.last = Some(keys);
            }
        }
    }
    /// A seated guest's "I have added you": to this room's own player, or on
    /// to the seated rider it names. Anything else is dropped.
    fn pass_added_you(&mut self, from: u64, bytes: &[u8]) {
        let Some(added) = decode::<AddedYouTo>(bytes, RELIABLE_MAX as u64) else {
            return;
        };
        let count = self.added_sent.entry(from).or_default();
        if added.statement.len() > MAX_ADDED_YOU || *count >= ADDED_YOU_PER_SEAT {
            return;
        }
        *count += 1;
        if added.to == self.host_key {
            if self.added_you.len() < ADDED_YOU_QUEUE {
                self.added_you.push(added.statement);
            }
        } else {
            self.send_added_you(added.to, &added.statement);
        }
    }
    /// Pass an "I have added you" statement to the seated rider whose key is
    /// `to` (this room's own player sends them this way too). `false` when no
    /// such rider is seated or the statement is too long.
    pub fn send_added_you(&mut self, to: [u8; 32], statement: &str) -> bool {
        let Some(message) = added_you_message(statement) else {
            return false;
        };
        let mut sent = false;
        for (id, persona) in &self.personas {
            if persona.pubkey == to
                && let Some(&peer) = self.players.get(id)
            {
                self.handle.send_reliable(peer, message.clone().into());
                sent = true;
            }
        }
        sent
    }
    /// What each seated rider showed of itself when it connected, by rider id.
    pub fn personas(&self) -> &BTreeMap<u64, PeerPersona> {
        &self.personas
    }
    pub fn player_count(&self) -> usize {
        self.players.len()
    }
    /// A snapshot as rider `id`'s link reads it (see [`held::Resumed`]).
    fn for_seat(&self, id: u64, bytes: Vec<u8>) -> Vec<u8> {
        match self.holds.resumed.get(&id) {
            Some(resumed) => resumed.snapshot(bytes),
            None => bytes,
        }
    }
    fn id(&self, peer: PeerId) -> Option<u64> {
        self.players
            .iter()
            .find(|(_, p)| **p == peer)
            .map(|(&id, _)| id)
    }
    pub fn step(&mut self) -> Result<()> {
        let idle = self.players.is_empty()
            && self.holds.seats.is_empty()
            && self.runner.game.bot_count() == 0;
        if self.finished() || (idle && self.runner.events.is_empty()) {
            return Ok(());
        }
        if let Some(grid) = &mut self.grid {
            let Some(ticks) = &mut grid.ticks_left else {
                return Ok(());
            };
            *ticks -= 1;
            if *ticks > 0 {
                if ticks.is_multiple_of(HZ) {
                    self.publish_grid();
                }
                return Ok(());
            }
            self.grid = None;
            self.runner
                .events
                .extend(self.players.keys().copied().map(Action::Join));
        }
        self.feed_held();
        let tick = self.runner.game.tick_no + 1;
        let commands = self.runner.step_with_snapshots(|game, id| {
            let Some(&peer) = self.players.get(&id) else {
                return false;
            };
            if self.stop_after_finish && game.outcome().is_some() {
                return true;
            }
            let overflows = self
                .handle
                .link_stats(peer)
                .map_or(0, |stats| stats.lossy_send_overflows);
            let echoed = game.last_received_snapshot(id);
            let echoed = match self.holds.resumed.get(&id) {
                Some(resumed) => resumed.echoed(echoed),
                None => echoed,
            };
            self.snapshots.entry(id).or_default().due(
                tick,
                echoed,
                overflows,
                game.rider(id).as_ref(),
            )
        })?;
        let finished = self.finished();
        if idle || finished {
            self.runner.flush()?;
        }
        if finished {
            self.handle.set_open(false);
            for peer in std::mem::take(&mut self.pending).into_keys() {
                self.handle
                    .disconnect_with_reason(peer, "This match has finished.");
            }
            // Deliver the podium frame before the reliable standings let the UI finish.
            for command in &commands {
                if let Command::Send {
                    target: Target::Player(id),
                    delivery: Delivery::Lossy,
                    bytes,
                } = command
                    && let Some(&peer) = self.players.get(&id.0)
                {
                    let bytes = self.for_seat(id.0, bytes.clone());
                    let mut frame = Vec::with_capacity(FINAL_FRAME.len() + bytes.len());
                    frame.extend_from_slice(FINAL_FRAME);
                    frame.extend_from_slice(&bytes);
                    self.handle.send_reliable(peer, frame.into());
                }
            }
        }
        for c in commands {
            match c {
                Command::Send {
                    target: Target::Player(id),
                    delivery,
                    bytes,
                } => {
                    if let Some(&p) = self.players.get(&id.0) {
                        match delivery {
                            Delivery::Reliable => self.handle.send_reliable(p, bytes.into()),
                            Delivery::Lossy if !finished => {
                                let echoed = self.runner.game.last_received_snapshot(id.0);
                                let (echoed, bytes) = match self.holds.resumed.get(&id.0) {
                                    Some(&resumed) => {
                                        (resumed.echoed(echoed), resumed.snapshot(bytes))
                                    }
                                    None => (echoed, bytes),
                                };
                                let packet = self
                                    .snapshots
                                    .entry(id.0)
                                    .or_default()
                                    .encoder
                                    .packet(tick, echoed, bytes);
                                self.handle.send_lossy(p, packet.into());
                            }
                            Delivery::Lossy => {} // The final frame was sent reliably above.
                        }
                    }
                }
                Command::Disconnect { player, reason } => {
                    if let Some(&p) = self.players.get(&player.0) {
                        self.handle.disconnect_with_reason(p, &reason);
                    }
                }
                Command::SetOpen(open) => self.handle.set_open(open),
                Command::Send {
                    target: Target::Broadcast,
                    delivery,
                    bytes,
                } => {
                    for &p in self.players.values() {
                        match delivery {
                            Delivery::Reliable => {
                                self.handle.send_reliable(p, bytes.clone().into())
                            }
                            Delivery::Lossy => self.handle.send_lossy(p, bytes.clone().into()),
                        }
                    }
                }
            }
        }
        Ok(())
    }
}
pub struct Client {
    pub handle: net::ClientHandle,
    pub view: ClientView,
    pub id: Option<u64>,
    pub status: String,
    pub lobby: Option<LobbyStatus>,
    /// The character this rider shows in the room roster.
    pub character: u8,
    /// Why the room closed after the match, while its results stay on screen.
    pub closed: Option<String>,
    /// What the host showed of itself when we connected.
    pub host: Option<PeerPersona>,
    /// The host has said who else is signed in here ([`ROOM_RIDERS`]): it is
    /// a 0.9.57 or later host, so it takes [`ADDED_YOU`].
    pub host_shares_riders: bool,
    riders: RiderBook,
    names: names::GuestNames,
    /// "I have added you" statements passed on by the host, unchecked: the
    /// game checks them.
    pub added_you: Vec<String>,
    /// Passes back to a Keep the host sent: (its key, the secret). Only
    /// for the key the host proved.
    pub keep_passes: Vec<([u8; 32], [u8; 32])>,
    /// Each seat as the host last told of it ([`seats::ROOM_SEATS`]).
    seats: Vec<SeatLink>,
    /// The next match's rules as the host last told them
    /// ([`room_rules::ROOM_RULES`]).
    room_rules: Option<RoomRules>,
    /// Leave a host that does not prove this key (a pass join on the LAN).
    pin: Option<[u8; 32]>,
    /// The link to the host timed out or broke (rather than the host
    /// closing it): a host holds the seat a while for the same key.
    pub link_lost: bool,
    advanced: u32,
    retry_ticks: u8,
    /// How to dial the room again (see [`Client::with_reconnect`]).
    redial: Option<reconnect::Redial>,
    /// Dial again on its own when the link drops while seated.
    reconnect: bool,
    /// The reconnect under way.
    back: Option<reconnect::Reconnect>,
}
impl Client {
    pub fn dial(path: &Path, addr: SocketAddr, token: &str) -> Self {
        Self::dial_as(path, addr, token, None)
    }
    /// [`Client::dial`] as `identity` (a signed-in player), else a throwaway key.
    pub fn dial_as(
        path: &Path,
        addr: SocketAddr,
        token: &str,
        identity: Option<&Identity>,
    ) -> Self {
        Self::redialled(reconnect::Redial {
            cfg: config(path, 16, false),
            identity: identity.cloned().unwrap_or_else(net::Identity::ephemeral),
            way: reconnect::Way::Addr(addr, token.to_owned()),
        })
    }
    /// Dial as `redial` says, remembering it for a reconnect.
    fn redialled(redial: reconnect::Redial) -> Self {
        let mut client = Self::from_handle(redial.dial());
        client.set_redial(redial);
        client
    }
    /// Join an internet room by its code, through the relays.
    pub fn code(path: &Path, code: &str) -> Self {
        Self::code_as(path, code, None)
    }
    /// [`Client::code`] as `identity` (a signed-in player), else a throwaway key.
    pub fn code_as(path: &Path, code: &str, identity: Option<&Identity>) -> Self {
        let mut client = Self::redialled(reconnect::Redial {
            cfg: online_config(path, 16, false),
            identity: identity.cloned().unwrap_or_else(net::Identity::ephemeral),
            way: reconnect::Way::Code(code.to_owned()),
        });
        client.status = "Looking for the room on the relays…".into();
        client
    }
    /// Join a Keep with a pass: its host's key and the pass's secret. Found
    /// on the relays, as a code is, and only a host whose welcome is signed by
    /// `host_key` is joined. Keep `identity` the same from one join to the
    /// next: a pass belongs to the first player who uses it.
    pub fn invite_as(
        path: &Path,
        host_key: [u8; 32],
        secret: &[u8; 32],
        identity: &Identity,
    ) -> Self {
        let mut client = Self::redialled(reconnect::Redial {
            cfg: online_config(path, 16, false),
            identity: identity.clone(),
            way: reconnect::Way::Invite {
                host_key,
                secret: *secret,
            },
        });
        client.status = "Looking for the Keep on the relays…".into();
        client
    }
    pub fn from_handle(handle: net::ClientHandle) -> Self {
        Self {
            handle,
            view: ClientView::default(),
            id: None,
            status: "Joining LAN room".into(),
            lobby: None,
            character: 0,
            closed: None,
            host: None,
            host_shares_riders: false,
            riders: RiderBook::default(),
            names: Default::default(),
            added_you: Vec::new(),
            keep_passes: Vec::new(),
            seats: Vec::new(),
            room_rules: None,
            pin: None,
            link_lost: false,
            advanced: 0,
            retry_ticks: 0,
            redial: None,
            reconnect: false,
            back: None,
        }
    }
    pub fn with_character(mut self, character: u8) -> Self {
        self.character = character;
        self
    }
    pub fn poll(&mut self) -> Result<()> {
        self.poll_with_snapshots(|_| Ok(()))
    }
    /// Observe every accepted snapshot, including intermediate corrections
    /// when a single poll drains several packets on a congested link.
    pub fn poll_with_snapshots(
        &mut self,
        observe: impl FnMut(&ClientView) -> Result<()>,
    ) -> Result<()> {
        self.redial_if_due()?;
        self.poll_link(|client| client.handle.poll(), observe)?;
        if self.back.is_some() {
            self.finish_reconnect();
            // Dial again at once if this attempt already ended.
            self.redial_if_due()?;
        }
        Ok(())
    }
    /// The view the link's news goes to: the match's, or while reconnecting
    /// the new link's, once seated. `None` before a seat.
    fn live_view(&mut self) -> Option<&mut ClientView> {
        match &mut self.back {
            Some(back) => back.fresh.as_mut(),
            None => self.id.is_some().then_some(&mut self.view),
        }
    }
    fn poll_link(
        &mut self,
        mut next_event: impl FnMut(&Self) -> Option<ClientEvent>,
        mut observe: impl FnMut(&ClientView) -> Result<()>,
    ) -> Result<()> {
        let has_result = |view: &ClientView| view.finished.is_some() && view.latest.is_some();
        let had_result = self.live_view().is_some_and(|view| has_result(view));
        while let Some(e) = next_event(self) {
            match e {
                ClientEvent::Progress { .. } if self.back.is_some() => {}
                ClientEvent::Progress { stage } => {
                    self.status = match stage {
                        net::JoinStage::Preparing => "Preparing the connection…",
                        net::JoinStage::FindingHost => "Looking for the host…",
                        net::JoinStage::Connecting => "Connecting to the host…",
                        net::JoinStage::Handshake => "Checking the room invite…",
                    }
                    .into();
                }
                ClientEvent::Connected {
                    host_pubkey,
                    attestation,
                    inbox_relays,
                    ..
                } => {
                    if self.pin.is_some_and(|key| key != host_pubkey.to_bytes()) {
                        return Err("That room isn't the Keep.".into());
                    }
                    self.host = Some(PeerPersona::new(&host_pubkey, attestation, inbox_relays));
                    match &mut self.back {
                        Some(back) => back.connected = true,
                        None => self.status = "Waiting for a seat…".into(),
                    }
                    // The hello, and only the hello, as for any join.
                    self.handle.send_reliable(hello(self.character).into());
                    self.names_renew();
                }
                ClientEvent::Reliable(b) => {
                    let seat = decode::<(u8, u64)>(&b, 32).filter(|&(v, _)| v == VERSION);
                    if let Some((_, id)) = seat
                        && self.id.is_none()
                    {
                        self.id = Some(id);
                        self.view.expect_rider(id);
                        self.status.clear();
                    } else if let Some((_, id)) = seat
                        && let Some(back) = self.back.as_mut().filter(|b| b.fresh.is_none())
                    {
                        // Seated again (the same seat, if the host still held
                        // it): the new link tells the match afresh.
                        let mut fresh = ClientView::default();
                        fresh.expect_rider(id);
                        back.fresh = Some(fresh);
                        self.id = Some(id);
                    } else if let Some(frame) = b.strip_prefix(FINAL_FRAME) {
                        if let Some(view) = self.live_view() {
                            let received = view.received;
                            view.receive(frame);
                            if view.received != received {
                                observe(view)?;
                            }
                            if view.latest.is_some() && self.back.is_none() {
                                self.lobby = None;
                            }
                        }
                    } else if let Some(body) = b.strip_prefix(names::ROOM_NAMES) {
                        self.take_names(body);
                    } else if let Some(part) = b.strip_prefix(PERSONA_PART) {
                        self.riders.part(part);
                    } else if let Some(list) = b.strip_prefix(ROOM_RIDERS) {
                        if self.riders.roster(list) {
                            self.host_shares_riders = true;
                        }
                    } else if let Some(added) = b.strip_prefix(ADDED_YOU) {
                        if let Some(statement) = decode::<String>(added, RELIABLE_MAX as u64)
                            && statement.len() <= MAX_ADDED_YOU
                            && self.added_you.len() < ADDED_YOU_QUEUE
                        {
                            self.added_you.push(statement);
                        }
                    } else if let Some(list) = b.strip_prefix(seats::ROOM_SEATS) {
                        if self.id.is_some()
                            && let Some(list) = seats::read_room_seats(list)
                        {
                            self.seats = list;
                        }
                    } else if let Some(body) = b.strip_prefix(room_rules::ROOM_RULES) {
                        if self.id.is_some()
                            && let Some(rules) = room_rules::read_room_rules(body)
                        {
                            self.room_rules = Some(rules);
                        }
                    } else if let Some(grid) = b.strip_prefix(GRID_STATUS) {
                        let Some(id) = self.id else { continue };
                        if let Some(back) = &mut self.back {
                            if back.fresh.is_some() {
                                // Seated again in the room's lobby.
                                back.lobby = true;
                                self.lobby = decode::<LobbyStatus>(grid, 4096)
                                    .filter(|lobby| lobby.riders.len() <= usize::from(lobby.seats));
                            }
                            continue;
                        }
                        if self.view.finished.is_some() {
                            // The host reopened the room: back to the lobby.
                            self.view = ClientView::default();
                            self.view.expect_rider(id);
                            self.advanced = 0;
                            self.retry_ticks = 0;
                        }
                        if self.view.latest.is_none() {
                            self.lobby = decode::<LobbyStatus>(grid, 4096)
                                .filter(|lobby| lobby.riders.len() <= usize::from(lobby.seats));
                        }
                    } else if let Some((key, secret)) = keep_net::read_keep_pass(&b) {
                        if self.host.as_ref().is_some_and(|h| h.pubkey == key)
                            && !self.keep_passes.contains(&(key, secret))
                            && self.keep_passes.len() < 4
                        {
                            self.keep_passes.push((key, secret));
                        }
                    } else if self.back.is_none() {
                        self.view.standings(&b);
                    } else if let Some(view) = self.live_view() {
                        view.standings(&b);
                    }
                }
                ClientEvent::Lossy(b) => {
                    let back = self.back.is_some();
                    if let Some(view) = self.live_view() {
                        let received = view.received;
                        view.receive_wire(&b);
                        if view.received != received {
                            observe(view)?;
                        }
                        if view.latest.is_some() && !back {
                            self.lobby = None;
                        }
                    }
                }
                ClientEvent::Disconnected { reason } => {
                    let again = reconnect::worth_redialling(&reason);
                    self.link_lost = matches!(
                        reason,
                        net::DisconnectReason::TimedOut
                            | net::DisconnectReason::ConfirmTimeout
                            | net::DisconnectReason::Error(_)
                    );
                    let message = match reason {
                        net::DisconnectReason::HostLeft => "The host closed the room.".to_owned(),
                        net::DisconnectReason::Kicked => {
                            "The host removed you from the room.".to_owned()
                        }
                        net::DisconnectReason::KickedWith(text) => text,
                        net::DisconnectReason::TimedOut | net::DisconnectReason::ConfirmTimeout => {
                            "The connection timed out. You can join again.".to_owned()
                        }
                        net::DisconnectReason::Error(text) => format!("Connection lost. {text}"),
                    };
                    if let Some(back) = &mut self.back {
                        if again {
                            // This attempt ended: the next one is due.
                            back.failed = true;
                            break;
                        }
                        self.back = None;
                    } else if self.link_lost && self.start_reconnect(message.clone()) {
                        break;
                    }
                    return Err(message.into());
                }
                ClientEvent::Failed { reason, .. } => {
                    if let Some(back) = &mut self.back {
                        if reconnect::worth_another(&reason) {
                            back.failed = true;
                            break;
                        }
                        self.back = None;
                    }
                    return Err(match reason {
                        net::FailReason::NotAdmitted => {
                            "Invite declined. Ask the host for a fresh copy.".into()
                        }
                        net::FailReason::PunchFailed => {
                            "Couldn’t connect to the host. Check the address or ask for a fresh invite.".into()
                        }
                        net::FailReason::Network(detail) if detail.starts_with("endpoint: ") => {
                            eprintln!("LAN socket setup failed: {detail}");
                            "LAN play couldn’t start on this device. Check network settings or choose Main menu for a local race.".into()
                        }
                        net::FailReason::BadCode => {
                            "That isn’t a room code. Codes are six letters, like KMT RWX.".into()
                        }
                        net::FailReason::RelayUnreachable => {
                            "Couldn’t reach any relay. Check the internet connection, or choose other relays in Settings, under Relays.".into()
                        }
                        net::FailReason::NoAnswer => {
                            format!(
                                "No room answered that code. Check it with the host: a code changes when its room closes. Codes only work between the same version (you have {}).",
                                env!("CARGO_PKG_VERSION")
                            )
                            .into()
                        }
                        net::FailReason::RoomFull => "Room full: no seat is free.".into(),
                        net::FailReason::RoomClosed => {
                            "That room’s match has started. Join when it’s back in its lobby.".into()
                        }
                        net::FailReason::VersionMismatch => {
                            "The host runs another version of Pecking Order. Both need the same one.".into()
                        }
                        other => other.to_string().into(),
                    });
                }
            }
            let result_ready = self.live_view().is_some_and(|view| has_result(view));
            // Expose a completed round and its subsequent lobby in separate
            // polls, even if the queue already holds the next round's packets.
            if result_ready != had_result {
                break;
            }
        }
        if self.back.is_none()
            && let Some(s) = self.handle.link_stats()
        {
            self.view.rtt_ms = s.rtt_us as f32 / 1000.;
            self.view.lost = s.lost_packets;
            self.view.queue = s.lossy_send_queue_bytes;
        }
        Ok(())
    }
    /// The other signed-in riders seated in this room, as the host passed
    /// them on (unchecked: the game checks each attestation). The host itself
    /// is [`Client::host`].
    pub fn riders(&self) -> Vec<PeerPersona> {
        self.riders.riders()
    }
    /// Send an "I have added you" statement for the rider whose runtime key
    /// is `to`, through the host. Only once seated, and only to a host that
    /// has shown it takes it: an older host would close the connection.
    /// `false` when it was not sent.
    pub fn send_added_you(&mut self, to: [u8; 32], statement: &str) -> bool {
        if self.id.is_none()
            || self.back.is_some()
            || !self.host_shares_riders
            || statement.len() > MAX_ADDED_YOU
        {
            return false;
        }
        let mut message = ADDED_YOU.to_vec();
        message.extend(encode(&AddedYouTo {
            to,
            statement: statement.to_owned(),
        }));
        if message.len() > RELIABLE_MAX {
            return false;
        }
        self.handle.send_reliable(message.into());
        true
    }
    pub fn step(&mut self, input: Input) {
        // Reconnecting: nothing goes to the room but the hello.
        if self.back.is_some() {
            return;
        }
        if self.id.is_some() && self.view.latest.is_some() && self.view.finished.is_none() {
            if self.view.waiting_for_input_ack() {
                if self.retry_ticks == 0
                    && let Some(bytes) = self.view.unacknowledged()
                {
                    self.handle.send_lossy(input_on_wire(bytes).into());
                }
                self.retry_ticks = (self.retry_ticks + 1) % 3;
                return;
            }
            self.retry_ticks = 0;
            let filling_lead = self.advanced < self.view.input_lead();
            if filling_lead {
                // The next redundant packet already carries this extra command.
                self.view.queue_input(input);
                self.advanced += 1;
            }
            self.view.queue_input(input);
            if (filling_lead || self.view.input_send_due())
                && let Some(packet) = self.view.unacknowledged()
            {
                self.handle.send_lossy(input_on_wire(packet).into());
            }
        }
    }
}
pub struct Browse {
    pub rooms: Vec<LanRoom>,
    refreshed: Option<Instant>,
    browser: net::LanBrowser,
    cfg: net::NetConfig,
    id: net::Identity,
    started: Instant,
}
impl Browse {
    pub fn new(path: &Path) -> Result<Self> {
        let cfg = config(path, 16, true);
        let browser = net::lan_browse(&cfg);
        if !browser.is_listening() {
            return Err("Cannot listen for LAN rooms".into());
        }
        Ok(Self {
            rooms: vec![],
            refreshed: None,
            browser,
            cfg,
            id: net::Identity::ephemeral(),
            started: Instant::now(),
        })
    }
    /// How long this search has been listening.
    pub fn searching_for(&self) -> Duration {
        self.started.elapsed()
    }
    /// Join LAN rooms as `identity` (a signed-in player) from now on.
    pub fn with_identity(mut self, identity: Identity) -> Self {
        self.id = identity;
        self
    }
    /// The key rooms are joined with: the same again takes a held seat back.
    pub fn identity(&self) -> &Identity {
        &self.id
    }
    pub fn refresh(&mut self) {
        if self
            .refreshed
            .is_none_or(|t| t.elapsed() >= Duration::from_millis(200))
        {
            self.rooms = self.browser.poll();
            self.refreshed = Some(Instant::now());
        }
    }
    pub fn join(&self, addr: SocketAddr) -> Option<Client> {
        self.rooms
            .iter()
            .find(|r| r.addr == addr && r.player_count < r.max_players)
            .map(|room| self.dial(room))
    }
    /// Command-line quick join uses the first room that still has a free seat.
    pub fn poll(&mut self) -> Option<Client> {
        self.poll_room().map(|(_, client)| client)
    }
    /// As `poll`, with the room's address, so more local players can follow.
    pub fn poll_room(&mut self) -> Option<(SocketAddr, Client)> {
        self.refresh();
        self.rooms
            .iter()
            .find(|r| r.player_count < r.max_players)
            .map(|room| (room.addr, self.dial(room)))
    }
    /// Join `room` as this search's key (a LAN join dials its address).
    fn dial(&self, room: &LanRoom) -> Client {
        Client::redialled(reconnect::Redial {
            cfg: self.cfg.clone(),
            identity: self.id.clone(),
            way: reconnect::Way::Addr(room.addr, room.token.clone()),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn batched_lobby_packets_leave_each_finished_round_visible_for_a_poll() -> Result<()> {
        let dir =
            std::env::temp_dir().join(format!("peck-finish-before-lobby-{}", std::process::id()));
        let game = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            42,
        );
        let mut frame = game.snapshot(1001).unwrap();
        let id = frame.id;
        frame.outcome = Some(id);
        let reliable = |bytes: Vec<u8>| ClientEvent::Reliable(bytes.into());
        let standings = |frags| {
            reliable(encode(&Standings {
                version: VERSION,
                first: true,
                started: 1,
                outcome: Some(id),
                scores: vec![ScoreEntry {
                    id,
                    frags,
                    team: 0,
                    rider: 0,
                }],
            }))
        };
        let lobby = |round| {
            let mut bytes = GRID_STATUS.to_vec();
            bytes.extend(encode(&LobbyStatus {
                arena: game.arena(),
                riders: vec![LobbyRider { id, character: 0 }],
                seats: 4,
                countdown: None,
                mode: Mode::FreeForAll,
                bots: 1,
                difficulty: 1,
                round,
            }));
            reliable(bytes)
        };
        let final_frame = |frame: &Snapshot| {
            let mut bytes = FINAL_FRAME.to_vec();
            bytes.extend(encode(frame));
            reliable(bytes)
        };
        let deciding_frag = KillRecord {
            seq: 0,
            tick: 60,
            killer: id,
            victim: 2,
            killer_rider: 0,
            victim_rider: 0,
            weapon: Weapon::Laser,
            flags: 0,
            speed: 0,
            distance: 0,
        };

        for reconnecting in [false, true] {
            let mut client =
                Client::dial(&dir, "127.0.0.1:9".parse()?, &"0".repeat(64)).with_reconnect();
            if reconnecting {
                client.id = Some(id);
                client.pin = Some([0; 32]);
                assert!(client.start_reconnect("fixture link loss".into()));
            }
            frame.tick = 60;
            let first_frame = final_frame(&frame);
            frame.tick = 30;
            let mut events = [
                reliable(encode(&(VERSION, id))),
                first_frame,
                reliable(KillFeed::new([deciding_frag]).to_bytes()),
                standings(4),
                lobby(2),
                standings(1),
                final_frame(&frame),
                lobby(3),
            ]
            .into_iter();

            client.poll_link(|_| events.next(), |_| Ok(()))?;
            if reconnecting {
                client.finish_reconnect();
                assert!(client.reconnecting().is_none());
            }
            assert_eq!(client.view.finished, Some(id));
            assert_eq!(client.view.scores[&id].frags, 4);
            assert_eq!(client.view.kills.records(), &[deciding_frag]);
            assert!(client.lobby.is_none());

            client.poll_link(|_| events.next(), |_| Ok(()))?;
            assert_eq!(client.lobby.as_ref().unwrap().round, 2);
            assert!(client.view.finished.is_none());
            assert!(client.view.latest.is_none());
            assert!(client.view.scores.is_empty());
            assert!(client.view.kills.records().is_empty());

            client.poll_link(|_| events.next(), |_| Ok(()))?;
            assert_eq!(client.view.finished, Some(id));
            assert_eq!(client.view.latest.as_ref().unwrap().tick, 30);
            assert_eq!(client.view.scores[&id].frags, 1);
            assert!(client.view.kills.records().is_empty());

            client.poll_link(|_| events.next(), |_| Ok(()))?;
            assert_eq!(client.lobby.as_ref().unwrap().round, 3);
            assert!(client.view.finished.is_none());
            assert!(client.view.latest.is_none());
            assert!(client.view.scores.is_empty());
        }
        Ok(())
    }

    #[test]
    fn relay_lists_parse_from_a_file_or_a_comma_list() {
        let file = "# my relays\nwss://relay.example.org/\n\n  wss://two.example.net # backup\nhttps://not.a.relay\nwss://relay.example.org\n";
        assert_eq!(
            parse_relays(file),
            ["wss://relay.example.org", "wss://two.example.net"]
        );
        assert_eq!(
            parse_relays("wss://a.example, ws://b.example ,wss://"),
            ["wss://a.example", "ws://b.example"]
        );
        assert!(parse_relays("").is_empty());
        assert_eq!(DEFAULT_RELAYS.len(), 3);
        let dir = std::env::temp_dir().join(format!("peck-relays-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        assert_eq!(relays(&dir).len(), DEFAULT_RELAYS.len());
        std::fs::write(dir.join(RELAY_FILE), "wss://mine.example\n").unwrap();
        if std::env::var("PECK_RELAYS").is_err() {
            assert_eq!(relays(&dir), ["wss://mine.example"]);
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
    /// Host and join an internet room by its code, through an in-memory relay
    /// (no internet), as two machines would through the public ones.
    #[test]
    fn a_rider_joins_an_internet_room_by_its_code() {
        let dir = std::env::temp_dir().join(format!("peck-code-room-{}", std::process::id()));
        let hub = net::relay::FakeRelayHub::new();
        let rules = Rules::default();
        let mut cfg = online_config(&dir, 4, false);
        cfg.relays.clear();
        cfg.stun.clear();
        let handle = net::host_with_relay(
            &cfg,
            &net::Identity::ephemeral().with_attestation("host-attestation".into()),
            net::RoomInfo {
                name: "Code room".into(),
                max_players: 4,
            },
            Some(Box::new(hub.client())),
        );
        let runner = Runner::new_optional(&dir, rules, 7).unwrap();
        let mut host = Host::with_handle(rules, runner, handle, true);
        let deadline = Instant::now() + Duration::from_secs(10);
        let code = loop {
            host.poll().unwrap();
            if let Some(code) = host.room_code() {
                break code.to_owned();
            }
            assert!(Instant::now() < deadline, "the room never opened");
            std::thread::sleep(Duration::from_millis(2));
        };
        assert_eq!(
            room_code(&show_code(&code).to_lowercase()),
            Some(code.clone())
        );
        assert!(host.notices.iter().any(|n| n.contains(&show_code(&code))));
        let rider = net::Identity::ephemeral().with_attestation("rider-attestation".into());
        let mut client = Client::from_handle(net::join_with_relay(
            &cfg,
            &rider,
            &code,
            Box::new(hub.client()),
        ));
        let deadline = Instant::now() + Duration::from_secs(20);
        while client.id.is_none() {
            host.poll().unwrap();
            client.poll().unwrap();
            assert!(
                Instant::now() < deadline,
                "no seat by code: {}",
                client.status
            );
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(host.riders(), 1);
        // Each side keeps what the other showed of itself, for the game to check.
        let seated = &host.personas()[&client.id.unwrap()];
        assert_eq!(seated.pubkey, rider.pubkey().to_bytes());
        assert_eq!(seated.attestation.as_deref(), Some("rider-attestation"));
        let shown = client.host.as_ref().expect("the host's welcome");
        assert_eq!(shown.attestation.as_deref(), Some("host-attestation"));
        let _ = std::fs::remove_dir_all(&dir);
    }
    /// An internet room on an in-memory relay, open and with its code.
    fn code_room(
        name: &str,
    ) -> (
        Host,
        net::relay::FakeRelayHub,
        net::NetConfig,
        String,
        PathBuf,
    ) {
        let dir = std::env::temp_dir().join(format!("peck-{name}-{}", std::process::id()));
        let hub = net::relay::FakeRelayHub::new();
        let rules = Rules::default();
        let mut cfg = online_config(&dir, 4, false);
        cfg.relays.clear();
        cfg.stun.clear();
        let host_id = net::Identity::ephemeral().with_attestation("host-attestation".into());
        let handle = net::host_with_relay(
            &cfg,
            &host_id,
            net::RoomInfo {
                name: "Code room".into(),
                max_players: 4,
            },
            Some(Box::new(hub.client())),
        );
        let runner = Runner::new_optional(&dir, rules, 7).unwrap();
        let mut host = Host::with_handle(rules, runner, handle, true);
        host.host_key = host_id.pubkey().to_bytes();
        let deadline = Instant::now() + Duration::from_secs(10);
        let code = loop {
            host.poll().unwrap();
            if let Some(code) = host.room_code() {
                break code.to_owned();
            }
            assert!(Instant::now() < deadline, "the room never opened");
            std::thread::sleep(Duration::from_millis(2));
        };
        (host, hub, cfg, code, dir)
    }
    fn until(what: &str, mut step: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !step() {
            assert!(Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    #[test]
    fn typed_names_reach_every_guest_and_are_cleaned() -> Result<()> {
        assert_eq!(clean_rider_name("  Super\u{7}Morgs \n"), "SuperMorgs");
        assert_eq!(clean_rider_name(&"x".repeat(40)).len(), RIDER_NAME_CHARS);
        let dir = std::env::temp_dir().join(format!("peck-names-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let hub = net::relay::FakeRelayHub::new();
        let mut cfg = online_config(&dir, 4, false);
        cfg.relays.clear();
        cfg.stun.clear();
        let handle = net::host_with_relay(
            &cfg,
            &net::Identity::ephemeral().with_attestation("host-attestation".into()),
            net::RoomInfo {
                name: "Names".into(),
                max_players: 4,
            },
            Some(Box::new(hub.client())),
        );
        let runner = Runner::new_optional(&dir, Rules::default(), 7)?;
        let mut host = Host::with_handle(Rules::default(), runner, handle, true);
        let mut code = None;
        until("the room opens", || {
            host.poll().unwrap();
            code = host.room_code().map(str::to_owned);
            code.is_some()
        });
        let code = code.unwrap();
        let join = || {
            Client::from_handle(net::join_with_relay(
                &cfg,
                &net::Identity::ephemeral(),
                &code,
                Box::new(hub.client()),
            ))
        };
        let mut first = join();
        first.set_name(" SuperMorgs ");
        until("the first name", || {
            host.poll().unwrap();
            first.poll().unwrap();
            first.id.is_some_and(|id| first.names().contains_key(&id))
        });
        let mut second = join();
        until("a later guest hears it", || {
            host.poll().unwrap();
            first.poll().unwrap();
            second.poll().unwrap();
            second.names().values().any(|n| n == "SuperMorgs")
        });
        first.set_name("");
        until("the name is withdrawn", || {
            host.poll().unwrap();
            first.poll().unwrap();
            second.poll().unwrap();
            second.names().is_empty()
        });
        let _ = std::fs::remove_dir_all(&dir);
        Ok(())
    }

    /// A relay that can be lost: once down it takes and hands over nothing.
    struct LosableRelay(
        net::relay::FakeRelay,
        std::sync::Arc<std::sync::atomic::AtomicBool>,
    );
    impl LosableRelay {
        fn down(&self) -> bool {
            self.1.load(std::sync::atomic::Ordering::Relaxed)
        }
    }
    impl net::relay::RendezvousRelay for LosableRelay {
        fn publish(&self, ev: &nostr::Event) -> std::result::Result<(), String> {
            if self.down() {
                return Err("relay lost".into());
            }
            self.0.publish(ev)
        }
        fn subscribe(&self, filter: net::relay::TagFilter) -> std::result::Result<(), String> {
            self.0.subscribe(filter)
        }
        fn unsubscribe(&self) -> std::result::Result<(), String> {
            self.0.unsubscribe()
        }
        fn try_recv(&self) -> Option<nostr::Event> {
            self.0.try_recv().filter(|_| !self.down())
        }
        fn connected(&self) -> (usize, usize) {
            (usize::from(!self.down()), 1)
        }
        fn set_accept(&self, accept: Option<net::relay::AcceptFn>) {
            self.0.set_accept(accept);
        }
    }

    /// Relays only introduce the two ends. A seated match carries on without
    /// them, and a host that then closes the room ends it for good.
    #[test]
    fn a_seated_match_outlives_its_relay_and_ends_when_the_host_closes() {
        let dir = std::env::temp_dir().join(format!("peck-relay-loss-{}", std::process::id()));
        let hub = net::relay::FakeRelayHub::new();
        let lost = std::sync::Arc::new(std::sync::atomic::AtomicBool::new(false));
        let relay = || Box::new(LosableRelay(hub.client(), lost.clone()));
        let rules = Rules::default();
        let mut cfg = online_config(&dir, 4, false);
        cfg.relays.clear();
        cfg.stun.clear();
        let handle = net::host_with_relay(
            &cfg,
            &net::Identity::ephemeral().with_attestation("host-attestation".into()),
            net::RoomInfo {
                name: "Code room".into(),
                max_players: 4,
            },
            Some(relay()),
        );
        let runner = Runner::new_optional(&dir, rules, 7).unwrap();
        let mut host = Host::with_handle(rules, runner, handle, true);
        let mut code = None;
        until("the room opens", || {
            host.poll().unwrap();
            code = host.room_code().map(str::to_owned);
            code.is_some()
        });
        let mut client = Client::from_handle(net::join_with_relay(
            &cfg,
            &net::Identity::ephemeral(),
            &code.unwrap(),
            relay(),
        ));
        until("a seat", || {
            host.poll().unwrap();
            client.poll().unwrap();
            client.id.is_some()
        });

        lost.store(true, std::sync::atomic::Ordering::Relaxed);
        let from = client.view.received;
        // Past the link's 6 s timeout, so nothing coasted on the old state.
        let until_tick = Instant::now() + Duration::from_secs(8);
        while Instant::now() < until_tick {
            host.poll().unwrap();
            host.step().unwrap();
            client.step(Input::default());
            client.poll().unwrap();
            std::thread::sleep(Duration::from_millis(16));
        }
        assert!(client.reconnecting().is_none(), "{}", client.status);
        assert!(
            client.view.received > from + 100,
            "{}",
            client.view.received
        );
        assert_eq!(host.riders(), 1);

        drop(host);
        let mut said = None;
        until("the room is reported closed", || {
            if let Err(error) = client.poll() {
                said = Some(error.to_string());
            }
            said.is_some()
        });
        assert_eq!(said.as_deref(), Some("The host closed the room."));
        assert!(client.reconnecting().is_none());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Guests learn every other signed-in rider from the host (never their
    /// own key, never an unsigned rider), and "I have added you" statements
    /// pass through the host to the rider they name, or to the host itself.
    #[test]
    fn guests_see_the_other_signed_in_riders_and_pass_statements() {
        let (mut host, hub, cfg, code, dir) = code_room("room-riders");
        // A long attestation takes several pieces; a short one, one.
        let long = format!("{{\"att\":\"{}\"}}", "x".repeat(1900));
        let ids = [
            net::Identity::ephemeral().with_attestation(long.clone()),
            net::Identity::ephemeral().with_attestation("rider-b".into()),
            net::Identity::ephemeral(),
        ];
        let mut clients: Vec<Client> = ids
            .iter()
            .map(|id| {
                Client::from_handle(net::join_with_relay(
                    &cfg,
                    id,
                    &code,
                    Box::new(hub.client()),
                ))
            })
            .collect();
        until("everyone seated and told", || {
            host.poll().unwrap();
            for c in &mut clients {
                c.poll().unwrap();
            }
            clients.iter().all(|c| c.host_shares_riders)
                && clients[0].riders().len() == 1
                && clients[1].riders().len() == 1
                && clients[2].riders().len() == 2
        });
        let key = |i: usize| ids[i].pubkey().to_bytes();
        assert_eq!(clients[0].riders()[0].pubkey, key(1));
        assert_eq!(
            clients[0].riders()[0].attestation.as_deref(),
            Some("rider-b")
        );
        assert_eq!(clients[1].riders()[0].pubkey, key(0));
        assert_eq!(
            clients[1].riders()[0].attestation.as_deref(),
            Some(long.as_str())
        );
        for (i, c) in clients.iter().enumerate() {
            assert!(
                c.riders().iter().all(|r| r.pubkey != key(i)),
                "a guest's own key never comes back to it"
            );
            assert!(
                c.riders().iter().all(|r| r.pubkey != key(2)),
                "unsigned riders aren't shared"
            );
        }
        // Guest to guest, guest to host, host to guest.
        assert!(clients[0].send_added_you(key(1), "to b"));
        assert!(clients[1].send_added_you(host.host_key(), "to host"));
        assert!(host.send_added_you(key(0), "from host"));
        assert!(clients[2].send_added_you([9; 32], "to nobody"));
        until("statements delivered", || {
            host.poll().unwrap();
            for c in &mut clients {
                c.poll().unwrap();
            }
            !clients[1].added_you.is_empty()
                && !host.added_you.is_empty()
                && !clients[0].added_you.is_empty()
        });
        assert_eq!(clients[1].added_you, ["to b"]);
        assert_eq!(host.added_you, ["to host"]);
        assert_eq!(clients[0].added_you, ["from host"]);
        assert!(clients[2].added_you.is_empty());
        // A rider leaves: the others' lists drop them.
        drop(clients.remove(1));
        until("the list follows a leaver", || {
            host.poll().unwrap();
            for c in &mut clients {
                c.poll().unwrap();
            }
            clients[0].riders().is_empty() && clients[1].riders().len() == 1
        });
        assert_eq!(host.riders(), 2, "nobody else was turned away");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// The host removes a guest who came in by the room's code: the guest is
    /// told why, a block keeps them out for the room's life (others still
    /// get in), a plain removal doesn't, and the host's own seat can't be
    /// removed.
    #[test]
    fn the_host_removes_and_blocks_a_guest_by_code() {
        let (mut host, hub, cfg, code, dir) = code_room("remove");
        let join = |id: &Identity| {
            Client::from_handle(net::join_with_relay(
                &cfg,
                id,
                &code,
                Box::new(hub.client()),
            ))
        };
        let ids: Vec<Identity> = (0..4).map(|_| Identity::ephemeral()).collect();
        let mut clients: Vec<Client> = ids[..3].iter().map(join).collect();
        until("seated", || {
            host.poll().unwrap();
            for c in &mut clients {
                c.poll().unwrap();
            }
            clients.iter().all(|c| c.id.is_some())
        });
        let seat = |c: &Client| c.id.unwrap();
        // The window's own client sits in the first seat.
        host.set_own_seat(seat(&clients[0]));
        assert!(
            !host.remove(seat(&clients[0]), true),
            "never the host's own"
        );
        assert!(!host.remove(999, false), "nobody there");
        host.take_seat_events();
        // Removed and blocked.
        let blocked = seat(&clients[1]);
        assert!(host.remove(blocked, true));
        let mut told = None;
        until("the guest is told", || {
            host.poll().unwrap();
            if let Err(e) = clients[1].poll() {
                told = Some(e.to_string());
            }
            told.is_some()
        });
        assert_eq!(told.as_deref(), Some(REMOVED));
        until("the seat goes", || {
            host.poll().unwrap();
            host.riders() == 2
        });
        let events = host.take_seat_events();
        assert_eq!(events.len(), 1, "one notice, not a removal and a leaving");
        assert_eq!(events[0].change, SeatChange::Removed(true));
        assert_eq!(events[0].id, blocked);
        // Back with the same key: turned away, still told why.
        let mut back = join(&ids[1]);
        let mut refused = None;
        until("turned away", || {
            host.poll().unwrap();
            if let Err(e) = back.poll() {
                refused = Some(e.to_string());
            }
            refused.is_some()
        });
        assert!(back.id.is_none());
        assert_eq!(refused.as_deref(), Some(REMOVED));
        // Someone else still gets in.
        let mut other = join(&ids[3]);
        until("another guest gets in", || {
            host.poll().unwrap();
            other.poll().unwrap();
            other.id.is_some()
        });
        // A plain removal: told the same, but may come back.
        let removed = seat(&clients[2]);
        assert!(host.remove(removed, false));
        let mut gone = false;
        until("removed", || {
            host.poll().unwrap();
            gone |= clients[2].poll().is_err();
            gone
        });
        let mut again = join(&ids[2]);
        until("back after a plain removal", || {
            host.poll().unwrap();
            again.poll().unwrap();
            again.id.is_some()
        });
        assert_ne!(again.id, Some(removed), "as a new rider");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A 0.9.56 host (seats a guest, says nothing of other riders) closes the
    /// connection on any message it doesn't know: a new guest never sends one.
    #[test]
    fn a_new_guest_sends_nothing_new_to_an_old_host() {
        let dir = std::env::temp_dir().join(format!("peck-old-host-{}", std::process::id()));
        let hub = net::relay::FakeRelayHub::new();
        let mut cfg = online_config(&dir, 4, false);
        cfg.relays.clear();
        cfg.stun.clear();
        let old = net::host_with_relay(
            &cfg,
            &net::Identity::ephemeral().with_attestation("host-attestation".into()),
            net::RoomInfo {
                name: "Old room".into(),
                max_players: 4,
            },
            Some(Box::new(hub.client())),
        );
        let mut code = None;
        let mut heard: Vec<Vec<u8>> = Vec::new();
        let poll_old = |code: &mut Option<String>, heard: &mut Vec<Vec<u8>>| {
            while let Some(event) = old.poll() {
                match event {
                    HostEvent::Ready { code: c } => *code = Some(c),
                    HostEvent::Reliable { peer, bytes } => {
                        // As 0.9.56: the hello gets a seat; anything else is
                        // an incompatible build.
                        if hello_character(&bytes).is_some() {
                            old.send_reliable(peer, encode(&(VERSION, 1u64)).into());
                        }
                        heard.push(bytes.to_vec());
                    }
                    _ => {}
                }
            }
        };
        until("the old room opens", || {
            poll_old(&mut code, &mut heard);
            code.is_some()
        });
        let rider = net::Identity::ephemeral().with_attestation("rider".into());
        let mut client = Client::from_handle(net::join_with_relay(
            &cfg,
            &rider,
            code.as_deref().unwrap(),
            Box::new(hub.client()),
        ));
        until("seated in the old room", || {
            poll_old(&mut code, &mut heard);
            client.poll().unwrap();
            client.id.is_some()
        });
        assert!(!client.host_shares_riders);
        assert!(client.seats().is_empty(), "an old host names no seats");
        assert!(
            !client.send_added_you([7; 32], "statement"),
            "never to an old host"
        );
        let quiet = Instant::now() + Duration::from_millis(300);
        while Instant::now() < quiet {
            poll_old(&mut code, &mut heard);
            client.poll().unwrap();
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(heard.len(), 1, "only the hello reached the old host");
        assert!(hello_character(&heard[0]).is_some());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A 0.9.56 guest gives every reliable message it doesn't know to its
    /// standings (after the seat and the two prefixes it knows). Every new
    /// message must leave it untouched, and fit what it accepts.
    #[test]
    fn old_guests_ignore_the_new_messages() {
        fn as_0_9_56(view: &mut ClientView, id: &mut Option<u64>, b: &[u8]) {
            if let Some((VERSION, seat)) = decode::<(u8, u64)>(b, 32)
                && id.is_none()
            {
                *id = Some(seat);
            } else if let Some(frame) = b.strip_prefix(FINAL_FRAME) {
                view.receive(frame);
            } else if b.strip_prefix(GRID_STATUS).is_some() {
                panic!("taken for the lobby");
            } else {
                view.standings(b);
            }
        }
        let persona = PeerPersona {
            pubkey: [3; 32],
            attestation: Some("a".repeat(MAX_SHARED_ATTESTATION)),
            inbox_relays: vec!["wss://".to_owned() + &"r".repeat(MAX_RELAY_URL - 6); 5],
        };
        let mut messages = persona_parts(&persona).expect("fits in pieces");
        assert!(messages.len() > 1);
        messages.extend(
            persona_parts(&PeerPersona {
                attestation: Some("{}".into()),
                ..persona.clone()
            })
            .unwrap(),
        );
        messages.push(room_riders_message(&[]));
        messages.push(room_riders_message(&[[0; 32]; MAX_ROOM_RIDERS]));
        messages.push(room_riders_message(&[[VERSION; 32]; 1]));
        messages.push(added_you_message(&"s".repeat(MAX_ADDED_YOU)).unwrap());
        messages.push(added_you_message("").unwrap());
        assert!(added_you_message(&"s".repeat(MAX_ADDED_YOU + 1)).is_none());
        for b in &messages {
            assert!(
                b.len() <= RELIABLE_MAX,
                "a {}-byte message is dropped",
                b.len()
            );
            for (seated, mut id) in [(false, None), (true, Some(4))] {
                let mut view = ClientView::default();
                as_0_9_56(&mut view, &mut id, b);
                assert_eq!(id, seated.then_some(4), "never taken for a seat");
                assert!(view.finished.is_none() && view.started.is_none());
                assert!(view.scores.is_empty() && view.kills.records().is_empty());
                assert!(view.latest.is_none());
            }
        }
        // Mid-match too: the standings already shown stay as they are.
        let mut view = ClientView::default();
        view.standings(&encode(&Standings {
            version: VERSION,
            first: true,
            started: 5,
            outcome: None,
            scores: vec![ScoreEntry {
                id: 4,
                frags: 2,
                rider: 0,
                team: 0,
            }],
        }));
        for b in &messages {
            as_0_9_56(&mut view, &mut Some(4), b);
        }
        assert_eq!(view.scores.len(), 1);
        assert_eq!(view.scores[&4].frags, 2);
        assert_eq!(view.started, Some(5));
        assert!(view.finished.is_none());
    }

    /// A guest puts pieces together whatever their order, ignores a broken or
    /// oversized one, and keeps its memory bounded.
    #[test]
    fn rider_pieces_are_bounded() {
        let persona = PeerPersona {
            pubkey: [1; 32],
            attestation: Some("b".repeat(1500)),
            inbox_relays: vec!["wss://inbox.example".into()],
        };
        let parts = persona_parts(&persona).unwrap();
        let mut book = RiderBook::default();
        for part in parts.iter().rev() {
            book.part(part.strip_prefix(PERSONA_PART).unwrap());
        }
        assert!(book.roster(&encode(&RoomRiders {
            keys: vec![[1; 32]]
        })));
        assert_eq!(book.riders(), [persona.clone()]);
        assert!(!book.roster(&encode(&RoomRiders {
            keys: vec![[1; 32]; MAX_ROOM_RIDERS + 1]
        })));
        // Nonsense pieces are dropped.
        for bad in [
            PersonaPart {
                key: [2; 32],
                part: 0,
                parts: 0,
                bytes: vec![],
            },
            PersonaPart {
                key: [2; 32],
                part: 2,
                parts: 2,
                bytes: vec![],
            },
            PersonaPart {
                key: [2; 32],
                part: 0,
                parts: MAX_PARTS + 1,
                bytes: vec![],
            },
            PersonaPart {
                key: [2; 32],
                part: 0,
                parts: 1,
                bytes: vec![0; PART_BYTES + 1],
            },
            PersonaPart {
                key: [2; 32],
                part: 0,
                parts: 1,
                bytes: vec![0xff; 12],
            },
        ] {
            book.part(&encode(&bad));
        }
        assert!(!book.known.contains_key(&[2; 32]));
        // Strangers' half-sent pieces can't grow without end.
        for k in 0..200u8 {
            book.part(&encode(&PersonaPart {
                key: [k; 32],
                part: 0,
                parts: 2,
                bytes: vec![1],
            }));
        }
        assert!(book.pieces.len() <= RiderBook::MAX_KEYS);
        // Nor can finished riders.
        for k in 0..200u8 {
            for part in persona_parts(&PeerPersona {
                pubkey: [k; 32],
                ..persona.clone()
            })
            .unwrap()
            {
                book.part(part.strip_prefix(PERSONA_PART).unwrap());
            }
        }
        assert!(book.known.len() <= RiderBook::MAX_KEYS);
        // An unsigned or oversized persona is never sent.
        assert!(
            persona_parts(&PeerPersona {
                attestation: None,
                ..persona.clone()
            })
            .is_none()
        );
        assert!(
            persona_parts(&PeerPersona {
                attestation: Some("c".repeat(MAX_SHARED_ATTESTATION + 1)),
                ..persona
            })
            .is_none()
        );
    }
    #[test]
    fn typed_room_codes_are_cleaned_and_shown_in_two_groups() {
        let code = room_code(" kmt-rwx ").expect("a code");
        assert_eq!(code.len(), 6);
        assert_eq!(show_code(&code).len(), 7);
        assert!(room_code("12.34.56.78:9000").is_none());
        assert!(room_code("KMT").is_none());
    }
    #[test]
    fn repeated_lan_inputs_keep_the_canonical_recording_bytes() {
        let mut msg = Inputs {
            version: VERSION,
            received: 400,
            frames: std::array::from_fn(|i| Input {
                seq: 420 - i as u32,
                yaw: 3175,
                buttons: FIRE,
                slot: ANALOG_MOVEMENT | ARENA_MOVEMENT | 4,
                ..Input::default()
            }),
        };
        let bytes = encode(&msg);
        let packet = input_on_wire(bytes.clone());
        assert_eq!(bytes.len(), INPUT_BYTES);
        assert!(packet.len() < bytes.len());
        assert_eq!(input_from_wire(&packet), Some(bytes.clone()));
        assert_eq!(input_from_wire(&bytes), Some(bytes));
        assert!(input_from_wire(&[COMPACT_INPUT, 0]).is_none());

        for (version, slot) in [
            (63, ANALOG_MOVEMENT | ARENA_MOVEMENT | 4),
            (62, ANALOG_MOVEMENT | ARENA_MOVEMENT | 3),
            (61, ANALOG_MOVEMENT | 3),
        ] {
            msg.version = version;
            for frame in &mut msg.frames {
                frame.slot = slot;
            }
            let old = encode(&msg);
            let compact_old = input_on_wire(old.clone());
            assert_eq!(compact_old[0], COMPACT_INPUT);
            assert!(input_from_wire(&old).is_none());
            assert!(input_from_wire(&compact_old).is_none());
            let mut old_hello = hello(0);
            old_hello[4] = version;
            assert!(hello_character(&old_hello).is_none());
        }
    }

    #[test]
    fn lan_inputs_keep_valid_equipment_choices_in_a_mixed_packet() -> Result<()> {
        use authority::{Authority, Event, Player, PlayerId, Time};

        let mut game = Game::new(Rules::default(), 42);
        let time = Time::at_tick(1, HZ)?;
        let rider = PlayerId(1);
        game.on_event(
            time,
            Event::Joined(Player {
                id: rider,
                identity: None,
                metadata: vec![],
            }),
        )?;
        let mut seq = 1;
        for flags in [
            0,
            ANALOG_MOVEMENT,
            ARENA_MOVEMENT,
            ANALOG_MOVEMENT | ARENA_MOVEMENT,
        ] {
            // Up to the slingshot's own slot; the two above it are refused.
            for slot in 0..=Loadout::SLING_SLOT + 1 {
                let packet = encode(&Inputs {
                    version: VERSION,
                    received: 0,
                    frames: [
                        (seq + 3, flags | 8),
                        (seq + 2, flags | 7),
                        (seq + 1, flags | 6),
                        (seq, flags | slot),
                    ]
                    .map(|(seq, slot)| Input {
                        seq,
                        slot,
                        ..Input::default()
                    }),
                });
                let bytes = input_from_wire(&input_on_wire(packet)).unwrap();
                game.on_event(
                    time,
                    Event::Message {
                        player: rider,
                        delivery: Delivery::Lossy,
                        bytes,
                    },
                )?;
                assert_eq!(
                    game.seat_input(1).unwrap().1,
                    seq,
                    "slot {slot}, flags {flags}"
                );
                seq += 4;
            }
        }
        Ok(())
    }

    #[test]
    fn the_first_frame_sends_immediately_and_retries_until_acknowledged() {
        let mut peer = SnapshotPace::default();
        for tick in 10..20 {
            assert_eq!(
                peer.should_send(tick, None, 0),
                (tick - 10).is_multiple_of(3)
            );
        }
        assert!(peer.should_send(20, Some(19), 0));
        assert!(peer.should_send(21, Some(19), 0));
    }

    #[test]
    fn unseat_and_remount_each_send_one_early_snapshot_on_a_paced_connection() {
        let mut peer = PeerSnapshots::default();
        let mounted = Rider::spawn(1, 0);
        let mut walking = mounted;
        walking.kit.foot_ticks = 1;
        assert!(peer.due(100, Some(82), 0, Some(&mounted)));
        assert!(peer.due(101, Some(82), 0, Some(&walking)));
        assert!(!peer.due(102, Some(82), 0, Some(&walking)));
        assert!(!peer.due(103, Some(82), 0, Some(&walking)));
        assert!(peer.due(104, Some(86), 0, Some(&walking)));
        assert!(peer.due(105, Some(86), 0, Some(&mounted)));
        assert!(!peer.due(106, Some(86), 0, Some(&mounted)));
        assert!(peer.due(107, Some(86), 0, Some(&walking)));
        assert!(peer.due(108, Some(86), 0, Some(&walking)));
    }

    #[test]
    fn blind_corner_impact_sends_an_early_frame_without_flooding_a_slow_link() {
        let mut peer = PeerSnapshots::default();
        let mut rider = Rider::spawn(1, 0);
        // A contact with a rider hidden around the pit at the Coop. The
        // follower would otherwise run into the next wall before seeing it.
        rider.vel = Vec3::new(26.43, 0., 0.02);
        assert!(peer.due(100, Some(82), 0, Some(&rider)));
        rider.vel = Vec3::new(25.20, 0., -6.40);
        assert!(peer.due(101, Some(82), 0, Some(&rider)));
        rider.vel = Vec3::new(24., 0., 3.);
        assert!(!peer.due(102, Some(82), 0, Some(&rider)));
        assert!(!peer.due(103, Some(82), 0, Some(&rider)));
        assert!(peer.due(104, Some(86), 0, Some(&rider)));
        rider.vel.y = 9.;
        assert!(!peer.due(113, Some(96), 0, Some(&rider)));
        rider.vel.x += 0.5;
        assert!(!peer.due(114, Some(96), 0, Some(&rider)));
        rider.vel.z = -5.;
        assert!(peer.due(115, Some(96), 0, Some(&rider)));
    }

    #[test]
    fn a_slow_first_echo_starts_with_a_lower_snapshot_rate() {
        let mut peer = SnapshotPace::default();
        assert!(peer.should_send(82, None, 0));
        assert!(peer.should_send(100, Some(82), 0));
        assert!(!peer.should_send(101, Some(82), 0));
        assert!(peer.should_send(104, Some(86), 0));
    }

    #[test]
    fn an_external_queue_slows_only_the_affected_peer() {
        let mut clear = SnapshotPace::default();
        let mut capped = SnapshotPace::default();
        for t in 100..400 {
            assert!(clear.should_send(t, Some(t - 7), 0));
            let age = if t < 160 { 4 } else { 20 };
            capped.should_send(t, Some(t - age), 0);
        }
        assert!(capped.interval > 2);
        for t in 400..9000 {
            capped.should_send(t, Some(t - 4), 0);
        }
        assert_eq!(capped.interval, 1);
    }
}
