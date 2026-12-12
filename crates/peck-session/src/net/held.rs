//! A dropped rider's seat, held for a while; and the host removing a rider.
//!
//! **Held seats.** When a seated guest's link times out or breaks mid-match,
//! the host keeps its rider id, seat and score for [`SEAT_HOLD`], keyed by
//! the runtime key the guest proved when it connected. While the seat is
//! held the host feeds it neutral inputs (no stick, no buttons, the same
//! aim), so the bird coasts to a stop instead of running on the last keys
//! held; then the rider leaves as before. A guest that connects again with
//! the same key takes the seat back, score and all. A seat is also taken
//! back by a second connection with the key of a rider still seated: the
//! same player, back before the host noticed the first link go.
//!
//! **Removing a rider.** [`Host::remove`] closes the rider's link with
//! [`REMOVED`], the way a cancelled pass closes one, and with `block` turns
//! that runtime key away for the rest of the room's life.
//!
//! **Wire compatibility.** Held seats add no messages to the v60 wire
//! format. A guest taking a seat back says the hello as for any
//! join and gets the usual seat reply; the host then sends it the standings
//! and the kill feed exactly as the match itself sends them. Its new link
//! numbers its inputs from 1 again, so the host shifts them past the seat's
//! own numbers before the match sees them, and shifts the acknowledgement
//! in that rider's snapshots back: neither end sees anything but a fresh
//! join. The neutral inputs and the shifted ones are ordinary input
//! messages, recorded as they reach the match, so a replay plays them back
//! as they were. A removal is a close with a reason, which every guest from
//! 0.9.55 shows as written (an older one says "The host removed you from
//! the room.").

use super::*;
use std::collections::BTreeSet;

/// How long a dropped rider's seat is held.
pub const SEAT_HOLD: Duration = Duration::from_secs(45);
/// What a removed rider is told, now and whenever they try again while
/// blocked.
pub const REMOVED: &str = "The host removed you from this room.";
/// Input numbers left free between a seat's last and a new link's first:
/// room for an old link's inputs still on their way to the match.
const RESUME_MARGIN: u32 = 8;

/// What happened to a seat, for the host's notices.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SeatChange {
    Joined,
    /// The link dropped: the seat is held.
    Dropped,
    /// Back in a held seat.
    Back,
    Left,
    /// The host removed the rider; `true` blocked them too.
    Removed(bool),
}
/// A seat's news: the rider, what they showed of themselves, and the
/// character they chose, so the app can name them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SeatEvent {
    pub id: u64,
    pub change: SeatChange,
    pub character: u8,
    pub persona: Option<PeerPersona>,
}

/// A seat held for a rider whose link dropped.
pub(super) struct HeldSeat {
    pub(super) id: u64,
    key: [u8; 32],
    since: Instant,
    /// Why the link went, for the leave the match records at the end.
    reason: String,
    /// The input the rider last rode on, with the stick and buttons let go.
    neutral: Input,
    /// The highest input number fed to the seat so far.
    top: u32,
}
fn neutral_input(last: Input) -> Input {
    Input {
        forward: 0,
        side: 0,
        buttons: 0,
        // Keep the coasting rules without repeating an equipment selection.
        slot: last.slot & (ARENA_MOVEMENT | ANALOG_MOVEMENT),
        ..last
    }
}

impl HeldSeat {
    /// The input packets that keep the seat neutral this tick, after the
    /// seat's last input `last` with inputs up to `newest` queued: every
    /// queued one is overwritten, and one more is added, as the match takes
    /// one each tick.
    fn packets(&mut self, last: u32, newest: u32) -> Vec<Vec<u8>> {
        let mut packets = Vec::new();
        self.top = self.top.max(newest).saturating_add(1);
        let from = last.saturating_add(1);
        let mut seq = self.top;
        while seq >= from {
            let frames = std::array::from_fn(|i| Input {
                seq: seq.saturating_sub(i as u32).max(from),
                ..self.neutral
            });
            packets.push(encode(&Inputs {
                version: VERSION,
                received: 0,
                frames,
            }));
            if seq < from + 4 {
                break;
            }
            seq -= 4;
        }
        packets
    }
}

