//! A solo cup is three timed exhibitions on the standard offline authority.
//! Only completed heats enter the rider's programme. Three cups form a ladder:
//! each opens when the one before it has earned bronze, and each medal tier
//! earned for the first time unlocks a new named colourway.
use peck_session::{ArenaId, Game, Rules};
use serde::{Deserialize, Serialize};

pub const LINES: [&str; 3] = [
    "Run the high bank. Fire as you come off the bend.",
    "Take the rock span for the Zap Cannon.",
    "Cut through the hangars for a close-range shotgun.",
];
pub const TIERS: [&str; 3] = ["Bronze", "Silver", "Gold"];

/// Everything that distinguishes one cup from another. Bot skill uses the
/// existing per-match `Rules::difficulty` (0 rookie, 1 club, 2 pro), so a heat
/// has one skill level for its whole field.
pub struct CupDef {
    pub name: &'static str,
    pub arenas: [ArenaId; 3],
    pub bots: [u8; 3],
    pub difficulty: [u8; 3],
    pub heat_secs: u32,
    /// Frags for bronze, silver and gold.
    pub bars: [u16; 3],
}
pub const CUPS: [CupDef; 3] = [
    // The original cup, unchanged.
    CupDef {
        name: "Salt Flats Cup",
        arenas: ArenaId::ORIGINAL,
        bots: [5, 5, 7],
        difficulty: [0, 1, 1],
        heat_secs: 90,
        bars: [3, 8, 15],
    },
    // 315 s of riding against club then pro fields. Bars rise a little faster
    // than ride time: 4/10/18 against 3/8/15.
    CupDef {
        name: "Red Rock Classic",
        arenas: [ArenaId::RedGorge, ArenaId::Thornwatch, ArenaId::Coop],
        bots: [7, 9, 7],
        difficulty: [1, 1, 2],
        heat_secs: 105,
        bars: [4, 10, 18],
    },
    // 360 s against pro fields of 9 to 11. Bronze stays modest because it
    // gates nothing further; the difficulty sits in silver and gold.
    CupDef {
        name: "Thornwatch Crown",
        arenas: [ArenaId::Thornwatch, ArenaId::Coop, ArenaId::RedGorge],
        bots: [9, 10, 11],
        difficulty: [2, 2, 2],
        heat_secs: 120,
        bars: [5, 12, 22],
    },
];
pub fn def(id: usize) -> &'static CupDef {
    &CUPS[id.min(CUPS.len() - 1)]
}
impl CupDef {
    pub fn heat_ticks(&self) -> u32 {
        self.heat_secs * 60
    }
    pub fn rules(&self, stage: usize) -> Rules {
        let i = stage % 3;
        Rules {
            map: self.arenas[i],
            difficulty: self.difficulty[i],
            bots: self.bots[i],
            ..Default::default()
        }
    }
    pub fn skill(&self, heat: usize) -> &'static str {
        ["rookie", "club", "pro"][usize::from(self.difficulty[heat % 3].min(2))]
    }
    /// How many tiers a cup total reaches, 0 to 3.
    pub fn tiers(&self, total: u16) -> usize {
        self.bars.iter().filter(|&&bar| total >= bar).count()
    }
    pub fn medal(&self, total: u16) -> &'static str {
        match self.tiers(total) {
            0 => "Finisher",
            n => TIERS[n - 1],
        }
    }
    /// Bronze pace once `done` heats (1 to 3) are complete: a straight line
    /// to the bronze bar, rounded up.
    pub fn pace(&self, done: usize) -> u16 {
        (u32::from(self.bars[0]) * done.min(3) as u32).div_ceil(3) as u16
    }
    /// Pace for medal `tier` (0 bronze, 1 silver, 2 gold) once `done` heats
    /// are complete, on the same straight line as [`Self::pace`].
    pub fn tier_pace(&self, tier: usize, done: usize) -> u16 {
        (u32::from(self.bars[tier.min(2)]) * done.min(3) as u32).div_ceil(3) as u16
    }
    pub fn target(&self, total: u16) -> String {
        for (bar, medal) in self.bars.into_iter().zip(["bronze", "silver", "gold"]) {
            if total < bar {
                let left = bar - total;
                return format!(
                    "{left} more {} for {medal}",
                    if left == 1 { "frag" } else { "frags" }
                );
            }
        }
        "Gold secured".into()
    }
    pub fn bars_line(&self) -> String {
        format!(
            "Bronze   {}        Silver   {}        Gold   {}",
            self.bars[0], self.bars[1], self.bars[2]
        )
    }
    pub fn summary(&self) -> String {
        format!(
            "Bronze at {} frags, silver at {}, gold at {}",
            self.bars[0], self.bars[1], self.bars[2]
        )
    }
    pub fn field_label(&self, heat: usize) -> String {
        format!("{} {} bots", self.bots[heat % 3], self.skill(heat))
    }
}

