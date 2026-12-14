//! Back into the room on its own after the link drops.
//!
//! A host holds a dropped rider's seat for [`SEAT_HOLD`], keyed by the
//! runtime key the rider joined with (see `held`). A [`Client`] made with
//! [`Client::with_reconnect`] remembers how it reached the room and that key.
//! When its link times out or breaks while it is seated and the match is not
//! over, [`Client::poll`] says nothing is wrong: the client keeps its last
//! frame and its seat number, and dials the same room again, as the same key,
//! until it is seated or the hold has run out ([`Client::reconnecting`]).
//! Only then does `poll` give the error.
//!
//! **Join protocol.** Each attempt sends the same versioned hello used for
//! an ordinary join and waits for its seat reply. The host gives a held seat
//! back to the same key. If the seat expired and the host admits the guest,
//! the host assigns a new rider. The client starts input numbers at 1 again
//! on the new link and draws the old view until the fresh view is ready.
//! Combat history can carry over when the seat and round both match.
//!
//! **Tokens.** A LAN room's admission token changes between matches. A
//! client that dialled an address listens to the LAN beacon while it
//! reconnects and dials with the token the room now advertises; a room's own
//! window is told the token by its host ([`Client::set_lan_token`]). A room
//! code, and a Keep pass, stay the same for the room's life.

use super::*;

/// Attempts start no more often than this.
pub const REDIAL_EVERY: Duration = Duration::from_secs(2);
/// How long an attempt through the relays may take before the next one: a
/// relay rendezvous takes seconds, where a direct dial takes milliseconds.
const RELAY_PATIENCE: Duration = Duration::from_secs(20);

/// What the host says when a hello never came: worth another try.
pub(super) const JOIN_TIMED_OUT: &str = "Join timed out";

/// How a client reached its room: enough to dial it again.
pub(super) enum Way {
    /// A room's address and the LAN token (or a Keep pass's day token).
    Addr(SocketAddr, String),
    /// An internet room's code, through the relays.
    Code(String),
    /// A Keep, through the relays, with a pass.
    Invite {
        host_key: [u8; 32],
        secret: [u8; 32],
    },
}

/// How to dial the room again: the way, the settings and the same key.
/// Never logged: it holds the key and any pass.
pub(super) struct Redial {
    pub(super) cfg: net::NetConfig,
    pub(super) identity: Identity,
    pub(super) way: Way,
}
impl Redial {
    pub(super) fn dial(&self) -> net::ClientHandle {
        match &self.way {
            Way::Addr(addr, token) => net::join_addr(&self.cfg, &self.identity, *addr, token),
            Way::Code(code) => net::join(&self.cfg, &self.identity, code),
            Way::Invite { host_key, secret } => {
                net::join_invite(&self.cfg, &self.identity, secret, *host_key)
            }
        }
    }
    fn patience(&self) -> Duration {
        match self.way {
            Way::Addr(..) => REDIAL_EVERY,
            _ => RELAY_PATIENCE,
        }
    }
}

/// A reconnect under way.
pub(super) struct Reconnect {
    dropped: Instant,
    until: Instant,
    /// Why the link went, for the error if the room can't be reached again.
    why: String,
    /// When the attempt under way started; `None` before the first.
    attempt: Option<Instant>,
    /// The attempt under way reached the host and said its hello.
    pub(super) connected: bool,
    /// The attempt under way ended.
    pub(super) failed: bool,
    /// From the new seat reply until the first frame and score history.
    /// The old view is drawn meanwhile.
    pub(super) fresh: Option<ClientView>,
    /// The seat reply came while the room was in its lobby.
    pub(super) lobby: bool,
    /// Rooms heard on this network, for a LAN room's new token.
    beacon: Option<net::LanBrowser>,
}

/// A reconnect as the app shows it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Reconnecting {
    /// When this client noticed the link go.
    pub dropped: Instant,
    /// When it stops trying: the seat hold after the drop.
    pub until: Instant,
}
impl Reconnecting {
    /// Whole seconds left, rounded up (0 once it has run out).
    pub fn seconds_left(&self, now: Instant) -> u64 {
        let left = self.until.saturating_duration_since(now);
        left.as_secs() + u64::from(left.subsec_nanos() > 0)
    }
}

