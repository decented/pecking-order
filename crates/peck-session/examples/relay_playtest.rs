//! Internet-room playtest over chosen relays, stage by stage.
//!
//! ```sh
//! # Terminal 1 (the host): prints the room code once a relay carries it.
//! PECK_RELAYS=wss://edge.example.org/fray/relay PECK_DATA_DIR=/tmp/a \
//!   cargo run --release -p peck-session --example relay_playtest -- host 60
//! # Terminal 2 (the player, ideally on another network):
//! PECK_RELAYS=wss://edge.example.org/fray/relay PECK_DATA_DIR=/tmp/b \
//!   cargo run --release -p peck-session --example relay_playtest -- join CODE 30
//! ```
//!
//! The host waits for one rider, starts the match and keeps stepping. The
//! player reports: time to find the room and get an answer (rendezvous over
//! the relays), time to the first game state (QUIC up), then over the match
//! the snapshots received, gaps in the host's tick sequence, the QUIC RTT
//! (p50/p95/p99, jitter as the mean change between samples), packet loss,
//! and the UDP address family.
use peck_session::*;
use std::time::{Duration, Instant};

fn main() -> Result<()> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let dir = data_dir();
    match args.first().map(String::as_str) {
        Some("host") => host(&dir, secs(args.get(1), 60)),
        Some("join") => join(&dir, args.get(1).ok_or("join CODE [SECONDS]")?, secs(args.get(2), 30)),
        _ => Err("relay_playtest host [SECONDS] | join CODE [SECONDS]".into()),
    }
}

fn secs(a: Option<&String>, default: u64) -> Duration {
    Duration::from_secs(a.and_then(|s| s.parse().ok()).unwrap_or(default))
}

fn host(dir: &std::path::Path, run: Duration) -> Result<()> {
    let rules = Rules {
        bots: 2,
        ..Rules::default()
    };
    let start = Instant::now();
    let mut host = Host::open_desktop(dir, rules, 7, true)?;
    println!("relays: {:?}", relays(dir));
    let mut code_at = None;
    let mut started = false;
    let mut next = Instant::now();
    let period = Duration::from_secs_f64(1. / 60.);
    let mut last_report = Instant::now();
    while start.elapsed() < run {
        host.poll()?;
        if code_at.is_none()
            && let Some(code) = host.room_code()
        {
            code_at = Some(start.elapsed());
            println!(
                "CODE {code} after {} ms, relays {:?}",
                start.elapsed().as_millis(),
                host.relays_connected()
            );
        }
        if !started && host.riders() >= 1 && host.can_start() {
            host.start_grid();
            started = true;
            println!("rider joined, match started at {} ms", start.elapsed().as_millis());
        }
        if last_report.elapsed() > Duration::from_secs(5) {
            last_report = Instant::now();
            println!(
                "host t={}s riders={} relays={:?}",
                start.elapsed().as_secs(),
                host.riders(),
                host.relays_connected()
            );
        }
        host.step()?;
        next += period;
        let now = Instant::now();
        if next > now {
            std::thread::sleep(next - now);
        } else {
            next = now;
        }
    }
    Ok(())
}

fn join(dir: &std::path::Path, code: &str, run: Duration) -> Result<()> {
    println!("relays: {:?}", relays(dir));
    let start = Instant::now();
    let mut client = Client::code(dir, code);
    let mut joined_at = None;
    let mut first_state = None;
    let mut snapshots = 0u64;
    let mut last_tick = None::<u32>;
    let mut gaps = 0u64;
    let mut rtts: Vec<f64> = Vec::new();
    let mut sample = Instant::now();
    let mut stats = None;
    let mut seen_tick = None;
    let deadline_join = Duration::from_secs(45);
    loop {
        client.poll()?;
        if joined_at.is_none() && client.id.is_some() {
            joined_at = Some(start.elapsed());
            println!("joined (seat {:?}) after {} ms", client.id, start.elapsed().as_millis());
        }
        if let Some(s) = &client.view.latest
            && seen_tick != Some(s.tick)
        {
            seen_tick = Some(s.tick);
            if first_state.is_none() {
                first_state = Some(start.elapsed());
                println!("first game state after {} ms", start.elapsed().as_millis());
            }
            snapshots += 1;
            if let Some(t) = last_tick
                && s.tick > t + 1
            {
                gaps += u64::from(s.tick - t - 1);
            }
            last_tick = Some(s.tick);
        }
        if first_state.is_some() {
            client.step(Input::default());
            if sample.elapsed() > Duration::from_millis(250)
                && let Some(l) = client.handle.link_stats()
            {
                sample = Instant::now();
                rtts.push(f64::from(l.rtt_us) / 1000.);
                stats = Some(l);
            }
        }
        if first_state.is_none() && start.elapsed() > deadline_join {
            println!("FAIL: no game state after {} s; status: {}", deadline_join.as_secs(), client.status);
            return Ok(());
        }
        if let Some(t) = first_state
            && start.elapsed() > t + run
        {
            break;
        }
        std::thread::sleep(Duration::from_millis(4));
    }
    let mut sorted = rtts.clone();
    sorted.sort_by(f64::total_cmp);
    let pct = |p: f64| sorted.get(((sorted.len() as f64 - 1.) * p) as usize).copied().unwrap_or(0.);
    let jitter = if rtts.len() > 1 {
        rtts.windows(2).map(|w| (w[1] - w[0]).abs()).sum::<f64>() / (rtts.len() - 1) as f64
    } else {
        0.
    };
    println!("RESULT snapshots={snapshots} tick_gaps={gaps}");
    println!(
        "RESULT rtt_ms p50={:.2} p95={:.2} p99={:.2} jitter={:.2} samples={}",
        pct(0.5),
        pct(0.95),
        pct(0.99),
        jitter,
        rtts.len()
    );
    if let Some(l) = stats {
        println!(
            "RESULT sent_packets={} lost_packets={} loss={:.3}% (address family: this Fray revision doesn't report it; check the UDP sockets)",
            l.sent_packets,
            l.lost_packets,
            if l.sent_packets > 0 { 100. * l.lost_packets as f64 / l.sent_packets as f64 } else { 0. },
        );
    }
    Ok(())
}
