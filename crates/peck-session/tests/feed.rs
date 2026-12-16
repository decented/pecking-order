//! The kill feed a client receives matches the authority's frags one for one.
use fray_netlab::shaper::{DirProfile, Profile, Shaper};
use peck_session::{authority::*, *};
use std::{
    collections::BTreeMap,
    net::{Ipv4Addr, SocketAddr},
    time::{Duration, Instant},
};

fn eight_bots() -> Rules {
    Rules {
        bots: 8,
        seats: 9,
        ..Rules::default()
    }
}

/// What the simulation did on one tick, read from the score counters and
/// rider states rather than from the kill log under test.
#[derive(Default, Debug)]
struct TickTruth {
    killers: Vec<u64>,
    weapons: Vec<Weapon>,
    fallen: Vec<u64>,
}

fn truth(game: &Game, kills_before: [u32; 6]) -> TickTruth {
    let mut t = TickTruth::default();
    for (id, moment) in game.combat_moments() {
        t.killers
            .extend(std::iter::repeat_n(id, usize::from(moment.frags)));
    }
    for (weapon, (now, before)) in game.kills.iter().zip(kills_before).enumerate() {
        let weapon = [
            Weapon::Laser,
            Weapon::Egg,
            Weapon::Seed,
            Weapon::Zap,
            Weapon::Peck,
            Weapon::Sling,
        ][weapon];
        t.weapons
            .extend(std::iter::repeat_n(weapon, (now - before) as usize));
    }
    for entry in game.scores() {
        let r = game.rider(entry.id).unwrap();
        if r.dead == 120 && r.hurt_tick == game.tick_no {
            t.fallen.push(entry.id);
        }
    }
    t.killers.sort_unstable();
    t.weapons.sort_unstable_by_key(|w| *w as u8);
    t
}

fn check_against_truth(records: &[KillRecord], ticks: &BTreeMap<u32, TickTruth>) {
    let frags: Vec<_> = records.iter().filter(|r| r.is_frag()).collect();
    let expected: usize = ticks.values().map(|t| t.killers.len()).sum();
    assert_eq!(frags.len(), expected, "frag count");
    for (tick, t) in ticks.iter().filter(|(_, t)| !t.killers.is_empty()) {
        let here: Vec<_> = frags.iter().filter(|r| r.tick == *tick).collect();
        let mut killers: Vec<_> = here.iter().map(|r| r.killer).collect();
        killers.sort_unstable();
        assert_eq!(killers, t.killers, "killers at tick {tick}");
        // The match tallies count the classic weapons only: the Golden
        // Goose (v71) scores outside them.
        let mut weapons: Vec<_> = here
            .iter()
            .map(|r| r.weapon)
            .filter(|w| (*w as usize) < Weapon::TALLIED)
            .collect();
        weapons.sort_unstable_by_key(|w| *w as u8);
        assert_eq!(weapons, t.weapons, "weapons at tick {tick}");
        let mut victims: Vec<_> = here.iter().map(|r| r.victim).collect();
        victims.sort_unstable();
        victims.dedup();
        assert_eq!(victims.len(), here.len(), "one frag per victim at {tick}");
        assert!(
            victims.iter().all(|v| t.fallen.contains(v)),
            "victims at tick {tick}: {victims:?} not in {:?}",
            t.fallen
        );
    }
    assert!(
        frags
            .iter()
            .all(|r| ticks[&r.tick].killers.contains(&r.killer))
    );
    assert!(records.windows(2).all(|w| w[1].seq == w[0].seq + 1));
}

