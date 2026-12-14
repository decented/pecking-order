//! Back into a room after the link dropped, and the host's news of seats.
//!
//! A host holds a dropped rider's seat for [`peck_session::SEAT_HOLD`],
//! keyed by the runtime key the rider joined with. A guest's client dials
//! the room again on its own while the seat is held, with the Play page
//! showing "Reconnecting…" (see `peck_session::Reconnecting`). So a guest
//! also remembers how it reached the room and the key it used: one who
//! leaves that reconnect gets "Rejoin" on the Join page until [`REJOIN_FOR`]
//! after the drop, the same door, the same key, and the seat (score and all)
//! if the host still holds it. Only the hello every join sends goes to the
//! host, so this works with any host.
//!
//! The key is kept in memory only, and never written down or logged.

use peck_session::{ClientView, HistoryRecovery, Identity, SeatChange};
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

/// How long the Join page offers Rejoin after the link dropped: as long as
/// the host holds the seat, and never longer (a Rejoin after the hold would
/// be a new rider, with no score).
pub const REJOIN_FOR: Duration = peck_session::SEAT_HOLD;
const _: () = assert!(REJOIN_FOR.as_secs() <= peck_session::SEAT_HOLD.as_secs());

/// How a guest reached a room.
#[derive(Clone)]
pub enum Door {
    /// A LAN address and its token (a room found on the LAN, too).
    Dial(SocketAddr, String),
    /// An internet room's code.
    Code(String),
    /// A Keep, by its key and a pass's secret: joined as this install's own
    /// key, so the same seat is found again.
    Keep([u8; 32], [u8; 32]),
}

/// The room this guest last sat in, and the key it joined with.
#[derive(Clone)]
pub struct LastRoom {
    pub door: Door,
    /// `None` for a Keep, which always joins as this install's own key.
    pub identity: Option<Identity>,
}

/// A Rejoin on offer.
pub struct Rejoin {
    pub room: LastRoom,
    pub until: Instant,
    previous: Box<ClientView>,
    peak: f32,
}
impl Rejoin {
    /// Rejoin `room`, whose link dropped at `dropped`.
    pub fn after_drop(
        room: LastRoom,
        dropped: Instant,
        view: &mut ClientView,
        peak: f32,
        pending: Option<Self>,
    ) -> Self {
        // A second drop before catch-up must not overwrite the held log with
        // an incomplete view. The host can issue a fresh admission token.
        if let Some(mut offer) = pending {
            offer.room = room;
            offer.until = dropped + REJOIN_FOR;
            return offer;
        }
        // Keep only round evidence and the log. Never reuse prediction or inputs.
        let mut previous = Box::<ClientView>::default();
        previous.latest = view.latest.take();
        previous.started = view.started;
        previous.kills = std::mem::take(&mut view.kills);
        Self {
            room,
            until: dropped + REJOIN_FOR,
            previous,
            peak,
        }
    }

    /// Never give a new round the previous round's speed challenge.
    pub fn resume(&self, view: &mut ClientView, peak: &mut f32) -> bool {
        match view.resume_kill_history(&self.previous) {
            HistoryRecovery::Pending => return false,
            HistoryRecovery::Restored => *peak = peak.max(self.peak),
            HistoryRecovery::Unconfirmed => {}
        }
        true
    }

    /// Whole seconds left to rejoin, rounded up; `None` once it has run out.
    pub fn seconds_left(&self, now: Instant) -> Option<u64> {
        let left = self.until.checked_duration_since(now)?;
        (!left.is_zero()).then(|| left.as_secs() + u64::from(left.subsec_nanos() > 0))
    }
}

/// The host's notice for a seat's news: "Sam Jones dropped · holding their
/// seat 45 s", "Sam Jones is back", "Sam Jones left".
pub fn seat_notice(name: &str, change: SeatChange, hold: Duration) -> String {
    match change {
        SeatChange::Joined => format!("{name} joined"),
        SeatChange::Dropped => format!("{name} dropped · holding their seat {} s", hold.as_secs()),
        SeatChange::Back => format!("{name} is back"),
        SeatChange::Left => format!("{name} left"),
        SeatChange::Removed(false) => format!("{name} was removed"),
        SeatChange::Removed(true) => format!("{name} was removed and blocked"),
    }
}

/// How long a notice about the room stays up.
pub const NEWS_FOR: Duration = Duration::from_secs(6);

/// What a host is told when its own window's link to its room ends for
/// good: the room closed with it. Never "join again": nobody hosts it now.
pub fn host_lost(error: &str) -> String {
    let why = error
        .replace(" You can join again.", "")
        .replace("You can join again.", "");
    format!(
        "Your room closed: this window lost its link to it. {}",
        why.trim()
    )
    .trim_end()
    .to_owned()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejoin_lasts_no_longer_than_the_seat_is_held() {
        assert!(REJOIN_FOR <= peck_session::SEAT_HOLD);
    }

    #[test]
    fn a_host_is_never_told_to_join_again() {
        for error in [
            "The connection timed out. You can join again.",
            "Couldn't get back into the room in time. The connection timed out. You can join again.",
            "Connection lost. reset",
            "The host closed the room.",
        ] {
            let text = host_lost(error);
            assert!(!text.to_lowercase().contains("join again"), "{text}");
            assert!(text.starts_with("Your room closed"), "{text}");
        }
    }

    #[test]
    fn rejoin_runs_while_the_seat_is_held_counting_down_in_whole_seconds() {
        let start = Instant::now();
        let offer = Rejoin::after_drop(
            LastRoom {
                door: Door::Code("KMTRWX".into()),
                identity: Some(Identity::ephemeral()),
            },
            start,
            &mut ClientView::default(),
            0.,
            None,
        );
        assert_eq!(offer.seconds_left(start), Some(45));
        assert_eq!(
            offer.seconds_left(start + Duration::from_millis(500)),
            Some(45)
        );
        assert_eq!(offer.seconds_left(start + Duration::from_secs(44)), Some(1));
        assert_eq!(offer.seconds_left(start + REJOIN_FOR), None);
        assert_eq!(offer.seconds_left(start + Duration::from_secs(90)), None);
    }

    #[test]
    fn seat_notices_name_the_person() {
        let hold = peck_session::SEAT_HOLD;
        assert_eq!(
            seat_notice("Sam Jones", SeatChange::Dropped, hold),
            "Sam Jones dropped · holding their seat 45 s"
        );
        assert_eq!(
            seat_notice("Sam Jones", SeatChange::Back, hold),
            "Sam Jones is back"
        );
        assert_eq!(
            seat_notice("Sam Jones", SeatChange::Left, hold),
            "Sam Jones left"
        );
        assert_eq!(
            seat_notice("Sam Jones", SeatChange::Removed(true), hold),
            "Sam Jones was removed and blocked"
        );
    }
}
