//! Drawing for rider progression: the XP card on the results pages, the
//! weekly challenges on the main menu and the garage's Progress tab.
use super::*;
use crate::level_rewards::{self as xp_rewards, Kind};
use crate::progression::{
    self as xp, MAX_LEVEL, Progress, Report, TITLES, is_prestige, level_progress, title_level,
    titles_open,
};

/// Width of the XP card, the same as the standings above it.
pub(super) const CARD_WIDTH: f32 = 314.;
/// Height the results standings leave for the XP card and its gap.
pub(super) const CARD_RESERVE: f32 = 190.;
const ROW: f32 = 16.;
const LINE: f32 = 19.;
/// The bar waits, then fills over this long.
const DELAY: f32 = 0.35;
const FILL: f32 = 1.6;

fn right(p: &Panel<'_>, x: f32, y: f32, size: f32, text: &str, color: Color32, display: bool) {
    p.ui.painter().text(
        p.xy(x, y),
        Align2::RIGHT_TOP,
        text,
        fonts::new(
            size * p.scale,
            if display {
                FontFamily::Name("Display".into())
            } else {
                FontFamily::Proportional
            },
        ),
        color,
    );
}

/// How far the bar has filled, 0 to 1.
fn filled(seconds: f32, reduce_motion: bool) -> f32 {
    if reduce_motion {
        return 1.;
    }
    let t = ((seconds - DELAY) / FILL).clamp(0., 1.);
    1. - (1. - t).powi(3)
}

fn star(p: &Panel<'_>, centre: Pos2, radius: f32, color: Color32) {
    let points = (0..10)
        .map(|i| {
            let angle = std::f32::consts::TAU * i as f32 / 10. - std::f32::consts::FRAC_PI_2;
            let r = if i % 2 == 0 { radius } else { radius * 0.45 };
            centre + vec2(angle.cos(), angle.sin()) * r * p.scale
        })
        .collect();
    p.ui.painter()
        .add(egui::Shape::convex_polygon(points, color, Stroke::NONE));
}

fn number(n: u32) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}

fn bar(p: &Panel<'_>, rect: Rect, fraction: f32, track: Color32, fill: Color32) {
    p.ui.painter().rect_filled(rect, 2., track);
    let width = rect.width() * fraction.clamp(0., 1.);
    if width > 0. {
        p.ui.painter().rect_filled(
            Rect::from_min_size(rect.min, vec2(width, rect.height())),
            2.,
            fill,
        );
    }
}

/// A rider plate's frame round a card (a level reward, on this machine
/// only). `weight` scales its lines: 1 on a card, less on a swatch.
pub(super) fn plate_frame(p: &Panel<'_>, rect: Rect, plate: Option<usize>, weight: f32) {
    use crate::level_rewards::{Frame, PLATES};
    let Some(plate) = plate.and_then(|i| PLATES.get(i)) else {
        return;
    };
    let [r, g, b] = plate.colour;
    let ink = Color32::from_rgb(r, g, b);
    let u = p.scale * weight;
    let painter = p.ui.painter();
    if matches!(plate.frame, Frame::Rim | Frame::Full) {
        painter.rect_stroke(rect, 3., Stroke::new(2. * u, ink), egui::StrokeKind::Inside);
    }
    if matches!(plate.frame, Frame::Band | Frame::Full) {
        painter.rect_filled(
            Rect::from_min_size(rect.min, vec2(rect.width(), 5. * u)),
            egui::CornerRadius {
                nw: 3,
                ne: 3,
                sw: 0,
                se: 0,
            },
            ink,
        );
    }
    if matches!(plate.frame, Frame::Corners | Frame::Full) {
        let arm = (14. * u).min(rect.width() * 0.4).min(rect.height() * 0.4);
        let inset = 1.5 * u;
        let stroke = Stroke::new(3. * u, ink);
        let r = rect.shrink(inset);
        for (corner, dx, dy) in [
            (r.left_top(), 1., 1.),
            (r.right_top(), -1., 1.),
            (r.left_bottom(), 1., -1.),
            (r.right_bottom(), -1., -1.),
        ] {
            painter.line_segment([corner, corner + vec2(arm * dx, 0.)], stroke);
            painter.line_segment([corner, corner + vec2(0., arm * dy)], stroke);
        }
    }
}

