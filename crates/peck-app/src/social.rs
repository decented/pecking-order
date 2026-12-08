//! The window's side of friends and Keeps: what it remembers between frames
//! and what the Friends, My Keeps and passes pages are shown. The rules live
//! in `account` (friends, friend links), `keeps` (My Keeps) and `passes`
//! (this player's own Keep).

use crate::ui::{self, Page};
use crate::{account, keeps, passes};
use decented_signet::PlayedWithEntry;
use peck_session::PeerPersona;
use std::path::{Path, PathBuf};
use std::time::Instant;

/// A link another launch handed to this window (`open-link` in the data
/// folder, mode 0600: a pass link holds its secret). Read and removed at once.
pub const INBOX: &str = "open-link";

pub struct Social {
    /// This player's own Keep: the passes it gives out.
    pub passes: passes::Passes,
    /// My Keeps, as last read from `keeps.json`.
    pub keeps: Vec<keeps::Keep>,
    /// The Keep being joined with a pass: saved to My Keeps once seated.
    pub joining: Option<([u8; 32], [u8; 32])>,
    /// That pass join's search: the rooms on this network, then the relays.
    pub keep_search: Option<keeps::Search>,
    /// Why its last attempt failed.
    pub keep_failed: Option<String>,
    /// "Sam's Keep is in My Keeps": a Keep sent this rider a pass back.
    pub keep_saved: Option<String>,
    /// Signed-in riders met in this room (their attestations verified), for
    /// Add friend. Kept after they leave, until the next room.
    pub met: Vec<PeerPersona>,
    /// The pass just made on the passes page.
    pub pass_made: Option<String>,
    pub keep_notice: Option<String>,
    /// The friend link just made, as the line to copy.
    pub friend_link: Option<String>,
    /// A friend link opened here, waiting for Send.
    pub link_opened: Option<decented_signet::FriendLink>,
    /// Where Back goes from Friends and My Keeps, and from the passes page.
    pub before: Page,
    pub before_passes: Page,
    /// Where Back goes from Played with.
    pub before_played: Page,
    /// When the link inbox was last looked at.
    pub inbox_at: Instant,
    /// A link that arrived while a match was on: opened after it.
    pub pending_link: Option<String>,
    /// Riders told "I have added you", by room key and their runtime key.
    pub told: std::collections::BTreeSet<([u8; 32], [u8; 32])>,
    /// When the riders in the room were last looked at for that; `None`
    /// looks again at once (a friend was just added).
    pub added_at: Option<Instant>,
}

impl Social {
    pub fn open(dir: &Path) -> Social {
        Social {
            passes: passes::Passes::open(dir),
            keeps: Vec::new(),
            joining: None,
            keep_search: None,
            keep_failed: None,
            keep_saved: None,
            met: Vec::new(),
            pass_made: None,
            keep_notice: None,
            friend_link: None,
            link_opened: None,
            before: Page::Home,
            before_passes: Page::Home,
            before_played: Page::Home,
            inbox_at: Instant::now(),
            pending_link: None,
            told: Default::default(),
            added_at: None,
        }
    }

    /// A new room: forget who was met in the last one.
    pub fn new_room(&mut self) {
        self.met.clear();
        self.joining = None;
        self.keep_search = None;
        self.keep_failed = None;
        self.keep_saved = None;
    }

    /// Note the signed-in riders seen in this room (attestation verified).
    pub fn meet(&mut self, peers: impl IntoIterator<Item = PeerPersona>) {
        for p in peers {
            if account::verify_peer(&p).is_some() && !self.met.iter().any(|m| m.pubkey == p.pubkey) {
                self.met.push(p);
            }
        }
    }
}

/// Friends in the order the pages list them: most recently played first.
pub fn friends(a: &account::Account) -> Vec<PlayedWithEntry> {
    let mut list = a.played_with();
    list.sort_by(|x, y| {
        y.last_played
            .cmp(&x.last_played)
            .then_with(|| x.persona.cmp(&y.persona))
    });
    list
}

