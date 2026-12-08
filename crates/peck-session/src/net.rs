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
mod keep_net;
pub use keep_net::{NoRelay, pass_days, utc_day};
const HELLO: &[u8] = &[b'P', b'E', b'C', b'K', VERSION, b'J', b'O', b'I', b'N'];
const FINAL_FRAME: &[u8] = b"PECKFIN";
const GRID_STATUS: &[u8] = b"PECKGRD";
const COMPACT_INPUT: u8 = 0xf0;
// One version byte, one received tick and four 24-byte commands.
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

#[derive(Default)]
struct GridLobby {
    ticks_left: Option<u32>,
}
/// Public Nostr relays an internet room's code is announced on: Fray's own
/// three and some more, since a relay can refuse some networks or time out.
/// Only the encrypted offer and answer pass through them, never the game.
pub const DEFAULT_RELAYS: [&str; 6] = [
    "wss://relay.damus.io",
    "wss://nos.lol",
    "wss://relay.primal.net",
    "wss://nostr.mom",
    "wss://relay.nostr.net",
    "wss://offchain.pub",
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
                seats: self.seats,
                countdown: grid.ticks_left.map(|ticks| ticks.div_ceil(HZ) as u8),
                mode: self.rules.mode,
                bots: self.rules.bots,
                difficulty: self.rules.difficulty,
                round: self.round,
            };
            let mut message = GRID_STATUS.to_vec();
            message.extend(encode(&status));
            for &peer in self.players.values() {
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
                    if let Some(id) = self.id(peer) {
                        self.players.remove(&id);
                        self.personas.remove(&id);
                        self.characters.remove(&id);
                        self.snapshots.remove(&id);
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
                        self.notices.push(format!("Rider {id} left"));
                    }
                }
                HostEvent::Reliable { peer, bytes } => {
                    if let Some(character) = hello_character(&bytes)
                        && self.pending.remove(&peer).is_some()
                    {
                        let id = self.next_id;
                        self.next_id += 1;
                        self.players.insert(id, peer);
                        self.characters.insert(id, character);
                        if let Some(persona) = self.joining.remove(&peer) {
                            self.personas.insert(id, persona);
                        }
                        self.handle
                            .send_reliable(peer, encode(&(VERSION, id)).into());
                        if self.grid.is_some() {
                            self.publish_grid();
                        } else {
                            self.runner.events.push(Action::Join(id));
                        }
                        self.notices.push(format!("Rider {id} joined"));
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
                        self.runner.events.push(Action::Input(id, bytes));
                    }
                }
            }
        }
        self.joining.retain(|p, _| self.pending.contains_key(p));
        self.pending.retain(|&p, t| {
            if t.elapsed() > Duration::from_secs(5) {
                self.handle.disconnect_with_reason(p, "Join timed out");
                false
            } else {
                true
            }
        });
        Ok(())
    }
    /// What each seated rider showed of itself when it connected, by rider id.
    pub fn personas(&self) -> &BTreeMap<u64, PeerPersona> {
        &self.personas
    }
    pub fn player_count(&self) -> usize {
        self.players.len()
    }
    fn id(&self, peer: PeerId) -> Option<u64> {
        self.players
            .iter()
            .find(|(_, p)| **p == peer)
            .map(|(&id, _)| id)
    }
    pub fn step(&mut self) -> Result<()> {
        let idle = self.players.is_empty() && self.runner.game.bot_count() == 0;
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
            self.snapshots.entry(id).or_default().pace.should_send(
                tick,
                game.last_received_snapshot(id),
                overflows,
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
                    let mut frame = Vec::with_capacity(FINAL_FRAME.len() + bytes.len());
                    frame.extend_from_slice(FINAL_FRAME);
                    frame.extend_from_slice(bytes);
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
    /// Passes back to a Keep the host sent: (its key, the secret). Only
    /// for the key the host proved.
    pub keep_passes: Vec<([u8; 32], [u8; 32])>,
    /// Leave a host that does not prove this key (a pass join on the LAN).
    pin: Option<[u8; 32]>,
    advanced: u32,
    retry_ticks: u8,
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
        Self::from_handle(net::join_addr(
            &config(path, 16, false),
            identity.unwrap_or(&net::Identity::ephemeral()),
            addr,
            token,
        ))
    }
    /// Join an internet room by its code, through the relays.
    pub fn code(path: &Path, code: &str) -> Self {
        Self::code_as(path, code, None)
    }
    /// [`Client::code`] as `identity` (a signed-in player), else a throwaway key.
    pub fn code_as(path: &Path, code: &str, identity: Option<&Identity>) -> Self {
        let mut client = Self::from_handle(net::join(
            &online_config(path, 16, false),
            identity.unwrap_or(&net::Identity::ephemeral()),
            code,
        ));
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
        let mut client = Self::from_handle(net::join_invite(
            &online_config(path, 16, false),
            identity,
            secret,
            host_key,
        ));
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
            keep_passes: Vec::new(),
            pin: None,
            advanced: 0,
            retry_ticks: 0,
        }
    }
    pub fn with_character(mut self, character: u8) -> Self {
        self.character = character;
        self
    }
    pub fn poll(&mut self) -> Result<()> {
        while let Some(e) = self.handle.poll() {
            match e {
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
                    self.status = "Waiting for a seat…".into();
                    self.handle.send_reliable(hello(self.character).into());
                }
                ClientEvent::Reliable(b) => {
                    if let Some((VERSION, id)) = decode::<(u8, u64)>(&b, 32)
                        && self.id.is_none()
                    {
                        self.id = Some(id);
                        self.view.expect_rider(id);
                        self.status.clear();
                    } else if let Some(frame) = b.strip_prefix(FINAL_FRAME) {
                        if self.id.is_some() {
                            self.view.receive(frame);
                            if self.view.latest.is_some() {
                                self.lobby = None;
                            }
                        }
                    } else if let Some(grid) = b.strip_prefix(GRID_STATUS) {
                        let Some(id) = self.id else { continue };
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
                    } else {
                        self.view.standings(&b);
                    }
                }
                ClientEvent::Lossy(b) => {
                    if self.id.is_some() {
                        self.view.receive_wire(&b);
                        if self.view.latest.is_some() {
                            self.lobby = None;
                        }
                    }
                }
                ClientEvent::Disconnected { reason } => {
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
                    return Err(message.into());
                }
                ClientEvent::Failed { reason, .. } => {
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
                            "Couldn’t reach any relay. Check the internet connection, or choose other relays in Settings → Relays.".into()
                        }
                        net::FailReason::NoAnswer => {
                            "No room answered that code. Check it with the host: a code changes when its room closes.".into()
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
        }
        if let Some(s) = self.handle.link_stats() {
            self.view.rtt_ms = s.rtt_us as f32 / 1000.;
            self.view.lost = s.lost_packets;
            self.view.queue = s.lossy_send_queue_bytes;
        }
        Ok(())
    }
    pub fn step(&mut self, input: Input) {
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
        })
    }
    /// Join LAN rooms as `identity` (a signed-in player) from now on.
    pub fn with_identity(mut self, identity: Identity) -> Self {
        self.id = identity;
        self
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
            .map(|room| Client::from_handle(net::join_lan(&self.cfg, &self.id, room)))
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
            .map(|room| {
                (
                    room.addr,
                    Client::from_handle(net::join_lan(&self.cfg, &self.id, room)),
                )
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(DEFAULT_RELAYS.len() > 3);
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
        let bytes = encode(&Inputs {
            version: VERSION,
            received: 400,
            frames: std::array::from_fn(|i| Input {
                seq: 420 - i as u32,
                yaw: 3175,
                buttons: FIRE,
                ..Input::default()
            }),
        });
        let packet = input_on_wire(bytes.clone());
        assert_eq!(bytes.len(), INPUT_BYTES);
        assert!(packet.len() < bytes.len());
        assert_eq!(input_from_wire(&packet), Some(bytes.clone()));
        assert_eq!(input_from_wire(&bytes), Some(bytes));
        assert!(input_from_wire(&[COMPACT_INPUT, 0]).is_none());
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
