//! When the kill log grows, eligible frags change or the rider's speed
//! crosses a whole metre per second, the match so far is
//! previewed ([`Progress::preview`], which saves nothing), and a challenge
//! that moved queues a small chip ("Take Revenge twice · 1 / 2"), or on
//! completion "… · Done · +125 XP". The chips show one at a time at the top
//! centre, kept clear of the HUD panels by the notification layer.
use crate::progression::{ACTIVE, ChallengeView, MatchSummary, Progress, changes};
use std::collections::VecDeque;

/// How long one chip shows.
pub const CHIP_SECONDS: f32 = 3.;

/// A challenge chip waiting or showing.
#[derive(Clone, Debug, PartialEq)]
pub struct Chip {
    pub text: String,
    pub completed: bool,
}

#[derive(Default)]
pub struct LiveChallenges {
    /// Log and standings can arrive separately. Only eligible frags matter
    /// for the preview, so riding another metre doesn't trigger a refresh.
    seen: Option<(usize, u32, u32)>,
    /// The challenges as last previewed.
    last: Option<[ChallengeView; ACTIVE]>,
    queue: VecDeque<Chip>,
    /// The chip showing, and for how long.
    showing: Option<(Chip, f32)>,
}

impl LiveChallenges {
    /// A new match: nothing previewed, nothing queued.
    pub fn reset(&mut self) {
        *self = Self::default();
    }
    /// Look at the match so far. `records` is the length of the kill log
    /// `summary` was built from. Returns the chips queued by this look.
    pub fn observe(
        &mut self,
        progress: &Progress,
        summary: &MatchSummary,
        records: usize,
        now: u64,
    ) -> Vec<Chip> {
        let key = (
            records,
            summary.new_frags(),
            summary.peak_speed.max(0.) as u32,
        );
        if self.seen == Some(key) {
            return Vec::new();
        }
        self.seen = Some(key);
        let before = self.last.unwrap_or_else(|| progress.challenges(now));
        let after = progress.preview(summary, now);
        self.last = Some(after);
        let chips: Vec<Chip> = changes(&before, &after)
            .into_iter()
            .map(|note| Chip {
                text: if note.completed {
                    format!("{}  ·  Done  ·  +{} XP", note.name, note.xp)
                } else {
                    format!("{}  ·  {} / {}", note.name, note.progress, note.goal)
                },
                completed: note.completed,
            })
            .collect();
        self.queue.extend(chips.iter().cloned());
        chips
    }
    /// Move the clock on by `dt` seconds. Returns a chip that has just
    /// begun to show.
    pub fn advance(&mut self, dt: f32) -> Option<&Chip> {
        if let Some((_, age)) = &mut self.showing {
            *age += dt;
            if *age >= CHIP_SECONDS {
                self.showing = None;
            }
        }
        if self.showing.is_none()
            && let Some(next) = self.queue.pop_front()
        {
            self.showing = Some((next, 0.));
            return self.showing.as_ref().map(|(chip, _)| chip);
        }
        None
    }
    /// The chip showing and how long it has, for the notification layer.
    pub fn showing(&self) -> Option<(&str, f32)> {
        self.showing
            .as_ref()
            .map(|(chip, age)| (chip.text.as_str(), *age))
    }
    /// Chips waiting behind the one showing.
    #[cfg(test)]
    pub fn queued(&self) -> usize {
        self.queue.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::progression::{POOL, Rule, iso_week, selection};
    use peck_session::{ArenaId, KillRecord, Medal, ScoreEntry, Weapon, kill_flags};

    const ME: u64 = 1;

    fn rec(seq: u32, killer: u64, victim: u64, weapon: Weapon) -> KillRecord {
        KillRecord {
            seq,
            tick: 600 + seq * 900,
            killer,
            victim,
            killer_rider: killer as u8,
            victim_rider: victim as u8,
            weapon,
            flags: if weapon == Weapon::Egg {
                kill_flags::DIRECT_EGG
            } else {
                0
            },
            speed: 100,
            distance: 30,
        }
    }
    fn so_far(records: &[KillRecord]) -> MatchSummary {
        let frags = records
            .iter()
            .filter(|r| r.killer == ME && !r.by_obstacle())
            .count() as i16;
        let scores = [
            ScoreEntry {
                id: ME,
                frags,
                rider: 0,
                team: 0,
            },
            ScoreEntry {
                id: 2,
                frags: 1,
                rider: 2,
                team: 0,
            },
        ];
        MatchSummary::new(ArenaId::Coop, ME, &scores, records, 12.)
            .unwrap()
            .live()
    }
    /// A time in a week whose three challenges all pass `ok`.
    fn week_where(ok: impl Fn(Rule) -> bool) -> u64 {
        (0..600u64)
            .map(|w| 1_700_000_000 + w * 604_800)
            .find(|&t| selection(iso_week(t)).iter().all(|&i| ok(POOL[i].rule)))
            .expect("such a week")
    }

    #[test]
    fn a_live_distance_score_never_queues_a_frag_chip() {
        use peck_session::{ClientView, Game, Rules, Twists};
        let game = Game::new(
            Rules {
                bots: 2,
                twists: Twists(Twists::NOBODY_DIES | Twists::FURTHEST_RUN),
                ..Default::default()
            },
            5,
        );
        let mut view = ClientView::default();
        view.latest = game.snapshot(1001);
        view.scores.extend(game.scores().map(|row| (row.id, row)));
        view.scores.get_mut(&1001).unwrap().frags = 3100;
        let now = (0..600u64)
            .map(|w| 1_700_000_000 + w * 604_800)
            .find(|&t| {
                selection(iso_week(t))
                    .iter()
                    .any(|&i| POOL[i].rule == Rule::Frags)
            })
            .unwrap();
        let progress = Progress::default();
        let mut live = LiveChallenges::default();
        let summary = MatchSummary::from_view(&view, 0., None).unwrap().live();
        assert!(live.observe(&progress, &summary, 0, now).is_empty());
        view.kills.merge([rec(1, 1001, 1002, Weapon::Laser)]);
        let summary = MatchSummary::from_view(&view, 0., None).unwrap().live();
        let chips = live.observe(&progress, &summary, 1, now);
        assert!(
            chips
                .iter()
                .any(|chip| chip.text == "Frag 30 riders  ·  1 / 30")
        );
        assert_eq!(progress.xp, 0);
    }

    /// Two Revenge medals in the kill log: the preview reads 2 / 2 and
    /// completes, and award() on the same summary agrees.
    #[test]
    fn the_preview_sees_two_revenges_complete_and_agrees_with_award() {
        let revenge = POOL
            .iter()
            .position(|c| c.rule == Rule::Medal(Medal::Revenge))
            .unwrap();
        let now = (0..200u64)
            .map(|w| 1_700_000_000 + w * 604_800)
            .find(|&t| selection(iso_week(t)).contains(&revenge))
            .unwrap();
        let slot = selection(iso_week(now))
            .iter()
            .position(|&i| i == revenge)
            .unwrap();
        // Rider 2 frags me, I frag them back, twice.
        let log = [
            rec(0, 2, ME, Weapon::Laser),
            rec(1, ME, 2, Weapon::Laser),
            rec(2, 2, ME, Weapon::Laser),
            rec(3, ME, 2, Weapon::Laser),
        ];
        let summary = so_far(&log);
        assert!(
            summary.medals.contains(&(Medal::Revenge, 2)),
            "{:?}",
            summary.medals
        );
        let progress = Progress::default();
        let before = progress.challenges(now);
        let preview = progress.preview(&summary, now);
        assert_eq!((preview[slot].progress, preview[slot].done), (2, true));
        let events = changes(&before, &preview);
        let note = events
            .iter()
            .find(|n| n.name == POOL[revenge].name)
            .unwrap();
        assert!(note.completed && note.progress == 2 && note.goal == 2);
        // Nothing was saved.
        assert_eq!(progress, Progress::default());
        // The same summary, awarded, gives the same numbers.
        let mut awarded = Progress::default();
        let report = awarded.award(&summary, now);
        assert_eq!(awarded.challenges(now)[slot].progress, 2);
        assert!(awarded.challenges(now)[slot].done);
        assert!(
            report
                .notes
                .iter()
                .any(|n| n.name == POOL[revenge].name && n.completed)
        );
        // The live tracker queues the chips for it, the completion with its XP.
        let mut live = LiveChallenges::default();
        let chips = live.observe(&progress, &summary, log.len(), now);
        assert!(
            chips.iter().any(|c| c.completed
                && c.text
                    == format!(
                        "{}  ·  Done  ·  +{} XP",
                        POOL[revenge].name, POOL[revenge].xp
                    )),
            "{chips:?}"
        );
    }

    /// A frag that moves a challenge queues exactly one chip; a frag that
    /// moves none queues none; nothing new queues nothing.
    #[test]
    fn a_frag_queues_one_chip_only_when_it_moves_a_challenge() {
        // A first laser frag earns First Blood and counts as a frag.
        let moved_by_a_frag = |rule| {
            matches!(
                rule,
                Rule::Frags
                    | Rule::EachWeapon
                    | Rule::WeaponFrags(Weapon::Laser)
                    | Rule::Medal(Medal::FirstBlood)
            )
        };
        let one = [rec(0, ME, 2, Weapon::Laser)];
        let progress = Progress::default();
        // A week with "Frag 30 riders" and nothing else that frag moves.
        let frags = POOL.iter().position(|c| c.rule == Rule::Frags).unwrap();
        let now = (0..600u64)
            .map(|w| 1_700_000_000 + w * 604_800)
            .find(|&t| {
                let picks = selection(iso_week(t));
                picks.contains(&frags)
                    && picks
                        .iter()
                        .filter(|&&i| moved_by_a_frag(POOL[i].rule))
                        .count()
                        == 1
            })
            .expect("such a week");
        let mut live = LiveChallenges::default();
        assert!(live.observe(&progress, &so_far(&[]), 0, now).is_empty());
        // The event can precede the reliable score. The latter must refresh
        // the preview even with the same log length and peak speed.
        let mut early = so_far(&one);
        early.frags = 0;
        assert!(live.observe(&progress, &early, 1, now).is_empty());
        let chips = live.observe(&progress, &so_far(&one), 1, now);
        assert_eq!(chips.len(), 1, "{chips:?}");
        assert_eq!(chips[0].text, "Frag 30 riders  ·  1 / 30");
        assert!(!chips[0].completed);
        // The same log again queues nothing.
        assert!(live.observe(&progress, &so_far(&one), 1, now).is_empty());
        assert_eq!(live.queued(), 1);
        // A week where no challenge counts that frag: no chip.
        let now = week_where(|rule| !moved_by_a_frag(rule));
        let mut live = LiveChallenges::default();
        live.observe(&progress, &so_far(&[]), 0, now);
        assert!(live.observe(&progress, &so_far(&one), 1, now).is_empty());
        assert_eq!(live.queued(), 0);
        // Chips show one at a time, each for its three seconds.
        let mut live = LiveChallenges::default();
        live.queue.extend([
            Chip {
                text: "a".into(),
                completed: false,
            },
            Chip {
                text: "b".into(),
                completed: true,
            },
        ]);
        assert_eq!(live.advance(0.).map(|c| c.text.clone()), Some("a".into()));
        assert!(live.advance(1.).is_none());
        assert_eq!(live.showing().map(|(t, _)| t), Some("a"));
        assert_eq!(live.advance(2.1).map(|c| c.completed), Some(true));
        assert!(live.advance(3.1).is_none());
        assert!(live.showing().is_none());
    }
}
