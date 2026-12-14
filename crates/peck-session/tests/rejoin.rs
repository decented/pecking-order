//! A guest whose link drops mid-match gets its seat and score back if it
//! connects again with the same key within the hold; after it, it is a new
//! rider. The held bird coasts to a stop. Everything goes over real loopback
//! links through a `fray-netlab` shaper that can cut one guest off.
use fray_netlab::shaper::{DirProfile, Profile, Shaper};
use peck_session::*;
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    time::{Duration, Instant},
};

/// Furthest run scores the metres ridden, so holding forward scores: a
/// guest's score is easy to build and to recognise.
fn rules() -> Rules {
    Rules {
        bots: 0,
        seats: 4,
        twists: Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
        ..Rules::default()
    }
}

struct Room {
    host: Host,
    shaper: Shaper,
    token: String,
    local: SocketAddr,
    dir: PathBuf,
    /// When the host's clock started: it steps at 60 Hz of real time.
    started: Instant,
}
impl Room {
    fn open(name: &str) -> Result<Self> {
        let dir = std::env::temp_dir().join(format!("peck-rejoin-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let mut host = Host::open(&dir, rules(), false, 23)?;
        let deadline = Instant::now() + Duration::from_secs(10);
        let local = loop {
            host.poll()?;
            if let Some(a) = host.handle.local_addr() {
                break SocketAddr::from((Ipv4Addr::LOCALHOST, a.port()));
            }
            assert!(Instant::now() < deadline, "host startup");
            std::thread::sleep(Duration::from_millis(2));
        };
        let shaper = Shaper::spawn(local, Profile::both(DirProfile::CLEAN), 3)?;
        let token = host.handle.lan_token();
        Ok(Self {
            host,
            shaper,
            token,
            local,
            dir,
            started: Instant::now(),
        })
    }
    /// A guest through the shaper (that link can be cut), as `id`.
    fn cuttable(&self, id: &Identity) -> Client {
        Client::dial_as(&self.dir, self.shaper.front_addr(), &self.token, Some(id))
    }
    fn direct(&self) -> Client {
        Client::dial(&self.dir, self.local, &self.token)
    }
    /// One pass: the host and every guest polled, the host stepped up to
    /// real time, each guest giving its input. A guest whose link is gone
    /// becomes `None`.
    fn turn(&mut self, guests: &mut [(&mut Option<Client>, Input)]) -> Result<()> {
        self.host.poll()?;
        let due = (self.started.elapsed().as_secs_f64() * f64::from(HZ)) as u32;
        let mut stepped = 0;
        while self.host.runner.game.tick_no < due && stepped < 8 {
            self.host.step()?;
            stepped += 1;
            for (guest, input) in guests.iter_mut() {
                if let Some(c) = guest.as_mut() {
                    c.step(*input);
                }
            }
        }
        if self.host.runner.game.tick_no < due {
            // A slow machine: don't try to catch up all at once.
            self.started += Duration::from_secs_f64(
                f64::from(due - self.host.runner.game.tick_no) / f64::from(HZ),
            );
        }
        for (guest, _) in guests.iter_mut() {
            if let Some(c) = guest.as_mut()
                && c.poll().is_err()
            {
                **guest = None;
            }
        }
        std::thread::sleep(Duration::from_millis(2));
        Ok(())
    }
    fn score(&self, id: u64) -> Option<i16> {
        self.host
            .runner
            .game
            .scores()
            .find(|s| s.id == id)
            .map(|s| s.frags)
    }
    fn close(mut self) -> Result<u32> {
        self.host.runner.flush()?;
        let path = self.host.runner.path.clone();
        let dir = self.dir.clone();
        drop(self);
        // The recording replays, every tick checked against its state hash.
        let ticks = replay(&path)?;
        let _ = std::fs::remove_dir_all(dir);
        Ok(ticks)
    }
}

const RIDE: Input = Input {
    seq: 0,
    view: 0,
    forward: 1,
    side: 0,
    yaw: 0,
    pitch: 0,
    buttons: 0,
    slot: 0,
    livery: 0,
};

fn wait(what: &str, secs: u64, mut step: impl FnMut() -> Result<bool>) -> Result<()> {
    let deadline = Instant::now() + Duration::from_secs(secs);
    while !step()? {
        assert!(Instant::now() < deadline, "timed out: {what}");
    }
    Ok(())
}

/// Seat two guests, the first through the shaper, and ride the first until
/// it has scored at least two.
fn seated_and_scoring(room: &mut Room, me: &Identity) -> Result<(Option<Client>, Option<Client>)> {
    let mut a = Some(room.cuttable(me));
    let mut b = Some(room.direct());
    wait("both seated", 20, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(
            a.as_ref().is_some_and(|c| c.id.is_some())
                && b.as_ref().is_some_and(|c| c.id.is_some()),
        )
    })?;
    let id = a.as_ref().unwrap().id.unwrap();
    wait("the guest scores", 40, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(room.score(id).is_some_and(|s| s >= 2))
    })?;
    Ok((a, b))
}

