//! Keep passes on the room link: a pass join on the LAN, and the pass a Keep
//! hands back to a rider after a match.
//!
//! **Passes in LAN rooms.** Fray answers a pass (an "invite") only on a host
//! that has a rendezvous relay: the pass's admission tokens are installed
//! with the relay's tags. A LAN room has no relays, so a LAN room that holds
//! passes is opened with [`NoRelay`], a rendezvous that reaches nobody. The
//! pass's tokens are then installed, the room is still found on no relay
//! (nothing leaves the LAN), and a joiner on the same network who dials the
//! room proving the pass's admission token
//! ([`fray_net::room::derive_invite`]) is reported as
//! `Admission::Invite`, so the Keep's gate checks the pass and writes the use
//! down before the seat, as in an internet room.
//!
//! **Return pass.** At the end of a match a Keep may send a rider a pass of
//! their own: [`KEEP_PASS`] then the Keep's key and the secret. A client keeps
//! it only when the key is the one the host proved at the handshake. A
//! 0.9.56 client ignores the message (see the tests): it is not the seat
//! reply, the final frame or the lobby, and it decodes as neither a kill feed
//! nor standings. Nothing new goes from a client to a host.

use super::*;
use fray_net::relay::{AcceptFn, RendezvousRelay, TagFilter};

/// Starts the message carrying a Keep's return pass.
pub(crate) const KEEP_PASS: &[u8] = b"PECKKEP";

/// The return-pass message: [`KEEP_PASS`], the Keep's key, the secret.
pub(crate) fn keep_pass_message(host_key: &[u8; 32], secret: &[u8; 32]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(KEEP_PASS.len() + 64);
    bytes.extend_from_slice(KEEP_PASS);
    bytes.extend_from_slice(host_key);
    bytes.extend_from_slice(secret);
    bytes
}

/// The Keep's key and the secret in a return-pass message.
pub(crate) fn read_keep_pass(bytes: &[u8]) -> Option<([u8; 32], [u8; 32])> {
    let rest = bytes.strip_prefix(KEEP_PASS)?;
    if rest.len() != 64 {
        return None;
    }
    let host_key: [u8; 32] = rest[..32].try_into().ok()?;
    let secret: [u8; 32] = rest[32..].try_into().ok()?;
    Some((host_key, secret))
}

/// A rendezvous that reaches nobody: it lets a LAN room hold passes (their
/// admission tokens) without being announced anywhere.
pub struct NoRelay;

impl RendezvousRelay for NoRelay {
    fn publish(&self, _ev: &nostr::Event) -> std::result::Result<(), String> {
        Ok(())
    }
    fn subscribe(&self, _filter: TagFilter) -> std::result::Result<(), String> {
        Ok(())
    }
    fn unsubscribe(&self) -> std::result::Result<(), String> {
        Ok(())
    }
    fn try_recv(&self) -> Option<nostr::Event> {
        None
    }
    fn connected(&self) -> (usize, usize) {
        (0, 0)
    }
    fn set_accept(&self, _accept: Option<AcceptFn>) {}
}

/// The UTC day number now.
pub fn utc_day() -> u64 {
    fray_net::room::utc_today()
}

/// The days a LAN pass join tries, in order: today, and yesterday as well in
/// the first two hours of a UTC day (the host answers its own today and
/// yesterday, so a joiner whose clock is past midnight before the host's
/// still gets in).
pub fn pass_days(unix_now: u64) -> Vec<u64> {
    let day = unix_now / 86_400;
    if unix_now % 86_400 < 2 * 3600 && day > 0 {
        vec![day, day - 1]
    } else {
        vec![day]
    }
}

/// The pass's LAN admission token for UTC `day`, as hex (what a LAN dial
/// proves in its hello). Never logged.
fn pass_token(secret: &[u8; 32], day: u64) -> Option<String> {
    let admit = fray_net::room::derive_invite(&app_tag(), secret, day)
        .ok()?
        .admit;
    Some(admit.iter().map(|b| format!("{b:02x}")).collect())
}

