//! Public rooms: an internet room its host chose to list, and the list a
//! joiner sees.
//!
//! **The event.** A listing is a Nostr event of kind [`KIND`] (30912), an
//! addressable ("parameterized replaceable", NIP-01) kind, so a relay keeps
//! only the newest listing per room and hands it to a joiner who opens the
//! page after it went out. It is short-lived three ways: it carries a NIP-40
//! `expiration` tag [`LIFETIME`] after it was made (relays that know NIP-40
//! drop it then), a reader ignores it after that whatever the tag says, and
//! the host replaces it with a fresh one every [`REFRESH`]. When the room
//! closes, fills, or the host turns listing off, the host replaces it with a
//! `closed` listing (no code, no details) and asks relays to delete it
//! (NIP-09, kind 5, by its `a` address).
//!
//! ```text
//! kind 30912, content ""
//! ["d", "<16 random hex: this room's listing>"]
//! ["t", "pecking-order-public-rooms"]
//! ["expiration", "<created_at + 90>"]
//! ["alt", "Pecking Order public room"]
//! ["status", "open" | "closed"]
//! open only:
//! ["code", "KMTRWX"]            the room code: what a join by code takes
//! ["arena", "The Coop"]
//! ["mode", "Speed kills"]
//! ["seats", "<riders>", "<seats>"]
//! ["build", "0.9.59"]
//! ["rules", "60"]               the rules VERSION; older versions are hidden
//! ```
//!
//! A listing for newer rules can't be joined (its code is salted with the
//! newer app tag), but it is kept, without its code, as a [`NewerRoom`]: Join
//! a match shows it greyed, "needs 0.9.60", and the game learns a newer build
//! is out.
//!
//! **What it shares.** Only what a room code already gives anyone who has it,
//! plus the arena, the mode, the riders and the build. It is signed by a
//! throwaway key made for this room's listing, never the host's own key, a
//! Keep's key or a persona, so it doesn't say who hosts. It names no address:
//! a joiner takes the code and joins by code, the path every build since
//! 0.9.51 has, and Fray's encrypted rendezvous does the rest.
//!
//! **Wire.** Nothing here touches the game link: no new message goes between
//! a host and a rider, and the rules VERSION is unchanged. A listing goes only
//! to the relays this player already uses (relays.txt, `PECK_RELAYS` or the
//! defaults), less any the player's last relay test found refusing kind
//! 30912, with Fray's fallback relays off. Nothing here logs a key.

use super::*;
use fray_net::relay::{MultiRelay, RendezvousRelay, TagFilter};
use nostr::{Event, EventBuilder, Keys, Kind, Tag, Timestamp};
use std::collections::HashMap;

/// The listing's event kind: addressable (30000–39999), Pecking Order's own.
pub const KIND: u16 = 30912;
/// The `t` tag every listing carries: what a joiner subscribes to.
pub const TOPIC: &str = "pecking-order-public-rooms";
/// A listed room is listed again this often.
pub const REFRESH: Duration = Duration::from_secs(30);
/// Seconds a listing is good for after it was made.
pub const LIFETIME: u64 = 90;
/// A listing made further ahead of this clock than this is ignored.
const CLOCK_LEAD: u64 = 120;
/// A changed listing (a rider came or went) goes out at most this often.
const CHANGE_GAP: Duration = Duration::from_secs(2);
/// Most rooms one list keeps.
const MAX_ROOMS: usize = 64;
/// Longest arena, mode or build carried.
const MAX_TEXT: usize = 40;
/// How long a closed room's relays are kept open to send its retraction.
const RETRACT_GRACE: Duration = Duration::from_secs(3);

/// What a listing says about a room.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RoomAd {
    pub arena: String,
    pub mode: String,
    /// Riders seated now.
    pub riders: u8,
    /// Seats for people.
    pub seats: u8,
    /// The host's build, as `0.9.59`.
    pub build: String,
    /// The host's rules VERSION.
    pub rules: u8,
    /// The room code.
    pub code: String,
}

impl RoomAd {
    /// The row a joiner sees: "The Coop · 1/16 · Speed kills".
    pub fn row(&self) -> String {
        format!(
            "{} · {}/{} · {}",
            self.arena, self.riders, self.seats, self.mode
        )
    }
    pub fn full(&self) -> bool {
        self.riders >= self.seats
    }
}

/// The mode a listing names: "Speed kills" for the standard rules.
pub fn mode_label(rules: &Rules) -> &'static str {
    match rules.mode {
        Mode::Teams => "Team Frag",
        Mode::Cake => "King of the Cake",
        Mode::FreeForAll if rules.twists.standard() => "Speed kills",
        Mode::FreeForAll => "House rules",
    }
}

/// This build, as a listing names it.
pub fn build() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

impl Host {
    /// What a public listing of this room would say now: `None` for a LAN
    /// room, before the code is live, and once the match has finished.
    pub fn public_ad(&self) -> Option<RoomAd> {
        let code = self.room_code()?;
        if self.finished() {
            return None;
        }
        Some(RoomAd {
            arena: self.rules.map.title().into(),
            mode: mode_label(&self.rules).into(),
            riders: u8::try_from(self.players.len()).unwrap_or(u8::MAX),
            seats: self.shown_seats(),
            build: build().into(),
            rules: VERSION,
            code: code.to_owned(),
        })
    }
}

