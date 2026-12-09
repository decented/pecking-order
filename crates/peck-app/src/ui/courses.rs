//! The Courses page: every course in one place, with its setup on show
//! before the run instead of only in the pause menu.
use super::*;
use peck_session::ArenaId;
use peck_session::gallery::{Level, RunTwist};

/// The courses, in the order the page lists them.
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Course {
    Gorge,
    Narrows,
    Daily,
    Gallery,
    Range,
    Movement,
}
impl Course {
    pub const ALL: [Self; 6] = [
        Self::Gorge,
        Self::Narrows,
        Self::Daily,
        Self::Gallery,
        Self::Range,
        Self::Movement,
    ];
    pub fn from_pick(pick: u8) -> Self {
        Self::ALL[usize::from(pick).min(Self::ALL.len() - 1)]
    }
    pub fn name(self) -> &'static str {
        match self {
            Self::Gorge => "Gorge Run",
            Self::Narrows => "The Narrows",
            Self::Daily => "Daily gorge",
            Self::Gallery => "Gallop Gallery",
            Self::Range => "Firing range",
            Self::Movement => "Movement course",
        }
    }
    /// What riding it starts.
    pub fn choice(self) -> Choice {
        match self {
            Self::Gorge => Choice::GorgeRun,
            Self::Narrows => Choice::Narrows,
            Self::Daily => Choice::DailyGorge,
            Self::Gallery => Choice::Gallery,
            Self::Range => Choice::TargetPractice,
            Self::Movement => Choice::Practice,
        }
    }
    /// The course's map, for its medals.
    fn map(self) -> Option<ArenaId> {
        match self {
            Self::Gorge => Some(ArenaId::GorgeRun),
            Self::Narrows => Some(ArenaId::Narrows),
            Self::Gallery => Some(ArenaId::Gallery),
            _ => None,
        }
    }
    fn about(self) -> &'static str {
        match self {
            Self::Gorge => {
                "Gallop down a red-rock canyon. Coyotes break from the side canyons and feds pop up \
                 behind cover. Shoot to the side without turning, hold your aim through the bends, \
                 and smash each rockfall with a fully charged egg. Ride slowly and your eggs will \
                 never be strong enough."
            }
            Self::Narrows => {
                "The second gorge, tighter and meaner. Feds shoot back, dynamite only lights under \
                 a held beam, and a dust storm rolls down the canyon behind you."
            }
            Self::Daily => {
                "One gorge, one level and one twist, picked by the date: the same run for everyone \
                 today. Your best run today rides beside you as a ghost."
            }
            Self::Gallery => {
                "The fairground assault course: a figure-eight of pop-up targets and bunting. A \
                 calm place to try the steering choices."
            }
            Self::Range => {
                "Target practice from the saddle. Knock down every board as quickly as you can."
            }
            Self::Movement => {
                "A lap of the Salt Flats with no rivals: learn to gallop, jump, flap and slide."
            }
        }
    }
}

/// What `level` changes on `course`: the gorges have speed gates and
/// rockfalls; the Gallery has neither, only targets and bumps.
fn level_note(course: Course, level: Level) -> &'static str {
    match (course, level) {
        (Course::Gallery, Level::Rookie) => {
            "Targets stand 30% longer, and only a hard bump is a crash."
        }
        (Course::Gallery, Level::Club) => "Targets stand 10% longer, and a firm bump is a crash.",
        (Course::Gallery, Level::Pro) => {
            "Targets drop at their quickest, and any solid bump is a crash."
        }
        (_, Level::Rookie) => "Speed gates ask 3 m/s less. A two-thirds egg breaks a rockfall.",
        (_, Level::Club) => "Speed gates ask 1.5 m/s less. Rockfalls want most of a full egg.",
        (_, Level::Pro) => "Full speed at every gate. Only a fully charged egg breaks a rockfall.",
    }
}

fn twist_note(course: Course, twist: RunTwist) -> &'static str {
    match twist {
        RunTwist::None => "The standard run.",
        RunTwist::EggsOnly => "The laser scores nothing: every target needs an egg.",
        RunTwist::OneShot if course == Course::Gallery => {
            "The Gallery has no rockfalls: One shot rides as the standard run."
        }
        RunTwist::OneShot => "A weak egg on a rockfall ends the run.",
        RunTwist::Glass => "Any bump or crash ends the run.",
    }
}

fn steering_note(scheme: crate::steering::Scheme) -> &'static str {
    use crate::steering::Scheme;
    match scheme {
        Scheme::Keys => "A and D turn the bird and the view turns with it.",
        Scheme::SteadyAim => "A and D turn the bird; the crosshair stays on its target.",
        Scheme::LookToSteer => "The bird runs where you look.",
    }
}

