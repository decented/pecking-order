//! Rider progression: XP, levels, titles and weekly challenges. Everything
//! here lives on the client and is derived from signals the client reliably
//! has: the final standings, the kill records (and the medals computed from
//! them), the rider's own speed, the arena and the mode.
//!
//! # XP
//!
//! XP is paid once when a match or Cup heat completes (skirmish free-for-all,
//! Team Frag, a Cup heat or a LAN match). Practice, the movement course and the
//! firing range pay nothing, and neither does leaving a match early.
//!
//! | Source | XP |
//! |---|---|
//! | Completing the match or heat | +100 |
//! | Each frag | +25 |
//! | Each medal | by type, see [`medal_xp`] (First Blood 10, Double Frag 15, Triple Frag 30, Revenge 20, Speed Demon 15, Long Shot 20, Airborne 15, Peck Finish 20, Comeback 25); a match pays at most 300 for medals |
//! | First place (free-for-all, Cup heat; a tie for first counts) | +150 |
//! | Second or third, if not last | +75 |
//! | Winning team (Team Frag) | +100 |
//! | Each completed weekly challenge | its own reward, 100 to 300 |
//!
//! Retrying a Cup heat never takes XP back. The retry is a completed heat in
//! its own right and pays its completion, placement and medal XP, but a frag
//! counts once: frags up to the most already credited for that heat in the
//! current Cup run pay no frag XP and add nothing to frag challenges (the
//! first N frags of the retry are the ones counted as already paid).
//!
//! # Levels
//!
//! Levels run from 1 to 50. Going from level `L` to `L + 1` costs
//! `850 + 50 * L` XP, so the XP needed to *reach* level `N` is
//! `(N - 1) * (850 + 25 * N)`: 900 for level 2, 17 150 for level 15, 51 100
//! for level 30 and 102 900 for level 50. A match is worth about 300 XP, so
//! early levels take 3 to 4 matches and level 30 about 8.
//!
//! Every 5 levels unlocks one of ten rider titles ([`TITLES`]). Level 50 also
//! earns a prestige badge.
//!
//! # Weekly challenges
//!
//! Three challenges from [`POOL`] are active at a time, chosen from the ISO
//! week (UTC) by [`selection`]. Progress is saved with the profile and resets
//! when the week changes. Each pays its XP once.
//!
//! # Older profiles
//!
//! A profile saved before this existed is granted `matches * 100 + frags * 25
//! + wins * 150` XP once, capped at the level-15 threshold.
use crate::cup::Standing;
use peck_session::{ArenaId, KillRecord, Medal, ScoreEntry, Weapon};
use serde::{Deserialize, Serialize};

pub const COMPLETE_XP: u32 = 100;
pub const FRAG_XP: u32 = 25;
pub const WIN_XP: u32 = 150;
pub const PODIUM_XP: u32 = 75;
pub const TEAM_WIN_XP: u32 = 100;
/// The most one match pays for medals.
pub const MEDAL_XP_CAP: u32 = 300;
/// Finishing Basic training, once per profile.
pub const TRAINING_XP: u32 = 150;
pub const MAX_LEVEL: u8 = 50;
/// What a profile's career totals are worth, per match, win and frag.
pub const MIGRATE_MATCH_XP: u64 = 100;
pub const MIGRATE_FRAG_XP: u64 = 25;
pub const MIGRATE_WIN_XP: u64 = 150;
/// Older profiles start no higher than this level.
pub const MIGRATE_LEVEL_CAP: u8 = 15;
/// The save-format generation. 0 means no XP has been set up yet.
const VERSION: u8 = 1;

pub fn medal_xp(medal: Medal) -> u32 {
    match medal {
        Medal::FirstBlood => 10,
        Medal::DoubleFrag => 15,
        Medal::TripleFrag => 30,
        Medal::Revenge => 20,
        Medal::SpeedDemon => 15,
        Medal::LongShot => 20,
        Medal::Airborne => 15,
        Medal::PeckFinish => 20,
        Medal::Comeback => 25,
        Medal::CakeThief => 20,
    }
}

/// XP from level `level` to the next.
pub const fn level_cost(level: u32) -> u32 {
    850 + 50 * level
}
/// Total XP at which `level` (1 to 50) is reached.
pub const fn xp_for_level(level: u32) -> u32 {
    if level <= 1 {
        0
    } else {
        (level - 1) * (850 + 25 * level)
    }
}
pub fn level_of(xp: u32) -> u8 {
    let mut level = 1;
    while level < MAX_LEVEL && xp >= xp_for_level(u32::from(level) + 1) {
        level += 1;
    }
    level
}
/// Level, XP into it and XP it spans. At the top the bar is full.
pub fn level_progress(xp: u32) -> (u8, u32, u32) {
    let level = level_of(xp);
    if level >= MAX_LEVEL {
        let span = level_cost(u32::from(MAX_LEVEL) - 1);
        return (level, span, span);
    }
    let floor = xp_for_level(u32::from(level));
    (level, xp - floor, level_cost(u32::from(level)))
}
/// XP an older profile is granted.
pub fn retroactive_xp(matches: u32, wins: u32, frags: u32) -> u32 {
    let total = u64::from(matches) * MIGRATE_MATCH_XP
        + u64::from(frags) * MIGRATE_FRAG_XP
        + u64::from(wins) * MIGRATE_WIN_XP;
    total.min(u64::from(xp_for_level(u32::from(MIGRATE_LEVEL_CAP)))) as u32
}

