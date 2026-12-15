//! Design probe: how the match loop plays, measured from bot matches or from
//! recordings.
//!
//! `cargo run --release -p peck-session --example design` runs eight-rider
//! bot matches under the classic rules and under each twist, and fails if a
//! twist's matches stall, keep riders off their birds too long, let shooing
//! cost more than about two seconds, or strand a rider without a loose bird.
//! Furthest run must also end on its distance in 4–8 minutes with at least
//! six lead changes, put a rider who never attacks in the bottom half, and
//! score about the same metres a minute on every arena.
//!
//! `... --example design -- FILE.peck ...` replays recordings instead and
//! reports human seats and bot seats separately. Bot figures say whether the
//! rules work; only the human figures say how people play.
//!
//! `PROBE=routes` prints paired rules 66/current Standard CSV for Club and Pro.
//! Coop also runs six further seeds. `PROBE=routes-wide` checks twelve other
//! seeds on every map. Neither probe changes the existing speed thresholds.
//! `PROBE=ramp` runs the Ride progression on the original three seeds.
//! `PROBE=ramp-wide` repeats the checks on twelve independent seeds.
use peck_session::{authority::*, *};
use std::collections::BTreeMap;
use std::path::Path;

#[derive(Default)]
struct Rider {
    bot: bool,
    on_foot: bool,
    off_at: u32,
    speed_before: f32,
    was_dead: bool,
    unseats: u32,
    remounts: u32,
    deaths: u32,
    off_spans: Vec<(f32, f32)>,
    scared: bool,
    honking: bool,
    scared_spans: Vec<f32>,
    calm_spans: Vec<f32>,
    mounted: u64,
    egg_ammo: u8,
    fast: [u64; 3],
}

/// Launcher pickups come from live pads and fallen riders. An ammo gain
/// includes top-ups. Laser shots with eggs in reserve are opportunities to
/// inspect, since the launcher may have been too cold to use.
#[derive(Default)]
struct EggUse {
    mounted: u32,
    loaded: u32,
    selected: u32,
    gains: u32,
    lasers_with_eggs: u32,
}

#[derive(Default)]
struct Tally {
    eggs: EggUse,
    matches: u32,
    minutes: Vec<f32>,
    on_target: u32,
    riders: BTreeMap<(u32, u64), Rider>,
    kills: [u32; 6],
    /// Ticks where loose birds and riders on foot didn't match.
    saddle_mismatch: u32,
    honks: u32,
    /// Mounted ticks, and those at a gallop and at the redline, per arena.
    bands: BTreeMap<String, [u64; 3]>,
    /// Beaks lowered, jousts that threw someone and all knock-offs (v48).
    joust_attempts: u32,
    jousts: u32,
    knock_offs: u32,
    /// Scoring kills or knock-offs by the scorer's speed: below a trot, a
    /// trot, a gallop and the redline.
    kill_bands: [u32; 4],
    /// Knock-offs by bunting, line crossings, catches among them, and
    /// catches by a line set under 30 m ahead (v49).
    traps: u32,
    lines_set: u32,
    crossings: u32,
    crossings_caught: u32,
    early_catches: u32,
    /// The last kill record counted, per match.
    counted: BTreeMap<u32, u32>,
}

impl Tally {
    /// Add match `n`'s mounted time to `map`'s speed bands.
    fn bank(&mut self, n: u32, map: ArenaId) {
        let entry = self.bands.entry(format!("{map:?}")).or_default();
        for ((index, _), r) in &self.riders {
            if *index == n {
                entry[0] += r.mounted;
                entry[1] += r.fast[1];
                entry[2] += r.fast[2];
            }
        }
    }
    /// Per arena: (name, gallop share, redline share) of mounted time.
    fn band_shares(&self) -> Vec<(String, f32, f32)> {
        self.bands
            .iter()
            .map(|(map, [mounted, gallop, redline])| {
                let share = |n: u64| 100. * n as f32 / (*mounted).max(1) as f32;
                (map.clone(), share(*gallop), share(*redline))
            })
            .collect()
    }
    /// The redline's share of mounted time over every arena, in percent.
    fn redline_share(&self) -> f32 {
        let (mounted, redline) = self
            .bands
            .values()
            .fold((0, 0), |(m, r), [mounted, _, redline]| {
                (m + mounted, r + redline)
            });
        100. * redline as f32 / mounted.max(1) as f32
    }

    /// Add a finished match's jousts.
    fn joust_count(&mut self, g: &Game) {
        for e in g.scores() {
            self.lines_set += u32::from(g.bunting_record(e.id).0);
            self.joust_attempts += u32::from(g.joust_record(e.id).0);
        }
    }

    /// Count knock-offs as they happen: the feed keeps only the latest.
    fn count_knock_offs(&mut self, n: u32, g: &Game) {
        let last = self.counted.entry(n).or_default();
        let from = *last;
        for k in g.kill_records().filter(|k| k.seq > from) {
            *last = k.seq;
            if k.is_frag() {
                let speed = f32::from(k.speed) / 10.;
                let band = [SpeedBand::TROT, SpeedBand::GALLOP, SpeedBand::REDLINE]
                    .iter()
                    .filter(|floor| speed >= **floor)
                    .count();
                self.kill_bands[band] += 1;
                self.knock_offs += 1;
                if k.flags & kill_flags::JOUST != 0 {
                    self.jousts += 1;
                }
                if k.flags & kill_flags::TRAP != 0 {
                    self.traps += 1;
                }
            }
        }
    }
    /// Shares of scoring kills by the scorer's speed band, in percent.
    fn kill_shares(&self) -> [f32; 4] {
        let total = self.kill_bands.iter().sum::<u32>().max(1) as f32;
        self.kill_bands.map(|n| 100. * n as f32 / total)
    }
    fn report_kill_bands(&self) {
        let [slow, trot, gallop, redline] = self.kill_shares();
        let minutes = self.minutes.iter().sum::<f32>().max(0.01);
        println!(
            "  scoring hits by the scorer's speed: walk {slow:.0}%, trot {trot:.0}%, gallop {gallop:.0}%, redline {redline:.0}%; {:.1} a minute",
            self.kill_bands.iter().sum::<u32>() as f32 / minutes
        );
    }
    fn cross(&mut self, crossings: Vec<Crossing>) {
        for c in crossings {
            self.crossings += 1;
            if c.caught {
                self.crossings_caught += 1;
                if c.distance_at_set < FAIR_WARNING {
                    self.early_catches += 1;
                }
            }
        }
    }
    /// Bunting's share of knock-offs and the share of crossings dodged, in
    /// percent.
    fn trap_rates(&self) -> (f32, f32) {
        (
            100. * self.traps as f32 / self.knock_offs.max(1) as f32,
            100. * (self.crossings - self.crossings_caught) as f32 / self.crossings.max(1) as f32,
        )
    }
    /// Beaks lowered per minute per eight riders, and the jousts' share of
    /// knock-offs in percent.
    fn joust_rates(&self) -> (f32, f32) {
        let minutes: f32 = self.minutes.iter().sum();
        (
            self.joust_attempts as f32 / minutes.max(0.01),
            100. * self.jousts as f32 / self.knock_offs.max(1) as f32,
        )
    }

