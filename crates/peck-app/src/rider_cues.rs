//! Cues the riding HUD, the scene and the sound share, read from the latest
//! snapshot: the slipstream you ride in (v58) and a lowered beak coming at
//! you (the joust). Presentation only; the rules never read them.
use glam::Vec3;
use peck_session::{Remote, Snapshot, Wake, in_slipstream};

/// Whether `s` has the slipstream at all: Breakaway riding from rules v58,
/// outside practice and the Gallery.
fn slipstream_rules(s: &Snapshot) -> bool {
    s.version >= peck_session::ROUND_11_VERSION
        && s.breakaway.is_some()
        && s.gallery.is_none()
        && !s.practice
}

/// The rival whose wake you ride now, by the rules' own test
/// ([`in_slipstream`]) on the same rounded rider data the authority reads.
pub fn slipstream(s: &Snapshot) -> Option<&Remote> {
    if !slipstream_rules(s) || s.own.dead > 0 {
        return None;
    }
    s.others
        .iter()
        .filter(|o| o.id != s.id)
        .filter_map(|o| Wake::of(o).map(|w| (o, w)))
        .filter(|(_, w)| in_slipstream(&s.own, [*w]))
        .min_by(|(a, _), (b, _)| {
            let d = |o: &Remote| (o.position() - s.own.pos).length_squared();
            d(a).total_cmp(&d(b))
        })
        .map(|(o, _)| o)
}

/// How far out a lowered beak aimed at you is called.
pub const JOUST_WARN_RANGE: f32 = 45.;
/// The beak's line must point at you within this cosine (about 50 degrees):
/// wider than its reach, because the rider can still swing in.
const JOUST_WARN_AIM: f32 = 0.65;
/// A rival lined up on you with the beak still up is called inside this
/// time to contact: the beak goes down in a quarter second
/// ([`peck_session::COUCH_TICKS`]), so a joust can follow.
const LINED_UP_SECONDS: f32 = 1.2;
/// Lined up: the rival's nose points at you within this cosine (about 45
/// degrees): a bird swinging in to line you up.
const LINED_UP_AIM: f32 = 0.7;

/// A joust coming at you.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct JoustThreat {
    pub id: u64,
    /// Where the rider is, game space.
    pub at: Vec3,
    /// Flat unit vector from you to them, game space.
    pub from: Vec3,
    pub distance: f32,
    /// The beak is down. Without it the rival is lined up on you at
    /// jousting speed, under a second away: the beak can drop any moment.
    pub down: bool,
    /// Under kills at a gallop or faster: this pass kills, not only throws.
    pub lethal: bool,
}

/// The jousts coming at you, mounted or on foot, most urgent first: each
/// rival with the beak down, at jousting speed,
/// within [`JOUST_WARN_RANGE`], pointed at you and closing, then each lined
/// up on you at jousting speed and under [`LINED_UP_SECONDS`] from reaching
/// you, nearest first.
pub fn joust_threats(s: &Snapshot) -> Vec<JoustThreat> {
    if !s.twists.joust_at(s.version)
        || s.practice
        || s.own.dead > 0
        || s.own.hp <= 0
    {
        return Vec::new();
    }
    let kills = s.twists.joust_kills(s.version);
    let mut threats: Vec<JoustThreat> = s
        .others
        .iter()
        .filter(|o| o.id != s.id && o.mounted && o.hp > 0 && !o.motion.shielded())
        .filter_map(|o| {
            let speed = f32::from(o.speed) / 7.;
            let gap = (s.own.pos - o.position()).with_y(0.);
            let distance = gap.length();
            // Alongside with the beak on you counts as coming, closing or not,
            // and a bird a little under a trot will be there in a moment.
            let reach = distance < peck_session::JOUST_REACH + 2.;
            let least = if reach {
                peck_session::JOUST_SPEED - 3.
            } else {
                peck_session::JOUST_SPEED
            };
            if speed < least || distance > JOUST_WARN_RANGE || distance < 0.01 {
                return None;
            }
            let toward = gap / distance;
            let a = f32::from(o.yaw) / 10430.378;
            let aim = Vec3::new(a.sin(), 0., a.cos()).dot(toward);
            let h = f32::from(o.heading) / 10430.378;
            let line = Vec3::new(h.sin(), 0., h.cos()) * speed;
            let closing = (line - s.own.vel.with_y(0.)).dot(toward);
            let down = o.motion.couched();
            let coming = if down {
                aim > JOUST_WARN_AIM && (closing > 0. || reach)
            } else {
                let contact = (distance - peck_session::JOUST_REACH).max(0.);
                aim > LINED_UP_AIM
                    && (reach || (closing > 1. && contact < closing * LINED_UP_SECONDS))
            };
            coming.then_some(JoustThreat {
                id: o.id,
                at: o.position(),
                from: -toward,
                distance,
                down,
                lethal: kills && speed >= peck_session::JOUST_KILL_SPEED,
            })
        })
        .collect();
    threats.sort_by(|a, b| b.down.cmp(&a.down).then(a.distance.total_cmp(&b.distance)));
    threats
}