#[test]
fn a_guest_back_within_the_hold_has_its_seat_and_score() -> Result<()> {
    let mut room = Room::open("back")?;
    let me = Identity::ephemeral();
    let (mut a, mut b) = seated_and_scoring(&mut room, &me)?;
    let id = a.as_ref().unwrap().id.unwrap();
    room.host.take_seat_events();
    // The link is cut. The host notices after its idle timeout.
    room.shaper.set_offline(true);
    let cut = Instant::now();
    wait("the host holds the seat", 20, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(room.host.held_seats().iter().any(|&(held, _)| held == id))
    })?;
    let before = room.score(id).expect("the seat stays in the match");
    assert!(before >= 2);
    let events = room.host.take_seat_events();
    assert!(
        events
            .iter()
            .any(|e| e.id == id && e.change == SeatChange::Dropped)
    );
    assert_eq!(room.host.riders(), 1, "only the other guest is connected");
    // Back with the same key, inside ten seconds of the cut.
    room.shaper.set_offline(false);
    let mut again = Some(room.cuttable(&me));
    drop(a.take());
    wait("back in the seat", 20, || {
        room.turn(&mut [(&mut again, Input::default()), (&mut b, Input::default())])?;
        Ok(again.as_ref().is_some_and(|c| c.id.is_some()))
    })?;
    assert!(cut.elapsed() < Duration::from_secs(10) + Duration::from_secs(4));
    assert_eq!(again.as_ref().unwrap().id, Some(id), "the same rider id");
    assert!(room.host.held_seats().is_empty());
    let after = room.score(id).unwrap();
    assert!(after >= before, "score kept: {before} then {after}");
    assert!(
        room.host
            .take_seat_events()
            .iter()
            .any(|e| e.id == id && e.change == SeatChange::Back)
    );
    // The guest sees the match as it stands, and its inputs ride (back the
    // way it came, away from whatever wall the first run ended at), with
    // its own inputs acknowledged.
    let from = room.host.runner.game.rider(id).unwrap().pos;
    let back = Input {
        yaw: room
            .host
            .runner
            .game
            .rider(id)
            .unwrap()
            .yaw
            .wrapping_add(i16::MIN),
        ..RIDE
    };
    wait("riding again", 30, || {
        room.turn(&mut [(&mut again, back), (&mut b, Input::default())])?;
        let c = again.as_ref().expect("still connected");
        let acked = c.view.latest.as_ref().is_some_and(|s| s.own.ack > 0);
        let shown = c.view.scores.get(&id).map(|s| s.frags);
        let moved = room.host.runner.game.rider(id).unwrap().pos.distance(from);
        Ok(acked && shown.is_some_and(|s| s >= before) && moved > 3.)
    })?;
    // Its prediction agrees with the host: the acknowledgement it reads
    // lines up with the inputs it sent.
    let mut worst: f32 = 0.;
    let until = Instant::now() + Duration::from_secs(2);
    while Instant::now() < until {
        room.turn(&mut [(&mut again, back), (&mut b, Input::default())])?;
        worst = worst.max(again.as_ref().unwrap().view.correction);
    }
    assert!(worst < 1., "the guest's prediction was {worst} m out");
    let c = again.as_ref().unwrap();
    assert_eq!(c.view.latest.as_ref().unwrap().id, id);
    assert!(
        c.view.latest.as_ref().unwrap().own.ack < 100_000,
        "acknowledged in the new link's numbers"
    );
    drop((again, b));
    assert!(room.close()? > 0);
    Ok(())
}

