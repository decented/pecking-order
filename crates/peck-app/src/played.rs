//! "Played with": the signed-in riders you have shared a match with, kept on
//! this computer only, newest first. It is a shortcut to Add friend and
//! nothing else: being on it grants no invites, no inbox access and shares
//! nothing with anyone. Friends live in the played-with book (`account`).
//!
//! One private file per signed-in persona (`played-with/<persona hex>.json`,
//! mode 0600), so another player signing in on this computer starts with
//! their own list. Each entry keeps what Add friend needs later: the rider's
//! runtime key, attestation and inbox relays, exactly as the room showed them.

use peck_session::PeerPersona;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// Most riders kept; past this the least recently played is dropped.
pub const MAX_RIDERS: usize = 100;
/// Longest name kept.
const MAX_NAME: usize = 64;
const FILE_VERSION: u32 = 1;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Rider {
    /// Persona public key, hex.
    pub persona: String,
    /// Runtime key the room showed, hex.
    pub runtime: String,
    pub attestation: String,
    #[serde(default)]
    pub inbox_relays: Vec<String>,
    /// The name shown (empty: none known; the page shows the short npub).
    #[serde(default)]
    pub name: String,
    pub last_played: u64,
    pub games: u32,
}

impl Rider {
    /// The rider as a room showed them, for Add friend.
    pub fn peer(&self) -> Option<PeerPersona> {
        let bytes = from_hex(&self.runtime)?;
        Some(PeerPersona {
            pubkey: bytes.try_into().ok()?,
            attestation: Some(self.attestation.clone()),
            inbox_relays: self.inbox_relays.clone(),
        })
    }
}

#[derive(Serialize, Deserialize)]
struct File {
    version: u32,
    riders: Vec<Rider>,
}

pub struct PlayedWith {
    path: Option<PathBuf>,
    riders: Vec<Rider>,
}

impl PlayedWith {
    /// The list for this persona (hex), or an empty one nobody can save to.
    pub fn open(dir: &Path, owner: Option<&str>) -> PlayedWith {
        let Some(owner) =
            owner.filter(|o| o.len() == 64 && o.bytes().all(|b| b.is_ascii_hexdigit()))
        else {
            return PlayedWith {
                path: None,
                riders: Vec::new(),
            };
        };
        let path = dir.join("played-with").join(format!("{owner}.json"));
        let riders = std::fs::read_to_string(&path)
            .ok()
            .and_then(|t| serde_json::from_str::<File>(&t).ok())
            .filter(|f| f.version == FILE_VERSION)
            .map(|f| f.riders)
            .unwrap_or_default();
        let mut list = PlayedWith {
            path: Some(path),
            riders,
        };
        list.sort();
        list.riders.truncate(MAX_RIDERS);
        list
    }

    pub fn is_open_for(&self, dir: &Path, owner: Option<&str>) -> bool {
        match (owner, &self.path) {
            (Some(o), Some(p)) => *p == dir.join("played-with").join(format!("{o}.json")),
            (None, None) => true,
            _ => false,
        }
    }

    /// Newest first.
    pub fn riders(&self) -> &[Rider] {
        &self.riders
    }

    /// One shared match with this rider (persona hex, already verified),
    /// keeping their latest keys and name.
    pub fn record(&mut self, persona: &str, peer: &PeerPersona, name: &str, now: u64) {
        if self.path.is_none() {
            return;
        }
        let Some(att) = peer.attestation.clone() else {
            return;
        };
        let name: String = name
            .chars()
            .filter(|c| !c.is_control())
            .take(MAX_NAME)
            .collect();
        match self.riders.iter_mut().find(|r| r.persona == persona) {
            Some(r) => {
                r.runtime = to_hex(&peer.pubkey);
                r.attestation = att;
                r.inbox_relays = peer.inbox_relays.clone();
                if !name.is_empty() {
                    r.name = name;
                }
                r.last_played = r.last_played.max(now);
                r.games = r.games.saturating_add(1);
            }
            None => self.riders.push(Rider {
                persona: persona.to_owned(),
                runtime: to_hex(&peer.pubkey),
                attestation: att,
                inbox_relays: peer.inbox_relays.clone(),
                name,
                last_played: now,
                games: 1,
            }),
        }
        self.sort();
        self.riders.truncate(MAX_RIDERS);
        self.save();
    }

