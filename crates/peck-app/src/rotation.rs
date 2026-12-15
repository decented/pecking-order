//! A hosted room's arena rotation: what Rematch and Room lobby move the
//! room to after each match, unless the host picks an arena on Results.
//! Off keeps the arena; Cycle arenas steps through the arenas in order.
//! Random picks any other arena.

use peck_session::ArenaId;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum Rotation {
    #[default]
    Off,
    Cycle,
    Random,
}

impl Rotation {
    /// Each choice with the label its chip shows.
    pub const CHOICES: [(Self, &'static str); 3] = [
        (Self::Off, "Off"),
        (Self::Cycle, "Cycle arenas"),
        (Self::Random, "Random"),
    ];

    /// The arena after `current` for the next match. `seed` picks for
    /// Random, which never repeats the arena just ridden.
    pub fn next(self, current: ArenaId, seed: u64) -> ArenaId {
        let all = ArenaId::ALL;
        let at = all.iter().position(|&a| a == current);
        match (self, at) {
            (Self::Off, _) => current,
            // A course is never a room's arena; start the round at the first.
            (_, None) => all[0],
            (Self::Cycle, Some(i)) => all[(i + 1) % all.len()],
            (Self::Random, Some(i)) => {
                let step = 1 + (mix(seed) % (all.len() as u64 - 1)) as usize;
                all[(i + step) % all.len()]
            }
        }
    }
}

/// SplitMix64's finaliser: neighbouring seeds pick unrelated arenas.
fn mix(mut z: u64) -> u64 {
    z = z.wrapping_add(0x9e37_79b9_7f4a_7c15);
    z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
    z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
    z ^ (z >> 31)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cycle_visits_every_arena_in_turn() {
        let mut map = ArenaId::Coop;
        let mut visited = vec![map];
        for seed in 0..ArenaId::ALL.len() as u64 {
            map = Rotation::Cycle.next(map, seed);
            visited.push(map);
        }
        assert_eq!(
            visited,
            [
                ArenaId::Coop,
                ArenaId::CoopOval,
                ArenaId::Clover,
                ArenaId::Polder,
                ArenaId::Quarry,
                ArenaId::Cinder,
                ArenaId::Glacier,
                ArenaId::Flyover,
                ArenaId::Mesa,
            ]
        );
    }

    #[test]
    fn random_never_repeats_and_reaches_all_others() {
        for current in ArenaId::ALL {
            let picks: Vec<ArenaId> = (0..64).map(|s| Rotation::Random.next(current, s)).collect();
            assert!(
                picks
                    .iter()
                    .all(|&p| p != current && ArenaId::ALL.contains(&p))
            );
            for other in ArenaId::ALL.into_iter().filter(|&a| a != current) {
                assert!(picks.contains(&other), "{other:?} never picked");
            }
        }
    }

    #[test]
    fn off_keeps_the_arena_and_a_course_restarts_the_round() {
        for map in ArenaId::ALL {
            assert_eq!(Rotation::Off.next(map, 9), map);
        }
        assert_eq!(Rotation::Cycle.next(ArenaId::Gallery, 1), ArenaId::ALL[0]);
        assert_eq!(Rotation::Off.next(ArenaId::Gallery, 1), ArenaId::Gallery);
    }
}
