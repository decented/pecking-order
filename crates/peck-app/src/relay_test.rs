//! "Test relays" (Settings → Relays): does each of the player's relays carry
//! every kind of event the game sends?
//!
//! Nothing runs unless the player presses the button. Then, for each relay
//! on the list, at once:
//!
//! - a throwaway key is made for this test alone (never the player's, a
//!   Keep's or a persona's), and a second one to address the private kinds to;
//! - one short-lived event of each kind the game publishes goes out, each
//!   carrying a NIP-40 `expiration` [`TEST_LIFETIME`] ahead and saying
//!   nothing about the player: a public-room listing (30912), a daily-board
//!   time with a typical ghost's worth of filler (30913), a room code's join
//!   offer and answer (20910, 20911) and a My Signet sign-in message (24133),
//!   the last three NIP-44 sealed to the second throwaway key;
//! - each is read back (the stored kinds by a fresh read, the ephemeral ones
//!   on a subscription opened before they went out), and then a NIP-09
//!   deletion (kind 5) takes the stored ones back and is checked too.
//!
//! Besides, it notes whether a newer listing replaced the older one, whether
//! an already expired event was turned away, and whether a full-size ghost
//! (32 KB) fits.
//!
//! The findings go to the data folder (`relay-test.txt`, see
//! [`peck_session::save_relay_tests`]); public rooms and the daily board then
//! skip a relay that refused or lost their kind. Nothing here logs a key.

use std::sync::Arc;
use std::time::{Duration, Instant};

use base64::Engine;
use decented_signet::relay::{
    Connector, PublishReport, Relay, RelayMsg, Subscription, Task, fetch_unless_refused,
};
use nostr::nips::nip44;
use nostr::{Event, EventBuilder, EventId, Filter, Keys, Kind, Tag, Timestamp};
use peck_session::{KindResult, KindVerdict};

/// How long a test event lives (NIP-40): long enough to read back, gone soon after.
pub const TEST_LIFETIME: u64 = 5 * 60;
/// How long one step (a publish, a read) may wait on a relay.
pub const STEP_TIMEOUT: Duration = Duration::from_secs(8);
/// The most one relay's whole test may take.
const RELAY_TIMEOUT: Duration = Duration::from_secs(45);
/// A typical packed ghost, for the board's test event.
const TYPICAL_GHOST: usize = 6 * 1024;
/// The `t` tag on the test listing: not the public rooms' own, so no
/// player's room list ever sees a test.
const TEST_TOPIC: &str = "pecking-order-relay-test";
const ALT: &str = "Pecking Order relay test";

/// One kind the test sends, and what the page calls it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Tested {
    pub kind: u16,
    /// Short, for the relay's row.
    pub label: &'static str,
    /// What the game uses it for.
    pub what: &'static str,
}

const OFFER: u16 = 20910;
const ANSWER: u16 = 20911;
const SIGN_IN: u16 = 24133;
const DELETE: u16 = 5;

/// Every kind the game sends to a relay. ("I have added you", kind 20420,
/// travels through the host, never a relay, so it isn't here.)
pub const KINDS: [Tested; 6] = [
    Tested {
        kind: peck_session::public_rooms::KIND,
        label: "Rooms",
        what: "public room listings",
    },
    Tested {
        kind: crate::daily_board::KIND,
        label: "Board",
        what: "daily friends board times",
    },
    Tested {
        kind: OFFER,
        label: "Join",
        what: "a room code's join offer",
    },
    Tested {
        kind: ANSWER,
        label: "Answer",
        what: "a room code's join answer",
    },
    Tested {
        kind: SIGN_IN,
        label: "Sign-in",
        what: "My Signet sign-in messages",
    },
    Tested {
        kind: DELETE,
        label: "Delete",
        what: "taking a listing or a time back",
    },
];

/// What one relay did.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RelayReport {
    pub url: String,
    /// When it was tested (unix seconds).
    pub at: u64,
    /// It answered at all.
    pub reached: bool,
    /// Milliseconds to its first answer.
    pub ms: Option<u32>,
    /// One verdict per [`KINDS`], in that order.
    pub kinds: Vec<(u16, KindVerdict)>,
    /// A newer listing replaced the older one (addressable events).
    pub replaced: Option<bool>,
    /// An already expired event was turned away, or at least not handed out.
    pub expiry_honoured: Option<bool>,
    /// A full-size (32 KB) ghost was taken and given back.
    pub big_ghost: Option<KindVerdict>,
}

