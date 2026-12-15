//! Who the riders on screen are, for this frame: the names a room's roster
//! gives the signed-in ones ("Sam Jones · arbadacarba"), the round trip the
//! host measures to each seat (the standings' ping column), and the guest's
//! own connection glyph. Presentation only: none of it feeds the match.
use super::*;
use std::{cell::RefCell, collections::BTreeMap};

/// Each seat's round trip as the host measured it, and the host's own seat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SeatPings {
    /// Milliseconds by rider id; 0 while unmeasured.
    pub pings: BTreeMap<u64, u16>,
    /// The seat of the host's own player: no round trip to show.
    pub host: Option<u64>,
}
impl SeatPings {
    pub fn from_seats(seats: &[peck_session::SeatLink]) -> Self {
        Self {
            pings: seats.iter().map(|s| (s.id, s.rtt_ms)).collect(),
            host: seats.iter().find(|s| s.host).map(|s| s.id),
        }
    }
}

#[derive(Default)]
struct Frame {
    names: BTreeMap<u64, String>,
    pings: SeatPings,
}
thread_local! {
    static FRAME: RefCell<Frame> = RefCell::new(Frame::default());
}

/// What this frame shows of the room: set at the start of each paint.
/// `scores` are the riders on the field, so a typed name that matches a
/// bot's character or another rider's name gets its rider number.
pub(super) fn set(names: &BTreeMap<u64, String>, pings: &SeatPings, scores: &[ScoreEntry]) {
    let names = distinct(names, scores);
    FRAME.with(|f| {
        let mut f = f.borrow_mut();
        if f.names != names {
            f.names = names;
        }
        if f.pings != *pings {
            f.pings.clone_from(pings);
        }
    });
}

/// `names` with " #id" added to any that another rider on the field also
/// goes by: a second person's name, or a nameless rider's character.
fn distinct(names: &BTreeMap<u64, String>, scores: &[ScoreEntry]) -> BTreeMap<u64, String> {
    let key = |name: &str| name.trim().to_lowercase();
    let mut taken: Vec<(u64, String)> = names
        .iter()
        .filter(|(_, n)| !n.trim().is_empty())
        .map(|(&id, n)| (id, key(n)))
        .collect();
    let named: Vec<u64> = taken.iter().map(|(id, _)| *id).collect();
    for s in scores.iter().filter(|s| !named.contains(&s.id)) {
        if let Some(c) = crate::garage::COUNCIL.get(usize::from(s.rider)) {
            taken.push((s.id, key(&c.name)));
        }
    }
    names
        .iter()
        .map(|(&id, name)| {
            let mine = key(name);
            let clash =
                !mine.is_empty() && taken.iter().any(|(other, n)| *other != id && *n == mine);
            let shown = if clash {
                format!("{} #{id}", name.trim())
            } else {
                name.clone()
            };
            (id, shown)
        })
        .collect()
}

/// The person's name for rider `id`, when the room's roster knows it. Bots
/// and riders who aren't signed in have none.
pub(super) fn name(id: u64) -> Option<String> {
    FRAME.with(|f| {
        f.borrow()
            .names
            .get(&id)
            .filter(|n| !n.trim().is_empty())
            .cloned()
    })
}

/// The ping column's cell for rider `id`: milliseconds, "HOST" for the
/// host's own player, "…" while unmeasured. `None` for a rider with no seat
/// (a bot), or when no ping is known at all (a local match, an older host).
pub(super) fn ping_cell(id: u64) -> Option<String> {
    FRAME.with(|f| {
        let f = f.borrow();
        if f.pings.host == Some(id) {
            return Some("HOST".into());
        }
        f.pings.pings.get(&id).map(|&ms| match ms {
            0 => "…".to_owned(),
            ms => ms.min(999).to_string(),
        })
    })
}

/// The standings show a ping column: a room whose host names its seats.
pub(super) fn has_pings() -> bool {
    FRAME.with(|f| !f.borrow().pings.pings.is_empty())
}

/// How the guest's own link to the host is doing.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct LinkQuality {
    pub rtt_ms: f32,
    pub jitter_ms: f32,
    /// Packets judged lost in the last few seconds.
    pub lost_recently: u64,
}
impl LinkQuality {
    /// Bars of the connection glyph, 3 (good) to 1 (poor).
    pub fn bars(self) -> u8 {
        bars(self.rtt_ms, self.jitter_ms, self.lost_recently)
    }
}