/// One line under the breakdown: what happened to the rider's progression.
struct Callout {
    text: String,
    note: String,
    kind: CalloutKind,
}
#[derive(Clone, Copy, PartialEq)]
enum CalloutKind {
    LevelUp,
    Title,
    /// A level reward unlocked: a colourway, plate or stage light.
    Unlocked,
    Done,
    Progress,
    /// The next level reward, last and first to give way.
    Next,
}

/// The height [`xp_card`] takes to show all it has to say once its bar
/// has filled: the level up, new titles and rewards, the challenges moved
/// on, and the next reward, in panel units.
pub(super) fn xp_card_want(p: &Panel<'_>, report: &Report) -> f32 {
    let callouts = usize::from(report.level_after() > report.level_before())
        + report.new_titles.len()
        + report
            .new_rewards
            .iter()
            .filter(|r| r.kind != Kind::Title)
            .count()
        + report.notes.len()
        + 1;
    let rows = report.items().len().div_ceil(2) as f32;
    let g1 = p.line_grow(22., true);
    let g2 = g1 + p.line_grow(20., true);
    let g3 = g2 + p.line_grow(12., false);
    let row = ROW + p.line_grow(13., false);
    let line_pitch = LINE + p.line_grow(15., true);
    100. + g3 + rows * row + 6. + callouts as f32 * line_pitch + 8.
}