impl RelayReport {
    pub fn verdict(&self, kind: u16) -> Option<KindVerdict> {
        self.kinds.iter().find(|(k, _)| *k == kind).map(|(_, v)| *v)
    }

    /// The lines kept in the data folder.
    pub fn records(&self) -> Vec<KindResult> {
        self.kinds
            .iter()
            .map(|(kind, verdict)| KindResult {
                url: self.url.clone(),
                kind: *kind,
                verdict: *verdict,
                at: self.at,
            })
            .collect()
    }

    fn unreachable(url: &str, at: u64) -> RelayReport {
        RelayReport {
            url: url.to_owned(),
            at,
            reached: false,
            ms: None,
            kinds: KINDS
                .iter()
                .map(|t| (t.kind, KindVerdict::NoAnswer))
                .collect(),
            replaced: None,
            expiry_honoured: None,
            big_ghost: None,
        }
    }
}

/// What a relay's row says about its last test, from the saved record:
/// `None` when it was never tested; else the words and whether it's a problem.
pub fn summary(results: &[(u16, KindVerdict)]) -> Option<(String, bool)> {
    if results.is_empty() {
        return None;
    }
    if results.iter().all(|(_, v)| *v == KindVerdict::NoAnswer) {
        return Some(("not reached".into(), true));
    }
    let named = |want: fn(KindVerdict) -> bool| -> Vec<&'static str> {
        KINDS
            .iter()
            .filter(|t| results.iter().any(|(k, v)| *k == t.kind && want(*v)))
            .map(|t| t.label)
            .collect()
    };
    let mut parts: Vec<String> = Vec::new();
    for (verb, list) in [
        ("refuses", named(|v| v == KindVerdict::Refused)),
        ("loses", named(|v| v == KindVerdict::Lost)),
        ("keeps deleted", named(|v| v == KindVerdict::Ignored)),
        ("no answer for", named(|v| v == KindVerdict::NoAnswer)),
    ] {
        if !list.is_empty() {
            parts.push(format!("{verb} {}", list.join(", ")));
        }
    }
    if parts.is_empty() {
        Some(("every kind works".into(), false))
    } else {
        Some((parts.join(" · "), true))
    }
}

/// Every verdict on one line, for a hover.
pub fn detail(results: &[(u16, KindVerdict)]) -> String {
    KINDS
        .iter()
        .filter_map(|t| {
            let (_, v) = results.iter().find(|(k, _)| *k == t.kind)?;
            Some(format!("{} ({}): {}", t.label, t.kind, v.as_str()))
        })
        .collect::<Vec<_>>()
        .join("\n")
}

/// Test every relay in `urls` at once, on the relay client's runtime.
pub fn test_all(
    connector: Arc<dyn Connector>,
    urls: Vec<String>,
    now: u64,
) -> Task<Vec<RelayReport>> {
    Task::spawn(async move {
        let tests = urls.into_iter().map(|url| {
            let connector = connector.clone();
            async move {
                match tokio::time::timeout(RELAY_TIMEOUT, test_relay(connector.as_ref(), &url, now))
                    .await
                {
                    Ok(report) => report,
                    Err(_) => RelayReport::unreachable(&url, now),
                }
            }
        });
        futures_util::future::join_all(tests).await
    })
}

fn tag(parts: &[&str]) -> Tag {
    Tag::parse(parts.iter().copied()).expect("a tag of plain strings parses")
}

/// Random filler of `len` base64 characters, like a packed ghost.
fn filler(len: usize) -> String {
    let mut bytes = Vec::with_capacity(len);
    while bytes.len() * 4 / 3 < len {
        bytes.extend_from_slice(&Keys::generate().secret_key().as_secret_bytes()[..]);
    }
    let mut text = base64::engine::general_purpose::STANDARD_NO_PAD.encode(bytes);
    text.truncate(len);
    text
}

fn signed(keys: &Keys, kind: u16, content: String, tags: Vec<Tag>, created: u64) -> Option<Event> {
    EventBuilder::new(Kind::Custom(kind), content)
        .tags(tags)
        .custom_created_at(Timestamp::from(created))
        .sign_with_keys(keys)
        .ok()
}

/// How a publish went.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Sent {
    Ok,
    Refused,
    Silent,
}

fn sent(r: PublishReport) -> Sent {
    if r.ok > 0 {
        Sent::Ok
    } else if r.refused > 0 {
        Sent::Refused
    } else {
        Sent::Silent
    }
}

