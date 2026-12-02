//! Display-free LAN client for scripted duels. It submits normal rider inputs.
use peck_session::*;
use std::time::{Duration, Instant};
fn angle(a: f32) -> i16 {
    (a * 10430.378) as i32 as i16
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    let usage = "peck-client [ADDRESS:PORT TOKEN]";
    if matches!(args.first().map(String::as_str), Some("-h" | "--help")) {
        println!("{usage}\nRuns a scripted duel. Omit the invite to discover a LAN room.");
        return Ok(());
    }
    let dir = data_dir();
    let mut client = if let [address, token] = args.as_slice() {
        Client::dial(&dir, address.parse()?, token)
    } else if args.is_empty() {
        let mut browser = Browse::new(&dir)?;
        let start = Instant::now();
        loop {
            if let Some(c) = browser.poll() {
                break c;
            }
            if start.elapsed() > Duration::from_secs(30) {
                return Err("no LAN beacon".into());
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    } else {
        return Err(usage.into());
    };
    let start = Instant::now();
    let mut engaged = None;
    let mut own_hit = false;
    let mut remote_hit = false;
    let mut frag = false;
    let mut saw_death = false;
    let mut respawn = false;
    let mut tick = 0u32;
    let mut next = start;
    let dt = Duration::from_secs_f64(1. / 60.);
    let waiter = client.handle.waiter();
    loop {
        client.poll()?;
        let now = Instant::now();
        if now - start > Duration::from_secs(55) {
            return Err(format!("duel timed out: id {:?}, own damage={own_hit}, opponent damage={remote_hit}, frag={frag}, death={saw_death}, respawn={respawn}",client.id).into());
        }
        if now < next {
            waiter.wait(next - now);
            continue;
        }
        next += dt;
        tick += 1;
        let mut input = Input::default();
        if let Some(s) = &client.view.latest {
            own_hit |= s.own.hp < 100;
            if s.id == 2 && s.own.dead > 0 {
                saw_death = true;
            }
            if s.id == 2 && saw_death && s.own.hp > 0 && s.own.dead == 0 {
                respawn = true;
            }
            if let Some(remote) = s.others.first() {
                if engaged.is_none() {
                    println!(
                        "Rider {} sees opponent {} at tick {}",
                        s.id, remote.id, s.tick
                    );
                    engaged = Some(now);
                }
                remote_hit |= remote.hp < 100;
                if s.id == 1 && remote.hp == 0 {
                    saw_death = true;
                }
                if s.id == 1 && saw_death && remote.hp > 0 {
                    respawn = true;
                }
                let aim = remote.position() + Vec3::Y * 1.12 - s.own.eye();
                input.yaw = angle(aim.x.atan2(aim.z));
                input.pitch = (aim.y.atan2(aim.x.hypot(aim.z)) * 20860.75) as i16;
                if s.own.hp > 0 && remote.hp > 0 && (s.id == 1 || !remote_hit) {
                    input.buttons = FIRE;
                }
            }
            frag |= client.view.scores.values().any(|row| row.frags > 0);
        }
        client.step(input);
        client.view.elapse(DT);
        if engaged.is_some_and(|t| now - t > Duration::from_secs(11))
            && own_hit
            && remote_hit
            && frag
            && (respawn || client.id == Some(1) && saw_death)
        {
            println!(
                "DUEL PASS ticks={tick} own_damage={own_hit} opponent_damage={remote_hit} frag={frag} respawn={respawn} max_snapshot_bytes={}",
                client.view.max_payload
            );
            break;
        }
    }
    Ok(())
}
