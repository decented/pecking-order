//! Rider progression: XP, levels, titles and weekly challenges. Everything
//! here lives on the client and is derived from signals the client reliably
//! has: the final standings, the kill records (and the medals computed from
//! them), the rider's own speed, the arena and the mode.
//!
//! # XP
//!
//! XP is paid once when a match or Cup heat completes (skirmish free-for-all,
//! Team Frag, a Cup heat or a LAN match). Leaving a match early pays nothing.
//! The courses pay too, on a smaller scale: see [Courses](#courses).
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
//! Each scoring knock-off pays as one frag under Nobody dies, including
//! Furthest Run. Metres and cake points only determine the result.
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
//! earns a prestige badge. Every level from 2 to 50 pays a reward: the
//! levels between titles pay colourways, rider plates and stage lights
//! ([`crate::level_rewards`]).
//!
//! # Weekly challenges
//!
//! Three challenges from [`POOL`] are active at a time, chosen from the ISO
//! week (UTC) by [`selection`]. Progress is saved with the profile and resets
//! when the week changes. Each pays its XP once.
//!
//! # Courses
//!
//! The Gallop Gallery, the Gorge Run, The Narrows, the Daily gorge, the
//! firing range and the movement course each pay when a run ends
//! ([`CourseSummary`], [`Progress::award_course`]):
//!
//! | Source | XP |
//! |---|---|
//! | Reaching the finish | +60 |
//! | A clean run (no crash, no prospector hit) | +40 |
//! | Beating your ghost (or your best time on the range and the lap) | +50 |
//! | The first Daily gorge clear of the UTC day | +100 |
//!
//! Courses pay at most [`COURSE_DAY_CAP`] a UTC day, so arena matches stay
//! the main source. Course challenges pay their own reward on top.
//! At most one of the week's three challenges is a course challenge, and
//! about two weeks in five have one.
//!
//! # Older profiles
//!
//! A profile saved before this existed is granted `matches * 100 + frags * 25
//! + wins * 150` XP once, capped at the level-15 threshold.
use crate::cup::Standing;
use peck_session::gallery::{Level, RunTwist};
use peck_session::{ArenaId, CakeView, GalleryView, KillRecord, Medal, ScoreEntry, Twists, Weapon};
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
/// Course runs: reaching the finish, a clean run, beating your ghost or
/// best, and the first Daily gorge clear of the day.
pub const COURSE_FINISH_XP: u32 = 60;
pub const COURSE_CLEAN_XP: u32 = 40;
pub const COURSE_BEST_XP: u32 = 50;
pub const DAILY_XP: u32 = 100;
/// The most the courses pay in one UTC day.
pub const COURSE_DAY_CAP: u32 = 300;
/// The challenge pool generation: 2 added the course challenges.
const POOL_VERSION: u8 = 2;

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
    /// Reach the finish of a course run: any course (the firing range and
    /// the movement course included), or this one.
    CourseClears(Option<ArenaId>),
    /// Clear the Daily gorge: once a day counts.
    DailyGorge,
    /// Beat your ghost on a course.
    BeatGhost,
    /// Clear the firing range in under this many seconds.
    RangeUnder(u16),
}
impl Rule {
    /// Advanced by course runs, not matches.
    #[cfg(test)]
    pub const fn course(self) -> bool {
        matches!(
            self,
            Self::CourseClears(_) | Self::DailyGorge | Self::BeatGhost | Self::RangeUnder(_)
        )
    }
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
/// The arena challenges come first, [`ARENA`] of them: that length stays
/// coprime to 3 (and to [`STRIDE`]) so that the weekly selection visits
/// every one. The course challenges follow.
pub const POOL: [Challenge; ARENA + COURSE] = [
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
        "Win a match on Glacier Pipe",
        1,
        150,
        Rule::WinOn(ArenaId::Glacier),
    ),
    challenge(
        "Win a match on The Flyover",
        1,
        150,
        Rule::WinOn(ArenaId::Flyover),
    ),
    challenge(
        "Win a match on The Coop",
        1,
        150,
        Rule::WinOn(ArenaId::CoopOval),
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
    // The course challenges: at most one a week.
    challenge("Clear 5 course runs", 5, 150, Rule::CourseClears(None)),
    challenge("Ride the Daily gorge on 3 days", 3, 200, Rule::DailyGorge),
    challenge("Beat your ghost twice", 2, 150, Rule::BeatGhost),
    challenge(
        "Clear The Narrows twice",
        2,
        150,
        Rule::CourseClears(Some(ArenaId::Narrows)),
    ),
    challenge(
        "Clear the firing range in 60 s",
        1,
        125,
        Rule::RangeUnder(60),
    ),
];
/// The arena challenges, first in [`POOL`].
pub const ARENA: usize = 22;
/// The course challenges, last in [`POOL`].
pub const COURSE: usize = 5;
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
/// selection steps through the whole pool as weeks pass. Two weeks in five
/// the third is a course challenge, never more than one, so the arena
/// still leads.
pub fn selection(week: Week) -> [usize; ACTIVE] {
    let count = (week / 100) as usize * 53 + (week % 100) as usize;
    let mut picks = std::array::from_fn(|k| ((count * ACTIVE + k) * STRIDE) % ARENA);
    if let Some(course) = course_pick(count) {
        picks[ACTIVE - 1] = ARENA + course;
    }
    picks
}
/// The course challenge of a week, by its count: two weeks in five, in turn.
fn course_pick(count: usize) -> Option<usize> {
    matches!(count % 5, 0 | 2).then(|| (count / 5 * 2 + count % 5 / 2) % COURSE)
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

/// The rules a match was played under, as the service record files it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum PlayMode {
    /// The standard rules.
    #[default]
    SpeedKills,
    /// Free-for-all with house rules on.
    HouseRules,
    TeamFrag,
    Cake,
    CupHeat,
}
impl PlayMode {
    pub const ALL: [Self; 5] = [
        Self::SpeedKills,
        Self::HouseRules,
        Self::TeamFrag,
        Self::Cake,
        Self::CupHeat,
    ];
    pub fn label(self) -> &'static str {
        match self {
            Self::SpeedKills => "Speed kills",
            Self::HouseRules => "House rules",
            Self::TeamFrag => "Team Frag",
            Self::Cake => "King of the Cake",
            Self::CupHeat => "Cup heat",
        }
    }
}

