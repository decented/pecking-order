//! "They added me": which friends have this player in their own played-with
//! book, so the Friends page can say "Friends both ways" and Played with can
//! offer "Add back".
//!
//! Nothing here is published. While two signed-in riders share a room, each
//! game tells the other, through the host, one thing and only for riders it
//! has added: "I have added you". That is a small Nostr event signed with the
//! sender's runtime key (the key its My Signet attestation vouches for),
//! naming the recipient's persona, this game and the room's host key, with
//! the time. The recipient checks it against the attestation the sender
//! showed in the room, so a host can't make one up or pass one on to someone
//! else. A game invite that reaches you, or a friend link they accepted, says
//! the same and counts too.
//!
//! What the game learns is kept on this computer, one private file per
//! signed-in persona (`added-me/<persona hex>.json`, mode 0600), capped, and
//! a rider is dropped from it when you remove them as a friend.

use nostr::{Event, EventBuilder, JsonUtil, Keys, Kind, PublicKey, Tag, Timestamp};
use peck_session::PeerPersona;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The statement's kind: in the ephemeral range, as it is never published.
pub const ADDED_YOU_KIND: u16 = 20420;
/// What the statement says.
const ADDED_YOU_CONTENT: &str = "added-you";
/// How old a statement may be, and how far ahead of this clock.
pub const ADDED_YOU_MAX_AGE: u64 = 60 * 60;
const CLOCK_SKEW: u64 = 5 * 60;
/// Most riders remembered.
pub const MAX_ENTRIES: usize = 500;
const FILE_VERSION: u32 = 1;

/// How we learnt that they added us.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum How {
    /// They said so in a room ("I have added you", signed).
    Room,
    /// Their game invite reached us: only riders in their book can send one.
    Invite,
    /// They added us from our friend link.
    Link,
}

fn tag(parts: [&str; 2]) -> Tag {
    Tag::parse(parts).expect("two-element tag always parses")
}

fn first_tag<'a>(ev: &'a Event, name: &str) -> Option<&'a str> {
    ev.tags.iter().find_map(|t| {
        let s = t.as_slice();
        (s.len() >= 2 && s[0] == name).then(|| s[1].as_str())
    })
}

/// "I have added you", signed by `runtime` (this install's attested key), for
/// the persona `to`, in the room whose host key is `room`.
pub fn statement(
    runtime: &Keys,
    app_id: &str,
    to: &PublicKey,
    room: &[u8; 32],
    now: u64,
) -> Option<String> {
    let ev = EventBuilder::new(Kind::Custom(ADDED_YOU_KIND), ADDED_YOU_CONTENT)
        .tags([
            tag(["p", &to.to_hex()]),
            tag(["d", app_id]),
            tag(["room", &hex(room)]),
        ])
        .custom_created_at(Timestamp::from(now))
        .sign_with_keys(runtime)
        .ok()?;
    let json = ev.as_json();
    (json.len() <= peck_session::MAX_ADDED_YOU).then_some(json)
}

