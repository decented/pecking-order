use crate::{
    authority::{Command, Delivery, Target},
    *,
};
pub use fray_net::LanRoom;
use fray_net::{self as net, ClientEvent, HostEvent, PeerId};
use std::{
    collections::BTreeMap,
    net::SocketAddr,
    path::Path,
    time::{Duration, Instant},
};
const HELLO: &[u8] = &[b'P', b'E', b'C', b'K', VERSION, b'J', b'O', b'I', b'N'];
pub fn config(path: &Path, seats: u8, beacon: bool) -> net::NetConfig {
    let mut cfg = net::NetConfig::new(path, format!("pecking-order/{VERSION}")).lan_only();
    cfg.max_room_players = seats;
    cfg.lossy_send_queue_bytes = 2112;
    cfg.host_has_player = false;
    cfg.lan_beacon = beacon;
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
}
impl Default for SnapshotPace {
    fn default() -> Self {
        Self {
            interval: 1,
            min_age: u32::MAX,
            age_sum: 0,
            samples: 0,
            healthy_windows: 0,
            overflows: 0,
        }
    }
}
impl SnapshotPace {
    fn should_send(&mut self, tick: u32, echoed: Option<u32>, overflows: u64) -> bool {
        if overflows > self.overflows {
            self.interval = self.interval.max(2);
            self.healthy_windows = 0;
        }
        self.overflows = overflows;
        if let Some(ack) = echoed {
            let age = tick.saturating_sub(ack);
            self.min_age = self.min_age.min(age);
            self.age_sum += age.min(180);
            self.samples += 1;
        }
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
                .min(12);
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
/// One tag leaves room for either an LZ4 block or an uncompressed authority snapshot.
fn wire_snapshot(mut source: Vec<u8>) -> Vec<u8> {
    let mut coded = lz4_flex::block::compress(&source);
    if coded.len() < source.len() {
        coded.insert(0, 1);
        coded
    } else {
        source.insert(0, 0);
        source
    }
}
pub struct Host {
    pub runner: Runner,
    pub handle: net::HostHandle,
    pending: BTreeMap<PeerId, Instant>,
    players: BTreeMap<u64, PeerId>,
    rate: BTreeMap<u64, SnapshotPace>,
    next_id: u64,
    pub notices: Vec<String>,
}
impl Host {
    pub fn open(path: &Path, rules: Rules, beacon: bool, seed: u64) -> Result<Self> {
        let runner = Runner::new(path, rules, seed)?;
        let identity = net::Identity::load_or_create(path)?;
        let cfg = config(path, rules.seats, beacon);
        let handle = net::host(
            &cfg,
            &identity,
            net::RoomInfo {
                name: rules.map.title().into(),
                max_players: rules.seats,
            },
        );
        Ok(Self {
            runner,
            handle,
            pending: BTreeMap::new(),
            players: BTreeMap::new(),
            rate: BTreeMap::new(),
            next_id: 1,
            notices: vec![],
        })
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
        while let Some(event) = self.handle.poll() {
            match event {
                HostEvent::Ready { .. } => self.notices.push("LAN room open".into()),
                HostEvent::Failed { reason } => return Err(format!("Host closed: {reason}").into()),
                HostEvent::PeerJoined { peer, .. } => {
                    self.pending.insert(peer, Instant::now());
                }
                HostEvent::PeerLeft { peer, reason } => {
                    self.pending.remove(&peer);
                    if let Some(id) = self.id(peer) {
                        self.players.remove(&id);
                        self.rate.remove(&id);
                        self.runner
                            .events
                            .push(Action::Leave(id, format!("{reason:?}")));
                        self.notices.push(format!("Rider {id} left"));
                    }
                }
                HostEvent::Reliable { peer, bytes } => {
                    if bytes.as_ref() == HELLO && self.pending.remove(&peer).is_some() {
                        let id = self.next_id;
                        self.next_id += 1;
                        self.players.insert(id, peer);
                        self.runner.events.push(Action::Join(id));
                        self.handle
                            .send_reliable(peer, encode(&(VERSION, id)).into());
                        self.notices.push(format!("Rider {id} joined"));
                    } else {
                        self.handle
                            .disconnect_with_reason(peer, "Incompatible Pecking Order build");
                    }
                }
                HostEvent::Lossy { peer, bytes } => {
                    if let Some(id) = self.id(peer)
                        && bytes.len() <= 1024
                        && self.runner.events.len() < 4096
                    {
                        self.runner.events.push(Action::Input(id, bytes.to_vec()));
                    }
                }
            }
        }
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
        let tick = self.runner.game.tick_no + 1;
        for c in self.runner.step()? {
            match c {
                Command::Send {
                    target: Target::Player(id),
                    delivery,
                    bytes,
                } => {
                    if let Some(&p) = self.players.get(&id.0) {
                        match delivery {
                            Delivery::Reliable => self.handle.send_reliable(p, bytes.into()),
                            Delivery::Lossy => {
                                let rate = self.rate.entry(id.0).or_default();
                                let overflows = self
                                    .handle
                                    .link_stats(p)
                                    .map_or(0, |s| s.lossy_send_overflows);
                                let echoed = self.runner.game.last_received_snapshot(id.0);
                                if rate.should_send(tick, echoed, overflows) {
                                    self.handle.send_lossy(p, wire_snapshot(bytes).into());
                                }
                            }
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
    advanced: u32,
}
impl Client {
    pub fn dial(path: &Path, addr: SocketAddr, token: &str) -> Self {
        Self::from_handle(net::join_addr(
            &config(path, 16, false),
            &net::Identity::ephemeral(),
            addr,
            token,
        ))
    }
    pub fn from_handle(handle: net::ClientHandle) -> Self {
        Self {
            handle,
            view: ClientView::default(),
            id: None,
            status: "Joining LAN room".into(),
            advanced: 0,
        }
    }
    pub fn poll(&mut self) -> Result<()> {
        while let Some(e) = self.handle.poll() {
            match e {
                ClientEvent::Progress { stage } => self.status = format!("Joining: {stage:?}"),
                ClientEvent::Connected { .. } => self.handle.send_reliable(HELLO.to_vec().into()),
                ClientEvent::Reliable(b) => {
                    if let Some((VERSION, id)) = decode::<(u8, u64)>(&b, 32) {
                        self.id = Some(id);
                        self.status.clear();
                    } else {
                        self.view.standings(&b);
                    }
                }
                ClientEvent::Lossy(b) => {
                    if self.id.is_some() {
                        self.view.receive_wire(&b);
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
        if self.id.is_some() {
            let lead = self.view.input_lead();
            // Fill the initial prediction lead one extra command per tick; include each
            // in the redundant packet so a late first datagram can still recover.
            if self.advanced < lead {
                let b = self.view.packet(input);
                self.handle.send_lossy(b.into());
                self.advanced += 1;
            }
            let packet = self.view.packet(input);
            if self.view.input_send_due() {
                self.handle.send_lossy(packet.into());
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
        self.refresh();
        self.rooms
            .iter()
            .find(|r| r.player_count < r.max_players)
            .map(|room| Client::from_handle(net::join_lan(&self.cfg, &self.id, room)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