/// The XP gained by a match, an animated level bar and what it unlocked.
/// `room` is the height available below `top`; the card condenses to fit.
pub(super) fn xp_card(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    room: f32,
    report: &Report,
    progress: &Progress,
    seconds: f32,
    reduce_motion: bool,
) -> f32 {
    let a = filled(seconds, reduce_motion);
    let gain = report.gain();
    let shown = report.xp_before + (gain as f32 * a).round() as u32;
    let (level, into, span) = level_progress(shown);
    let before = report.level_before();
    let after = report.level_after();
    let x = left + 16.;
    let wide = CARD_WIDTH - 32.;
    let items = report.items();
    let rows = items.len().div_ceil(2) as f32;

    let mut callouts = Vec::new();
    if level > before {
        callouts.push(Callout {
            text: format!("LEVEL UP  ·  LEVEL {level}"),
            note: String::new(),
            kind: CalloutKind::LevelUp,
        });
    }
    for &index in &report.new_titles {
        if level >= title_level(index) {
            callouts.push(Callout {
                text: format!("NEW TITLE  ·  {}", TITLES[index]),
                note: String::new(),
                kind: CalloutKind::Title,
            });
        }
    }
    for reward in &report.new_rewards {
        if reward.kind != Kind::Title && level >= reward.level {
            callouts.push(Callout {
                text: format!("UNLOCKED  ·  {}", reward.label()),
                note: String::new(),
                kind: CalloutKind::Unlocked,
            });
        }
    }
    for note in &report.notes {
        callouts.push(if note.completed {
            Callout {
                text: note.name.to_owned(),
                note: format!("DONE  +{} XP", note.xp),
                kind: CalloutKind::Done,
            }
        } else {
            Callout {
                text: note.name.to_owned(),
                note: format!("{} / {}  +{}", note.progress, note.goal, note.gained),
                kind: CalloutKind::Progress,
            }
        });
    }
    // Each line keeps a line height under the one above at the menu text
    // size: the level under the heading, the bar and its notes under the
    // level, the breakdown under them, its rows and the callouts apart.
    let g1 = p.line_grow(22., true);
    let g2 = g1 + p.line_grow(20., true);
    let g3 = g2 + p.line_grow(12., false);
    let row = ROW + p.line_grow(13., false);
    let line_pitch = LINE + p.line_grow(15., true);
    let listing = 100. + g3 + rows * row + 6.;
    let capacity = (((room - listing - 8.) / line_pitch).floor().max(1.)) as usize;
    // The next reward shows when there is room for it, and never counts as
    // hidden.
    if callouts.len() < capacity {
        callouts.push(Callout {
            text: xp_rewards::next_line(level),
            note: String::new(),
            kind: CalloutKind::Next,
        });
    }
    let hidden = callouts.len().saturating_sub(capacity);
    if hidden > 0 {
        let keep = capacity.saturating_sub(1);
        callouts.truncate(keep);
    }
    let lines = callouts.len() + usize::from(hidden > 0);
    let height = if lines == 0 {
        listing + 4.
    } else {
        listing + lines as f32 * line_pitch + 8.
    };
    let card = p.rect(left, top, CARD_WIDTH, height);
    p.ui.painter().rect_filled(card, 2., INK);
    plate_frame(p, card, progress.worn_plate(), 1.);

    p.text(x, top + 9., 22., "RIDER XP", MINT, true);
    right(
        p,
        left + CARD_WIDTH - 16.,
        top + 9.,
        22.,
        &format!("+{} XP", number(gain)),
        PAPER,
        true,
    );
    let level_text = format!("LEVEL {level}");
    p.text(x, top + 36. + g1, 20., &level_text, PAPER, true);
    if is_prestige(level) {
        let width =
            p.ui.painter()
                .layout_no_wrap(
                    level_text,
                    fonts::new(20. * p.scale, FontFamily::Name("Display".into())),
                    PAPER,
                )
                .size()
                .x
                / p.scale;
        star(p, p.xy(x + width + 14., top + 48. + g1), 8., ORANGE);
    }
    let title = progress.title_name().map_or("No title yet", |name| name);
    right(
        p,
        left + CARD_WIDTH - 16.,
        top + 40. + g1,
        15.,
        title,
        MINT,
        false,
    );
    let track = p.rect(x, top + 64. + g2, wide, 10.);
    bar(
        p,
        track,
        into as f32 / span as f32,
        Color32::from_gray(84),
        MINT,
    );
    if level > before && a < 1. {
        // A fresh level shows its own bar, so the wrap is easy to see.
        p.ui.painter().rect_stroke(
            track,
            2.,
            Stroke::new(1.5 * p.scale, ORANGE),
            egui::StrokeKind::Outside,
        );
    }
    let (left_note, right_note) = if level >= MAX_LEVEL {
        (format!("{} XP", number(shown)), "MAX LEVEL".to_owned())
    } else {
        (
            format!("{} / {} XP", number(into), number(span)),
            format!("Level {}", level + 1),
        )
    };
    p.text(x, top + 78. + g2, 12., &left_note, PAPER, false);
    right(
        p,
        left + CARD_WIDTH - 16.,
        top + 78. + g2,
        12.,
        &right_note,
        PAPER,
        false,
    );

    for (i, (label, value)) in items.iter().enumerate() {
        let column = (i % 2) as f32;
        let y = top + 100. + g3 + (i / 2) as f32 * row;
        let cx = x + column * 150.;
        let (text, ink) = if *value < 0 {
            (format!("−{}", -value), ORANGE)
        } else {
            (format!("+{value}"), MINT)
        };
        // The label keeps short of its value at the menu text size, cut
        // with an ellipsis when even the standard size runs into it.
        let value_w =
            p.ui.painter()
                .layout_no_wrap(text.clone(), fonts::proportional(13. * p.scale), ink)
                .size()
                .x
                / p.scale;
        p.fit_text(cx, y, 13., (label, ""), PAPER, false, 134. - value_w - 6.);
        right(p, cx + 134., y, 13., &text, ink, false);
    }

    let mut y = top + listing;
    for callout in &callouts {
        let line = p.rect(left + 8., y - 1., CARD_WIDTH - 16., line_pitch - 2.);
        let (ink, display) = match callout.kind {
            CalloutKind::LevelUp => {
                p.ui.painter().rect_filled(line, 2., ORANGE);
                (INK, true)
            }
            CalloutKind::Title => (ORANGE, true),
            CalloutKind::Unlocked => {
                p.ui.painter().rect_stroke(
                    line,
                    2.,
                    Stroke::new(1.5 * p.scale, MINT),
                    egui::StrokeKind::Inside,
                );
                (MINT, true)
            }
            CalloutKind::Done => (MINT, false),
            CalloutKind::Progress | CalloutKind::Next => (PAPER, false),
        };
        let size = if display { 15. } else { 13. };
        // The note's own width, which grows with the menu text size.
        let reserved = if callout.note.is_empty() {
            0.
        } else {
            let note = p.ui.painter().layout_no_wrap(
                callout.note.clone(),
                fonts::proportional(12.5 * p.scale),
                ink,
            );
            (note.size().x / p.scale + 10.).max(82.)
        };
        let font = if display {
            fonts::new(size * p.scale, FontFamily::Name("Display".into()))
        } else {
            fonts::proportional(size * p.scale)
        };
        let galley = fitted(
            p.ui.painter(),
            &callout.text,
            &font,
            ink,
            (wide - reserved) * p.scale,
        );
        p.ui.painter().galley(p.xy(x, y), galley, ink);
        if !callout.note.is_empty() {
            right(
                p,
                left + CARD_WIDTH - 16.,
                y,
                12.5,
                &callout.note,
                ink,
                false,
            );
        }
        y += line_pitch;
    }
    if hidden > 0 {
        p.text(x, y, 12., &format!("+{hidden} more"), PAPER, false);
    }

    let mut spoken = format!(
        "Rider XP. Plus {gain} XP. Level {after}. {}.",
        progress.title_name().unwrap_or("No title yet")
    );
    for (label, value) in &items {
        if *value < 0 {
            spoken.push_str(&format!(" {label}, {} XP held back.", -value));
        } else {
            spoken.push_str(&format!(" {label}, plus {value}."));
        }
    }
    if after > before {
        spoken.push_str(&format!(" Level up, level {after}."));
    }
    for &index in &report.new_titles {
        spoken.push_str(&format!(" New title, {}.", TITLES[index]));
    }
    for reward in report.new_rewards.iter().filter(|r| r.kind != Kind::Title) {
        spoken.push_str(&format!(
            " Unlocked, {}, in the garage's Rewards.",
            reward.label()
        ));
    }
    spoken.push_str(&format!(" {}.", xp_rewards::next_line(after)));
    for note in &report.notes {
        if note.completed {
            spoken.push_str(&format!(
                " Challenge complete, {}, plus {} XP.",
                note.name, note.xp
            ));
        } else {
            spoken.push_str(&format!(
                " Challenge progress, {}, {} of {}.",
                note.name, note.progress, note.goal
            ));
        }
    }
    p.announce(card, egui::Id::new("rider xp card"), &spoken);
    top + height
}

