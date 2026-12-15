//! The service record: a rider's career, kept in the profile and filled in
//! where the XP is paid ([`crate::progression::Progress::award`] and
//! [`crate::progression::Progress::award_course`]), from the same summaries.
//!
//! It holds matches by arena and mode, frags by weapon, every medal earned,
//! bests (speed, streak, frags in a match), the riders who fragged you most
//! across matches, and course bests. Everything is client-side: nothing here
//! is sent.
//!
//! A profile saved before the record existed is backfilled once
//! ([`Career::backfill`]): its match, win and frag counters become "earlier
//! matches" (with no arena or mode known), and its course runs and range and
//! lap bests fill the course table.
use crate::gallery_runs::Run;
use crate::progression::{Course, CourseSummary, MatchSummary, PlayMode};
use peck_session::gallery::{Level, RunTwist};
use peck_session::{ArenaId, Medal, Weapon};
use serde::{Deserialize, Serialize};

/// The save-format generation: 0 has not been backfilled yet.
const VERSION: u8 = 1;
/// The riders shown as nemeses.
pub const NEMESES: usize = 3;

/// Matches played, won, frags and deaths.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Tally {
    pub played: u32,
    pub won: u32,
    pub frags: u32,
    pub deaths: u32,
}
impl Tally {
    fn add(&mut self, other: &Tally) {
        self.played = self.played.saturating_add(other.played);
        self.won = self.won.saturating_add(other.won);
        self.frags = self.frags.saturating_add(other.frags);
        self.deaths = self.deaths.saturating_add(other.deaths);
    }
    /// Wins as a whole percentage of matches, once there are any.
    pub fn win_rate(&self) -> Option<u32> {
        (self.played > 0).then(|| (self.won * 100 + self.played / 2) / self.played)
    }
}

/// One arena under one set of rules.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ArenaRecord {
    pub arena: ArenaId,
    pub mode: PlayMode,
    #[serde(default)]
    pub tally: Tally,
}