    fn observe(&mut self, n: u32, g: &Game, bots: &[u64]) {
        self.count_knock_offs(n, g);
        let t = g.tick_no;
        let mut on_foot = 0;
        for e in g.scores() {
            let Some(r) = g.rider(e.id) else { continue };
            let s = self.riders.entry((n, e.id)).or_default();
            s.bot = bots.contains(&e.id);
            let foot = r.kit.foot_ticks > 0 && r.dead == 0;
            let dead = r.dead > 0;
            if r.kit.foot_ticks > 0 && r.hp > 0 {
                on_foot += 1;
            }
            if foot && !s.on_foot {
                s.unseats += 1;
                s.off_at = t;
                s.scared = false;
            }
            if foot && g.bird_scares(e.id) > 0 {
                s.scared = true;
            }
            if !foot && s.on_foot {
                let span = (t - s.off_at) as f32 / HZ as f32;
                s.off_spans.push((s.speed_before, span));
                if s.scared {
                    s.scared_spans.push(span);
                } else {
                    s.calm_spans.push(span);
                }
                if !dead {
                    s.remounts += 1;
                }
            }
            if dead && !s.was_dead {
                s.deaths += 1;
            }
            if g.rules().twists.speed_kills() {
                // Firing precedes collection, so use the previous tick's
                // reserve for a laser shot on the way through a live pad.
                self.eggs.lasers_with_eggs += u32::from(s.egg_ammo > 0 && r.kit.last_laser == t);
                let ammo = r
                    .kit
                    .slots
                    .iter()
                    .find(|slot| slot.weapon == Weapon::Egg && !dead)
                    .map_or(0, |slot| slot.ammo);
                self.eggs.gains += u32::from(ammo > s.egg_ammo);
                s.egg_ammo = ammo;
                if !foot && !dead {
                    self.eggs.mounted += 1;
                    if ammo > 0 {
                        self.eggs.loaded += 1;
                        self.eggs.selected += u32::from(r.kit.handheld() == Weapon::Egg);
                    }
                }
            }
            if !foot && !dead {
                s.mounted += 1;
                let v = r.speed();
                s.speed_before = v;
                for (band, floor) in
                    s.fast
                        .iter_mut()
                        .zip([SpeedBand::TROT, SpeedBand::GALLOP, SpeedBand::REDLINE])
                {
                    if v >= floor {
                        *band += 1;
                    }
                }
            }
            s.on_foot = foot;
            s.was_dead = dead;
            let honking = g.honking(e.id);
            if honking && !s.honking {
                self.honks += 1;
            }
            s.honking = honking;
        }
        if g.rules().twists.any_saddle() && g.loose_birds() != on_foot {
            self.saddle_mismatch += 1;
        }
        self.kills = g.kills;
    }

    fn report(&self, label: &str, bots: Option<bool>) -> Summary {
        let seats: Vec<&Rider> = self
            .riders
            .values()
            .filter(|r| bots.is_none_or(|b| r.bot == b))
            .collect();
        let unseats: u32 = seats.iter().map(|r| r.unseats).sum();
        let remounts: u32 = seats.iter().map(|r| r.remounts).sum();
        let deaths: u32 = seats.iter().map(|r| r.deaths).sum();
        let mounted: u64 = seats.iter().map(|r| r.mounted).sum();
        let mut spans: Vec<f32> = seats
            .iter()
            .flat_map(|r| r.off_spans.iter().map(|s| s.1))
            .collect();
        spans.sort_by(f32::total_cmp);
        let pick = |p: usize| spans.get(spans.len() * p / 100).copied().unwrap_or(0.);
        let by_band = |lo: f32, hi: f32| {
            let mut v: Vec<f32> = seats
                .iter()
                .flat_map(|r| r.off_spans.iter())
                .filter(|(speed, _)| (lo..hi).contains(speed))
                .map(|s| s.1)
                .collect();
            v.sort_by(f32::total_cmp);
            (v.len(), v.get(v.len() / 2).copied().unwrap_or(0.))
        };
        let share = |n: u64| 100. * n as f32 / mounted.max(1) as f32;
        let fast = |i: usize| share(seats.iter().map(|r| r.fast[i]).sum());
        let mut minutes = self.minutes.clone();
        minutes.sort_by(f32::total_cmp);
        println!("{label}: {} matches, {} seats", self.matches, seats.len());
        if bots != Some(true) && !minutes.is_empty() {
            println!(
                "  match length min/median/max {:.1}/{:.1}/{:.1} min, {} of {} ended on the target",
                minutes[0],
                minutes[minutes.len() / 2],
                minutes[minutes.len() - 1],
                self.on_target,
                self.matches
            );
        }
        println!(
            "  thrown {unseats}, back in the saddle {remounts} ({:.0}%), deaths {deaths}",
            100. * remounts as f32 / unseats.max(1) as f32
        );
        println!(
            "  time off the bird p10/p50/p90/max {:.2}/{:.2}/{:.2}/{:.2} s",
            pick(10),
            pick(50),
            pick(90),
            spans.last().copied().unwrap_or(0.)
        );
        for (name, lo, hi) in [
            ("trot", 0., 12.),
            ("canter", 12., 20.),
            ("gallop", 20., 30.),
            ("redline", 30., 99.),
        ] {
            let (count, median) = by_band(lo, hi);
            println!("    thrown at {name}: {count}, median time off {median:.2} s");
        }
        println!(
            "  mounted time at 10+ m/s {:.0}%, 20+ {:.0}%, 30+ {:.0}%",
            fast(0),
            fast(1),
            fast(2)
        );
        for (map, gallop, redline) in self.band_shares() {
            println!("    {map}: gallop or faster {gallop:.1}%, redline {redline:.2}%");
        }
        println!(
            "  scoring hits by weapon [laser, egg, seed, zap, peck, sling] {:?}",
            self.kills
        );
        let median = |mut v: Vec<f32>| {
            v.sort_by(f32::total_cmp);
            (v.len(), v.get(v.len() / 2).copied().unwrap_or(0.))
        };
        let (scared, scared_median) = median(
            seats
                .iter()
                .flat_map(|r| r.scared_spans.iter().copied())
                .collect(),
        );
        let (calm, calm_median) = median(
            seats
                .iter()
                .flat_map(|r| r.calm_spans.iter().copied())
                .collect(),
        );
        if self.honks > 0 || scared > 0 {
            println!(
                "  honks and whistles {}; bird scared while off {scared} times, median off {scared_median:.2} s against {calm_median:.2} s ({calm}) unscared",
                self.honks
            );
        }
        Summary {
            shoo_cost: scared_median - calm_median,
            scared,
            median_off: pick(50),
            max_off: spans.last().copied().unwrap_or(0.),
            deaths,
        }
    }
}