/// Check a statement passed on by the host: signed by the runtime key of one
/// of `riders` (whose attestation must verify for that key, for this game, in
/// date), for `me` (this player's persona), in the room `room`, recent. The
/// sender's persona, or `None`.
pub fn check(
    json: &str,
    riders: &[PeerPersona],
    app_id: &str,
    me: &PublicKey,
    room: &[u8; 32],
    now: u64,
) -> Option<PublicKey> {
    if json.len() > peck_session::MAX_ADDED_YOU {
        return None;
    }
    let ev: Event = serde_json::from_str(json).ok()?;
    if ev.kind != Kind::Custom(ADDED_YOU_KIND)
        || ev.content != ADDED_YOU_CONTENT
        || first_tag(&ev, "d") != Some(app_id)
        || first_tag(&ev, "p") != Some(me.to_hex().as_str())
        || first_tag(&ev, "room") != Some(hex(room).as_str())
    {
        return None;
    }
    let at = ev.created_at.as_secs();
    if at.saturating_add(ADDED_YOU_MAX_AGE) < now || at > now.saturating_add(CLOCK_SKEW) {
        return None;
    }
    ev.verify().ok()?;
    let sender = riders.iter().find(|r| r.pubkey == ev.pubkey.to_bytes())?;
    let att = sender.attestation.as_deref()?;
    let info = decented_signet::verify_attestation(app_id, att.as_bytes(), &ev.pubkey, now).ok()?;
    (info.persona != *me).then_some(info.persona)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
struct Entry {
    /// Their persona, hex.
    persona: String,
    /// When we first learnt it.
    since: u64,
    how: How,
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    riders: Vec<Entry>,
}

/// The riders known to have added this player, for one signed-in persona.
pub struct AddedMe {
    path: Option<PathBuf>,
    riders: Vec<Entry>,
}

impl AddedMe {
    fn path(dir: &Path, owner: &str) -> PathBuf {
        dir.join("added-me").join(format!("{owner}.json"))
    }

    /// The list for this persona (hex), or an empty one nobody can save to.
    pub fn open(dir: &Path, owner: Option<&str>) -> AddedMe {
        let Some(owner) =
            owner.filter(|o| o.len() == 64 && o.bytes().all(|b| b.is_ascii_hexdigit()))
        else {
            return AddedMe {
                path: None,
                riders: Vec::new(),
            };
        };
        let path = Self::path(dir, owner);
        let mut riders: Vec<Entry> = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<File>(&t).ok())
            .filter(|f| f.version == FILE_VERSION)
            .map(|f| f.riders)
            .unwrap_or_default();
        riders.truncate(MAX_ENTRIES);
        AddedMe {
            path: Some(path),
            riders,
        }
    }

    pub fn is_open_for(&self, dir: &Path, owner: Option<&str>) -> bool {
        match (owner, &self.path) {
            (Some(o), Some(p)) => *p == Self::path(dir, o),
            (None, None) => true,
            _ => false,
        }
    }

    pub fn contains(&self, persona: &str) -> bool {
        self.riders.iter().any(|r| r.persona == persona)
    }

    /// Note that `persona` (hex) has added this player. `true` when it is news.
    pub fn insert(&mut self, persona: &str, how: How, now: u64) -> bool {
        if self.path.is_none() || self.contains(persona) {
            return false;
        }
        self.riders.push(Entry {
            persona: persona.to_owned(),
            since: now,
            how,
        });
        if self.riders.len() > MAX_ENTRIES {
            // The oldest news goes first.
            self.riders.sort_by_key(|r| std::cmp::Reverse(r.since));
            self.riders.truncate(MAX_ENTRIES);
        }
        self.save();
        true
    }

    pub fn remove(&mut self, persona: &str) {
        let before = self.riders.len();
        self.riders.retain(|r| r.persona != persona);
        if self.riders.len() != before {
            self.save();
        }
    }

    fn save(&self) {
        let Some(path) = &self.path else { return };
        let file = File {
            version: FILE_VERSION,
            riders: self.riders.clone(),
        };
        match serde_json::to_string_pretty(&file) {
            Ok(text) => {
                if let Err(e) = crate::passes::write_private_atomic(path, &text) {
                    crate::diag!("added me: not saved ({})", e.kind());
                }
            }
            Err(_) => crate::diag!("added me: not saved"),
        }
    }
}

