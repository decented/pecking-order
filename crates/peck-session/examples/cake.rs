//! Headless King of the Cake matches: eight bots on every arena, three seeds,
//! Club and Pro. Prints one row per match and checks the balance targets:
//! at most 20% of matches may end on the clock rather than the cake target.
//!
//! A change of hands is a take by a rider other than the previous carrier.
//! The speed check reads every carrier's horizontal speed at the end of every
//! tick, after blasts, springs and contacts.
use peck_session::{authority::*, *};
fn main() -> Result<()> {
    // CAKE_FIELD=12 runs a larger field; the default is eight bots.
    let field: u8 = std::env::var("CAKE_FIELD")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(8);
    let mut rows = Vec::new();
    let mut failures = Vec::new();
    println!(
        "{:<11} {:<5} {:>4} {:>7} {:>6} {:>8} {:>7} {:>7} {:>9} {:>8} {:>8} {:>7} {:>6}",
        "arena",
        "skill",
        "seed",
        "end",
        "time",
        "winner",
        "points",
        "changes",
        "top hold",
        "carried",
        "hold s",
        "max m/s",
        "resets"
    );
    for difficulty in [1u8, 2] {
        for map in ArenaId::ALL {
            for seed in [19u64, 142, 318] {
                let rules = Rules {
                    map,
                    bots: field,
                    seats: field,
                    difficulty,
                    mode: Mode::Cake,
                    ..Rules::default()
                };
                let mut g = Game::new(rules, seed);
                let mut fastest: f32 = 0.;
                let mut resets = 0;
                let mut takes = 0;
                let mut seen = 0;
                while g.outcome().is_none() && g.tick_no <= MATCH_TICKS + 1 {
                    g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
                    if let Some(carrier) = g.cake_carrier() {
                        fastest = fastest.max(g.rider(carrier).map_or(0., |r| r.speed()));
                    }
                    let view = g.cake_view().ok_or("no cake")?;
                    let fresh: Vec<_> = view
                        .events
                        .iter()
                        .filter(|e| e.seq >= seen)
                        .copied()
                        .collect();
                    for event in fresh {
                        seen = event.seq + 1;
                        resets += u32::from(event.kind == CakeEventKind::Reset);
                        takes += u32::from(event.kind.taken());
                    }
                }
                let winner = g.outcome().ok_or("match did not end")?;
                let view = g.cake_view().ok_or("no cake")?;
                let points = view.points(winner);
                let target = g.cake_target_ticks();
                let by_target = g.cake_ticks(winner) >= target;
                let timed_out = g.tick_no >= MATCH_TICKS;
                let top =
                    view.held.iter().map(|(_, t)| *t).max().unwrap_or(0) as f32 / g.tick_no as f32;
                let total: u32 = view.held.iter().map(|(_, t)| *t).sum();
                let carried = total as f32 / g.tick_no as f32;
                let hold = total as f32 / takes.max(1) as f32 / HZ as f32;
                let skill = if difficulty == 1 { "Club" } else { "Pro" };
                println!(
                    "{:<11} {:<5} {:>4} {:>7} {:>3}:{:02} {:>8} {:>7} {:>7} {:>8.0}% {:>7.0}% {:>7.1} {:>8.2} {:>6}",
                    map.title(),
                    skill,
                    seed,
                    if by_target {
                        format!("{} pts", target / HZ)
                    } else {
                        "clock".into()
                    },
                    g.tick_no / HZ / 60,
                    g.tick_no / HZ % 60,
                    winner,
                    points,
                    view.changes,
                    top * 100.,
                    carried * 100.,
                    hold,
                    fastest,
                    resets
                );
                if !(by_target || timed_out) {
                    failures.push(format!(
                        "{map:?} {skill} {seed}: ended without the target or the clock"
                    ));
                }
                if top > 0.7 {
                    failures.push(format!(
                        "{map:?} {skill} {seed}: one rider held {:.0}%",
                        top * 100.
                    ));
                }
                if fastest > CAKE_SPEED_CAP + 1e-3 {
                    failures.push(format!("{map:?} {skill} {seed}: carrier at {fastest} m/s"));
                }
                rows.push((view.changes, by_target, g.tick_no));
            }
        }
    }
    let n = rows.len() as f32;
    let changes = rows.iter().map(|r| r.0 as f32).sum::<f32>() / n;
    let by_target = rows.iter().filter(|r| r.1).count();
    let length = rows.iter().map(|r| r.2 as f32).sum::<f32>() / n / HZ as f32;
    println!(
        "\n{} matches: {by_target} won on the target, {} on the clock. Mean changes of hands {changes:.1}. Mean length {:.0}:{:02.0}. Speed cap {CAKE_SPEED_CAP:.1} m/s.",
        rows.len(),
        rows.len() - by_target,
        (length / 60.).floor(),
        length % 60.
    );
    // A cake match should end on its target: the clock is the backstop.
    let clock = rows.len() - by_target;
    if clock as f32 > 0.2 * n {
        failures.push(format!(
            "{clock} of {} matches ended on the clock (> 20%)",
            rows.len()
        ));
    }
    if changes < 8. {
        failures.push(format!("mean changes of hands {changes:.1} < 8"));
    }
    if failures.is_empty() {
        println!("All checks passed.");
        Ok(())
    } else {
        for f in &failures {
            println!("FAIL {f}");
        }
        Err("cake balance checks failed".into())
    }
}