fn tag(parts: &[&str]) -> Result<Tag> {
    Tag::parse(parts.iter().copied()).map_err(|e| e.to_string().into())
}

fn base(d: &str, created: u64, status: &str) -> Result<Vec<Tag>> {
    Ok(vec![
        tag(&["d", d])?,
        tag(&["t", TOPIC])?,
        Tag::expiration(Timestamp::from(created + LIFETIME)),
        tag(&["alt", "Pecking Order public room"])?,
        tag(&["status", status])?,
    ])
}

fn sign(keys: &Keys, kind: u16, tags: Vec<Tag>, created: u64) -> Result<Event> {
    EventBuilder::new(Kind::Custom(kind), "")
        .tags(tags)
        .custom_created_at(Timestamp::from(created))
        .sign_with_keys(keys)
        .map_err(|e| e.to_string().into())
}

/// A listing of `ad`, made at `created` (unix seconds).
pub fn ad_event(keys: &Keys, d: &str, ad: &RoomAd, created: u64) -> Result<Event> {
    let mut tags = base(d, created, "open")?;
    tags.push(tag(&["code", &ad.code])?);
    tags.push(tag(&["arena", &ad.arena])?);
    tags.push(tag(&["mode", &ad.mode])?);
    tags.push(tag(&[
        "seats",
        &ad.riders.to_string(),
        &ad.seats.to_string(),
    ])?);
    tags.push(tag(&["build", &ad.build])?);
    tags.push(tag(&["rules", &ad.rules.to_string()])?);
    sign(keys, KIND, tags, created)
}

/// The listing that replaces an open one when the room closes or fills.
pub fn closed_event(keys: &Keys, d: &str, created: u64) -> Result<Event> {
    sign(keys, KIND, base(d, created, "closed")?, created)
}

/// A NIP-09 request to delete the listing at `d`.
fn deletion_event(keys: &Keys, d: &str, created: u64) -> Result<Event> {
    let address = format!("{KIND}:{}:{d}", keys.public_key().to_hex());
    sign(
        keys,
        5,
        vec![tag(&["a", &address])?, tag(&["k", &KIND.to_string()])?],
        created,
    )
}

/// A listed room on newer rules: shown, not joinable. It carries no code.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NewerRoom {
    pub arena: String,
    pub mode: String,
    /// The host's build, as `0.9.60`: what a joiner would need.
    pub build: String,
}

impl NewerRoom {
    /// The row Join a match shows: "Red Gorge · Speed kills · needs 0.9.60".
    pub fn row(&self) -> String {
        format!("{} · {} · needs {}", self.arena, self.mode, self.build)
    }
}

/// A build named the way releases are: three numbers, as `0.9.60`.
fn release_build(text: &str) -> bool {
    let parts: Vec<&str> = text.split('.').collect();
    parts.len() == 3
        && parts
            .iter()
            .all(|p| !p.is_empty() && p.len() <= 4 && p.bytes().all(|b| b.is_ascii_digit()))
}

/// One listing as read.
#[derive(Clone, Debug, PartialEq, Eq)]
enum Heard {
    Open(RoomAd),
    /// Open, on newer rules than these.
    Newer(NewerRoom),
    Closed,
}

/// Text a listing carries, if it is short and plain.
fn plain(text: &str) -> Option<String> {
    let text = text.trim();
    (!text.is_empty() && text.chars().count() <= MAX_TEXT && !text.chars().any(char::is_control))
        .then(|| text.to_owned())
}

/// The listing in `ev`, if it is one, signed, current at `now`, and for these
/// rules. Its `(address, created, expires)` too.
fn read(ev: &Event, now: u64) -> Option<((nostr::PublicKey, String), u64, u64, Heard)> {
    if ev.kind != Kind::Custom(KIND) {
        return None;
    }
    let value = |name: &str| -> Option<&[String]> {
        ev.tags
            .iter()
            .map(Tag::as_slice)
            .find(|t| t.first().is_some_and(|n| n == name))
            .map(|t| &t[1..])
    };
    let first = |name: &str| value(name).and_then(|v| v.first()).map(String::as_str);
    if first("t") != Some(TOPIC) {
        return None;
    }
    let d = first("d").filter(|d| !d.is_empty() && d.len() <= 64)?;
    let created = ev.created_at.as_secs();
    let expires = first("expiration")
        .and_then(|e| e.parse::<u64>().ok())?
        .min(created.saturating_add(LIFETIME));
    if expires <= now || created > now.saturating_add(CLOCK_LEAD) {
        return None;
    }
    let heard = match first("status")? {
        "closed" => Heard::Closed,
        "open" => {
            let rules = first("rules")?.parse::<u8>().ok()?;
            if rules > VERSION {
                let build = plain(first("build")?)?;
                if !release_build(&build) {
                    return None;
                }
                let newer = Heard::Newer(NewerRoom {
                    arena: plain(first("arena")?)?,
                    mode: plain(first("mode")?)?,
                    build,
                });
                ev.verify().ok()?;
                return Some(((ev.pubkey, d.to_owned()), created, expires, newer));
            }
            if rules != VERSION {
                return None;
            }
            let seats = value("seats")?;
            let riders = seats.first()?.parse::<u8>().ok()?;
            let of = seats.get(1)?.parse::<u8>().ok()?;
            if of == 0 || riders > of {
                return None;
            }
            let code = first("code")?;
            if room_code(code).as_deref() != Some(code) {
                return None;
            }
            Heard::Open(RoomAd {
                arena: plain(first("arena")?)?,
                mode: plain(first("mode")?)?,
                riders,
                seats: of,
                build: plain(first("build")?)?,
                rules,
                code: code.to_owned(),
            })
        }
        _ => return None,
    };
    ev.verify().ok()?;
    Some(((ev.pubkey, d.to_owned()), created, expires, heard))
}