pub const TITLES: [&str; 10] = [
    "Hatchling",
    "Track Rat",
    "Dust Devil",
    "Gorge Runner",
    "Coop Marshal",
    "Thorn Warden",
    "Feather Duellist",
    "Flock Captain",
    "Roost Champion",
    "Council Legend",
];
/// The level that unlocks title `index`.
pub const fn title_level(index: usize) -> u8 {
    5 * (index as u8 + 1)
}
/// Titles open at `level`.
pub const fn titles_open(level: u8) -> usize {
    (level / 5) as usize
}
pub const fn is_prestige(level: u8) -> bool {
    level >= MAX_LEVEL
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Rule {
    /// Earn this medal.
    Medal(Medal),
    Frags,
    WeaponFrags(Weapon),
    /// Frag with this many different weapons.
    EachWeapon,
    Matches,
    Wins,
    TeamWins,
    WinOn(ArenaId),
    TopThree,
    /// Reach this ground speed, in metres per second, in one match.
    Speed(u16),
    SilverHeat,
    Heats,
}
#[derive(Clone, Copy, Debug)]
pub struct Challenge {
    pub name: &'static str,
    pub goal: u32,
    pub xp: u32,
    pub rule: Rule,
}
const fn challenge(name: &'static str, goal: u32, xp: u32, rule: Rule) -> Challenge {
    Challenge {
        name,
        goal,
        xp,
        rule,
    }
}
/// Its length stays coprime to 3 (and to [`STRIDE`]) so that the weekly
/// selection visits every challenge.
pub const POOL: [Challenge; 22] = [
    challenge("Earn 3 Long Shots", 3, 150, Rule::Medal(Medal::LongShot)),
    challenge("Win a Team Frag match", 1, 200, Rule::TeamWins),
    challenge("Reach 35 m/s", 1, 150, Rule::Speed(35)),
    challenge("Frag with each weapon", 6, 300, Rule::EachWeapon),
    challenge(
        "Finish a Cup heat with silver pace",
        1,
        200,
        Rule::SilverHeat,
    ),
    challenge(
        "Get 5 Peck Finishes",
        5,
        200,
        Rule::Medal(Medal::PeckFinish),
    ),
    challenge(
        "Win a match on Red Gorge",
        1,
        150,
        Rule::WinOn(ArenaId::RedGorge),
    ),
    challenge(
        "Win a match on Thornwatch",
        1,
        150,
        Rule::WinOn(ArenaId::Thornwatch),
    ),
    challenge(
        "Win a match on The Coop",
        1,
        150,
        Rule::WinOn(ArenaId::Coop),
    ),
    challenge("Frag 30 riders", 30, 200, Rule::Frags),
    challenge(
        "Land 3 Airborne frags",
        3,
        150,
        Rule::Medal(Medal::Airborne),
    ),
    challenge(
        "Earn 3 Speed Demons",
        3,
        150,
        Rule::Medal(Medal::SpeedDemon),
    ),
    challenge("Earn a Triple Frag", 1, 200, Rule::Medal(Medal::TripleFrag)),
    challenge("Take Revenge twice", 2, 125, Rule::Medal(Medal::Revenge)),
    challenge("Complete 6 matches", 6, 150, Rule::Matches),
    challenge("Win 3 matches", 3, 250, Rule::Wins),
    challenge(
        "Draw First Blood 3 times",
        3,
        125,
        Rule::Medal(Medal::FirstBlood),
    ),
    challenge(
        "Frag 3 riders on foot",
        3,
        150,
        Rule::Medal(Medal::Comeback),
    ),
    challenge("Finish top three in 3 matches", 3, 150, Rule::TopThree),
    challenge("Ride 3 Cup heats", 3, 150, Rule::Heats),
    challenge(
        "Get 10 Egg Launcher frags",
        10,
        150,
        Rule::WeaponFrags(Weapon::Egg),
    ),
    challenge(
        "Get 8 Seed Shotgun frags",
        8,
        150,
        Rule::WeaponFrags(Weapon::Seed),
    ),
];
/// Pool positions are visited in steps of this, so a week's three
/// challenges are not neighbours in the list.
const STRIDE: usize = 5;
pub const ACTIVE: usize = 3;
const WEAPONS: [Weapon; 6] = [
    Weapon::Laser,
    Weapon::Egg,
    Weapon::Seed,
    Weapon::Zap,
    Weapon::Peck,
    Weapon::Sling,
];

/// A week as `ISO year * 100 + ISO week`.
pub type Week = u32;

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (month + if month > 2 { -3 } else { 9 }) + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}
fn civil_year(days: i64) -> i64 {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    yoe + era * 400 + i64::from(month <= 2)
}
/// The ISO week (UTC) containing a Unix time in seconds.
pub fn iso_week(unix_secs: u64) -> Week {
    let days = (unix_secs / 86_400) as i64;
    // 1970-01-01 was a Thursday. Monday is 0.
    let weekday = (days + 3).rem_euclid(7);
    let thursday = days - weekday + 3;
    let year = civil_year(thursday);
    let week = (thursday - days_from_civil(year, 1, 1)) / 7 + 1;
    (year * 100 + week) as Week
}
/// The three challenge indices active in `week`. They are distinct, and the
/// selection steps through the whole pool as weeks pass.
pub fn selection(week: Week) -> [usize; ACTIVE] {
    let count = (week / 100) as usize * 53 + (week % 100) as usize;
    std::array::from_fn(|k| ((count * ACTIVE + k) * STRIDE) % POOL.len())
}

