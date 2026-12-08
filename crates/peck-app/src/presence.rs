//! Whose Keep is open now: the presence look behind My Keeps, Friends and
//! Join a match.
//!
//! While one of those pages is open, each saved Keep is looked for the way a
//! pass join ([`crate::keeps::Search`]) looks: on this network first, then
//! (when this player may go online) on the relays. A look starts at most once
//! every [`EVERY`] per Keep, its answer is kept, and everything stops when
//! the page is left ([`Presence::stop`]).
//!
//! - **This network.** The LAN beacons are heard (from the Join page's own
//!   listener when it has one). Each room heard is asked once whose it is
//!   ([`peck_session::Probe::lan_room`]): the welcome names the host's key,
//!   which is a Keep's key, and the look leaves before its hello. The
//!   beacon then gives its riders ("2/4") for as long as it is heard.
//! - **The relays.** A Keep not heard here is asked with its pass
//!   ([`peck_session::Probe::keep`]), as a join would, and the look ends at
//!   the Keep's answer, before any connection.
//!
//! Neither sends a host a message a 0.9.55 host doesn't already take from a
//! joiner, and neither takes a seat. Nothing here logs a key or a secret.

use peck_session::{Browse, LanRoom, Probe, Seen};
use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// A Keep is looked for at most this often.
pub const EVERY: Duration = Duration::from_secs(20);
/// An answer older than this is still shown, but Join is offered anyway.
pub const STALE: Duration = Duration::from_secs(60);
/// The LAN is listened to this long before the first look.
const LISTEN: Duration = crate::keeps::LAN_LISTEN;
/// A look waits at most this long for LAN rooms still being asked whose
/// they are.
const NAMING: Duration = Duration::from_secs(3);
/// Rooms named, kept across pages (by address and code).
const NAMED_MAX: usize = 64;

/// What a Keep's row says.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Status {
    /// Not looked for yet.
    Checking,
    /// A room is open: riders and seats when heard on this network.
    Open(Option<(u8, u8)>),
    /// Open, every seat taken.
    Full(Option<(u8, u8)>),
    /// Its match is under way.
    InMatch,
    NotHosting,
    /// Only this network could be looked at (not online), and it isn't here.
    NotHere,
    /// The look couldn't finish.
    Unknown,
}

impl Status {
    pub fn open(self) -> bool {
        matches!(self, Status::Open(_))
    }
}

/// A Keep's status as shown: `stale` when the answer is old or missing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Shown {
    pub status: Status,
    pub stale: bool,
}

impl Shown {
    /// The row's words: "Open now · 2/4 riders", "Not hosting".
    pub fn text(&self) -> String {
        let riders = |r: Option<(u8, u8)>| match r {
            Some((n, of)) => format!(" · {n}/{of} riders"),
            None => String::new(),
        };
        let text = match self.status {
            Status::Checking => return "Checking…".into(),
            Status::Open(r) => format!("Open now{}", riders(r)),
            Status::Full(r) => format!("Full{}", riders(r)),
            Status::InMatch => "In a match".into(),
            Status::NotHosting => "Not hosting".into(),
            Status::NotHere => "Not on this network".into(),
            Status::Unknown => return "Couldn't check".into(),
        };
        if self.stale {
            format!("{text} (a while ago)")
        } else {
            text
        }
    }

    /// Join is offered: an open room, or an answer too old (or missing) to
    /// trust, which the player may try anyway.
    pub fn joinable(&self) -> bool {
        self.status.open()
            || self.stale
            || matches!(self.status, Status::Checking | Status::Unknown)
    }
}

/// One saved Keep's looks.
struct Keep {
    status: Status,
    /// When the last answer came.
    answered: Option<Instant>,
    /// When the last look started: the rate limit.
    started: Option<Instant>,
    /// The look under way.
    look: Option<Look>,
    /// Looks started (for the tests).
    looks: u32,
}

struct Look {
    since: Instant,
    relays: Option<Box<dyn Ask>>,
}

