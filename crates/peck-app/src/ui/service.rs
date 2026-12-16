//! The Service record: the rider's career from [`crate::career::Career`],
//! on the dark panel in four tabs (Record, Arenas, Weapons, Courses), with
//! the medal case beside it. Reached from the Cup page and from Home's level
//! card.
use super::*;
use crate::career::{Career, Tally};
use crate::progression::{PlayMode, TITLES, title_level, titles_open};
use peck_session::{ArenaId, Medal, Weapon};
use widgets::{ON_INK, choices, heading, paragraph, rule};

/// The page's tabs.
#[derive(Clone, Copy, Default, PartialEq, Eq, Hash)]
pub(super) enum Tab {
    #[default]
    Record,
    Arenas,
    Weapons,
    Courses,
}

#[cfg(test)]
thread_local! {
    /// The tab a capture opens on.
    pub(super) static TEST_TAB: std::cell::Cell<Option<Tab>> = const { std::cell::Cell::new(None) };
}

pub(super) fn tab_id() -> egui::Id {
    egui::Id::new("service record tab")
}

/// The weapons a frag is counted for, in the order the HUD cycles them,
/// then the Breakaway gadgets.
const WEAPONS: [Weapon; 11] = [
    Weapon::Laser,
    Weapon::Egg,
    Weapon::Seed,
    Weapon::Zap,
    Weapon::Peck,
    Weapon::Sling,
    Weapon::Lasso,
    Weapon::Hook,
    Weapon::HotEgg,
    Weapon::Rod,
    Weapon::Goose,
];

/// One line of the record: a name on the left, its value on the right.
fn stat_row(ui: &mut Ui, scale: f32, label: &str, value: &str, ink: Color32) {
    let (rect, response) = ui.allocate_exact_size(
        vec2(ui.available_width(), 21. * scale),
        egui::Sense::hover(),
    );
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::WidgetType::Label, true, format!("{label}: {value}"))
    });
    let painter = ui.painter();
    let value_galley =
        painter.layout_no_wrap(value.to_owned(), FontId::proportional(15. * scale), ink);
    let room = (rect.width() - value_galley.size().x - 12. * scale).max(scale);
    let label_galley = fitted(
        painter,
        label,
        &FontId::proportional(15. * scale),
        PAPER,
        room,
    );
    painter.galley(rect.left_top(), label_galley, PAPER);
    painter.galley(
        pos2(rect.right() - value_galley.size().x, rect.top()),
        value_galley,
        ink,
    );
}

/// "12 played · 5 won (42%) · 48 frags · 30 deaths".
fn tally_line(t: &Tally) -> String {
    let mut line = format!("{} played  ·  {} won", t.played, t.won);
    if let Some(rate) = t.win_rate() {
        line += &format!(" ({rate}%)");
    }
    line += &format!("  ·  {} frags", t.frags);
    if t.deaths > 0 {
        line += &format!("  ·  {} deaths", t.deaths);
    }
    line
}

fn plural(n: u32, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

pub(super) fn service_record(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    settings: &Settings,
) -> Option<Choice> {
    let career = &settings.career;
    let id = tab_id();
    let mut tab =
        p.ui.data(|data| data.get_temp::<Tab>(id).unwrap_or_default());
    #[cfg(test)]
    if let Some(forced) = TEST_TAB.with(std::cell::Cell::get) {
        tab = forced;
    }
    let scale = p.scale;
    let rect = p.rect(40., base + 146., 354., 446.);
    let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(rect));
    body.spacing_mut().item_spacing = vec2(9., 7.) * scale;
    choices(
        &mut body,
        scale,
        None,
        &mut tab,
        &[
            (Tab::Record, "Record"),
            (Tab::Arenas, "Arenas"),
            (Tab::Weapons, "Weapons"),
            (Tab::Courses, "Courses"),
        ],
        |title| format!("Service record, {title}"),
        &ON_INK,
    );
    body.add_space(4. * scale);
    let scrolled = egui::ScrollArea::vertical()
        .id_salt(("service record", tab))
        .max_height(rect.height() - 44. * scale)
        .show(&mut body, |u| match tab {
            Tab::Record => record_tab(u, scale, settings),
            Tab::Arenas => arenas_tab(u, scale, career),
            Tab::Weapons => weapons_tab(u, scale, career),
            Tab::Courses => courses_tab(u, scale, settings),
        });
    options::scroll_hints(p.ui, scale, &scrolled);
    p.ui.data_mut(|data| data.insert_temp(id, tab));
    medal_case(p, screen, base, career);
    if p.button(40., base + 606., 297., "Back", true) {
        return Some(Choice::LeaveServiceRecord);
    }
    None
}

