use fray_netlab::shaper::{DirProfile, Profile, Shaper};
use peck_session::*;
use std::{
    collections::VecDeque,
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    time::{Duration, Instant},
};
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() != 5 {
        return Err("usage: soak SEATS PROFILE SECONDS RECORD-DIRECTORY".into());
    }
    let seats = a[1].parse::<u8>()?;
    let seconds = a[3].parse::<u32>()?;
    let folder = PathBuf::from(&a[4]);
    let dir = match a[2].as_str() {
        "clean" => DirProfile::CLEAN,
        "rtt50" => DirProfile::delay(25),
        "rtt100" => DirProfile::delay(50),
        "loss" => DirProfile::loss(0.02),
        "jitter" => DirProfile {
            jitter_ms: 10,
            ..DirProfile::CLEAN
        },
        "cap" => DirProfile {
            rate_bytes_per_s: 7000,
            queue_bytes: 1800,
            ..DirProfile::CLEAN
        },
        _ => return Err("unknown link".into()),
    };
    let mut host = Host::open(
        &folder,
        Rules {
            map: Default::default(),
            seats,
            bots: 0,
            difficulty: 1,
            practice: false,
            mode: Mode::FreeForAll,
            // SOAK_TWISTS sets the experimental rules (bits as in Twists), e.g. 9 for
            // Nobody dies with Bunting.
            twists: Twists(
                std::env::var("SOAK_TWISTS")
                    .ok()
                    .and_then(|bits| bits.parse().ok())
                    .unwrap_or(0),
            ),
        },
        false,
        42,
    )?;
    let deadline = Instant::now() + Duration::from_secs(10);
    let local = loop {
        host.poll()?;
        if let Some(a) = host.handle.local_addr() {
            break SocketAddr::from((Ipv4Addr::LOCALHOST, a.port()));
        }
        if Instant::now() > deadline {
            return Err("host startup timeout".into());
        }
        std::thread::sleep(Duration::from_millis(2));
    };
    let shaper = Shaper::spawn(local, Profile::both(dir), 99)?;
    let token = host.handle.lan_token();
    let mut clients: Vec<_> = (0..seats)
        .map(|_| Client::dial(&folder, shaper.front_addr(), &token))
        .collect();
    let mut starts = VecDeque::new();
    let mut ages = vec![];
    let mut worst = 0f32;
    let mut immediate = 0f32;
    let mut history = VecDeque::<(u32, Vec<(u64, Rider)>)>::new();
    let mut initial = 0;
    let mut frames = 0u64;
    let mut previous = vec![0; seats as usize];
    let interval = Duration::from_secs_f64(1. / 60.);
    let mut next = Instant::now();
    let join_deadline = next + Duration::from_secs(30);
    let waiter = host.handle.waiter();
    loop {
        host.poll()?;
        for (k, c) in clients.iter_mut().enumerate() {
            c.poll()?;
            if let Some(s) = &c.view.latest
                && s.tick != previous[k]
            {
                if let Some((_, states)) = history.iter().find(|(t, _)| *t == s.tick) {
                    if !states.iter().any(|(id, r)| *id == s.id && r == &s.own) {
                        return Err("authoritative state differs in transit".into());
                    }
                    if initial > 0 {
                        immediate = immediate.max(c.view.immediate_correction());
                    }
                    frames += 1;
                } else {
                    return Err(format!("no matching authority history {}", s.tick).into());
                }
                previous[k] = s.tick;
            }
        }
        let now = Instant::now();
        if now < next {
            waiter.wait((next - now).min(Duration::from_millis(2)));
            continue;
        }
        next += interval;
        let t = host.runner.game.tick_no;
        if initial == 0 && clients.iter().all(|c| c.view.latest.is_some()) {
            initial = t;
            println!("joined {seats} at tick {t}");
        }
        if initial == 0 && now >= join_deadline {
            return Err("clients did not join".into());
        }
        for (k, c) in clients.iter_mut().enumerate() {
            let mut i = Input {
                yaw: (t.wrapping_mul(62) + k as u32 * 7000) as i16,
                forward: 110,
                side: if (t / 60 + k as u32).is_multiple_of(2) {
                    72
                } else {
                    -72
                },
                buttons: JUMP | if t % 61 == 0 { FIRE } else { 0 },
                ..Default::default()
            };
            if initial > 0 && t - initial + 120 >= seconds * HZ {
                i = Input::default();
            }
            if initial > 0 && t - initial + 60 >= seconds * HZ {
                if let Some(bytes) = c.view.unacknowledged() {
                    c.handle.send_lossy(bytes.into());
                }
            } else {
                c.step(i);
                if initial > 0 {
                    // A new movement command can bring an easing camera into cover.
                    immediate = immediate.max(c.view.immediate_correction());
                }
            }
            c.view.elapse(DT);
            if initial > 0
                && let Some(s) = &c.view.latest
            {
                if let Some((_, sent)) = starts.iter().find(|(tick, _)| *tick == s.tick) {
                    ages.push(now.duration_since(*sent).as_micros() as u32);
                } else {
                    return Err("snapshot stale beyond measurement window".into());
                }
                if !c.view.correction.is_finite() {
                    return Err("non-finite correction".into());
                }
                if s.own.pos.x.abs() > arena::HALF_WIDTH
                    || s.own.pos.z.abs() > arena::HALF_LENGTH
                    || s.own.pos.y < -0.05
                {
                    return Err(
                        format!("rider left arena at tick {}: {:?}", s.tick, s.own.pos).into(),
                    );
                }
                if c.view.correction > 4. && worst <= 4. {
                    eprintln!(
                        "first large correction at tick {} rider {} at {:?}, ack {}, error {:.2}",
                        s.tick, s.id, s.own.pos, s.own.ack, c.view.correction
                    );
                }
                worst = worst.max(c.view.correction);
            }
        }
        host.step()?;
        let tick = host.runner.game.tick_no;
        history.push_back((
            tick,
            (1..=seats as u64)
                .filter_map(|id| Some((id, host.runner.game.rider(id)?)))
                .collect(),
        ));
        while history.len() > 600 {
            history.pop_front();
        }
        starts.push_back((tick, Instant::now()));
        if starts.len() > 600 {
            starts.pop_front();
        }
        if initial > 0 && tick - initial >= seconds * HZ {
            break;
        }
    }
    for c in &clients {
        let frame = c
            .view
            .latest
            .as_ref()
            .ok_or("client never received state")?;
        let predicted = c.view.predicted.ok_or("missing prediction")?;
        let authority = history
            .iter()
            .find(|(tick, _)| *tick == frame.tick)
            .and_then(|(_, seats)| seats.iter().find(|(id, _)| *id == frame.id))
            .ok_or("missing final authority state")?
            .1;
        if predicted != authority || (frame.outcome.is_none() && c.view.unacknowledged().is_some())
        {
            return Err(format!(
                "unsettled prediction for rider {} at authoritative tick {}, ack {}",
                frame.id, frame.tick, frame.own.ack
            )
            .into());
        }
    }
    host.runner.flush()?;
    ages.sort_unstable();
    let p99 = ages[ages.len() * 99 / 100] as f32 / 1000.;
    let size = clients
        .iter()
        .map(|c| c.view.max_payload)
        .max()
        .unwrap_or(0);
    let death_offset = clients
        .iter()
        .map(|c| c.view.max_death_camera_offset)
        .fold(0f32, f32::max);
    let wire = clients
        .iter()
        .map(|c| c.view.max_wire)
        .max()
        .unwrap_or_default();
    let stats = shaper.stats();
    println!(
        "seats={seats} profile={} seconds={seconds} checked_snapshots={frames} sampled_ages={} p99_age_ms={p99:.1} max_correction_m={worst:.2} max_immediate_correction_m={immediate:.2} max_snapshot_bytes={size} max_wire_bytes={wire} death_camera_offset_m={death_offset:.2} link={stats:?}",
        a[2],
        ages.len()
    );
    if size > 1024 || frames == 0 || (a[2] == "rtt50" && p99 >= 100.) || worst > 4.0 {
        return Err("soak acceptance threshold exceeded".into());
    }
    Ok(())
}
