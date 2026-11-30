use peck_session::*;
use std::time::{Duration, Instant};
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    if args.get(1).is_some_and(|x| x == "replay") {
        let path = args.get(2).ok_or("provide a .peck file")?;
        println!("Verified {} ticks", replay(path.as_ref())?);
        return Ok(());
    }
    let seats = args
        .iter()
        .position(|s| s == "--seats")
        .map(|n| args.get(n + 1).ok_or("Missing seat count"))
        .transpose()?
        .map(|v| v.parse::<u8>())
        .transpose()?
        .unwrap_or(16);
    if !(1..=128).contains(&seats) {
        return Err("Choose 1 to 128 seats".into());
    }
    let map = match args.iter().position(|s| s == "--arena") {
        None => ArenaId::Coop,
        Some(i) => match args.get(i + 1).map(String::as_str) {
            Some("coop") => ArenaId::Coop,
            Some("red-gorge") => ArenaId::RedGorge,
            Some("thornwatch") => ArenaId::Thornwatch,
            _ => return Err("Choose --arena coop, red-gorge or thornwatch".into()),
        },
    };
    let measure = args.iter().any(|s| s == "--measure");
    let mut times = Vec::new();
    let mut h = Host::open(
        &data_dir(),
        Rules {
            map,
            seats,
            ..Default::default()
        },
        !args.iter().any(|s| s == "--private"),
        42,
    )?;
    let waiter = h.handle.waiter();
    let dt = Duration::from_secs_f64(1. / 60.);
    let mut next = Instant::now();
    let mut shown = false;
    let until_empty = args.iter().any(|x| x == "--until-empty");
    let mut had_players = false;
    loop {
        h.poll()?;
        had_players |= h.player_count() > 0;
        for note in h.notices.drain(..) {
            println!("{note}");
        }
        if !shown && let Some(addr) = h.handle.local_addr() {
            println!(
                "Join by address on port {}. LAN token {}",
                addr.port(),
                h.handle.lan_token()
            );
            shown = true;
        }
        let now = Instant::now();
        if now >= next {
            let begin = Instant::now();
            h.step()?;
            if measure && h.player_count() == usize::from(seats) {
                times.push(begin.elapsed().as_micros() as u64);
            }
            if until_empty && had_players && h.player_count() == 0 {
                h.runner.flush()?;
                println!("Match recorded through tick {}", h.runner.game.tick_no);
                if !times.is_empty() {
                    times.sort_unstable();
                    println!(
                        "Full room ticks {} p50 {} us p99 {} us",
                        times.len(),
                        times[times.len() / 2],
                        times[times.len() * 99 / 100]
                    );
                }
                h.handle.shutdown();
                return Ok(());
            }
            next += dt;
        } else {
            waiter.wait(next - now);
        }
    }
}
