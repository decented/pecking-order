//! Exercise admission at the same Fray endpoint the graphical clients use.
use peck_session::*;
use std::{
    net::{Ipv4Addr, SocketAddr},
    path::Path,
    time::{Duration, Instant},
};

struct Room {
    host: Host,
    clients: Vec<Client>,
}
impl Room {
    fn until(&mut self, mut ready: impl FnMut(&mut Self) -> bool) -> Result<()> {
        let limit = Instant::now() + Duration::from_secs(15);
        loop {
            self.host.poll()?;
            for client in &mut self.clients {
                client.poll()?;
            }
            self.host.step()?;
            if ready(self) {
                return Ok(());
            }
            if Instant::now() >= limit {
                return Err("timed out waiting for LAN admission".into());
            }
            std::thread::sleep(Duration::from_millis(16));
        }
    }
    fn dial(&self, dir: &Path) -> Client {
        let addr = self.host.handle.local_addr().unwrap();
        Client::dial(
            dir,
            SocketAddr::from((Ipv4Addr::LOCALHOST, addr.port())),
            &self.host.handle.lan_token(),
        )
    }
}

fn ids(lobby: &LobbyStatus) -> Vec<u64> {
    lobby.riders.iter().map(|r| r.id).collect()
}

#[test]
fn a_desktop_room_names_its_riders_fills_bots_and_returns_to_the_lobby() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-lan-rematch-{}", std::process::id()));
    let rules = Rules {
        map: ArenaId::RedGorge,
        bots: 4,
        difficulty: 0,
        mode: Mode::Teams,
        ..Default::default()
    };
    let mut room = Room {
        host: Host::open(&dir, rules, false, 42)?
            .single_match()
            .with_grid_lobby(),
        clients: Vec::new(),
    };
    room.until(|r| r.host.handle.local_addr().is_some())?;
    // One person and four bots may start: the grid needs two riders.
    room.clients.push(room.dial(&dir).with_character(7));
    room.until(|r| r.clients[0].lobby.is_some())?;
    {
        let lobby = room.clients[0].lobby.as_ref().unwrap();
        assert_eq!(
            lobby.riders,
            [LobbyRider {
                id: 1,
                character: 7
            }]
        );
        assert_eq!(
            (lobby.mode, lobby.bots, lobby.difficulty),
            (Mode::Teams, 4, 0)
        );
        assert_eq!((lobby.seats, lobby.round), (12, 1));
    }
    assert!(room.host.can_start());
    room.clients.push(room.dial(&dir).with_character(12));
    room.until(|r| {
        r.clients.iter().all(|c| {
            c.lobby
                .as_ref()
                .is_some_and(|l| l.riders.iter().map(|r| r.character).eq([7, 12]))
        })
    })?;
    let first = room.host.runner.path.clone();
    room.host.start_grid();
    room.until(|r| r.clients.iter().all(|c| c.view.latest.is_some()))?;
    let bots = |room: &Room| (1001..=1004).all(|id| room.host.runner.game.rider(id).is_some());
    assert!(bots(&room));
    // A rematch before the result does nothing.
    assert!(!room.host.rematch(&dir, 43)?);
    let started = room.clients[0].view.started.unwrap();
    room.host.runner.game.tick_no = started + MATCH_TICKS - 1;
    room.until(|r| r.clients.iter().all(|c| c.view.finished.is_some()))?;
    // Guests stay connected on the results.
    for _ in 0..30 {
        room.host.poll()?;
        room.host.step()?;
        for c in &mut room.clients {
            c.poll()?;
        }
        std::thread::sleep(Duration::from_millis(5));
    }
    assert_eq!(room.host.riders(), 2);
    assert!(room.host.rematch(&dir, 43)?);
    assert_ne!(room.host.runner.path, first);
    room.until(|r| {
        r.clients.iter().all(|c| {
            c.view.finished.is_none()
                && c.view.latest.is_none()
                && c.lobby
                    .as_ref()
                    .is_some_and(|l| l.round == 2 && ids(l) == [1, 2])
        })
    })?;
    room.host.start_grid();
    room.until(|r| r.clients.iter().all(|c| c.view.latest.is_some()))?;
    assert!(bots(&room));
    assert!(room.host.runner.game.rider(1).is_some() && room.host.runner.game.rider(2).is_some());
    room.until(|r| {
        r.clients[0].step(Input {
            forward: 127,
            ..Default::default()
        });
        r.clients[0]
            .view
            .latest
            .as_ref()
            .is_some_and(|frame| frame.own.ack > 0)
    })?;
    room.host.runner.flush()?;
    assert_eq!(
        replay(&room.host.runner.path)?,
        room.host.runner.game.tick_no
    );
    // The first match's recording stays on disk (its clock was skipped
    // ahead above, so it isn't replayed here).
    assert!(first.exists());
    drop(room);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_dedicated_room_records_ticks_only_while_seats_are_active() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-idle-host-{}", std::process::id()));
    let mut room = Room {
        host: Host::open(&dir, Rules::default(), false, 42)?,
        clients: Vec::new(),
    };
    room.until(|r| r.host.handle.local_addr().is_some())?;
    for _ in 0..12 {
        room.host.step()?;
    }
    assert_eq!(room.host.runner.game.tick_no, 0);

    room.clients.push(room.dial(&dir));
    room.until(|r| r.clients[0].view.latest.is_some())?;
    assert!(room.host.runner.game.rider(1).is_some());
    room.clients.clear();
    room.until(|r| r.host.player_count() == 0)?;
    let end = room.host.runner.game.tick_no;
    assert!(room.host.runner.game.rider(1).is_none());
    for _ in 0..12 {
        room.host.step()?;
    }
    assert_eq!(room.host.runner.game.tick_no, end);
    assert_eq!(replay(&room.host.runner.path)?, end);
    drop(room);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_desktop_room_opens_and_accepts_a_guest_when_recording_storage_is_blocked() -> Result<()> {
    let path = std::env::temp_dir().join(format!("peck-lan-profile-{}", std::process::id()));
    std::fs::File::create_new(&path)?;
    assert!(Host::open(&path, Rules::default(), false, 42).is_err());
    let mut room = Room {
        host: Host::open_desktop(&path, Rules::default(), 42, false)?,
        clients: Vec::new(),
    };
    assert!(room.host.runner.recording_error().is_some());
    room.until(|r| r.host.handle.local_addr().is_some())?;
    room.clients.push(room.dial(&path));
    room.until(|r| r.clients[0].lobby.is_some())?;
    assert_eq!(room.host.player_count(), 1);
    assert_eq!(room.host.runner.game.tick_no, 0);
    drop(room);
    std::fs::remove_file(path)?;
    Ok(())
}