/// Level, title and this week's challenges, on the main menu, with the way
/// to the service record at its foot. Returns whether that was chosen.
pub(super) fn challenges_panel(
    p: &mut Panel<'_>,
    screen: Rect,
    settings: &Settings,
    now: u64,
) -> bool {
    let progress = &settings.progress;
    let scale = p.scale;
    let width = race::PROGRESS_WIDTH;
    let screen_w = screen.width() / p.scale;
    let left = screen_w - width - race::PROGRESS_MARGIN;
    let top = 76.;
    let compact = screen_w < 1100. || screen.width() < 800.;
    let expanded_id = egui::Id::new("home weekly challenges expanded");
    let expanded =
        p.ui.data(|data| data.get_temp::<bool>(expanded_id))
            .unwrap_or(false);
    let level = progress.level();
    let (_, into, span) = level_progress(progress.xp);
    let x = left + 14.;
    let room = width - 28.;
    let track = Color32::from_rgb(73, 87, 88);
    let title = progress.title_name().unwrap_or("No title yet");
    let xp_line = if level >= MAX_LEVEL {
        format!("{} XP  ·  Prestige", number(progress.xp))
    } else {
        format!(
            "{} / {} XP to level {}",
            number(into),
            number(span),
            level + 1
        )
    };
    let next = xp_rewards::next_line(level);
    let painter = p.ui.painter();
    let wrap_at = |text: &str, size: f32, ink: Color32, width: f32| {
        painter.layout(
            text.to_owned(),
            fonts::proportional(size * scale),
            ink,
            width * scale,
        )
    };
    let wrap = |text: &str, size, ink| wrap_at(text, size, ink, room);
    let height = |line: &egui::Galley| line.size().y / scale;
    let level_line = painter.layout_no_wrap(
        format!("LEVEL {level}"),
        fonts::new(23. * p.scale, FontFamily::Name("Display".into())),
        PAPER,
    );
    let prestige = is_prestige(level);
    let level_width = level_line.size().x / scale;
    let title_room = room - level_width - if prestige { 26. } else { 8. };
    let title_line = wrap_at(title, 14., MINT, title_room);
    let xp_galley = wrap(&xp_line, 13., PAPER);
    let reward = wrap(&next, 13., ORANGE);
    let header_h = height(&level_line).max(height(&title_line));
    let bar_y = top + 8. + header_h + 4.;
    let xp_y = bar_y + 12.;
    let reward_y = xp_y + height(&xp_galley) + 2.;
    let summary_end = reward_y + height(&reward) + 9.;
    let weekly_top = summary_end + if compact { 39. } else { 0. };
    let weekly = (!compact || expanded).then(|| {
        let days = wrap(&format!("{} d left", xp::days_left(now)), 12., PAPER);
        let heading = (!compact).then(|| {
            wrap_at(
                "WEEKLY CHALLENGES",
                14.,
                MINT,
                room - days.size().x / scale - 8.,
            )
        });
        let mut y = weekly_top + heading.as_deref().map_or(0., height).max(height(&days)) + 8.;
        let rows = progress.challenges(now).map(|view| {
            let ink = if view.done { MINT } else { PAPER };
            let label = wrap(view.def.name, 14., ink);
            let amount = if view.done {
                "DONE".to_owned()
            } else {
                format!("+{} XP", view.def.xp)
            };
            let amount = wrap(&amount, 12., if view.done { MINT } else { ORANGE });
            let count = wrap(&format!("{} / {}", view.progress, view.def.goal), 12., ink);
            let row_top = y;
            let meter_top = y + height(&label) + 2.;
            y = meter_top + height(&count).max(height(&amount)) + 9.;
            (view, ink, label, amount, count, row_top, meter_top, y)
        });
        (heading, days, rows, y)
    });
    let foot_y = weekly.as_ref().map_or(weekly_top, |(_, _, _, end)| *end);
    let panel = p.rect(left, top, width, foot_y - top + 42.);
    painter.rect_filled(panel, 3., Color32::from_rgba_unmultiplied(23, 34, 39, 245));
    plate_frame(p, panel, progress.worn_plate(), 1.);
    if prestige {
        star(
            p,
            p.xy(x + level_width + 11., top + 8. + height(&level_line) * 0.5),
            7.,
            ORANGE,
        );
    }
    let right_x = left + width - 14.;
    let aligned = |galley: &egui::Galley| right_x - galley.size().x / scale;
    painter.galley(
        p.xy(
            aligned(&title_line),
            top + 8. + (header_h - height(&title_line)) * 0.5,
        ),
        title_line,
        MINT,
    );
    painter.galley(p.xy(x, top + 8.), level_line, PAPER);
    bar(
        p,
        p.rect(x, bar_y, room, 6.),
        into as f32 / span as f32,
        track,
        MINT,
    );
    painter.galley(p.xy(x, xp_y), xp_galley, PAPER);
    painter.galley(p.xy(x, reward_y), reward, ORANGE);
    p.accessible_label(
        p.rect(left, top, width, summary_end - top),
        egui::Id::new("rider level"),
        &format!(
            "Rider level {level}, {}. {xp_line}. {next}.",
            progress.title_name().unwrap_or("no title yet")
        ),
    );
    if compact {
        let label = if expanded {
            "Hide weekly challenges"
        } else {
            "Weekly challenges"
        };
        let toggle = p.sized_button(expanded_id, x, summary_end, room, 32., label, false);
        toggle
            .ctx
            .accesskit_node_builder(toggle.id, |node| node.set_expanded(expanded));
        if toggle.clicked() {
            p.ui.data_mut(|data| data.insert_temp(expanded_id, !expanded));
            p.ui.request_repaint();
        }
    }
    if let Some((heading, days, rows, _)) = weekly {
        let painter = p.ui.painter();
        if let Some(heading) = heading {
            painter.galley(p.xy(x, weekly_top), heading, MINT);
        }
        painter.galley(p.xy(aligned(&days), weekly_top), days, PAPER);
        for (i, (view, ink, label, amount, count, y, meter, end)) in rows.into_iter().enumerate() {
            let amount_ink = if view.done { MINT } else { ORANGE };
            let count_x = aligned(&count) - amount.size().x / p.scale - 12.;
            let meter_y = meter + (height(&count) - 6.) * 0.5;
            painter.galley(p.xy(x, y), label, ink);
            painter.galley(p.xy(aligned(&amount), meter), amount, amount_ink);
            painter.galley(p.xy(count_x, meter), count, ink);
            bar(
                p,
                p.rect(x, meter_y, count_x - x - 9., 6.),
                view.progress as f32 / view.def.goal as f32,
                track,
                ink,
            );
            p.accessible_label(
                p.rect(x, y, room, end - y - 3.),
                egui::Id::new(("weekly challenge", i)),
                &format!(
                    "Weekly challenge {}, {}, {} of {}, {}",
                    i + 1,
                    view.def.name,
                    view.progress,
                    view.def.goal,
                    if view.done {
                        "complete".to_owned()
                    } else {
                        format!("reward {} XP", view.def.xp)
                    }
                ),
            );
        }
    }
    let foot = p.rect(x, foot_y, room, 31.);
    let mut row = p.ui.new_child(egui::UiBuilder::new().max_rect(foot));
    widgets::row_button(
        &mut row,
        p.scale,
        None,
        "Service record",
        "Service record: your career and medal case",
        (true, false),
    )
    .clicked()
}