/// Round trip at or under which a link is good, and over which it is poor.
const GOOD_RTT_MS: f32 = 120.;
const POOR_RTT_MS: f32 = 250.;
/// The same for jitter.
const GOOD_JITTER_MS: f32 = 15.;
const POOR_JITTER_MS: f32 = 50.;
/// Packets lost in the window: up to this many is still good; this many is poor.
const GOOD_LOST: u64 = 1;
const POOR_LOST: u64 = 5;

/// Bars for a round trip, jitter and recent loss: 3 when all are good, 1
/// when any is poor, else 2.
pub fn bars(rtt_ms: f32, jitter_ms: f32, lost_recently: u64) -> u8 {
    if rtt_ms > POOR_RTT_MS || jitter_ms > POOR_JITTER_MS || lost_recently >= POOR_LOST {
        1
    } else if rtt_ms <= GOOD_RTT_MS && jitter_ms <= GOOD_JITTER_MS && lost_recently <= GOOD_LOST {
        3
    } else {
        2
    }
}

/// The glyph's colour: mint, amber, red.
pub(super) fn bars_ink(bars: u8) -> Color32 {
    match bars {
        3.. => MINT,
        2 => Color32::from_rgb(255, 196, 64),
        _ => Color32::from_rgb(240, 84, 72),
    }
}

/// Packets lost over the last few seconds, from the link's running count.
#[derive(Default)]
pub struct LossWindow {
    samples: std::collections::VecDeque<(std::time::Instant, u64)>,
}
impl LossWindow {
    const SPAN: std::time::Duration = std::time::Duration::from_secs(5);
    /// Note the running count now; returns the packets lost within the span.
    pub fn observe(&mut self, now: std::time::Instant, lost: u64) -> u64 {
        if self
            .samples
            .back()
            .is_none_or(|&(at, _)| now.duration_since(at) >= std::time::Duration::from_millis(250))
        {
            self.samples.push_back((now, lost));
        }
        while self
            .samples
            .front()
            .is_some_and(|&(at, _)| now.duration_since(at) > Self::SPAN)
            && self.samples.len() > 1
        {
            self.samples.pop_front();
        }
        lost.saturating_sub(self.samples.front().map_or(lost, |&(_, l)| l))
    }
    pub fn clear(&mut self) {
        self.samples.clear();
    }
}