fn record_tab(u: &mut Ui, scale: f32, settings: &Settings) {
    let career = &settings.career;
    let total = career.total();
    heading(u, scale, "Career");
    if total.played == 0 {
        paragraph(
            u,
            scale,
            "No matches yet. Every match, Cup heat and course run is filed here.",
            PAPER,
        );
    }
    stat_row(u, scale, "Matches", &total.played.to_string(), MINT);
    let rate = total
        .win_rate()
        .map_or(String::new(), |rate| format!("  ({rate}%)"));
    stat_row(u, scale, "Wins", &format!("{}{rate}", total.won), MINT);
    stat_row(u, scale, "Frags", &total.frags.to_string(), MINT);
    if total.deaths > 0 {
        stat_row(u, scale, "Deaths", &total.deaths.to_string(), MINT);
    }
    let medals: u32 = career.medals.iter().sum();
    stat_row(u, scale, "Medals", &medals.to_string(), MINT);
    if let Some((weapon, frags)) = career.favourite_weapon() {
        stat_row(
            u,
            scale,
            "Favourite weapon",
            &format!("{}  ·  {frags}", weapon.name()),
            MINT,
        );
    }
    rule(u, scale);
    heading(u, scale, "Bests");
    let speed = if career.best_speed > 0. {
        format!("{:.1} m/s", career.best_speed)
    } else {
        "—".to_owned()
    };
    stat_row(u, scale, "Top speed in a match", &speed, MINT);
    stat_row(
        u,
        scale,
        "Longest streak",
        &plural(career.best_streak, "frag", "frags"),
        MINT,
    );
    stat_row(
        u,
        scale,
        "Most frags in a match",
        &career.most_frags.to_string(),
        MINT,
    );
    stat_row(
        u,
        scale,
        "Daily gorge cleared",
        &plural(career.daily_clears, "day", "days"),
        MINT,
    );
    rule(u, scale);
    heading(u, scale, "Nemeses");
    let nemeses = career.nemeses();
    if nemeses.is_empty() {
        paragraph(
            u,
            scale,
            "No rider has fragged you twice yet.",
            PAPER.gamma_multiply(0.8),
        );
    }
    for (rider, count) in nemeses {
        let name = crate::garage::COUNCIL
            .get(usize::from(rider))
            .map_or("A rider", |c| c.name.as_str());
        stat_row(
            u,
            scale,
            name,
            &format!("fragged you {}", plural(count, "time", "times")),
            ORANGE,
        );
    }
    rule(u, scale);
    heading(u, scale, "Titles");
    let open = titles_open(settings.progress.level());
    for (i, title) in TITLES.iter().enumerate() {
        let (value, ink) = if i < open {
            ("Unlocked".to_owned(), MINT)
        } else {
            (
                format!("Level {}", title_level(i)),
                PAPER.gamma_multiply(0.7),
            )
        };
        stat_row(u, scale, title, &value, ink);
    }
}

