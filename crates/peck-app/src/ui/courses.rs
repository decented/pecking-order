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

fn level_note(level: Level) -> &'static str {
    match level {
        Level::Rookie => "Speed gates ask 3 m/s less. A two-thirds egg breaks a rockfall.",
        Level::Club => "Speed gates ask 1.5 m/s less. Rockfalls want most of a full egg.",
        Level::Pro => "Full speed at every gate. Only a fully charged egg breaks a rockfall.",
    }
}

fn twist_note(twist: RunTwist) -> &'static str {
    match twist {
        RunTwist::None => "The standard run.",
        RunTwist::EggsOnly => "The laser scores nothing: every target needs an egg.",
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
    // The course list: choosing the picked one again rides it.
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
        let lit = response.hovered() || response.has_focus();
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
        p.text_mid(
            inset + 16.,
            y + 22.,
            25.,
            course.name(),
            if on { stock } else { carbon },
            true,
        );
        if on && lit {
            p.text(inset + list_w - 40., y + 12., 16., "Ride", stock, false);
        }
        if response.clicked() {
            selected = Some(Choice::PickCourse(i as u8));
        }
    }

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
    let mut y = top + 62.;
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
        y += 30.;
        let notes = format!("{} {}", level_note(today.level), twist_note(today.twist));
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
        if let Some(k) = chip_row(p, y + 20., &items) {
            selected = Some(Choice::SetCourseLevel(k as u8));
        }
        let note_x = left + 18. + 3. * 94. + 6.;
        wrap(
            p,
            note_x,
            y + 18.,
            left + card_w - 18. - note_x,
            15.,
            level_note(setup.level),
            carbon,
        );
        y += 66.;
        heading(p, y, "TWIST");
        let items: Vec<(&str, bool, f32)> = RunTwist::ALL
            .iter()
            .map(|t| (t.label(), *t == setup.twist, 104.))
            .collect();
        if let Some(k) = chip_row(p, y + 20., &items) {
            selected = Some(Choice::SetCourseTwist(k as u8));
        }
        p.text(
            left + 18.,
            y + 56.,
            15.,
            twist_note(setup.twist),
            carbon,
            false,
        );
        y += 84.;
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
        if let Some(k) = chip_row(p, y + 20., &items) {
            selected = Some(Choice::SetSteering(k as u8));
        }
        let drift_x = left + 18. + 3. * 136. + 12.;
        p.text(drift_x, y, 14., "VIEW DRIFTS BACK", green, true);
        let mut at = drift_x;
        for (k, d) in Drift::ALL.into_iter().enumerate() {
            if chip(p, [at, y + 20., 70., 31.], d.label(), d == settings.drift) {
                selected = Some(Choice::SetDrift(k as u8));
            }
            at += 76.;
        }
        p.text(
            left + 18.,
            y + 56.,
            15.,
            steering_note(settings.steering),
            carbon,
            false,
        );
    }
    // The daily gorge's friends board, in what is left of the card.
    if picked == Course::Daily {
        let at = y + 92.;
        let bounds = [left + 18., at, card_w - 36., top + 412. - at - 10.];
        if let Some(choice) = super::daily_board::daily_board_card(p, bounds, m) {
            selected = Some(choice);
        }
    }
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
        _ => None,
    };
    if let Some(best) = best {
        let y = base + 482.;
        line(p, inset, y, list_w);
        p.text(inset + 4., y + 10., 14., "YOUR BEST", green, true);
        for (k, row) in best.iter().enumerate() {
            p.text(
                inset + 4.,
                y + 32. + k as f32 * 22.,
                17.,
                row,
                carbon,
                false,
            );
        }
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
