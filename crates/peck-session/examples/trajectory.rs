//! Print a section of a recorded rider trajectory, in metres and metres/second.
use peck_session::*;
fn main() -> Result<()> {
    let a: Vec<_> = std::env::args().collect();
    if a.len() != 5 {
        return Err("trajectory RECORD PLAYER FIRST_TICK LAST_TICK".into());
    }
    let id = a[2].parse::<u64>()?;
    let first = a[3].parse::<u32>()?;
    let last = a[4].parse::<u32>()?;
    replay_with(a[1].as_ref(), |g| {
        if (first..=last).contains(&g.tick_no) {
            for n in 1..=128 {
                if (id == 0 || n == id)
                    && let Some(r) = g.rider(n)
                {
                    println!(
                        "{} {} {:.4} {:.4} {:.4} {:.4} {:.4} {:.4} ack={} hp={} dead={}",
                        g.tick_no,
                        n,
                        r.pos.x,
                        r.pos.y,
                        r.pos.z,
                        r.vel.x,
                        r.vel.y,
                        r.vel.z,
                        r.ack,
                        r.hp,
                        r.dead
                    );
                }
            }
        }
    })?;
    Ok(())
}