fn arenas_tab(u: &mut Ui, scale: f32, career: &Career) {
    let mut any = false;
    for arena in ArenaId::ALL {
        let all = career.arena(arena);
        if all.played == 0 {
            continue;
        }
        any = true;
        heading(u, scale, arena.title());
        paragraph(u, scale, &tally_line(&all), MINT);
        for mode in PlayMode::ALL {
            if let Some(row) = career
                .arenas
                .iter()
                .find(|r| r.arena == arena && r.mode == mode)
            {
                stat_row(
                    u,
                    scale,
                    mode.label(),
                    &format!(
                        "{} / {} won  ·  {} frags",
                        row.tally.won, row.tally.played, row.tally.frags
                    ),
                    PAPER,
                );
            }
        }
        rule(u, scale);
    }
    heading(u, scale, "By rules");
    for mode in PlayMode::ALL {
        let t = career.mode(mode);
        let value = match t.win_rate() {
            Some(rate) => format!("{} played  ·  {rate}% won", t.played),
            None => "Not played".to_owned(),
        };
        stat_row(u, scale, mode.label(), &value, MINT);
    }
    if career.earlier.played > 0 {
        rule(u, scale);
        heading(u, scale, "Earlier matches");
        paragraph(
            u,
            scale,
            &format!(
                "{}. Ridden before the record was kept, so no arena or rules.",
                tally_line(&career.earlier)
            ),
            PAPER,
        );
    } else if !any {
        paragraph(
            u,
            scale,
            "Ride a match on any arena to start this list.",
            PAPER.gamma_multiply(0.8),
        );
    }
}

fn weapons_tab(u: &mut Ui, scale: f32, career: &Career) {
    heading(u, scale, "Frags by weapon");
    let total: u32 = career.weapons.iter().map(|(_, n)| n).sum();
    let mut rows: Vec<(Weapon, u32)> = WEAPONS
        .iter()
        .map(|&w| (w, career.weapon(w)))
        .filter(|&(w, n)| n > 0 || (w as usize) < Weapon::TALLIED)
        .collect();
    rows.sort_by_key(|&(w, n)| (std::cmp::Reverse(n), w as u8));
    for (weapon, frags) in rows {
        let share = if total > 0 {
            format!("{frags}  ·  {}%", (frags * 100 + total / 2) / total)
        } else {
            frags.to_string()
        };
        stat_row(
            u,
            scale,
            weapon.name(),
            &share,
            if frags > 0 {
                MINT
            } else {
                PAPER.gamma_multiply(0.6)
            },
        );
    }
    if total == 0 {
        paragraph(
            u,
            scale,
            "Frags counted from here on show here, by the weapon that scored them.",
            PAPER.gamma_multiply(0.8),
        );
    }
}

fn courses_tab(u: &mut Ui, scale: f32, settings: &Settings) {
    let career = &settings.career;
    heading(u, scale, "Course bests");
    if career.courses.is_empty() {
        paragraph(
            u,
            scale,
            "Ride a course, the Daily gorge or the firing range to set a best.",
            PAPER.gamma_multiply(0.8),
        );
    }
    let mut rows: Vec<_> = career.courses.iter().collect();
    let order = |c: crate::progression::Course| match c {
        crate::progression::Course::Run(map) => map as u8,
        crate::progression::Course::Range => 100,
        crate::progression::Course::Lap => 101,
    };
    rows.sort_by_key(|b| (order(b.course), b.level as u8, b.twist as u8));
    for best in rows {
        let mut value = Vec::new();
        if let Some(score) = best.best_score {
            value.push(format!("{score} pts"));
        }
        if let Some(seconds) = best.best_seconds {
            value.push(format!("{seconds:.1} s"));
        }
        value.push(format!("{}/{}", best.clears, best.runs));
        stat_row(u, scale, &best.label(), &value.join("  ·  "), MINT);
    }
    if !settings.course_medals.is_empty() {
        rule(u, scale);
        heading(u, scale, "Course medals");
        for (key, medal) in &settings.course_medals {
            // Kept as "Course/Level", such as "GorgeRun/Club".
            let (course, level) = key.split_once('/').unwrap_or((key, ""));
            let course = match course {
                "GorgeRun" => "Gorge Run",
                "Narrows" => "The Narrows",
                "Gallery" => "Gallop Gallery",
                other => other,
            };
            stat_row(
                u,
                scale,
                &format!("{course} · {level}"),
                medal.label(),
                ORANGE,
            );
        }
    }
}