/// The wire field is named `frags` even when it holds metres.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum ScoreUnit {
    #[default]
    Frags,
    KnockOffs,
    Metres,
    CakePoints,
}

impl ScoreUnit {
    pub fn for_twists(twists: Twists) -> Self {
        if twists.furthest_run() {
            Self::Metres
        } else if twists.nobody_dies() {
            Self::KnockOffs
        } else {
            Self::Frags
        }
    }

    pub fn label(self, singular: bool) -> &'static str {
        match (self, singular) {
            (Self::Frags, true) => "frag",
            (Self::Frags, false) => "frags",
            (Self::KnockOffs, true) => "knock-off",
            (Self::KnockOffs, false) => "knock-offs",
            (Self::Metres, true) => "metre",
            (Self::Metres, false) => "metres",
            (Self::CakePoints, true) => "cake point",
            (Self::CakePoints, false) => "cake points",
        }
    }
}

/// What a finished match gives the progression, from the client's own view
/// of it. While the match runs, a [`MatchSummary::live`] one previews the
/// week's challenges.
#[derive(Clone, Debug, Default)]
pub struct MatchSummary {
    pub arena: ArenaId,
    pub mode: PlayMode,
    /// Still being ridden: only what the kill log and the speed say so far
    /// counts (frags, medals, weapons, speed), never a result.
    pub live: bool,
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
    /// Personal score shown on the result card. Cake ranks by exact held ticks.
    pub score: u32,
    pub unit: ScoreUnit,
    /// Eligible eliminations, before any Cup retry deduction.
    pub frags: u32,
    /// The weapon of each of the rider's frags, in order.
    pub frag_weapons: Vec<Weapon>,
    pub medals: Vec<(Medal, u32)>,
    pub peak_speed: f32,
    /// Times the rider was fragged, and the most frags in one life.
    pub deaths: u32,
    pub best_streak: u32,
    /// The character of each rider who fragged this one, in order.
    pub killed_by: Vec<u8>,
}
impl MatchSummary {
    /// Standard match fixtures. Production callers must supply the active rules.
    #[cfg(test)]
    pub fn new(
        arena: ArenaId,
        me: u64,
        scores: &[ScoreEntry],
        records: &[KillRecord],
        peak_speed: f32,
    ) -> Option<Self> {
        Self::from_standings(
            arena,
            me,
            scores,
            records,
            peak_speed,
            Twists::STANDARD,
            None,
        )
    }

    pub fn from_view(
        view: &peck_session::ClientView,
        peak: f32,
        cake: Option<&CakeView>,
    ) -> Option<Self> {
        let frame = view.latest.as_ref()?;
        let scores: Vec<_> = view.scores.values().copied().collect();
        Self::from_standings(
            frame.arena.map,
            frame.id,
            &scores,
            view.kills.records(),
            peak,
            frame.twists,
            cake.or(frame.cake.as_ref()),
        )
    }

    pub fn from_game(
        game: &peck_session::Game,
        me: u64,
        records: &[KillRecord],
        peak: f32,
    ) -> Option<Self> {
        let scores: Vec<_> = game.scores().collect();
        Self::from_standings(
            game.arena(),
            me,
            &scores,
            records,
            peak,
            game.twists(),
            game.cake_view().as_ref(),
        )
    }

