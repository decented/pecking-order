//! The window's side of public rooms ([`peck_session::public_rooms`]): the
//! list Join a match shows, and Quick play.
//!
//! The list listens on this player's relays while Join a match is open, and
//! for [`presence::EVERY`] after it is left, so a player stepping back and
//! forth reuses one subscription instead of dialling the relays each time
//! (the presence look's own pace). Only a player who may go online listens:
//! joining a listed room is a join by code, which needs a sign-in.

use crate::{presence, ui};
use peck_session::public_rooms::{Browser, Listed, NewerRoom, PublicRoom};
use std::path::{Path, PathBuf};
use std::time::Instant;

pub struct Public {
    dir: PathBuf,
    browser: Option<Browser>,
    /// When Join a match was left, while the list is still kept.
    left: Option<Instant>,
    /// The next room opened is listed (Quick play found none: "Host a
    /// public room").
    pub list_next: bool,
}

impl Public {
    pub fn new(dir: &Path) -> Public {
        Public {
            dir: dir.to_owned(),
            browser: None,
            left: None,
            list_next: false,
        }
    }
    /// The list on `browser` (an in-memory relay in tests).
    #[cfg(test)]
    pub fn with_browser(browser: Browser) -> Public {
        Public {
            dir: PathBuf::new(),
            browser: Some(browser),
            left: None,
            list_next: false,
        }
    }

    /// Once a frame: listen while `showing` (Join a match is open and this
    /// player may go online), stop [`presence::EVERY`] after.
    pub fn tick(&mut self, showing: bool, now: Instant, unix: u64) {
        if showing {
            self.left = None;
            self.browser
                .get_or_insert_with(|| Browser::on_relays(&self.dir))
                .poll(unix);
        } else if self.browser.is_some() {
            let left = *self.left.get_or_insert(now);
            if now.duration_since(left) >= presence::EVERY {
                self.browser = None;
                self.left = None;
            }
        }
    }

    /// The rooms open to join, fullest first.
    pub fn rooms(&self, unix: u64) -> Vec<PublicRoom> {
        self.browser
            .as_ref()
            .map(|b| b.rooms(unix))
            .unwrap_or_default()
    }

    /// Rooms listed on newer rules: shown greyed, never joined.
    pub fn newer(&self, unix: u64) -> Vec<NewerRoom> {
        self.browser
            .as_ref()
            .map(|b| b.newer(unix))
            .unwrap_or_default()
    }

    /// The builds those rooms need: what tells the game a newer one is out.
    pub fn newer_builds(&self, unix: u64) -> Vec<String> {
        self.newer(unix).into_iter().map(|r| r.build).collect()
    }

    /// The code of the room at `i` in the list, or of the fullest room.
    pub fn code(&self, i: Option<usize>, unix: u64) -> Option<String> {
        let rooms = self.rooms(unix);
        let room = match i {
            Some(i) => rooms.into_iter().nth(i),
            None => rooms.into_iter().next(),
        };
        room.map(|r| r.ad.code)
    }

    /// What Join a match and the lobby show.
    pub fn view(&self, unix: u64, online: bool, listed: Option<Listed>) -> ui::PublicView {
        ui::PublicView {
            rooms: self
                .rooms(unix)
                .into_iter()
                .map(|r| ui::PublicRow {
                    title: r.ad.row(),
                    build: r.ad.build,
                })
                .collect(),
            newer: self.newer(unix).iter().map(NewerRoom::row).collect(),
            relays: self.browser.as_ref().map(Browser::relays),
            signed_out: !online,
            listed,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use fray_net::relay::FakeRelayHub;
    use peck_session::public_rooms::{Lister, RoomAd, build};

    const T0: u64 = 1_800_000_000;

    fn ad(riders: u8, seats: u8, code: &str) -> RoomAd {
        RoomAd {
            arena: "The Coop".into(),
            mode: "Speed kills".into(),
            riders,
            seats,
            build: build().into(),
            rules: peck_session::VERSION,
            code: code.into(),
        }
    }

    /// Join a match lists a listed room as its row, and Quick play takes the
    /// fullest of three.
    #[test]
    fn join_lists_public_rooms_and_quick_play_takes_the_fullest() {
        let hub = FakeRelayHub::new();
        let mut public = Public::with_browser(Browser::new(Box::new(hub.client())));
        let now = Instant::now();
        let mut listers: Vec<Lister> = [(1, 16, "KMTRWA"), (6, 8, "KMTRWB"), (3, 16, "KMTRWC")]
            .into_iter()
            .map(|(riders, seats, code)| {
                let mut l = Lister::new(Box::new(hub.client()));
                l.tick(now, T0, Some(&ad(riders, seats, code)));
                l
            })
            .collect();
        public.tick(true, now, T0);
        let view = public.view(T0, true, None);
        let rows: Vec<&str> = view.rooms.iter().map(|r| r.title.as_str()).collect();
        assert_eq!(
            rows,
            [
                "The Coop · 6/8 · Speed kills",
                "The Coop · 3/16 · Speed kills",
                "The Coop · 1/16 · Speed kills"
            ]
        );
        assert_eq!(public.code(None, T0).as_deref(), Some("KMTRWB"));
        assert_eq!(public.code(Some(2), T0).as_deref(), Some("KMTRWA"));
        // The fullest closes: Quick play takes the next.
        listers.remove(1);
        public.tick(true, now, T0 + 1);
        assert_eq!(public.code(None, T0 + 1).as_deref(), Some("KMTRWC"));
        // Left for good: the subscription goes after the presence pace.
        public.tick(false, now, T0 + 2);
        assert!(public.browser.is_some());
        public.tick(false, now + presence::EVERY, T0 + 22);
        assert!(public.browser.is_none());
        assert!(public.rooms(T0 + 22).is_empty());
    }
}
