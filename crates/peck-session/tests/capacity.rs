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
        collected |= f
            .own
            .kit
            .slots
            .iter()
            .any(|item| item.weapon == Weapon::Egg && item.ammo == 6);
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
