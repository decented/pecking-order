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
/// An immediate correction, the part that snaps, above this many metres is
/// a visible jump.
const JUMP_METRES: f32 = 4.;
/// Ticks before the guest's pending window in which a rival's blow or
/// body still counts as the cause of a correction.
const RIVAL_SLACK_TICKS: u32 = 4;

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
    /// Immediate corrections by cause, tagged from the host's own record.
    causes: Causes,
    /// The immediate correction of the last snapshot, to tell a later rise
    /// from clipping the easing camera apart from it.
    received_immediate: f32,
}

/// Immediate corrections outside the drain, by what the host did.
#[derive(Default, Clone, Copy)]
struct Causes {
    /// The worst on the snapshot that put the jockey back in the saddle.
    remount: f32,
    /// The worst with no rival impact or remount to account for it.
    other: f32,
    /// Those a rival's weapon or body caused: how many jumped, and the worst.
    rival_jumps: u32,
    rival: f32,
}

impl Causes {
    fn merge(self, other: Self) -> Self {
        Self {
            remount: self.remount.max(other.remount),
            other: self.other.max(other.other),
            rival_jumps: self.rival_jumps + other.rival_jumps,
            rival: self.rival.max(other.rival),
        }
    }
}

/// The host's riders after each tick.
type History = VecDeque<(u32, Vec<(u64, Rider)>)>;

/// Two live riders' bodies touch, as the host's contact pass sizes them,
/// with a little room: the pass leaves them just apart.
fn touching(a: &Rider, b: &Rider) -> bool {
    let reach = |r: &Rider| if r.kit.foot_ticks == 0 { 0.86 } else { RADIUS };
    let gap = b.pos - a.pos;
    a.hp > 0
        && b.hp > 0
        && gap.y.abs() < HEIGHT
        && gap.with_y(0.).length() < reach(a) + reach(b) + 0.05
}

/// The host hit or unseated rider `id` with another rider's weapon or joust
/// (the blow it credits to an attacking rider), or another rider's body
/// touched it, at a tick in `from..=to`.
fn rival_impact(history: &History, id: u64, from: u32, to: u32) -> bool {
    history
        .iter()
        .filter(|(t, _)| (from..=to).contains(t))
        .any(|(_, seats)| {
            let Some((_, r)) = seats.iter().find(|(who, _)| *who == id) else {
                return false;
            };
            ((from.max(1)..=to).contains(&r.hurt_tick) && r.attacker_rider.is_some())
                || seats.iter().any(|(who, o)| *who != id && touching(r, o))
        })
}

/// The acceptance gate on immediate corrections: a remount or an unexplained
/// jump fails at JUMP_METRES; rival impacts only against `rival_budget`,
/// jumps a player-hour, when one is set.
fn correction_gate(causes: Causes, player_hours: f64, rival_budget: Option<f64>) -> Vec<String> {
    let mut failures = Vec::new();
    if causes.remount > JUMP_METRES {
        failures.push(format!(
            "remount immediate correction {:.2} m over {JUMP_METRES} m",
            causes.remount
        ));
    }
    if causes.other > JUMP_METRES {
        failures.push(format!(
            "unexplained immediate correction {:.2} m over {JUMP_METRES} m",
            causes.other
        ));
    }
    let rate = f64::from(causes.rival_jumps) / player_hours.max(1e-9);
    if let Some(budget) = rival_budget
        && rate > budget
    {
        failures.push(format!(
            "rival impact jumps {rate:.1} a player-hour over SOAK_RIVAL_BUDGET {budget}"
        ));
    }
    failures
}

/// A rider's own loose bird on the host: place, speed, running back, flee ticks.
type HostBird = Option<(Vec3, Vec3, bool, u8)>;

/// With SOAK_REMOUNT_TRACE set: a remount whose correction the trace waits to
/// print until the host has played every input the guest's forecast replayed.
struct RemountRecord {
    client: usize,
    rider: u64,
    snapshot_tick: u32,
    correction: f32,
    held: usize,
    /// The old prediction, its display offset and the new prediction.
    corrected: (Vec3, Vec3, Vec3),
    trace: RemountTrace,
}