async fn publish(relay: &dyn Relay, ev: &Event) -> Sent {
    sent(relay.publish_acked(ev).wait(STEP_TIMEOUT).await)
}

/// Wait for a subscription's end of stored events: whether the relay
/// answered (not a made-up end for a relay that couldn't be reached, nor a
/// CLOSED).
async fn answered(sub: &mut Subscription) -> bool {
    let deadline = tokio::time::Instant::now() + STEP_TIMEOUT;
    loop {
        match tokio::time::timeout_at(deadline, sub.recv()).await {
            Ok(Some(RelayMsg::Eose)) => {
                return sub.unreachable() == 0
                    && !matches!(sub.status(), decented_signet::relay::SubStatus::Closed(_));
            }
            Ok(Some(RelayMsg::Event(_))) => {}
            Ok(None) | Err(_) => return false,
        }
    }
}

/// The verdict on a kind from how its publish went and whether it came back.
fn verdict(sent: Sent, back: bool, reached: bool) -> KindVerdict {
    match (sent, back) {
        (_, true) => KindVerdict::Works,
        (Sent::Refused, false) => KindVerdict::Refused,
        (_, false) if reached => KindVerdict::Lost,
        _ => KindVerdict::NoAnswer,
    }
}

/// Test one relay.
pub async fn test_relay(connector: &dyn Connector, url: &str, now: u64) -> RelayReport {
    let relay = connector.connect(&[url.to_owned()]);
    // A relay that failed lately is dialled now, not after its backoff.
    relay.reconnect();
    let me = Keys::generate();
    let peer = Keys::generate();
    let id: String = Keys::generate().secret_key().as_secret_bytes()[..6]
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    let d = format!("peck-test-{id}");
    let expires = Tag::expiration(Timestamp::from(now + TEST_LIFETIME));
    let base = |d: &str| vec![tag(&["d", d]), expires.clone(), tag(&["alt", ALT])];
    let sealed = || {
        nip44::encrypt(
            me.secret_key(),
            &peer.public_key(),
            "relay test",
            nip44::Version::V2,
        )
        .ok()
    };
    let Some(offer_text) = sealed() else {
        return RelayReport::unreachable(url, now);
    };
    let Some(answer_text) = sealed() else {
        return RelayReport::unreachable(url, now);
    };
    let Some(sign_in_text) = sealed() else {
        return RelayReport::unreachable(url, now);
    };
    let peer_hex = peer.public_key().to_hex();
    // A listing, then a newer one at the same address.
    let mut listing = base(&d);
    listing.push(tag(&["t", TEST_TOPIC]));
    let (Some(rooms_old), Some(rooms)) = (
        signed(&me, KINDS[0].kind, String::new(), listing.clone(), now - 1),
        signed(&me, KINDS[0].kind, String::new(), listing, now),
    ) else {
        return RelayReport::unreachable(url, now);
    };
    // Ran out a minute ago.
    let stale = signed(
        &me,
        KINDS[0].kind,
        String::new(),
        vec![
            tag(&["d", &format!("{d}-expired")]),
            tag(&["t", TEST_TOPIC]),
            Tag::expiration(Timestamp::from(now - 60)),
            tag(&["alt", ALT]),
        ],
        now - 120,
    );
    let board = signed(&me, KINDS[1].kind, filler(TYPICAL_GHOST), base(&d), now);
    let big_d = format!("{d}-big");
    let big = signed(
        &me,
        KINDS[1].kind,
        filler(crate::daily_board::MAX_GHOST),
        base(&big_d),
        now,
    );
    let ephemeral = [
        (
            OFFER,
            signed(
                &me,
                OFFER,
                offer_text,
                vec![tag(&["t", &id]), expires.clone()],
                now,
            ),
        ),
        (
            ANSWER,
            signed(
                &me,
                ANSWER,
                answer_text,
                vec![tag(&["p", &peer_hex]), expires.clone()],
                now,
            ),
        ),
        (
            SIGN_IN,
            signed(
                &me,
                SIGN_IN,
                sign_in_text,
                vec![tag(&["p", &peer_hex]), expires.clone()],
                now,
            ),
        ),
    ];
    let (Some(board), Some(stale), Some(big)) = (board, stale, big) else {
        return RelayReport::unreachable(url, now);
    };
    let started = Instant::now();
    // The ephemeral kinds are only ever handed to a subscription already open:
    // one per kind, so a relay closing one doesn't hide the others.
    let mut live: Vec<(u16, Subscription, bool)> = Vec::new();
    for (kind, _) in &ephemeral {
        let filter = Filter::new()
            .author(me.public_key())
            .kind(Kind::Custom(*kind))
            .since(Timestamp::from(now.saturating_sub(60)));
        live.push((*kind, relay.subscribe(vec![filter]), false));
    }
    let mut reached = false;
    for (_, sub, ok) in &mut live {
        *ok = answered(sub).await;
        reached |= *ok;
    }
    let ms = started.elapsed().as_millis().min(u32::MAX as u128) as u32;
    // Publish everything.
    let rooms_old_sent = publish(relay.as_ref(), &rooms_old).await;
    let rooms_sent = publish(relay.as_ref(), &rooms).await;
    let stale_sent = publish(relay.as_ref(), &stale).await;
    let board_sent = publish(relay.as_ref(), &board).await;
    let big_sent = publish(relay.as_ref(), &big).await;
    let mut eph_sent: Vec<(u16, Option<EventId>, Sent)> = Vec::new();
    for (kind, ev) in &ephemeral {
        let s = match ev {
            Some(ev) => publish(relay.as_ref(), ev).await,
            None => Sent::Silent,
        };
        eph_sent.push((*kind, ev.as_ref().map(|e| e.id), s));
    }
    reached |= [rooms_old_sent, rooms_sent, board_sent]
        .iter()
        .chain(eph_sent.iter().map(|(_, _, s)| s))
        .any(|s| *s != Sent::Silent);
    if !reached {
        return RelayReport::unreachable(url, now);
    }
    // The ephemeral kinds, as they arrive.
    let mut heard: Vec<EventId> = Vec::new();
    let listening: Vec<(u16, bool)> = live.iter().map(|(k, _, ok)| (*k, *ok)).collect();
    let deadline = tokio::time::Instant::now() + Duration::from_secs(3);
    for (_, sub, _) in &mut live {
        while let Ok(Some(msg)) = tokio::time::timeout_at(deadline, sub.recv()).await {
            if let RelayMsg::Event(ev) = msg {
                heard.push(ev.id);
                break;
            }
        }
    }
    drop(live);
    // The stored kinds, by a fresh read.
    let stored_filter = || {
        Filter::new()
            .author(me.public_key())
            .kinds([Kind::Custom(KINDS[0].kind), Kind::Custom(KINDS[1].kind)])
    };
    let read = fetch_unless_refused(relay.as_ref(), vec![stored_filter()], STEP_TIMEOUT).await;
    let held = |id: EventId| read.events.iter().any(|e| e.id == id);
    let read_ok = read.reached();
    let rooms_v = verdict(rooms_sent, held(rooms.id), read_ok);
    let board_v = verdict(board_sent, held(board.id), read_ok);
    let replaced = (rooms_v == KindVerdict::Works).then(|| !held(rooms_old.id));
    let expiry_honoured = (read_ok && rooms_v == KindVerdict::Works)
        .then(|| stale_sent == Sent::Refused || !held(stale.id));
    let big_ghost = Some(verdict(big_sent, held(big.id), read_ok));
    let _ = rooms_old_sent;
    // Take it all back, and check the relay did.
    let me_hex = me.public_key().to_hex();
    let mut del_tags: Vec<Tag> = [
        (KINDS[0].kind, d.as_str()),
        (KINDS[0].kind, &format!("{d}-expired")),
        (KINDS[1].kind, d.as_str()),
        (KINDS[1].kind, big_d.as_str()),
    ]
    .iter()
    .map(|(k, d)| tag(&["a", &format!("{k}:{me_hex}:{d}")]))
    .collect();
    for ev in [&rooms_old, &rooms, &stale, &board, &big] {
        del_tags.push(tag(&["e", &ev.id.to_hex()]));
    }
    del_tags.push(tag(&["k", &KINDS[0].kind.to_string()]));
    del_tags.push(tag(&["k", &KINDS[1].kind.to_string()]));
    let delete_v = match signed(&me, DELETE, String::new(), del_tags, now) {
        Some(del) => {
            let del_sent = publish(relay.as_ref(), &del).await;
            let had = !read.events.is_empty();
            if del_sent == Sent::Refused {
                KindVerdict::Refused
            } else if !had {
                // Nothing was stored to take back: the deletion's OK is all there is.
                if del_sent == Sent::Ok {
                    KindVerdict::Works
                } else {
                    KindVerdict::NoAnswer
                }
            } else {
                let after =
                    fetch_unless_refused(relay.as_ref(), vec![stored_filter()], STEP_TIMEOUT).await;
                if !after.reached() {
                    KindVerdict::NoAnswer
                } else if after.events.is_empty() {
                    KindVerdict::Works
                } else {
                    KindVerdict::Ignored
                }
            }
        }
        None => KindVerdict::NoAnswer,
    };
    let mut kinds = vec![(KINDS[0].kind, rooms_v), (KINDS[1].kind, board_v)];
    for (kind, id, s) in eph_sent {
        let back = id.is_some_and(|id| heard.contains(&id));
        let listened = listening.iter().any(|(k, ok)| *k == kind && *ok);
        kinds.push((kind, verdict(s, back, listened || s != Sent::Silent)));
    }
    kinds.push((DELETE, delete_v));
    RelayReport {
        url: url.to_owned(),
        at: now,
        reached: true,
        ms: Some(ms),
        kinds,
        replaced,
        expiry_honoured,
        big_ghost,
    }
}

