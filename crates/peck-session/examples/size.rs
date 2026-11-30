//! Short exploratory loopback size measurement. A child process owns the dedicated Fray server.
use peck_session::*;
use std::{
    io::{BufRead, BufReader},
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    process::{Child, Command, Stdio},
    time::{Duration, Instant},
};
struct Server(Child);
impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}
fn cpu_ticks(pid: u32) -> Result<u64> {
    let stat = std::fs::read_to_string(format!("/proc/{pid}/stat"))?;
    let fields: Vec<_> = stat
        .rsplit_once(')')
        .ok_or("invalid proc stat")?
        .1
        .split_whitespace()
        .collect();
    Ok(fields[11].parse::<u64>()? + fields[12].parse::<u64>()?)
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().collect();
    let seats = args.get(1).ok_or("provide seats")?.parse::<u8>()?;
    let dir = PathBuf::from(args.get(2).ok_or("provide scratch path")?);
    std::fs::create_dir_all(&dir)?;
    let host = std::env::current_exe()?
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .join("peck-host");
    let mut server = Server(
        Command::new(host)
            .args([
                "--seats",
                &seats.to_string(),
                "--until-empty",
                "--measure",
                "--private",
            ])
            .env("PECK_DATA_DIR", dir.join("host"))
            .stdout(Stdio::piped())
            .spawn()?,
    );
    let mut reader = BufReader::new(server.0.stdout.take().unwrap());
    let mut line = String::new();
    let (port, token) = loop {
        line.clear();
        if reader.read_line(&mut line)? == 0 {
            return Err("host stopped".into());
        }
        if let Some(s) = line.strip_prefix("Join by address on port ") {
            let (p, t) = s.split_once(". LAN token ").ok_or("missing invite")?;
            break (p.parse::<u16>()?, t.trim().to_owned());
        }
    };
    let addr = SocketAddr::from((Ipv4Addr::LOCALHOST, port));
    let mut clients = Vec::new();
    let mut started = None;
    let mut before = 0;
    let mut initial_bytes = Vec::new();
    let mut next = Instant::now();
    let limit = next + Duration::from_secs(90);
    let mut t = 0u32;
    let hz = String::from_utf8(Command::new("getconf").arg("CLK_TCK").output()?.stdout)?
        .trim()
        .parse::<f64>()?;
    loop {
        if t.is_multiple_of(3) && clients.len() < usize::from(seats) {
            clients.push(Client::dial(&dir.join("peers"), addr, &token));
        }
        for (k, c) in clients.iter_mut().enumerate() {
            c.poll()?;
            if c.view.latest.is_some() {
                c.step(Input {
                    forward: 110,
                    side: if k.is_multiple_of(2) { 72 } else { -72 },
                    yaw: (t.wrapping_mul(65) + k as u32 * 7000) as i16,
                    buttons: JUMP | if t.is_multiple_of(61) { FIRE } else { 0 },
                    ..Default::default()
                });
            }
        }
        if clients.len() == usize::from(seats) && clients.iter().all(|c| c.view.latest.is_some()) {
            let now = Instant::now();
            match started {
                None => {
                    started = Some(now);
                    before = cpu_ticks(server.0.id())?;
                    initial_bytes = clients.iter().map(|c| c.view.received_bytes).collect();
                }
                Some(start) if (now - start) >= Duration::from_secs(8) => {
                    let seconds = (now - start).as_secs_f64();
                    let cpu = 100. * (cpu_ticks(server.0.id())? - before) as f64 / hz / seconds;
                    let mut rates: Vec<_> = clients
                        .iter()
                        .zip(initial_bytes)
                        .map(|(c, b)| (c.view.received_bytes - b) as f64 / seconds)
                        .collect();
                    rates.sort_by(f64::total_cmp);
                    println!(
                        "{seats} connected Fray clients, {seconds:.2}s, dedicated process {cpu:.1}% of one core, received snapshot bytes/s per client min {:.0} median {:.0} max {:.0}",
                        rates[0],
                        rates[rates.len() / 2],
                        rates.last().unwrap()
                    );
                    for c in clients.drain(..) {
                        c.handle.shutdown();
                    }
                    break;
                }
                _ => {}
            }
        }
        if Instant::now() > limit {
            return Err(format!(
                "Admission timed out at {} of {seats}",
                clients.iter().filter(|c| c.view.latest.is_some()).count()
            )
            .into());
        }
        t += 1;
        next += Duration::from_secs_f64(1. / 60.);
        std::thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    drop(clients);
    for line in reader.lines() {
        let s = line?;
        if s.starts_with("Full room") {
            println!("{s}");
        }
    }
    if !server.0.wait()?.success() {
        return Err("dedicated server failed".into());
    }
    Ok(())
}