/// A seat taken back on a new link: its inputs are numbered afresh.
#[derive(Clone, Copy, Debug)]
pub(super) struct Resumed {
    /// Added to the new link's input numbers before the match sees them.
    offset: u32,
    /// The tick it was taken back at: the match's echo of earlier
    /// snapshots came from the old link.
    tick: u32,
}
impl Resumed {
    /// The new link's input message, renumbered past the seat's own.
    pub(super) fn inputs(self, bytes: &[u8]) -> Option<Vec<u8>> {
        let mut msg = decode::<Inputs>(bytes, 1024)?;
        for frame in &mut msg.frames {
            frame.seq = frame.seq.saturating_add(self.offset);
        }
        Some(encode(&msg))
    }
    /// A snapshot for the rider, its acknowledgement in the new link's numbers.
    pub(super) fn snapshot(self, bytes: Vec<u8>) -> Vec<u8> {
        match decode::<Snapshot>(&bytes, 1024) {
            Some(mut s) => {
                s.own.ack = s.own.ack.saturating_sub(self.offset);
                encode(&s)
            }
            None => bytes,
        }
    }
    /// The snapshot the rider last echoed, if the new link has echoed one.
    pub(super) fn echoed(self, echoed: Option<u32>) -> Option<u32> {
        echoed.filter(|&tick| tick > self.tick)
    }
}

/// Link losses that hold the seat: not a rider who left, nor one removed.
pub(super) fn holds(reason: &net::LeaveReason) -> bool {
    matches!(
        reason,
        net::LeaveReason::TimedOut | net::LeaveReason::Error(_)
    )
}

/// What the host keeps for held seats and removals.
pub(super) struct Holds {
    pub(super) seats: Vec<HeldSeat>,
    pub(super) hold_for: Duration,
    pub(super) resumed: BTreeMap<u64, Resumed>,
    /// Runtime keys removed with a block, for the room's life.
    pub(super) blocked: BTreeSet<[u8; 32]>,
    /// Links the host closed: their going is not news.
    pub(super) removed: BTreeSet<PeerId>,
}
impl Default for Holds {
    fn default() -> Self {
        Self {
            seats: Vec::new(),
            hold_for: SEAT_HOLD,
            resumed: BTreeMap::new(),
            blocked: BTreeSet::new(),
            removed: BTreeSet::new(),
        }
    }
}

impl Host {
    /// Hold seats for this long after a link drops (tests shorten it).
    pub fn set_seat_hold(&mut self, hold_for: Duration) {
        self.holds.hold_for = hold_for;
    }
    /// The seats held now, with the time each has left.
    pub fn held_seats(&self) -> Vec<(u64, Duration)> {
        self.holds
            .seats
            .iter()
            .map(|h| (h.id, self.holds.hold_for.saturating_sub(h.since.elapsed())))
            .collect()
    }
    /// What's happened to seats since the last look.
    pub fn take_seat_events(&mut self) -> Vec<SeatEvent> {
        std::mem::take(&mut self.seat_events)
    }
    pub(super) fn seat_event(&mut self, id: u64, change: SeatChange) {
        let character = self.characters.get(&id).copied().unwrap_or(0);
        let persona = self.personas.get(&id).cloned();
        self.notices.push(match change {
            SeatChange::Joined => format!("Rider {id} joined"),
            SeatChange::Dropped => format!(
                "Rider {id} dropped · holding their seat {} s",
                self.holds.hold_for.as_secs()
            ),
            SeatChange::Back => format!("Rider {id} is back"),
            SeatChange::Left => format!("Rider {id} left"),
            SeatChange::Removed(false) => format!("Rider {id} removed"),
            SeatChange::Removed(true) => format!("Rider {id} removed and blocked"),
        });
        if self.seat_events.len() < 256 {
            self.seat_events.push(SeatEvent {
                id,
                change,
                character,
                persona,
            });
        }
    }

    /// Hold rider `id`'s seat after its link dropped mid-match. `false` when
    /// there is nothing to hold (no seat in the match, or no key to know
    /// the rider by).
    pub(super) fn hold(&mut self, id: u64, reason: String) -> bool {
        let Some((last, newest)) = self.runner.game.seat_input(id) else {
            return false;
        };
        let Some(key) = self.personas.get(&id).map(|p| p.pubkey) else {
            return false;
        };
        self.holds.seats.push(HeldSeat {
            id,
            key,
            since: Instant::now(),
            reason,
            neutral: neutral_input(last),
            top: newest,
        });
        self.seat_event(id, SeatChange::Dropped);
        true
    }

    /// Neutral inputs for every held seat, for the coming tick.
    pub(super) fn feed_held(&mut self) {
        for h in &mut self.holds.seats {
            let Some((last, newest)) = self.runner.game.seat_input(h.id) else {
                continue;
            };
            for packet in h.packets(last.seq, newest) {
                self.runner.events.push(Action::Input(h.id, packet));
            }
        }
    }