/// The relays this player uses, with Fray's own fallback off: a listing goes
/// only where the player said, less any relay the player's last relay test
/// found refusing listings ([`relays_for`]).
fn configured(path: &Path) -> Box<dyn RendezvousRelay> {
    Box::new(MultiRelay::start_in(
        fray_relays::RelayPool::global(),
        relays_for(path, KIND),
        false,
    ))
}

/// Whether a room is listed now, for the host's page.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Listed {
    /// Listing is off.
    #[default]
    Off,
    /// On, and the room is listed.
    Listed,
    /// On, but every seat is taken: listed again when one frees up.
    Full,
    /// On, but there is nothing to list yet (the code isn't live) or any
    /// more (the match has finished).
    Waiting,
}

/// A host's listing: made, refreshed and retracted.
pub struct Lister {
    relay: Option<Box<dyn RendezvousRelay>>,
    keys: Keys,
    d: String,
    /// When the last listing went out, its time, and what it said (`None`:
    /// the closed one).
    last: Option<(Instant, u64, Option<RoomAd>)>,
    state: Listed,
}

impl Lister {
    /// List on `relay` (an in-memory one in tests).
    pub fn new(relay: Box<dyn RendezvousRelay>) -> Lister {
        let keys = Keys::generate();
        // A second throwaway key's bytes name the listing, so its address
        // says nothing of the signing key's secret.
        let d: String = Keys::generate().secret_key().as_secret_bytes()[..8]
            .iter()
            .map(|b| format!("{b:02x}"))
            .collect();
        Lister {
            relay: Some(relay),
            keys,
            d,
            last: None,
            state: Listed::Waiting,
        }
    }
    /// List on this player's relays.
    pub fn on_relays(path: &Path) -> Lister {
        Lister::new(configured(path))
    }

    /// Keep the listing in step with `ad` (`None`: nothing to list). Call it
    /// often; it publishes only when something changed or [`REFRESH`] is up.
    pub fn tick(&mut self, now: Instant, unix: u64, ad: Option<&RoomAd>) {
        let want = ad.filter(|a| !a.full());
        self.state = match ad {
            None => Listed::Waiting,
            Some(a) if a.full() => Listed::Full,
            Some(_) => Listed::Listed,
        };
        let listed = matches!(&self.last, Some((_, _, Some(_))));
        match want {
            Some(ad) => {
                let due = match &self.last {
                    Some((at, _, Some(sent))) if sent == ad => now.duration_since(*at) >= REFRESH,
                    Some((at, _, _)) => !listed || now.duration_since(*at) >= CHANGE_GAP,
                    None => true,
                };
                if due {
                    let created = self.next_time(unix);
                    if let Ok(ev) = ad_event(&self.keys, &self.d, ad, created) {
                        self.publish(&ev);
                        self.last = Some((now, created, Some(ad.clone())));
                    }
                }
            }
            None if listed => self.retract(now, unix),
            None => {}
        }
    }

    /// Listing turned off, or the room is gone: replace the listing with a
    /// closed one and ask the relays to delete it.
    pub fn retract(&mut self, now: Instant, unix: u64) {
        if !matches!(&self.last, Some((_, _, Some(_)))) {
            return;
        }
        let created = self.next_time(unix);
        if let Ok(ev) = closed_event(&self.keys, &self.d, created) {
            self.publish(&ev);
        }
        if let Ok(ev) = deletion_event(&self.keys, &self.d, created) {
            self.publish(&ev);
        }
        self.last = Some((now, created, None));
    }

    /// A newer listing replaces an older one only if it is later: never two
    /// in one second.
    fn next_time(&self, unix: u64) -> u64 {
        match &self.last {
            Some((_, t, _)) => unix.max(t + 1),
            None => unix,
        }
    }

    fn publish(&self, ev: &Event) {
        if let Some(relay) = &self.relay
            && let Err(e) = relay.publish(ev)
        {
            eprintln!("public rooms: couldn't list the room: {e}");
        }
    }

    pub fn state(&self) -> Listed {
        self.state
    }
    /// `(connected, configured)` relays.
    pub fn relays(&self) -> (usize, usize) {
        self.relay.as_ref().map_or((0, 0), |r| r.connected())
    }
}

impl Drop for Lister {
    /// A listed room going away takes its listing with it. The relays stay
    /// open a moment so the retraction gets out; the listing's expiry covers
    /// a retraction that doesn't.
    fn drop(&mut self) {
        let listed = matches!(&self.last, Some((_, _, Some(_))));
        if listed {
            let unix = std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map_or(0, |d| d.as_secs());
            self.retract(Instant::now(), unix);
            if let Some(relay) = self.relay.take() {
                let _ = std::thread::Builder::new()
                    .name("public-retract".into())
                    .spawn(move || {
                        std::thread::sleep(RETRACT_GRACE);
                        drop(relay);
                    });
            }
        }
    }
}