#[test]
fn a_lan_grid_waits_for_the_host_and_restarts_after_a_guest_leaves() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-lan-grid-{}", std::process::id()));
    let rules = Rules {
        map: ArenaId::Thornwatch,
        ..Default::default()
    };
    let mut room = Room {
        host: Host::open(&dir, rules, false, 42)?
            .single_match()
            .with_grid_lobby(),
        clients: Vec::new(),
    };
    room.until(|r| r.host.handle.local_addr().is_some())?;
    room.clients.push(room.dial(&dir));
    room.until(|r| r.clients[0].lobby.is_some())?;
    room.host.start_grid();
    assert_eq!(room.host.runner.game.tick_no, 0);
    room.clients.push(room.dial(&dir));
    room.until(|r| {
        r.clients.iter().all(|client| {
            client.lobby.as_ref().is_some_and(|lobby| {
                ids(lobby) == [1, 2] && lobby.arena == rules.map && lobby.countdown.is_none()
            })
        })
    })?;
    assert!(
        room.clients
            .iter()
            .all(|client| client.view.latest.is_none())
    );
    for _ in 0..500 {
        room.clients[0].step(Input {
            forward: 127,
            ..Default::default()
        });
    }
    room.host.start_grid();
    room.until(|r| {
        r.clients.iter().all(|client| {
            client
                .lobby
                .as_ref()
                .is_some_and(|lobby| lobby.countdown == Some(3))
        })
    })?;
    room.clients.pop().unwrap().handle.shutdown();
    room.until(|r| {
        r.clients[0]
            .lobby
            .as_ref()
            .is_some_and(|lobby| ids(lobby) == [1] && lobby.countdown.is_none())
    })?;
    assert_eq!(room.host.runner.game.tick_no, 0);
    room.clients.push(room.dial(&dir));
    room.until(|r| {
        r.clients[1]
            .lobby
            .as_ref()
            .is_some_and(|lobby| ids(lobby) == [1, 3] && lobby.countdown.is_none())
    })?;
    room.host.start_grid();
    room.until(|r| {
        r.clients
            .iter()
            .all(|client| client.view.started == Some(1) && client.view.latest.is_some())
    })?;
    assert!(room.clients.iter().all(|client| client.lobby.is_none()));
    room.until(|r| {
        r.clients[0].step(Input {
            forward: 127,
            ..Default::default()
        });
        r.clients[0]
            .view
            .latest
            .as_ref()
            .is_some_and(|frame| frame.own.ack > 0)
    })?;
    room.host.runner.flush()?;
    assert_eq!(
        replay(&room.host.runner.path)?,
        room.host.runner.game.tick_no
    );
    drop(room);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_client_can_resume_input_after_several_seconds_without_authority_updates() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-lan-stale-{}", std::process::id()));
    let mut room = Room {
        host: Host::open(&dir, Rules::default(), false, 42)?,
        clients: Vec::new(),
    };
    room.until(|r| r.host.handle.local_addr().is_some())?;
    room.clients.push(room.dial(&dir));
    room.until(|r| r.clients[0].view.latest.is_some())?;
    let client = &mut room.clients[0];
    let last_ack = client.view.latest.as_ref().unwrap().own.ack;
    // The game continues sampling controls for six seconds without a fresh frame.
    for _ in 0..6 * HZ {
        client.step(Input {
            forward: 127,
            ..Input::default()
        });
    }
    let bytes = client.view.unacknowledged().unwrap();
    let sent = decode::<Inputs>(&bytes, 128).unwrap().frames[0].seq;
    assert!(sent > last_ack && sent - last_ack <= 91);
    room.until(|r| {
        let c = &mut r.clients[0];
        c.step(Input::default());
        c.view.latest.as_ref().is_some_and(|s| s.own.ack > sent)
    })?;
    drop(room);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn desktop_lan_results_keep_both_riders_on_the_final_frame() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-lan-finish-{}", std::process::id()));
    let mut room = Room {
        host: Host::open(&dir, Rules::default(), false, 42)?.single_match(),
        clients: Vec::new(),
    };
    room.until(|r| r.host.handle.local_addr().is_some())?;
    room.clients = (0..2).map(|_| room.dial(&dir)).collect();
    room.until(|r| {
        r.clients
            .iter()
            .all(|client| client.view.started.is_some() && client.view.latest.is_some())
    })?;
    let final_tick = room.clients[0].view.started.unwrap() + MATCH_TICKS;
    let path = room.host.runner.path.clone();
    // Advance to the final tick without waiting ten minutes on loopback.
    room.host.runner.game.tick_no = final_tick - 1;
    room.until(|r| {
        r.clients
            .iter()
            .all(|client| client.view.finished.is_some())
    })?;
    assert!(!room.host.handle.is_open());
    let final_size = std::fs::metadata(&path)?.len();
    for client in &room.clients {
        let final_frame = client.view.latest.as_ref().unwrap();
        assert_eq!(final_frame.tick, final_tick);
        assert_eq!(final_frame.outcome, client.view.finished);
        assert_eq!(client.view.scores.len(), 2);
    }
    room.clients.pop().unwrap().handle.shutdown();
    room.until(|r| r.host.player_count() == 1)?;
    assert_eq!(room.host.runner.game.tick_no, final_tick);
    assert_eq!(std::fs::metadata(path)?.len(), final_size);
    assert_eq!(room.clients[0].view.scores.len(), 2);
    drop(room);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn sixteen_connected_riders_fill_the_room_and_a_vacated_seat_reopens() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-capacity-{}", std::process::id()));
    let mut room = Room {
        host: Host::open(&dir, Rules::default(), false, 27)?,
        clients: Vec::new(),
    };
    room.until(|r| r.host.handle.local_addr().is_some())?;
    room.clients = (0..16).map(|_| room.dial(&dir)).collect();
    room.until(|r| r.clients.iter().all(|c| c.view.latest.is_some()))?;
    let mut extra = room.dial(&dir);
    let mut refusal = String::new();
    room.until(|_| match extra.poll() {
        Err(e) => {
            refusal = e.to_string();
            true
        }
        Ok(_) => false,
    })?;
    assert!(
        refusal.to_ascii_lowercase().contains("room full"),
        "{refusal}"
    );
    assert!(extra.view.latest.is_none());
    assert_eq!(room.host.player_count(), 16);
    println!("All sixteen seats connected. Seventeenth client: {refusal}");
    room.clients.pop().unwrap().handle.shutdown();
    room.until(|r| r.host.player_count() == 15)?;
    room.clients.push(room.dial(&dir));
    room.until(|r| r.host.player_count() == 16 && r.clients.last().unwrap().view.latest.is_some())?;
    println!("A replacement client joined after one rider left.");
    room.host.runner.flush()?;
    drop(room);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_lan_pickup_and_egg_jump_reach_both_graphical_clients_views() -> Result<()> {
    let dir = std::env::temp_dir().join(format!("peck-lan-arsenal-{}", std::process::id()));
    let mut room = Room {
        host: Host::open(&dir, Rules::default(), false, 84)?,
        clients: Vec::new(),
    };
    room.until(|r| r.host.handle.local_addr().is_some())?;
    room.clients.push(room.dial(&dir));
    room.until(|r| r.clients[0].view.latest.is_some())?;
    room.clients.push(room.dial(&dir));
    room.until(|r| r.clients[1].view.latest.is_some())?;
    let id = room.clients[0].view.latest.as_ref().unwrap().id;
    let mut collected = false;
    let mut replicated = false;
    let mut splash = false;
    let mut jumped = false;
    let mut appearance_reached_peer = false;
    let outfit = Appearance {
        breed: 2,
        rider: 30,
        headwear: 2,
        eyewear: 1,
        neckwear: 2,
        coat_rgb: Some([32, 150, 178]),
        trim_rgb: Some([218, 87, 24]),
        ..Default::default()
    }
    .pack();
    room.until(|r| {
        let first = &mut r.clients[0];
        let f = first.view.latest.as_ref().unwrap();
        collected |= f.own.kit.slots.iter().any(|item| {
            item.weapon == Weapon::Egg && item.ammo == Balance::current().ammo(Weapon::Egg)
        });
        jumped |= collected && f.own.hp == 80 && f.own.vel.y > 3.;
        let cmd = if collected {
            Input {
                pitch: -31000,
                buttons: if f.own.hp == 100 { FIRE } else { 0 },
                ..Default::default()
            }
        } else {
            Input {
                forward: 127,
                ..Default::default()
            }
        };
        first.step(Input {
            livery: outfit,
            ..cmd
        });
        let second = &mut r.clients[1];
        if let Some(remote) = &second.view.latest {
            appearance_reached_peer |= remote
                .others
                .iter()
                .any(|r| r.id == id && r.livery == outfit);
            replicated |= remote.arena.timers[0] > 0;
            splash |= remote
                .arena
                .objects
                .iter()
                .any(|o| o.kind == ObjectKind::Explosion);
        }
        second.step(Input::default());
        jumped && splash && replicated && appearance_reached_peer
    })?;
    println!(
        "Client {id} collected six eggs, self-blasted to 80 HP and gained lift. The second Fray client received the pad timer and blast."
    );
    room.host.runner.flush()?;
    let record = room.host.runner.path.clone();
    assert!(replay(&record)? > 0);
    drop(room);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