/// Whether a link that ended this way may be dialled again.
pub(super) fn worth_redialling(reason: &net::DisconnectReason) -> bool {
    match reason {
        net::DisconnectReason::TimedOut
        | net::DisconnectReason::ConfirmTimeout
        | net::DisconnectReason::Error(_) => true,
        net::DisconnectReason::KickedWith(text) => text == JOIN_TIMED_OUT,
        net::DisconnectReason::HostLeft | net::DisconnectReason::Kicked => false,
    }
}

/// Whether a join attempt that failed this way is worth another.
pub(super) fn worth_another(reason: &net::FailReason) -> bool {
    matches!(
        reason,
        net::FailReason::PunchFailed
            | net::FailReason::Network(_)
            | net::FailReason::RelayUnreachable
            | net::FailReason::NoAnswer
            | net::FailReason::NoLinkAnswer
            // The match ended meanwhile: the room opens again for the next.
            | net::FailReason::RoomClosed
    )
}

impl Client {
    /// Reconnect on its own when the link drops while seated, as described
    /// in this module. Only for a client that knows how it was dialled.
    pub fn with_reconnect(mut self) -> Self {
        self.reconnect = self.redial.is_some();
        self
    }
    /// The reconnect under way, if the link dropped.
    pub fn reconnecting(&self) -> Option<Reconnecting> {
        self.back.as_ref().map(|b| Reconnecting {
            dropped: b.dropped,
            until: b.until,
        })
    }
    /// The room's LAN token now (it changes between matches): the next
    /// redial of an address uses it.
    pub fn set_lan_token(&mut self, token: &str) {
        if let Some(Redial {
            way: Way::Addr(_, old),
            ..
        }) = &mut self.redial
            && old != token
        {
            token.clone_into(old);
        }
    }
    /// The host has said it holds a dropped rider's seat: it named the
    /// seats ([`seats::ROOM_SEATS`]), as a 0.9.59 or later host does. An
    /// older host lets a dropped rider go at once, so a reconnect there is a
    /// new rider.
    pub fn host_holds_seats(&self) -> bool {
        !self.seats.is_empty()
    }
    /// The LAN token the next redial of an address would use (as the beacon
    /// last told it, while reconnecting).
    pub fn lan_token(&self) -> Option<&str> {
        match &self.redial {
            Some(Redial {
                way: Way::Addr(_, token),
                ..
            }) if self.pin.is_none() => Some(token),
            _ => None,
        }
    }
    pub(super) fn set_redial(&mut self, redial: Redial) {
        self.redial = Some(redial);
    }

    /// The link dropped while seated: start dialling again, if this client
    /// does. `false` when it doesn't.
    pub(super) fn start_reconnect(&mut self, why: String) -> bool {
        if !self.reconnect
            || self.id.is_none()
            || self.view.finished.is_some()
            || self.redial.is_none()
        {
            return false;
        }
        let dropped = Instant::now();
        let beacon = match &self.redial {
            Some(Redial {
                way: Way::Addr(..),
                cfg,
                ..
            }) if self.pin.is_none() => Some(net::lan_browse(cfg)),
            _ => None,
        };
        self.back = Some(Reconnect {
            dropped,
            until: dropped + SEAT_HOLD,
            why,
            attempt: None,
            connected: false,
            failed: false,
            fresh: None,
            lobby: false,
            beacon,
        });
        self.status = "Reconnecting…".into();
        true
    }