#[test]
fn a_guest_back_after_the_hold_is_a_new_rider() -> Result<()> {
    let mut room = Room::open("late")?;
    // A short hold stands in for 45 s: the same as a 50 s gap.
    room.host.set_seat_hold(Duration::from_secs(1));
    let me = Identity::ephemeral();
    let (mut a, mut b) = seated_and_scoring(&mut room, &me)?;
    let id = a.as_ref().unwrap().id.unwrap();
    room.host.take_seat_events();
    room.shaper.set_offline(true);
    wait("the hold runs out", 30, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(room
            .host
            .take_seat_events()
            .iter()
            .any(|e| e.id == id && e.change == SeatChange::Left))
    })?;
    wait("the seat leaves the match", 5, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(room.score(id).is_none())
    })?;
    room.shaper.set_offline(false);
    let mut again = Some(room.cuttable(&me));
    wait("seated again", 20, || {
        room.turn(&mut [(&mut again, Input::default()), (&mut b, Input::default())])?;
        Ok(again.as_ref().is_some_and(|c| c.id.is_some()))
    })?;
    let new = again.as_ref().unwrap().id.unwrap();
    assert_ne!(new, id, "a new rider id");
    wait("in the match", 10, || {
        room.turn(&mut [(&mut again, Input::default()), (&mut b, Input::default())])?;
        Ok(room.score(new).is_some())
    })?;
    assert_eq!(room.score(new), Some(0), "starting from nothing");
    drop((again, b));
    room.close()?;
    Ok(())
}

#[test]
fn a_held_bird_gets_no_input_and_coasts_to_a_stop() -> Result<()> {
    let mut room = Room::open("coast")?;
    let me = Identity::ephemeral();
    let (mut a, mut b) = seated_and_scoring(&mut room, &me)?;
    let id = a.as_ref().unwrap().id.unwrap();
    let speed = |room: &Room| {
        let r = room.host.runner.game.rider(id).unwrap();
        r.vel.with_y(0.).length()
    };
    // Riding flat out when the link goes.
    wait("at speed", 20, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(speed(&room) > 4.)
    })?;
    room.shaper.set_offline(true);
    wait("held", 20, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(!room.host.held_seats().is_empty())
    })?;
    let mut slowest = f32::MAX;
    let until = Instant::now() + Duration::from_secs(6);
    while Instant::now() < until {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        let (input, _) = room.host.runner.game.seat_input(id).unwrap();
        if !room.host.held_seats().is_empty() && room.host.runner.game.tick_no % 30 == 0 {
            assert_eq!(
                (input.forward, input.side, input.buttons),
                (0, 0, 0),
                "the held seat rides on nothing"
            );
        }
        slowest = slowest.min(speed(&room));
    }
    assert!(slowest < 0.2, "the bird stopped ({slowest} m/s)");
    assert!(!room.host.held_seats().is_empty(), "still held");
    drop((a, b));
    room.close()?;
    Ok(())
}

/// The guest comes back before the host has noticed its link go: the new
/// link takes the seat from the old one at once.
#[test]
fn a_guest_back_before_the_host_noticed_takes_its_seat_over() -> Result<()> {
    let mut room = Room::open("over")?;
    let me = Identity::ephemeral();
    let (mut a, mut b) = seated_and_scoring(&mut room, &me)?;
    let id = a.as_ref().unwrap().id.unwrap();
    let before = room.score(id).unwrap();
    room.shaper.set_offline(true);
    drop(a.take());
    let mut again = Some(room.client_direct_as(&me));
    wait("back", 20, || {
        room.turn(&mut [(&mut again, RIDE), (&mut b, Input::default())])?;
        Ok(again.as_ref().is_some_and(|c| c.id.is_some()))
    })?;
    assert_eq!(again.as_ref().unwrap().id, Some(id));
    assert!(room.score(id).unwrap() >= before);
    wait("riding", 20, || {
        room.turn(&mut [(&mut again, RIDE), (&mut b, Input::default())])?;
        Ok(room.score(id).unwrap() >= before + 3)
    })?;
    // The old link's end, when the host sees it, changes nothing.
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        room.turn(&mut [(&mut again, RIDE), (&mut b, Input::default())])?;
    }
    assert!(room.host.held_seats().is_empty());
    assert_eq!(room.host.riders(), 2);
    assert!(again.is_some(), "the new link stays");
    drop((a, again, b));
    room.close()?;
    Ok(())
}

