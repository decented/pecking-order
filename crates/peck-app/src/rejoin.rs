//! Back into a room after the link dropped, and the host's news of seats.
//!
//! A host holds a dropped rider's seat for [`peck_session::SEAT_HOLD`],
//! keyed by the runtime key the rider joined with. So a guest remembers how
//! it reached the room and the key it used, and for [`REJOIN_FOR`] after an
//! unexpected disconnect the Join page offers "Rejoin": the same door, the
//! same key, and the seat (score and all) if the host still holds it. Only
//! the hello every join sends goes to the host, so this works with any host.
//!
//! The key is kept in memory only, and never written down or logged.

use peck_session::{Identity, SeatChange};
use std::{
    net::SocketAddr,
    time::{Duration, Instant},
};

/// How long the Join page offers Rejoin after the link dropped.
pub const REJOIN_FOR: Duration = Duration::from_secs(60);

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
}
impl Rejoin {
    pub fn new(room: LastRoom, now: Instant) -> Self {
        Self {
            room,
            until: now + REJOIN_FOR,
        }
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejoin_runs_for_a_minute_counting_down_in_whole_seconds() {
        let start = Instant::now();
        let offer = Rejoin::new(
            LastRoom {
                door: Door::Code("KMTRWX".into()),
                identity: Some(Identity::ephemeral()),
            },
            start,
        );
        assert_eq!(offer.seconds_left(start), Some(60));
        assert_eq!(
            offer.seconds_left(start + Duration::from_millis(500)),
            Some(60)
        );
        assert_eq!(offer.seconds_left(start + Duration::from_secs(59)), Some(1));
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