#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{ArenaId, Game, KillLog, Rules, Twists, authority::*};

    fn standard(seed: u64, bots: u8, difficulty: u8) -> Game {
        Game::new(
            Rules {
                map: ArenaId::Coop,
                bots,
                difficulty,
                seats: 16,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            seed,
        )
    }

    fn step(game: &mut Game, tick: u32) {
        game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
            .unwrap();
    }

    /// The SLIPSTREAM chip is on exactly when the rules draft the bird: the
    /// snapshot's test agrees with [`in_slipstream`] over every rider's wake,
    /// read as the authority reads them as the next tick begins. A snapshot
    /// leaves out riders hidden behind walls, but the rules draft from them
    /// too, so a wake from a rival it leaves out can't be shown (or
    /// predicted); those ticks are counted and reported.
    #[test]
    fn the_slipstream_chip_matches_the_rules_tick_for_tick() {
        let mut game = standard(5, 8, 2);
        let ids: Vec<u64> = game.scores().map(|row| row.id).collect();
        let (mut on, mut unseen) = (0, 0);
        for tick in 1..=180 * peck_session::HZ {
            step(&mut game, tick);
            for &id in &ids {
                let Some(frame) = game.snapshot(id) else { continue };
                let Some(rider) = game.rider(id) else { continue };
                let drafting: Vec<u64> = ids
                    .iter()
                    .filter(|&&o| o != id)
                    .filter(|&&o| {
                        game.rider(o)
                            .and_then(|r| Wake::of(&Remote::from_rider(o, r, frame.tick)))
                            .is_some_and(|w| in_slipstream(&rider, [w]))
                    })
                    .copied()
                    .collect();
                let truth = rider.dead == 0 && !drafting.is_empty();
                let chip = slipstream(&frame).is_some();
                let carried = drafting
                    .iter()
                    .any(|o| frame.others.iter().any(|r| r.id == *o));
                if truth && !carried {
                    unseen += 1;
                    assert!(!chip, "rider {id} at tick {tick}");
                    continue;
                }
                assert_eq!(chip, truth, "rider {id} at tick {tick}");
                on += usize::from(chip);
            }
        }
        println!("chip on {on} rider-ticks; {unseen} more in a wake the snapshot left out");
        assert!(on > 300, "the bots rode some wakes: {on} ticks");
    }

    /// The joust warning names the rider who jousts you at least half a
    /// second before the pass lands, in at least nine joust kills in ten.
    #[test]
    fn a_joust_is_called_half_a_second_before_it_lands() {
        let lead = peck_session::HZ / 2;
        let (mut jousts, mut warned, mut beak_down) = (0, 0, 0);
        let (mut riding, mut warning) = (0, 0);
        for seed in [3, 7, 11, 19] {
            let mut game = standard(seed, 8, 1);
            let ids: Vec<u64> = game.scores().map(|row| row.id).collect();
            let mut log = KillLog::default();
            // (tick, rival, beak down) for every warning each rider saw.
            let mut shown: std::collections::BTreeMap<u64, Vec<(u32, u64, bool)>> =
                Default::default();
            for tick in 1..=240 * peck_session::HZ {
                step(&mut game, tick);
                log.merge(game.kill_records().copied());
                for &id in &ids {
                    if let Some(frame) = game.snapshot(id) {
                        let alive = frame.own.hp > 0 && frame.own.dead == 0;
                        riding += usize::from(alive);
                        warning += usize::from(alive && !joust_threats(&frame).is_empty());
                        for threat in joust_threats(&frame) {
                            shown
                                .entry(id)
                                .or_default()
                                .push((frame.tick, threat.id, threat.down));
                        }
                    }
                }
            }
            // A pass that kills at a gallop is logged as a throw and a kill.
            let mut passes: Vec<_> = log
                .records()
                .iter()
                .filter(|k| k.flags & peck_session::kill_flags::JOUST != 0)
                .collect();
            passes.dedup_by_key(|k| (k.tick, k.victim, k.killer));
            for k in passes {
                jousts += 1;
                let seen: Vec<_> = shown
                    .get(&k.victim)
                    .map_or(&[][..], Vec::as_slice)
                    .iter()
                    .filter(|w| w.1 == k.killer && w.0 < k.tick && w.0 + 3 * lead >= k.tick)
                    .collect();
                let early = seen.iter().any(|w| w.0 + lead <= k.tick);
                let held = seen.iter().any(|w| w.0 + 6 >= k.tick);
                warned += usize::from(early && held);
                beak_down += usize::from(seen.iter().any(|w| w.2 && w.0 + lead <= k.tick));
            }
        }
        println!(
            "{warned} of {jousts} jousts called half a second ahead, {beak_down} with the beak \
             already down; a warning showed {:.1}% of the time alive",
            100. * warning as f32 / riding as f32
        );
        assert!(jousts >= 10, "the bots jousted: {jousts}");
        assert!(
            warned * 10 >= jousts * 9,
            "warned {warned} of {jousts} joust kills half a second ahead"
        );
    }
}