impl Client {
    /// Join a Keep's room on this network with a pass: dial `addr` (a room
    /// heard on the LAN) proving the pass for UTC `day`. Only a host whose
    /// handshake proves `host_key` is kept: any other room is left before a
    /// seat. As [`Client::invite_as`], keep `identity` the same from one join
    /// to the next.
    pub fn invite_lan_as(
        path: &Path,
        addr: SocketAddr,
        host_key: [u8; 32],
        secret: &[u8; 32],
        day: u64,
        identity: &Identity,
    ) -> Self {
        let token = pass_token(secret, day).unwrap_or_default();
        let mut client = Self::redialled(super::reconnect::Redial {
            cfg: config(path, 16, false),
            identity: identity.clone(),
            way: super::reconnect::Way::Addr(addr, token),
        });
        client.pin = Some(host_key);
        client.status = "Looking for the Keep on this network…".into();
        client
    }
}

/// What a presence look found: whether a Keep (or a LAN room) has a room
/// open now.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Seen {
    /// It answered and has a free seat.
    Open,
    /// It answered: no seat is free.
    Full,
    /// It answered: its match is under way.
    InMatch,
    /// Nobody answered.
    NotHosting,
    /// The look couldn't finish (no relay reached, the network failed).
    Unknown,
}

/// What a [`Probe`] found, and the key the host proved (a LAN room's).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Probed {
    pub seen: Seen,
    pub host_key: Option<[u8; 32]>,
}

/// A presence look: is this Keep (or this LAN room) open, and whose is it?
///
/// **Nothing reaches a host's game.** A look goes exactly as far as a join's
/// first steps and leaves before it is seated:
/// - A Keep on the relays: the pass's offer (as [`Client::invite_as`] sends,
///   on a throwaway relay key) and the Keep's encrypted answer. The look ends
///   on the answer, before any QUIC dial, so the host never sees a peer and
///   its pass gate never runs (no use is written down). Every host since
///   0.9.55 answers offers this way.
/// - A LAN room: a dial with its beacon token (as a LAN join does), as a
///   throwaway key, ended on the host's signed welcome: the room's key is
///   then known. The joiner never sends its hello, so it never gets a seat
///   and never sends a reliable message; the host drops it as any join that
///   leaves early.
///
/// `Debug` is not derived: a look on the relays holds the pass's secret in
/// its task.
pub struct Probe {
    handle: Option<net::ClientHandle>,
    /// A look on the relays: the Keep has answered once it starts connecting.
    relays: bool,
}

impl Probe {
    /// Look for a Keep on the relays, with its pass.
    pub fn keep(path: &Path, host_key: [u8; 32], secret: &[u8; 32]) -> Probe {
        Self::keep_on(&online_config(path, 16, false), host_key, secret, None)
    }

    /// [`Probe::keep`] over `relay` (an in-memory one in tests), or over the
    /// configured relays with `None`.
    pub fn keep_on(
        cfg: &net::NetConfig,
        host_key: [u8; 32],
        secret: &[u8; 32],
        relay: Option<Box<dyn RendezvousRelay>>,
    ) -> Probe {
        let me = net::Identity::ephemeral();
        let handle = match relay {
            Some(relay) => net::join_invite_with_relay(cfg, &me, secret, host_key, relay),
            None => net::join_invite(cfg, &me, secret, host_key),
        };
        Probe {
            handle: Some(handle),
            relays: true,
        }
    }

    /// Who hosts this room on the LAN: dial it, and stop at its welcome.
    pub fn lan_room(path: &Path, room: &LanRoom) -> Probe {
        let handle = net::join_lan(&config(path, 16, false), &net::Identity::ephemeral(), room);
        Probe {
            handle: Some(handle),
            relays: false,
        }
    }

    /// The answer, once there is one; the connection is then closed.
    pub fn poll(&mut self) -> Option<Probed> {
        let handle = self.handle.as_ref()?;
        let mut found = None;
        while let Some(event) = handle.poll() {
            let seen = |seen| {
                Some(Probed {
                    seen,
                    host_key: None,
                })
            };
            found = match event {
                // An accepted answer, and it names the pass's Keep.
                ClientEvent::Progress {
                    stage: net::JoinStage::Connecting,
                } if self.relays => seen(Seen::Open),
                ClientEvent::Connected { host_pubkey, .. } => Some(Probed {
                    seen: Seen::Open,
                    host_key: Some(host_pubkey.to_bytes()),
                }),
                ClientEvent::Failed { reason, .. } => seen(match reason {
                    net::FailReason::NoAnswer => Seen::NotHosting,
                    net::FailReason::RoomFull => Seen::Full,
                    net::FailReason::RoomClosed => Seen::InMatch,
                    _ => Seen::Unknown,
                }),
                ClientEvent::Disconnected { .. } => seen(Seen::Unknown),
                _ => None,
            };
            if found.is_some() {
                break;
            }
        }
        if found.is_some() {
            self.close();
        }
        found
    }