struct Summary {
    shoo_cost: f32,
    scared: usize,
    median_off: f32,
    max_off: f32,
    deaths: u32,
}

const SPEED_SEEDS: [u64; 3] = [19, 142, 318];

fn bots_run(twists: Twists, difficulty: u8, label: &str) -> Result<(Tally, Summary)> {
    let mut tally = Tally::default();
    let mut kills = [0u32; 6];
    let mut shots = [0u32; 6];
    for map in ArenaId::ALL {
        let (before, fired, jousts) = (kills, shots, tally.jousts);
        let mut pads = 0;
        for seed in SPEED_SEEDS {
            let rules = Rules {
                map,
                bots: 8,
                seats: 8,
                difficulty,
                twists,
                ..Rules::default()
            };
            let mut g = Game::new(rules, seed);
            let bots: Vec<u64> = g.scores().map(|s| s.id).collect();
            let index = tally.matches;
            while g.outcome().is_none() && g.tick_no <= MATCH_TICKS {
                g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
                tally.observe(index, &g, &bots);
                tally.cross(g.take_crossings());
            }
            tally.bank(index, map);
            tally.joust_count(&g);
            tally.matches += 1;
            tally.minutes.push(g.tick_no as f32 / (60. * HZ as f32));
            if g.tick_no < MATCH_TICKS {
                tally.on_target += 1;
            }
            for (k, v) in kills.iter_mut().zip(g.kills) {
                *k += v;
            }
            for (k, v) in shots.iter_mut().zip(g.shots) {
                *k += v;
            }
            pads += g.pickups[Item::Egg as usize];
        }
        if twists.speed_kills() {
            let eggs = std::mem::take(&mut tally.eggs);
            let mounted = eggs.mounted.max(1) as f32;
            let total = kills.iter().sum::<u32>() - before.iter().sum::<u32>();
            let laser = kills[0] - before[0];
            let hits = kills[1] - before[1];
            let throws = shots[1] - fired[1];
            println!(
                "{label} {map:?}: laser {laser}/{total} ({:.1}%), jousts {} ({:.1}%), \
                 egg pads {pads}, ammo gains {}, mounted time carrying {:.1}%, selected {:.1}%, \
                 lasers with eggs {}, egg scores/throws {hits}/{throws} ({:.1}%)",
                100. * laser as f32 / total.max(1) as f32,
                tally.jousts - jousts,
                100. * (tally.jousts - jousts) as f32 / total.max(1) as f32,
                eggs.gains,
                100. * eggs.loaded as f32 / mounted,
                100. * eggs.selected as f32 / mounted,
                eggs.lasers_with_eggs,
                100. * hits as f32 / throws.max(1) as f32,
            );
        }
    }
    tally.kills = kills;
    let summary = tally.report(label, None);
    println!("  shots by weapon [laser, egg, seed, zap, peck, sling] {shots:?}");
    if tally.crossings > 0 || tally.traps > 0 {
        let (share, dodged) = tally.trap_rates();
        println!(
            "  bunting: {} lines set, {} trap knock-offs ({share:.0}%), {} crossings, {dodged:.0}% dodged, {} caught by a line set under 30 m ahead",
            tally.lines_set, tally.traps, tally.crossings, tally.early_catches
        );
    }
    tally.report_kill_bands();
    if tally.joust_attempts > 0 {
        let (rate, share) = tally.joust_rates();
        println!(
            "  jousts: {rate:.1} beaks lowered a minute, {} jousts of {} knock-offs ({share:.0}%)",
            tally.jousts, tally.knock_offs
        );
    }
    Ok((tally, summary))
}

/// One Furthest run match, as the probe sees it.
struct Race {
    map: ArenaId,
    minutes: f32,
    lead_changes: u32,
    /// 1 for the winner, 8 for last, of the bot that never attacks.
    pacifist_rank: usize,
    /// Mean score per rider per minute.
    metres_a_minute: f32,
    furlong_at: Option<f32>,
    winner_score: i16,
    longest_run: f32,
    longest_flight: f32,
    /// Share of all metres scored that came from knock-off bonuses.
    bonus_share: f32,
}