/// A public room as a joiner sees it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PublicRoom {
    pub ad: RoomAd,
    /// When its listing was made, and when it runs out (unix seconds).
    pub created: u64,
    pub expires: u64,
}

struct Entry {
    created: u64,
    expires: u64,
    heard: Heard,
}

/// The public rooms: a standing subscription to the listings, on this
/// player's relays.
pub struct Browser {
    relay: Box<dyn RendezvousRelay>,
    rooms: HashMap<(nostr::PublicKey, String), Entry>,
}

impl Browser {
    /// Listen on `relay` (an in-memory one in tests).
    pub fn new(relay: Box<dyn RendezvousRelay>) -> Browser {
        relay.set_accept(Some(std::sync::Arc::new(|ev: &Event| {
            ev.kind == Kind::Custom(KIND)
        })));
        if let Err(e) = relay.subscribe(TagFilter::one(KIND, 't', TOPIC)) {
            eprintln!("public rooms: couldn't listen: {e}");
        }
        Browser {
            relay,
            rooms: HashMap::new(),
        }
    }
    /// Listen on this player's relays.
    pub fn on_relays(path: &Path) -> Browser {
        Browser::new(configured(path))
    }

    /// Take in what the relays brought; forget what has run out by `unix`.
    pub fn poll(&mut self, unix: u64) {
        for _ in 0..fray_net::relay::EVENT_QUEUE {
            let Some(ev) = self.relay.try_recv() else {
                break;
            };
            let Some((address, created, expires, heard)) = read(&ev, unix) else {
                continue;
            };
            let room = self.rooms.len() < MAX_ROOMS;
            match self.rooms.get_mut(&address) {
                Some(e) if e.created >= created => {}
                Some(e) => {
                    *e = Entry {
                        created,
                        expires,
                        heard,
                    }
                }
                None if room => {
                    self.rooms.insert(
                        address,
                        Entry {
                            created,
                            expires,
                            heard,
                        },
                    );
                }
                None => {}
            }
        }
        // A closed listing is kept until it runs out, so a late copy of the
        // open one it replaced can't bring the room back.
        self.rooms.retain(|_, e| e.expires > unix);
    }

    /// The rooms open to join at `unix`, fullest first.
    pub fn rooms(&self, unix: u64) -> Vec<PublicRoom> {
        let mut out: Vec<PublicRoom> = self
            .rooms
            .values()
            .filter(|e| e.expires > unix)
            .filter_map(|e| match &e.heard {
                Heard::Open(ad) if !ad.full() => Some(PublicRoom {
                    ad: ad.clone(),
                    created: e.created,
                    expires: e.expires,
                }),
                _ => None,
            })
            .collect();
        out.sort_by(|a, b| {
            b.ad.riders
                .cmp(&a.ad.riders)
                .then((a.ad.seats - a.ad.riders).cmp(&(b.ad.seats - b.ad.riders)))
                .then(b.created.cmp(&a.created))
                .then(a.ad.code.cmp(&b.ad.code))
        });
        out
    }

    /// Rooms listed on newer rules at `unix`: shown greyed, never joined.
    /// Newest build first, then by arena.
    pub fn newer(&self, unix: u64) -> Vec<NewerRoom> {
        let mut out: Vec<NewerRoom> = self
            .rooms
            .values()
            .filter(|e| e.expires > unix)
            .filter_map(|e| match &e.heard {
                Heard::Newer(room) => Some(room.clone()),
                _ => None,
            })
            .collect();
        let key = |b: &str| -> Vec<u32> { b.split('.').filter_map(|p| p.parse().ok()).collect() };
        out.sort_by(|a, b| {
            key(&b.build)
                .cmp(&key(&a.build))
                .then(a.arena.cmp(&b.arena))
                .then(a.mode.cmp(&b.mode))
        });
        out
    }

    /// Quick play: the fullest room open to join.
    pub fn quick_play(&self, unix: u64) -> Option<PublicRoom> {
        self.rooms(unix).into_iter().next()
    }