/// A named colourway: plumage and tack paint applied through the garage's
/// existing custom-colour slots. The 31 riders, three breeds, the preset
/// swatches and the race kit are all still available from the start.
pub struct Reward {
    pub name: &'static str,
    pub plumage: [u8; 3],
    pub tack: [u8; 3],
}
/// Index is `cup * 3 + tier`.
pub const REWARDS: [Reward; 9] = [
    Reward {
        name: "Salt Crust",
        plumage: [226, 214, 190],
        tack: [150, 96, 62],
    },
    Reward {
        name: "Mirage Silver",
        plumage: [178, 190, 200],
        tack: [56, 92, 128],
    },
    Reward {
        name: "Champion Gold",
        plumage: [231, 183, 60],
        tack: [48, 49, 46],
    },
    Reward {
        name: "Rust Canyon",
        plumage: [176, 84, 52],
        tack: [244, 225, 179],
    },
    Reward {
        name: "Red Rock Dusk",
        plumage: [132, 58, 76],
        tack: [226, 150, 70],
    },
    Reward {
        name: "Classic Crimson",
        plumage: [190, 32, 44],
        tack: [255, 214, 102],
    },
    Reward {
        name: "Watchtower Slate",
        plumage: [78, 92, 110],
        tack: [116, 202, 170],
    },
    Reward {
        name: "Beacon Teal",
        plumage: [38, 150, 150],
        tack: [240, 240, 230],
    },
    Reward {
        name: "Crown Violet",
        plumage: [96, 52, 140],
        tack: [236, 196, 72],
    },
];
pub fn reward_label(index: usize) -> String {
    format!("{} {}", def(index / 3).name, TIERS[index % 3])
}
pub fn reward_names(mask: u16) -> Vec<&'static str> {
    (0..REWARDS.len())
        .filter(|i| mask >> i & 1 == 1)
        .map(|i| REWARDS[i].name)
        .collect()
}

/// Ladder state beyond the original Salt Flats Cup, which stays in `Settings::cup`
/// so older profiles and tools that read it keep working.
#[derive(Clone, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct Ladder {
    pub later: [Cup; 2],
    /// The cup shown in the programme.
    pub pick: u8,
    /// Rewards the rider has looked at in the garage, a bit per reward.
    pub seen: u16,
}