/// Furthest run: six seeds on each arena, with one bot holding
/// its fire throughout.
fn furthest_run(
    twists: Twists,
    riders: u8,
    pacifist_on: bool,
    label: &str,
) -> Result<(Tally, Summary, Vec<Race>)> {
    let mut tally = Tally::default();
    let mut races = Vec::new();
    let mut kills = [0u32; 6];
    for map in ArenaId::ALL {
        for seed in [19u64, 142, 318, 7, 2024, 555] {
            let rules = Rules {
                map,
                bots: riders,
                seats: riders,
                difficulty: 1,
                twists,
                ..Rules::default()
            };
            let mut g = Game::new(rules, seed);
            let bots: Vec<u64> = g.scores().map(|s| s.id).collect();
            let pacifist = bots[(seed % u64::from(riders)) as usize];
            if pacifist_on {
                g.hold_fire(pacifist);
            }
            let index = tally.matches;
            let (mut crown, mut lead_changes, mut furlong_at) = (None, 0, None);
            while g.outcome().is_none() && g.tick_no <= MATCH_TICKS {
                g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
                tally.observe(index, &g, &bots);
                let now = g.crown();
                if now.is_some() && crown.is_some() && now != crown {
                    lead_changes += 1;
                }
                if now.is_some() {
                    crown = now;
                }
                if furlong_at.is_none() && g.final_furlong() {
                    furlong_at = Some(g.tick_no as f32 / (60. * HZ as f32));
                }
            }
            let minutes = g.tick_no as f32 / (60. * HZ as f32);
            tally.bank(index, map);
            tally.matches += 1;
            tally.minutes.push(minutes);
            if g.tick_no < MATCH_TICKS {
                tally.on_target += 1;
            }
            for (k, v) in kills.iter_mut().zip(g.kills) {
                *k += v;
            }
            let mut order: Vec<(i16, u64)> = g.scores().map(|e| (e.frags, e.id)).collect();
            order.sort_by_key(|&(score, id)| (std::cmp::Reverse(score), id));
            let total: i32 = order.iter().map(|&(score, _)| i32::from(score)).sum();
            races.push(Race {
                map,
                minutes,
                lead_changes,
                pacifist_rank: 1 + order.iter().position(|&(_, id)| id == pacifist).unwrap(),
                metres_a_minute: total as f32 / order.len() as f32 / minutes,
                furlong_at,
                winner_score: order[0].0,
                longest_run: bots.iter().map(|&id| g.longest_run(id)).fold(0., f32::max),
                longest_flight: bots
                    .iter()
                    .map(|&id| g.longest_flight(id))
                    .fold(0., f32::max),
                bonus_share: bots.iter().map(|&id| g.bonus_metres(id)).sum::<f32>()
                    / total.max(1) as f32,
            });
        }
    }
    tally.kills = kills;
    let summary = tally.report(label, None);
    for race in &races {
        println!(
            "    {:?}: {:.1} min, winner {} m, {} lead changes, pacifist {}th, {:.0}% from bonuses, {:.0} m/min a rider, furlong from {}, longest run {:.0} m, flight {:.0} m",
            race.map,
            race.minutes,
            race.winner_score,
            race.lead_changes,
            race.pacifist_rank,
            100. * race.bonus_share,
            race.metres_a_minute,
            race.furlong_at
                .map_or("-".into(), |m| format!("{m:.1} min")),
            race.longest_run,
            race.longest_flight,
        );
    }
    Ok((tally, summary, races))
}

/// `pacifist` names the field size when one bot never attacked.
///
/// From v48 the joust pays whole runs and makes bot races swingier, so the
/// length and lead-change checks allow one stray match in eighteen.
fn check_races(label: &str, pacifist: Option<u8>, races: &[Race], failures: &mut Vec<String>) {
    let mut fail = |what: String| failures.push(format!("{label}: {what}"));
    let strays = races.len() / 18;
    let short = races
        .iter()
        .filter(|r| !(4.0..=8.0).contains(&r.minutes))
        .count();
    if short > strays {
        fail(format!(
            "{short} of {} matches outside 4–8 minutes",
            races.len()
        ));
    }
    let by_map: Vec<f32> = ArenaId::ALL
        .iter()
        .map(|&map| {
            let v: Vec<f32> = races
                .iter()
                .filter(|r| r.map == map)
                .map(|r| r.metres_a_minute)
                .collect();
            v.iter().sum::<f32>() / v.len().max(1) as f32
        })
        .collect();
    println!("    metres a minute a rider by arena {by_map:.0?}");
    let (lo, hi) = by_map
        .iter()
        .fold((f32::MAX, 0f32), |(lo, hi), &m| (lo.min(m), hi.max(m)));
    if hi > lo * 1.25 {
        fail(format!(
            "metres a minute differ by {:.0}% across the arenas",
            100. * (hi / lo - 1.)
        ));
    }
    let Some(riders) = pacifist else {
        return;
    };
    let few = races.iter().filter(|r| r.lead_changes < 6).count();
    if few > strays {
        fail(format!("{few} matches with fewer than six lead changes"));
    }
    let top = races
        .iter()
        .filter(|r| r.pacifist_rank <= usize::from(riders) / 2)
        .count();
    if top > 0 {
        fail(format!(
            "the rider who never attacks finished in the top half {top} times"
        ));
    }
}

fn recordings(paths: &[String]) -> Result<()> {
    let mut tally = Tally::default();
    let mut kills = [0u32; 6];
    for path in paths {
        let index = tally.matches;
        let mut bots = Vec::new();
        let mut first = true;
        let ticks = replay_with(Path::new(path), |g: &Game| {
            if first {
                bots = g.scores().map(|s| s.id).filter(|&id| id > 1000).collect();
                first = false;
            }
            tally.observe(index, g, &bots);
        })?;
        for (k, v) in kills.iter_mut().zip(tally.kills) {
            *k += v;
        }
        tally.matches += 1;
        tally.minutes.push(ticks as f32 / (60. * HZ as f32));
        if ticks < MATCH_TICKS {
            tally.on_target += 1;
        }
    }
    tally.kills = kills;
    tally.report("People", Some(false));
    tally.report("Bots in the same matches", Some(true));
    Ok(())
}