/// A Markdown table of `reports`, for the recorded run.
pub fn table(reports: &[RelayReport]) -> String {
    let yes = |b: Option<bool>| match b {
        Some(true) => "yes",
        Some(false) => "no",
        None => "–",
    };
    let mut out = String::from("| Relay | Reached | ");
    for t in KINDS {
        out.push_str(&format!("{} ({}) | ", t.label, t.kind));
    }
    out.push_str("Replaced | Expired refused | 32 KB ghost |\n|---|---|");
    for _ in KINDS {
        out.push_str("---|");
    }
    out.push_str("---|---|---|\n");
    for r in reports {
        let reached = match (r.reached, r.ms) {
            (true, Some(ms)) => format!("yes ({ms} ms)"),
            (true, None) => "yes".into(),
            (false, _) => "no".into(),
        };
        out.push_str(&format!("| {} | {reached} | ", r.url));
        for t in KINDS {
            out.push_str(r.verdict(t.kind).map_or("–", KindVerdict::as_str));
            out.push_str(" | ");
        }
        out.push_str(&format!(
            "{} | {} | {} |\n",
            yes(r.replaced),
            yes(r.expiry_honoured),
            r.big_ghost.map_or("–", KindVerdict::as_str)
        ));
    }
    out
}

#[cfg(test)]
pub mod local_relay {
    //! A real relay on 127.0.0.1 (rust-nostr's relay builder), for the
    //! round-trip tests.
    use nostr_relay_builder::prelude::{BoxedFuture, PolicyResult, WritePolicy};
    use nostr_relay_builder::{LocalRelay, RelayBuilder};
    use std::net::SocketAddr;
    use std::sync::OnceLock;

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