/// The medal case: every match medal with how often it was earned, lit
/// once earned.
fn medal_case(p: &Panel<'_>, screen: Rect, base: f32, career: &Career) {
    let canvas = screen.width() / p.scale;
    let width = (canvas - 520.).clamp(300., 440.);
    let left = canvas - width - 24.;
    let top = base + 150.;
    let (columns, tile_h, gap) = (2, 66., 8.);
    let rows = Medal::ALL.len().div_ceil(columns);
    let height = 44. + rows as f32 * (tile_h + gap) + 6.;
    let painter = p.ui.painter();
    painter.rect_filled(
        p.rect(left, top, width, height),
        3.,
        Color32::from_rgba_unmultiplied(20, 30, 35, 236),
    );
    p.text(left + 16., top + 11., 21., "MEDAL CASE", MINT, true);
    let earned = Medal::ALL.iter().filter(|m| career.medal(**m) > 0).count();
    let summary = format!("{earned} of {} earned", Medal::ALL.len());
    painter.text(
        p.xy(left + width - 16., top + 15.),
        Align2::RIGHT_TOP,
        &summary,
        FontId::proportional(14. * p.scale),
        PAPER,
    );
    let tile_w = (width - 32. - gap) / columns as f32;
    let mut spoken = format!("Medal case. {summary}.");
    for (i, medal) in Medal::ALL.into_iter().enumerate() {
        let count = career.medal(medal);
        let x = left + 16. + (i % columns) as f32 * (tile_w + gap);
        let y = top + 44. + (i / columns) as f32 * (tile_h + gap);
        let tile = p.rect(x, y, tile_w, tile_h);
        let lit = count > 0;
        painter.rect_filled(
            tile,
            2.,
            if lit {
                Color32::from_rgb(49, 64, 69)
            } else {
                Color32::from_rgb(33, 44, 49)
            },
        );
        // The medal: a disc, orange once earned.
        let centre = p.xy(x + 26., y + tile_h * 0.5);
        painter.circle_filled(
            centre,
            15. * p.scale,
            if lit { ORANGE } else { Color32::from_gray(70) },
        );
        painter.circle_stroke(
            centre,
            11. * p.scale,
            Stroke::new(
                1.5 * p.scale,
                if lit { INK } else { Color32::from_gray(96) },
            ),
        );
        let name_ink = if lit {
            PAPER
        } else {
            PAPER.gamma_multiply(0.55)
        };
        let name = fitted(
            painter,
            medal.name(),
            &FontId::new(17. * p.scale, FontFamily::Name("Display".into())),
            name_ink,
            (tile_w - 58. - 40.) * p.scale,
        );
        painter.galley(p.xy(x + 50., y + 10.), name, name_ink);
        p.text(
            x + 50.,
            y + 36.,
            12.,
            &format!("+{} XP each", crate::progression::medal_xp(medal)),
            name_ink,
            false,
        );
        painter.text(
            p.xy(x + tile_w - 12., y + tile_h * 0.5),
            Align2::RIGHT_CENTER,
            if lit {
                format!("×{count}")
            } else {
                "—".to_owned()
            },
            FontId::new(24. * p.scale, FontFamily::Name("Display".into())),
            if lit { MINT } else { name_ink },
        );
        spoken.push_str(&format!(" {}, {count}.", medal.name()));
    }
    p.accessible_label(
        p.rect(left, top, width, height),
        egui::Id::new("medal case"),
        &spoken,
    );
}