    /// Still looking.
    pub fn busy(&self) -> bool {
        self.handle.is_some()
    }

    /// Stop now. Closing waits a moment for the link, so off this thread.
    fn close(&mut self) {
        if let Some(handle) = self.handle.take() {
            let _ = std::thread::Builder::new()
                .name("peck-probe-close".into())
                .spawn(move || handle.shutdown());
        }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        self.close();
    }
}

impl Host {
    /// An internet Keep room on `relay` (an in-memory one), for tests of
    /// what other installs see of it. It holds passes as any internet room.
    #[doc(hidden)]
    pub fn open_keep_on_relay(
        path: &Path,
        rules: Rules,
        identity: &Identity,
        relay: Box<dyn RendezvousRelay>,
    ) -> Result<Self> {
        let humans = rules.seats.saturating_sub(rules.bots).max(2);
        let mut cfg = online_config(path, humans, false);
        cfg.relays.clear();
        cfg.stun.clear();
        let info = net::RoomInfo {
            name: rules.map.title().into(),
            max_players: humans,
        };
        let handle = net::host_with_relay(&cfg, identity, info, Some(relay));
        let runner = Runner::new_optional(path, rules, 7)?;
        let mut host = Self::with_handle(rules, runner, handle, true)
            .single_match()
            .with_grid_lobby();
        host.host_key = identity.pubkey().to_bytes();
        Ok(host)
    }