    /// Interpret the same standings for live challenges, settlement and playback.
    pub fn from_standings(
        arena: ArenaId,
        me: u64,
        scores: &[ScoreEntry],
        records: &[KillRecord],
        peak_speed: f32,
        twists: Twists,
        cake: Option<&CakeView>,
    ) -> Option<Self> {
        let own = scores.iter().find(|row| row.id == me)?;
        let mut standing = Standing::in_field(me, own.frags, scores.iter().copied());
        let raw = own.frags.max(0) as u32;
        let mut score = raw;
        let mut unit = ScoreUnit::for_twists(twists);
        let (mode, won) = match (own.team(), cake) {
            (Some(team), _) => {
                let (mint, copper) = peck_session::team_totals(scores.iter().copied());
                let (mine, theirs) = match team {
                    peck_session::Team::Mint => (mint, copper),
                    peck_session::Team::Copper => (copper, mint),
                };
                (PlayMode::TeamFrag, mine > theirs)
            }
            (None, Some(cake)) => {
                let ticks = cake.held_by(me);
                standing.place = 1 + cake.held.iter().filter(|(_, t)| *t > ticks).count() as u8;
                standing.tied = cake.held.iter().any(|&(id, t)| id != me && t == ticks);
                score = cake.points(me);
                unit = ScoreUnit::CakePoints;
                (PlayMode::Cake, standing.won())
            }
            (None, None) if twists.standard() => (PlayMode::SpeedKills, standing.won()),
            (None, None) => (PlayMode::HouseRules, standing.won()),
        };
        let (mut streak, mut best_streak, mut deaths) = (0, 0, 0);
        let mut killed_by = Vec::new();
        let mut frag_weapons = Vec::new();
        for r in records.iter().filter(|r| r.is_frag()) {
            if r.killer == me && r.victim != me {
                frag_weapons.push(r.weapon);
                streak += 1;
                best_streak = best_streak.max(streak);
            }
            if r.victim == me {
                deaths += 1;
                streak = 0;
                if r.killer != me {
                    killed_by.push(r.killer_rider);
                }
            }
        }
        Some(Self {
            arena,
            mode,
            live: false,
            cup_heat: false,
            silver_pace: false,
            credited: 0,
            team_match: mode == PlayMode::TeamFrag,
            tied: standing.tied,
            place: standing.place,
            field: standing.field,
            won,
            score,
            unit,
            // Furthest Run awards one frag per scoring knock-off in the log.
            // Other modes already count eliminations in the standings (even Cake).
            frags: if unit == ScoreUnit::Metres {
                frag_weapons.len() as u32
            } else {
                raw
            },
            frag_weapons,
            medals: peck_session::medal_tally(&peck_session::medals(records, me)),
            peak_speed,
            deaths,
            best_streak,
            killed_by,
        })
    }
    /// The same, for a match still being ridden.
    pub fn live(mut self) -> Self {
        self.live = true;
        self
    }
    /// Mark this as a Cup heat. `credited` is what [`crate::cup::Cup::finish`]
    /// had already counted for it.
    pub fn heat(mut self, silver_pace: bool, fresh_frags: u32) -> Self {
        self.cup_heat = true;
        self.mode = PlayMode::CupHeat;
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

/// Which course a run was on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Course {
    /// The Gallop Gallery, the Gorge Run or The Narrows (the Daily gorge is
    /// one of the gorges).
    Run(ArenaId),
    /// The firing range.
    Range,
    /// The movement course's lap.
    #[default]
    Lap,
}
impl Course {
    pub fn title(self) -> &'static str {
        match self {
            Self::Run(map) => map.title(),
            Self::Range => "Firing range",
            Self::Lap => "Movement course",
        }
    }
}

/// What a finished course run gives the progression.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CourseSummary {
    pub course: Course,
    pub level: Level,
    pub twist: RunTwist,
    /// Points on a course run; nothing on the range and the lap.
    pub score: i32,
    /// The run's time.
    pub seconds: f32,
    /// The run reached the finish (the range: every target down).
    pub finished: bool,
    /// Reached the finish with no crash and no prospector hit.
    pub clean: bool,
    /// Beat your ghost here (the range and the lap: your best time).
    pub beat_best: bool,
    /// This was today's Daily gorge.
    pub daily: bool,
    /// The run's medal, on a course run that has them.
    pub medal: Option<peck_session::gallery::Medal>,
}
impl CourseSummary {
    /// A finished course run. `beat_best`: it beat an earlier ghost here;
    /// `daily`: it was today's Daily gorge.
    pub fn run(g: &GalleryView, beat_best: bool, daily: bool) -> Self {
        let finished = g.cleared();
        Self {
            course: Course::Run(g.map),
            level: g.setup.level,
            twist: g.setup.twist,
            score: g.score(),
            seconds: g.elapsed(),
            finished,
            clean: finished && g.stats.crashes == 0 && g.stats.innocents == 0,
            beat_best: finished && beat_best,
            daily,
            medal: g.medal(),
        }
    }
    /// The firing range cleared in `ticks`, beating `previous` (0: none yet).
    pub fn range(ticks: u32, previous: u32) -> Self {
        Self {
            course: Course::Range,
            seconds: ticks as f32 / peck_session::HZ as f32,
            finished: true,
            beat_best: previous > 0 && ticks < previous,
            ..Self::default()
        }
    }
    /// A lap of the movement course in `ticks`, beating `previous` (0: none).
    pub fn lap(ticks: u32, previous: u32) -> Self {
        Self {
            course: Course::Lap,
            seconds: ticks as f32 / peck_session::HZ as f32,
            finished: true,
            beat_best: previous > 0 && ticks < previous,
            ..Self::default()
        }
    }
}