fn hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use decented_signet::attestation::unsigned_attestation;

    const APP: &str = crate::account::APP_ID;
    const ROOM: [u8; 32] = [5; 32];

    /// A signed-in rider: persona keys, runtime keys, and what a room shows.
    struct Rider {
        persona: Keys,
        runtime: Keys,
    }
    impl Rider {
        fn new() -> Rider {
            Rider {
                persona: Keys::generate(),
                runtime: Keys::generate(),
            }
        }
        fn shown(&self, now: u64) -> PeerPersona {
            let att = unsigned_attestation(
                APP,
                &self.persona.public_key(),
                &self.runtime.public_key(),
                now,
            )
            .sign_with_keys(&self.persona)
            .unwrap();
            PeerPersona {
                pubkey: self.runtime.public_key().to_bytes(),
                attestation: Some(att.as_json()),
                inbox_relays: vec![],
            }
        }
    }

    fn now() -> u64 {
        crate::account::unix_now()
    }

    #[test]
    fn a_statement_from_a_rider_in_the_room_names_them() {
        let (sam, alex) = (Rider::new(), Rider::new());
        let me = alex.persona.public_key();
        let t = now();
        let s = statement(&sam.runtime, APP, &me, &ROOM, t).unwrap();
        assert!(s.len() <= peck_session::MAX_ADDED_YOU);
        let riders = [sam.shown(t)];
        assert_eq!(
            check(&s, &riders, APP, &me, &ROOM, t),
            Some(sam.persona.public_key())
        );
        // Still good a while later, not after an hour.
        assert!(check(&s, &riders, APP, &me, &ROOM, t + 600).is_some());
        assert!(check(&s, &riders, APP, &me, &ROOM, t + ADDED_YOU_MAX_AGE + 1).is_none());
    }

    #[test]
    fn a_host_cannot_forge_or_redirect_a_statement() {
        let (sam, alex, host, kim) = (Rider::new(), Rider::new(), Rider::new(), Rider::new());
        let me = alex.persona.public_key();
        let t = now();
        let riders = [sam.shown(t)];
        // The host signs one itself and claims it is Sam's: its key is not
        // the one Sam's attestation vouches for.
        let made = statement(&host.runtime, APP, &me, &ROOM, t).unwrap();
        assert_eq!(check(&made, &riders, APP, &me, &ROOM, t), None);
        // Nor can it show Sam's attestation under its own key.
        let stolen = PeerPersona {
            pubkey: host.runtime.public_key().to_bytes(),
            ..sam.shown(t)
        };
        assert_eq!(check(&made, &[stolen], APP, &me, &ROOM, t), None);
        // Or pair Sam's key with someone else's attestation.
        let mismatched = PeerPersona {
            pubkey: sam.runtime.public_key().to_bytes(),
            ..kim.shown(t)
        };
        let real = statement(&sam.runtime, APP, &me, &ROOM, t).unwrap();
        assert_eq!(check(&real, &[mismatched], APP, &me, &ROOM, t), None);
        // Sam's statement for Kim doesn't count for Alex; nor in another room,
        // nor for another game.
        let for_kim = statement(&sam.runtime, APP, &kim.persona.public_key(), &ROOM, t).unwrap();
        assert_eq!(check(&for_kim, &riders, APP, &me, &ROOM, t), None);
        assert_eq!(check(&real, &riders, APP, &me, &[6; 32], t), None);
        let other_game = statement(&sam.runtime, "other-game", &me, &ROOM, t).unwrap();
        assert_eq!(check(&other_game, &riders, APP, &me, &ROOM, t), None);
        // Changed after signing: the signature no longer holds.
        let tampered = real.replace(&me.to_hex(), &kim.persona.public_key().to_hex());
        let kim_me = kim.persona.public_key();
        assert_eq!(check(&tampered, &riders, APP, &kim_me, &ROOM, t), None);
        // From the future, or garbage.
        let early = statement(&sam.runtime, APP, &me, &ROOM, t + 3600).unwrap();
        assert_eq!(check(&early, &riders, APP, &me, &ROOM, t), None);
        assert_eq!(check("not json", &riders, APP, &me, &ROOM, t), None);
        // A statement from a rider with no sign-in in the room is nobody's.
        let anon = PeerPersona {
            attestation: None,
            ..sam.shown(t)
        };
        assert_eq!(check(&real, &[anon], APP, &me, &ROOM, t), None);
    }

    /// The statement through a real relay (rust-nostr's relay builder on
    /// 127.0.0.1) and the game's websocket client: the game passes it
    /// through the host, not a relay, but an ephemeral kind 20420 sent to a
    /// listening rider arrives intact and still checks.
    #[test]
    fn a_statement_survives_a_real_relay() {
        use decented_signet::relay::{Connector, RelayMsg, Task, WsConnector};
        use nostr::Filter;
        use std::time::Duration;
        let (_relay, url) = crate::relay_test::local_relay::start(&[]);
        let (sam, alex) = (Rider::new(), Rider::new());
        let me = alex.persona.public_key();
        let t = now();
        let text = statement(&sam.runtime, APP, &me, &ROOM, t).unwrap();
        let ev = Event::from_json(&text).unwrap();
        let relay = WsConnector.connect(&[url]);
        let filter = Filter::new().kind(Kind::Custom(ADDED_YOU_KIND)).pubkey(me);
        let got = Task::spawn(async move {
            let mut sub = relay.subscribe(vec![filter]);
            // Stored events first (none: it is ephemeral), then live.
            while let Some(m) = sub.recv().await {
                if matches!(m, RelayMsg::Eose) {
                    break;
                }
            }
            let sent = relay.publish_acked(&ev).wait(Duration::from_secs(8)).await;
            if !sent.succeeded() {
                return None;
            }
            loop {
                match tokio::time::timeout(Duration::from_secs(8), sub.recv()).await {
                    Ok(Some(RelayMsg::Event(e))) => return Some(e.as_json()),
                    Ok(Some(RelayMsg::Eose)) => {}
                    _ => return None,
                }
            }
        })
        .wait(Duration::from_secs(30))
        .flatten()
        .expect("the statement came back");
        assert_eq!(got, text);
        assert_eq!(
            check(&got, &[sam.shown(t)], APP, &me, &ROOM, t),
            Some(sam.persona.public_key())
        );
    }

    #[test]
    fn kept_per_persona_privately_and_capped() {
        let d = std::env::temp_dir().join(format!("peck-added-me-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let owner = "aa".repeat(32);
        let mut l = AddedMe::open(&d, Some(&owner));
        assert!(l.insert("p1", How::Room, 1));
        assert!(!l.insert("p1", How::Invite, 2), "already known");
        assert!(
            AddedMe::open(&d, Some(&owner)).contains("p1"),
            "it survives a restart"
        );
        assert!(!AddedMe::open(&d, Some(&"bb".repeat(32))).contains("p1"));
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(d.join("added-me").join(format!("{owner}.json")))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "private to this user");
        }
        l.remove("p1");
        assert!(!AddedMe::open(&d, Some(&owner)).contains("p1"));
        for i in 0..(MAX_ENTRIES as u64 + 10) {
            l.insert(&format!("q{i}"), How::Room, 10 + i);
        }
        assert_eq!(l.riders.len(), MAX_ENTRIES);
        assert!(!l.contains("q0") && l.contains(&format!("q{}", MAX_ENTRIES + 9)));
        let mut anon = AddedMe::open(&d, None);
        assert!(!anon.insert("p", How::Room, 1), "signed out keeps nothing");
        let _ = std::fs::remove_dir_all(&d);
    }
}
