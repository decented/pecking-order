//! Headless free-for-all matches across field sizes: two to eight bots on
//! every arena, three seeds, Club and Pro. Prints one row per match and
//! fails when more than 20% of the matches in a field size end on the clock
//! rather than the frag target.
//!
//! Two bots alone are reported but not checked: in the larger arenas they can
//! go minutes without meeting, which a human rider seeking a rival doesn't.
use peck_session::{authority::*, *};
fn main() -> Result<()> {
    let mut failures = Vec::new();
    println!(
        "{:>6} {:<5} {:<11} {:>4} {:>6} {:>6} {:>5}  end",
        "riders", "skill", "arena", "seed", "target", "time", "top"
    );
    for riders in [2u8, 3, 4, 5, 6, 8] {
        let mut clock = 0u32;
        let mut total = 0u32;
        let mut length = 0;
        for difficulty in [1u8, 2] {
            for map in ArenaId::ALL {
                for seed in [19u64, 142, 318] {
                    let rules = Rules {
                        map,
                        bots: riders,
                        seats: riders,
                        difficulty,
                        ..Rules::default()
                    };
                    let mut g = Game::new(rules, seed);
                    while g.outcome().is_none() && g.tick_no <= MATCH_TICKS + 1 {
                        g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
                    }
                    let target = g.frag_target();
                    let top = g.scores().map(|s| s.frags).max().unwrap_or(0);
                    let by_target = top >= target;
                    clock += u32::from(!by_target);
                    total += 1;
                    length += g.tick_no;
                    let secs = g.tick_no / HZ;
                    println!(
                        "{riders:>6} {:<5} {:<11} {seed:>4} {target:>6} {:>3}:{:02} {top:>5}  {}",
                        if difficulty == 1 { "Club" } else { "Pro" },
                        map.title(),
                        secs / 60,
                        secs % 60,
                        if by_target { "target" } else { "clock" }
                    );
                }
            }
        }
        let mean = length / total / HZ;
        println!(
            "-- {riders} riders: {} of {total} on the target, mean length {}:{:02}",
            total - clock,
            mean / 60,
            mean % 60
        );
        if riders > 2 && clock as f32 > 0.2 * total as f32 {
            failures.push(format!(
                "{riders} riders: {clock} of {total} ended on the clock"
            ));
        }
    }
    if failures.is_empty() {
        println!("All checks passed.");
        Ok(())
    } else {
        for f in &failures {
            println!("FAIL {f}");
        }
        Err("free-for-all pacing checks failed".into())
    }
}
