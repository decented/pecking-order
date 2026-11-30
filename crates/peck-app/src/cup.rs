//! A solo cup is three timed exhibitions on the standard offline authority.
//! Only completed heats enter the rider's programme.
use peck_session::{ArenaId, Game, Rules};
use serde::{Deserialize, Serialize};

pub const FIELD: [u8; 3] = [5, 5, 7];
pub const HEAT_TICKS: u32 = 90 * 60;
pub const LINES: [&str; 3] = [
    "Run the high bank. Fire as you come off the bend.",
    "Take the rock span for the Zap Cannon.",
    "Cut through the hangars for a close-range shotgun.",
];

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Finish {
    pub frags: u16,
    pub peak_tenths: u16,
    #[serde(default)]
    pub standing: Option<Standing>,
}
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Standing {
    pub place: u8,
    pub field: u8,
    pub tied: bool,
}
impl Standing {
    pub fn in_field(
        id: u64,
        score: i16,
        entries: impl Iterator<Item = peck_session::ScoreEntry>,
    ) -> Self {
        let mut standing = Self {
            place: 1,
            field: 0,
            tied: false,
        };
        for entry in entries {
            standing.field += 1;
            standing.place += u8::from(entry.frags > score);
            standing.tied |= entry.id != id && entry.frags == score;
        }
        standing
    }
    pub fn won(self) -> bool {
        self.place == 1 && !self.tied
    }
    pub fn label(self) -> String {
        format!(
            "{}{} of {}",
            if self.tied { "Joint " } else { "Place " },
            self.place,
            self.field
        )
    }
}
impl Finish {
    pub fn from_game(game: &Game, id: u64, peak: f32) -> Option<Self> {
        let score = game.rider(id)?.score;
        Some(Self {
            frags: score.max(0) as u16,
            peak_tenths: (peak * 10.).round() as u16,
            standing: Some(Standing::in_field(id, score, game.scores())),
        })
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Cup {
    pub heats: [Option<Finish>; 3],
    pub best: Option<u16>,
}
impl Cup {
    pub fn stage(&self) -> usize {
        self.heats.iter().position(Option::is_none).unwrap_or(3)
    }
    pub fn total(&self) -> u16 {
        self.heats
            .iter()
            .flatten()
            .fold(0u16, |sum, h| sum.saturating_add(h.frags))
    }
    pub fn live_total(&self, frags: i16) -> u16 {
        let previous = if self.stage() == 3 { 0 } else { self.total() };
        previous.saturating_add(frags.max(0) as u16)
    }
    pub fn next_map(&self) -> ArenaId {
        ArenaId::ALL[self.stage() % 3]
    }
    pub fn rules(&self) -> Rules {
        let i = self.stage() % 3;
        Rules {
            map: self.next_map(),
            difficulty: [0, 1, 1][i],
            bots: FIELD[i],
            ..Default::default()
        }
    }
    pub fn finish(&mut self, map: ArenaId, finish: Finish) {
        if self.next_map() == map {
            if self.stage() == 3 {
                self.heats = [None; 3];
            }
            let i = self.stage();
            self.heats[i] = Some(finish);
            if i == 2 {
                self.best = Some(self.total().max(self.best.unwrap_or(0)));
            }
        }
    }
    pub fn next_target(&self) -> String {
        Self::target(self.total())
    }
    pub fn target(total: u16) -> String {
        for (goal, medal) in [(3, "bronze"), (8, "silver"), (15, "gold")] {
            if total < goal {
                let left = goal - total;
                return format!(
                    "{left} more {} for {medal}",
                    if left == 1 { "frag" } else { "frags" }
                );
            }
        }
        "Gold secured".into()
    }
    pub fn medal(&self) -> &'static str {
        match self.total() {
            15.. => "Gold",
            8.. => "Silver",
            3.. => "Bronze",
            _ => "Finisher",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn all_heats_survive_a_restart_and_keep_the_personal_best() {
        let mut cup = Cup::default();
        for (i, frags) in [4, 6, 5].into_iter().enumerate() {
            assert_eq!(cup.rules().map, ArenaId::ALL[i]);
            assert_eq!(cup.rules().bots, FIELD[i]);
            cup.finish(
                cup.next_map(),
                Finish {
                    frags,
                    peak_tenths: 60,
                    standing: None,
                },
            );
            cup = serde_json::from_slice(&serde_json::to_vec(&cup).unwrap()).unwrap();
        }
        assert_eq!((cup.best, cup.medal()), (Some(15), "Gold"));
        // Opening and abandoning a new series leaves the last completed card available.
        assert_eq!(cup.rules().map, ArenaId::Coop);
        assert_eq!(cup.stage(), 3);
        assert_eq!(cup.live_total(2), 2);
        assert_eq!(cup.total(), 15);
        for _ in 0..3 {
            cup.finish(
                cup.next_map(),
                Finish {
                    frags: 1,
                    peak_tenths: 40,
                    standing: None,
                },
            );
        }
        assert_eq!(
            (cup.total(), cup.best, cup.medal()),
            (3, Some(15), "Bronze")
        );
    }

    // Drive the ordinary player seat through the real solo authority. This
    // checks that each heat offers combat before its shorter clock expires.
    #[test]
    fn a_moving_rider_can_score_in_the_solo_cup() -> peck_session::Result<()> {
        use peck_session::{authority::*, *};
        let mut cup = Cup::default();
        for seed in [19, 142, 318] {
            let rules = cup.rules();
            let mut game = Game::new(rules, seed);
            game.on_event(
                Time::at_tick(1, HZ)?,
                Event::Joined(Player {
                    id: PlayerId(1),
                    identity: None,
                    metadata: vec![],
                }),
            )?;
            let mut contacts = 0;
            let mut peak = 0.0f32;
            for tick in 1..=HEAT_TICKS {
                let s = game.snapshot(1).unwrap();
                let target = s.others.iter().find(|r| r.hp > 0);
                let direction = if let Some(r) = target {
                    contacts += 1;
                    r.position() + Vec3::Y * 1.1 - s.own.eye()
                } else {
                    let angle = tick as f32 * 0.0008;
                    (Vec3::new(angle.cos() * 19., 0., angle.sin() * 43.) - s.own.pos).with_y(0.)
                };
                let i = Input {
                    seq: tick,
                    view: tick - 1,
                    yaw: (direction.x.atan2(direction.z) * 10430.378) as i32 as i16,
                    pitch: (direction.y.atan2(direction.x.hypot(direction.z)) * 20860.75) as i16,
                    forward: 127,
                    side: if target.is_some() { 56 } else { 0 },
                    buttons: if target.is_some() { FIRE } else { 0 },
                    ..Default::default()
                };
                let now = Time::at_tick(u64::from(tick), HZ)?;
                game.on_event(
                    now,
                    Event::Message {
                        player: PlayerId(1),
                        delivery: Delivery::Lossy,
                        bytes: encode(&Inputs {
                            version: VERSION,
                            received: tick - 1,
                            frames: [i; 4],
                        }),
                    },
                )?;
                game.tick(now)?;
                peak = peak.max(s.own.speed());
                if game.outcome().is_some() {
                    break;
                }
            }
            let frags = game.rider(1).unwrap().score.max(0) as u16;
            println!(
                "{:?}: {} bots, {} visible-opponent ticks, {} player frags, {:.1} m/s peak",
                rules.map, rules.bots, contacts, frags, peak
            );
            assert!(contacts > 60 && game.shots.iter().sum::<u32>() > 0);
            let finish = Finish::from_game(&game, 1, peak).unwrap();
            assert_eq!(finish.frags, frags);
            let standing = finish.standing.unwrap();
            assert_eq!(standing.field, rules.bots + 1);
            assert!((1..=standing.field).contains(&standing.place));
            cup.finish(rules.map, finish);
        }
        assert!(cup.total() >= 3);
        assert_eq!(cup.best, Some(cup.total()));
        Ok(())
    }
}