#[test]
fn an_eight_bot_match_feed_matches_the_authority_even_when_messages_are_lost() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-feed-{}", std::process::id()));
    let mut runner = Runner::new_optional(&dir, eight_bots(), 19)?;
    runner.events.push(Action::Join(1));
    let mut clean = ClientView::default();
    let mut lossy = ClientView::default();
    let mut feeds = 0;
    let mut lossy_through = None;
    let mut ticks = BTreeMap::new();
    while runner.game.outcome().is_none() && runner.game.tick_no < MATCH_TICKS {
        let before = runner.game.kills;
        for command in runner.step()? {
            let Command::Send {
                delivery: Delivery::Reliable,
                bytes,
                ..
            } = command
            else {
                continue;
            };
            clean.standings(&bytes);
            if let Some(feed) = KillFeed::read(&bytes) {
                feeds += 1;
                // Lose every third kill-feed message on the way to this client.
                if feeds % 3 == 0 {
                    continue;
                }
                lossy_through = feed.records.last().map(|r| r.seq);
            }
            lossy.standings(&bytes);
        }
        ticks.insert(runner.game.tick_no, truth(&runner.game, before));
    }
    let total: u32 = runner.game.kills.iter().sum();
    assert!(total >= 25, "a full match ({total} frags)");
    assert!(runner.game.outcome().is_some());
    assert_eq!(clean.finished, runner.game.outcome());
    check_against_truth(clean.kills.records(), &ticks);
    assert_eq!(
        clean
            .kills
            .records()
            .iter()
            .filter(|r| r.is_frag() && (r.weapon as usize) < Weapon::TALLIED)
            .count(),
        total as usize
    );
    assert!(clean.kills.records().iter().any(|r| !r.is_frag()));
    // The resent window fills every gap left by a lost message.
    let through = lossy_through.unwrap();
    let delivered: Vec<_> = clean
        .kills
        .records()
        .iter()
        .copied()
        .filter(|r| r.seq <= through)
        .collect();
    assert_eq!(lossy.kills.records(), &delivered[..]);
    assert!(feeds > 30);
    // A replay rebuilds the same records from the recorded inputs.
    runner.flush()?;
    let mut replayed = KillLog::default();
    replay_with(&runner.path, |game| {
        replayed.merge(game.kill_records().copied())
    })?;
    assert_eq!(replayed.records(), clean.kills.records());
    drop(runner);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_rider_who_joins_mid_match_receives_the_current_feed_window() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-feed-join-{}", std::process::id()));
    let rules = Rules {
        seats: 10,
        ..eight_bots()
    };
    let mut runner = Runner::new_optional(&dir, rules, 19)?;
    runner.events.push(Action::Join(1));
    while runner.game.kill_records().count() < 3 {
        runner.step()?;
        assert!(runner.game.tick_no < MATCH_TICKS, "the bots fought");
    }
    // Step on until a tick with no new record, so only the join can send one.
    let quiet = loop {
        runner.events.push(Action::Join(2));
        let commands = runner.step()?;
        let added = runner
            .game
            .kill_records()
            .last()
            .is_some_and(|r| r.tick == runner.game.tick_no);
        if !added {
            break commands;
        }
        runner.events.push(Action::Leave(2, "retry".into()));
        runner.step()?;
    };
    let window: Vec<_> = runner.game.kill_records().copied().collect();
    let mut late = ClientView::default();
    let mut sent = 0;
    for command in quiet {
        if let Command::Send {
            target,
            delivery: Delivery::Reliable,
            bytes,
        } = command
            && KillFeed::read(&bytes).is_some()
        {
            assert!(matches!(target, Target::Player(PlayerId(2))));
            late.standings(&bytes);
            sent += 1;
        }
    }
    assert_eq!(sent, 1);
    assert_eq!(late.kills.records(), &window[..]);
    // Riders already seated hear nothing more until the next record.
    let next = runner.step()?;
    let added = runner
        .game
        .kill_records()
        .last()
        .is_some_and(|r| r.tick == runner.game.tick_no);
    assert!(
        added
            || next.iter().all(
                |c| !matches!(c, Command::Send { bytes, .. } if KillFeed::read(bytes).is_some())
            )
    );
    drop(runner);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_lan_guest_receives_every_frag_over_a_lossy_link() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-feed-lan-{}", std::process::id()));
    let mut host = Host::open(&dir, eight_bots(), false, 19)?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let local = loop {
        host.poll()?;
        if let Some(a) = host.handle.local_addr() {
            break SocketAddr::from((Ipv4Addr::LOCALHOST, a.port()));
        }
        assert!(Instant::now() < deadline, "host startup");
        std::thread::sleep(Duration::from_millis(2));
    };
    let shaper = Shaper::spawn(local, Profile::both(DirProfile::loss(0.05)), 7)?;
    let mut client = Client::dial(&dir, shaper.front_addr(), &host.handle.lan_token());
    let deadline = Instant::now() + Duration::from_secs(20);
    while client.id.is_none() {
        host.poll()?;
        client.poll()?;
        assert!(Instant::now() < deadline, "guest admission");
        std::thread::sleep(Duration::from_millis(2));
    }
    let mut authority = KillLog::default();
    let mut ticks = BTreeMap::new();
    while host.runner.game.tick_no < 2400 {
        host.poll()?;
        client.poll()?;
        let before = host.runner.game.kills;
        host.step()?;
        authority.merge(host.runner.game.kill_records().copied());
        ticks.insert(host.runner.game.tick_no, truth(&host.runner.game, before));
        client.step(Input::default());
        std::thread::sleep(Duration::from_millis(1));
    }
    let frags = authority.records().iter().filter(|r| r.is_frag()).count();
    assert!(frags >= 5, "the bots fought ({frags} frags)");
    check_against_truth(authority.records(), &ticks);
    let deadline = Instant::now() + Duration::from_secs(20);
    while client.view.kills.records() != authority.records() {
        host.poll()?;
        client.poll()?;
        assert!(
            Instant::now() < deadline,
            "guest has {} of {} records",
            client.view.kills.records().len(),
            authority.records().len()
        );
        std::thread::sleep(Duration::from_millis(2));
    }
    let stats = shaper.stats();
    assert!(stats.down.dropped_loss > 0, "the link lost packets");
    drop(client);
    drop(host);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
