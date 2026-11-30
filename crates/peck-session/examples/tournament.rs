//! Run the normal authority and bot brains to match completion, measuring their weapon choices.
use peck_session::{authority::*, *};
fn main() -> Result<()> {
    let mut grand = [0u32; 6];
    for seats in [4, 8] {
        for (map, seed) in ArenaId::ALL.into_iter().zip([19, 142, 318]) {
            let mut g = Game::new(
                Rules {
                    map,
                    bots: seats,
                    seats,
                    ..Rules::default()
                },
                seed,
            );
            while g.outcome().is_none() && g.tick_no <= MATCH_TICKS {
                g.tick(Time::at_tick(u64::from(g.tick_no + 1), HZ)?)?;
            }
            if g.outcome().is_none() {
                return Err("match did not end".into());
            }
            println!(
                "{map:?} {seats} riders seed {seed} ticks {} winner {:?} kills [laser, egg, seed, zap, peck, sling] {:?}",
                g.tick_no,
                g.outcome(),
                g.kills
            );
            println!("shots {:?}, pads {:?}", g.shots, g.pickups);
            for (total, n) in grand.iter_mut().zip(g.kills) {
                *total += n;
            }
        }
    }
    println!("Aggregate kills {grand:?}");
    Ok(())
}
