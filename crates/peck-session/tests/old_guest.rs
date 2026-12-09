//! A room changes arena and rules between matches with a guest from an
//! older release seated: the guest is a real build of that release, run as
//! its own process, so this test needs it built first and is skipped
//! without it.
//!
//! Build the guest from the 0.9.55 release (`a890d12`) in a separate
//! checkout, as a small program on that checkout's `peck-session` that
//! dials `ADDR TOKEN`, rides forward for `SECONDS`, and prints:
//!
//! - `LOBBY <round> <arena> <mode> bots=<n>` when its lobby changes,
//! - `MAP <round> <arena> id=<rider>` when its snapshots change arena,
//! - `STAT <round> <arena> tick=<t> ack=<a> worst=<m> finished=<bool>`
//!   twice a second (`worst`: its largest prediction correction this
//!   match, in metres, once 60 inputs are acknowledged),
//! - `ERR <reason>` if its link closes.
//!
//! Then `PECK_OLD_GUEST=/path/to/that/binary cargo test --release
//! -p peck-session --test old_guest`.
use peck_session::*;
use std::{
    io::{BufRead, BufReader},
    net::{Ipv4Addr, SocketAddr},
    process::{Child, Command, Stdio},
    sync::mpsc::{Receiver, channel},
    time::{Duration, Instant},
};

struct Guest {
    child: Child,
    lines: Receiver<String>,
    seen: Vec<String>,
}
impl Drop for Guest {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

struct Room {
    host: Host,
    guest: Guest,
    next: Instant,
}
impl Room {
    /// Step the room at 60 Hz until the guest prints a line `ready` takes.
    fn until(&mut self, what: &str, mut ready: impl FnMut(&str) -> bool) -> String {
        let limit = Instant::now() + Duration::from_secs(40);
        loop {
            self.host.poll().unwrap();
            self.host.step().unwrap();
            while let Ok(line) = self.guest.lines.try_recv() {
                assert!(!line.starts_with("ERR"), "the old guest left: {line}");
                self.guest.seen.push(line.clone());
                if ready(&line) {
                    return line;
                }
            }
            assert!(
                Instant::now() < limit,
                "timed out: {what}; the guest said {:?}",
                &self.guest.seen[self.guest.seen.len().saturating_sub(8)..]
            );
            self.next += Duration::from_micros(16_667);
            if self.next < Instant::now() {
                self.next = Instant::now();
            }
            std::thread::sleep(self.next.saturating_duration_since(Instant::now()));
        }
    }
    /// The guest rides `round` on `map`: its prediction holds (within the
    /// 1 m the other loopback tests allow) and the host takes its inputs.
    fn rides(&mut self, round: u16, map: ArenaId) {
        let line = self.until("the guest on the new arena", |l| {
            l.starts_with(&format!("MAP {round} {map:?} "))
        });
        let id: u64 = line.rsplit("id=").next().unwrap().parse().unwrap();
        let before = self.host.runner.game.seat_input(id).unwrap().1;
        let stat = self.until("the guest riding", |l| {
            let ack = l
                .split_whitespace()
                .find_map(|w| w.strip_prefix("ack="))
                .and_then(|a| a.parse::<u32>().ok());
            l.starts_with(&format!("STAT {round} {map:?} ")) && ack.is_some_and(|a| a > 240)
        });
        let worst: f32 = stat
            .split_whitespace()
            .find_map(|w| w.strip_prefix("worst="))
            .unwrap()
            .parse()
            .unwrap();
        eprintln!("old guest: {stat}");
        assert!(worst < 1., "the old guest's prediction was {worst} m out");
        let after = self.host.runner.game.seat_input(id).unwrap().1;
        assert!(after > before + 60, "inputs: {before} then {after}");
        assert_eq!(self.host.runner.game.arena(), map);
    }
    fn finish(&mut self, round: u16) {
        let started = self.host.runner.game.tick_no;
        self.host.runner.game.tick_no = started.max(MATCH_TICKS) + 600;
        self.until("the result", |l| {
            l.starts_with(&format!("STAT {round} ")) && l.ends_with("finished=true")
        });
    }
}

#[test]
fn a_released_guest_follows_the_room_to_each_new_arena() {
    let Some(binary) = std::env::var_os("PECK_OLD_GUEST") else {
        eprintln!("PECK_OLD_GUEST unset: no older guest to run");
        return;
    };
    let dir = std::env::temp_dir().join(format!("peck-old-guest-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let rules = Rules {
        bots: 1,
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
            break SocketAddr::from((Ipv4Addr::LOCALHOST, a.port()));
        }
        assert!(Instant::now() < limit, "the room never opened");
        std::thread::sleep(Duration::from_millis(2));
    };
    let mut child = Command::new(binary)
        .args([addr.to_string(), host.handle.lan_token(), "150".into()])
        .stdout(Stdio::piped())
        .spawn()
        .unwrap();
    let stdout = child.stdout.take().unwrap();
    let (send, lines) = channel();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines().map_while(|l| l.ok()) {
            if send.send(line).is_err() {
                break;
            }
        }
    });
    let mut room = Room {
        host,
        guest: Guest {
            child,
            lines,
            seen: Vec::new(),
        },
        next: Instant::now(),
    };
    // Match 1 on The Coop.
    room.until("the lobby", |l| l.starts_with("LOBBY 1 Coop"));
    room.host.start_grid();
    room.rides(1, ArenaId::Coop);
    let red = Rules {
        map: ArenaId::RedGorge,
        ..rules
    };
    assert_eq!(room.host.set_rules(red), Err(RulesRefused::MidMatch));
    room.finish(1);
    // Match 2 on Red Gorge, Team Frag with two bots, set on the results.
    let teams = Rules {
        mode: Mode::Teams,
        bots: 2,
        ..red
    };
    assert_eq!(room.host.set_rules(teams), Ok(teams));
    assert!(room.host.rematch(&dir, 43).unwrap());
    room.until("the lobby on Red Gorge", |l| {
        l.starts_with("LOBBY 2 RedGorge Teams bots=2")
    });
    room.host.start_grid();
    room.rides(2, ArenaId::RedGorge);
    room.finish(2);
    // Match 3 on Thornwatch, set in the lobby after the rematch.
    assert!(room.host.rematch(&dir, 44).unwrap());
    room.until("the lobby", |l| l.starts_with("LOBBY 3 RedGorge"));
    let thorn = Rules {
        map: ArenaId::Thornwatch,
        ..rules
    };
    assert_eq!(room.host.set_rules(thorn), Ok(thorn));
    room.until("the lobby on Thornwatch", |l| {
        l.starts_with("LOBBY 3 Thornwatch FreeForAll bots=1")
    });
    room.host.start_grid();
    room.rides(3, ArenaId::Thornwatch);
    for line in room.guest.seen.iter().filter(|l| !l.starts_with("STAT")) {
        eprintln!("old guest: {line}");
    }
    drop(room);
    let _ = std::fs::remove_dir_all(&dir);
}
