//! Apply a completed result to the profile. The desktop handles recording,
//! saving, audio and page transitions after settlement.
use crate::cup;
use crate::progression::{CourseSummary, MatchSummary, Report};
use crate::ui::Settings;
use peck_session::{Game, KillRecord};

pub struct Settlement {
    pub report: Report,
    pub next_ride: Option<String>,
}

pub fn finish(
    settings: &mut Settings,
    summary: &MatchSummary,
    standard_ride: bool,
    now: u64,
) -> Settlement {
    // The ramp uses the newcomer's rung before this match is counted.
    let next_ride = standard_ride.then(|| {
        let moved = settings.record_ride(summary.place, summary.field);
        settings.next_ride_line(moved)
    });
    settings.record_match(summary.won, summary.frags);
    let report = settings.progress.award(summary, now);
    settings.career.record(summary);
    Settlement { report, next_ride }
}

pub struct HeatResult {
    pub summary: MatchSummary,
    pub report: Report,
    pub rewards: u16,
}

pub fn heat(
    settings: &mut Settings,
    game: &Game,
    records: &[KillRecord],
    cup_peak: f32,
    match_peak: f32,
    now: u64,
) -> Option<HeatResult> {
    let id = settings.pick();
    let def = cup::def(id);
    let result = cup::Finish::from_game(game, 1, cup_peak)?;
    let summary = MatchSummary::from_game(game, 1, records, match_peak.max(cup_peak))?;
    let before = settings.rewards_earned();
    let fresh = settings.cup_mut(id).finish(def, summary.arena, result);
    let cup = settings.cup_at(id);
    let silver = cup.total() >= def.tier_pace(1, cup.stage());
    let summary = summary.heat(silver, u32::from(fresh));
    let report = finish(settings, &summary, false, now).report;
    Some(HeatResult {
        summary,
        report,
        rewards: settings.rewards_earned() & !before,
    })
}

pub fn course(settings: &mut Settings, run: &CourseSummary, now: u64) -> Report {
    let report = settings.progress.award_course(run, now);
    settings.career.record_course(run);
    report
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::{PlayMode, ScoreUnit, TEAM_WIN_XP};
    use crate::replay_files::ReplayResult;
    use peck_session::{ArenaId, CakeView, HZ, ScoreEntry, Twists};

    fn row(id: u64, frags: i16, team: u8) -> ScoreEntry {
        ScoreEntry {
            id,
            frags,
            team,
            rider: 0,
        }
    }

    #[test]
    fn cake_ranks_by_ticks_displays_points_and_pays_for_frags() {
        let cake = CakeView {
            held: vec![(1, 9 * HZ + 1), (2, 9 * HZ)],
            ..Default::default()
        };
        let summary = MatchSummary::from_standings(
            ArenaId::Coop,
            1,
            &[row(1, 2, 0), row(2, 7, 0)],
            &[],
            0.,
            Twists::STANDARD,
            Some(&cake),
        )
        .unwrap();
        let mut settings = Settings::default();
        let result = finish(&mut settings, &summary, false, 0);
        let card = ReplayResult::from_summary(&summary);
        assert_eq!((card.place, card.won, card.tied), (1, true, false));
        assert_eq!((card.score, card.unit), (Some(9), ScoreUnit::CakePoints));
        assert_eq!(result.report.breakdown.frags, 50);
        assert_eq!(settings.career.mode(PlayMode::Cake).frags, 2);
    }

    #[test]
    fn team_win_pays_for_the_riders_own_knock_offs() {
        let summary = MatchSummary::from_standings(
            ArenaId::Coop,
            1,
            &[row(1, 1, 1), row(2, 4, 1), row(3, 4, 2)],
            &[],
            0.,
            Twists(Twists::NOBODY_DIES),
            None,
        )
        .unwrap();
        let mut settings = Settings::default();
        let result = finish(&mut settings, &summary, false, 0);
        let card = ReplayResult::from_summary(&summary);
        assert!(card.team && card.won);
        assert_eq!((card.score, card.unit), (Some(1), ScoreUnit::KnockOffs));
        assert_eq!(result.report.breakdown.placing, TEAM_WIN_XP);
        assert_eq!(result.report.breakdown.frags, 25);
        assert_eq!((settings.wins, settings.frags), (1, 1));
    }

    #[test]
    fn heat_advances_the_cup_and_files_the_same_result_once() -> peck_session::Result<()> {
        use peck_session::authority::*;
        let mut settings = Settings::default();
        let id = settings.pick();
        let mut game = Game::new(settings.cup_at(id).rules(cup::def(id)), 19);
        game.on_event(
            Time::at_tick(1, HZ)?,
            Event::Joined(Player {
                id: PlayerId(1),
                identity: None,
                metadata: vec![],
            }),
        )?;
        let result = heat(&mut settings, &game, &[], 22., 24., 0).unwrap();
        let cup = settings.cup_at(id);
        assert_eq!(cup.stage(), 1);
        assert_eq!(cup.heats[0].unwrap().peak_tenths, 220);
        assert_eq!(result.summary.mode, PlayMode::CupHeat);
        assert_eq!(settings.matches, 1);
        assert_eq!(settings.career.mode(PlayMode::CupHeat).played, 1);
        assert_eq!(settings.career.best_speed, 24.);
        assert_eq!(settings.progress.xp, result.report.xp_after);
        Ok(())
    }
}