/// A row of the Pause page's "This week" block at the standard text size.
const WEEK_ROW: f32 = 31.;

/// Where the Pause page's "This week" rows start under its title, and their
/// pitch: the standard layout, grown by the title's and the names' scaled
/// line heights.
fn week_rows(p: &Panel<'_>) -> (f32, f32) {
    (
        38. + p.line_grow(21., true),
        WEEK_ROW + p.line_grow(14., false),
    )
}

/// The height of the Pause page's "This week" block at the menu text size.
pub(super) fn week_height(p: &Panel<'_>) -> f32 {
    let (first, row) = week_rows(p);
    first + 3. * row + 4.
}

/// Pause: the week's three challenges, compact, with their progress bars.
/// `width` wide at (`left`, `top`).
pub(super) fn this_week(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    width: f32,
    settings: &Settings,
    now: u64,
) {
    let views = settings.progress.challenges(now);
    let panel = p.rect(left, top, width, week_height(p));
    let (first, row) = week_rows(p);
    p.ui.painter()
        .rect_filled(panel, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 240));
    let x = left + 16.;
    p.text(x, top + 9., 21., "THIS WEEK", MINT, true);
    right(
        p,
        left + width - 16.,
        top + 13.,
        13.,
        &format!("{} d left", xp::days_left(now)),
        PAPER,
        false,
    );
    let mut spoken = format!("This week's challenges, {} days left.", xp::days_left(now));
    for (i, view) in views.iter().enumerate() {
        let y = top + first + i as f32 * row;
        let ink = if view.done { MINT } else { PAPER };
        let count = if view.done {
            "DONE".to_owned()
        } else {
            format!("{} / {}", view.progress, view.def.goal)
        };
        // The name at the menu text size, as its count is.
        let font = fonts::proportional(14. * p.scale);
        let galley = fitted(
            p.ui.painter(),
            view.def.name,
            &font,
            ink,
            (width - 32. - 70. * fonts::factor()) * p.scale,
        );
        p.ui.painter().galley(p.xy(x, y), galley, ink);
        right(
            p,
            left + width - 16.,
            y,
            13.,
            &count,
            if view.done { MINT } else { ORANGE },
            false,
        );
        bar(
            p,
            p.rect(x, y + row - 11., width - 32., 5.),
            view.progress as f32 / view.def.goal as f32,
            Color32::from_gray(84),
            ink,
        );
        spoken.push_str(&format!(
            " {}, {} of {}{}.",
            view.def.name,
            view.progress,
            view.def.goal,
            if view.done { ", complete" } else { "" }
        ));
    }
    p.accessible_label(panel, egui::Id::new("this week"), &spoken);
}