#[test]
fn twenty_replacements_keep_both_riders_and_the_score() -> Result<()> {
    let mut room = Room::open("repeat")?;
    let me = Identity::ephemeral();
    let (mut a, mut b) = seated_and_scoring(&mut room, &me)?;
    let id = a.as_ref().unwrap().id.unwrap();
    let other = b.as_ref().unwrap().id.unwrap();
    room.host.take_seat_events();
    let mut recovery_ms = Vec::with_capacity(20);
    for attempt in 1..=20 {
        let before = room.score(id).unwrap();
        let tick = room.host.runner.game.tick_no;
        room.shaper.set_offline(true);
        let cut = Instant::now();
        // Use a new path. Keep the old path cut until the replacement is
        // sending inputs, so late traffic cannot stand in for a recovery.
        let mut replacement = Shaper::spawn(room.local, Profile::both(DirProfile::CLEAN), 3)?;
        std::mem::swap(&mut room.shaper, &mut replacement);
        let mut again = Some(room.cuttable(&me));
        wait("replacement seat and fresh inputs", 10, || {
            room.turn(&mut [(&mut again, RIDE), (&mut b, Input::default())])?;
            let c = again.as_ref().expect("the replacement stays connected");
            Ok(c.id == Some(id)
                && c.view
                    .latest
                    .as_ref()
                    .is_some_and(|s| s.id == id && s.tick > tick && s.own.ack > 0)
                && c.view.scores.get(&id).is_some_and(|s| s.frags >= before))
        })?;
        recovery_ms.push(cut.elapsed().as_millis());
        assert_eq!(b.as_ref().unwrap().id, Some(other));
        assert!(room.score(id).unwrap() >= before);
        assert!(room.host.held_seats().is_empty());
        assert_eq!(room.host.riders(), 2);
        let events = room.host.take_seat_events();
        assert_eq!(events.len(), 1, "attempt {attempt}: {events:?}");
        assert_eq!((events[0].id, events[0].change), (id, SeatChange::Back));
        drop((a.take(), replacement));
        a = again;
    }
    // Process the last old link's timeout and verify the restored seat can
    // keep playing after all of the older links are gone.
    let until = Instant::now() + Duration::from_secs(8);
    while Instant::now() < until {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
    }
    assert_eq!(a.as_ref().unwrap().id, Some(id));
    assert_eq!(b.as_ref().unwrap().id, Some(other));
    assert_eq!(room.host.riders(), 2);
    assert!(room.host.held_seats().is_empty());
    assert!(room.host.take_seat_events().is_empty());
    drop((a, b));
    let replay_ticks = room.close()?;
    println!(
        "20 seat takeovers, cut to acknowledged input in ms {recovery_ms:?}, {replay_ticks} replay ticks"
    );
    Ok(())
}

impl Room {
    fn client_direct_as(&self, id: &Identity) -> Client {
        Client::dial_as(&self.dir, self.local, &self.token, Some(id))
    }
}