    /// A name learnt later (a lookup answered) for someone on the list.
    pub fn set_name(&mut self, persona: &str, name: &str) {
        if let Some(r) = self.riders.iter_mut().find(|r| r.persona == persona)
            && r.name != name
            && !name.is_empty()
        {
            r.name = name
                .chars()
                .filter(|c| !c.is_control())
                .take(MAX_NAME)
                .collect();
            self.save();
        }
    }

    pub fn remove(&mut self, persona: &str) {
        let before = self.riders.len();
        self.riders.retain(|r| r.persona != persona);
        if self.riders.len() != before {
            self.save();
        }
    }

    pub fn clear(&mut self) {
        self.riders.clear();
        if let Some(path) = &self.path {
            let _ = std::fs::remove_file(path);
        }
    }

    fn sort(&mut self) {
        self.riders.sort_by(|a, b| {
            b.last_played
                .cmp(&a.last_played)
                .then_with(|| a.persona.cmp(&b.persona))
        });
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
                    crate::diag!("played with: not saved ({})", e.kind());
                }
            }
            Err(_) => crate::diag!("played with: not saved"),
        }
    }
}

fn to_hex(b: &[u8]) -> String {
    b.iter().map(|x| format!("{x:02x}")).collect()
}

fn from_hex(s: &str) -> Option<Vec<u8>> {
    if s.len() % 2 != 0 {
        return None;
    }
    (0..s.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(s.get(i..i + 2)?, 16).ok())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWNER: &str = "aa00000000000000000000000000000000000000000000000000000000000000";
    const OTHER: &str = "bb00000000000000000000000000000000000000000000000000000000000000";

    fn peer(b: u8) -> PeerPersona {
        PeerPersona {
            pubkey: [b; 32],
            attestation: Some(format!("att{b}")),
            inbox_relays: vec!["wss://relay.example".into()],
        }
    }

    fn dir(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("peck-played-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        d
    }

    #[test]
    fn newest_first_counted_and_kept_per_owner() {
        let d = dir("order");
        let mut l = PlayedWith::open(&d, Some(OWNER));
        l.record("p1", &peer(1), "Kit", 100);
        l.record("p2", &peer(2), "", 200);
        l.record("p1", &peer(3), "", 300);
        let r = l.riders();
        assert_eq!(r[0].persona, "p1");
        assert_eq!(r[0].games, 2);
        assert_eq!(r[0].name, "Kit", "an empty name keeps the known one");
        assert_eq!(r[0].peer().unwrap().pubkey, [3; 32], "latest keys kept");
        assert_eq!(r[1].persona, "p2");

        let again = PlayedWith::open(&d, Some(OWNER));
        assert_eq!(again.riders(), l.riders(), "it survives a restart");
        assert!(
            PlayedWith::open(&d, Some(OTHER)).riders().is_empty(),
            "another player's list is separate"
        );
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = std::fs::metadata(d.join("played-with").join(format!("{OWNER}.json")))
                .unwrap()
                .permissions()
                .mode();
            assert_eq!(mode & 0o077, 0, "private to this user");
        }
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn capped_removable_and_clearable() {
        let d = dir("cap");
        let mut l = PlayedWith::open(&d, Some(OWNER));
        for i in 0..(MAX_RIDERS as u64 + 5) {
            l.record(&format!("p{i:03}"), &peer(1), "", i);
        }
        assert_eq!(l.riders().len(), MAX_RIDERS);
        assert!(
            !l.riders().iter().any(|r| r.persona == "p000"),
            "the oldest goes first"
        );
        l.remove("p104");
        assert_eq!(l.riders()[0].persona, "p103");
        l.clear();
        assert!(l.riders().is_empty());
        assert!(
            PlayedWith::open(&d, Some(OWNER)).riders().is_empty(),
            "clear removes the file"
        );
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn signed_out_keeps_nothing() {
        let d = dir("anon");
        let mut l = PlayedWith::open(&d, None);
        l.record("p1", &peer(1), "Kit", 1);
        assert!(l.riders().is_empty());
        assert!(!d.exists());
    }
}