/// A room heard on this network, and whose it is once asked.
struct Room {
    room: LanRoom,
    asking: Option<Probe>,
    /// When it was last asked, so a room that won't say is asked again only
    /// every [`EVERY`].
    asked: Option<Instant>,
}

/// A look under way on the relays.
pub trait Ask: Send {
    /// What it found, once it has.
    fn poll(&mut self) -> Option<Seen>;
}

impl Ask for Probe {
    fn poll(&mut self) -> Option<Seen> {
        Probe::poll(self).map(|p| p.seen)
    }
}

/// Makes the relay look for a Keep (tests swap in an in-memory relay).
pub type RelayLook = Box<dyn FnMut([u8; 32], &[u8; 32]) -> Box<dyn Ask> + Send>;

pub struct Presence {
    dir: PathBuf,
    /// Our own LAN listener, when the page has none to share.
    browse: Option<Browse>,
    listening: Option<Instant>,
    rooms: HashMap<(SocketAddr, String), Room>,
    /// Whose each room is, by address and code: kept across pages.
    named: HashMap<(SocketAddr, String), [u8; 32]>,
    keeps: HashMap<[u8; 32], Keep>,
    relay_look: Option<RelayLook>,
    active: bool,
}

impl Presence {
    pub fn new(dir: &Path) -> Presence {
        Presence {
            dir: dir.to_owned(),
            browse: None,
            listening: None,
            rooms: HashMap::new(),
            named: HashMap::new(),
            keeps: HashMap::new(),
            relay_look: None,
            active: false,
        }
    }

    /// Look on the relays with `look` instead of the configured relays.
    pub fn with_relay_look(mut self, look: RelayLook) -> Presence {
        self.relay_look = Some(look);
        self
    }

    /// A page that shows presence is open.
    pub fn active(&self) -> bool {
        self.active
    }

    /// One frame on a page that shows presence. `keeps`: each saved Keep's
    /// key and pass; `relays`: this player may go online; `lan`: the rooms
    /// the page already hears (the Join page), else this listens itself.
    pub fn tick(
        &mut self,
        now: Instant,
        keeps: &[([u8; 32], [u8; 32])],
        relays: bool,
        lan: Option<&[LanRoom]>,
    ) {
        if !self.active {
            self.active = true;
            self.listening = None;
        }
        let heard: Vec<LanRoom> = match lan {
            Some(rooms) => {
                self.browse = None;
                rooms.to_vec()
            }
            None => {
                if self.browse.is_none() {
                    self.browse = Browse::new(&self.dir).ok();
                }
                match &mut self.browse {
                    Some(b) => {
                        b.refresh();
                        b.rooms.clone()
                    }
                    None => Vec::new(),
                }
            }
        };
        let listening = *self.listening.get_or_insert(now);
        self.hear(now, heard);
        self.keeps
            .retain(|k, _| keeps.iter().any(|(key, _)| key == k));
        let naming = self.rooms.values().any(|r| r.asking.is_some());
        for (key, secret) in keeps {
            let keep = self.keeps.entry(*key).or_insert(Keep {
                status: Status::Checking,
                answered: None,
                started: None,
                look: None,
                looks: 0,
            });
            let here = self
                .rooms
                .iter()
                .find(|(id, _)| self.named.get(*id) == Some(key))
                .map(|(_, r)| (r.room.player_count, r.room.max_players));
            // Its room heard on this network (each room is asked whose it is
            // once, not each Keep): open now, whenever the look is, and its
            // beacon keeps the riders current.
            if let Some((n, of)) = here {
                keep.status = lan_status(n, of);
                keep.answered = Some(now);
            }
            let due = keep.look.is_none()
                && keep
                    .started
                    .is_none_or(|t| now.saturating_duration_since(t) >= EVERY)
                && now.saturating_duration_since(listening) >= LISTEN;
            if due {
                keep.started = Some(now);
                keep.looks += 1;
                keep.look = Some(Look {
                    since: now,
                    relays: None,
                });
            }
            let Some(look) = &mut keep.look else { continue };
            match &mut look.relays {
                None => {
                    if naming && now.saturating_duration_since(look.since) < NAMING {
                        continue;
                    }
                    if let Some((n, of)) = here {
                        keep.status = lan_status(n, of);
                        keep.answered = Some(now);
                        keep.look = None;
                    } else if relays {
                        look.relays = Some(match &mut self.relay_look {
                            Some(make) => make(*key, secret),
                            None => Box::new(Probe::keep(&self.dir, *key, secret)),
                        });
                    } else {
                        keep.status = Status::NotHere;
                        keep.answered = Some(now);
                        keep.look = None;
                    }
                }
                Some(probe) => {
                    if let Some(seen) = probe.poll() {
                        // A room heard here meanwhile says more (its riders).
                        if here.is_none() {
                            keep.status = match seen {
                                Seen::Open => Status::Open(None),
                                Seen::Full => Status::Full(None),
                                Seen::InMatch => Status::InMatch,
                                Seen::NotHosting => Status::NotHosting,
                                Seen::Unknown => Status::Unknown,
                            };
                            keep.answered = Some(now);
                        }
                        keep.look = None;
                    }
                }
            }
        }
    }