/// A steering scheme's name, short enough for a half-width button.
pub fn steering_short(scheme: crate::steering::Scheme) -> &'static str {
    use crate::steering::Scheme;
    match scheme {
        Scheme::Keys => "Keys",
        Scheme::SteadyAim => "Steady",
        Scheme::LookToSteer => "Look",
    }
}

fn steering_name(scheme: crate::steering::Scheme) -> &'static str {
    use crate::steering::Scheme;
    match scheme {
        Scheme::Keys => "Keys steer",
        Scheme::SteadyAim => "Steady aim",
        Scheme::LookToSteer => "Look to steer",
    }
}

pub(super) fn courses_menu(p: &mut Panel<'_>, screen: Rect, base: f32, m: &Menu) -> Option<Choice> {
    let settings = &*m.settings;
    let stock = Color32::from_rgb(239, 223, 184);
    let carbon = Color32::from_rgb(35, 44, 40);
    let rule = Color32::from_rgb(160, 151, 122);
    let green = Color32::from_rgb(49, 95, 86);
    let red = Color32::from_rgb(164, 56, 34);
    let canvas = screen.width() / p.scale;
    let width = canvas.min(1030.);
    let x = (canvas - width) * 0.5;
    p.ui.painter().rect_filled(screen, 0., stock);
    let line = |p: &Panel<'_>, x: f32, y: f32, w: f32| {
        p.ui.painter()
            .line_segment([p.xy(x, y), p.xy(x + w, y)], Stroke::new(p.scale, rule));
    };
    p.text(x + 38., base + 41., 19., "PECKING ORDER", green, true);
    p.text(x + 35., base + 62., 71., "COURSES", carbon, true);
    p.text_in(
        (x + 330., base + 104., width - 369.),
        18.,
        "Practice and side games, solo or couch. Press Y on a second pad to ride along.",
        green,
        false,
    );
    line(p, x + 39., base + 154., width - 78.);

    let picked = Course::from_pick(settings.course_pick);
    let mut selected = None;
    let inset = x + 39.;
    let list_w = 250.;
    // The course list: choosing the picked one again rides it. Its names
    // share one size, as large as the text size allows with the longest
    // still inside its row.
    let page_factor = fonts::factor();
    let mut factor = page_factor;
    let widest = |factor: f32| {
        Course::ALL
            .iter()
            .map(|c| {
                p.ui.painter()
                    .layout_no_wrap(
                        c.name().to_owned(),
                        FontId::new(25. * p.scale * factor, FontFamily::Name("Display".into())),
                        carbon,
                    )
                    .size()
                    .x
            })
            .fold(0., f32::max)
    };
    while factor > 1. && widest(factor) > (list_w - 24.) * p.scale {
        factor = (factor - 0.03).max(1.);
    }
    fonts::set(factor);
    for (i, course) in Course::ALL.into_iter().enumerate() {
        let y = base + 172. + i as f32 * 50.;
        let rect = p.rect(inset, y, list_w, 44.);
        let id = egui::Id::new(("course pick", i));
        let response = p.ui.interact(rect, id, egui::Sense::click());
        accessible_button(
            &response,
            &if course == picked {
                format!("{}, chosen. Press again to ride", course.name())
            } else {
                course.name().to_owned()
            },
        );
        let lit = lit(&response);
        let on = course == picked;
        let fill = if on {
            carbon
        } else if lit {
            Color32::WHITE
        } else {
            PAPER
        };
        p.ui.painter().rect_filled(rect, 2., fill);
        if on {
            p.ui.painter()
                .rect_filled(p.rect(inset, y, 5., 44.), 0., red);
        }
        p.text_level(
            (inset + 16., y + 22., Some(list_w - 24.), Some(44.)),
            25.,
            course.name(),
            if on { stock } else { carbon },
            true,
        );
        if on && lit {
            p.text_level(
                (inset + list_w - 40., y + 22., None, Some(44.)),
                16.,
                "Ride",
                stock,
                false,
            );
        }
        if response.clicked() {
            selected = Some(Choice::PickCourse(i as u8));
        }
    }
    fonts::set(page_factor);
    // The card's rows part further at a larger text size. A card with a
    // course's level, twist and steering rows fills its panel at Largest,
    // so it holds that size; the range's and the lap's take Huge.
    let card_factor = if matches!(picked, Course::Range | Course::Movement) {
        page_factor
    } else {
        page_factor.min(TextSize::Largest.factor())
    };
    fonts::set(card_factor);
    let g = card_factor - 1.;

    // The chosen course's card.
    let left = inset + list_w + 20.;
    let card_w = width - 78. - list_w - 20.;
    let top = base + 172.;
    p.ui.painter()
        .rect_filled(p.rect(left, top, card_w, 412.), 2., PAPER);
    p.ui.painter()
        .rect_filled(p.rect(left, top, card_w, 5.), 0., green);
    p.text(left + 18., top + 16., 34., picked.name(), carbon, true);
    let wrap = |p: &Panel<'_>, x: f32, y: f32, w: f32, size: f32, text: &str, colour| {
        let galley = fit_layout(
            p.ui.painter(),
            text.to_owned(),
            fonts::proportional(size * p.scale),
            colour,
            w * p.scale,
        );
        let height = galley.size().y / p.scale;
        p.ui.painter().galley(p.xy(x, y), galley, colour);
        height
    };
    let mut y = top + 62. + 40. * g;
    y += wrap(p, left + 18., y, card_w - 36., 17., picked.about(), carbon) + 12.;

    let setup = settings.course_setup;
    let daily = (picked == Course::Daily).then(|| crate::ghost::daily(crate::ghost::today()));
    if let Some((map, today)) = daily {
        let course = if map == ArenaId::Narrows {
            "The Narrows"
        } else {
            "Gorge Run"
        };
        p.text(
            left + 18.,
            y,
            20.,
            &format!(
                "Today, {}:  {course}  ·  {}  ·  {}",
                crate::ghost::day_label(crate::ghost::today()),
                today.level.label(),
                today.twist.label()
            ),
            red,
            true,
        );
        y += 30. + 12. * g;
        let notes = format!(
            "{} {}",
            level_note(Course::Daily, today.level),
            twist_note(Course::Daily, today.twist)
        );
        y += wrap(p, left + 18., y, card_w - 36., 15., &notes, carbon) + 18.;
    }
    let heading = |p: &Panel<'_>, y: f32, text: &str| {
        p.text(left + 18., y, 14., text, green, true);
    };
    let chip_row = |p: &mut Panel<'_>, y: f32, items: &[(&str, bool, f32)]| -> Option<usize> {
        let mut at = left + 18.;
        let mut hit = None;
        for (k, (label, active, w)) in items.iter().enumerate() {
            if chip(p, [at, y, *w, 31.], label, *active) {
                hit = Some(k);
            }
            at += w + 8.;
        }
        hit
    };
    if matches!(picked, Course::Gorge | Course::Narrows | Course::Gallery) {
        heading(p, y, "LEVEL");
        let items: Vec<(&str, bool, f32)> = Level::ALL
            .iter()
            .map(|l| (l.label(), *l == setup.level, 86.))
            .collect();
        if let Some(k) = chip_row(p, y + 20. + 10. * g, &items) {
            selected = Some(Choice::SetCourseLevel(k as u8));
        }
        let note_x = left + 18. + 3. * 94. + 6.;
        wrap(
            p,
            note_x,
            y + 18. + 10. * g,
            left + card_w - 18. - note_x,
            15.,
            level_note(picked, setup.level),
            carbon,
        );
        y += 66. + 16. * g;
        heading(p, y, "TWIST");
        let items: Vec<(&str, bool, f32)> = RunTwist::ALL
            .iter()
            .map(|t| (t.label(), *t == setup.twist, 104.))
            .collect();
        if let Some(k) = chip_row(p, y + 20. + 10. * g, &items) {
            selected = Some(Choice::SetCourseTwist(k as u8));
        }
        p.text(
            left + 18.,
            y + 56. + 12. * g,
            15.,
            twist_note(picked, setup.twist),
            carbon,
            false,
        );
        y += 84. + 24. * g;
    }
    if matches!(
        picked,
        Course::Gorge | Course::Narrows | Course::Gallery | Course::Daily
    ) {
        use crate::steering::{Drift, Scheme};
        heading(p, y, "STEERING");
        let items: Vec<(&str, bool, f32)> = Scheme::ALL
            .iter()
            .map(|s| (steering_name(*s), *s == settings.steering, 128.))
            .collect();
        if let Some(k) = chip_row(p, y + 20. + 10. * g, &items) {
            selected = Some(Choice::SetSteering(k as u8));
        }
        let drift_x = left + 18. + 3. * 136. + 12.;
        p.text(drift_x, y, 14., "VIEW DRIFTS BACK", green, true);
        let mut at = drift_x;
        for (k, d) in Drift::ALL.into_iter().enumerate() {
            if chip(
                p,
                [at, y + 20. + 10. * g, 70., 31.],
                d.label(),
                d == settings.drift,
            ) {
                selected = Some(Choice::SetDrift(k as u8));
            }
            at += 76.;
        }
        p.text(
            left + 18.,
            y + 56. + 12. * g,
            15.,
            steering_note(settings.steering),
            carbon,
            false,
        );
    }
    // The range and the lap: what a run pays, and the lap's gates with
    // your best lap's time through each.
    if matches!(picked, Course::Range | Course::Movement) {
        use crate::progression::{COURSE_BEST_XP, COURSE_DAY_CAP, COURSE_FINISH_XP};
        heading(p, y, "XP");
        let run = if picked == Course::Range {
            "Clearing the range"
        } else {
            "A full lap"
        };
        let pays = format!(
            "{run} pays {COURSE_FINISH_XP} XP, and {COURSE_BEST_XP} more for a new best, \
             up to {COURSE_DAY_CAP} XP from course runs a day."
        );
        y += 20. * (1. + g);
        y += wrap(p, left + 18., y, card_w - 36., 15., &pays, carbon) + 16.;
    }
    if picked == Course::Movement {
        heading(p, y, "THE LAP: SEVEN GATES");
        let splits = settings.best_splits.filter(|_| settings.best_lap > 0);
        let column = (card_w - 36.) * 0.5;
        for (i, (_, _, name)) in GATES.iter().enumerate() {
            let (gx, gy) = (
                left + 18. + (i / 4) as f32 * column,
                y + (24. + (i % 4) as f32 * 26.) * (1. + g),
            );
            p.text_in(
                (gx, gy, column - 90.),
                17.,
                &format!("{}  {name}", i + 1),
                carbon,
                true,
            );
            if let Some(times) = splits {
                let sector = sector_ticks(&times, i) as f32 / peck_session::HZ as f32;
                p.text(
                    gx + column - 84.,
                    gy + 1.,
                    15.,
                    &format!("{sector:.2} s"),
                    green,
                    false,
                );
            }
        }
        let note = if splits.is_some() {
            "Times are your best lap's, gate by gate; the lap results compare each run to them."
        } else {
            "Ride a lap and your time through each gate shows here."
        };
        wrap(
            p,
            left + 18.,
            y + (24. + 4. * 26.) * (1. + g) + 6.,
            card_w - 36.,
            15.,
            note,
            carbon,
        );
    }
    // The daily gorge's friends board, in what is left of the card.
    if picked == Course::Daily {
        let at = y + 92. + 24. * g;
        let bounds = [left + 18., at, card_w - 36., top + 412. - at - 10.];
        if let Some(choice) = super::daily_board::daily_board_card(p, bounds, m) {
            selected = Some(choice);
        }
    }
    fonts::set(page_factor);
    // What you've won here.
    let best: Option<Vec<String>> = match picked.map() {
        Some(map) => Some(
            Level::ALL
                .iter()
                .map(|level| {
                    let medal = settings
                        .course_medals
                        .get(&format!("{map:?}/{level:?}"))
                        .map_or("no medal yet", |m| m.label());
                    format!("{}:  {medal}", level.label())
                })
                .collect(),
        ),
        None if picked == Course::Range && settings.best_range_ticks > 0 => Some(vec![format!(
            "{:.1} s",
            settings.best_range_ticks as f32 / peck_session::HZ as f32
        )]),
        None if picked == Course::Movement && settings.best_lap > 0 => Some(vec![format!(
            "Lap  {:.2} s",
            settings.best_lap as f32 / peck_session::HZ as f32
        )]),
        None if matches!(picked, Course::Range | Course::Movement) => {
            Some(vec!["No time yet".to_owned()])
        }
        _ => None,
    };
    if let Some(best) = best {
        let y = base + 482.;
        line(p, inset, y, list_w);
        // Three rows between the list and Back hold Largest text at most.
        let held = page_factor.min(TextSize::Largest.factor());
        fonts::set(held);
        p.text(inset + 4., y + 10., 14., "YOUR BEST", green, true);
        for (k, row) in best.iter().enumerate() {
            p.text(
                inset + 4.,
                y + 10. + 22. * held + k as f32 * 22. * held,
                17.,
                row,
                carbon,
                false,
            );
        }
        fonts::set(page_factor);
    }

    let ride = format!("Ride {}", picked.name());
    if p.primary_button(left, base + 596., 300., &ride) {
        selected = Some(Choice::RideCourse);
    }
    if p.button(inset, base + 596., list_w, "Back", false) {
        selected = Some(Choice::Home);
    }
    selected
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_course_rides_something_of_its_own_and_old_picks_stay_in_range() {
        let rides: Vec<_> = Course::ALL.iter().map(|c| c.choice()).collect();
        for (i, a) in rides.iter().enumerate() {
            assert!(
                !rides[i + 1..].contains(a),
                "{} shares its ride",
                Course::ALL[i].name()
            );
        }
        assert!(Course::from_pick(200) == Course::Movement);
        assert!(Course::from_pick(0) == Course::Gorge);
    }
}