    /// Send rider `id` a pass back to this Keep (its secret). `false` if no
    /// such rider is seated. The secret goes only over the encrypted link.
    pub fn send_keep_pass(&self, id: u64, secret: &[u8; 32]) -> bool {
        let Some(&peer) = self.players.get(&id) else {
            return false;
        };
        self.handle
            .send_reliable(peer, keep_pass_message(&self.host_key, secret).into());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn wait(what: &str, mut step: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !step() {
            assert!(Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    fn dir(tag: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("peck-keep-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// A LAN room that holds passes, with a gate that lets in only `allowed`.
    fn lan_keep(
        d: &Path,
        allowed: [u8; 32],
    ) -> (Host, std::sync::Arc<std::sync::Mutex<Vec<[u8; 32]>>>) {
        let rules = Rules::default();
        let runner = Runner::new_optional(d, rules, 7).unwrap();
        let identity = net::Identity::ephemeral();
        let mut host = Host::open_with_runner(d, rules, false, false, true, runner, &identity)
            .single_match()
            .with_grid_lobby();
        let asked = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
        let seen = asked.clone();
        host.set_invite_gate(Box::new(move |_, persona| {
            seen.lock().unwrap().push(persona.pubkey);
            persona.pubkey == allowed
        }));
        wait("the LAN room opens", || {
            host.poll().unwrap();
            host.handle.local_addr().is_some()
        });
        (host, asked)
    }

    fn lan_addr(host: &Host) -> SocketAddr {
        (
            std::net::Ipv4Addr::LOCALHOST,
            host.handle.local_addr().unwrap().port(),
        )
            .into()
    }

    #[test]
    fn a_pass_joins_a_lan_room_through_the_gate() {
        let d = dir("lan");
        let guest = net::Identity::ephemeral();
        let (mut host, asked) = lan_keep(&d, guest.pubkey().to_bytes());
        let secret = generate_invite_secret();
        let id = host.hold_invite(secret).unwrap();
        let host_key = host.host_key();
        let addr = lan_addr(&host);
        // Give the host task a moment to install the pass's tokens.
        for _ in 0..50 {
            host.poll().unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut client = Client::invite_lan_as(&d, addr, host_key, &secret, utc_day(), &guest);
        wait("a seat by pass on the LAN", || {
            host.poll().unwrap();
            client.poll().unwrap();
            client.id.is_some()
        });
        let rider = client.id.unwrap();
        assert_eq!(host.admitted_by(rider), Some(id), "the pass let them in");
        assert_eq!(
            asked.lock().unwrap().as_slice(),
            &[guest.pubkey().to_bytes()],
            "the gate decided"
        );

        // Someone the gate refuses never gets a seat.
        let stranger = net::Identity::ephemeral();
        let mut refused = Client::invite_lan_as(&d, addr, host_key, &secret, utc_day(), &stranger);
        let mut failed = None;
        wait("the gate turns a stranger away", || {
            host.poll().unwrap();
            if let Err(e) = refused.poll() {
                failed = Some(e.to_string());
            }
            failed.is_some()
        });
        assert!(refused.id.is_none());
        assert_eq!(asked.lock().unwrap().len(), 2);
        assert_eq!(host.riders(), 1);

        // A pass the room doesn't hold is refused by Fray before the gate.
        let mut unknown = Client::invite_lan_as(
            &d,
            addr,
            host_key,
            &generate_invite_secret(),
            utc_day(),
            &guest,
        );
        let mut failed = false;
        wait("an unknown pass is refused", || {
            host.poll().unwrap();
            failed = unknown.poll().is_err();
            failed
        });
        assert_eq!(asked.lock().unwrap().len(), 2, "the gate never saw it");
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_lan_pass_join_leaves_a_room_that_is_not_the_keep() {
        let d = dir("pin");
        let guest = net::Identity::ephemeral();
        let (mut host, _) = lan_keep(&d, guest.pubkey().to_bytes());
        let secret = generate_invite_secret();
        host.hold_invite(secret).unwrap();
        for _ in 0..50 {
            host.poll().unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut client =
            Client::invite_lan_as(&d, lan_addr(&host), [9; 32], &secret, utc_day(), &guest);
        let mut failed = None;
        wait("the wrong Keep is left", || {
            host.poll().unwrap();
            if let Err(e) = client.poll() {
                failed = Some(e.to_string());
            }
            failed.is_some()
        });
        assert!(client.id.is_none());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_return_pass_reaches_the_rider_and_names_its_keep() {
        let d = dir("return");
        let rules = Rules::default();
        let runner = Runner::new_optional(&d, rules, 7).unwrap();
        let identity = net::Identity::ephemeral();
        let mut host = Host::open_with_runner(&d, rules, false, false, false, runner, &identity)
            .single_match()
            .with_grid_lobby();
        wait("the LAN room opens", || {
            host.poll().unwrap();
            host.handle.local_addr().is_some()
        });
        let mut client = Client::dial(&d, lan_addr(&host), &host.handle.lan_token());
        wait("a seat", || {
            host.poll().unwrap();
            client.poll().unwrap();
            client.id.is_some()
        });
        let secret = [7; 32];
        assert!(host.send_keep_pass(client.id.unwrap(), &secret));
        assert!(!host.send_keep_pass(99, &secret), "no such rider");
        wait("the pass arrives", || {
            host.poll().unwrap();
            client.poll().unwrap();
            !client.keep_passes.is_empty()
        });
        assert_eq!(client.keep_passes, vec![(host.host_key(), secret)]);
        assert!(client.view.finished.is_none() && client.view.scores.is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A 0.9.56 client reads any host message that is not its seat, the
    /// final frame or the lobby as a kill feed, then as standings. The pass
    /// must be neither, so an old client drops it and plays on.
    #[test]
    fn a_0_9_56_client_ignores_a_return_pass() {
        let message = keep_pass_message(&[0xab; 32], &[0xcd; 32]);
        assert!(
            decode::<(u8, u64)>(&message, 32).is_none(),
            "not a seat reply"
        );
        assert!(!message.starts_with(FINAL_FRAME) && !message.starts_with(GRID_STATUS));
        assert!(KillFeed::read(&message).is_none(), "not a kill feed");
        assert!(
            decode::<Standings>(&message, 1024).is_none(),
            "not standings"
        );
        // And through the old client's catch-all, mid-match and after it.
        let mut view = ClientView::default();
        view.expect_rider(3);
        view.standings(&message);
        assert!(
            view.finished.is_none() && view.scores.is_empty() && view.kills.records().is_empty()
        );
        // Every secret and key: the version byte is always 'P', never VERSION.
        assert_ne!(message[0], VERSION);
        assert_eq!(read_keep_pass(&message), Some(([0xab; 32], [0xcd; 32])));
        assert_eq!(read_keep_pass(&message[..message.len() - 1]), None);
    }

    fn probed(what: &str, host: &mut Host, probe: &mut Probe) -> Probed {
        let mut found = None;
        wait(what, || {
            host.poll().unwrap();
            found = probe.poll();
            found.is_some()
        });
        found.unwrap()
    }

    /// A look on the relays ends at the Keep's answer: the host never sees a
    /// peer, so its pass gate never runs and nothing is seated. Once the room
    /// is gone, nobody answers.
    #[test]
    fn a_relay_probe_sees_an_open_keep_and_never_reaches_its_game() {
        let d = dir("probe-relay");
        let hub = fray_net::relay::FakeRelayHub::new();
        let identity = net::Identity::ephemeral();
        let mut host =
            Host::open_keep_on_relay(&d, Rules::default(), &identity, Box::new(hub.client()))
                .unwrap();
        let asked = std::sync::Arc::new(std::sync::Mutex::new(0));
        let seen = asked.clone();
        host.set_invite_gate(Box::new(move |_, _| {
            *seen.lock().unwrap() += 1;
            true
        }));
        wait("the Keep's room opens", || {
            host.poll().unwrap();
            host.room_code().is_some()
        });
        let secret = generate_invite_secret();
        host.hold_invite(secret).unwrap();
        for _ in 0..50 {
            host.poll().unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        let mut cfg = online_config(&d, 16, false);
        cfg.relays.clear();
        cfg.stun.clear();
        let key = host.host_key();
        let mut probe = Probe::keep_on(&cfg, key, &secret, Some(Box::new(hub.client())));
        let found = probed("the Keep answers", &mut host, &mut probe);
        assert_eq!(found.seen, Seen::Open);
        assert!(!probe.busy(), "the look closed itself");
        for _ in 0..300 {
            host.poll().unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(*asked.lock().unwrap(), 0, "the pass gate never ran");
        assert_eq!(host.riders(), 0);
        assert!(
            host.notices.iter().all(|n| !n.contains("joined")),
            "{:?}",
            host.notices
        );

        // Another Keep's pass, or the room closed: nobody answers.
        drop(host);
        let mut probe = Probe::keep_on(&cfg, key, &secret, Some(Box::new(hub.client())));
        let mut found = None;
        wait("no answer", || {
            found = probe.poll();
            found.is_some()
        });
        assert_eq!(found.unwrap().seen, Seen::NotHosting);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A look at a LAN room learns whose it is from the welcome and leaves
    /// before its hello: no seat, no reliable message, the room stays as it
    /// was.
    #[test]
    fn a_lan_probe_names_the_room_and_takes_no_seat() {
        let d = dir("probe-lan");
        let guest = net::Identity::ephemeral();
        let (mut host, asked) = lan_keep(&d, guest.pubkey().to_bytes());
        let room = LanRoom {
            name: "Keep".into(),
            code: host.handle.code().to_owned(),
            player_count: 0,
            max_players: 4,
            addr: lan_addr(&host),
            token: host.handle.lan_token(),
        };
        let mut probe = Probe::lan_room(&d, &room);
        let found = probed("the room's welcome", &mut host, &mut probe);
        assert_eq!(
            found,
            Probed {
                seen: Seen::Open,
                host_key: Some(host.host_key())
            }
        );
        for _ in 0..300 {
            host.poll().unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
        assert_eq!(host.riders(), 0, "never seated");
        assert!(asked.lock().unwrap().is_empty(), "no pass was shown");
        // The room still seats a real joiner.
        let mut client = Client::dial(&d, lan_addr(&host), &host.handle.lan_token());
        wait("a seat after the look", || {
            host.poll().unwrap();
            client.poll().unwrap();
            client.id.is_some()
        });
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_lan_pass_tries_yesterday_just_after_midnight() {
        assert_eq!(pass_days(10 * 86_400 + 60), vec![10, 9]);
        assert_eq!(pass_days(10 * 86_400 + 3 * 3600), vec![10]);
        let s = [1; 32];
        assert_ne!(pass_token(&s, 10), pass_token(&s, 9));
        assert_eq!(pass_token(&s, 10).unwrap().len(), 64);
    }
}
