//! Design probe: how the match loop plays, measured from bot matches or from
//! recordings.
//!
//! `cargo run --release -p peck-session --example design` runs eight-rider
//! bot matches under the classic rules and under each twist, and fails if a
//! twist's matches stall, keep riders off their birds too long, let shooing
//! cost more than about two seconds, or strand a rider without a loose bird.
//!
//! `... --example design -- FILE.peck ...` replays recordings instead and
//! reports human seats and bot seats separately. Bot figures say whether the
//! rules work; only the human figures say how people play.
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
    fast: [u64; 3],
}

#[derive(Default)]
struct Tally {
    matches: u32,
    minutes: Vec<f32>,
    on_target: u32,
    riders: BTreeMap<(u32, u64), Rider>,
    kills: [u32; 6],
    /// Ticks where loose birds and riders on foot didn't match.
    saddle_mismatch: u32,
    honks: u32,
}

impl Tally {
    fn observe(&mut self, n: u32, g: &Game, bots: &[u64]) {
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
            if !foot && !dead {
                s.mounted += 1;
                let v = r.speed();
                s.speed_before = v;
                for (band, floor) in s.fast.iter_mut().zip([8., 20., 30.]) {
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
            "  mounted time at 8+ m/s {:.0}%, 20+ {:.0}%, 30+ {:.0}%",
            fast(0),
            fast(1),
            fast(2)
        );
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

fn bots_run(twists: Twists, label: &str) -> Result<(Tally, Summary)> {
    let mut tally = Tally::default();
    let mut kills = [0u32; 6];
    for map in ArenaId::ALL {
        for (n, seed) in [19u64, 142, 318].into_iter().enumerate() {
            let rules = Rules {
                map,
                bots: 8,
                seats: 8,
                difficulty: 1,
                twists,
                ..Rules::default()
            };
            let mut g = Game::new(rules, seed);
            let bots: Vec<u64> = g.scores().map(|s| s.id).collect();
            let index = tally.matches;
            while g.outcome().is_none() && g.tick_no <= MATCH_TICKS {
                g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
                tally.observe(index, &g, &bots);
            }
            tally.matches += 1;
            tally.minutes.push(g.tick_no as f32 / (60. * HZ as f32));
            if g.tick_no < MATCH_TICKS {
                tally.on_target += 1;
            }
            for (k, v) in kills.iter_mut().zip(g.kills) {
                *k += v;
            }
            let _ = n;
        }
    }
    tally.kills = kills;
    let summary = tally.report(label, None);
    Ok((tally, summary))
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

fn main() -> Result<()> {
    let paths: Vec<String> = std::env::args().skip(1).collect();
    if !paths.is_empty() {
        return recordings(&paths);
    }
    let nobody_dies = Twists::default().with(Twists::NOBODY_DIES, true);
    bots_run(Twists::default(), "Classic, 8 Club bots")?;
    let mut failures = Vec::new();
    for (twists, label) in [
        (nobody_dies, "Nobody dies, 8 Club bots"),
        (
            nobody_dies.with(Twists::ANY_SADDLE, true),
            "Nobody dies with any saddle, 8 Club bots",
        ),
    ] {
        let (tally, run) = bots_run(twists, label)?;
        check(label, &tally, &run, &mut failures);
    }
    if failures.is_empty() {
        Ok(())
    } else {
        Err(failures.join("; ").into())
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
