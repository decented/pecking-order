use fray_netlab::shaper::{DirProfile, Profile, Shaper};
use peck_session::*;
use std::{
    collections::{BTreeSet, VecDeque},
    net::{Ipv4Addr, SocketAddr},
    path::PathBuf,
    time::{Duration, Instant},
};

const SEED: u64 = 42;
const LINK_SEED: u64 = 99;

fn rules_profile(named: Option<&str>, legacy_bits: Option<&str>) -> Result<(&'static str, Twists)> {
    match (named, legacy_bits) {
        (Some("standard"), _) | (None, None) => Ok(("standard", Twists::STANDARD)),
        (Some("classic"), _) => Ok(("classic", Twists(0))),
        (None, Some(bits)) => Ok(("custom", Twists(bits.parse()?))),
        (Some(_), _) => Err("choose standard or classic for --rules".into()),
    }
}

/// The last second, when the clients only resend what the host has yet to take.
const DRAIN_TICKS: u32 = 60;
#[derive(Default)]
struct ClientMetrics {
    rider: Option<u64>,
    on_foot: bool,
    checked: u64,
    ages: Vec<u32>,
    worst: f32,
    immediate: f32,
    /// Corrections after the client stopped sending input, to settle the replay.
    /// No player does that, so they are reported apart from the limit.
    drain: f32,
    last_frame: (u32, u32),
}

// The age gate uses the same sample index as the original pooled measurement.
fn p99_age_ms(ages: &mut [u32]) -> Option<f32> {
    let index = ages.len() * 99 / 100;
    (!ages.is_empty()).then(|| *ages.select_nth_unstable(index).1 as f32 / 1000.)
}

fn options(args: &[String]) -> Result<(Option<&str>, ArenaId)> {
    let usage = "usage: soak SEATS LINK SECONDS RECORD-DIRECTORY [--rules standard|classic] [--arena coop-oval|clover|polder|quarry|cinder|glacier|flyover|mesa]";
    let mut named = None;
    let mut arena = None;
    for pair in args.get(5..).ok_or(usage)?.chunks(2) {
        let [flag, value] = pair else {
            return Err(usage.into());
        };
        match flag.as_str() {
            "--rules" if named.is_none() => named = Some(value.as_str()),
            "--arena" if arena.is_none() => {
                let map = value.parse::<ArenaId>()?;
                if !ArenaId::ALL.contains(&map) {
                    return Err(usage.into());
                }
                arena = Some(map);
            }
            _ => return Err(usage.into()),
        }
    }
    Ok((named, arena.unwrap_or(ArenaId::ALL[0])))
}

fn soak_input(t: u32, k: usize, twists: Twists, rider: Option<&Rider>, settling: bool) -> Input {
    let mut i = Input {
        yaw: (t.wrapping_mul(62) + k as u32 * 7000) as i16,
        forward: 110,
        side: if (t / 60 + k as u32).is_multiple_of(2) {
            72
        } else {
            -72
        },
        buttons: JUMP | if t.is_multiple_of(61) { FIRE } else { 0 },
        ..Default::default()
    };
    if twists.breakaway() {
        if rider.is_some_and(|r| r.hp > 0 && r.kit.foot_ticks == 0) {
            i.slot |= ARENA_MOVEMENT;
        }
        i.livery = Appearance {
            breed: k % BREEDS,
            ..Default::default()
        }
        .pack();
        // Alternate straight runs with compensated side looks.
        if (t / 90).is_multiple_of(2) {
            i.yaw = i.yaw.wrapping_sub(16384);
            i.side = 127;
            i.forward = 0;
        }
        if t % 180 > 1 {
            i.buttons &= !JUMP;
        }
    }
    if settling {
        // Release controls without changing the mount or its coasting rules.
        i.forward = 0;
        i.side = 0;
        i.buttons = 0;
        i.yaw = rider.map_or(0, |r| r.yaw);
    }
    i
}

fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    let (named, map) = options(&a)?;
    let legacy = std::env::var("SOAK_TWISTS").ok();
    let (profile, twists) =
        rules_profile(named, legacy.as_deref().filter(|bits| !bits.is_empty()))?;
    let movement = if twists.breakaway() {
        "arena_fps"
    } else {
        "classic"
    };
    let seats = a[1].parse::<u8>()?;
    let seconds = a[3].parse::<u32>()?;
    let duration = seconds
        .checked_mul(HZ)
        .filter(|&ticks| ticks > 0)
        .ok_or("soak needs a positive duration in seconds that fits the tick clock")?;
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
    let rules = Rules {
        map,
        seats,
        twists,
        ..Rules::default()
    };
    let mut host = Host::open(&folder, rules, false, SEED)?;
    if host.runner.game.rules() != rules || host.runner.game.seed() != SEED {
        return Err("soak authority does not match the selected rules and seed".into());
    }
    println!(
        "soak rules_profile={profile} rules_version={VERSION} twists={} seed={SEED} link_seed={LINK_SEED} edition=headless adapter=none seats={seats} link={} seconds={seconds} arena={map:?} movement={movement}",
        twists.0, a[2],
    );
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
    let shaper = Shaper::spawn(local, Profile::both(dir), LINK_SEED)?;
    let token = host.handle.lan_token();
    let mut clients: Vec<_> = (0..seats)
        .map(|_| Client::dial(&folder, shaper.front_addr(), &token))
        .collect();
    let mut starts = VecDeque::new();
    let mut metrics: Vec<_> = (0..seats).map(|_| ClientMetrics::default()).collect();
    let mut rider_ids = BTreeSet::new();
    let mut history = VecDeque::<(u32, Vec<(u64, Rider)>)>::new();
    let mut initial = 0;
    let interval = Duration::from_secs_f64(1. / f64::from(HZ));
    let mut next = Instant::now();
    let join_deadline = next + Duration::from_secs(30);
    let waiter = host.handle.waiter();
    loop {
        host.poll()?;
        for (k, (c, m)) in clients.iter_mut().zip(&mut metrics).enumerate() {
            let client = k + 1;
            c.poll_with_snapshots(|view| {
                let s = view.latest.as_ref().ok_or("accepted snapshot missing")?;
                let Snapshot { id, tick, .. } = *s;
                if s.version != VERSION || s.twists != twists || s.arena.map != map {
                    return Err(format!("received wrong rules at tick {tick}").into());
                }
                match m.rider {
                    None if rider_ids.insert(id) => m.rider = Some(id),
                    Some(previous) if previous == id => {}
                    _ => {
                        return Err(format!("received duplicate or changed rider {id}").into());
                    }
                }
                let states = history
                    .iter()
                    .rev()
                    .find(|(t, _)| *t == tick)
                    .map(|(_, states)| states)
                    .ok_or_else(|| format!("no authority history at tick {tick}"))?;
                if !states.iter().any(|(rider, r)| *rider == id && r == &s.own) {
                    return Err(format!("rider {id}: authority differs at tick {tick}").into());
                }
                let on_foot = s.own.kit.foot_ticks > 0;
                if initial > 0 {
                    // Polling can accept several updates between input ticks.
                    let error = view.correction;
                    let immediate = view.immediate_correction();
                    if !error.is_finite() || !immediate.is_finite() {
                        return Err(format!("rider {id}: non-finite correction").into());
                    }
                    let pending = view.pending_inputs();
                    let host_tick = host.runner.game.tick_no;
                    if on_foot != m.on_foot && s.own.hp > 0 {
                        let event = if on_foot { "unseat" } else { "remount" };
                        // Use the victim's authoritative transition. Snapshot.last_unseat
                        // refers to the rider who caused an unseat.
                        let impact = history
                            .iter()
                            .rev()
                            .skip_while(|(t, _)| *t > tick)
                            .take_while(|(_, seats)| {
                                seats
                                    .iter()
                                    .any(|(who, r)| *who == id && r.hp > 0 && (r.kit.foot_ticks > 0) == on_foot)
                            })
                            .last()
                            .map_or(tick, |(t, _)| *t);
                        println!(
                            "{event} client={client} rider={id} impact_tick={impact} snapshot_tick={tick} host_tick={host_tick} delay_ticks={} ack={} pending={pending} correction_m={error:.2} immediate_m={immediate:.2}",
                            host_tick - impact,
                            s.own.ack
                        );
                    }
                    let draining =
                        host.runner.game.tick_no.saturating_sub(initial) + DRAIN_TICKS >= duration;
                    if !draining && error > 4. && m.worst <= 4. {
                        eprintln!(
                            "client {client} first large correction at tick {tick} rider {id} at {:?}, ack {}, error {error:.2} pending={pending} host_tick={host_tick} hp={} foot_ticks={}",
                            s.own.pos, s.own.ack, s.own.hp, s.own.kit.foot_ticks
                        );
                        let (previous_tick, previous_ack) = m.last_frame;
                        let predicted = view
                            .predicted
                            .as_ref()
                            .map(|r| (r.pos, r.vel, r.grounded));
                        let closest = s
                            .others
                            .iter()
                            .filter(|r| r.hp > 0)
                            .map(|r| (r.position().distance(s.own.pos), r.id))
                            .min_by(|a, b| a.0.total_cmp(&b.0));
                        eprintln!(
                            "correction_context client={client} tick={tick} previous_tick={previous_tick} previous_ack={previous_ack} immediate_m={immediate:.2} authority_velocity={:?} authority_grounded={} predicted_pos_velocity_grounded={predicted:?} nearest_rider_distance_id={closest:?}",
                            s.own.vel, s.own.grounded,
                        );
                    }
                    if draining {
                        m.drain = m.drain.max(error);
                    } else {
                        m.worst = m.worst.max(error);
                        m.immediate = m.immediate.max(immediate);
                    }
                }
                m.on_foot = on_foot;
                m.last_frame = (tick, s.own.ack);
                m.checked += 1;
                Ok(())
            }).map_err(|e| format!("client {client}: {e}"))?;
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
        let remaining = duration.saturating_sub(t - initial);
        for (k, (c, m)) in clients.iter_mut().zip(&mut metrics).enumerate() {
            let i = soak_input(
                t,
                k,
                twists,
                c.view.predicted.as_ref(),
                initial > 0 && remaining <= 120,
            );
            if initial > 0 && remaining <= DRAIN_TICKS {
                if let Some(bytes) = c.view.unacknowledged() {
                    c.handle.send_lossy(bytes.into());
                }
            } else {
                c.step(i);
                if initial > 0 {
                    // A new movement command can bring an easing camera into cover.
                    m.immediate = m.immediate.max(c.view.immediate_correction());
                }
            }
            c.view.elapse(DT);
            if initial > 0
                && let Some(s) = &c.view.latest
            {
                let client = k + 1;
                let Snapshot { id, tick, .. } = *s;
                if let Some((_, sent)) = starts.iter().rev().find(|(t, _)| *t == tick) {
                    m.ages.push(now.duration_since(*sent).as_micros() as u32);
                } else {
                    return Err(format!("client {client} rider {id}: snapshot {tick} stale beyond measurement window").into());
                }
                if s.own.pos.x.abs() > map.half_width()
                    || s.own.pos.z.abs() > map.half_length()
                    || s.own.pos.y < -0.05
                {
                    return Err(
                        format!("rider left arena at tick {}: {:?}", s.tick, s.own.pos).into(),
                    );
                }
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
        if initial > 0 && tick - initial >= duration {
            break;
        }
    }
    let mut ages: Vec<_> = metrics
        .iter()
        .flat_map(|m| m.ages.iter().copied())
        .collect();
    for (k, (c, m)) in clients.iter().zip(&mut metrics).enumerate() {
        let frame = c
            .view
            .latest
            .as_ref()
            .ok_or("client never received state")?;
        let p99 = p99_age_ms(&mut m.ages).ok_or("client has no age samples")?;
        let max_age = m.ages.iter().copied().max().unwrap_or_default() as f32 / 1000.;
        // Snapshot wire bytes count encoded messages. The UDP totals also cover
        // transport overhead and other traffic, including the join.
        let link = c.handle.link_stats().unwrap_or_default();
        println!(
            "client={} rider={} final_tick={} checked_snapshots={} received_snapshots={} sampled_ages={} p99_age_ms={p99:.1} max_age_ms={max_age:.1} max_correction_m={:.2} max_immediate_correction_m={:.2} max_snapshot_bytes={} max_wire_bytes={} received_snapshot_wire_bytes={} udp_rx_bytes={} udp_tx_bytes={} rtt_ms={:.1} death_camera_offset_m={:.2}",
            k + 1,
            frame.id,
            frame.tick,
            m.checked,
            c.view.received,
            m.ages.len(),
            m.worst,
            m.immediate,
            c.view.max_payload,
            c.view.max_wire,
            c.view.received_bytes,
            link.bytes_received,
            link.bytes_sent,
            c.view.rtt_ms,
            c.view.max_death_camera_offset,
        );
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
    let p99 = p99_age_ms(&mut ages).ok_or("soak has no age samples")?;
    let frames: u64 = metrics.iter().map(|m| m.checked).sum();
    let worst = metrics.iter().map(|m| m.worst).fold(0f32, f32::max);
    let immediate = metrics.iter().map(|m| m.immediate).fold(0f32, f32::max);
    let drain = metrics.iter().map(|m| m.drain).fold(0f32, f32::max);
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
        "seats={seats} profile={} seconds={seconds} checked_snapshots={frames} sampled_ages={} p99_age_ms={p99:.1} max_correction_m={worst:.2} max_immediate_correction_m={immediate:.2} max_snapshot_bytes={size} max_wire_bytes={wire} death_camera_offset_m={death_offset:.2} drain_correction_m={drain:.2} link={stats:?}",
        a[2],
        ages.len()
    );
    let replayed = replay(&host.runner.path)?;
    if replayed != host.runner.game.tick_no {
        return Err(format!(
            "replay ended at tick {replayed}, expected {}",
            host.runner.game.tick_no
        )
        .into());
    }
    println!("replay_ticks={replayed}");
    if size > 1024 || frames == 0 || (a[2] == "rtt50" && p99 >= 100.) || worst > 4.0 {
        return Err("soak acceptance threshold exceeded".into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standard_mounts_keep_arena_drive_through_settling() {
        let mut rider = Rider::spawn(1, 0);
        for k in 0..16 {
            for t in [1, 90] {
                let drive = soak_input(t, k, Twists::STANDARD, Some(&rider), false);
                assert_eq!(drive.slot, ARENA_MOVEMENT);
                assert_eq!(Appearance::unpack(drive.livery).breed, k % BREEDS);
                let idle = soak_input(t, k, Twists::STANDARD, Some(&rider), true);
                assert_eq!((idle.slot, idle.livery), (drive.slot, drive.livery));
                assert_eq!((idle.forward, idle.side, idle.buttons), (0, 0, 0));
            }
        }
        assert_eq!(soak_input(1, 0, Twists(0), Some(&rider), false).slot, 0);
        rider.kit.foot_ticks = 1;
        assert_eq!(
            soak_input(1, 0, Twists::STANDARD, Some(&rider), false).slot,
            0
        );
    }

    #[test]
    fn named_rules_and_legacy_numeric_override() -> Result<()> {
        assert_eq!(rules_profile(None, None)?, ("standard", Twists::STANDARD));
        assert_eq!(
            rules_profile(Some("standard"), Some("0"))?,
            ("standard", Twists::STANDARD)
        );
        assert_eq!(
            rules_profile(Some("classic"), Some("48"))?,
            ("classic", Twists(0))
        );
        assert_eq!(rules_profile(None, Some("9"))?, ("custom", Twists(9)));
        assert!(rules_profile(Some("typo"), None).is_err());
        assert!(rules_profile(None, Some("typo")).is_err());
        Ok(())
    }

    #[test]
    fn soak_arena_selection() -> Result<()> {
        let mut args = vec![String::new(); 5];
        assert_eq!(options(&args)?, (None, ArenaId::ALL[0]));
        args.extend(["--arena", "glacier", "--rules", "classic"].map(String::from));
        assert_eq!(options(&args)?, (Some("classic"), ArenaId::Glacier));
        args[6] = "gallery".into();
        assert!(options(&args).is_err());
        // Retired arenas are refused: players' games would not join.
        args[6] = "coop-xl".into();
        assert!(options(&args).is_err());
        Ok(())
    }

    #[test]
    fn age_percentile_preserves_the_gate_and_handles_empty_samples() {
        assert_eq!(p99_age_ms(&mut []), None);
        assert_eq!(p99_age_ms(&mut [25_000]), Some(25.));
        let mut ages: Vec<_> = (1..=200).rev().map(|n| n * 1000).collect();
        assert_eq!(p99_age_ms(&mut ages), Some(199.));
    }
}