/// Hand a link to the window that is already open (`--join`-style launch
/// while a game runs). The file is private: a pass link holds its secret.
pub fn forward(dir: &Path, link: &str) -> std::io::Result<()> {
    passes::write_private_atomic(&dir.join(INBOX), link.trim())
}

/// A link another launch left for this window, taken out of the inbox.
pub fn take_forwarded(dir: &Path) -> Option<String> {
    let path: PathBuf = dir.join(INBOX);
    let text = std::fs::read_to_string(&path).ok();
    if text.is_some() {
        let _ = std::fs::remove_file(&path);
    }
    text.map(|t| t.trim().to_owned()).filter(|t| !t.is_empty() && t.len() <= 8192)
}

/// What the Friends and Keeps pages show this frame.
pub fn view(
    a: &mut account::Account,
    s: &Social,
    room_code: Option<&str>,
    a_give_back: bool,
) -> ui::SocialView {
    let now = account::unix_now();
    let book = friends(a);
    let friends = book
        .iter()
        .map(|e| ui::FriendRow {
            name: account::friend_label(e),
            games: e.games,
            both_ways: e.persona_key().is_some_and(|k| a.has_added_me(&k)),
        })
        .collect();
    let mut met = Vec::new();
    for p in &s.met {
        if let Some(c) = a.check(p) {
            met.push(ui::MetRow {
                name: c.name,
                friend: a.is_friend(&c.info.persona),
                added_you: a.has_added_me(&c.info.persona),
            });
        }
    }
    let names: Vec<(String, String)> = book
        .iter()
        .map(|e| (e.persona.clone(), account::friend_label(e)))
        .collect();
    let name = |hex: &str| {
        names
            .iter()
            .find(|(k, _)| k == hex)
            .map(|(_, n)| n.clone())
            .unwrap_or_else(|| {
                nostr::PublicKey::from_hex(hex)
                    .map(|k| decented_signet::contacts::short_npub(&k))
                    .unwrap_or_else(|_| "a rider".into())
            })
    };
    let hellos = a.friend_hellos();
    let played = a
        .played_riders()
        .into_iter()
        .map(|r| {
            let persona = nostr::PublicKey::from_hex(&r.persona).ok();
            let status = if persona.is_some_and(|k| a.is_friend(&k)) {
                ui::PlayedStatus::Friend
            } else if let Some(h) = hellos.iter().position(|h| Some(h.persona) == persona) {
                ui::PlayedStatus::AskedYou(h)
            } else if persona.is_some_and(|k| a.has_added_me(&k)) {
                ui::PlayedStatus::AddBack
            } else {
                ui::PlayedStatus::Add
            };
            let name = if r.name.is_empty() {
                persona
                    .map(|k| decented_signet::contacts::short_npub(&k))
                    .unwrap_or_else(|| "a rider".into())
            } else {
                r.name.clone()
            };
            let games = match r.games {
                1 => "1 match".to_owned(),
                n => format!("{n} matches"),
            };
            ui::PlayedRow {
                name,
                detail: format!("{games} · {}", keeps::ago(r.last_played, now)),
                status,
            }
        })
        .collect();
    ui::SocialView {
        friends,
        met,
        played,
        hellos: a
            .friend_hellos()
            .into_iter()
            .map(|h| {
                if h.name.is_empty() {
                    decented_signet::contacts::short_npub(&h.persona)
                } else {
                    h.name
                }
            })
            .collect(),
        friend_link: s.friend_link.clone(),
        link_opened: s.link_opened.as_ref().map(|_| a.friend_name().unwrap_or_else(|| "Someone".into())),
        room_code: room_code.map(str::to_owned),
        keeps: s
            .keeps
            .iter()
            .map(|k| ui::KeepRow {
                name: k.name.clone(),
                when: format!("Last in {}", keeps::ago(k.last_joined, now)),
            })
            .collect(),
        passes: s.passes.rows(now, &a.runtime_key(), &name),
        passes_problem: s.passes.problem(),
        pass_made: s.pass_made.clone(),
        keep_notice: s.keep_notice.clone(),
        keep_saved: s.keep_saved.clone(),
        give_back: a_give_back,
    }
}