/// Whole days, counting today, before the week's challenges change.
pub fn days_left(unix_secs: u64) -> u64 {
    7 - (unix_secs / 86_400 + 3) % 7
}

pub fn now() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |elapsed| elapsed.as_secs())
}

/// What a finished match gives the progression, from the client's own view
/// of it.
#[derive(Clone, Debug)]
pub struct MatchSummary {
    pub arena: ArenaId,
    pub cup_heat: bool,
    /// Cup heat only: the total after this heat is at or above silver pace.
    pub silver_pace: bool,
    /// Frags already credited for this heat in the current Cup run.
    pub credited: u32,
    pub team_match: bool,
    pub tied: bool,
    pub place: u8,
    pub field: u8,
    /// Free-for-all: first, alone. Team Frag: the rider's side won.
    pub won: bool,
    pub frags: u32,
    /// The weapon of each of the rider's frags, in order.
    pub frag_weapons: Vec<Weapon>,
    pub medals: Vec<(Medal, u32)>,
    pub peak_speed: f32,
}
impl MatchSummary {
    /// The result for rider `me`. `scores` is the final standings.
    pub fn new(
        arena: ArenaId,
        me: u64,
        scores: &[ScoreEntry],
        records: &[KillRecord],
        peak_speed: f32,
    ) -> Option<Self> {
        let own = scores.iter().find(|row| row.id == me)?;
        let standing = Standing::in_field(me, own.frags, scores.iter().copied());
        let (team_match, won) = match own.team() {
            Some(team) => {
                let (mint, copper) = peck_session::team_totals(scores.iter().copied());
                let (mine, theirs) = match team {
                    peck_session::Team::Mint => (mint, copper),
                    peck_session::Team::Copper => (copper, mint),
                };
                (true, mine > theirs)
            }
            None => (false, standing.won()),
        };
        Some(Self {
            arena,
            cup_heat: false,
            silver_pace: false,
            credited: 0,
            team_match,
            tied: standing.tied,
            place: standing.place,
            field: standing.field,
            won,
            frags: u32::from(own.frags.max(0) as u16),
            frag_weapons: records
                .iter()
                .filter(|r| r.is_frag() && r.killer == me)
                .map(|r| r.weapon)
                .collect(),
            medals: peck_session::medal_tally(&peck_session::medals(records, me)),
            peak_speed,
        })
    }
    /// Mark this as a Cup heat. `credited` is what [`crate::cup::Cup::finish`]
    /// had already counted for it.
    pub fn heat(mut self, silver_pace: bool, fresh_frags: u32) -> Self {
        self.cup_heat = true;
        self.silver_pace = silver_pace;
        self.credited = self.frags.saturating_sub(fresh_frags);
        self
    }
    /// Frags that pay XP and count for challenges.
    pub fn new_frags(&self) -> u32 {
        self.frags.saturating_sub(self.credited)
    }
    fn counted_weapons(&self) -> impl Iterator<Item = Weapon> + '_ {
        self.frag_weapons
            .iter()
            .skip(self.credited as usize)
            .copied()
    }
}

/// Where a match's XP came from.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Breakdown {
    pub complete: u32,
    pub frag_count: u32,
    pub frags: u32,
    pub medal_count: u32,
    pub medals: u32,
    pub placing: u32,
    pub placing_label: &'static str,
}
impl Breakdown {
    pub fn for_match(s: &MatchSummary) -> Self {
        let frag_count = s.new_frags();
        let medal_count = s.medals.iter().map(|(_, n)| n).sum();
        let medals = s
            .medals
            .iter()
            .map(|&(medal, n)| medal_xp(medal) * n)
            .sum::<u32>()
            .min(MEDAL_XP_CAP);
        let (placing, placing_label) = if s.team_match {
            if s.won {
                (TEAM_WIN_XP, "Winning team")
            } else {
                (0, "")
            }
        } else if s.place == 1 {
            (WIN_XP, if s.tied { "Joint first" } else { "First place" })
        } else if s.place <= 3 && s.place < s.field {
            (PODIUM_XP, "Top three")
        } else {
            (0, "")
        };
        Self {
            complete: COMPLETE_XP,
            frag_count,
            frags: frag_count * FRAG_XP,
            medal_count,
            medals,
            placing,
            placing_label,
        }
    }
    pub fn total(&self) -> u32 {
        self.complete + self.frags + self.medals + self.placing
    }
}