/// The newcomer's Ride ramp (round 12): each step's field, with a stand-in
/// for the newcomer that rides like a Rookie and never attacks. Returns
/// the stand-in's deaths a minute, matches on target, total matches and
/// the median match length in minutes: over the arenas before v68, and
/// over the arenas built for speed since.
fn ramp_step(
    bots: u8,
    difficulty: u8,
    label: &str,
    seeds: &[u64],
) -> Result<(f32, u32, u32, [f32; 2])> {
    let (mut deaths, mut on_target) = (0u32, 0u32);
    let (mut thrown, mut frags, mut quick, mut immediate) = (0u32, 0u32, 0u32, 0u32);
    let mut minutes = Vec::new();
    let mut by_arena = Vec::new();
    let mut sets = [Vec::new(), Vec::new()];
    for map in ArenaId::ALL {
        let from = minutes.len();
        // This arena's frags: how many, the stand-in's, and the scorers' speed.
        let (mut here_frags, mut here_standin, mut here_speed) = (0u32, 0u32, 0f32);
        for &seed in seeds {
            let rules = Rules {
                map,
                bots: bots + 1,
                seats: bots + 1,
                difficulty,
                twists: Twists::STANDARD,
                ..Rules::default()
            };
            let mut g = Game::new(rules, seed);
            // The real field keeps ids 1001.. as in a Ride; the stand-in
            // takes the seat after them.
            let standin = 1001 + u64::from(bots);
            g.hold_fire(standin);
            g.ride_at(standin, 0);
            let mut was_dead = false;
            let mut last_event = 0;
            let mut throws = BTreeMap::new();
            while g.outcome().is_none() && g.tick_no <= MATCH_TICKS {
                g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
                // Count the whole field's follow-ups, including a joust that
                // knocks off and scores in the same tick. A rider can remount
                // between observations, so read the event stream in order.
                let after = last_event;
                for event in g.kill_records().filter(|k| k.seq > after) {
                    last_event = event.seq;
                    if event.flags & kill_flags::UNSEAT != 0 {
                        throws.insert(event.victim, event.tick);
                        thrown += u32::from(event.victim == standin);
                    } else if event.is_frag() {
                        frags += 1;
                        here_frags += 1;
                        here_standin += u32::from(event.victim == standin);
                        here_speed += f32::from(event.speed) / 10.;
                        if let Some(when) = throws.remove(&event.victim) {
                            let since = event.tick.saturating_sub(when);
                            quick += u32::from(since < HZ);
                            immediate += u32::from(since == 0);
                        }
                    }
                }
                if let Some(r) = g.rider(standin) {
                    let dead = r.hp <= 0;
                    deaths += u32::from(dead && !was_dead);
                    was_dead = dead;
                }
            }
            minutes.push(g.tick_no as f32 / (60. * HZ as f32));
            on_target += u32::from(g.tick_no < MATCH_TICKS);
        }
        let mut here = minutes[from..].to_vec();
        here.sort_by(f32::total_cmp);
        sets[usize::from(map.spec().is_some())].extend_from_slice(&here);
        let played: f32 = here.iter().sum();
        by_arena.push(format!(
            "{} {:.1} ({:.2} frags a minute at {:.0} m/s, {:.0}% of them the stand-in)",
            map.slug(),
            here[here.len() / 2],
            here_frags as f32 / played,
            here_speed / here_frags.max(1) as f32,
            100. * here_standin as f32 / here_frags.max(1) as f32
        ));
    }
    minutes.sort_by(f32::total_cmp);
    let total: f32 = minutes.iter().sum();
    let median = minutes[minutes.len() / 2];
    let rate = deaths as f32 / total;
    let target = Game::new(
        Rules {
            bots: bots + 1,
            seats: bots + 1,
            difficulty,
            twists: Twists::STANDARD,
            ..Rules::default()
        },
        1,
    )
    .frag_target();
    println!(
        "{label}: first to {target}, {on_target} of {} on target, median {median:.1} min, stand-in dies {rate:.2} a minute, unseated {:.2} a minute, {quick}/{frags} field frags within 1 s ({immediate} same tick)",
        minutes.len(),
        thrown as f32 / total
    );
    println!("  median minutes by arena: {}", by_arena.join(", "));
    let medians = sets.map(|mut set| {
        set.sort_by(f32::total_cmp);
        set.get(set.len() / 2).copied().unwrap_or(median)
    });
    println!(
        "  median over the arenas before v68 {:.1} min, over the speed arenas {:.1} min",
        medians[0], medians[1]
    );
    Ok((rate, on_target, minutes.len() as u32, medians))
}

/// Parse the optional field override in full. Silently skipping a misspelt
/// step would run a different difficulty check, or even zero matches.
fn parse_ramp(list: &str) -> Result<Vec<(u8, u8)>> {
    list.split(',')
        .map(|step| {
            let (count, level) = step.split_once(':').ok_or("expected bots:difficulty")?;
            let bots = count.trim().parse::<u8>()?;
            let difficulty = level.trim().parse::<u8>()?;
            if !(1..=15).contains(&bots) || !matches!(difficulty, 0..=2 | MIXED_FIELD | MIXED_HEAVY)
            {
                return Err(format!("invalid Ride field {step}").into());
            }
            Ok((bots, difficulty))
        })
        .collect()
}

#[test]
fn a_bad_ramp_step_cannot_silently_pass_the_probe() {
    assert_eq!(parse_ramp("3:0, 4:3").unwrap(), [(3, 0), (4, MIXED_FIELD)]);
    for bad in [
        "",
        "oops",
        "3:0,",
        "3:0,4:bad,7:1",
        "0:1",
        "16:1",
        "255:2",
        "4:4",
    ] {
        assert!(parse_ramp(bad).is_err(), "{bad}");
    }
}

/// `PROBE=ramp`: the newcomer's Ride ramp, [`RIDE_RAMP`] as the game plays
/// it. Each step allows one timeout and a median of 4–8 minutes over the
/// arenas before v68, and the stand-in's deaths rise by at most half a
/// death a minute per step. The arenas built for speed since are judged
/// apart, as their redline is: under speed kills a hit lands harder the
/// faster its rider goes, scorers there ride 4–5 m/s faster, and frags
/// come about a fifth sooner. Their median may be 3.5–8 minutes.
fn ramp(seeds: &[u64]) -> Result<()> {
    let mut failures = Vec::new();
    let mut last: Option<(f32, String)> = None;
    // RAMP="3:0,5:3,..." tries another ramp without rebuilding the game.
    let ramp: Vec<(u8, u8)> = match std::env::var("RAMP") {
        Ok(list) => parse_ramp(&list)?,
        Err(std::env::VarError::NotPresent) => RIDE_RAMP.to_vec(),
        Err(error) => return Err(error.into()),
    };
    println!(
        "Ride ramp, rules {VERSION}, {} arenas, seeds {seeds:?}",
        ArenaId::ALL.len()
    );
    for (step, (bots, difficulty)) in ramp.into_iter().enumerate() {
        let field = match difficulty {
            MIXED_FIELD => "mixed (Rookie, Club in turn)",
            MIXED_HEAVY => "mixed (Club, Club, Rookie in turn)",
            0 => "Rookies",
            1 => "Club",
            _ => "Pro",
        };
        let label = format!("Ramp step {}: {bots} {field} + newcomer", step + 1);
        let label = label.as_str();
        let (rate, on_target, matches, [median, speed]) =
            ramp_step(bots, difficulty, label, seeds)?;
        // Up to one match in 32 may run the clock: with three Rookies the two
        // biggest arenas (the Coop and the Flyover) sometimes do (rules 69).
        if on_target + matches.div_ceil(32) < matches {
            failures.push(format!("{label}: {on_target} of {matches} on target"));
        }
        if !(4. ..=8.).contains(&median) {
            failures.push(format!("{label}: median {median:.1} min"));
        }
        if !(3.5..=8.).contains(&speed) {
            failures.push(format!(
                "{label}: median {speed:.1} min on the speed arenas"
            ));
        }
        if let Some((before, from)) = last
            && rate - before > 0.5
        {
            failures.push(format!(
                "{label}: deaths rise {:.2} a minute from {from}",
                rate - before
            ));
        }
        last = Some((rate, label.to_owned()));
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; ").into())
    }
}