/// The best on one course, at one level and twist.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CourseBest {
    pub course: Course,
    #[serde(default)]
    pub level: Level,
    #[serde(default)]
    pub twist: RunTwist,
    #[serde(default)]
    pub runs: u32,
    /// Runs that reached the finish.
    #[serde(default)]
    pub clears: u32,
    /// The best points of a finished run (course runs only).
    #[serde(default)]
    pub best_score: Option<i32>,
    /// The fastest finished run, in seconds.
    #[serde(default)]
    pub best_seconds: Option<f32>,
}
impl CourseBest {
    /// "Gorge Run · Club · Eggs only", "Firing range".
    pub fn label(&self) -> String {
        match self.course {
            Course::Run(map) => {
                let mut label = format!("{} · {}", map.title(), self.level.label());
                if self.twist != RunTwist::None {
                    label += &format!(" · {}", self.twist.label());
                }
                label
            }
            other => other.title().to_owned(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Career {
    /// 0 until backfilled from an older profile's counters.
    pub version: u8,
    /// Matches from before the record was kept: no arena or mode known.
    pub earlier: Tally,
    pub arenas: Vec<ArenaRecord>,
    /// Frags by weapon.
    pub weapons: Vec<(Weapon, u32)>,
    /// Medals earned, in [`Medal::ALL`] order.
    pub medals: [u32; Medal::ALL.len()],
    /// The fastest ground speed in any match, in metres per second.
    pub best_speed: f32,
    /// The most frags in one life, and in one match.
    pub best_streak: u32,
    pub most_frags: u32,
    /// Times fragged by each character, by its index in the council.
    pub killed_by: Vec<(u8, u32)>,
    pub courses: Vec<CourseBest>,
    /// Days the Daily gorge was cleared.
    pub daily_clears: u32,
}

impl Career {
    /// Bring an older profile's record up once: the counters it kept become
    /// earlier matches, and its course runs and bests fill the course table.
    pub fn backfill(
        &mut self,
        (matches, wins, frags): (u32, u32, u32),
        runs: &[Run],
        range_ticks: u32,
        lap_ticks: u32,
    ) {
        if self.version >= VERSION {
            return;
        }
        self.version = VERSION;
        self.earlier = Tally {
            played: matches,
            won: wins.min(matches),
            frags,
            deaths: 0,
        };
        for run in runs {
            let best = self.course_mut(Course::Run(run.course), run.setup.level, run.setup.twist);
            best.runs += 1;
            if run.cleared {
                best.clears += 1;
                best.best_score = Some(best.best_score.map_or(run.score, |b| b.max(run.score)));
                best.best_seconds = Some(
                    best.best_seconds
                        .map_or(run.seconds, |b| b.min(run.seconds)),
                );
            }
        }
        let hz = peck_session::HZ as f32;
        for (course, ticks) in [(Course::Range, range_ticks), (Course::Lap, lap_ticks)] {
            if ticks > 0 {
                let best = self.course_mut(course, Level::default(), RunTwist::None);
                best.runs = best.runs.max(1);
                best.clears = best.clears.max(1);
                let seconds = ticks as f32 / hz;
                best.best_seconds = Some(best.best_seconds.map_or(seconds, |b| b.min(seconds)));
            }
        }
    }

    /// Count all eligible eliminations here, including those on a Cup retry.
    /// Only progression deducts the frags already paid for that heat.
    pub fn record(&mut self, s: &MatchSummary) {
        self.version = self.version.max(VERSION);
        let at = match self
            .arenas
            .iter()
            .position(|r| r.arena == s.arena && r.mode == s.mode)
        {
            Some(at) => at,
            None => {
                self.arenas.push(ArenaRecord {
                    arena: s.arena,
                    mode: s.mode,
                    tally: Tally::default(),
                });
                self.arenas.len() - 1
            }
        };
        self.arenas[at].tally.add(&Tally {
            played: 1,
            won: u32::from(s.won),
            frags: s.frags,
            deaths: s.deaths,
        });
        for &weapon in &s.frag_weapons {
            match self.weapons.iter_mut().find(|(w, _)| *w == weapon) {
                Some((_, n)) => *n += 1,
                None => self.weapons.push((weapon, 1)),
            }
        }
        for &(medal, n) in &s.medals {
            if let Some(i) = Medal::ALL.iter().position(|m| *m == medal) {
                self.medals[i] = self.medals[i].saturating_add(n);
            }
        }
        for &rider in &s.killed_by {
            match self.killed_by.iter_mut().find(|(r, _)| *r == rider) {
                Some((_, n)) => *n += 1,
                None => self.killed_by.push((rider, 1)),
            }
        }
        if s.peak_speed.is_finite() {
            self.best_speed = self.best_speed.max(s.peak_speed);
        }
        self.best_streak = self.best_streak.max(s.best_streak);
        self.most_frags = self.most_frags.max(s.frags);
    }

    /// File a finished course run.
    pub fn record_course(&mut self, c: &CourseSummary) {
        self.version = self.version.max(VERSION);
        if c.daily && c.finished {
            self.daily_clears += 1;
        }
        let run = matches!(c.course, Course::Run(_));
        let best = self.course_mut(c.course, c.level, c.twist);
        best.runs += 1;
        if c.finished {
            best.clears += 1;
            if run {
                best.best_score = Some(best.best_score.map_or(c.score, |b| b.max(c.score)));
            }
            best.best_seconds = Some(best.best_seconds.map_or(c.seconds, |b| b.min(c.seconds)));
        }
    }

    fn course_mut(&mut self, course: Course, level: Level, twist: RunTwist) -> &mut CourseBest {
        // The range and the lap have no levels or twists.
        let (level, twist) = match course {
            Course::Run(_) => (level, twist),
            _ => (Level::default(), RunTwist::None),
        };
        let at = match self
            .courses
            .iter()
            .position(|b| b.course == course && b.level == level && b.twist == twist)
        {
            Some(at) => at,
            None => {
                self.courses.push(CourseBest {
                    course,
                    level,
                    twist,
                    runs: 0,
                    clears: 0,
                    best_score: None,
                    best_seconds: None,
                });
                self.courses.len() - 1
            }
        };
        &mut self.courses[at]
    }

    /// Every match, earlier ones included.
    pub fn total(&self) -> Tally {
        let mut total = self.earlier;
        for row in &self.arenas {
            total.add(&row.tally);
        }
        total
    }
    /// Matches on one arena, under any rules.
    pub fn arena(&self, arena: ArenaId) -> Tally {
        let mut total = Tally::default();
        for row in self.arenas.iter().filter(|r| r.arena == arena) {
            total.add(&row.tally);
        }
        total
    }
    /// Matches under one set of rules, on any arena.
    pub fn mode(&self, mode: PlayMode) -> Tally {
        let mut total = Tally::default();
        for row in self.arenas.iter().filter(|r| r.mode == mode) {
            total.add(&row.tally);
        }
        total
    }
    /// Frags with `weapon`.
    pub fn weapon(&self, weapon: Weapon) -> u32 {
        self.weapons
            .iter()
            .find(|(w, _)| *w == weapon)
            .map_or(0, |(_, n)| *n)
    }
    /// The weapon with the most frags (the earliest filed wins a tie).
    pub fn favourite_weapon(&self) -> Option<(Weapon, u32)> {
        self.weapons
            .iter()
            .copied()
            .fold(None, |best: Option<(Weapon, u32)>, w| match best {
                Some(b) if b.1 >= w.1 => Some(b),
                _ => Some(w),
            })
    }
    /// Times `medal` was earned.
    pub fn medal(&self, medal: Medal) -> u32 {
        Medal::ALL
            .iter()
            .position(|m| *m == medal)
            .map_or(0, |i| self.medals[i])
    }
    /// The characters who fragged you most, most first: at most
    /// [`NEMESES`], and only those with two or more.
    pub fn nemeses(&self) -> Vec<(u8, u32)> {
        let mut rows: Vec<_> = self
            .killed_by
            .iter()
            .copied()
            .filter(|(_, n)| *n >= 2)
            .collect();
        rows.sort_by_key(|(rider, n)| (std::cmp::Reverse(*n), *rider));
        rows.truncate(NEMESES);
        rows
    }
}

/// A well-ridden career, for page tests and captures.
#[cfg(test)]
pub fn sample() -> Career {
    let mut career = Career {
        version: VERSION,
        earlier: Tally {
            played: 9,
            won: 2,
            frags: 31,
            deaths: 0,
        },
        best_speed: 38.4,
        best_streak: 5,
        most_frags: 9,
        daily_clears: 4,
        ..Default::default()
    };
    let rows = [
        (ArenaId::Coop, PlayMode::SpeedKills, 14, 6, 61, 40),
        (ArenaId::Coop, PlayMode::TeamFrag, 3, 2, 11, 9),
        (ArenaId::RedGorge, PlayMode::SpeedKills, 9, 3, 37, 30),
        (ArenaId::RedGorge, PlayMode::CupHeat, 6, 2, 25, 18),
        (ArenaId::Thornwatch, PlayMode::SpeedKills, 5, 1, 19, 21),
        (ArenaId::Thornwatch, PlayMode::HouseRules, 2, 0, 4, 9),
    ];
    for (arena, mode, played, won, frags, deaths) in rows {
        career.arenas.push(ArenaRecord {
            arena,
            mode,
            tally: Tally {
                played,
                won,
                frags,
                deaths,
            },
        });
    }
    career.weapons = vec![
        (Weapon::Laser, 71),
        (Weapon::Egg, 34),
        (Weapon::Seed, 22),
        (Weapon::Peck, 15),
        (Weapon::Sling, 9),
        (Weapon::Zap, 6),
    ];
    career.medals = [7, 12, 3, 9, 14, 6, 0, 5, 2, 0];
    career.killed_by = vec![(3, 11), (12, 8), (7, 6), (20, 1)];
    for run in [
        CourseSummary {
            course: Course::Run(ArenaId::GorgeRun),
            level: Level::Club,
            score: 4120,
            seconds: 74.2,
            finished: true,
            ..Default::default()
        },
        CourseSummary {
            course: Course::Run(ArenaId::Narrows),
            level: Level::Pro,
            twist: RunTwist::EggsOnly,
            score: 3380,
            seconds: 96.8,
            finished: true,
            ..Default::default()
        },
        CourseSummary::range(2290, 0),
        CourseSummary::lap(3410, 0),
    ] {
        career.record_course(&run);
    }
    career
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{KillRecord, ScoreEntry, kill_flags};

    const ME: u64 = 1;

    fn rec(seq: u32, killer: u64, victim: u64, weapon: Weapon, flags: u8) -> KillRecord {
        KillRecord {
            seq,
            tick: 100 + seq * 400,
            killer,
            victim,
            killer_rider: killer as u8,
            victim_rider: victim as u8,
            weapon,
            flags,
            speed: 100,
            distance: 50,
        }
    }
    fn table(own: i16, rivals: &[(u64, i16)]) -> Vec<ScoreEntry> {
        let mut rows = vec![ScoreEntry {
            id: ME,
            frags: own,
            rider: 0,
            team: 0,
        }];
        rows.extend(rivals.iter().map(|&(id, frags)| ScoreEntry {
            id,
            frags,
            rider: id as u8,
            team: 0,
        }));
        rows.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
        rows
    }

    /// Three matches on two arenas, with two weapons and a Revenge: the
    /// per-arena, per-weapon and medal counts follow.
    #[test]
    fn three_matches_fill_the_record_by_arena_weapon_and_medal() {
        let mut career = Career::default();
        // Coop: rider 2 frags me, I take revenge with the laser, then an egg.
        let coop = [
            rec(0, 2, ME, Weapon::Laser, 0),
            rec(1, ME, 2, Weapon::Laser, 0),
            rec(2, ME, 3, Weapon::Egg, kill_flags::DIRECT_EGG),
        ];
        let s =
            MatchSummary::new(ArenaId::Coop, ME, &table(2, &[(2, 1), (3, 0)]), &coop, 31.).unwrap();
        assert_eq!(
            (s.deaths, s.best_streak, s.killed_by.clone()),
            (1, 2, vec![2])
        );
        career.record(&s);
        // Red Gorge, twice: a laser frag and a loss, then a win with 2 lasers.
        let gorge1 = [
            rec(0, ME, 2, Weapon::Laser, 0),
            rec(1, 2, ME, Weapon::Egg, 0),
        ];
        let s =
            MatchSummary::new(ArenaId::RedGorge, ME, &table(1, &[(2, 3)]), &gorge1, 28.).unwrap();
        career.record(&s);
        let gorge2 = [
            rec(0, ME, 2, Weapon::Laser, 0),
            rec(1, ME, 3, Weapon::Laser, 0),
        ];
        let s = MatchSummary::new(
            ArenaId::RedGorge,
            ME,
            &table(2, &[(2, 0), (3, 0)]),
            &gorge2,
            36.5,
        )
        .unwrap();
        career.record(&s);

        let coop = career.arena(ArenaId::Coop);
        assert_eq!(
            (coop.played, coop.won, coop.frags, coop.deaths),
            (1, 1, 2, 1)
        );
        let gorge = career.arena(ArenaId::RedGorge);
        assert_eq!(
            (gorge.played, gorge.won, gorge.frags, gorge.deaths),
            (2, 1, 3, 1)
        );
        assert_eq!(career.arena(ArenaId::Thornwatch), Tally::default());
        assert_eq!(career.mode(PlayMode::SpeedKills).played, 3);
        assert_eq!(career.total().played, 3);
        assert_eq!(career.weapon(Weapon::Laser), 4);
        assert_eq!(career.weapon(Weapon::Egg), 1);
        assert_eq!(career.favourite_weapon(), Some((Weapon::Laser, 4)));
        assert_eq!(career.medal(Medal::Revenge), 1);
        assert!(career.medal(Medal::FirstBlood) >= 1);
        assert_eq!(career.best_speed, 36.5);
        assert_eq!(career.best_streak, 2);
        assert_eq!(career.most_frags, 2);
        // Rider 2 fragged me twice: the one nemesis.
        assert_eq!(career.nemeses(), vec![(2, 2)]);
        assert_eq!(career.total().win_rate(), Some(67));
        // It survives a save and reload.
        let back: Career = serde_json::from_slice(&serde_json::to_vec(&career).unwrap()).unwrap();
        assert_eq!(back, career);
    }

    #[test]
    fn course_runs_keep_bests_by_course_level_and_twist() {
        let mut career = Career::default();
        let run = |score, seconds, finished| CourseSummary {
            course: Course::Run(ArenaId::Narrows),
            level: Level::Pro,
            twist: RunTwist::EggsOnly,
            score,
            seconds,
            finished,
            clean: finished,
            ..Default::default()
        };
        career.record_course(&run(2400, 80., true));
        career.record_course(&run(3100, 85., true));
        career.record_course(&run(9000, 20., false));
        career.record_course(&CourseSummary::range(2400, 0));
        career.record_course(&CourseSummary::range(1800, 2400));
        assert_eq!(career.courses.len(), 2);
        let narrows = career.courses[0];
        assert_eq!((narrows.runs, narrows.clears), (3, 2));
        assert_eq!(narrows.best_score, Some(3100));
        assert_eq!(narrows.best_seconds, Some(80.));
        assert_eq!(narrows.label(), "The Narrows · Pro · Eggs only");
        let range = career.courses[1];
        assert_eq!(range.best_seconds, Some(30.));
        assert_eq!(range.best_score, None);
        assert_eq!(range.label(), "Firing range");
    }

    #[test]
    fn the_coop_selection_and_results_survive_a_profile_reload() {
        use crate::ui::Settings;
        // A profile last set to the retired Coop XL comes back on the Coop
        // rebuilt for speed, which replaces it.
        let mut settings = Settings {
            map: ArenaId::CoopXl,
            ..Default::default()
        };
        settings.migrate();
        assert_eq!(settings.map, ArenaId::CoopOval);
        let summary = MatchSummary::new(settings.map, ME, &table(3, &[(2, 1)]), &[], 20.).unwrap();
        let result = crate::settlement::finish(&mut settings, &summary, true, 1_700_000_000);
        assert!(result.report.xp_after > result.report.xp_before);
        let bytes = serde_json::to_vec(&settings).unwrap();
        let mut loaded: Settings = serde_json::from_slice(&bytes).unwrap();
        loaded.migrate();
        assert_eq!(loaded.map, ArenaId::CoopOval);
        assert_eq!(loaded.progress.xp, result.report.xp_after);
        assert_eq!(loaded.career.arena(ArenaId::CoopOval).won, 1);
        assert_eq!(loaded.career.arena(ArenaId::Coop), Tally::default());
        assert_eq!(loaded.career.arena(ArenaId::CoopXl), Tally::default());
    }

    #[test]
    fn a_distance_win_preserves_large_earlier_totals() {
        use peck_session::Twists;
        let mut settings: crate::ui::Settings =
            serde_json::from_str(r#"{"matches":1000,"wins":50,"frags":77500}"#).unwrap();
        settings.migrate();
        let summary = MatchSummary::from_standings(
            ArenaId::Coop,
            ME,
            &table(3100, &[(2, 2900)]),
            &[],
            20.,
            Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
            None,
        )
        .unwrap();
        crate::settlement::finish(&mut settings, &summary, false, 1_700_000_000);
        settings.migrate();
        assert_eq!(settings.frags, 77_500);
        assert_eq!(settings.career.total().frags, 77_500);
        assert_eq!(settings.career.arena(ArenaId::Coop).frags, 0);
        assert_eq!(settings.career.mode(PlayMode::HouseRules).won, 1);
    }

    /// A profile saved before the record loads, and its counters fill it
    /// once.
    #[test]
    fn an_old_profile_loads_and_is_backfilled_once() {
        let old = r#"{"matches": 12, "wins": 4, "frags": 57, "best_range_ticks": 2700,
            "best_lap": 3000}"#;
        let mut settings: crate::ui::Settings = serde_json::from_str(old).unwrap();
        assert_eq!(settings.career, Career::default());
        settings.migrate();
        let total = settings.career.total();
        assert_eq!((total.played, total.won, total.frags), (12, 4, 57));
        assert_eq!(settings.career.earlier.played, 12);
        let range = settings
            .career
            .courses
            .iter()
            .find(|b| b.course == Course::Range)
            .unwrap();
        assert_eq!(range.best_seconds, Some(45.));
        assert!(
            settings
                .career
                .courses
                .iter()
                .any(|b| b.course == Course::Lap)
        );
        // Once: the next load leaves it be, and new matches add to it.
        settings.matches = 13;
        settings.migrate();
        assert_eq!(settings.career.total().played, 12);
        let mut fresh = Career::default();
        fresh.backfill((0, 0, 0), &[], 0, 0);
        assert_eq!(fresh.total(), Tally::default());
        assert!(fresh.courses.is_empty());
    }
}