    /// `(connected, configured)` relays.
    pub fn relays(&self) -> (usize, usize) {
        self.relay.connected()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fray_net::relay::FakeRelayHub;
    use std::path::PathBuf;

    const T0: u64 = 1_800_000_000;

    fn ad(riders: u8, seats: u8, code: &str) -> RoomAd {
        RoomAd {
            arena: "The Coop".into(),
            mode: "Speed kills".into(),
            riders,
            seats,
            build: build().into(),
            rules: VERSION,
            code: code.into(),
        }
    }

    fn wait(what: &str, mut step: impl FnMut() -> bool) {
        let deadline = Instant::now() + Duration::from_secs(20);
        while !step() {
            assert!(Instant::now() < deadline, "{what}");
            std::thread::sleep(Duration::from_millis(2));
        }
    }

    /// An internet room on an in-memory relay, open, with its code.
    fn room(hub: &FakeRelayHub, tag: &str, rules: Rules) -> (Host, net::NetConfig, PathBuf) {
        room_on(Box::new(hub.client()), tag, rules)
    }

    /// An internet room whose rendezvous runs on `relay`, open, with its code.
    fn room_on(
        relay: Box<dyn RendezvousRelay>,
        tag: &str,
        rules: Rules,
    ) -> (Host, net::NetConfig, PathBuf) {
        let dir = std::env::temp_dir().join(format!("peck-public-{tag}-{}", std::process::id()));
        let humans = rules.seats.saturating_sub(rules.bots).max(2);
        let mut cfg = online_config(&dir, humans, false);
        cfg.relays.clear();
        cfg.stun.clear();
        let handle = net::host_with_relay(
            &cfg,
            &net::Identity::ephemeral(),
            net::RoomInfo {
                name: rules.map.title().into(),
                max_players: humans,
            },
            Some(relay),
        );
        let runner = Runner::new_optional(&dir, rules, 7).unwrap();
        let mut host = Host::with_handle(rules, runner, handle, true);
        wait("the room never opened", || {
            host.poll().unwrap();
            host.room_code().is_some()
        });
        (host, cfg, dir)
    }

    fn seat(host: &mut Host, cfg: &net::NetConfig, hub: &FakeRelayHub, code: &str) -> Client {
        seat_on(host, cfg, Box::new(hub.client()), code)
    }

    fn seat_on(
        host: &mut Host,
        cfg: &net::NetConfig,
        relay: Box<dyn RendezvousRelay>,
        code: &str,
    ) -> Client {
        let mut client = Client::from_handle(net::join_with_relay(
            cfg,
            &net::Identity::ephemeral(),
            code,
            relay,
        ));
        wait("no seat by the listed code", || {
            host.poll().unwrap();
            client.poll().unwrap();
            client.id.is_some()
        });
        client
    }

    /// The "done when" of public rooms: a listed room shows on a second
    /// player's list within one refresh, as "The Coop · 1/16 · Speed kills";
    /// its code seats a rider by the ordinary join; once it fills, and once
    /// it closes, the row is gone, and within [`LIFETIME`] even if the
    /// retraction never arrives.
    #[test]
    fn a_listed_room_shows_joins_and_goes() {
        let hub = FakeRelayHub::new();
        let rules = Rules {
            map: ArenaId::ALL[0],
            twists: Twists::STANDARD,
            ..Default::default()
        };
        let (mut host, cfg, dir) = room(&hub, "listed", rules);
        let mut browser = Browser::new(Box::new(hub.client()));
        let mut lister = Lister::new(Box::new(hub.client()));
        let start = Instant::now();
        // The host's own window takes the first seat.
        let code = host.room_code().unwrap().to_owned();
        let _own = seat(&mut host, &cfg, &hub, &code);
        let listing = host.public_ad().expect("an internet room can be listed");
        lister.tick(start, T0, Some(&listing));
        assert_eq!(lister.state(), Listed::Listed);
        browser.poll(T0);
        let rows: Vec<String> = browser.rooms(T0).iter().map(|r| r.ad.row()).collect();
        assert_eq!(rows, ["The Coop · 1/16 · Speed kills"]);
        // A joiner the host's room never knew of before: joined by the code
        // the list gave, the way every build joins by code.
        let listed = browser.quick_play(T0).unwrap();
        assert_eq!(listed.ad.code, code);
        let _rider = seat(&mut host, &cfg, &hub, &listed.ad.code);
        assert_eq!(host.riders(), 2);
        lister.tick(
            start + Duration::from_secs(3),
            T0 + 3,
            host.public_ad().as_ref(),
        );
        browser.poll(T0 + 3);
        assert_eq!(
            browser.rooms(T0 + 3)[0].ad.row(),
            "The Coop · 2/16 · Speed kills"
        );
        // Refreshed every 30 s, not more.
        let mut late = Browser::new(Box::new(hub.client()));
        lister.tick(
            start + Duration::from_secs(20),
            T0 + 20,
            host.public_ad().as_ref(),
        );
        late.poll(T0 + 20);
        assert!(late.rooms(T0 + 20).is_empty(), "not refreshed before 30 s");
        lister.tick(
            start + Duration::from_secs(33),
            T0 + 33,
            host.public_ad().as_ref(),
        );
        late.poll(T0 + 33);
        assert_eq!(
            late.rooms(T0 + 33).len(),
            1,
            "a late joiner sees it within one cycle"
        );
        // Full: retracted at once, and listed again when a seat frees up.
        let mut full = host.public_ad().unwrap();
        full.riders = full.seats;
        lister.tick(start + Duration::from_secs(40), T0 + 40, Some(&full));
        assert_eq!(lister.state(), Listed::Full);
        browser.poll(T0 + 40);
        assert!(
            browser.rooms(T0 + 40).is_empty(),
            "a full room is not listed"
        );
        lister.tick(
            start + Duration::from_secs(45),
            T0 + 45,
            host.public_ad().as_ref(),
        );
        browser.poll(T0 + 45);
        assert_eq!(
            browser.rooms(T0 + 45).len(),
            1,
            "listed again with a seat free"
        );
        // Closed: the row goes with the room.
        drop(lister);
        browser.poll(T0 + 46);
        assert!(
            browser.rooms(T0 + 46).is_empty(),
            "a closed room is not listed"
        );
        drop(host);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A listing whose retraction never arrives runs out within 90 s.
    #[test]
    fn a_listing_runs_out_without_its_retraction() {
        let hub = FakeRelayHub::new();
        let mut browser = Browser::new(Box::new(hub.client()));
        // Listed on a relay that is then cut off: no refresh, no retraction.
        let lister_hub = hub.client();
        let keys = Keys::generate();
        lister_hub
            .publish(&ad_event(&keys, "aa", &ad(1, 16, "KMTRWX"), T0).unwrap())
            .unwrap();
        browser.poll(T0);
        assert_eq!(browser.rooms(T0 + 89).len(), 1);
        assert!(browser.rooms(T0 + 90).is_empty(), "gone at 90 s");
        // Even one claiming a far expiry.
        let mut tags = base("bb", T0, "open").unwrap();
        tags.retain(|t| t.as_slice()[0] != "expiration");
        tags.push(Tag::expiration(Timestamp::from(T0 + 86_400)));
        for (n, v) in [
            ("code", "KMTRWY"),
            ("arena", "The Coop"),
            ("mode", "Speed kills"),
        ] {
            tags.push(tag(&[n, v]).unwrap());
        }
        tags.push(tag(&["seats", "1", "16"]).unwrap());
        tags.push(tag(&["build", build()]).unwrap());
        tags.push(tag(&["rules", &VERSION.to_string()]).unwrap());
        lister_hub
            .publish(&sign(&keys, KIND, tags, T0).unwrap())
            .unwrap();
        browser.poll(T0);
        assert_eq!(browser.rooms(T0).len(), 2);
        assert!(browser.rooms(T0 + LIFETIME).is_empty());
        // And an old listing heard late never shows.
        let old = ad_event(&Keys::generate(), "cc", &ad(1, 16, "KMTRWZ"), T0 - 100).unwrap();
        lister_hub.publish(&old).unwrap();
        browser.poll(T0);
        assert_eq!(browser.rooms(T0).len(), 2);
    }

    /// An unlisted room never appears: hosting alone lists nothing, and a
    /// Lister that is never given an ad publishes nothing.
    #[test]
    fn an_unlisted_room_never_appears() {
        let hub = FakeRelayHub::new();
        let (mut host, _cfg, dir) = room(&hub, "unlisted", Rules::default());
        let mut browser = Browser::new(Box::new(hub.client()));
        let mut lister = Lister::new(Box::new(hub.client()));
        for s in 0..40u64 {
            host.poll().unwrap();
            lister.tick(Instant::now(), T0 + s, None);
            browser.poll(T0 + s);
            assert!(browser.rooms(T0 + s).is_empty());
        }
        assert_eq!(lister.state(), Listed::Waiting);
        drop(lister);
        drop(host);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only these rules are listed: a listing from another rules VERSION, or
    /// a malformed or forged one, is left out.
    #[test]
    fn another_rules_version_is_filtered_out() {
        let hub = FakeRelayHub::new();
        let relay = hub.client();
        let mut browser = Browser::new(Box::new(hub.client()));
        let keys = Keys::generate();
        let mut other = ad(1, 16, "KMTRWX");
        other.rules = VERSION + 1;
        other.build = "0.9.70".into();
        relay
            .publish(&ad_event(&keys, "a", &other, T0).unwrap())
            .unwrap();
        let mut older = ad(3, 16, "KMTRWY");
        older.rules = VERSION - 1;
        relay
            .publish(&ad_event(&keys, "b", &older, T0).unwrap())
            .unwrap();
        let mut bad = ad(1, 16, "NOT A CODE");
        bad.code = "nope".into();
        relay
            .publish(&ad_event(&keys, "c", &bad, T0).unwrap())
            .unwrap();
        let mut long = ad(1, 16, "KMTRWZ");
        long.arena = "x".repeat(200);
        relay
            .publish(&ad_event(&keys, "d", &long, T0).unwrap())
            .unwrap();
        let ok = ad(2, 16, "KMTRXX");
        relay
            .publish(&ad_event(&keys, "e", &ok, T0).unwrap())
            .unwrap();
        browser.poll(T0);
        let rooms = browser.rooms(T0);
        assert_eq!(rooms.len(), 1, "{rooms:?}");
        assert_eq!(rooms[0].ad, ok);
        // Quick play never offers the newer room's code.
        assert_eq!(browser.quick_play(T0).map(|r| r.ad.code), Some(ok.code));
    }

    /// A listing on newer rules is kept as `Heard::Newer`, with its build
    /// and without its code: shown greyed, never joined. A made-up build
    /// isn't kept.
    #[test]
    fn a_newer_rules_listing_is_heard_as_newer() {
        let keys = Keys::generate();
        let mut newer = ad(1, 16, "KMTRWX");
        newer.arena = "Red Gorge".into();
        newer.rules = VERSION + 1;
        newer.build = "0.9.60".into();
        let ev = ad_event(&keys, "n", &newer, T0).unwrap();
        let (_, _, _, heard) = read(&ev, T0).unwrap();
        assert_eq!(
            heard,
            Heard::Newer(NewerRoom {
                arena: "Red Gorge".into(),
                mode: "Speed kills".into(),
                build: "0.9.60".into(),
            })
        );
        let mut odd = newer.clone();
        odd.build = "latest!".into();
        let ev = ad_event(&keys, "o", &odd, T0).unwrap();
        assert_eq!(read(&ev, T0), None);
        let hub = FakeRelayHub::new();
        let relay = hub.client();
        let mut browser = Browser::new(Box::new(hub.client()));
        relay
            .publish(&ad_event(&keys, "n", &newer, T0).unwrap())
            .unwrap();
        browser.poll(T0);
        assert!(browser.rooms(T0).is_empty());
        assert_eq!(browser.quick_play(T0), None);
        let shown = browser.newer(T0);
        assert_eq!(shown.len(), 1);
        assert_eq!(shown[0].row(), "Red Gorge · Speed kills · needs 0.9.60");
        assert!(
            browser.newer(T0 + LIFETIME).is_empty(),
            "runs out like any listing"
        );
    }

    /// Quick play takes the fullest of the rooms open to join.
    #[test]
    fn quick_play_joins_the_fullest_of_three() {
        let hub = FakeRelayHub::new();
        let relay = hub.client();
        let mut browser = Browser::new(Box::new(hub.client()));
        for (d, riders, seats, code) in [
            ("a", 2, 16, "KMTRWA"),
            ("b", 5, 8, "KMTRWB"),
            ("c", 3, 4, "KMTRWC"),
            ("d", 4, 4, "KMTRWD"),
        ] {
            let ev = ad_event(&Keys::generate(), d, &ad(riders, seats, code), T0).unwrap();
            relay.publish(&ev).unwrap();
        }
        browser.poll(T0);
        let codes: Vec<String> = browser.rooms(T0).into_iter().map(|r| r.ad.code).collect();
        assert_eq!(
            codes,
            ["KMTRWB", "KMTRWC", "KMTRWA"],
            "fullest first, full left out"
        );
        assert_eq!(browser.quick_play(T0).unwrap().ad.code, "KMTRWB");
    }

    /// The listing says only what the host chose: the room's code, arena,
    /// mode, riders, build and rules, signed by a key made for the listing,
    /// never the room's own key.
    #[test]
    fn a_listing_shares_only_the_room() {
        let hub = FakeRelayHub::new();
        let watcher = hub.client();
        watcher.subscribe(TagFilter::one(KIND, 't', TOPIC)).unwrap();
        let (host, _cfg, dir) = room(&hub, "shares", Rules::default());
        let mut lister = Lister::new(Box::new(hub.client()));
        lister.tick(Instant::now(), T0, host.public_ad().as_ref());
        let ev = watcher.try_recv().expect("the listing");
        assert_ne!(ev.pubkey.to_bytes(), host.host_key(), "not the room's key");
        let names: Vec<&str> = ev.tags.iter().map(|t| t.as_slice()[0].as_str()).collect();
        assert_eq!(
            names,
            [
                "d",
                "t",
                "expiration",
                "alt",
                "status",
                "code",
                "arena",
                "mode",
                "seats",
                "build",
                "rules"
            ]
        );
        assert!(ev.content.is_empty());
        let expiry: u64 = ev.tags.expiration().unwrap().as_secs();
        assert_eq!(expiry, T0 + LIFETIME);
        // Retracted: a closed listing with nothing in it, and a deletion.
        lister.retract(Instant::now(), T0 + 1);
        let closed = watcher.try_recv().expect("the closed listing");
        assert!(
            closed
                .tags
                .iter()
                .all(|t| !["code", "arena", "seats"].contains(&t.as_slice()[0].as_str()))
        );
        assert!(closed.created_at.as_secs() > ev.created_at.as_secs());
        drop(lister);
        drop(host);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Public rooms on a real relay: rust-nostr's relay builder serving
    /// websockets on 127.0.0.1, reached through the game's own relay client
    /// (Fray's `MultiRelay`), not the in-memory hub. It applies the real
    /// rules: addressable replacement, NIP-09 deletion by address, NIP-40
    /// (an already expired event is refused).
    mod real_relay {
        use super::*;
        use nostr_relay_builder::{LocalRelay, RelayBuilder};
        use std::sync::{Arc, OnceLock};

        fn runtime() -> &'static tokio::runtime::Runtime {
            static RT: OnceLock<tokio::runtime::Runtime> = OnceLock::new();
            RT.get_or_init(|| {
                tokio::runtime::Builder::new_multi_thread()
                    .worker_threads(2)
                    .enable_all()
                    .build()
                    .unwrap()
            })
        }

        /// A relay on 127.0.0.1 and its `ws://` address. It stops when dropped.
        fn local_relay() -> (LocalRelay, String) {
            runtime().block_on(async {
                let relay = LocalRelay::new(RelayBuilder::default());
                relay.run().await.unwrap();
                let url = relay.url().await.to_string();
                (relay, url)
            })
        }

        /// The game's relay client on `url`, on a pool of its own.
        fn client(url: &str) -> Box<dyn RendezvousRelay> {
            Box::new(MultiRelay::start_in(
                Arc::new(fray_relays::RelayPool::new()),
                vec![url.to_owned()],
                false,
            ))
        }

        fn unix() -> u64 {
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_secs()
        }

        /// Every listing the relay holds now, as a fresh subscriber reads it:
        /// waits until `done` likes what came, then a moment for stragglers.
        fn stored(url: &str, what: &str, done: impl Fn(&[Event]) -> bool) -> Vec<Event> {
            let relay = client(url);
            relay.subscribe(TagFilter::one(KIND, 't', TOPIC)).unwrap();
            let mut got: Vec<Event> = Vec::new();
            let deadline = Instant::now() + Duration::from_secs(10);
            let mut settled: Option<Instant> = None;
            loop {
                while let Some(ev) = relay.try_recv() {
                    if !got.iter().any(|e| e.id == ev.id) {
                        got.push(ev);
                    }
                }
                if done(&got) {
                    let at = *settled.get_or_insert_with(Instant::now);
                    if at.elapsed() > Duration::from_millis(600) {
                        return got;
                    }
                } else {
                    settled = None;
                }
                assert!(Instant::now() < deadline, "{what}: held {got:?}");
                std::thread::sleep(Duration::from_millis(10));
            }
        }

        /// The flow end to end on a real relay: list → a fresh joiner finds it
        /// → joins by its code → the listing is replaced, not added to → the
        /// room closes → the relay holds nothing and the row is gone.
        #[test]
        fn a_listed_room_lists_joins_and_goes_on_a_real_relay() {
            let (_relay, url) = local_relay();
            let rules = Rules {
                map: ArenaId::ALL[0],
                twists: Twists::STANDARD,
                ..Default::default()
            };
            let (mut host, cfg, dir) = room_on(client(&url), "real", rules);
            let code = host.room_code().unwrap().to_owned();
            let _own = seat_on(&mut host, &cfg, client(&url), &code);
            let mut lister = Lister::new(client(&url));
            let start = Instant::now();
            let t0 = unix();
            lister.tick(start, t0, host.public_ad().as_ref());
            assert_eq!(lister.state(), Listed::Listed);
            // Stored: a browser opened after the listing went out still gets it.
            stored(&url, "the listing reached the relay", |e| e.len() == 1);
            let mut browser = Browser::new(client(&url));
            wait("the listing never reached a fresh browser", || {
                browser.poll(unix());
                browser.rooms(unix()).len() == 1
            });
            let listed = browser.quick_play(unix()).unwrap();
            assert_eq!(listed.ad.code, code);
            assert_eq!(listed.ad.row(), "The Coop · 1/16 · Speed kills");
            // Joined by the listed code, through the same real relay.
            let _rider = seat_on(&mut host, &cfg, client(&url), &listed.ad.code);
            assert_eq!(host.riders(), 2);
            // The changed listing replaces the old one on the relay.
            lister.tick(start + CHANGE_GAP, t0 + 1, host.public_ad().as_ref());
            // The relay drops the older listing as it stores the newer one,
            // but not always before a read lands: wait for the settled state.
            let deadline = Instant::now() + Duration::from_secs(10);
            let held = loop {
                // A fresh read each time: one subscription keeps what it saw.
                let held = stored(&url, "the listing was replaced", |e| {
                    e.iter().any(|e| e.created_at.as_secs() == t0 + 1)
                });
                if held.len() == 1 || Instant::now() > deadline {
                    break held;
                }
            };
            assert_eq!(held.len(), 1, "one listing per room: {held:?}");
            wait("the live browser never saw 2/16", || {
                browser.poll(unix());
                browser
                    .rooms(unix())
                    .first()
                    .is_some_and(|r| r.ad.riders == 2)
            });
            // The room closes: a closed listing and a deletion by address.
            drop(lister);
            wait("the closed room stayed on the live browser", || {
                browser.poll(unix());
                browser.rooms(unix()).is_empty()
            });
            let held = stored(&url, "the relay deleted the listing", |e| e.is_empty());
            assert!(held.is_empty(), "the relay still holds {held:?}");
            let mut late = Browser::new(client(&url));
            std::thread::sleep(Duration::from_millis(500));
            late.poll(unix());
            assert!(late.rooms(unix()).is_empty(), "a late browser sees nothing");
            drop(host);
            let _ = std::fs::remove_dir_all(&dir);
        }

        /// NIP-40 on a real relay: an already expired listing is refused,
        /// and one that runs out while the relay still holds it is not shown.
        #[test]
        fn expired_listings_never_show_on_a_real_relay() {
            let (_relay, url) = local_relay();
            let relay = client(&url);
            let keys = Keys::generate();
            let now = unix();
            // Ran out ten seconds ago: the relay refuses it.
            let old = ad_event(&keys, "old", &ad(1, 16, "KMTRWX"), now - LIFETIME - 10).unwrap();
            relay.publish(&old).unwrap();
            // Runs out in four seconds.
            let soon = ad_event(&keys, "soon", &ad(1, 16, "KMTRWY"), now - LIFETIME + 4).unwrap();
            relay.publish(&soon).unwrap();
            let held = stored(&url, "the short-lived listing was stored", |e| {
                !e.is_empty()
            });
            let ds: Vec<&str> = held.iter().filter_map(|e| e.tags.identifier()).collect();
            assert_eq!(ds, ["soon"], "the expired one was refused");
            let mut browser = Browser::new(client(&url));
            wait("the short-lived listing", || {
                browser.poll(unix());
                browser.rooms(unix()).len() == 1
            });
            std::thread::sleep(Duration::from_secs(5));
            // Whatever the relay still holds, a browser opened now shows none.
            let mut late = Browser::new(client(&url));
            std::thread::sleep(Duration::from_millis(500));
            late.poll(unix());
            assert!(late.rooms(unix()).is_empty());
            browser.poll(unix());
            assert!(browser.rooms(unix()).is_empty());
        }
    }
}