    /// The rooms heard this frame: ask each new one whose it is.
    fn hear(&mut self, now: Instant, heard: Vec<LanRoom>) {
        self.rooms
            .retain(|id, _| heard.iter().any(|r| (r.addr, r.code.clone()) == *id));
        for room in heard {
            let id = (room.addr, room.code.clone());
            let r = self.rooms.entry(id.clone()).or_insert(Room {
                room: room.clone(),
                asking: None,
                asked: None,
            });
            r.room = room;
            if let Some(probe) = &mut r.asking {
                if let Some(found) = probe.poll() {
                    r.asking = None;
                    if let Some(key) = found.host_key {
                        if self.named.len() >= NAMED_MAX {
                            self.named.clear();
                        }
                        self.named.insert(id.clone(), key);
                    }
                }
            }
            let full = r.room.player_count >= r.room.max_players;
            if !self.named.contains_key(&id)
                && r.asking.is_none()
                && !full
                && r.asked
                    .is_none_or(|t| now.saturating_duration_since(t) >= EVERY)
            {
                r.asked = Some(now);
                r.asking = Some(Probe::lan_room(&self.dir, &r.room));
            }
        }
    }

    /// Left the page: stop listening and looking. The answers stay, and so
    /// does the rate limit.
    pub fn stop(&mut self) {
        self.active = false;
        self.browse = None;
        self.listening = None;
        self.rooms.clear();
        for keep in self.keeps.values_mut() {
            keep.look = None;
        }
    }

    /// A Keep's status now.
    pub fn shown(&self, key: &[u8; 32], now: Instant) -> Shown {
        match self.keeps.get(key) {
            Some(k) => Shown {
                status: k.status,
                stale: k
                    .answered
                    .is_none_or(|t| now.saturating_duration_since(t) > STALE),
            },
            None => Shown {
                status: Status::Checking,
                stale: true,
            },
        }
    }

    /// The rooms on this network whose host is known: (key, room).
    pub fn lan_rooms(&self) -> Vec<([u8; 32], LanRoom)> {
        let mut out: Vec<_> = self
            .rooms
            .iter()
            .filter_map(|(id, r)| self.named.get(id).map(|k| (*k, r.room.clone())))
            .collect();
        out.sort_by(|a, b| a.1.name.cmp(&b.1.name).then(a.1.addr.cmp(&b.1.addr)));
        out
    }

    /// Looks started for this Keep so far.
    pub fn looks(&self, key: &[u8; 32]) -> u32 {
        self.keeps.get(key).map_or(0, |k| k.looks)
    }

    /// A look is under way for this Keep.
    pub fn looking(&self, key: &[u8; 32]) -> bool {
        self.keeps.get(key).is_some_and(|k| k.look.is_some())
    }
}

