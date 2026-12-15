//! The host changes a room's rules between matches: the arena, the mode, the
//! twists and the bot fill. The next match starts with them.
//!
//! **When.** [`Host::set_rules`] works only while the room waits between
//! matches: in its lobby before the countdown, or on the results before the
//! host brings everyone back. In the lobby the waiting match is dealt again
//! at once with the new rules (its unused recording is removed); on the
//! results the rules wait for [`Host::rematch`]. Mid-match, or once the grid
//! countdown runs, it is refused and nothing changes.
//!
//! **Wire compatibility.** Rules stay at v60. Nothing new goes from a client
//! to a host. Every guest, old or new, already follows a change:
//!
//! - the lobby message ([`GRID_STATUS`]) carries the arena, mode and bot
//!   fill, and a 0.9.55+ guest takes it afresh each time it comes (and resets
//!   its view when the host reopens the room after a match);
//! - every snapshot carries the arena (`arena.map`) and the twists, and a
//!   0.9.55+ guest predicts, collides and draws from the snapshot in hand,
//!   not from anything it kept from an earlier match.
//!
//! A new message, [`ROOM_RULES`], goes host to guest beside the lobby so a
//! 0.9.59+ guest can name the twists too ("Speed kills"). A 0.9.55 to 0.9.58
//! guest hands any message it doesn't know to its standings, which want the
//! rules version byte first (`P` is not it), so it is ignored.

use super::*;

/// Host to guest, from 0.9.59: [`RoomRules`].
pub(crate) const ROOM_RULES: &[u8] = b"PECKRUL";

/// The next match's rules as a guest is told them in the lobby.
#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct RoomRules {
    pub map: ArenaId,
    pub mode: Mode,
    pub twists: Twists,
    pub bots: u8,
    pub difficulty: u8,
}

impl From<Rules> for RoomRules {
    fn from(r: Rules) -> Self {
        Self {
            map: r.map,
            mode: r.mode,
            twists: r.twists,
            bots: r.bots,
            difficulty: r.difficulty,
        }
    }
}

pub(crate) fn room_rules_message(rules: &RoomRules) -> Vec<u8> {
    let mut message = ROOM_RULES.to_vec();
    message.extend(encode(rules));
    message
}

/// The rules in a [`ROOM_RULES`] body, if it is one this build accepts.
pub(crate) fn read_room_rules(bytes: &[u8]) -> Option<RoomRules> {
    decode::<RoomRules>(bytes, 64).filter(|r| ArenaId::ALL.contains(&r.map))
}

/// Why [`Host::set_rules`] changed nothing.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RulesRefused {
    /// A match is being ridden.
    MidMatch,
    /// The grid countdown has started.
    Countdown,
    /// Not one of the three match arenas.
    NotAnArena,
    /// King of the Cake is local only.
    LocalOnly,
    /// The rules don't make a match.
    Invalid,
}

impl std::fmt::Display for RulesRefused {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::MidMatch => "The rules can change between matches.",
            Self::Countdown => "The match is starting: the rules can change after it.",
            Self::NotAnArena => "Rooms play the three match arenas.",
            Self::LocalOnly => "King of the Cake is local only.",
            Self::Invalid => "Those rules don't make a match.",
        })
    }
}
impl std::error::Error for RulesRefused {}

impl Host {
    /// The rules the next (or the current) match uses.
    pub fn rules(&self) -> Rules {
        self.rules
    }