/// Full broadcast frames include even distant crates. Track horizontal sites
/// through descent. Expiry runs before collection, so a crate with one tick
/// left that disappears on the next tick was never collected.
#[derive(Default)]
struct Routes {
    previous: Vec<ObjectView>,
    sites: BTreeMap<(i16, i16), (u32, u32)>,
}

impl Routes {
    fn observe(&mut self, mut objects: Vec<ObjectView>) {
        objects.retain(|o| o.crate_weapon().is_some());
        let site = |o: &ObjectView| (o.xyz[0], o.xyz[2]);
        for o in &objects {
            if !self.previous.iter().any(|p| p.id == o.id) {
                self.sites.entry(site(o)).or_default().0 += 1;
            }
        }
        for p in &self.previous {
            if p.life_left > 1 && !objects.iter().any(|o| o.id == p.id) {
                self.sites.get_mut(&site(p)).unwrap().1 += 1;
            }
        }
        self.previous = objects;
    }
}

// Keep a separate panel for measuring generalisation after a tuning run.
const WIDE_ROUTE_SEEDS: [u64; 12] = [
    1741, 2027, 2593, 3217, 4001, 4789, 5521, 6229, 7411, 8537, 9461, 10009,
];

/// One CSV row per match. Pool counts before calculating arena percentages.
/// Site entries are x:z=taken/spawned in metres, including unfinished waves.
fn routes(wide: bool) -> Result<()> {
    println!(
        "rules,skill,arena,panel,seed,ticks,laser,scoring_hits,jousts,knock_offs,egg_pickups,seed_pickups,zap_pickups,weapon_spawns,best_score,sites"
    );
    let mut schemas = vec![REACTION_VERSION, VERSION];
    schemas.dedup();
    for map in ArenaId::ALL {
        let mut panel = Vec::new();
        if wide {
            panel.extend(WIDE_ROUTE_SEEDS);
        } else {
            panel.extend(SPEED_SEEDS);
            if map == ArenaId::Coop {
                panel.extend([53, 211, 610, 3, 85, 105]);
            }
        }
        for (difficulty, name) in [(1, "Club"), (2, "Pro")] {
            let rules = Rules {
                map,
                difficulty,
                bots: 8,
                seats: 8,
                twists: Twists::STANDARD,
                ..Rules::default()
            };
            for &seed in &panel {
                for &schema in &schemas {
                    route_match(rules, name, seed, schema)?;
                }
            }
        }
    }
    Ok(())
}