/// Where a course run's XP came from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CourseBreakdown {
    pub finish: u32,
    pub clean: u32,
    pub best: u32,
    pub daily: u32,
    /// What the day's cap held back.
    pub capped: u32,
    /// The first Daily gorge clear of the day, paid or capped.
    pub first_daily: bool,
    /// Whether this beat a ghost or a best time.
    pub range_or_lap: bool,
}
impl CourseBreakdown {
    /// XP before the day's cap.
    pub fn earned(&self) -> u32 {
        self.finish + self.clean + self.best + self.daily
    }
    pub fn total(&self) -> u32 {
        self.earned() - self.capped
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
    /// A course run's XP, in place of a match's.
    pub course: Option<CourseBreakdown>,
    pub challenge_xp: u32,
    pub xp_before: u32,
    pub xp_after: u32,
    /// Titles unlocked by this match, as indices into [`TITLES`].
    pub new_titles: Vec<usize>,
    /// Every level reward this match crossed, titles among them, lowest
    /// level first.
    pub new_rewards: Vec<crate::level_rewards::LevelReward>,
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
    /// The card's lines: what paid, and how much (less than nothing: what
    /// the day's course cap held back).
    pub fn items(&self) -> Vec<(String, i64)> {
        let mut items: Vec<(String, i64)> = Vec::new();
        let mut push = |label: String, xp: u32| items.push((label, i64::from(xp)));
        if let Some(c) = &self.course {
            if c.finish > 0 {
                push("Run complete".into(), c.finish);
            }
            if c.clean > 0 {
                push("Clean run".into(), c.clean);
            }
            if c.best > 0 {
                let label = if c.range_or_lap {
                    "Personal best"
                } else {
                    "Beat your ghost"
                };
                push(label.into(), c.best);
            }
            if c.daily > 0 {
                push("Daily gorge".into(), c.daily);
            }
        } else {
            let b = &self.breakdown;
            push("Match complete".into(), b.complete);
            if b.frag_count > 0 {
                push(format!("Frags ×{}", b.frag_count), b.frags);
            }
            if b.medal_count > 0 {
                push(format!("Medals ×{}", b.medal_count), b.medals);
            }
            if b.placing > 0 {
                push(b.placing_label.to_owned(), b.placing);
            }
        }
        if self.challenge_xp > 0 {
            push("Challenges".into(), self.challenge_xp);
        }
        if let Some(c) = self.course.filter(|c| c.capped > 0) {
            items.push(("Day's course cap".into(), -i64::from(c.capped)));
        }
        items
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
    /// The challenge pool the slots were saved against: before 2, the third
    /// slot was never a course challenge.
    pub pool: u8,
    /// The UTC day (days since 1970) the course XP below was paid on.
    pub course_day: u64,
    pub course_xp: u32,
    /// The last UTC day the Daily gorge paid its first clear, plus one
    /// (0: never).
    pub daily_paid: u64,
    /// The rider plate chosen, an index into
    /// [`crate::level_rewards::PLATES`]. `None`: the plain card.
    pub plate: Option<u8>,
    /// The garage stage light chosen, an index into
    /// [`crate::level_rewards::LIGHTS`]. `None`: paddock daylight.
    pub light: Option<u8>,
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
        } else if self.pool < POOL_VERSION {
            // Saved by a build whose third slot was always an arena
            // challenge: a course challenge there starts afresh.
            if selection(week)[ACTIVE - 1] >= ARENA {
                self.slots[ACTIVE - 1] = Slot::default();
            }
        }
        self.pool = POOL_VERSION;
    }
    /// Slot `i` as it stands in `week`.
    fn slot(&self, week: Week, i: usize) -> Slot {
        let stale = self.pool < POOL_VERSION && i == ACTIVE - 1 && selection(week)[i] >= ARENA;
        if self.week == week && !stale {
            self.slots[i]
        } else {
            Slot::default()
        }
    }
    /// This week's challenges. A week that has not been entered yet shows no
    /// progress; nothing is changed.
    pub fn challenges(&self, now: u64) -> [ChallengeView; ACTIVE] {
        let week = iso_week(now);
        let picks = selection(week);
        std::array::from_fn(|i| {
            let def = &POOL[picks[i]];
            let slot = self.slot(week, i);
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
    /// The rider plate worn, if one is chosen and open at this level.
    pub fn worn_plate(&self) -> Option<usize> {
        use crate::level_rewards::{Kind, PLATES, open};
        self.plate
            .map(usize::from)
            .filter(|&i| i < PLATES.len() && open(Kind::Plate, i, self.level()))
    }
    /// The stage light chosen, if one is and it is open at this level.
    pub fn worn_light(&self) -> Option<usize> {
        use crate::level_rewards::{Kind, LIGHTS, open};
        self.light
            .map(usize::from)
            .filter(|&i| i < LIGHTS.len() && open(Kind::Light, i, self.level()))
    }
    /// Use plate `index` (`None`: the plain card). Locked plates are refused.
    pub fn choose_plate(&mut self, index: Option<usize>) {
        use crate::level_rewards::{Kind, PLATES, open};
        match index {
            None => self.plate = None,
            Some(i) if i < PLATES.len() && open(Kind::Plate, i, self.level()) => {
                self.plate = Some(i as u8)
            }
            Some(_) => {}
        }
    }
    /// Use stage light `index` (`None`: daylight). Locked lights are refused.
    pub fn choose_light(&mut self, index: Option<usize>) {
        use crate::level_rewards::{Kind, LIGHTS, open};
        match index {
            None => self.light = None,
            Some(i) if i < LIGHTS.len() && open(Kind::Light, i, self.level()) => {
                self.light = Some(i as u8)
            }
            Some(_) => {}
        }
    }

    /// The week's challenges as they would stand if the match so far
    /// (`s`, usually [`MatchSummary::live`]) were awarded now. Nothing is
    /// changed: [`Progress::award`] stays the only writer.
    pub fn preview(&self, s: &MatchSummary, now: u64) -> [ChallengeView; ACTIVE] {
        let mut copy = self.clone();
        copy.award(s, now);
        copy.challenges(now)
    }

    /// Pay the XP for a completed match and advance the week's challenges.
    pub fn award(&mut self, s: &MatchSummary, now: u64) -> Report {
        self.version = self.version.max(VERSION);
        self.sync(now);
        let breakdown = Breakdown::for_match(s);
        let xp_before = self.xp;
        let (notes, challenge_xp) = self.advance(|rule, slot| gain(rule, s, slot));
        self.xp = self
            .xp
            .saturating_add(breakdown.total())
            .saturating_add(challenge_xp);
        let new_titles = (titles_open(level_of(xp_before))..titles_open(self.level())).collect();
        let new_rewards = crate::level_rewards::crossed(level_of(xp_before), self.level());
        Report {
            breakdown,
            course: None,
            challenge_xp,
            xp_before,
            xp_after: self.xp,
            new_titles,
            new_rewards,
            notes,
        }
    }

    /// Pay the XP for a finished course run, up to the day's cap, and
    /// advance the week's course challenge.
    pub fn award_course(&mut self, c: &CourseSummary, now: u64) -> Report {
        self.version = self.version.max(VERSION);
        self.sync(now);
        let day = now / 86_400;
        if self.course_day != day {
            self.course_day = day;
            self.course_xp = 0;
        }
        let mut b = CourseBreakdown {
            range_or_lap: matches!(c.course, Course::Range | Course::Lap),
            ..Default::default()
        };
        if c.finished {
            b.finish = COURSE_FINISH_XP;
            if c.clean {
                b.clean = COURSE_CLEAN_XP;
            }
            if c.beat_best {
                b.best = COURSE_BEST_XP;
            }
            if c.daily && self.daily_paid != day + 1 {
                self.daily_paid = day + 1;
                b.daily = DAILY_XP;
                b.first_daily = true;
            }
        }
        let room = COURSE_DAY_CAP.saturating_sub(self.course_xp);
        b.capped = b.earned().saturating_sub(room);
        self.course_xp += b.total();
        let xp_before = self.xp;
        let (notes, challenge_xp) = self.advance(|rule, _| course_gain(rule, c, &b));
        self.xp = self
            .xp
            .saturating_add(b.total())
            .saturating_add(challenge_xp);
        let new_titles = (titles_open(level_of(xp_before))..titles_open(self.level())).collect();
        let new_rewards = crate::level_rewards::crossed(level_of(xp_before), self.level());
        Report {
            breakdown: Breakdown::default(),
            course: Some(b),
            challenge_xp,
            xp_before,
            xp_after: self.xp,
            new_titles,
            new_rewards,
            notes,
        }
    }

    /// Move each of the week's unpaid challenges by `gain`, and pay those
    /// completed. Returns the notes and the challenge XP.
    fn advance(&mut self, gain: impl Fn(Rule, &mut Slot) -> u32) -> (Vec<ChallengeNote>, u32) {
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
            let gain = gain(def.rule, slot);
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
        (notes, challenge_xp)
    }
}

/// What moved between two views of the week's challenges, such as before
/// and after [`Progress::preview`]: a note for each that rose or finished.
pub fn changes(
    before: &[ChallengeView; ACTIVE],
    after: &[ChallengeView; ACTIVE],
) -> Vec<ChallengeNote> {
    before
        .iter()
        .zip(after)
        .filter(|(b, a)| b.def.name == a.def.name && !b.done)
        .filter(|(b, a)| a.progress > b.progress || a.done)
        .map(|(b, a)| ChallengeNote {
            name: a.def.name,
            gained: a.progress.saturating_sub(b.progress),
            progress: a.progress,
            goal: a.def.goal,
            xp: a.def.xp,
            completed: a.done,
        })
        .collect()
}

/// How far one course run moves a challenge.
fn course_gain(rule: Rule, c: &CourseSummary, b: &CourseBreakdown) -> u32 {
    match rule {
        Rule::CourseClears(only) => {
            u32::from(c.finished && only.is_none_or(|map| c.course == Course::Run(map)))
        }
        Rule::DailyGorge => u32::from(b.first_daily),
        Rule::BeatGhost => u32::from(c.beat_best && matches!(c.course, Course::Run(_))),
        Rule::RangeUnder(seconds) => {
            u32::from(c.course == Course::Range && c.finished && c.seconds < f32::from(seconds))
        }
        _ => 0,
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
    // A result only counts once the match is over.
    let result = !s.live;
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
        Rule::Matches => u32::from(result),
        Rule::Wins => u32::from(result && outside_cup && s.won),
        Rule::TeamWins => u32::from(result && outside_cup && s.team_match && s.won),
        Rule::WinOn(arena) => u32::from(result && outside_cup && s.won && s.arena == arena),
        Rule::TopThree => {
            u32::from(result && outside_cup && !s.team_match && s.place <= 3 && s.place < s.field)
        }
        Rule::Speed(metres) => u32::from(s.peak_speed >= f32::from(metres)),
        Rule::SilverHeat => u32::from(result && s.cup_heat && s.silver_pace),
        Rule::Heats => u32::from(result && s.cup_heat),
        Rule::CourseClears(_) | Rule::DailyGorge | Rule::BeatGhost | Rule::RangeUnder(_) => 0,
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
            place,
            field,
            won: place == 1,
            frags,
            frag_weapons: vec![Weapon::Laser; frags as usize],
            ..Default::default()
        }
    }
    #[test]
    fn a_new_week_starts_every_challenge_afresh_and_keeps_the_xp() {
        let now = 1_700_000_000;
        let next = now + 7 * 86_400;
        let mut progress = Progress::default();
        progress.sync(now);
        progress.xp = 500;
        progress.slots[0].progress = 1;
        progress.slots[0].paid = true;
        assert!(progress.challenges(now)[0].done);
        // Only looking at the next week changes nothing.
        let ahead = progress.challenges(next);
        assert!(ahead.iter().all(|c| !c.done && c.progress == 0));
        assert!(progress.challenges(now)[0].done);
        progress.sync(next);
        assert_eq!(progress.week, iso_week(next));
        assert!(progress.challenges(next).iter().all(|c| !c.done));
        assert!(progress.slots.iter().all(|s| !s.paid && s.progress == 0));
        assert_eq!(progress.xp, 500);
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
    fn distance_wins_without_paying_for_metres_even_after_reload() {
        let now = week_with(pool_index("Frag 30 riders"));
        let mut settings = crate::ui::Settings::default();
        settings.migrate();
        let slot = slot_of(&settings.progress, now, pool_index("Frag 30 riders"));
        let table = scores(3100, &[2900, 2500, 2000, 1700, 800, 600, 200]);
        let result = MatchSummary::from_standings(
            ArenaId::Coop,
            ME,
            &table,
            &[],
            0.,
            Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
            None,
        )
        .unwrap();
        assert_eq!((result.place, result.field, result.won), (1, 8, true));
        assert_eq!((result.score, result.unit), (3100, ScoreUnit::Metres));
        assert_eq!(result.frags, 0);
        let live = result.clone().live();
        assert_eq!(settings.progress.preview(&live, now)[slot].progress, 0);
        let settled = crate::settlement::finish(&mut settings, &result, false, now);
        assert_eq!(settled.report.breakdown.frags, 0);
        assert_eq!(settled.report.breakdown.placing, WIN_XP);
        let card = crate::replay_files::ReplayMeta {
            result: Some(crate::replay_files::ReplayResult::from_summary(&result)),
            ..Default::default()
        };
        assert_eq!(card.result_line(), "1st of 8  ·  3100 m");

        let dir = std::env::temp_dir().join(format!("peck-metres-{}", std::process::id()));
        crate::profile::save(&dir, &settings).unwrap();
        let (saved, warning) = crate::profile::load(&dir);
        std::fs::remove_dir_all(dir).unwrap();
        assert!(warning.is_empty());
        assert_eq!((saved.matches, saved.wins, saved.frags), (1, 1, 0));
        assert_eq!(saved.progress.xp, settled.report.xp_after);
        assert_eq!(saved.progress.challenges(now)[slot].progress, 0);
        let tally = saved.career.mode(PlayMode::HouseRules);
        assert_eq!((tally.played, tally.won, tally.frags), (1, 1, 0));
        assert_eq!(saved.career.most_frags, 0);
    }

    #[test]
    fn only_scoring_knock_offs_pay_in_a_distance_race() {
        let hit = record(1, 30, Weapon::Laser, 0, 0, 0);
        let records = [
            hit,
            KillRecord {
                seq: 2,
                flags: kill_flags::UNSEAT,
                ..hit
            },
            KillRecord {
                seq: 3,
                killer: OTHER,
                victim: ME,
                ..hit
            },
        ];
        let table = scores(3100, &[3100, 2000]);
        let result = MatchSummary::from_standings(
            ArenaId::Coop,
            ME,
            &table,
            &records,
            0.,
            Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
            None,
        )
        .unwrap();
        assert!(result.tied && !result.won);
        assert_eq!(result.frag_weapons, [Weapon::Laser]);
        let now = week_with(pool_index("Frag 30 riders"));
        let mut settings = crate::ui::Settings::default();
        let slot = slot_of(&settings.progress, now, pool_index("Frag 30 riders"));
        let live = result.clone().live();
        assert_eq!(settings.progress.preview(&live, now)[slot].progress, 1);
        let settled = crate::settlement::finish(&mut settings, &result, false, now);
        assert_eq!(settled.report.breakdown.frags, 25);
        assert_eq!(settings.progress.challenges(now)[slot].progress, 1);
        assert_eq!(settings.frags, 1);
        assert_eq!(settings.career.total().frags, 1);
        assert_eq!(settings.career.weapon(Weapon::Laser), 1);
        assert_eq!(settings.career.most_frags, 1);
    }

    #[test]
    fn the_ride_score_still_pays_even_without_a_log() {
        let result = MatchSummary::new(ArenaId::Coop, ME, &scores(7, &[6]), &[], 0.).unwrap();
        let mut settings = crate::ui::Settings::default();
        let settled = crate::settlement::finish(&mut settings, &result, true, 0);
        assert_eq!((result.score, result.unit), (7, ScoreUnit::Frags));
        assert_eq!(settled.report.breakdown.frags, 175);
        assert!(settled.next_ride.is_some());
        assert_eq!((settings.frags, settings.career.total().frags), (7, 7));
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
        for week in 0..400u64 {
            let t = start + week * 604_800;
            let picks = selection(iso_week(t));
            // Any moment of the week gives the same three.
            assert_eq!(picks, selection(iso_week(t + 5 * 86_400)));
            assert_eq!(picks, selection(iso_week(t)));
            assert!(picks.iter().all(|&i| i < POOL.len()));
            assert!(picks[0] != picks[1] && picks[1] != picks[2] && picks[0] != picks[2]);
            assert_ne!(Some(picks), previous, "the next week changes");
            previous = Some(picks);
            if week < 60 {
                picks.iter().for_each(|&i| seen[i] = true);
            }
        }
        assert!(
            seen.iter().all(|s| *s),
            "the pool rotates through every challenge"
        );
    }

    /// Over a year, no week has two course challenges, and at least 30% of
    /// weeks have one.
    #[test]
    fn a_week_has_at_most_one_course_challenge() {
        assert!(POOL[..ARENA].iter().all(|c| !c.rule.course()));
        assert!(POOL[ARENA..].iter().all(|c| c.rule.course()));
        assert!((4..=5).contains(&COURSE));
        for start in [1_735_516_800u64, 1_798_675_200, 1_700_000_000] {
            let mut with_one = 0;
            for week in 0..52u64 {
                let picks = selection(iso_week(start + week * 604_800));
                let courses = picks.iter().filter(|&&i| POOL[i].rule.course()).count();
                assert!(courses <= 1, "week {week}: {picks:?}");
                with_one += usize::from(courses == 1);
            }
            assert!(with_one * 10 >= 52 * 3, "{with_one} of 52 weeks");
        }
        // This week (2026-W50) keeps the three arena challenges it had.
        let w50 = selection(202_650);
        assert!(w50.iter().all(|&i| i < ARENA), "{w50:?}");
    }

    fn narrows(clean: bool, beat_best: bool, daily: bool) -> CourseSummary {
        CourseSummary {
            course: Course::Run(ArenaId::Narrows),
            level: Level::Club,
            twist: RunTwist::None,
            score: 4200,
            seconds: 92.,
            finished: true,
            clean,
            beat_best,
            daily,
            medal: None,
        }
    }

    /// A clean Narrows run at level 2 (Club) that beats the ghost pays 150:
    /// 60 for the finish, 40 for clean, 50 for the ghost.
    #[test]
    fn a_clean_narrows_run_that_beats_the_ghost_pays_150() {
        // A week with no course challenge, so only the run pays.
        let now = (0..60u64)
            .map(|w| 1_700_000_000 + w * 604_800)
            .find(|&t| selection(iso_week(t)).iter().all(|&i| i < ARENA))
            .unwrap();
        let mut p = Progress::default();
        let report = p.award_course(&narrows(true, true, false), now);
        assert_eq!(report.gain(), 150);
        assert_eq!(p.xp, 150);
        let c = report.course.unwrap();
        assert_eq!(
            (c.finish, c.clean, c.best, c.daily, c.capped),
            (60, 40, 50, 0, 0)
        );
        assert_eq!(
            report.items(),
            vec![
                ("Run complete".to_owned(), 60),
                ("Clean run".to_owned(), 40),
                ("Beat your ghost".to_owned(), 50),
            ]
        );
        // A run that doesn't reach the finish pays nothing.
        let mut blocked = narrows(true, true, false);
        blocked.finished = false;
        assert_eq!(p.award_course(&blocked, now).gain(), 0);
        // The range and the lap pay their finish and a new best.
        let range = CourseSummary::range(1800, 2400);
        assert!(range.beat_best && range.finished);
        assert_eq!(p.award_course(&range, now).gain(), 110);
        assert!(!CourseSummary::lap(3000, 0).beat_best);
    }

    /// The Daily gorge pays its +100 once per UTC day; the courses pay at
    /// most 300 a day, and the cap resets the next day.
    #[test]
    fn the_daily_pays_once_a_day_and_courses_cap_at_300() {
        let monday = 1_735_516_800; // 2024-12-30 00:00 UTC
        let now = (0..60u64)
            .map(|w| monday + w * 604_800)
            .find(|&t| selection(iso_week(t)).iter().all(|&i| i < ARENA))
            .unwrap();
        let mut p = Progress::default();
        // Finish only + daily: 160.
        let first = p.award_course(&narrows(false, false, true), now + 3600);
        assert_eq!(first.gain(), 160);
        assert!(first.course.unwrap().first_daily);
        // The same day again: no daily bonus, 60, then the cap holds at 300.
        let again = p.award_course(&narrows(false, false, true), now + 7200);
        assert_eq!(again.course.unwrap().daily, 0);
        assert_eq!(again.gain(), 60);
        let third = p.award_course(&narrows(true, true, false), now + 9000);
        assert_eq!(third.gain(), 80, "150 earned, 80 left under the cap");
        assert_eq!(third.course.unwrap().capped, 70);
        assert!(
            third
                .items()
                .contains(&("Day's course cap".to_owned(), -70))
        );
        assert_eq!(
            p.award_course(&narrows(true, true, false), now + 9500)
                .gain(),
            0
        );
        assert_eq!(p.course_xp, COURSE_DAY_CAP);
        assert_eq!(p.xp, 300);
        // The next UTC day: the daily pays again and the cap is fresh.
        let next = p.award_course(&narrows(false, false, true), now + 86_400 + 60);
        assert_eq!(next.gain(), 160);
        // Arena matches are not capped by it.
        let before = p.xp;
        p.award(&summary(8, 8, 0), now + 86_400 + 120);
        assert_eq!(p.xp - before, 100);
    }

    /// The course challenges move with course runs, never with matches,
    /// and a match never moves them.
    #[test]
    fn course_challenges_follow_course_runs() {
        let run = |name: &str, c: &CourseSummary| {
            let index = pool_index(name);
            let now = week_with(index);
            let mut p = Progress::default();
            p.award(&summary(1, 4, 5), now);
            let slot = slot_of(&p, now, index);
            assert_eq!(p.slots[slot].progress, 0, "a match moved {name}");
            p.award_course(c, now);
            p.slots[slot].progress
        };
        assert_eq!(run("Clear 5 course runs", &narrows(false, false, false)), 1);
        assert_eq!(
            run("Clear 5 course runs", &CourseSummary::range(4000, 0)),
            1
        );
        assert_eq!(
            run("Clear The Narrows twice", &narrows(false, false, false)),
            1
        );
        let mut gorge = narrows(false, false, false);
        gorge.course = Course::Run(ArenaId::GorgeRun);
        assert_eq!(run("Clear The Narrows twice", &gorge), 0);
        assert_eq!(
            run(
                "Ride the Daily gorge on 3 days",
                &narrows(false, false, true)
            ),
            1
        );
        assert_eq!(
            run(
                "Ride the Daily gorge on 3 days",
                &narrows(false, false, false)
            ),
            0
        );
        assert_eq!(
            run("Beat your ghost twice", &narrows(false, true, false)),
            1
        );
        assert_eq!(
            run(
                "Clear the firing range in 60 s",
                &CourseSummary::range(3000, 0)
            ),
            1
        );
        assert_eq!(
            run(
                "Clear the firing range in 60 s",
                &CourseSummary::range(3700, 0)
            ),
            0
        );
    }

    /// A live match only counts what the kill log and the speed show: never
    /// a match, a win or a place.
    #[test]
    fn a_live_summary_never_counts_a_result() {
        let matches = pool_index("Complete 6 matches");
        let now = week_with(matches);
        let p = Progress::default();
        let slot = slot_of(&p, now, matches);
        let live = summary(1, 4, 3).live();
        assert_eq!(p.preview(&live, now)[slot].progress, 0);
        assert_eq!(p.preview(&summary(1, 4, 3), now)[slot].progress, 1);
    }

    /// A profile saved before the course challenges, mid-week, keeps its
    /// arena slots; a course challenge in the third slot starts afresh.
    #[test]
    fn slots_saved_before_the_course_pool_are_kept_or_cleared() {
        let course_week = (0..60u64)
            .map(|w| 1_700_000_000 + w * 604_800)
            .find(|&t| selection(iso_week(t))[ACTIVE - 1] >= ARENA)
            .unwrap();
        let week = iso_week(course_week);
        let old = Progress {
            version: 1,
            week,
            slots: [Slot {
                progress: 1,
                weapons: 0,
                paid: false,
            }; ACTIVE],
            ..Default::default()
        };
        let views = old.challenges(course_week);
        assert_eq!((views[0].progress, views[2].progress), (1, 0));
        let mut synced = old.clone();
        synced.sync(course_week);
        assert_eq!(synced.slots[0].progress, 1);
        assert_eq!(synced.slots[2], Slot::default());
        assert_eq!(synced.pool, POOL_VERSION);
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
        let gorge = pool_index("Win a match on Glacier Pipe");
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
        won.arena = ArenaId::Glacier;
        assert_eq!(run(gorge, &won), 1);
        won.arena = ArenaId::Coop;
        assert_eq!(run(gorge, &won), 0);
        won.arena = ArenaId::Glacier;
        won.place = 2;
        won.won = false;
        assert_eq!(run(gorge, &won), 0);
        // A Cup heat is not a skirmish win.
        let mut heat = summary(1, 6, 4).heat(true, 4);
        heat.arena = ArenaId::Glacier;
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