    /// Change the room's rules for its next match: the arena, the mode, the
    /// twists, the bot fill and their skill. The seats and practice stay as
    /// the room opened. Only between matches (see the module notes); the
    /// bot fill is cut to the seats the riders here leave free. Returns the
    /// rules the next match will use.
    pub fn set_rules(&mut self, wanted: Rules) -> std::result::Result<Rules, RulesRefused> {
        let in_lobby = match &self.grid {
            Some(grid) if grid.ticks_left.is_some() => return Err(RulesRefused::Countdown),
            Some(_) => true,
            None if self.finished() => false,
            None => return Err(RulesRefused::MidMatch),
        };
        if !ArenaId::ALL.contains(&wanted.map) {
            return Err(RulesRefused::NotAnArena);
        }
        if wanted.mode == Mode::Cake {
            return Err(RulesRefused::LocalOnly);
        }
        let people = u8::try_from(self.players.len() + self.holds.seats.len()).unwrap_or(u8::MAX);
        let rules = Rules {
            map: wanted.map,
            mode: wanted.mode,
            twists: wanted.twists,
            bots: wanted.bots.min(self.rules.seats.saturating_sub(people)),
            difficulty: wanted.difficulty.min(2),
            ..self.rules
        };
        if rules == self.rules {
            return Ok(rules);
        }
        let seed = self.runner.game.seed();
        if in_lobby {
            // Deal the waiting match again. It has run no tick, so its
            // recording holds nothing: remove it rather than leave an empty
            // file in the replays.
            let dir = record_dir(&self.runner.path);
            let runner =
                Runner::new_optional(&dir, rules, seed).map_err(|_| RulesRefused::Invalid)?;
            let old = std::mem::replace(&mut self.runner, runner);
            let (path, unused) = (old.path.clone(), old.game.tick_no == 0);
            drop(old);
            if unused {
                let _ = std::fs::remove_file(path);
            }
            self.rules = rules;
            self.publish_grid();
        } else {
            // The results stay up; the rematch deals the match with these.
            <Game as peck_core::authority::Authority>::init(&encode(&rules), seed)
                .map_err(|_| RulesRefused::Invalid)?;
            self.rules = rules;
        }
        Ok(rules)
    }

    /// The seats the lobby shows: the room's, less any the bot fill takes
    /// since it opened, never fewer than the riders here.
    pub(crate) fn shown_seats(&self) -> u8 {
        let free = self.rules.seats.saturating_sub(self.rules.bots);
        self.seats
            .min(free)
            .max(u8::try_from(self.players.len()).unwrap_or(u8::MAX))
    }

    /// No seat is left in the match for a new rider: the people here, the
    /// seats held for dropped ones and the bots fill it. The transport's own
    /// cap is set when the room opens, so a bot fill raised since needs this.
    pub(crate) fn match_full(&self) -> bool {
        self.players.len() + self.holds.seats.len() + usize::from(self.rules.bots)
            >= usize::from(self.rules.seats)
    }
}

/// The data folder a recording at `path` was made under (`<dir>/records/…`).
fn record_dir(path: &Path) -> std::path::PathBuf {
    path.parent()
        .and_then(Path::parent)
        .map_or_else(std::env::temp_dir, Path::to_path_buf)
}