    /// Let go of the seats held too long (all of them once the match is
    /// over): their riders leave the match as they would have at once.
    pub(super) fn release_held(&mut self, finished: bool) {
        let hold_for = self.holds.hold_for;
        let (gone, kept): (Vec<HeldSeat>, Vec<HeldSeat>) = std::mem::take(&mut self.holds.seats)
            .into_iter()
            .partition(|h| finished || h.since.elapsed() >= hold_for);
        self.holds.seats = kept;
        for h in gone {
            self.let_go(h, finished, SeatChange::Left);
        }
    }

    /// The held seat's rider leaves.
    fn let_go(&mut self, h: HeldSeat, finished: bool, change: SeatChange) {
        if !finished && self.grid.is_none() {
            self.runner.events.push(Action::Leave(h.id, h.reason));
        }
        self.seat_event(h.id, change);
        self.personas.remove(&h.id);
        self.added_sent.remove(&h.id);
        self.characters.remove(&h.id);
        self.holds.resumed.remove(&h.id);
        self.share_riders();
    }

    /// A hello from a rider with runtime `key` on `peer`: the seat it had,
    /// if one is held for it, or still seated on a link the host hasn't yet
    /// seen drop. The seat moves to `peer`.
    pub(super) fn take_back(&mut self, key: [u8; 32], peer: PeerId) -> Option<u64> {
        let (id, fed) = if let Some(i) = self.holds.seats.iter().position(|h| h.key == key) {
            let h = self.holds.seats.remove(i);
            (h.id, h.top)
        } else {
            let id = self
                .players
                .iter()
                .find(|&(id, &p)| {
                    p != peer && self.personas.get(id).is_some_and(|s| s.pubkey == key)
                })
                .map(|(&id, _)| id)?;
            if let Some(old) = self.players.remove(&id) {
                // The old link is gone in all but name: close it quietly.
                self.holds.removed.insert(old);
                self.admitted.remove(&old);
                self.handle.disconnect(old);
            }
            self.snapshots.remove(&id);
            self.shared.remove(&id);
            (id, 0)
        };
        if self.grid.is_none()
            && let Some((_, newest)) = self.runner.game.seat_input(id)
        {
            // Whatever was fed, queued or is still on its way from the old
            // link, the new link's inputs come after it.
            self.holds.resumed.insert(
                id,
                Resumed {
                    offset: fed.max(newest).saturating_add(RESUME_MARGIN),
                    tick: self.runner.game.tick_no,
                },
            );
        }
        Some(id)
    }

    /// Tell a rider back in its seat how the match stands, as the match
    /// tells a rider who joins it.
    pub(super) fn catch_up(&mut self, peer: PeerId) {
        if self.grid.is_some() {
            return;
        }
        if let Some(feed) = self.runner.game.kill_feed_window() {
            self.handle.send_reliable(peer, feed.into());
        }
        for page in self.runner.game.standings_pages() {
            self.handle.send_reliable(peer, page.into());
        }
    }