    /// Start the next attempt when one is due; the error once the hold has
    /// run out.
    pub(super) fn redial_if_due(&mut self) -> Result<()> {
        let (Some(back), Some(redial)) = (&mut self.back, &mut self.redial) else {
            return Ok(());
        };
        let now = Instant::now();
        if now >= back.until {
            let why = std::mem::take(&mut back.why);
            self.back = None;
            // The seat is gone: no Rejoin to offer.
            self.link_lost = false;
            let why = why.trim_end_matches(" You can join again.");
            return Err(format!("Couldn't get back into the room in time. {why}").into());
        }
        // A LAN room's token as it advertises it now.
        if let (Some(beacon), Way::Addr(addr, token)) = (&mut back.beacon, &mut redial.way) {
            if let Some(room) = beacon.poll().into_iter().find(|r| same_room(r.addr, *addr)) {
                *token = room.token;
            }
        }
        let due = match back.attempt {
            None => true,
            Some(started) => {
                let stale = back.failed
                    || (!back.connected && now.duration_since(started) >= redial.patience());
                stale && now.duration_since(started) >= REDIAL_EVERY
            }
        };
        if due {
            back.attempt = Some(now);
            back.connected = false;
            back.failed = false;
            back.fresh = None;
            back.lobby = false;
            self.handle = redial.dial();
        }
        Ok(())
    }

    /// Back in the seat once the new link has drawn the match (or the
    /// lobby): its view takes over.
    pub(super) fn finish_reconnect(&mut self) {
        let Some(back) = &mut self.back else {
            return;
        };
        let done = back.lobby
            || back
                .fresh
                .as_mut()
                .is_some_and(|v| v.resume_kill_history(&self.view) != HistoryRecovery::Pending);
        if done && let Some(fresh) = back.fresh.take() {
            self.view = fresh;
            self.advanced = 0;
            self.retry_ticks = 0;
            self.back = None;
            self.link_lost = false;
            self.status.clear();
        }
    }
}

/// A seat number can survive a rematch. Restore per-round progress only
/// after the combat log establishes that this is still the same round.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HistoryRecovery {
    Pending,
    Unconfirmed,
    Restored,
}

impl ClientView {
    /// Reconcile a held seat once after automatic reconnect or explicit Rejoin.
    /// On Pending, keep the old log and try again after the next poll.
    pub fn resume_kill_history(&mut self, previous: &Self) -> HistoryRecovery {
        let Some(frame) = &self.latest else {
            return HistoryRecovery::Pending;
        };
        if previous.kills.records().is_empty()
            || previous
                .latest
                .as_ref()
                .is_none_or(|old| old.id != frame.id)
        {
            return HistoryRecovery::Unconfirmed;
        }
        // A lossy frame can beat the reliable feed. The host sends the
        // catch-up window (if any) before its first standings page.
        if self.scores.is_empty() {
            return HistoryRecovery::Pending;
        }
        if preserve_kill_history(previous, self) {
            HistoryRecovery::Restored
        } else {
            HistoryRecovery::Unconfirmed
        }
    }
}

/// A held seat keeps its combat history. A seat number can also survive a
/// rematch, so require evidence from the old round before merging its log.
fn preserve_kill_history(previous: &ClientView, fresh: &mut ClientView) -> bool {
    let (Some(old), Some(new)) = (&previous.latest, &fresh.latest) else {
        return false;
    };
    if old.id != new.id
        || old.arena.map != new.arena.map
        || old.twists != new.twists
        || new.tick < old.tick
        || matches!((previous.started, fresh.started), (Some(a), Some(b)) if a != b)
    {
        return false;
    }
    let previous_records = previous.kills.records();
    let mut overlap = false;
    for record in fresh.kills.records() {
        if let Ok(index) = previous_records.binary_search_by_key(&record.seq, |r| r.seq) {
            if previous_records[index] != *record {
                return false;
            }
            overlap = true;
        }
    }
    // Busy matches can roll the entire catch-up window past the old log.
    // The rider's last scoring award persists across deaths on a held seat.
    let same_award = old.last_frag.tick != 0 && old.last_frag == new.last_frag;
    let window_advanced = fresh
        .kills
        .records()
        .first()
        .zip(previous_records.last())
        .is_none_or(|(first, last)| first.seq > last.seq && first.tick >= last.tick);
    if overlap || (same_award && window_advanced) {
        fresh.kills.merge(previous_records.iter().copied());
        return true;
    }
    false
}

