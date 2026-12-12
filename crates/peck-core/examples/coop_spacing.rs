//! Paired Standard matches on the two Coop layouts. Sample each living rider
//! twice a second. Range is straight-line distance, regardless of cover.
use peck_core::{authority::*, *};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("seats,seed,map,seconds,kills,samples,within_30m,moving_over_4mps,outside_original");
    for seats in [4, 8, 16] {
        for seed in [19, 77, 142] {
            for map in [ArenaId::Coop, ArenaId::CoopXl] {
                let mut game = Game::new(
                    Rules {
                        map,
                        bots: seats,
                        seats,
                        twists: Twists::STANDARD,
                        ..Rules::default()
                    },
                    seed,
                );
                let (mut samples, mut near, mut moving, mut outer) = (0, 0, 0, 0);
                while game.outcome().is_none() && game.tick_no <= MATCH_TICKS {
                    game.tick(Time::at_tick(u64::from(game.tick_no + 1), HZ)?)?;
                    if !game.tick_no.is_multiple_of(HZ / 2) {
                        continue;
                    }
                    let riders: Vec<_> = (1001..1001 + u64::from(seats))
                        .filter_map(|id| game.rider(id))
                        .filter(|r| r.hp > 0)
                        .collect();
                    for rider in &riders {
                        let pos = rider.pos;
                        assert!(
                            pos.is_finite()
                                && pos.y > -2.
                                && pos.x.abs() < map.half_width() + 1.
                                && pos.z.abs() < map.half_length() + 1.,
                            "{map:?} {pos:?}"
                        );
                        samples += 1;
                        if pos.x.abs() > arena::HALF_WIDTH || pos.z.abs() > arena::HALF_LENGTH {
                            outer += 1;
                        }
                        if rider.speed() > 4. {
                            moving += 1;
                        }
                        if riders.iter().any(|other| {
                            !std::ptr::eq(other, rider) && other.pos.distance(pos) < 30.
                        }) {
                            near += 1;
                        }
                    }
                }
                assert!(game.outcome().is_some());
                let seconds = game.tick_no / HZ;
                let kills = game.kills.iter().sum::<u32>();
                println!(
                    "{seats},{seed},{map:?},{seconds},{kills},{samples},{near},{moving},{outer}"
                );
            }
        }
    }
    Ok(())
}