    /// Remove rider `id` from the room: its link closes with [`REMOVED`],
    /// and with `block` its runtime key is turned away from now on. A held
    /// seat goes at once. Never this room's own player. `false` when there
    /// is no such rider.
    pub fn remove(&mut self, id: u64, block: bool) -> bool {
        if self.seat_share.own == Some(id) {
            return false;
        }
        let key = self.personas.get(&id).map(|p| p.pubkey);
        let found = if let Some(&peer) = self.players.get(&id) {
            self.holds.removed.insert(peer);
            self.handle.disconnect_with_reason(peer, REMOVED);
            self.seat_event(id, SeatChange::Removed(block));
            true
        } else if let Some(i) = self.holds.seats.iter().position(|h| h.id == id) {
            let h = self.holds.seats.remove(i);
            let finished = self.finished();
            self.let_go(h, finished, SeatChange::Removed(block));
            true
        } else {
            false
        };
        if found
            && block
            && let Some(key) = key.filter(|&k| k != self.host_key)
        {
            self.holds.blocked.insert(key);
        }
        found
    }
    /// The runtime key was removed with a block.
    pub(super) fn blocked(&self, key: &[u8; 32]) -> bool {
        self.holds.blocked.contains(key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_held_seat_is_fed_neutral_inputs_past_everything_queued() {
        let mut h = HeldSeat {
            id: 2,
            key: [1; 32],
            since: Instant::now(),
            reason: String::new(),
            neutral: neutral_input(Input {
                yaw: 1200,
                forward: 127,
                side: -72,
                buttons: JUMP,
                slot: ARENA_MOVEMENT | ANALOG_MOVEMENT | 4,
                livery: 7,
                ..Input::default()
            }),
            top: 30,
        };
        // Last ridden 20, queued to 30: 21 to 31 all neutral at once.
        let mut seen = BTreeSet::new();
        for p in h.packets(20, 30) {
            let msg: Inputs = decode(&p, 1024).unwrap();
            assert_eq!(msg.version, VERSION);
            assert_eq!(msg.received, 0, "no echo: the match's own stays");
            for f in msg.frames {
                assert_eq!((f.forward, f.side, f.buttons), (0, 0, 0));
                assert_eq!((f.yaw, f.livery), (1200, 7), "the same aim and looks");
                assert_eq!(f.slot, ARENA_MOVEMENT | ANALOG_MOVEMENT);
                seen.insert(f.seq);
            }
        }
        assert_eq!(seen, (21..=31).collect());
        // A tick later the match has taken 21: 22 to 32, one more.
        let mut seen = BTreeSet::new();
        for p in h.packets(21, 31) {
            let msg: Inputs = decode(&p, 1024).unwrap();
            seen.extend(msg.frames.iter().map(|f| f.seq));
        }
        assert_eq!(seen, (22..=32).collect());
        // Even if more of the old link's inputs reached the queue meanwhile.
        let mut seen = BTreeSet::new();
        for p in h.packets(22, 40) {
            let msg: Inputs = decode(&p, 1024).unwrap();
            seen.extend(msg.frames.iter().map(|f| f.seq));
        }
        assert_eq!(seen, (23..=41).collect());
    }

    /// What a rider back in its seat is sent is what the match itself sends:
    /// the same standings bytes (so any guest from 0.9.55 reads them as it
    /// always has), and a snapshot it can't tell from the match's own.
    #[test]
    fn a_returning_rider_hears_only_the_matchs_own_messages() {
        let dir = std::env::temp_dir().join(format!("peck-held-msgs-{}", std::process::id()));
        let mut runner = Runner::new_optional(&dir, Rules::default(), 5).unwrap();
        runner.events.extend([Action::Join(1), Action::Join(2)]);
        let sent: Vec<Vec<u8>> = runner
            .step()
            .unwrap()
            .into_iter()
            .filter_map(|c| match c {
                Command::Send {
                    target: Target::Broadcast,
                    delivery: Delivery::Reliable,
                    bytes,
                } => Some(bytes),
                _ => None,
            })
            .collect();
        assert!(!sent.is_empty(), "the join changed the standings");
        assert_eq!(runner.game.standings_pages(), sent, "the same bytes");
        let mut view = ClientView::default();
        for page in runner.game.standings_pages() {
            view.standings(&page);
        }
        assert_eq!(view.scores.len(), 2);
        // Renumbering by nothing leaves a snapshot byte for byte.
        for _ in 0..90 {
            runner.step().unwrap();
        }
        let mut frame = runner.game.snapshot(1).unwrap();
        frame.own.ack = 12;
        frame.own.kit.slots[2] = Slot {
            weapon: Weapon::Zap,
            ammo: 2,
        };
        frame.own.kit.selected = 3;
        let snapshot = encode(&frame);
        let same = Resumed { offset: 0, tick: 0 };
        assert_eq!(same.snapshot(snapshot.clone()), snapshot);
        let moved = Resumed { offset: 7, tick: 0 }.snapshot(snapshot.clone());
        let read = Snapshot::read(&moved).expect("a snapshot any guest reads");
        assert_eq!(read.own.ack, 5);
        assert_eq!(read.own.kit, frame.own.kit);
        assert_eq!(moved.len(), snapshot.len());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_resumed_link_is_renumbered_both_ways() {
        let r = Resumed {
            offset: 500,
            tick: 900,
        };
        let msg = Inputs {
            version: VERSION,
            received: 950,
            frames: std::array::from_fn(|i| Input {
                seq: 4 - i as u32,
                forward: 1,
                slot: ANALOG_MOVEMENT | ARENA_MOVEMENT | 4,
                ..Input::default()
            }),
        };
        let moved: Inputs = decode(&r.inputs(&encode(&msg)).unwrap(), 1024).unwrap();
        assert_eq!(
            moved.frames.map(|f| f.seq),
            [504, 503, 502, 501],
            "past the seat's own numbers"
        );
        assert_eq!(
            moved.frames.map(|f| f.slot),
            [ANALOG_MOVEMENT | ARENA_MOVEMENT | 4; 4]
        );
        assert_eq!(moved.received, 950, "ticks are the match's own");
        assert!(r.inputs(&[1, 2, 3]).is_none());
        assert_eq!(r.echoed(Some(900)), None, "an echo from the old link");
        assert_eq!(r.echoed(Some(901)), Some(901));
    }
}
