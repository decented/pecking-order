//! Who sits in each seat, and how good each seat's link is, for the HUD.
//!
//! From 0.9.59 the host sends every seated guest [`ROOM_SEATS`] once a second
//! (and at once when someone sits down): each seat's rider id, the runtime key
//! of a signed-in rider (so a guest can put the name it checked against the
//! rider id the match uses), whether the seat is the host's own player, and
//! the round trip the host measures to that seat.
//!
//! **Wire compatibility.** Rules stay at v60. Nothing new goes from a client
//! to a host: a 0.9.56+ host closes the link on any reliable message other
//! than the hello (and [`ADDED_YOU`], once it has said it takes it). The new
//! message goes the other way, under its own prefix. A 0.9.55 to 0.9.58 guest
//! hands any message it doesn't know to its standings, which want the rules
//! version byte first (`P` is not it) and reject trailing bytes, so it is
//! ignored (see the tests). The existing messages, [`RoomRiders`] among them,
//! are unchanged, so an older host's roster still reads here; with an older
//! host a guest simply never hears [`ROOM_SEATS`] and shows no pings.

use super::*;

/// Host to guest, from 0.9.59: [`RoomSeats`].
pub(crate) const ROOM_SEATS: &[u8] = b"PECKSTS";
/// Most seats one [`RoomSeats`] message names: with the framing it stays
/// under [`RELIABLE_MAX`].
pub const MAX_SEATS_SHARED: usize = 20;
/// How often the host refreshes the seats' round trips.
const SEATS_EVERY: Duration = Duration::from_secs(1);

/// One seat as the host sees it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct SeatLink {
    /// The rider id the match uses.
    pub id: u64,
    /// The runtime key of a signed-in rider (the host's own player carries
    /// the room's key), else `None`. Unchecked: the game checks the persona
    /// that goes with it.
    pub key: Option<[u8; 32]>,
    /// The host's own player, at the host's machine.
    pub host: bool,
    /// The round trip the host measures to this seat, in whole milliseconds
    /// rounded up (at least 1 once measured); 0 while unknown.
    pub rtt_ms: u16,
}

#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub(crate) struct RoomSeats {
    pub(crate) seats: Vec<SeatLink>,
}

pub(crate) fn room_seats_message(seats: &[SeatLink]) -> Vec<u8> {
    let mut message = ROOM_SEATS.to_vec();
    message.extend(encode(&RoomSeats {
        seats: seats.iter().take(MAX_SEATS_SHARED).copied().collect(),
    }));
    message
}

/// The seats in a [`ROOM_SEATS`] body, if it is one this build accepts.
pub(crate) fn read_room_seats(bytes: &[u8]) -> Option<Vec<SeatLink>> {
    let seats = decode::<RoomSeats>(bytes, RELIABLE_MAX as u64)?.seats;
    (seats.len() <= MAX_SEATS_SHARED).then_some(seats)
}

/// A smoothed round trip in microseconds as [`SeatLink::rtt_ms`].
pub(crate) fn rtt_ms(rtt_us: u32) -> u16 {
    if rtt_us == 0 {
        0
    } else {
        rtt_us.div_ceil(1000).min(u32::from(u16::MAX)) as u16
    }
}

/// What the host keeps to send [`ROOM_SEATS`].
#[derive(Default)]
pub(crate) struct SeatShare {
    /// The seat of this room's own player, as the window said.
    pub(crate) own: Option<u64>,
    at: Option<Instant>,
    /// The seats the last message named.
    ids: Vec<u64>,
}

impl Host {
    /// Rider `id` is this room's own player (the window's own client): guests
    /// see it named with the room's key.
    pub fn set_own_seat(&mut self, id: u64) {
        if self.seat_share.own != Some(id) {
            self.seat_share.own = Some(id);
            self.seat_share.at = None;
        }
    }
    /// Every seat as guests are told of it.
    pub fn seat_links(&self) -> Vec<SeatLink> {
        self.players
            .iter()
            .take(MAX_SEATS_SHARED)
            .map(|(&id, &peer)| {
                let host = self.seat_share.own == Some(id);
                let key = if host {
                    Some(self.host_key)
                } else {
                    self.personas
                        .get(&id)
                        .filter(|p| persona_parts(p).is_some())
                        .map(|p| p.pubkey)
                };
                SeatLink {
                    id,
                    key,
                    host,
                    rtt_ms: self
                        .handle
                        .link_stats(peer)
                        .map_or(0, |stats| rtt_ms(stats.rtt_us)),
                }
            })
            .collect()
    }
    /// Send the seats to every seated guest: each second, and at once when
    /// the seats change.
    pub(crate) fn share_seats(&mut self) {
        let ids: Vec<u64> = self.players.keys().copied().collect();
        let due = self
            .seat_share
            .at
            .is_none_or(|at| at.elapsed() >= SEATS_EVERY);
        if ids.is_empty() || (!due && ids == self.seat_share.ids) {
            if ids.is_empty() {
                self.seat_share.ids.clear();
            }
            return;
        }
        let message = room_seats_message(&self.seat_links());
        for &peer in self.players.values() {
            self.handle.send_reliable(peer, message.clone().into());
        }
        self.seat_share.at = Some(Instant::now());
        self.seat_share.ids = ids;
    }
}