/// The connection glyph: three rising bars at (`x`, `y`) (bottom left),
/// `bars` of them lit in the glyph's colour, with a screen-reader line.
pub(super) fn connection_glyph(p: &Panel<'_>, x: f32, y: f32, link: LinkQuality) -> Rect {
    let lit = link.bars();
    let ink = bars_ink(lit);
    let (w, gap) = (5., 2.);
    let bounds = p.rect(x - 4., y - 20., 3. * w + 2. * gap + 8., 24.);
    p.ui.painter()
        .rect_filled(bounds, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 200));
    for bar in 0..3u8 {
        let height = 6. + 5. * f32::from(bar);
        let left = x + f32::from(bar) * (w + gap);
        let fill = if bar < lit {
            ink
        } else {
            PAPER.gamma_multiply(0.25)
        };
        p.ui.painter()
            .rect_filled(p.rect(left, y - height, w, height), 1., fill);
    }
    let words = match lit {
        3.. => "good",
        2 => "fair",
        _ => "poor",
    };
    p.accessible_label(
        bounds,
        egui::Id::new("connection glyph"),
        &format!(
            "Connection {words}: {:.0} ms round trip, {} lost lately",
            link.rtt_ms, link.lost_recently
        ),
    );
    bounds
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_jitter_and_loss_map_to_bars() {
        assert_eq!(bars(40., 2., 0), 3);
        assert_eq!(bars(180., 25., 0), 2);
        assert_eq!(bars(300., 60., 5), 1);
        // Any one poor measure is enough for one bar.
        assert_eq!(bars(40., 2., 5), 1);
        assert_eq!(bars(40., 70., 0), 1);
        assert_eq!(bars(260., 2., 0), 1);
        // A fair one for two.
        assert_eq!(bars(40., 20., 0), 2);
        assert_eq!(bars(40., 2., 2), 2);
        assert_eq!(bars(120., 15., 1), 3);
        assert_eq!(
            LinkQuality {
                rtt_ms: 40.,
                jitter_ms: 2.,
                lost_recently: 0
            }
            .bars(),
            3
        );
        assert_ne!(bars_ink(1), bars_ink(2));
        assert_ne!(bars_ink(2), bars_ink(3));
    }

    #[test]
    fn loss_counts_only_the_last_few_seconds() {
        let start = std::time::Instant::now();
        let at = |s: f32| start + std::time::Duration::from_secs_f32(s);
        let mut w = LossWindow::default();
        assert_eq!(w.observe(at(0.), 10), 0);
        assert_eq!(w.observe(at(1.), 13), 3);
        assert_eq!(w.observe(at(4.), 13), 3);
        // The burst drops out of the window.
        assert_eq!(w.observe(at(6.5), 13), 0);
        assert_eq!(w.observe(at(7.), 14), 1);
    }

    /// A room where seat 2 is Sam Jones (signed in) and the rest are bots:
    /// Sam is named in the Tab standings, the kill feed, the death card and
    /// Results; the bots keep their characters' names.
    #[test]
    fn roster_names_show_in_standings_feed_death_card_and_results() {
        use peck_session::{Game, Rules, authority::*};
        let mut game = Game::new(
            Rules {
                bots: 4,
                seats: 4,
                ..Rules::default()
            },
            5,
        );
        for tick in 1..=120 {
            game.tick(Time::at_tick(tick, peck_session::HZ).unwrap())
                .unwrap();
        }
        let mut frame = game.snapshot(1001).expect("the viewer's frame");
        let mut scores: Vec<ScoreEntry> = game.scores().collect();
        // One rival stands in for the person in seat 2.
        let stand_in = frame
            .others
            .iter()
            .map(|r| r.id)
            .find(|&id| id != frame.id)
            .expect("a rival in view");
        for rival in &mut frame.others {
            if rival.id == stand_in {
                rival.id = 2;
            }
        }
        let sam = scores.iter_mut().find(|e| e.id == stand_in).unwrap();
        sam.id = 2;
        let sam_rider = sam.rider;
        let own_rider = scores.iter().find(|e| e.id == frame.id).unwrap().rider;
        let kills = [KillRecord {
            seq: 0,
            tick: frame.tick,
            killer: 2,
            victim: frame.id,
            killer_rider: sam_rider,
            victim_rider: own_rider,
            weapon: Weapon::Peck,
            flags: 0,
            speed: 0,
            distance: 0,
        }];
        frame.own.dead = 100;
        frame.eliminated_by = Some(2);
        frame.own.attacker_rider = Some(sam_rider);
        let account = || AccountView {
            roster_names: BTreeMap::from([(2, "Sam Jones".into())]),
            ..AccountView::default()
        };
        let settings = Settings::default();
        let draw = |frame: &Snapshot, page| {
            hud_audit::draw_page(
                frame,
                (&scores, &kills),
                &settings,
                (page, Default::default()),
                account(),
            )
            .texts
        };
        // Riding, just fragged by Sam: the death card and the feed.
        let riding = draw(&frame, Page::Play);
        assert!(
            riding.iter().any(|t| t.starts_with("Sam Jones  ·  ")),
            "the death card names Sam: {riding:?}"
        );
        assert!(
            riding.iter().any(|t| t.starts_with("SAM JONES  ·  ")),
            "the killer marker names Sam: {riding:?}"
        );
        assert!(
            riding.iter().any(|t| t == "Sam Jones"),
            "the feed names the person alone: {riding:?}"
        );
        // Tab held: the standings name Sam too, with the ping column.
        TEST_SCOREBOARD.with(|s| s.set(true));
        TEST_ROOM.with(|r| {
            *r.borrow_mut() = (
                SeatPings {
                    pings: BTreeMap::from([(2, 48), (frame.id, 1)]),
                    host: Some(frame.id),
                },
                Some(LinkQuality {
                    rtt_ms: 40.,
                    jitter_ms: 2.,
                    lost_recently: 0,
                }),
            );
        });
        let tab = draw(&frame, Page::Play);
        TEST_SCOREBOARD.with(|s| s.set(false));
        TEST_ROOM.with(|r| *r.borrow_mut() = Default::default());
        // A standings row: the name alone, never beside the character.
        let rows = |texts: &[String]| texts.iter().filter(|t| *t == "Sam Jones").count();
        assert!(tab.iter().any(|t| t == "MATCH STANDINGS"), "{tab:?}");
        assert!(
            rows(&tab) > rows(&riding),
            "the Tab board names Sam: {tab:?}"
        );
        assert!(tab.iter().any(|t| t == "PING") && tab.iter().any(|t| t == "48"));
        assert!(
            tab.iter().any(|t| t == "HOST"),
            "the host's own seat: {tab:?}"
        );
        assert!(
            !tab.iter().any(|t| t.contains("Sam Jones · ")),
            "no character beside the name: {tab:?}"
        );
        // Results: the final standings.
        frame.own.dead = 0;
        let results = draw(&frame, Page::Results);
        assert!(
            results.iter().any(|t| t == "FINAL STANDINGS"),
            "{results:?}"
        );
        assert!(
            results.iter().any(|t| t == "Sam Jones"),
            "Results name Sam: {results:?}"
        );
        assert!(
            !results.iter().any(|t| t == "PING"),
            "pings are for the live board"
        );
        assert!(!results.iter().any(|t| t.contains("Sam Jones · ")));
        // Bots keep their characters' names, in the standings and on Results.
        let names = BTreeMap::from([(2, "Sam Jones".to_owned())]);
        set(&names, &SeatPings::default(), &[]);
        for bot in scores.iter().filter(|e| e.id != 2 && e.id != frame.id) {
            let plain = race_name(&scores, bot.id, usize::from(bot.rider));
            assert!(!plain.contains("Sam") && !plain.contains(" · "));
            assert!(
                results.iter().any(|t| t.starts_with(plain.as_ref())),
                "{plain} on Results: {results:?}"
            );
        }
        set(&BTreeMap::new(), &SeatPings::default(), &[]);
    }

    #[test]
    fn seat_pings_name_the_host_seat() {
        let seats = [
            peck_session::SeatLink {
                id: 1,
                key: None,
                host: true,
                rtt_ms: 1,
            },
            peck_session::SeatLink {
                id: 2,
                key: Some([2; 32]),
                host: false,
                rtt_ms: 48,
            },
            peck_session::SeatLink {
                id: 3,
                key: None,
                host: false,
                rtt_ms: 0,
            },
        ];
        set(&BTreeMap::new(), &SeatPings::from_seats(&seats), &[]);
        assert!(has_pings());
        assert_eq!(ping_cell(1).as_deref(), Some("HOST"));
        assert_eq!(ping_cell(2).as_deref(), Some("48"));
        assert_eq!(ping_cell(3).as_deref(), Some("…"));
        assert_eq!(ping_cell(1001), None, "bots have no seat");
        set(&BTreeMap::new(), &SeatPings::default(), &[]);
        assert!(!has_pings());
    }

    /// A typed name that matches a bot's character or another rider's
    /// name carries the rider's number; a name nobody shares is untouched.
    #[test]
    fn a_shared_name_carries_the_rider_number() {
        let bot = crate::garage::COUNCIL[0].name.clone();
        let scores = [1u64, 2, 3, 4].map(|id| ScoreEntry {
            id,
            frags: 0,
            rider: 0,
            team: 0,
        });
        let names = BTreeMap::from([
            (1, format!(" {} ", bot.to_uppercase())),
            (2, "Sam".to_owned()),
            (3, "sam".to_owned()),
        ]);
        set(&names, &SeatPings::default(), &scores);
        assert_eq!(name(1), Some(format!("{} #1", bot.to_uppercase())));
        assert_eq!(name(2).as_deref(), Some("Sam #2"));
        assert_eq!(name(3).as_deref(), Some("sam #3"));
        assert_eq!(name(4), None);
        set(
            &BTreeMap::from([(2, "Sam".to_owned())]),
            &SeatPings::default(),
            &scores[1..2],
        );
        assert_eq!(name(2).as_deref(), Some("Sam"));
        set(&BTreeMap::new(), &SeatPings::default(), &[]);
    }
}
