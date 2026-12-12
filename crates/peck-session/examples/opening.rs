//! The first ten seconds of bot matches under the current rules and the last
//! version before the opening shield. For every original arena, mode and seed it
//! reports when the first rider was hit and how many riders were unseated or
//! killed by ten seconds. Fails if the current rules let the median first hit
//! land before the two-second opening shield runs out.
use peck_session::{authority::*, *};
fn run(map: ArenaId, mode: Mode, seed: u64, schema: u8) -> Result<(f32, usize)> {
    let rules = Rules {
        map,
        bots: 8,
        seats: 8,
        mode,
        ..Rules::default()
    };
    let mut g = Game::from_recorded_rules(rules, seed, schema)?;
    let ids: Vec<u64> = g.scores().map(|s| s.id).collect();
    let mut first = None;
    let mut fallen = std::collections::BTreeSet::new();
    while g.tick_no < 10 * HZ {
        g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
        for &id in &ids {
            let Some(r) = g.rider(id) else { continue };
            if first.is_none() && r.hp < 100 {
                first = Some(g.tick_no as f32 / HZ as f32);
            }
            if r.dead > 0 || r.kit.foot_ticks > 0 {
                fallen.insert(id);
            }
        }
    }
    Ok((first.unwrap_or(10.), fallen.len()))
}
fn main() -> Result<()> {
    println!(
        "{:<11} {:<10} {:>4}  {:>14}  {:>14}",
        "arena", "mode", "seed", "v42 hit/fallen", "now hit/fallen"
    );
    let mut old_hits = Vec::new();
    let mut new_hits = Vec::new();
    let (mut old_fallen, mut new_fallen) = (Vec::new(), Vec::new());
    for map in ArenaId::ORIGINAL {
        for mode in [Mode::FreeForAll, Mode::Teams, Mode::Cake] {
            for seed in [19u64, 142, 318, 77, 5] {
                let (a, b) = run(map, mode, seed, 42)?;
                let (c, d) = run(map, mode, seed, VERSION)?;
                println!(
                    "{:<11} {:<10} {seed:>4}  {a:>8.1} {b:>5}  {c:>8.1} {d:>5}",
                    map.title(),
                    format!("{mode:?}")
                );
                old_hits.push(a);
                new_hits.push(c);
                old_fallen.push(b);
                new_fallen.push(d);
            }
        }
    }
    let median = |v: &mut Vec<f32>| {
        v.sort_by(f32::total_cmp);
        v[v.len() / 2]
    };
    let median_n = |v: &mut Vec<usize>| {
        v.sort();
        v[v.len() / 2]
    };
    let (old, new) = (median(&mut old_hits), median(&mut new_hits));
    println!(
        "median first hit: v42 {old:.1} s, now {new:.1} s; median fallen by 10 s: v42 {}, now {}",
        median_n(&mut old_fallen),
        median_n(&mut new_fallen)
    );
    if VERSION >= 43 && new < 2. {
        return Err("the opening shield should hold the first hit past two seconds".into());
    }
    Ok(())
}