fn print_remount_trace(
    map: ArenaId,
    detail_over: f32,
    record: &RemountRecord,
    history: &History,
    birds: &VecDeque<(u32, Vec<(u64, HostBird)>)>,
) {
    let id = record.rider;
    let host = |tick: u32| -> Option<(Rider, HostBird)> {
        let r = history
            .iter()
            .find(|(t, _)| *t == tick)?
            .1
            .iter()
            .find(|(who, _)| *who == id)?
            .1;
        let b = birds
            .iter()
            .find(|(t, _)| *t == tick)
            .and_then(|(_, all)| all.iter().find(|(who, _)| *who == id))
            .and_then(|(_, b)| *b);
        Some((r, b))
    };
    // The host tick that played input `seq`, and the host's mount.
    let played = |seq: u32| {
        history
            .iter()
            .find(|(_, seats)| seats.iter().any(|(who, r)| *who == id && r.ack >= seq))
            .map(|(t, _)| *t)
    };
    let trace = &record.trace;
    // The host's last step from on foot into the saddle, by the snapshot.
    let host_mount = history
        .iter()
        .zip(history.iter().skip(1))
        .filter(|(_, (t, _))| *t <= record.snapshot_tick)
        .filter_map(|((_, before), (t, after))| {
            let was = before.iter().find(|(who, _)| *who == id)?.1;
            let r = after.iter().find(|(who, _)| *who == id)?.1;
            (was.kit.foot_ticks > 0 && r.kit.foot_ticks == 0 && r.hp > 0 && was.hp > 0)
                .then_some((*t, r))
        })
        .last();
    let guest_mount = trace.steps.iter().find(|s| s.mounted);
    let big = record.correction > detail_over;
    let f = |v: Vec3| format!("({:.2},{:.2},{:.2})", v.x, v.y, v.z);
    let seen = trace.seen.map_or("none".to_string(), |b| {
        let at_host = host(b.tick).and_then(|(_, hb)| hb);
        format!(
            "tick={} ack={} at={} wire_vel={} pace={} paced_from={:?} returning={} flee={} host_at={} host_vel={} host_returning={} host_flee={}",
            b.tick,
            b.ack,
            f(b.at),
            f(b.wire_velocity),
            f(b.pace),
            b.paced_from,
            b.returning,
            b.flee_left,
            at_host.map_or("-".into(), |h| f(h.0)),
            at_host.map_or("-".into(), |h| f(h.1)),
            at_host.is_some_and(|h| h.2),
            at_host.map_or(0, |h| h.3),
        )
    });
    let guest = guest_mount.map_or("never".to_string(), |s| {
        format!(
            "seq={} tick={} jockey={} at={}",
            s.seq,
            s.tick,
            f(s.rider),
            f(s.bird)
        )
    });
    let hosted = host_mount.map_or("never".to_string(), |(t, r)| {
        let before = host(t - 1);
        format!(
            "tick={t} ack={} at={} bird_before={} bird_vel_before={} returning={} foot_ticks_before={}",
            r.ack,
            f(r.pos),
            before.and_then(|b| b.1).map_or("-".into(), |b| f(b.0)),
            before.and_then(|b| b.1).map_or("-".into(), |b| f(b.1)),
            before.and_then(|b| b.1).is_some_and(|b| b.2),
            before.map_or(0, |b| b.0.kit.foot_ticks),
        )
    });
    println!(
        "rtrace client={} rider={id} snapshot_tick={} correction_m={:.2} held={} steps={} seen[{seen}] guest_mount[{guest}] host_mount[{hosted}] seq_off={:?}",
        record.client,
        record.snapshot_tick,
        record.correction,
        record.held,
        trace.steps.len(),
        guest_mount
            .zip(host_mount)
            .map(|(g, (_, h))| i64::from(g.seq) - i64::from(h.ack)),
    );
    let (old, offset, new) = record.corrected;
    // The old prediction against the host once it had played the same inputs.
    let ack_now = history
        .back()
        .and_then(|(_, seats)| seats.iter().find(|(who, _)| *who == id))
        .map(|(_, r)| r.ack);
    println!(
        "rtrace_parts client={} rider={id} snapshot_tick={} old={} offset={} new={} old_moved_m={:.2} offset_m={:.2} host_ack_now={ack_now:?}",
        record.client,
        record.snapshot_tick,
        f(old),
        f(offset),
        f(new),
        old.distance(new),
        offset.length(),
    );
    if !big {
        return;
    }
    for s in &trace.steps {
        let at = played(s.seq);
        let h = at.and_then(host);
        let (hr, hb) = h.map_or((None, None), |(r, b)| (Some(r), b));
        let host_reach = hr.zip(hb).map(|(r, b)| map.can_mount(&r, b.0));
        println!(
            "rtrace_step client={} rider={id} seq={} guest_tick={} host_tick={at:?} g_rider={} h_rider={} g_bird={} h_bird={} g_bird_vel={} h_bird_vel={} g_ret={} h_ret={:?} g_flee={} h_flee={:?} g_foot={} h_foot={:?} g_mounting={} h_mounting={:?} g_grounded={} h_grounded={:?} wants={} landed={} recovering={} g_reach={} h_reach={host_reach:?} g_mounted={} bird_gap_m={:?}",
            record.client,
            s.seq,
            s.tick,
            f(s.rider),
            hr.map_or("-".into(), |r| f(r.pos)),
            f(s.bird),
            hb.map_or("-".into(), |b| f(b.0)),
            f(s.bird_velocity),
            hb.map_or("-".into(), |b| f(b.1)),
            s.returning,
            hb.map(|b| b.2),
            s.flee_left,
            hb.map(|b| b.3),
            s.foot_ticks,
            hr.map(|r| r.kit.foot_ticks),
            s.mounting,
            hr.map(|r| r.kit.mounting),
            s.grounded,
            hr.map(|r| r.grounded),
            s.wants,
            s.landed,
            s.recovering,
            s.reach,
            s.mounted,
            hb.map(|b| (b.0.distance(s.bird) * 100.).round() / 100.),
        );
    }
}

