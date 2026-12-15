use peck_session::*;
use std::{
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const HELP: &str = "Pecking Order dedicated LAN host

peck-host [--arena coop-oval|clover|polder|quarry|cinder|glacier|flyover|mesa] [--seats 1–128]
          [--private] [--until-empty] [--measure]
peck-host replay MATCH.peck

--private      Hide the room from LAN discovery.
--until-empty  Exit after the last rider leaves.
--measure      Print simulation timings when the host exits.
replay         Verify every tick of a recording.

Press Ctrl+C to save the current recording and close the room.";

fn main() -> Result<()> {
    let mut args = std::env::args().skip(1).peekable();
    if matches!(args.peek().map(String::as_str), Some("-h" | "--help")) {
        println!("{HELP}");
        return Ok(());
    }
    if args.peek().is_some_and(|arg| arg == "replay") {
        let path = args.nth(1).ok_or("Provide a .peck file")?;
        if args.next().is_some() {
            return Err("Provide one recording to verify".into());
        }
        println!("Verified {} ticks", replay(path.as_ref())?);
        return Ok(());
    }
    let mut seats = 16;
    let mut map = ArenaId::ALL[0];
    let mut beacon = true;
    let mut measure = false;
    let mut until_empty = false;
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--seats" => seats = args.next().ok_or("Missing seat count")?.parse::<u8>()?,
            "--arena" => map = args.next().ok_or("Missing arena name")?.parse()?,
            "--private" => beacon = false,
            "--measure" => measure = true,
            "--until-empty" => until_empty = true,
            _ => return Err(format!("Unknown argument {arg}. Run peck-host --help.").into()),
        }
        // Players' games only join rooms on the arenas in the list.
        if !ArenaId::ALL.contains(&map) {
            return Err(format!(
                "{} is retired; run peck-host --help for the arenas.",
                map.slug()
            )
            .into());
        }
    }
    if !(1..=128).contains(&seats) {
        return Err("Choose 1 to 128 seats".into());
    }
    let stop_requested = Arc::new(AtomicBool::new(false));
    let interrupt = Arc::clone(&stop_requested);
    ctrlc::set_handler(move || interrupt.store(true, Ordering::Relaxed))?;
    let mut times = Vec::new();
    let mut h = Host::open(
        &data_dir(),
        Rules {
            map,
            seats,
            ..Default::default()
        },
        beacon,
        42,
    )?;
    let waiter = h.handle.waiter();
    let dt = Duration::from_secs_f64(1. / 60.);
    let mut next = Instant::now();
    let mut shown = false;
    let mut had_players = false;
    while !stop_requested.load(Ordering::Relaxed) {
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
                break;
            }
            next += dt;
        } else {
            waiter.wait(next - now);
        }
    }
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
    Ok(())
}