fn route_match(rules: Rules, name: &str, seed: u64, schema: u8) -> Result<()> {
    let map = rules.map;
    let mut g = Game::from_recorded_rules(rules, seed, schema)?;
    let subject = g.scores().next().unwrap().id;
    let mut tally = Tally::default();
    let mut routes = Routes::default();
    while g.outcome().is_none() && g.tick_no <= MATCH_TICKS {
        g.tick_replay(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
        tally.count_knock_offs(0, &g);
        routes.observe(g.broadcast_frame(subject).unwrap().arena.objects);
    }
    let [egg, seeds, zap, _] = g.pickups;
    let spawned: u32 = routes.sites.values().map(|s| s.0).sum();
    let taken: u32 = routes.sites.values().map(|s| s.1).sum();
    if taken != egg + seeds + zap {
        return Err(format!("crate count mismatch: {schema} {name} {map:?} {seed}").into());
    }
    let best_score = g.scores().map(|rider| rider.frags).max().unwrap();
    let panel = if SPEED_SEEDS.contains(&seed) {
        "original"
    } else if WIDE_ROUTE_SEEDS.contains(&seed) {
        "wide"
    } else {
        "further"
    };
    print!(
        "{schema},{name},{map:?},{panel},{seed},{},{},{},{},{},{egg},{seeds},{zap},{spawned},{best_score},",
        g.tick_no,
        g.kills[0],
        g.kills.iter().sum::<u32>(),
        tally.jousts,
        tally.knock_offs
    );
    for ((x, z), (drops, pickups)) in routes.sites {
        let p = unpack([x, 0, z]);
        print!(" {:.2}:{:.2}={pickups}/{drops}", p.x, p.z);
    }
    println!();
    Ok(())
}

#[test]
fn routes_distinguish_pickups_expiry_and_the_last_wave() {
    let item = |id, yaw, life_left, y| ObjectView {
        id,
        kind: ObjectKind::Crate,
        xyz: [10, y, 20],
        yaw,
        velocity: [0; 3],
        life_left,
        livery: 0,
    };
    let mut routes = Routes::default();
    // Cargo 5 is Egg, 1 is a gadget. Two weapons leave together.
    routes.observe(vec![item(1, 5, 2, 0), item(2, 5, 1, 0), item(3, 1, 2, 0)]);
    routes.observe(vec![item(4, 5, 255, 30)]);
    routes.observe(vec![item(4, 5, 255, 0)]);
    assert_eq!(routes.sites[&(10, 20)], (3, 1));
}

fn main() -> Result<()> {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    if !paths.is_empty() {
        return recordings(&paths);
    }
    // `PROBE=ramp` runs the newcomer's Ride ramp gate.
    match std::env::var("PROBE").as_deref() {
        Ok("routes") => return routes(false),
        Ok("routes-wide") => return routes(true),
        Ok("ramp") => return ramp(&[19, 142, 318]),
        Ok("ramp-wide") => {
            return ramp(&[53, 211, 610, 3, 85, 105, 377, 503, 750, 808, 990, 1381]);
        }
        _ => {}
    }
    let nobody_dies = Twists::default().with(Twists::NOBODY_DIES, true);
    // `PROBE=furthest` runs only the Furthest run matches.
    let only_furthest = std::env::var("PROBE").as_deref() == Ok("furthest");
    // `PROBE=nd` runs only the Nobody dies matches with Club bots.
    let only_nd = std::env::var("PROBE").as_deref() == Ok("nd");
    // `PROBE=bunting` runs only the Bunting matches.
    let only_bunting = std::env::var("PROBE").as_deref() == Ok("bunting");
    // `PROBE=speed` runs only the standard rules, speed kills (v57).
    let only_speed = std::env::var("PROBE").as_deref() == Ok("speed");
    if !only_furthest && !only_nd && !only_speed {
        let bunting = nobody_dies.with(Twists::BUNTING, true);
        let mut failures = Vec::new();
        for (difficulty, name, share, dodge) in [
            (1, "Club", Some((5., 20.)), (0., 100.)),
            (0, "Rookie", None, (0., 40.)),
            (2, "Pro", None, (70., 100.)),
        ] {
            let label = format!("Bunting, 8 {name} bots");
            let (tally, _) = bots_run(bunting, difficulty, &label)?;
            check_bunting(&label, &tally, share, dodge, &mut failures);
        }
        if only_bunting {
            return if failures.is_empty() {
                Ok(())
            } else {
                Err(failures.join("; ").into())
            };
        }
        if !failures.is_empty() {
            return Err(failures.join("; ").into());
        }
    }
    if !only_furthest && !only_nd && !only_speed {
        bots_run(Twists::default(), 1, "Classic, 8 Club bots")?;
    }
    if !only_furthest && !only_nd {
        let mut failures = Vec::new();
        if !only_speed {
            bots_run(
                nobody_dies.with(Twists::BREAKAWAY, true),
                1,
                "Breakaway with Nobody dies, 8 Club bots",
            )?;
        }
        for (difficulty, name) in [(1, "Club"), (0, "Rookie"), (2, "Pro")] {
            let label = format!("Speed kills, 8 {name} bots");
            let (tally, _) = bots_run(Twists::STANDARD, difficulty, &label)?;
            check_speed_kills(&label, difficulty, &tally, &mut failures);
            check_speed_redline(&label, difficulty, &tally, &mut failures);
            if Twists::STANDARD.joust() && difficulty > 0 {
                check_kills_jousts(&label, &tally, &mut failures);
            }
        }
        // The other side of the owner's call on the joust, reported only.
        let other = Twists::STANDARD.with(Twists::JOUST, !Twists::STANDARD.joust());
        let label = if other.joust() {
            "Speed kills with the joust (house rule), 8 Club bots"
        } else {
            "Speed kills without the joust (house rule), 8 Club bots"
        };
        let (tally, _) = bots_run(other, 1, label)?;
        println!("  Laser Eyes {:.0}% of scoring hits", laser_share(&tally));
        if only_speed || !failures.is_empty() {
            return if failures.is_empty() {
                Ok(())
            } else {
                Err(failures.join("; ").into())
            };
        }
    }
    let mut failures = Vec::new();
    let others = [
        (nobody_dies, "Nobody dies, 8 Club bots"),
        (
            nobody_dies.with(Twists::ANY_SADDLE, true),
            "Nobody dies with any saddle, 8 Club bots",
        ),
    ];
    for (twists, label) in others.into_iter().filter(|_| !only_furthest) {
        let (tally, run) = bots_run(twists, 1, label)?;
        check(label, &tally, &run, &mut failures);
        check_jousts(label, &tally, &mut failures);
        if only_nd {
            return if failures.is_empty() {
                Ok(())
            } else {
                Err(failures.join("; ").into())
            };
        }
    }
    // Pros are the bots that reach the redline: every arena must offer it.
    if !only_furthest {
        let label = "Nobody dies, 8 Pro bots";
        let (tally, _) = bots_run(nobody_dies, 2, label)?;
        check_redline(label, &tally, &mut failures);
    }
    let furthest = nobody_dies.with(Twists::FURTHEST_RUN, true);
    let label = "Furthest run, 8 Club bots, one never attacks";
    let (tally, run, races) = furthest_run(furthest, 8, true, label)?;
    check(label, &tally, &run, &mut failures);
    check_races(label, Some(8), &races, &mut failures);
    // Smaller fields only report how long they run: few bots on a big arena
    // spend a lot of time looking for each other, which people don't.
    for riders in [4, 2] {
        let label = format!("Furthest run, {riders} Club bots");
        let (_, _, races) = furthest_run(furthest, riders, false, &label)?;
        check_races(&label, None, &races, &mut Vec::new());
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; ").into())
    }
}

/// Club and Pro matches all end on their frag target with a median of
/// five to eight minutes. Rookie matches use the smaller v58 target,
/// allow one timeout and have a median of four to eight minutes.
/// Riders die, and riding at a gallop or faster wins a larger share of
/// kills than it takes of riding time.
fn check_speed_kills(label: &str, difficulty: u8, tally: &Tally, failures: &mut Vec<String>) {
    let mut minutes = tally.minutes.clone();
    minutes.sort_by(f32::total_cmp);
    let median = minutes.get(minutes.len() / 2).copied().unwrap_or(0.);
    let (short, lo) = if difficulty == 0 { (1, 4.) } else { (0, 5.) };
    if tally.on_target + short < tally.matches {
        failures.push(format!(
            "{label}: {} of {} matches ran out of time",
            tally.matches - tally.on_target,
            tally.matches
        ));
    }
    if !(lo..=8.).contains(&median) {
        failures.push(format!(
            "{label}: median match {median:.1} min, wanted {lo:.0}–8"
        ));
    }
    let deaths: u32 = tally.riders.values().map(|r| r.deaths).sum();
    if deaths == 0 {
        failures.push(format!("{label}: nobody died"));
    }
    let [.., gallop, redline] = tally.kill_shares();
    let bands = tally.band_shares();
    let fast_time = bands.iter().map(|b| b.1).sum::<f32>() / bands.len().max(1) as f32;
    if gallop + redline <= fast_time {
        failures.push(format!(
            "{label}: {:.0}% of kills at a gallop or faster, against {fast_time:.1}% of riding time",
            gallop + redline
        ));
    }
}

/// The redline under speed kills (v58, the slipstream): Club bots spend
/// 2–8% of mounted time there and Pros 4–10%, Pros score at least 5% of
/// their hits there, and no arena more than doubles another's redline time.
/// Rookies are reported only.
fn check_speed_redline(label: &str, difficulty: u8, tally: &Tally, failures: &mut Vec<String>) {
    let redline = tally.redline_share();
    let [.., hits] = tally.kill_shares();
    println!("  redline {redline:.2}% of mounted time, {hits:.0}% of scoring hits");
    let wanted = match difficulty {
        // 6% until most of the arenas were built for speed (v69).
        1 => (2., 8.),
        2 => (4., 10.),
        _ => return,
    };
    if !(wanted.0..=wanted.1).contains(&redline) {
        failures.push(format!(
            "{label}: redline {redline:.2}% of mounted time, wanted {:.0}–{:.0}%",
            wanted.0, wanted.1
        ));
    }
    if difficulty == 2 && hits < 5. {
        failures.push(format!(
            "{label}: {hits:.1}% of scoring hits at the redline, wanted 5%+"
        ));
    }
    check_redline(label, tally, failures);
}

/// Laser Eyes' share of scoring hits, in percent.
fn laser_share(tally: &Tally) -> f32 {
    100. * tally.kills[0] as f32 / tally.kills.iter().sum::<u32>().max(1) as f32
}

/// The joust under speed kills (v58): at least one beak lowered per bot a
/// minute, jousts 8–25% of kills, and Laser Eyes under 60% of scoring hits.
fn check_kills_jousts(label: &str, tally: &Tally, failures: &mut Vec<String>) {
    let (rate, share) = tally.joust_rates();
    let per_bot = rate / 8.;
    let laser = laser_share(tally);
    println!(
        "  {per_bot:.2} beaks lowered per bot a minute; Laser Eyes {laser:.0}% of scoring hits"
    );
    if per_bot < 1. {
        failures.push(format!(
            "{label}: {per_bot:.2} beaks lowered per bot a minute, wanted 1+"
        ));
    }
    // 20% before a charge could be steered round a banking (v69).
    if !(8. ..=25.).contains(&share) {
        failures.push(format!(
            "{label}: jousts made {share:.0}% of kills, wanted 8–25%"
        ));
    }
    if laser >= 60. {
        failures.push(format!(
            "{label}: Laser Eyes made {laser:.0}% of scoring hits, wanted under 60%"
        ));
    }
}

/// Speed you can see: none of the arenas before v68 more than doubles
/// another's redline time. The speed arenas built since are meant to be
/// faster: each must reach the redline at least as much as those do on
/// average.
fn check_redline(label: &str, tally: &Tally, failures: &mut Vec<String>) {
    let speed: Vec<String> = ArenaId::ALL
        .into_iter()
        .filter(|map| map.spec().is_some())
        .map(|map| format!("{map:?}"))
        .collect();
    let (fast, old): (Vec<_>, Vec<_>) = tally
        .band_shares()
        .into_iter()
        .partition(|(map, ..)| speed.contains(map));
    let redlines: Vec<f32> = old.iter().map(|b| b.2).collect();
    let lo = redlines.iter().copied().fold(f32::MAX, f32::min);
    let hi = redlines.iter().copied().fold(0., f32::max);
    if lo <= 0. || hi > 2. * lo {
        failures.push(format!(
            "{label}: redline time differs {lo:.2}% to {hi:.2}% across the arenas"
        ));
    }
    let floor = redlines.iter().sum::<f32>() / redlines.len().max(1) as f32;
    for (map, _, redline) in fast {
        println!("  speed arena {map}: redline {redline:.2}%, floor {floor:.2}%");
        if redline < floor {
            failures.push(format!(
                "{label}: {map} at the redline {redline:.2}% of the time, wanted {floor:.2}%+"
            ));
        }
    }
}

/// Bunting: traps make 5–20% of knock-offs with Club bots, nobody is caught
/// by a line set under 30 m ahead, and `dodge` bounds the share dodged.
fn check_bunting(
    label: &str,
    tally: &Tally,
    share: Option<(f32, f32)>,
    dodge: (f32, f32),
    failures: &mut Vec<String>,
) {
    let (traps, dodged) = tally.trap_rates();
    // Reported, not enforced: with bots knocking each other off about once
    // a minute each, one-catch lines reach about 1% at most. Whether traps
    // matter more is for the human test to say (roadmap, test question 5).
    if let Some((lo, hi)) = share
        && !(lo..=hi).contains(&traps)
    {
        println!(
            "  NOT MET: bunting made {traps:.1}% of knock-offs, the roadmap wanted {lo:.0}–{hi:.0}%"
        );
    }
    if tally.crossings < 20 || !(dodge.0..=dodge.1).contains(&dodged) {
        failures.push(format!(
            "{label}: {dodged:.0}% of {} crossings dodged, wanted {:.0}–{:.0}%",
            tally.crossings, dodge.0, dodge.1
        ));
    }
    if tally.early_catches > 0 {
        failures.push(format!(
            "{label}: {} riders caught by a line set under 30 m ahead",
            tally.early_catches
        ));
    }
}

/// The joust: eight bots lower the beak at least once a minute, and jousts
/// make 10–25% of knock-offs.
fn check_jousts(label: &str, tally: &Tally, failures: &mut Vec<String>) {
    let (rate, share) = tally.joust_rates();
    if rate < 1. {
        failures.push(format!(
            "{label}: {rate:.2} beaks lowered a minute, wanted 1+"
        ));
    }
    if !(10. ..=25.).contains(&share) {
        failures.push(format!(
            "{label}: jousts made {share:.0}% of knock-offs, wanted 10–25%"
        ));
    }
}

fn check(label: &str, tally: &Tally, run: &Summary, failures: &mut Vec<String>) {
    let mut fail = |what: String| failures.push(format!("{label}: {what}"));
    if run.deaths > 0 {
        fail(format!("{} deaths", run.deaths));
    }
    if !(1.0..=4.).contains(&run.median_off) {
        fail(format!(
            "median time off the bird {:.2} s, wanted 1–4 s",
            run.median_off
        ));
    }
    // The cap (7 s), then 1.5 s for the bird to arrive whatever the route.
    if run.max_off > 9. {
        fail(format!(
            "a rider was off the bird {:.1} s, past the 7 s cap and the bird's arrival",
            run.max_off
        ));
    }
    if run.scared > 20 && run.shoo_cost > 2.2 {
        fail(format!(
            "a shooed rider is off the bird {:.1} s longer than an unshooed one, wanted about 2 s at most",
            run.shoo_cost
        ));
    }
    if tally.saddle_mismatch > 0 {
        fail(format!(
            "loose birds and riders on foot differed on {} ticks",
            tally.saddle_mismatch
        ));
    }
    if tally.on_target < tally.matches {
        fail(format!(
            "{} of {} matches ran out the clock",
            tally.matches - tally.on_target,
            tally.matches
        ));
    }
    if let Some(minutes) = tally.minutes.iter().copied().reduce(f32::max)
        && minutes > 9.
    {
        fail(format!("a match lasted {minutes:.1} minutes"));
    }
}