/// Progress made on one challenge by one match.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChallengeNote {
    pub name: &'static str,
    pub gained: u32,
    pub progress: u32,
    pub goal: u32,
    pub xp: u32,
    /// Finished by this match.
    pub completed: bool,
}

/// What a match did to the rider's progression, for the results card.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Report {
    pub breakdown: Breakdown,
    pub challenge_xp: u32,
    pub xp_before: u32,
    pub xp_after: u32,
    /// Titles unlocked by this match, as indices into [`TITLES`].
    pub new_titles: Vec<usize>,
    pub notes: Vec<ChallengeNote>,
}
impl Report {
    pub fn gain(&self) -> u32 {
        self.xp_after - self.xp_before
    }
    pub fn level_before(&self) -> u8 {
        level_of(self.xp_before)
    }
    pub fn level_after(&self) -> u8 {
        level_of(self.xp_after)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Slot {
    pub progress: u32,
    /// Weapons already fragged with, for the each-weapon challenge.
    pub weapons: u8,
    pub paid: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Progress {
    /// 0 until the XP has been set up, from career totals for older profiles.
    pub version: u8,
    pub xp: u32,
    /// The title the rider chose. `None` wears the highest one unlocked.
    pub title: Option<u8>,
    pub week: Week,
    pub slots: [Slot; ACTIVE],
}

/// One active challenge with its progress.
#[derive(Clone, Copy, Debug)]
pub struct ChallengeView {
    pub def: &'static Challenge,
    pub progress: u32,
    pub done: bool,
}

impl Progress {
    pub fn level(&self) -> u8 {
        level_of(self.xp)
    }
    /// Set up XP for a profile that has none: older profiles are granted
    /// their career totals once.
    pub fn migrate(&mut self, matches: u32, wins: u32, frags: u32) {
        if self.version == 0 {
            self.xp = self.xp.max(retroactive_xp(matches, wins, frags));
            self.version = VERSION;
        }
    }
    /// Add XP that no match pays, such as finishing Basic training.
    pub fn grant(&mut self, xp: u32) {
        self.version = self.version.max(VERSION);
        self.xp = self.xp.saturating_add(xp);
    }
    fn sync(&mut self, now: u64) {
        let week = iso_week(now);
        if self.week != week {
            self.week = week;
            self.slots = Default::default();
        }
    }
    /// This week's challenges. A week that has not been entered yet shows no
    /// progress; nothing is changed.
    pub fn challenges(&self, now: u64) -> [ChallengeView; ACTIVE] {
        let week = iso_week(now);
        let picks = selection(week);
        std::array::from_fn(|i| {
            let def = &POOL[picks[i]];
            let slot = if self.week == week {
                self.slots[i]
            } else {
                Slot::default()
            };
            ChallengeView {
                def,
                progress: slot.progress.min(def.goal),
                done: slot.paid,
            }
        })
    }
    /// The title worn, as an index into [`TITLES`].
    pub fn worn_title(&self) -> Option<usize> {
        let open = titles_open(self.level());
        self.title
            .map(usize::from)
            .filter(|&index| index < open)
            .or(open.checked_sub(1))
    }
    pub fn title_name(&self) -> Option<&'static str> {
        self.worn_title().map(|index| TITLES[index])
    }
    /// Wear `index`, or go back to the highest unlocked if it is already worn
    /// by choice. Locked titles are refused.
    pub fn choose_title(&mut self, index: usize) {
        if index >= titles_open(self.level()) {
            return;
        }
        self.title = (self.title.map(usize::from) != Some(index)).then_some(index as u8);
    }

    /// Pay the XP for a completed match and advance the week's challenges.
    pub fn award(&mut self, s: &MatchSummary, now: u64) -> Report {
        self.version = self.version.max(VERSION);
        self.sync(now);
        let breakdown = Breakdown::for_match(s);
        let xp_before = self.xp;
        let picks = selection(self.week);
        let mut notes = Vec::new();
        let mut challenge_xp = 0;
        for (i, &pick) in picks.iter().enumerate() {
            let def = &POOL[pick];
            let slot = &mut self.slots[i];
            if slot.paid {
                continue;
            }
            let before = slot.progress.min(def.goal);
            let gain = gain(def.rule, s, slot);
            slot.progress = before.saturating_add(gain).min(def.goal);
            let moved = slot.progress - before;
            let completed = slot.progress >= def.goal;
            if completed {
                slot.paid = true;
                challenge_xp += def.xp;
            }
            if moved > 0 || completed {
                notes.push(ChallengeNote {
                    name: def.name,
                    gained: moved,
                    progress: slot.progress,
                    goal: def.goal,
                    xp: def.xp,
                    completed,
                });
            }
        }
        self.xp = self
            .xp
            .saturating_add(breakdown.total())
            .saturating_add(challenge_xp);
        let new_titles = (titles_open(level_of(xp_before))..titles_open(self.level())).collect();
        Report {
            breakdown,
            challenge_xp,
            xp_before,
            xp_after: self.xp,
            new_titles,
            notes,
        }
    }
}

/// How far one match moves a challenge. Weapon sets update `slot`.
fn gain(rule: Rule, s: &MatchSummary, slot: &mut Slot) -> u32 {
    let medal = |wanted: Medal| {
        s.medals
            .iter()
            .filter(|(medal, _)| *medal == wanted)
            .map(|(_, n)| n)
            .sum()
    };
    let outside_cup = !s.cup_heat;
    match rule {
        Rule::Medal(wanted) => medal(wanted),
        Rule::Frags => s.new_frags(),
        Rule::WeaponFrags(weapon) => s.counted_weapons().filter(|w| *w == weapon).count() as u32,
        Rule::EachWeapon => {
            let before = slot.weapons.count_ones();
            for weapon in s.counted_weapons() {
                if let Some(bit) = WEAPONS.iter().position(|w| *w == weapon) {
                    slot.weapons |= 1 << bit;
                }
            }
            slot.weapons.count_ones() - before
        }
        Rule::Matches => 1,
        Rule::Wins => u32::from(outside_cup && s.won),
        Rule::TeamWins => u32::from(outside_cup && s.team_match && s.won),
        Rule::WinOn(arena) => u32::from(outside_cup && s.won && s.arena == arena),
        Rule::TopThree => {
            u32::from(outside_cup && !s.team_match && s.place <= 3 && s.place < s.field)
        }
        Rule::Speed(metres) => u32::from(s.peak_speed >= f32::from(metres)),
        Rule::SilverHeat => u32::from(s.cup_heat && s.silver_pace),
        Rule::Heats => u32::from(s.cup_heat),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{KillRecord, kill_flags};

    const ME: u64 = 1;
    const OTHER: u64 = 2;

    fn summary(place: u8, field: u8, frags: u32) -> MatchSummary {
        MatchSummary {
            arena: ArenaId::Coop,
            cup_heat: false,
            silver_pace: false,
            credited: 0,
            team_match: false,
            tied: false,
            place,
            field,
            won: place == 1,
            frags,
            frag_weapons: vec![Weapon::Laser; frags as usize],
            medals: Vec::new(),
            peak_speed: 0.,
        }
    }
    /// A start time inside a week whose challenges include `index`.
    fn week_with(index: usize) -> u64 {
        (0..200u64)
            .map(|w| 1_700_000_000 + w * 604_800)
            .find(|&t| selection(iso_week(t)).contains(&index))
            .unwrap()
    }
    fn slot_of(progress: &Progress, now: u64, index: usize) -> usize {
        selection(iso_week(now))
            .iter()
            .position(|&i| i == index)
            .unwrap_or_else(|| panic!("{progress:?}"))
    }
    fn pool_index(name: &str) -> usize {
        POOL.iter().position(|c| c.name == name).unwrap()
    }
    fn record(
        seq: u32,
        tick: u32,
        weapon: Weapon,
        flags: u8,
        speed: u16,
        distance: u16,
    ) -> KillRecord {
        KillRecord {
            seq,
            tick,
            killer: ME,
            victim: OTHER,
            killer_rider: 0,
            victim_rider: 1,
            weapon,
            flags,
            speed,
            distance,
        }
    }
    fn scores(own: i16, rivals: &[i16]) -> Vec<ScoreEntry> {
        let mut rows = vec![ScoreEntry {
            id: ME,
            frags: own,
            rider: 0,
            team: 0,
        }];
        rows.extend(rivals.iter().enumerate().map(|(i, &frags)| ScoreEntry {
            id: 100 + i as u64,
            frags,
            rider: 1,
            team: 0,
        }));
        rows.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
        rows
    }

    #[test]
    fn the_xp_award_table() {
        // Completing alone pays 100, whatever the placing.
        assert_eq!(Breakdown::for_match(&summary(8, 8, 0)).total(), 100);
        // Frags pay 25 each.
        let b = Breakdown::for_match(&summary(5, 8, 4));
        assert_eq!((b.frags, b.total()), (100, 200));
        // First place 150, second and third 75, but never for last.
        assert_eq!(Breakdown::for_match(&summary(1, 8, 0)).placing, 150);
        assert_eq!(Breakdown::for_match(&summary(2, 8, 0)).placing, 75);
        assert_eq!(Breakdown::for_match(&summary(3, 8, 0)).placing, 75);
        assert_eq!(Breakdown::for_match(&summary(4, 8, 0)).placing, 0);
        assert_eq!(Breakdown::for_match(&summary(2, 2, 0)).placing, 0);
        assert_eq!(Breakdown::for_match(&summary(3, 3, 0)).placing, 0);
        let mut joint = summary(1, 8, 0);
        joint.tied = true;
        assert_eq!(Breakdown::for_match(&joint).placing_label, "Joint first");
        // Team Frag pays the winning side 100 and does not use the podium.
        let mut team = summary(1, 8, 0);
        team.team_match = true;
        assert_eq!(Breakdown::for_match(&team).placing, 100);
        team.won = false;
        team.place = 2;
        assert_eq!(Breakdown::for_match(&team).placing, 0);
        // Each medal type has its own value, and a match pays at most 300.
        let mut medalled = summary(8, 8, 0);
        medalled.medals = vec![(Medal::FirstBlood, 1), (Medal::LongShot, 2)];
        let b = Breakdown::for_match(&medalled);
        assert_eq!((b.medal_count, b.medals), (3, 10 + 40));
        medalled.medals = vec![(Medal::Comeback, 40)];
        assert_eq!(Breakdown::for_match(&medalled).medals, MEDAL_XP_CAP);
        // A full match: complete, 6 frags, a medal, first place.
        let mut full = summary(1, 8, 6);
        full.medals = vec![(Medal::DoubleFrag, 1)];
        assert_eq!(Breakdown::for_match(&full).total(), 100 + 150 + 15 + 150);
    }

    #[test]
    fn the_level_curve_is_monotonic_and_reaches_each_level_at_its_total() {
        assert_eq!(xp_for_level(1), 0);
        assert_eq!(xp_for_level(2), 900);
        assert_eq!(xp_for_level(15), 17_150);
        assert_eq!(xp_for_level(30), 29 * (850 + 750));
        assert_eq!(xp_for_level(50), 102_900);
        for level in 2..=50 {
            assert!(xp_for_level(level) > xp_for_level(level - 1));
            assert_eq!(
                xp_for_level(level) - xp_for_level(level - 1),
                level_cost(level - 1)
            );
            assert_eq!(level_of(xp_for_level(level)), level as u8);
            assert_eq!(level_of(xp_for_level(level) - 1), level as u8 - 1);
        }
        let mut last = 1;
        for xp in (0..110_000).step_by(37) {
            let level = level_of(xp);
            assert!(level >= last && level <= MAX_LEVEL);
            last = level;
        }
        assert_eq!(level_of(u32::MAX), 50);
        // About 3 to 4 matches of 300 XP early on, about 8 by level 30.
        for level in 1..=5 {
            let matches = f64::from(level_cost(level)) / 300.;
            assert!((3. ..=4.).contains(&matches), "{level}: {matches}");
        }
        let matches = f64::from(level_cost(30)) / 300.;
        assert!((7. ..=8.5).contains(&matches), "{matches}");
        // Titles: one every five levels, ten in all, prestige at 50.
        assert_eq!(titles_open(4), 0);
        assert_eq!(titles_open(5), 1);
        assert_eq!(titles_open(49), 9);
        assert_eq!(titles_open(50), 10);
        assert_eq!(TITLES.len(), 10);
        assert_eq!(title_level(9), 50);
        assert!(is_prestige(50) && !is_prestige(49));
        assert_eq!(level_progress(xp_for_level(50) + 5000).0, 50);
    }

    #[test]
    fn the_iso_week_follows_the_utc_calendar() {
        let at = |y, m, d| (days_from_civil(y, m, d) * 86_400) as u64;
        // 2021-01-03 belongs to the last week of 2020, which has 53 weeks.
        assert_eq!(iso_week(at(2021, 1, 3) + 86_399), 202_053);
        assert_eq!(iso_week(at(2021, 1, 4)), 202_101);
        // 2024-12-30 is a Monday in week 1 of 2025.
        assert_eq!(iso_week(at(2024, 12, 29) + 86_399), 202_452);
        assert_eq!(iso_week(at(2024, 12, 30)), 202_501);
        assert_eq!(iso_week(1_000_000_000), 200_136);
        assert_eq!(iso_week(at(2026, 12, 2) + 3_600), 202_649);
        // The week turns over on Monday 00:00 UTC.
        assert_eq!(iso_week(at(2026, 12, 6) + 86_399), 202_649);
        assert_eq!(iso_week(at(2026, 12, 7)), 202_650);
    }

    #[test]
    fn challenge_selection_is_deterministic_distinct_and_rotates() {
        assert!(POOL.len() >= 15);
        let mut names: Vec<_> = POOL.iter().map(|c| c.name).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), POOL.len());
        let start = 1_735_516_800; // Monday 2024-12-30, the first day of 2025-W01
        let mut seen = [false; POOL.len()];
        let mut previous = None;
        for week in 0..200u64 {
            let t = start + week * 604_800;
            let picks = selection(iso_week(t));
            // Any moment of the week gives the same three.
            assert_eq!(picks, selection(iso_week(t + 5 * 86_400)));
            assert_eq!(picks, selection(iso_week(t)));
            assert!(picks.iter().all(|&i| i < POOL.len()));
            assert!(picks[0] != picks[1] && picks[1] != picks[2] && picks[0] != picks[2]);
            assert_ne!(Some(picks), previous, "the next week changes");
            previous = Some(picks);
            if week < 30 {
                picks.iter().for_each(|&i| seen[i] = true);
            }
        }
        assert!(
            seen.iter().all(|s| *s),
            "the pool rotates through every challenge"
        );
    }

    #[test]
    fn challenge_progress_follows_kill_records_and_results() {
        let long_shots = pool_index("Earn 3 Long Shots");
        let now = week_with(long_shots);
        let slot = slot_of(&Progress::default(), now, long_shots);
        // Two long shots, a peck and a fast peck, from records.
        let records = [
            record(0, 100, Weapon::Laser, 0, 100, 460),
            record(1, 900, Weapon::Egg, kill_flags::DIRECT_EGG, 100, 500),
            record(2, 1800, Weapon::Peck, kill_flags::FAST_PECK, 100, 20),
        ];
        let table = scores(3, &[2, 1, 0]);
        let result = MatchSummary::new(ArenaId::Coop, ME, &table, &records, 20.).unwrap();
        assert_eq!((result.frags, result.place, result.field), (3, 1, 4));
        assert_eq!(
            result.frag_weapons,
            [Weapon::Laser, Weapon::Egg, Weapon::Peck]
        );
        let mut progress = Progress::default();
        let report = progress.award(&result, now);
        assert_eq!(progress.slots[slot].progress, 2);
        let note = report
            .notes
            .iter()
            .find(|n| n.name == POOL[long_shots].name);
        assert_eq!(
            note.map(|n| (n.gained, n.progress, n.completed)),
            Some((2, 2, false))
        );
        // First blood, 3 frags, 2 long shots and the first place, but no
        // completed challenge yet.
        assert_eq!(report.challenge_xp, 0);
        assert_eq!(report.gain(), report.breakdown.total());
        assert_eq!(report.xp_after, progress.xp);
        // One more long shot completes it, once, and pays its XP.
        let more = [record(0, 100, Weapon::Laser, 0, 100, 450)];
        let table = scores(1, &[2, 1, 0]);
        let result = MatchSummary::new(ArenaId::Coop, ME, &table, &more, 20.).unwrap();
        let before = progress.xp;
        let report = progress.award(&result, now);
        assert_eq!(report.challenge_xp, POOL[long_shots].xp);
        assert!(report.notes.iter().any(|n| n.completed));
        assert_eq!(
            progress.xp - before,
            report.breakdown.total() + POOL[long_shots].xp
        );
        let report = progress.award(&result, now);
        assert_eq!(report.challenge_xp, 0, "paid once");
        assert!(report.notes.iter().all(|n| n.name != POOL[long_shots].name));
        // Progress survives a save and reload within the week, and resets the next.
        let reloaded: Progress =
            serde_json::from_slice(&serde_json::to_vec(&progress).unwrap()).unwrap();
        assert_eq!(reloaded, progress);
        assert!(reloaded.challenges(now).iter().any(|c| c.done));
        assert!(
            reloaded
                .challenges(now + 604_800)
                .iter()
                .all(|c| !c.done && c.progress == 0)
        );
    }

    #[test]
    fn results_drive_the_win_speed_and_heat_challenges() {
        let gorge = pool_index("Win a match on Red Gorge");
        let team = pool_index("Win a Team Frag match");
        let speed = pool_index("Reach 35 m/s");
        let silver = pool_index("Finish a Cup heat with silver pace");
        let top3 = pool_index("Finish top three in 3 matches");
        let each = pool_index("Frag with each weapon");
        let matches = pool_index("Complete 6 matches");
        let run = |index: usize, s: &MatchSummary| {
            let now = week_with(index);
            let mut p = Progress::default();
            p.award(s, now);
            p.slots[slot_of(&p, now, index)].progress
        };
        let mut won = summary(1, 8, 5);
        won.arena = ArenaId::RedGorge;
        assert_eq!(run(gorge, &won), 1);
        won.arena = ArenaId::Coop;
        assert_eq!(run(gorge, &won), 0);
        won.arena = ArenaId::RedGorge;
        won.place = 2;
        won.won = false;
        assert_eq!(run(gorge, &won), 0);
        // A Cup heat is not a skirmish win.
        let mut heat = summary(1, 6, 4).heat(true, 4);
        heat.arena = ArenaId::RedGorge;
        assert_eq!(run(gorge, &heat), 0);
        assert_eq!(run(silver, &heat), 1);
        assert_eq!(run(silver, &summary(1, 6, 4).heat(false, 4)), 0);
        assert_eq!(run(matches, &heat), 1);
        // Team Frag.
        let mut side = summary(2, 8, 5);
        side.team_match = true;
        side.won = true;
        assert_eq!(run(team, &side), 1);
        side.won = false;
        assert_eq!(run(team, &side), 0);
        assert_eq!(run(team, &summary(1, 8, 5)), 0);
        // Peak speed in any match, and the podium excluding last place.
        let mut quick = summary(5, 8, 0);
        quick.peak_speed = 35.;
        assert_eq!(run(speed, &quick), 1);
        quick.peak_speed = 34.9;
        assert_eq!(run(speed, &quick), 0);
        assert_eq!(run(top3, &summary(3, 8, 0)), 1);
        assert_eq!(run(top3, &summary(4, 8, 0)), 0);
        assert_eq!(run(top3, &summary(2, 2, 0)), 0);
        // Each weapon accumulates across matches.
        let now = week_with(each);
        let mut p = Progress::default();
        let mut m = summary(2, 8, 3);
        m.frag_weapons = vec![Weapon::Laser, Weapon::Egg, Weapon::Laser];
        p.award(&m, now);
        m.frag_weapons = vec![
            Weapon::Egg,
            Weapon::Zap,
            Weapon::Peck,
            Weapon::Sling,
            Weapon::Seed,
        ];
        m.frags = 5;
        let report = p.award(&m, now);
        assert_eq!(p.slots[slot_of(&p, now, each)].progress, 6);
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.name == POOL[each].name && n.completed)
        );
    }

    #[test]
    fn a_retried_heat_keeps_its_xp_and_counts_its_frags_once() {
        use crate::cup::{Cup, Finish, def};
        let def = def(0);
        let finish = |frags: u16| Finish {
            frags,
            peak_tenths: 200,
            standing: None,
        };
        let mut cup = Cup::default();
        let mut progress = Progress::default();
        let now = week_with(pool_index("Frag 30 riders"));
        let frags_slot = slot_of(&progress, now, pool_index("Frag 30 riders"));
        let ride = |cup: &mut Cup, progress: &mut Progress, frags: u16| {
            let fresh = cup.finish(def, cup.next_map(def), finish(frags));
            let result = summary(1, 6, u32::from(frags)).heat(false, u32::from(fresh));
            let before = progress.xp;
            let report = progress.award(&result, now);
            (fresh, report.breakdown.frags, progress.xp - before)
        };
        // Heat 1: 5 frags, all new.
        assert_eq!(ride(&mut cup, &mut progress, 5), (5, 125, 100 + 125 + 150));
        let after_first = progress.xp;
        // Retry: the heat is cleared, the XP stays. 7 frags, 2 beyond the 5.
        assert!(cup.retry_last());
        assert_eq!(progress.xp, after_first);
        assert_eq!(cup.total(), 0);
        assert_eq!(ride(&mut cup, &mut progress, 7), (2, 50, 100 + 50 + 150));
        // A worse retry adds no frag XP, and an equal one neither.
        assert!(cup.retry_last());
        assert_eq!(ride(&mut cup, &mut progress, 3), (0, 0, 250));
        assert!(cup.retry_last());
        assert_eq!(ride(&mut cup, &mut progress, 7), (0, 0, 250));
        // The Cup total counts the heat once, and frag challenges counted 7.
        assert_eq!(cup.total(), 7);
        assert_eq!(progress.slots[frags_slot].progress, 7);
        assert!(progress.xp > after_first);
        // A new Cup run starts the credit again.
        cup.finish(def, cup.next_map(def), finish(1));
        cup.finish(def, cup.next_map(def), finish(1));
        assert_eq!(cup.stage(), 3);
        assert_eq!(cup.finish(def, cup.next_map(def), finish(4)), 4);
        assert_eq!(cup.credited, [4, 0, 0]);
    }

    #[test]
    fn the_title_worn_follows_level_and_choice() {
        let mut p = Progress::default();
        assert_eq!(p.title_name(), None);
        p.xp = xp_for_level(12);
        assert_eq!(p.title_name(), Some("Track Rat"));
        p.choose_title(5);
        assert_eq!(p.title, None, "locked titles are refused");
        p.choose_title(0);
        assert_eq!(p.title_name(), Some("Hatchling"));
        p.choose_title(0);
        assert_eq!(
            p.title_name(),
            Some("Track Rat"),
            "choosing it again goes back to the best"
        );
        p.choose_title(0);
        p.xp = xp_for_level(50);
        assert_eq!(p.title_name(), Some("Hatchling"));
        p.title = Some(9);
        assert_eq!(p.title_name(), Some("Council Legend"));
        // Levelling up reports the titles it opens.
        let mut p = Progress {
            xp: xp_for_level(5) - 10,
            ..Default::default()
        };
        let report = p.award(&summary(8, 8, 0), 1_700_000_000);
        assert_eq!(report.new_titles, [0]);
        assert_eq!((report.level_before(), report.level_after()), (4, 5));
    }

    #[test]
    fn older_profiles_are_granted_career_totals_once_and_capped_at_level_fifteen() {
        assert_eq!(retroactive_xp(0, 0, 0), 0);
        assert_eq!(retroactive_xp(9, 2, 31), 900 + 300 + 775);
        // 400 matches would be far past level 15.
        assert_eq!(retroactive_xp(400, 100, 5000), xp_for_level(15));
        assert_eq!(
            retroactive_xp(u32::MAX, u32::MAX, u32::MAX),
            xp_for_level(15)
        );
        assert_eq!(level_of(retroactive_xp(1000, 500, 20_000)), 15);
        let mut p = Progress::default();
        p.migrate(9, 2, 31);
        assert_eq!((p.version, p.xp), (1, 1975));
        p.migrate(500, 500, 500);
        assert_eq!(p.xp, 1975, "granted once");
    }
}