// The age gate uses the same sample index as the original pooled measurement.
fn p99_age_ms(ages: &mut [u32]) -> Option<f32> {
    let index = ages.len() * 99 / 100;
    (!ages.is_empty()).then(|| *ages.select_nth_unstable(index).1 as f32 / 1000.)
}

fn options(args: &[String]) -> Result<(Option<&str>, ArenaId, u64)> {
    let usage = "usage: soak SEATS LINK SECONDS RECORD-DIRECTORY [--rules standard|classic] [--arena coop-oval|clover|polder|quarry|cinder|glacier|flyover|mesa] [--seed N]";
    let mut named = None;
    let mut arena = None;
    let mut seed = None;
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
            "--seed" if seed.is_none() => seed = Some(value.parse::<u64>().map_err(|_| usage)?),
            _ => return Err(usage.into()),
        }
    }
    Ok((
        named,
        arena.unwrap_or(ArenaId::ALL[0]),
        seed.unwrap_or(SEED),
    ))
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
    let (named, map, seed) = options(&a)?;
    // SOAK_RIVAL_BUDGET: rival impact jumps over JUMP_METRES a player-hour.
    let rival_budget = std::env::var("SOAK_RIVAL_BUDGET")
        .ok()
        .filter(|v| !v.is_empty())
        .map(|v| v.parse::<f64>())
        .transpose()
        .map_err(|_| "SOAK_RIVAL_BUDGET must be a number of jumps a player-hour")?;
    // SOAK_NO_HELD_REPLAY=1: leave a lone held tick out of a jockey's replay
    // on foot too, as before the narrow held-tick replay, for A/B runs.
    let no_held_replay = std::env::var("SOAK_NO_HELD_REPLAY").is_ok_and(|v| v == "1");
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
    let mut host = Host::open(&folder, rules, false, seed)?;
    if host.runner.game.rules() != rules || host.runner.game.seed() != seed {
        return Err("soak authority does not match the selected rules and seed".into());
    }
    println!(
        "soak rules_profile={profile} rules_version={VERSION} twists={} seed={seed} link_seed={LINK_SEED} held_replay={} edition=headless adapter=none seats={seats} link={} seconds={seconds} arena={map:?} movement={movement}",
        twists.0,
        if no_held_replay { "off" } else { "narrow" },
        a[2],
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
    let mut history = History::new();
    // SOAK_REMOUNT_TRACE=METRES: a line for every remount, and each step of
    // the forecast for those corrected by more than METRES (default 3).
    let detail_over = std::env::var("SOAK_REMOUNT_TRACE")
        .ok()
        .map(|m| m.parse::<f32>().unwrap_or(3.));
    let tracing = detail_over.is_some();
    for c in &mut clients {
        c.view.skip_every_held_tick(no_held_replay);
    }
    let detail_over = detail_over.unwrap_or(3.);
    let mut birds = VecDeque::<(u32, Vec<(u64, HostBird)>)>::new();
    let mut records = Vec::<RemountRecord>::new();
    if tracing {
        for c in &mut clients {
            c.view.trace_remounts(true);
        }
    }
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
                let remounted = !on_foot && m.on_foot && s.own.hp > 0;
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
                        if tracing && !on_foot {
                            records.push(RemountRecord {
                                client,
                                rider: id,
                                snapshot_tick: tick,
                                correction: error,
                                held: view.held_ticks(),
                                corrected: view.corrected,
                                trace: view.remount_traces().0.clone(),
                            });
                        }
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
                        // The cause from the host's record, not the guest's.
                        let c = &mut m.causes;
                        if remounted {
                            c.remount = c.remount.max(immediate);
                        } else if immediate > 0.
                            && rival_impact(
                                &history,
                                id,
                                tick.saturating_sub(pending as u32 + RIVAL_SLACK_TICKS),
                                tick,
                            )
                        {
                            c.rival = c.rival.max(immediate);
                            c.rival_jumps += u32::from(immediate > JUMP_METRES);
                        } else {
                            c.other = c.other.max(immediate);
                        }
                    }
                    m.received_immediate = immediate;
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
                    let clipped = c.view.immediate_correction();
                    m.immediate = m.immediate.max(clipped);
                    if clipped > m.received_immediate {
                        m.causes.other = m.causes.other.max(clipped);
                    }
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
        if tracing {
            birds.push_back((
                tick,
                (1..=seats as u64)
                    .map(|id| (id, host.runner.game.own_loose_bird(id)))
                    .collect(),
            ));
            while birds.len() > 600 {
                birds.pop_front();
            }
            // Print once the host has played what the forecast replayed.
            records.retain(|record| {
                let last = record.trace.steps.last().map_or(0, |s| s.seq);
                let acked = host
                    .runner
                    .game
                    .rider(record.rider)
                    .is_some_and(|r| r.ack >= last);
                if acked && tick >= record.snapshot_tick + 30 || tick >= record.snapshot_tick + 240
                {
                    print_remount_trace(map, detail_over, record, &history, &birds);
                    false
                } else {
                    true
                }
            });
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
    let causes = metrics
        .iter()
        .map(|m| m.causes)
        .fold(Causes::default(), Causes::merge);
    let player_hours = f64::from(seats) * f64::from(seconds) / 3600.;
    let rival_rate = f64::from(causes.rival_jumps) / player_hours.max(1e-9);
    let mut failures = correction_gate(causes, player_hours, rival_budget);
    if size > 1024 {
        failures.push(format!("snapshot {size} bytes over 1024"));
    }
    if frames == 0 {
        failures.push("no snapshots checked".into());
    }
    if a[2] == "rtt50" && p99 >= 100. {
        failures.push(format!("p99 snapshot age {p99:.1} ms at or over 100 ms"));
    }
    // The gate's figures first, so a cut line keeps them.
    println!(
        "seats={seats} gate={} remount_immediate_m={:.2} other_immediate_m={:.2} rival_jumps={} rival_jumps_per_player_hour={rival_rate:.1} rival_worst_immediate_m={:.2} profile={} seconds={seconds} checked_snapshots={frames} sampled_ages={} p99_age_ms={p99:.1} max_correction_m={worst:.2} max_immediate_correction_m={immediate:.2} max_snapshot_bytes={size} max_wire_bytes={wire} death_camera_offset_m={death_offset:.2} drain_correction_m={drain:.2} link={stats:?}",
        if failures.is_empty() { "pass" } else { "fail" },
        causes.remount,
        causes.other,
        causes.rival_jumps,
        causes.rival,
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
    if !failures.is_empty() {
        return Err(format!(
            "soak acceptance threshold exceeded: {}",
            failures.join("; ")
        )
        .into());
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
        assert_eq!(options(&args)?, (None, ArenaId::ALL[0], SEED));
        args.extend(["--arena", "glacier", "--rules", "classic"].map(String::from));
        assert_eq!(options(&args)?, (Some("classic"), ArenaId::Glacier, SEED));
        let mut seeded = args.clone();
        seeded.extend(["--seed", "7"].map(String::from));
        assert_eq!(options(&seeded)?, (Some("classic"), ArenaId::Glacier, 7));
        seeded[10] = "x".into();
        assert!(options(&seeded).is_err());
        seeded[10] = "7".into();
        seeded.extend(["--seed", "8"].map(String::from));
        assert!(options(&seeded).is_err());
        args[6] = "gallery".into();
        assert!(options(&args).is_err());
        // Retired arenas are refused: players' games would not join.
        args[6] = "coop-xl".into();
        assert!(options(&args).is_err());
        Ok(())
    }

    #[test]
    fn the_gate_fails_remounts_and_unexplained_jumps_but_only_budgets_rival_impacts() {
        let calm = Causes {
            remount: 3.9,
            other: 4.,
            rival_jumps: 20,
            rival: 30.,
        };
        // Sixteen seats for 120 s: about half a player-hour.
        let hours = 16. * 120. / 3600.;
        assert!(correction_gate(calm, hours, None).is_empty());
        assert!(correction_gate(calm, hours, Some(40.)).is_empty());
        let over = correction_gate(calm, hours, Some(30.));
        assert_eq!(over.len(), 1);
        assert!(over[0].contains("SOAK_RIVAL_BUDGET"), "{over:?}");
        let remount = correction_gate(
            Causes {
                remount: 4.2,
                ..calm
            },
            hours,
            None,
        );
        assert!(
            remount.len() == 1 && remount[0].starts_with("remount"),
            "{remount:?}"
        );
        let other = correction_gate(Causes { other: 4.2, ..calm }, hours, None);
        assert!(
            other.len() == 1 && other[0].starts_with("unexplained"),
            "{other:?}"
        );
    }

    #[test]
    fn a_rival_impact_is_a_credited_blow_or_a_touching_body_in_the_window() {
        let mut me = Rider::spawn(1, 0);
        let mut rival = Rider::spawn(2, 0);
        rival.pos = me.pos + Vec3::X * 5.;
        let frame = |tick: u32, me: Rider, rival: Rider| (tick, vec![(1, me), (2, rival)]);
        let mut history = History::new();
        history.push_back(frame(100, me, rival));
        assert!(!rival_impact(&history, 1, 96, 100));
        // A blow the host credits to a rider, inside the window only.
        me.hurt_tick = 99;
        me.attacker_rider = Some(3);
        history.push_back(frame(101, me, rival));
        assert!(rival_impact(&history, 1, 96, 101));
        assert!(!rival_impact(&history, 1, 100, 101));
        // A hazard's blow names no rider.
        me.attacker_rider = None;
        history.clear();
        history.push_back(frame(101, me, rival));
        assert!(!rival_impact(&history, 1, 96, 101));
        // Two mounted bodies just apart after the contact pass.
        rival.pos = me.pos + Vec3::X * 1.73;
        history.push_back(frame(102, me, rival));
        assert!(rival_impact(&history, 1, 102, 102));
        assert!(rival_impact(&history, 2, 102, 102));
        assert!(!rival_impact(&history, 1, 103, 110));
    }

    #[test]
    fn age_percentile_preserves_the_gate_and_handles_empty_samples() {
        assert_eq!(p99_age_ms(&mut []), None);
        assert_eq!(p99_age_ms(&mut [25_000]), Some(25.));
        let mut ages: Vec<_> = (1..=200).rev().map(|n| n * 1000).collect();
        assert_eq!(p99_age_ms(&mut ages), Some(199.));
    }
}