fn lan_status(n: u8, of: u8) -> Status {
    if n >= of {
        Status::Full(Some((n, of)))
    } else {
        Status::Open(Some((n, of)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{Host, Rules};

    fn dir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("peck-presence-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// Tick with the clock `skew` ahead of now, until `done`.
    fn until(
        what: &str,
        p: &mut Presence,
        host: &mut Option<Host>,
        keeps: &[([u8; 32], [u8; 32])],
        relays: bool,
        skew: Duration,
        mut done: impl FnMut(&Presence, Instant) -> bool,
    ) {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            if let Some(h) = host {
                h.poll().unwrap();
            }
            let now = Instant::now() + skew;
            p.tick(now, keeps, relays, None);
            if done(p, now) {
                return;
            }
            assert!(Instant::now() < deadline, "timed out: {what}");
            std::thread::sleep(Duration::from_millis(5));
        }
    }

    fn settle(host: &mut Host) {
        for _ in 0..50 {
            host.poll().unwrap();
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// An internet Keep on an in-memory relay: My Keeps reads "Open now"
    /// within one look, and "Not hosting" one look after the host closes.
    #[test]
    fn an_internet_keep_reads_open_now_then_not_hosting() {
        let d = dir("relay");
        let hub = fray_net::relay::FakeRelayHub::new();
        let identity = fray_net::Identity::ephemeral();
        let mut host =
            Host::open_keep_on_relay(&d, Rules::default(), &identity, Box::new(hub.client()))
                .unwrap();
        host.set_invite_gate(Box::new(|_, _| true));
        let secret = peck_session::generate_invite_secret();
        let deadline = Instant::now() + Duration::from_secs(10);
        while host.room_code().is_none() {
            host.poll().unwrap();
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        host.hold_invite(secret).unwrap();
        settle(&mut host);
        let key = host.host_key();
        let keeps = [(key, secret)];
        let (cfg_dir, relay_hub) = (d.clone(), hub.clone());
        let mut p = Presence::new(&d).with_relay_look(Box::new(move |k, s| {
            let mut cfg = peck_session::online_config(&cfg_dir, 16, false);
            cfg.relays.clear();
            cfg.stun.clear();
            Box::new(Probe::keep_on(
                &cfg,
                k,
                s,
                Some(Box::new(relay_hub.client())),
            ))
        }));
        assert_eq!(p.shown(&key, Instant::now()).text(), "Checking…");
        let mut host = Some(host);
        until(
            "Open now",
            &mut p,
            &mut host,
            &keeps,
            true,
            Duration::ZERO,
            |p, now| p.shown(&key, now).status != Status::Checking,
        );
        let shown = p.shown(&key, Instant::now());
        assert_eq!(shown.text(), "Open now");
        assert!(shown.joinable());
        assert_eq!(p.looks(&key), 1, "one look");

        // The host closes. The next look, 20 s on, finds nobody.
        drop(host.take());
        let skew = EVERY + Duration::from_millis(10);
        until(
            "Not hosting",
            &mut p,
            &mut None,
            &keeps,
            true,
            skew,
            |p, now| p.shown(&key, now).status != Status::Open(None),
        );
        let shown = p.shown(&key, Instant::now() + skew);
        assert_eq!(shown.text(), "Not hosting");
        assert!(!shown.joinable(), "Join waits for an open room");
        assert_eq!(p.looks(&key), 2);
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A LAN Keep on this machine: "Open now · n/m riders" from its
    /// beacon within one look, "Not hosting on this network" after it closes.
    #[test]
    fn a_lan_keep_reads_open_now_then_not_here() {
        let d = dir("lan");
        let identity = fray_net::Identity::ephemeral();
        let mut host =
            Host::open_desktop_keep(&d, Rules::default(), 7, false, Some(identity), true).unwrap();
        let key = host.host_key();
        let secret = peck_session::generate_invite_secret();
        host.set_invite_gate(Box::new(|_, _| true));
        host.hold_invite(secret).unwrap();
        settle(&mut host);
        let keeps = [(key, secret)];
        let mut p = Presence::new(&d);
        let mut host = Some(host);
        until(
            "Open now on the LAN",
            &mut p,
            &mut host,
            &keeps,
            false,
            Duration::ZERO,
            |p, now| p.shown(&key, now).status.open(),
        );
        let shown = p.shown(&key, Instant::now());
        assert!(
            shown.text().starts_with("Open now · 0/"),
            "{}",
            shown.text()
        );
        assert_eq!(p.looks(&key), 1);
        assert!(
            p.lan_rooms().iter().any(|(k, _)| *k == key),
            "the room is named"
        );
        assert_eq!(host.as_ref().unwrap().riders(), 0, "the look took no seat");

        drop(host.take());
        // The beacon goes quiet (5 s): no look meanwhile, the row stays.
        until(
            "the beacon goes quiet",
            &mut p,
            &mut None,
            &keeps,
            false,
            Duration::ZERO,
            |p, _| !p.lan_rooms().iter().any(|(k, _)| *k == key),
        );
        assert_eq!(p.looks(&key), 1);
        // The next look, 20 s after the last, finds nothing.
        let skew = EVERY + Duration::from_millis(10);
        until(
            "not on this network",
            &mut p,
            &mut None,
            &keeps,
            false,
            skew,
            |p, now| !p.shown(&key, now).status.open() && !p.looking(&key),
        );
        assert_eq!(
            p.shown(&key, Instant::now() + skew).text(),
            "Not on this network"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    /// At most one look per Keep every 20 s, whatever the frame rate, and
    /// none once the page is left.
    #[test]
    fn a_keep_is_looked_for_at_most_every_20_s_and_not_off_the_page() {
        use std::sync::Arc;
        use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
        /// Answers "not hosting" on its second poll, or never; counts polls.
        struct Stub(u32, bool, Arc<AtomicU32>);
        impl Ask for Stub {
            fn poll(&mut self) -> Option<Seen> {
                self.2.fetch_add(1, SeqCst);
                self.0 += 1;
                (self.1 && self.0 >= 2).then_some(Seen::NotHosting)
            }
        }
        let d = dir("rate");
        let made = Arc::new(AtomicU32::new(0));
        let polls = Arc::new(AtomicU32::new(0));
        let (count, polled) = (made.clone(), polls.clone());
        let silent = [5; 32];
        let mut p = Presence::new(&d).with_relay_look(Box::new(move |k, _| {
            count.fetch_add(1, SeqCst);
            Box::new(Stub(0, k != silent, polled.clone()))
        }));
        let a = ([1; 32], [2; 32]);
        let b = ([3; 32], [4; 32]);
        let c = (silent, [6; 32]);
        let keeps = [a, b, c];
        let start = Instant::now();
        let lan: &[LanRoom] = &[];
        let at = |ms: u64| start + Duration::from_millis(ms);
        // A minute of frames at 60 Hz: looks start at 1.3 s (the LAN heard
        // first), 21.3 s and 41.3 s.
        for frame in 0..3600u64 {
            p.tick(at(frame * 1000 / 60), &keeps, true, Some(lan));
        }
        assert_eq!((p.looks(&a.0), p.looks(&b.0)), (3, 3), "one look per 20 s");
        assert_eq!(p.shown(&a.0, at(60_000)).text(), "Not hosting");
        // A look that never answers is never doubled.
        assert_eq!(p.looks(&c.0), 1);
        assert!(p.looking(&c.0));
        assert_eq!(made.load(SeqCst), 7);

        // Leaving the page stops the look under way; nothing more is asked
        // while away.
        p.stop();
        assert!(!p.active() && !p.looking(&c.0));
        let (asked, polled) = (made.load(SeqCst), polls.load(SeqCst));
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!((made.load(SeqCst), polls.load(SeqCst)), (asked, polled));

        // Back on the page at 61 s: a's last look was at 41.3 s and the LAN
        // is heard again first, so the next look waits until 62.3 s.
        p.tick(at(61_000), &keeps, true, Some(lan));
        p.tick(at(62_000), &keeps, true, Some(lan));
        assert_eq!(p.looks(&a.0), 3);
        p.tick(at(62_400), &keeps, true, Some(lan));
        assert_eq!((p.looks(&a.0), p.looks(&c.0)), (4, 2));
        let _ = std::fs::remove_dir_all(&d);
    }
}