/// Round 20: the guest's link is cut for 8 s, past the link's timeout. The
/// guest never gives up the match: it keeps its last frame, dials the same
/// room again as the same key on its own, and is back in its seat with its
/// score, with nobody pressing anything. Only the hello goes to the host on
/// the new link (this host closes a link that sends anything else).
#[test]
fn a_guest_whose_link_drops_dials_back_into_its_seat_on_its_own() -> Result<()> {
    let mut room = Room::open("auto")?;
    let me = Identity::ephemeral();
    let mut a = Some(room.cuttable(&me).with_reconnect());
    let mut b = Some(room.direct());
    wait("both seated", 20, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(
            a.as_ref().is_some_and(|c| c.id.is_some())
                && b.as_ref().is_some_and(|c| c.id.is_some()),
        )
    })?;
    let id = a.as_ref().unwrap().id.unwrap();
    let other = b.as_ref().unwrap().id.unwrap();
    wait("the guest scores", 40, || {
        room.turn(&mut [(&mut a, RIDE), (&mut b, Input::default())])?;
        Ok(room.score(id).is_some_and(|s| s >= 2))
    })?;
    room.host.take_seat_events();
    let before = room.score(id).unwrap();
    // "On Play throughout": the guest never errs out of the match and
    // always has a frame to draw.
    let on_play = |a: &Option<Client>| {
        let c = a.as_ref().expect("the guest stays in the match");
        assert_eq!(c.id, Some(id), "the same seat number throughout");
        assert!(c.view.latest.is_some(), "a frame to draw throughout");
        assert!(c.view.finished.is_none());
    };
    room.shaper.set_offline(true);
    let cut = Instant::now();
    let mut reconnecting = false;
    while cut.elapsed() < Duration::from_secs(8) {
        room.turn(&mut [(&mut a, Input::default()), (&mut b, Input::default())])?;
        on_play(&a);
        reconnecting |= a.as_ref().unwrap().reconnecting().is_some();
    }
    assert!(reconnecting, "the guest saw its link go within the 8 s");
    let r = a.as_ref().unwrap().reconnecting().unwrap();
    assert_eq!(
        r.until - r.dropped,
        SEAT_HOLD,
        "tries while the seat is held"
    );
    assert!(
        room.host.held_seats().iter().any(|&(held, _)| held == id),
        "the host holds the seat"
    );
    room.shaper.set_offline(false);
    wait("back in the seat on its own", 20, || {
        room.turn(&mut [(&mut a, Input::default()), (&mut b, Input::default())])?;
        on_play(&a);
        Ok(a.as_ref().unwrap().reconnecting().is_none())
    })?;
    assert!(room.host.held_seats().is_empty());
    assert_eq!(room.host.riders(), 2, "both connected again");
    let events = room.host.take_seat_events();
    assert!(
        events
            .iter()
            .any(|e| e.id == id && e.change == SeatChange::Back)
    );
    assert!(
        !events.iter().any(|e| e.id == other),
        "the other guest saw nothing"
    );
    let after = room.score(id).unwrap();
    assert!(after >= before, "score kept: {before} then {after}");
    // The guest's own view shows its score again, and its inputs ride and
    // are acknowledged on the new link (back the way it came).
    let from = room.host.runner.game.rider(id).unwrap().pos;
    let back = Input {
        yaw: room
            .host
            .runner
            .game
            .rider(id)
            .unwrap()
            .yaw
            .wrapping_add(i16::MIN),
        ..RIDE
    };
    wait("riding again", 30, || {
        room.turn(&mut [(&mut a, back), (&mut b, Input::default())])?;
        on_play(&a);
        let c = a.as_ref().unwrap();
        let acked = c.view.latest.as_ref().is_some_and(|s| s.own.ack > 0);
        let shown = c.view.scores.get(&id).map(|s| s.frags);
        let moved = room.host.runner.game.rider(id).unwrap().pos.distance(from);
        Ok(acked && shown.is_some_and(|s| s >= before) && moved > 3.)
    })?;
    drop((a, b));
    assert!(room.close()? > 0);
    Ok(())
}

/// A reconnect counts down the seat hold from the drop, in whole seconds,
/// trying at least every 2 s.
#[test]
fn a_reconnect_counts_down_the_hold() {
    let start = Instant::now();
    let r = Reconnecting {
        dropped: start,
        until: start + SEAT_HOLD,
    };
    assert_eq!(r.seconds_left(start), SEAT_HOLD.as_secs());
    assert_eq!(r.seconds_left(start + SEAT_HOLD), 0);
    assert!(REDIAL_EVERY <= Duration::from_secs(2));
}