impl Client {
    /// Every seat as the host last told of it (nothing from a host older
    /// than 0.9.59).
    pub fn seats(&self) -> &[SeatLink] {
        &self.seats
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host message as a 0.9.55 to 0.9.58 guest takes it: the seat reply,
    /// the final frame, the lobby, the 0.9.57 prefixes it knows, else its
    /// standings.
    fn as_0_9_58(view: &mut ClientView, id: &mut Option<u64>, b: &[u8]) {
        if let Some((VERSION, seat)) = decode::<(u8, u64)>(b, 32)
            && id.is_none()
        {
            *id = Some(seat);
        } else if let Some(frame) = b.strip_prefix(FINAL_FRAME) {
            view.receive(frame);
        } else if b.strip_prefix(GRID_STATUS).is_some() {
            panic!("taken for the lobby");
        } else if b.strip_prefix(PERSONA_PART).is_some()
            || b.strip_prefix(ROOM_RIDERS).is_some()
            || b.strip_prefix(ADDED_YOU).is_some()
            || keep_net::read_keep_pass(b).is_some()
        {
            panic!("taken for a message it knows");
        } else {
            view.standings(b);
        }
    }

    fn seat(id: u64, key: Option<[u8; 32]>, rtt_ms: u16) -> SeatLink {
        SeatLink {
            id,
            key,
            host: false,
            rtt_ms,
        }
    }

    /// The new message is left alone by every older guest, before a seat,
    /// seated and mid-match, at its largest and with bytes that look like
    /// the version.
    #[test]
    fn older_guests_ignore_the_seats_message() {
        let full: Vec<SeatLink> = (0..MAX_SEATS_SHARED as u64)
            .map(|id| SeatLink {
                id: u64::MAX - id,
                key: Some([VERSION; 32]),
                host: id == 0,
                rtt_ms: u16::MAX,
            })
            .collect();
        let messages = [
            room_seats_message(&[]),
            room_seats_message(&[seat(1, None, 0)]),
            room_seats_message(&[seat(u64::from(VERSION), Some([VERSION; 32]), 60)]),
            room_seats_message(&full),
        ];
        for b in &messages {
            assert!(
                b.len() <= RELIABLE_MAX,
                "a {}-byte message is dropped",
                b.len()
            );
            assert!(read_room_seats(&b[ROOM_SEATS.len()..]).is_some());
            for (seated, mut id) in [(false, None), (true, Some(4))] {
                let mut view = ClientView::default();
                as_0_9_58(&mut view, &mut id, b);
                assert_eq!(id, seated.then_some(4), "never taken for a seat");
                assert!(view.finished.is_none() && view.started.is_none());
                assert!(view.scores.is_empty() && view.kills.records().is_empty());
                assert!(view.latest.is_none());
            }
        }
        // Mid-match the standings already shown stay as they are.
        let mut view = ClientView::default();
        view.standings(&encode(&Standings {
            version: VERSION,
            first: true,
            started: 5,
            outcome: None,
            scores: vec![ScoreEntry {
                id: 4,
                frags: 2,
                rider: 0,
                team: 0,
            }],
        }));
        for b in &messages {
            as_0_9_58(&mut view, &mut Some(4), b);
        }
        assert_eq!(view.scores.len(), 1);
        assert_eq!(view.scores[&4].frags, 2);
        assert_eq!(view.started, Some(5));
        // Over-long lists are cut to what fits; a list over the cap is refused.
        let long: Vec<SeatLink> = (0..40).map(|id| seat(id, None, 1)).collect();
        let cut = room_seats_message(&long);
        assert_eq!(
            read_room_seats(&cut[ROOM_SEATS.len()..]).unwrap().len(),
            MAX_SEATS_SHARED
        );
        assert!(read_room_seats(&encode(&RoomSeats { seats: long })).is_none());
    }

    /// The roster as 0.9.57 and 0.9.58 hosts send it is unchanged: its exact
    /// bytes still read, and its prefix is not the seats message.
    #[test]
    fn an_older_roster_still_parses() {
        // `PECKRDR`, a u64 count of 1, then one 32-byte key (fixint bincode).
        let mut old = b"PECKRDR".to_vec();
        old.extend(1u64.to_le_bytes());
        old.extend([7u8; 32]);
        assert_eq!(old, room_riders_message(&[[7; 32]]));
        let mut book = RiderBook::default();
        assert!(book.roster(old.strip_prefix(ROOM_RIDERS).unwrap()));
        assert_eq!(book.roster, vec![[7; 32]]);
        assert!(old.strip_prefix(ROOM_SEATS).is_none());
        // Nor does the seats message pass for a roster or a persona piece.
        let seats = room_seats_message(&[seat(2, Some([7; 32]), 30)]);
        assert!(seats.strip_prefix(ROOM_RIDERS).is_none());
        assert!(seats.strip_prefix(PERSONA_PART).is_none());
    }

    #[test]
    fn round_trips_round_up_to_whole_milliseconds() {
        assert_eq!(rtt_ms(0), 0);
        assert_eq!(rtt_ms(180), 1);
        assert_eq!(rtt_ms(40_000), 40);
        assert_eq!(rtt_ms(40_001), 41);
        assert_eq!(rtt_ms(u32::MAX), u16::MAX);
    }

    /// On a LAN room over loopback the host's own player (a client on the
    /// host's machine) hears each guest's round trip, the guest's key, and
    /// which seat is the host's.
    #[test]
    fn the_host_player_hears_each_guests_ping_on_the_lan() {
        let dir = std::env::temp_dir().join(format!("peck-seats-{}", std::process::id()));
        let rules = Rules::default();
        let host_id = net::Identity::ephemeral().with_attestation("host-attestation".into());
        let mut cfg = config(&dir, 4, false);
        cfg.lan_beacon = false;
        let handle = net::host(
            &cfg,
            &host_id,
            net::RoomInfo {
                name: "Seats".into(),
                max_players: 4,
            },
        );
        let runner = Runner::new_optional(&dir, rules, 7).unwrap();
        let mut host = Host::with_handle(rules, runner, handle, false).with_grid_lobby();
        host.host_key = host_id.pubkey().to_bytes();
        let deadline = Instant::now() + Duration::from_secs(10);
        let port = loop {
            host.poll().unwrap();
            if let Some(addr) = host.handle.local_addr() {
                break addr.port();
            }
            assert!(Instant::now() < deadline, "the room never opened");
            std::thread::sleep(Duration::from_millis(2));
        };
        let token = host.handle.lan_token();
        let addr: SocketAddr = (std::net::Ipv4Addr::LOCALHOST, port).into();
        // The window's own client, then a signed-in guest.
        let mut own = Client::dial(&dir, addr, &token);
        let guest_id = net::Identity::ephemeral().with_attestation("guest-attestation".into());
        let mut guest = Client::dial_as(&dir, addr, &token, Some(&guest_id));
        let mut told = false;
        let deadline = Instant::now() + Duration::from_secs(20);
        loop {
            host.poll().unwrap();
            own.poll().unwrap();
            guest.poll().unwrap();
            if let Some(id) = own.id
                && !told
            {
                host.set_own_seat(id);
                told = true;
            }
            let ready = guest.id.is_some_and(|g| {
                own.seats()
                    .iter()
                    .any(|s| s.id == g && s.rtt_ms > 0 && s.key.is_some())
                    && own.seats().iter().any(|s| s.host)
            });
            if ready {
                break;
            }
            assert!(
                Instant::now() < deadline,
                "no ping for the guest: {:?}",
                own.seats()
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        let (own_id, guest_seat) = (own.id.unwrap(), guest.id.unwrap());
        let seats = own.seats();
        let theirs = seats.iter().find(|s| s.id == guest_seat).unwrap();
        assert_eq!(theirs.key, Some(guest_id.pubkey().to_bytes()));
        assert!(!theirs.host);
        let mine = seats.iter().find(|s| s.id == own_id).unwrap();
        assert!(mine.host);
        assert_eq!(mine.key, Some(host_id.pubkey().to_bytes()));
        // The guest hears the same list.
        let deadline = Instant::now() + Duration::from_secs(5);
        while guest.seats().len() < 2 {
            host.poll().unwrap();
            guest.poll().unwrap();
            assert!(Instant::now() < deadline, "the guest never heard the seats");
            std::thread::sleep(Duration::from_millis(5));
        }
        let _ = std::fs::remove_dir_all(&dir);
    }
}