/// A cup opens once the one before it has earned bronze. The first is always open.
pub fn unlocked(cups: [&Cup; 3], id: usize) -> bool {
    id == 0 || (id < 3 && cups[id - 1].tier_count(def(id - 1)) >= 1)
}
/// Rewards held, as a bit per `cup * 3 + tier`. Derived from each cup's best
/// completed total, so a reward can neither be granted twice nor lost.
pub fn earned(cups: [&Cup; 3]) -> u16 {
    let mut mask = 0;
    for (id, cup) in cups.into_iter().enumerate() {
        for tier in 0..cup.tier_count(def(id)) {
            mask |= 1 << (id * 3 + tier);
        }
    }
    mask
}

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
    /// The most frags each heat has been credited for in this run of the Cup,
    /// kept when a heat is retried so that its frags earn XP once.
    pub credited: [u16; 3],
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
    pub fn next_map(&self, def: &CupDef) -> ArenaId {
        def.arenas[self.stage() % 3]
    }
    pub fn rules(&self, def: &CupDef) -> Rules {
        def.rules(self.stage())
    }
    /// Record a completed heat. Returns the frags that are new to the rider's
    /// progression: those beyond what this heat was already credited for, so
    /// retrying a heat does not pay its frags again.
    pub fn finish(&mut self, def: &CupDef, map: ArenaId, finish: Finish) -> u16 {
        if self.next_map(def) != map {
            return finish.frags;
        }
        if self.stage() == 3 {
            self.heats = [None; 3];
            self.credited = [0; 3];
        }
        let i = self.stage();
        let fresh = finish.frags.saturating_sub(self.credited[i]);
        self.credited[i] = self.credited[i].max(finish.frags);
        self.heats[i] = Some(finish);
        if i == 2 {
            self.best = Some(self.total().max(self.best.unwrap_or(0)));
        }
        fresh
    }
    /// Forget the latest completed heat so it can be ridden again. The total
    /// falls back to what it was before that heat; the best Cup is untouched.
    pub fn retry_last(&mut self) -> bool {
        match self.stage() {
            0 => false,
            stage => {
                // Older profiles stored the heat but had no credit ledger.
                let i = stage - 1;
                if let Some(heat) = self.heats[i].take() {
                    self.credited[i] = self.credited[i].max(heat.frags);
                }
                true
            }
        }
    }
    /// Is the running total under the bronze pace after the latest heat?
    pub fn behind_pace(&self, def: &CupDef) -> bool {
        let stage = self.stage();
        stage > 0 && self.total() < def.pace(stage)
    }
    pub fn next_target(&self, def: &CupDef) -> String {
        def.target(self.total())
    }
    pub fn medal(&self, def: &CupDef) -> &'static str {
        def.medal(self.total())
    }
    /// Tiers reached by the best completed run.
    pub fn tier_count(&self, def: &CupDef) -> usize {
        self.best.map_or(0, |best| def.tiers(best))
    }
    /// Older saves finished a cup without recording its best.
    pub fn repair(&mut self) {
        if self.stage() == 3 && self.best.is_none() {
            self.best = Some(self.total());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn done(frags: u16) -> Finish {
        Finish {
            frags,
            peak_tenths: 60,
            standing: None,
        }
    }
    fn ride(cup: &mut Cup, id: usize, frags: [u16; 3]) {
        for f in frags {
            cup.finish(def(id), cup.next_map(def(id)), done(f));
        }
    }

    #[test]
    fn all_heats_survive_a_restart_and_keep_the_personal_best() {
        let def = def(0);
        let mut cup = Cup::default();
        for (i, frags) in [4, 6, 5].into_iter().enumerate() {
            assert_eq!(cup.rules(def).map, ArenaId::ORIGINAL[i]);
            assert_eq!(cup.rules(def).bots, [5, 5, 7][i]);
            cup.finish(def, cup.next_map(def), done(frags));
            cup = serde_json::from_slice(&serde_json::to_vec(&cup).unwrap()).unwrap();
        }
        assert_eq!((cup.best, cup.medal(def)), (Some(15), "Gold"));
        // Opening and abandoning a new series leaves the last completed card available.
        assert_eq!(cup.rules(def).map, ArenaId::Coop);
        assert_eq!(cup.stage(), 3);
        assert_eq!(cup.live_total(2), 2);
        assert_eq!(cup.total(), 15);
        ride(&mut cup, 0, [1, 1, 1]);
        assert_eq!(
            (cup.total(), cup.best, cup.medal(def)),
            (3, Some(15), "Bronze")
        );
    }

    #[test]
    fn the_original_cup_keeps_its_rules() {
        let def = def(0);
        assert_eq!(def.bars, [3, 8, 15]);
        assert_eq!(def.heat_ticks(), 90 * 60);
        assert_eq!(def.arenas, ArenaId::ORIGINAL);
        assert_eq!(def.bots, [5, 5, 7]);
        assert_eq!(def.difficulty, [0, 1, 1]);
    }

    #[test]
    fn every_cup_is_a_valid_escalating_field() {
        for id in 0..3 {
            let d = def(id);
            assert!(d.bars[0] < d.bars[1] && d.bars[1] < d.bars[2]);
            let mut arenas = d.arenas;
            arenas.sort_by_key(|a| *a as u8);
            assert_eq!(arenas, ArenaId::ORIGINAL);
            for heat in 0..3 {
                let rules = d.rules(heat);
                assert!(rules.difficulty <= 2);
                assert!((1..=15).contains(&rules.bots));
                assert_eq!(rules.map, d.arenas[heat]);
            }
            assert!(d.difficulty.windows(2).all(|w| w[0] <= w[1]));
            assert!(d.pace(3) == d.bars[0] && d.pace(1) >= 1);
            if id > 0 {
                let before = def(id - 1);
                assert!(d.bars[0] > before.bars[0] && d.bars[2] > before.bars[2]);
                assert!(d.heat_secs >= before.heat_secs);
            }
        }
        assert_ne!(def(1).arenas, def(0).arenas);
        assert_ne!(def(2).arenas, def(1).arenas);
        assert_eq!(def(2).heat_secs, 120);
    }

    #[test]
    fn a_cup_opens_only_after_the_previous_one_earns_bronze() {
        let mut cups = [Cup::default(), Cup::default(), Cup::default()];
        let open =
            |cups: &[Cup; 3]| [0, 1, 2].map(|id| unlocked([&cups[0], &cups[1], &cups[2]], id));
        assert_eq!(open(&cups), [true, false, false]);
        // Two frags is a finisher's card, not bronze.
        ride(&mut cups[0], 0, [1, 1, 0]);
        assert_eq!(open(&cups), [true, false, false]);
        // An unfinished run does not count, however many frags it has.
        let mut half = Cup::default();
        half.finish(def(0), ArenaId::Coop, done(9));
        assert_eq!(half.best, None);
        cups[0] = half;
        assert_eq!(open(&cups), [true, false, false]);
        ride(&mut cups[0], 0, [1, 1, 1]);
        assert_eq!(open(&cups), [true, true, false]);
        // Crown needs bronze in the Classic (4 frags), not in Salt Flats.
        ride(&mut cups[1], 1, [1, 1, 1]);
        assert_eq!(open(&cups), [true, true, false]);
        ride(&mut cups[1], 1, [2, 1, 1]);
        assert_eq!(open(&cups), [true, true, true]);
        // A later weak run never closes a cup again.
        ride(&mut cups[0], 0, [0, 0, 0]);
        assert_eq!(cups[0].total(), 0);
        assert_eq!(open(&cups), [true, true, true]);
    }

    #[test]
    fn retry_heat_restores_the_total_from_before_it() {
        let d = def(1);
        let mut cup = Cup::default();
        assert!(!cup.retry_last(), "nothing to retry before a heat");
        cup.finish(d, cup.next_map(d), done(2));
        cup.finish(d, cup.next_map(d), done(0));
        assert_eq!((cup.stage(), cup.total()), (2, 2));
        assert!(cup.retry_last());
        assert_eq!((cup.stage(), cup.total()), (1, 2));
        assert_eq!(
            cup.next_map(d),
            d.arenas[1],
            "the same heat is ridden again"
        );
        assert_eq!(cup.rules(d), d.rules(1));
        assert_eq!(cup.live_total(3), 5);
        cup.finish(d, cup.next_map(d), done(4));
        assert_eq!(cup.total(), 6);
        // Retrying the final heat keeps the earlier two and the best Cup.
        cup.finish(d, cup.next_map(d), done(1));
        assert_eq!((cup.total(), cup.best), (7, Some(7)));
        assert!(cup.retry_last());
        assert_eq!((cup.stage(), cup.total(), cup.best), (2, 6, Some(7)));
        cup.finish(d, cup.next_map(d), done(9));
        assert_eq!((cup.total(), cup.best), (15, Some(15)));
    }

    #[test]
    fn bronze_pace_is_a_straight_line_to_the_bronze_bar() {
        let d = def(0);
        assert_eq!([d.pace(1), d.pace(2), d.pace(3)], [1, 2, 3]);
        let d = def(1);
        assert_eq!([d.pace(1), d.pace(2), d.pace(3)], [2, 3, 4]);
        let d = def(2);
        assert_eq!([d.pace(1), d.pace(2), d.pace(3)], [2, 4, 5]);
        let d = def(0);
        let mut cup = Cup::default();
        assert!(!cup.behind_pace(d));
        cup.finish(d, cup.next_map(d), done(0));
        assert!(cup.behind_pace(d));
        assert!(cup.retry_last());
        cup.finish(d, cup.next_map(d), done(1));
        assert!(!cup.behind_pace(d));
        cup.finish(d, cup.next_map(d), done(0));
        assert!(cup.behind_pace(d));
        cup.finish(d, cup.next_map(d), done(5));
        assert!(!cup.behind_pace(d));
    }

    #[test]
    fn each_tier_grants_its_reward_once_per_cup() {
        let mut cups = [Cup::default(), Cup::default(), Cup::default()];
        let held = |cups: &[Cup; 3]| earned([&cups[0], &cups[1], &cups[2]]);
        assert_eq!(held(&cups), 0);
        // Bronze only.
        ride(&mut cups[0], 0, [1, 1, 1]);
        assert_eq!(held(&cups), 0b001);
        // Repeating the same medal grants nothing new.
        ride(&mut cups[0], 0, [1, 1, 1]);
        assert_eq!(held(&cups), 0b001);
        // Silver adds exactly one reward.
        ride(&mut cups[0], 0, [3, 3, 2]);
        assert_eq!(held(&cups), 0b011);
        // A worse run takes nothing away.
        ride(&mut cups[0], 0, [0, 0, 0]);
        assert_eq!(held(&cups), 0b011);
        // Gold on a first Classic run passes every bar below it too.
        ride(&mut cups[1], 1, [6, 6, 6]);
        assert_eq!(held(&cups), 0b111_011);
        assert_eq!(held(&cups).count_ones(), 5);
        // Gold in the Crown completes all nine.
        ride(&mut cups[0], 0, [5, 5, 5]);
        ride(&mut cups[2], 2, [8, 8, 8]);
        assert_eq!(held(&cups), 0x1FF);
        // Every reward is distinct data.
        for (i, a) in REWARDS.iter().enumerate() {
            for b in &REWARDS[i + 1..] {
                assert!(a.name != b.name && (a.plumage, a.tack) != (b.plumage, b.tack));
            }
        }
        assert_eq!(reward_names(0b101).len(), 2);
    }

    #[test]
    fn the_banner_set_is_what_a_run_added_to_what_was_held() {
        let mut cups = [Cup::default(), Cup::default(), Cup::default()];
        ride(&mut cups[0], 0, [1, 1, 1]);
        let before = earned([&cups[0], &cups[1], &cups[2]]);
        ride(&mut cups[0], 0, [5, 5, 5]);
        let added = earned([&cups[0], &cups[1], &cups[2]]) & !before;
        assert_eq!(reward_names(added), ["Mirage Silver", "Champion Gold"]);
        let again = earned([&cups[0], &cups[1], &cups[2]]);
        ride(&mut cups[0], 0, [5, 5, 5]);
        assert_eq!(earned([&cups[0], &cups[1], &cups[2]]) & !again, 0);
    }

    // Drive the ordinary player seat through the real solo authority. This
    // checks that each heat offers combat before its shorter clock expires.
    #[test]
    fn a_moving_rider_can_score_in_the_solo_cup() -> peck_session::Result<()> {
        use peck_session::{authority::*, *};
        let mut cup = Cup::default();
        let def = def(0);
        for seed in [19, 142, 318] {
            let rules = cup.rules(def);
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
            for tick in 1..=def.heat_ticks() {
                let s = game.snapshot(1).unwrap();
                let target = s.others.iter().find(|r| r.hp > 0);
                let direction = if let Some(r) = target {
                    contacts += 1;
                    r.position() + Vec3::Y * 1.1 - s.own.eye()
                } else if let Some(at) = s
                    .spotted
                    .iter()
                    .map(|spot| unpack([spot.xz[0], 0, spot.xz[1]]))
                    .min_by(|a, b| {
                        a.distance_squared(s.own.pos)
                            .total_cmp(&b.distance_squared(s.own.pos))
                    })
                {
                    // Ride toward the nearest rival out of sight, as a player
                    // reading the map would, rather than circling into a wall.
                    (at - s.own.pos).with_y(0.)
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
            cup.finish(def, rules.map, finish);
        }
        assert!(cup.total() >= 3);
        assert_eq!(cup.best, Some(cup.total()));
        Ok(())
    }
}