/// The garage's Progress tab: the level bar, the ten titles and the one worn.
/// Each line keeps a line height under the one above at the menu text size;
/// the titles scroll in their room when that makes them taller than it.
pub(super) fn garage_tab(p: &mut Panel<'_>, base: f32, settings: &mut Settings) {
    let progress = &settings.progress;
    let level = progress.level();
    let (_, into, span) = level_progress(progress.xp);
    p.text(28., base + 141., 22., "Progress", INK, true);
    // Everything under the heading moves down by its growth, then by the
    // note's and the "Titles" heading's.
    let drop = p.line_grow(22., true);
    let level_text = format!("LEVEL {level}");
    p.text(28., base + 168. + drop, 40., &level_text, INK, true);
    if is_prestige(level) {
        star(p, p.xy(190., base + 192. + drop), 13., ORANGE);
        p.text(210., base + 183. + drop, 14., "PRESTIGE", INK, true);
    }
    right(
        p,
        425.,
        base + 178. + drop,
        22.,
        progress.title_name().unwrap_or("No title yet"),
        INK,
        true,
    );
    let track = p.rect(28., base + 222. + drop, 397., 14.);
    bar(
        p,
        track,
        into as f32 / span as f32,
        Color32::from_rgb(221, 209, 182),
        ORANGE,
    );
    p.ui.painter().rect_stroke(
        track,
        2.,
        Stroke::new(p.scale, INK),
        egui::StrokeKind::Outside,
    );
    let note = if level >= MAX_LEVEL {
        "Top level reached".to_owned()
    } else {
        format!(
            "{} / {} XP to level {}",
            number(into),
            number(span),
            level + 1
        )
    };
    p.text(28., base + 242. + drop, 14., &note, INK, false);
    right(
        p,
        425.,
        base + 242. + drop,
        14.,
        &format!("{} XP in all", number(progress.xp)),
        INK,
        false,
    );
    p.accessible_label(
        p.rect(28., base + 168. + drop, 397., 100.),
        egui::Id::new("progress summary"),
        &format!(
            "Rider level {level}. Title worn: {}. {note}. {} XP in all.",
            progress.title_name().unwrap_or("none yet"),
            progress.xp
        ),
    );
    let drop = drop + p.line_grow(14., false);
    p.text(28., base + 270. + drop, 18., "Titles", INK, true);
    // The hint keeps right of the heading: a larger text size gives back
    // its growth to fit.
    let heading = p.line_galley(28., 18., "Titles", INK, true, None).size().x / p.scale;
    let hint = p.line_galley(
        0.,
        12.,
        "Select a title to wear it. Select it again for the highest.",
        INK,
        false,
        Some((425. - 28. - heading - 10.) * p.scale),
    );
    p.ui.painter().galley(
        p.xy(425., base + 274. + drop) - vec2(hint.size().x, 0.),
        hint,
        INK,
    );
    // Each card: its name, and under it its level or lock, a line below.
    let top = base + 298. + drop + p.line_grow(18., true);
    let under = p.line_below((17., true), (11., false));
    let card = (under + p.line_h(11., false) + 2.).max(33.);
    let pitch = card + 3.;
    let open = titles_open(level);
    let worn = progress.worn_title();
    let chosen = progress.title.map(usize::from);
    let mut picked = None;
    let room = (base + 478. - top).max(pitch);
    scrolled(
        p,
        "garage titles",
        (28., top, 397., room),
        5. * pitch - 3.,
        |p| {
            for (i, name) in TITLES.iter().enumerate() {
                let (column, row) = (i / 5, i % 5);
                let (x, y) = (28. + column as f32 * 202., top + row as f32 * pitch);
                let rect = p.rect(x, y, 195., card);
                let id = egui::Id::new(("title", i));
                let unlocked = i < open;
                let on = worn == Some(i);
                let mut fill = Color32::TRANSPARENT;
                let mut ink = Color32::from_gray(120);
                if unlocked {
                    let response = p.ui.interact(rect, id, egui::Sense::click());
                    let label = if on {
                        format!(
                            "Title {name}, worn{}",
                            if chosen == Some(i) {
                                ""
                            } else {
                                ", highest unlocked"
                            }
                        )
                    } else {
                        format!("Wear title {name}")
                    };
                    accessible_button(&response, &label);
                    let lit = lit(&response);
                    fill = if on {
                        INK
                    } else if lit {
                        Color32::WHITE
                    } else {
                        Color32::from_rgb(221, 209, 182)
                    };
                    ink = if on { PAPER } else { INK };
                    if response.clicked() {
                        picked = Some(i);
                    }
                } else {
                    p.accessible_label(
                        rect,
                        id,
                        &format!("{name}, locked. Reach level {}.", title_level(i)),
                    );
                    p.ui.painter().rect_stroke(
                        rect,
                        2.,
                        Stroke::new(p.scale, Color32::from_gray(165)),
                        egui::StrokeKind::Inside,
                    );
                }
                if fill != Color32::TRANSPARENT {
                    p.ui.painter().rect_filled(rect, 2., fill);
                }
                let note = if unlocked {
                    if on {
                        "Worn".to_owned()
                    } else {
                        format!("Level {}", title_level(i))
                    }
                } else {
                    format!("Locked  ·  level {}", title_level(i))
                };
                // The name over its note, the two centred in the card.
                p.text_stack(
                    (y + card * 0.5, Some(card)),
                    &[
                        (x + 8., 17., name, ink, true, Some(179.)),
                        (x + 8., 11., &note, ink, false, Some(179.)),
                    ],
                );
            }
        },
    );
    if let Some(i) = picked {
        settings.progress.choose_title(i);
    }
}