/// A room heard on the beacon is the one dialled: the same address, or the
/// same port when it was dialled on this machine.
fn same_room(heard: SocketAddr, dialled: SocketAddr) -> bool {
    heard == dialled
        || (heard.port() == dialled.port()
            && (dialled.ip().is_loopback() || heard.ip() == dialled.ip()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_lost_link_is_dialled_again() {
        use net::DisconnectReason as D;
        assert!(worth_redialling(&D::TimedOut));
        assert!(worth_redialling(&D::ConfirmTimeout));
        assert!(worth_redialling(&D::Error("reset".into())));
        assert!(worth_redialling(&D::KickedWith(JOIN_TIMED_OUT.into())));
        assert!(!worth_redialling(&D::HostLeft));
        assert!(!worth_redialling(&D::Kicked));
        assert!(!worth_redialling(&D::KickedWith(REMOVED.into())));
        assert!(!worth_redialling(&D::KickedWith(
            "This match has finished.".into()
        )));
        assert!(worth_another(&net::FailReason::NoAnswer));
        assert!(!worth_another(&net::FailReason::NotAdmitted));
        assert!(!worth_another(&net::FailReason::RoomFull));
        assert!(!worth_another(&net::FailReason::VersionMismatch));
    }

    /// Seated again, with the new link's first frame still to come: a poll
    /// in between keeps the new view (found live: the seat reply and the
    /// first frame in separate polls left the guest reconnecting).
    #[test]
    fn a_new_seat_waits_for_its_first_frame_across_polls() {
        let dir = std::env::temp_dir().join(format!("peck-reseat-{}", std::process::id()));
        let addr: SocketAddr = "127.0.0.1:9".parse().unwrap();
        let mut c = Client::dial(&dir, addr, &"0".repeat(64)).with_reconnect();
        c.id = Some(5);
        assert!(c.start_reconnect("The connection timed out.".into()));
        let mut fresh = ClientView::default();
        fresh.expect_rider(5);
        c.back.as_mut().unwrap().fresh = Some(fresh);
        c.finish_reconnect();
        assert!(c.reconnecting().is_some(), "still waiting for a frame");
        assert!(
            c.back.as_ref().unwrap().fresh.is_some(),
            "the new view is kept"
        );
        c.back.as_mut().unwrap().lobby = true;
        c.finish_reconnect();
        assert!(c.reconnecting().is_none(), "back once the room has spoken");
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn reconnect_snapshot_before_catch_up_keeps_both_scoring_knock_offs() -> Result<()> {
        let dir = std::env::temp_dir().join(format!("peck-split-feed-{}", std::process::id()));
        let mut c = Client::dial(&dir, "127.0.0.1:9".parse()?, &"0".repeat(64)).with_reconnect();
        let id = 1001u64;
        c.id = Some(id);
        c.pin = Some([0; 32]);
        c.view = combat_view(30, 0..5);
        assert!(c.start_reconnect("fixture link loss".into()));

        // A new award while the link was down. Only record 4 can prove
        // continuity, and the lossy snapshot arrives before the reliable feed.
        let mut frame = combat_view(400, 4..20).latest.unwrap();
        frame.last_frag.tick = 350;
        let mut wire = vec![0];
        wire.extend(encode(&frame));
        let mut early = [
            ClientEvent::Reliable(encode(&(VERSION, id)).into()),
            ClientEvent::Lossy(wire.into()),
        ]
        .into_iter();
        c.poll_link(|_| early.next(), |_| Ok(()))?;
        assert_eq!(c.live_view().unwrap().latest.as_ref().unwrap().tick, 400);
        c.finish_reconnect();

        let mut feed = combat_view(400, 4..20).kills.records().to_vec();
        let last = feed.last_mut().unwrap();
        last.killer = id;
        last.tick = frame.last_frag.tick;
        let page = Standings {
            version: VERSION,
            first: true,
            started: 1,
            outcome: None,
            scores: vec![ScoreEntry {
                id,
                frags: 3100,
                team: 0,
                rider: 0,
            }],
        };
        let mut late = [
            ClientEvent::Reliable(KillFeed::new(feed).to_bytes().into()),
            ClientEvent::Reliable(encode(&page).into()),
        ]
        .into_iter();
        c.poll_link(|_| late.next(), |_| Ok(()))?;
        c.finish_reconnect();
        assert!(c.reconnecting().is_none());
        let mine: Vec<_> = c
            .view
            .kills
            .records()
            .iter()
            .filter(|r| r.is_frag() && r.killer == id)
            .map(|r| r.seq)
            .collect();
        assert_eq!(mine, [0, 19]);
        assert_eq!(c.view.kills.records().len(), 20);
        drop(c);
        let _ = std::fs::remove_dir_all(dir);
        Ok(())
    }

    #[test]
    fn reconnect_keeps_aged_out_knock_offs_and_deduplicates_catch_up() {
        let old = combat_view(200, 0..5);
        let mut fresh = combat_view(400, 4..20);
        fresh.latest.as_mut().unwrap().last_frag = FragAward::default();
        preserve_kill_history(&old, &mut fresh);
        assert_eq!(
            fresh
                .kills
                .records()
                .iter()
                .map(|r| r.seq)
                .collect::<Vec<_>>(),
            (0..20).collect::<Vec<_>>()
        );

        let mut disjoint = combat_view(400, 5..21);
        preserve_kill_history(&old, &mut disjoint);
        assert_eq!(
            disjoint
                .kills
                .records()
                .iter()
                .map(|r| r.seq)
                .collect::<Vec<_>>(),
            (0..21).collect::<Vec<_>>()
        );
    }

    #[test]
    fn reconnect_ignores_combat_history_from_a_new_seat_or_round() {
        let old = combat_view(200, 0..5);
        let mut other_seat = combat_view(400, 5..21);
        other_seat.latest.as_mut().unwrap().id += 1;
        preserve_kill_history(&old, &mut other_seat);
        assert_eq!(other_seat.kills.records().len(), 16);

        let mut other_round = combat_view(400, 5..21);
        other_round.latest.as_mut().unwrap().last_frag = FragAward::default();
        preserve_kill_history(&old, &mut other_round);
        assert_eq!(other_round.kills.records().len(), 16);

        let mut restarted = combat_view(60, 0..1);
        preserve_kill_history(&old, &mut restarted);
        assert_eq!(restarted.kills.records().len(), 1);
    }

    fn combat_view(tick: u32, seqs: std::ops::Range<u32>) -> ClientView {
        let game = Game::new(
            Rules {
                bots: 1,
                twists: Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
                ..Default::default()
            },
            42,
        );
        let mut frame = game.snapshot(1001).unwrap();
        frame.tick = tick;
        frame.last_frag = FragAward {
            tick: 10,
            points: 1,
        };
        let mut view = ClientView::default();
        view.latest = Some(frame);
        view.kills.merge(seqs.map(|seq| KillRecord {
            seq,
            tick: 10 + seq * 5,
            killer: if seq == 0 { 1001 } else { 2 },
            victim: 3,
            killer_rider: 0,
            victim_rider: 0,
            weapon: Weapon::Laser,
            flags: 0,
            speed: 0,
            distance: 0,
        }));
        view
    }

    #[test]
    fn a_beacon_names_the_room_dialled() {
        let dialled: SocketAddr = "127.0.0.1:40000".parse().unwrap();
        assert!(same_room("192.168.1.9:40000".parse().unwrap(), dialled));
        assert!(!same_room("192.168.1.9:40001".parse().unwrap(), dialled));
        let lan: SocketAddr = "192.168.1.9:40000".parse().unwrap();
        assert!(same_room(lan, lan));
        assert!(!same_room("192.168.1.10:40000".parse().unwrap(), lan));
    }

    #[test]
    fn the_countdown_rounds_up() {
        let now = Instant::now();
        let r = Reconnecting {
            dropped: now,
            until: now + SEAT_HOLD,
        };
        assert_eq!(r.seconds_left(now), SEAT_HOLD.as_secs());
        assert_eq!(r.seconds_left(now + Duration::from_millis(500)), 45);
        assert_eq!(r.seconds_left(now + SEAT_HOLD), 0);
    }
}