    /// Turns away these kinds, as a relay with a kind allow-list does.
    #[derive(Debug)]
    struct Refuse(Vec<u16>);

    impl WritePolicy for Refuse {
        fn admit_event<'a>(
            &'a self,
            event: &'a nostr::Event,
            _addr: &'a SocketAddr,
        ) -> BoxedFuture<'a, PolicyResult> {
            Box::pin(async move {
                if self.0.contains(&event.kind.as_u16()) {
                    PolicyResult::Reject("blocked: kind not accepted".into())
                } else {
                    PolicyResult::Accept
                }
            })
        }
    }

    /// A relay refusing `refuse`, and its `ws://` address. Stops when dropped.
    pub fn start(refuse: &[u16]) -> (LocalRelay, String) {
        let mut builder = RelayBuilder::default();
        if !refuse.is_empty() {
            builder = builder.write_policy(Refuse(refuse.to_vec()));
        }
        runtime().block_on(async {
            let relay = LocalRelay::new(builder);
            relay.run().await.unwrap();
            let url = relay.url().await.to_string();
            (relay, url)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use decented_signet::relay::WsConnector;

    fn dir(name: &str) -> std::path::PathBuf {
        let d = std::env::temp_dir().join(format!("peck-relay-test-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    /// The test on real relays over websockets: a relay that carries
    /// everything, one that turns listings and sign-in away, and one that
    /// isn't there. The findings are saved, and public rooms then skip the
    /// relay that refused listings while the board keeps it.
    #[test]
    fn the_relay_test_finds_what_each_relay_refuses() {
        let (_good, good) = local_relay::start(&[]);
        let (_picky, picky) = local_relay::start(&[peck_session::public_rooms::KIND, SIGN_IN]);
        // A port nothing listens on: bound, read, let go.
        let gone = {
            let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
            format!("ws://{}", l.local_addr().unwrap())
        };
        let now = crate::account::unix_now();
        let urls = vec![good.clone(), picky.clone(), gone.clone()];
        let reports = test_all(Arc::new(WsConnector), urls.clone(), now)
            .wait(Duration::from_secs(90))
            .expect("the test finishes");
        assert_eq!(reports.len(), 3);
        let all_work: Vec<(u16, KindVerdict)> =
            KINDS.iter().map(|t| (t.kind, KindVerdict::Works)).collect();
        assert_eq!(reports[0].kinds, all_work, "{}", table(&reports));
        assert_eq!(reports[0].replaced, Some(true));
        assert_eq!(reports[0].expiry_honoured, Some(true));
        assert_eq!(reports[0].big_ghost, Some(KindVerdict::Works));
        let picky_r = &reports[1];
        assert_eq!(picky_r.verdict(30912), Some(KindVerdict::Refused));
        assert_eq!(picky_r.verdict(SIGN_IN), Some(KindVerdict::Refused));
        assert_eq!(picky_r.verdict(30913), Some(KindVerdict::Works));
        assert_eq!(picky_r.verdict(OFFER), Some(KindVerdict::Works));
        assert!(!reports[2].reached);
        assert!(
            reports[2]
                .kinds
                .iter()
                .all(|(_, v)| *v == KindVerdict::NoAnswer)
        );
        assert_eq!(
            summary(&picky_r.kinds).unwrap(),
            ("refuses Rooms, Sign-in".to_owned(), true)
        );
        assert_eq!(
            summary(&reports[0].kinds).unwrap(),
            ("every kind works".to_owned(), false)
        );
        // Saved, and read by the features.
        let d = dir("skip");
        let records: Vec<KindResult> = reports.iter().flat_map(RelayReport::records).collect();
        peck_session::save_relay_tests(&d, &records).unwrap();
        assert_eq!(
            peck_session::skip_refusing(&d, peck_session::public_rooms::KIND, urls.clone()),
            vec![good.clone(), gone.clone()],
            "rooms skip the relay that refused listings, not the one that wasn't there"
        );
        assert_eq!(
            peck_session::skip_refusing(&d, crate::daily_board::KIND, urls.clone()),
            urls,
            "the board keeps them all"
        );
        // Nothing the test sent is left on the relays.
        let relay = WsConnector.connect(&[good.clone()]);
        let leftovers = Task::spawn(async move {
            let all = Filter::new().kinds([Kind::Custom(30912), Kind::Custom(30913)]);
            fetch_unless_refused(relay.as_ref(), vec![all], STEP_TIMEOUT).await
        })
        .wait(Duration::from_secs(20))
        .unwrap();
        assert!(leftovers.reached());
        assert!(leftovers.events.is_empty(), "{:?}", leftovers.events);
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn the_row_summary_reads_plainly() {
        use KindVerdict::*;
        assert_eq!(summary(&[]), None);
        assert_eq!(
            summary(&[(30912, NoAnswer), (24133, NoAnswer)]),
            Some(("not reached".into(), true))
        );
        assert_eq!(
            summary(&[
                (30912, Works),
                (24133, Lost),
                (5, Ignored),
                (30913, Refused)
            ]),
            Some((
                "refuses Board · loses Sign-in · keeps deleted Delete".into(),
                true
            ))
        );
        let filler = filler(100);
        assert_eq!(filler.len(), 100);
    }

    /// The recorded run against the game's default relays (round 17's
    /// relay-probe.md). It sends throwaway test events that run out in five
    /// minutes. Needs the internet:
    /// `cargo test --release -p pecking-order live_relay_probe -- --ignored --nocapture`
    #[test]
    #[ignore = "sends test events to the public default relays"]
    fn live_relay_probe() {
        // PECK_PROBE_RELAYS (comma-separated) tests candidates instead.
        let urls: Vec<String> = match std::env::var("PECK_PROBE_RELAYS") {
            Ok(list) => peck_session::parse_relays(&list),
            Err(_) => peck_session::DEFAULT_RELAYS
                .iter()
                .map(|s| (*s).to_owned())
                .collect(),
        };
        let now = crate::account::unix_now();
        let reports = test_all(Arc::new(WsConnector), urls, now)
            .wait(Duration::from_secs(120))
            .expect("the test finishes");
        println!("tested at unix {now}\n\n{}", table(&reports));
        for r in &reports {
            println!("{}: {:?}", r.url, summary(&r.kinds));
        }
    }
}
