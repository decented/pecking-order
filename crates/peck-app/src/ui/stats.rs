//! Per-rider match statistics drawn from the kill log the client already
//! keeps: deaths, unseats, best frag streak and nemesis, and for the match,
//! how quickly a thrown rider is finished off.
//!
//! The log holds every frag and unseat with killer and victim, so these need
//! nothing new from the authority and replays show them unchanged. Two limits:
//! a rider who blows themselves up with their own egg leaves no record, and a
//! LAN rider who joined mid-match holds only the last 16 records from before
//! they arrived.
use peck_session::{KillRecord, kill_flags};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Line {
    pub frags: u16,
    pub deaths: u16,
    /// Riders this rider knocked off their ostrich.
    pub unseats: u16,
    /// The most frags in one life.
    pub best_streak: u16,
    /// The rival who fragged this rider most: id, character and count.
    pub nemesis: Option<(u64, u8, u16)>,
}

fn is_frag(r: &KillRecord) -> bool {
    r.flags & kill_flags::UNSEAT == 0
}

/// Deaths of `id` in `kills`.
pub(super) fn deaths(kills: &[KillRecord], id: u64) -> u16 {
    kills
        .iter()
        .filter(|r| r.victim == id && is_frag(r))
        .count() as u16
}

/// The full line for `id`.
pub(super) fn line(kills: &[KillRecord], id: u64) -> Line {
    let mut out = Line::default();
    let mut streak = 0u16;
    let mut by: Vec<(u64, u8, u16)> = Vec::new();
    // What an obstacle did is nobody's unseat.
    for r in kills.iter().filter(|r| !r.by_obstacle()) {
        if r.killer == id {
            if is_frag(r) {
                out.frags += 1;
                streak += 1;
                out.best_streak = out.best_streak.max(streak);
            } else {
                out.unseats += 1;
            }
        }
        if r.victim == id && is_frag(r) {
            out.deaths += 1;
            streak = 0;
            match by.iter_mut().find(|(k, ..)| *k == r.killer) {
                Some(entry) => entry.2 += 1,
                None => by.push((r.killer, r.killer_rider, 1)),
            }
        }
    }
    // Most frags on this rider; the earliest rival wins a tie. One frag
    // isn't a nemesis.
    out.nemesis = by.iter().copied().filter(|(.., n)| *n >= 2).fold(
        None,
        |best: Option<(u64, u8, u16)>, e| match best {
            Some(b) if b.2 >= e.2 => Some(b),
            _ => Some(e),
        },
    );
    out
}

/// Under speed kills a hit throws a rider off the bird and one more hit
/// finishes them. For designers: how many throws the log holds, how many
/// ended in that rider's death before they were thrown again, and the median
/// time from throw to death, in ticks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(super) struct Finishes {
    pub thrown: u16,
    pub killed: u16,
    pub median_ticks: Option<u32>,
}

/// [`Finishes`] for the whole match.
pub(super) fn thrown_to_killed(kills: &[KillRecord]) -> Finishes {
    let mut out = Finishes::default();
    let mut pending: Vec<(u64, u32)> = Vec::new();
    let mut gaps = Vec::new();
    for r in kills {
        let at = pending.iter().position(|(v, _)| *v == r.victim);
        if is_frag(r) {
            if let Some(i) = at {
                gaps.push(r.tick.saturating_sub(pending.swap_remove(i).1));
                out.killed += 1;
            }
        } else {
            out.thrown += 1;
            match at {
                // Thrown again: they got back up from the last one.
                Some(i) => pending[i].1 = r.tick,
                None => pending.push((r.victim, r.tick)),
            }
        }
    }
    gaps.sort_unstable();
    out.median_ticks = gaps.get(gaps.len() / 2).copied();
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::Weapon;

    fn rec(seq: u32, killer: u64, victim: u64, unseat: bool) -> KillRecord {
        KillRecord {
            seq,
            tick: 100 + seq,
            killer,
            victim,
            killer_rider: killer as u8,
            victim_rider: victim as u8,
            weapon: Weapon::Laser,
            flags: if unseat { kill_flags::UNSEAT } else { 0 },
            speed: 0,
            distance: 0,
        }
    }

    #[test]
    fn throws_are_timed_to_the_kill_that_finishes_them() {
        let at = |seq, tick, victim, unseat| KillRecord {
            tick,
            ..rec(seq, 9, victim, unseat)
        };
        let log = [
            at(0, 100, 1, true),
            at(1, 124, 1, false), // 24 ticks
            at(2, 200, 2, true),
            at(3, 500, 2, true),  // got back up, thrown again
            at(4, 560, 2, false), // 60 ticks
            at(5, 600, 3, false), // a kill with no throw
            at(6, 700, 4, true),  // still running at the end
            at(7, 710, 5, true),
            at(8, 722, 5, false), // 12 ticks
        ];
        let f = thrown_to_killed(&log);
        assert_eq!((f.thrown, f.killed), (5, 3));
        assert_eq!(f.median_ticks, Some(24));
        assert_eq!(thrown_to_killed(&[]), Finishes::default());
    }

    #[test]
    fn a_line_counts_frags_deaths_unseats_streaks_and_a_nemesis() {
        let log = [
            rec(0, 1, 2, false),
            rec(1, 1, 3, false),
            rec(2, 1, 3, true),
            rec(3, 2, 1, false),
            rec(4, 1, 2, false),
            rec(5, 3, 1, false),
            rec(6, 3, 1, false),
            rec(7, 2, 1, true),
        ];
        let me = line(&log, 1);
        assert_eq!((me.frags, me.deaths, me.unseats), (3, 3, 1));
        assert_eq!(me.best_streak, 2);
        assert_eq!(me.nemesis, Some((3, 3, 2)));
        assert_eq!(deaths(&log, 1), 3);
        // Unseats are not deaths, and a single frag is not a nemesis.
        let two = line(&log, 2);
        assert_eq!(
            (two.frags, two.deaths, two.nemesis),
            (1, 2, Some((1, 1, 2)))
        );
        assert_eq!(line(&log, 3).nemesis, None);
        assert_eq!(line(&[], 9), Line::default());
    }
}