impl Client {
    /// The next match's rules, as the host last told them in the lobby
    /// (nothing from a host older than 0.9.59: the lobby status still names
    /// its arena, mode and bots).
    pub fn room_rules(&self) -> Option<&RoomRules> {
        self.room_rules.as_ref()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A host message as a 0.9.55 to 0.9.58 guest takes it (its
    /// `Client::poll` for reliable messages): the seat reply, the final
    /// frame, the lobby, the 0.9.57 prefixes it knows, else its standings.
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

    /// Every rules message, at the extremes and with bytes that look like
    /// the version, is left alone by an older guest, before a seat, seated
    /// and mid-match.
    #[test]
    fn older_guests_ignore_the_rules_message() {
        let mut messages = Vec::new();
        for map in ArenaId::ALL {
            for mode in [Mode::FreeForAll, Mode::Teams] {
                for twists in [Twists::default(), Twists::STANDARD, Twists(u16::MAX)] {
                    for (bots, difficulty) in [(0, 0), (VERSION, VERSION), (u8::MAX, 2)] {
                        messages.push(room_rules_message(&RoomRules {
                            map,
                            mode,
                            twists,
                            bots,
                            difficulty,
                        }));
                    }
                }
            }
        }
        for b in &messages {
            assert!(b.len() <= RELIABLE_MAX);
            assert!(read_room_rules(&b[ROOM_RULES.len()..]).is_some());
            assert!(b.strip_prefix(seats::ROOM_SEATS).is_none());
            for (seated, mut id) in [(false, None), (true, Some(4))] {
                let mut view = ClientView::default();
                as_0_9_58(&mut view, &mut id, b);
                assert_eq!(id, seated.then_some(4), "never taken for a seat");
                assert!(view.finished.is_none() && view.started.is_none());
                assert!(view.scores.is_empty() && view.kills.records().is_empty());
                assert!(view.latest.is_none());
            }
        }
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
        // A course or the cake arena isn't a room's.
        let gallery = room_rules_message(&RoomRules {
            map: ArenaId::Gallery,
            ..RoomRules::from(Rules::default())
        });
        assert!(read_room_rules(&gallery[ROOM_RULES.len()..]).is_none());
    }

    /// A guest as the 0.9.55 release (`a890d12`) builds it: its
    /// `Client::poll` and `Client::step`, line for line, over a real link.
    /// It knows nothing of [`ROOM_RULES`] (nor of the 0.9.57+ messages).
    struct OldGuest {
        handle: net::ClientHandle,
        view: ClientView,
        id: Option<u64>,
        lobby: Option<LobbyStatus>,
        advanced: u32,
        retry_ticks: u8,
    }
    impl OldGuest {
        fn dial(dir: &Path, addr: SocketAddr, token: &str) -> Self {
            Self {
                handle: net::join_addr(
                    &config(dir, 16, false),
                    &net::Identity::ephemeral(),
                    addr,
                    token,
                ),
                view: ClientView::default(),
                id: None,
                lobby: None,
                advanced: 0,
                retry_ticks: 0,
            }
        }
        fn poll(&mut self) -> Result<()> {
            while let Some(e) = self.handle.poll() {
                match e {
                    ClientEvent::Connected { .. } => {
                        self.handle.send_reliable(hello(3).into());
                    }
                    ClientEvent::Reliable(b) => {
                        if let Some((VERSION, id)) = decode::<(u8, u64)>(&b, 32)
                            && self.id.is_none()
                        {
                            self.id = Some(id);
                            self.view.expect_rider(id);
                        } else if let Some(frame) = b.strip_prefix(FINAL_FRAME) {
                            if self.id.is_some() {
                                self.view.receive(frame);
                                if self.view.latest.is_some() {
                                    self.lobby = None;
                                }
                            }
                        } else if let Some(grid) = b.strip_prefix(GRID_STATUS) {
                            let Some(id) = self.id else { continue };
                            if self.view.finished.is_some() {
                                self.view = ClientView::default();
                                self.view.expect_rider(id);
                                self.advanced = 0;
                                self.retry_ticks = 0;
                            }
                            if self.view.latest.is_none() {
                                self.lobby = decode::<LobbyStatus>(grid, 4096)
                                    .filter(|lobby| lobby.riders.len() <= usize::from(lobby.seats));
                            }
                        } else {
                            self.view.standings(&b);
                        }
                    }
                    ClientEvent::Lossy(b) => {
                        if self.id.is_some() {
                            self.view.receive_wire(&b);
                            if self.view.latest.is_some() {
                                self.lobby = None;
                            }
                        }
                    }
                    ClientEvent::Disconnected { reason } => {
                        return Err(format!("{reason:?}").into());
                    }
                    ClientEvent::Failed { reason, .. } => {
                        return Err(format!("{reason:?}").into());
                    }
                    ClientEvent::Progress { .. } => {}
                }
            }
            Ok(())
        }
        fn step(&mut self, input: Input) {
            if self.id.is_some() && self.view.latest.is_some() && self.view.finished.is_none() {
                if self.view.waiting_for_input_ack() {
                    if self.retry_ticks == 0
                        && let Some(bytes) = self.view.unacknowledged()
                    {
                        self.handle.send_lossy(input_on_wire(bytes).into());
                    }
                    self.retry_ticks = (self.retry_ticks + 1) % 3;
                    return;
                }
                self.retry_ticks = 0;
                let filling_lead = self.advanced < self.view.input_lead();
                if filling_lead {
                    self.view.queue_input(input);
                    self.advanced += 1;
                }
                self.view.queue_input(input);
                if (filling_lead || self.view.input_send_due())
                    && let Some(packet) = self.view.unacknowledged()
                {
                    self.handle.send_lossy(input_on_wire(packet).into());
                }
            }
        }
    }

    struct Room {
        host: Host,
        new: Client,
        old: OldGuest,
    }
    impl Room {
        fn turn(&mut self, input: Input) -> Result<()> {
            self.host.poll()?;
            self.new.poll()?;
            self.old.poll()?;
            self.new.step(input);
            self.old.step(input);
            self.host.step()?;
            std::thread::sleep(Duration::from_millis(4));
            Ok(())
        }
        fn until(&mut self, what: &str, input: Input, mut ready: impl FnMut(&Self) -> bool) {
            let limit = Instant::now() + Duration::from_secs(30);
            while !ready(self) {
                self.turn(input).unwrap();
                assert!(Instant::now() < limit, "timed out: {what}");
            }
        }
        fn maps(&self) -> [Option<ArenaId>; 2] {
            [
                self.new.view.latest.as_ref().map(|s| s.arena.map),
                self.old.view.latest.as_ref().map(|s| s.arena.map),
            ]
        }
        fn lobbies(&self) -> [Option<(ArenaId, u16)>; 2] {
            [
                self.new.lobby.as_ref().map(|l| (l.arena, l.round)),
                self.old.lobby.as_ref().map(|l| (l.arena, l.round)),
            ]
        }
        /// Ride a match out to its result.
        fn finish(&mut self) {
            let started = self.new.view.started.expect("the match started");
            self.host.runner.game.tick_no = started + MATCH_TICKS - 1;
            self.until("the result", Input::default(), |r| {
                r.new.view.finished.is_some() && r.old.view.finished.is_some()
            });
        }
        /// Both guests ride on `map`: each predicts on it without a storm of
        /// corrections, and the host takes each one's inputs.
        fn ride_on(&mut self, map: ArenaId) {
            let ride = Input {
                forward: 127,
                ..Default::default()
            };
            self.until("riding", ride, |r| {
                r.maps() == [Some(map); 2]
                    && [&r.new.view, &r.old.view]
                        .iter()
                        .all(|v| v.latest.as_ref().is_some_and(|s| s.own.ack > 30))
            });
            let ids = [self.new.id.unwrap(), self.old.id.unwrap()];
            let before = ids.map(|id| self.host.runner.game.seat_input(id).unwrap().1);
            let (mut worst, mut worst_old) = (0f32, 0f32);
            let until = Instant::now() + Duration::from_secs(2);
            while Instant::now() < until {
                self.turn(ride).unwrap();
                worst = worst.max(self.new.view.correction);
                worst_old = worst_old.max(self.old.view.correction);
                assert_eq!(self.maps(), [Some(map); 2]);
            }
            assert!(worst < 1., "the new guest's prediction was {worst} m out");
            assert!(
                worst_old < 1.,
                "the 0.9.55 guest's prediction was {worst_old} m out"
            );
            for (id, before) in ids.into_iter().zip(before) {
                let after = self.host.runner.game.seat_input(id).unwrap().1;
                assert!(
                    after > before + 30,
                    "rider {id}'s inputs: {before} then {after}"
                );
            }
        }
    }

    /// Round 16's first item: a room rides The Coop, the host moves it to
    /// Red Gorge between matches, and both a new guest and one built as
    /// 0.9.55 was ride the second match there, predicting and sending
    /// inputs. Changes mid-match and in the countdown are refused, and a
    /// change in the lobby deals the waiting match again.
    #[test]
    fn a_room_moves_arena_between_matches_and_every_guest_follows() {
        let dir = std::env::temp_dir().join(format!("peck-room-rules-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let rules = Rules {
            seats: 4,
            map: ArenaId::CoopOval,
            ..Rules::default()
        };
        let mut host = Host::open(&dir, rules, false, 42)
            .unwrap()
            .single_match()
            .with_grid_lobby();
        let limit = Instant::now() + Duration::from_secs(10);
        let addr = loop {
            host.poll().unwrap();
            if let Some(a) = host.handle.local_addr() {
                break SocketAddr::from((std::net::Ipv4Addr::LOCALHOST, a.port()));
            }
            assert!(Instant::now() < limit, "the room never opened");
            std::thread::sleep(Duration::from_millis(2));
        };
        let token = host.handle.lan_token();
        let new = Client::dial(&dir, addr, &token);
        let old = OldGuest::dial(&dir, addr, &token);
        let mut room = Room { host, new, old };
        let idle = Input::default();
        room.until("both seated", idle, |r| {
            r.lobbies() == [Some((ArenaId::CoopOval, 1)); 2]
                && r.new.lobby.as_ref().is_some_and(|l| l.riders.len() == 2)
        });
        assert_eq!(
            room.new.room_rules().map(|r| r.map),
            Some(ArenaId::CoopOval)
        );

        // Match 1 on The Coop.
        room.host.start_grid();
        let red = Rules {
            map: ArenaId::Glacier,
            ..rules
        };
        assert_eq!(room.host.set_rules(red), Err(RulesRefused::Countdown));
        room.ride_on(ArenaId::CoopOval);
        let first = room.host.runner.path.clone();
        assert_eq!(room.host.set_rules(red), Err(RulesRefused::MidMatch));
        assert_eq!(room.host.rules(), rules);
        assert_eq!(room.host.runner.game.arena(), ArenaId::CoopOval);
        assert_eq!(room.host.runner.path, first);
        room.finish();

        // On the results: Red Gorge, taken by the rematch.
        assert_eq!(room.host.set_rules(red), Ok(red));
        assert_eq!(
            room.host.runner.game.arena(),
            ArenaId::CoopOval,
            "results kept"
        );
        assert!(room.host.rematch(&dir, 43).unwrap());
        assert_eq!(room.host.runner.game.arena(), ArenaId::Glacier);
        room.until("the lobby on Red Gorge", idle, |r| {
            r.lobbies() == [Some((ArenaId::Glacier, 2)); 2]
                && r.new
                    .room_rules()
                    .is_some_and(|x| x.map == ArenaId::Glacier)
        });

        // In the lobby: Thornwatch with Team Frag and three bots, which two
        // riders in four seats cut to two. The waiting match is dealt again
        // and its empty recording goes.
        let waiting = room.host.runner.path.clone();
        assert!(waiting.exists());
        let teams = Rules {
            map: ArenaId::Mesa,
            mode: Mode::Teams,
            bots: 3,
            difficulty: 9,
            ..rules
        };
        let applied = room.host.set_rules(teams).unwrap();
        assert_eq!((applied.bots, applied.difficulty), (2, 2));
        assert_eq!(room.host.runner.game.arena(), ArenaId::Mesa);
        assert_ne!(room.host.runner.path, waiting);
        assert!(!waiting.exists(), "the unused recording was removed");
        room.until("the lobby on Thornwatch", idle, |r| {
            r.lobbies() == [Some((ArenaId::Mesa, 2)); 2]
                && r.new.room_rules() == Some(&RoomRules::from(applied))
                && r.old.lobby.as_ref().is_some_and(|l| {
                    (l.mode, l.bots, l.difficulty, l.seats) == (Mode::Teams, 2, 2, 2)
                })
        });
        // A full match turns a newcomer away rather than seat it nowhere.
        // Reopening the room after a match gave it a fresh invite token.
        let token = room.host.handle.lan_token();
        let mut third = Client::dial(&dir, addr, &token);
        let limit = Instant::now() + Duration::from_secs(15);
        let refused = loop {
            room.turn(idle).unwrap();
            if let Err(e) = third.poll() {
                break e.to_string();
            }
            assert!(Instant::now() < limit, "the third rider was never answered");
        };
        assert!(refused.contains("Room full"), "{refused}");
        assert_eq!(room.host.riders(), 2);
        let xl = Rules {
            map: ArenaId::Flyover,
            ..rules
        };
        assert_eq!(room.host.set_rules(xl), Ok(xl));
        room.until("the lobby on The Coop XL", idle, |r| {
            r.lobbies() == [Some((ArenaId::Flyover, 2)); 2]
                && r.new.room_rules() == Some(&RoomRules::from(xl))
        });
        // Back to Red Gorge, no bots, for the second match.
        assert_eq!(room.host.set_rules(red), Ok(red));
        room.until("the lobby on Red Gorge again", idle, |r| {
            r.lobbies() == [Some((ArenaId::Glacier, 2)); 2]
                && r.old.lobby.as_ref().is_some_and(|l| l.bots == 0)
        });
        room.host.start_grid();
        room.ride_on(ArenaId::Glacier);
        assert!(room.host.runner.game.rider(1001).is_none(), "no bots");
        room.host.runner.flush().unwrap();
        assert_eq!(
            replay(&room.host.runner.path).unwrap(),
            room.host.runner.game.tick_no
        );
        drop(room);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A dedicated room (no lobby) never changes rules: it is always mid-match.
    #[test]
    fn a_dedicated_room_keeps_its_rules() {
        let dir = std::env::temp_dir().join(format!("peck-room-rules-ded-{}", std::process::id()));
        let mut host = Host::open(&dir, Rules::default(), false, 42).unwrap();
        let wanted = Rules {
            map: ArenaId::Thornwatch,
            ..Rules::default()
        };
        assert_eq!(host.set_rules(wanted), Err(RulesRefused::MidMatch));
        assert_eq!(host.rules(), Rules::default());
        drop(host);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Only the three match arenas, and never the cake; seats and practice
    /// stay as the room opened.
    #[test]
    fn a_lobby_takes_only_room_rules() {
        let dir = std::env::temp_dir().join(format!("peck-room-rules-ok-{}", std::process::id()));
        let start = Rules {
            map: ArenaId::CoopOval,
            ..Rules::default()
        };
        let mut host = Host::open(&dir, start, false, 42)
            .unwrap()
            .single_match()
            .with_grid_lobby();
        for (map, mode, refused) in [
            (ArenaId::Gallery, Mode::FreeForAll, RulesRefused::NotAnArena),
            (
                ArenaId::GorgeRun,
                Mode::FreeForAll,
                RulesRefused::NotAnArena,
            ),
            (ArenaId::CoopOval, Mode::Cake, RulesRefused::LocalOnly),
        ] {
            let wanted = Rules { map, mode, ..start };
            assert_eq!(host.set_rules(wanted), Err(refused));
        }
        assert_eq!(host.rules(), start);
        // The same rules change nothing, not even the recording.
        let path = host.runner.path.clone();
        assert_eq!(host.set_rules(start), Ok(start));
        assert_eq!(host.runner.path, path);
        let wanted = Rules {
            seats: 2,
            practice: true,
            bots: 4,
            ..start
        };
        let applied = host.set_rules(wanted).unwrap();
        assert_eq!(
            (applied.seats, applied.practice, applied.bots),
            (16, false, 4)
        );
        assert_eq!(host.shown_seats(), 12);
        drop(host);
        let _ = std::fs::remove_dir_all(&dir);
    }
}
