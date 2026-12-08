use super::*;

/// Keep the race programme controls in screen space and crop the match still independently.
pub(super) fn race_program(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    m: Menu<'_>,
) -> Option<Choice> {
    let stock = Color32::from_rgb(239, 223, 184);
    let carbon = Color32::from_rgb(35, 44, 40);
    let red = Color32::from_rgb(164, 56, 34);
    let green = Color32::from_rgb(49, 95, 86);
    let rule = Color32::from_rgb(160, 151, 122);
    let left = p.xy(390., 0.).x;
    if m.world_visible {
        // The arena shows through to the right of the card.
        p.ui.painter().rect_filled(
            Rect::from_min_max(screen.min, pos2(left, screen.bottom())),
            0.,
            stock,
        );
    } else {
        p.ui.painter().rect_filled(screen, 0., stock);
    }
    let art = Rect::from_min_max(pos2(left, screen.top()), screen.max);
    let aspect = art.width() / art.height();
    let source_aspect = m.menu_art.aspect_ratio();
    let half = vec2(
        (aspect / source_aspect).min(1.),
        (source_aspect / aspect).min(1.),
    ) * 0.5;
    // Keep the racing line and riders' feet in the wider crops.
    let center = pos2(0.5, 0.50 + (1. - 2. * half.y) * 0.15);
    if !m.world_visible {
        p.ui.painter().image(
            m.menu_art.id(),
            art,
            Rect::from_min_max(center - half, center + half),
            Color32::WHITE,
        );
    }
    let top = base + 30.;
    p.ui.painter().image(
        m.crest,
        p.rect(37., top, 65., 44.),
        Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
        Color32::WHITE,
    );
    p.text(112., top + 8., 17., "THE COOP", carbon, true);
    p.text(112., top + 27., 12., "SALT FLATS CIRCUIT", green, false);
    let line = |p: &Panel<'_>, y: f32, color: Color32, w: f32| {
        p.ui.painter().line_segment(
            [p.xy(40., y), p.xy(349., y)],
            Stroke::new(w * p.scale, color),
        )
    };
    line(p, top + 53., carbon, 2.);
    p.text(35., base + 79., 75., "PECKING", carbon, true);
    p.text(35., base + 136., 80., "ORDER", red, true);
    let cup_id = m.settings.heat_cup();
    let cup_def = crate::cup::def(cup_id);
    let cup = m.settings.cup_at(cup_id);
    let stage = cup.stage();
    // The Cup is the single-player road; the standard match leads.
    let cup_label = match stage {
        0 => cup_def.name.to_owned(),
        3 => "Your Cup results".to_owned(),
        _ => format!("Continue the {}", cup_def.name),
    };
    let new_rewards = m.settings.rewards_unseen() != 0;
    let mut selected = p
        .primary_button(40., base + 230., 309., "Ride  ·  Speed kills")
        .then_some(Choice::Ride);
    p.text(
        41.,
        base + 278.,
        14.,
        &format!(
            "{}  /  {}",
            m.settings.ride_field_label(),
            m.settings.map.title().to_uppercase()
        ),
        green,
        true,
    );
    if new_rewards {
        p.text(262., base + 278., 14., "NEW REWARD", red, true);
    }
    let entries = [
        (cup_label.as_str(), Choice::CupCard),
        ("Arena skirmish", Choice::SelectSkirmish),
        ("Courses", Choice::Courses),
        ("Rider garage", Choice::Garage),
        ("Host a match", Choice::SelectHost),
        ("Settings", Choice::Settings),
        ("Quit", Choice::Quit),
    ];
    // Signed in: the persona's first name; else the way in.
    let account_label = match &m.account.name {
        Some(name) => {
            let first = name.split_whitespace().next().unwrap_or(name);
            let first = crate::account::clean(first);
            if first.chars().count() > 10 {
                format!("{}…", first.chars().take(9).collect::<String>())
            } else {
                first
            }
        }
        None => "My Signet".to_owned(),
    };
    let row_step = if m.status.is_empty() { 48. } else { 42. };
    for (i, (label, choice)) in entries.into_iter().enumerate() {
        let y = base + 305. + i as f32 * row_step;
        let row = |x: f32, w: f32, title: &str, said: &str, primary: bool| {
            let rect = p.rect(x, y, w, 40.);
            let action =
                p.ui.interact(rect, egui::Id::new(title), egui::Sense::click());
            accessible_button(&action, said);
            let active = primary || action.hovered() || action.has_focus();
            if active {
                p.ui.painter()
                    .rect_filled(rect, 0., if primary { red } else { green });
            } else {
                p.ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    Stroke::new(p.scale, rule),
                );
            }
            p.text(
                x + 8.,
                y + if w < 140. && title.len() > 11 { 5. } else { 3. },
                if w < 140. && title.len() > 11 {
                    19.
                } else {
                    24.
                },
                title,
                if active { stock } else { carbon },
                true,
            );
            if w > 200. && choice != Choice::Quit {
                let right = p.xy(x + w - 18., y + 21.);
                let pen = Stroke::new(p.scale * 1.7, if active { stock } else { green });
                for (a, b) in [
                    (vec2(-10., 0.), vec2(2., 0.)),
                    (vec2(-3., -5.), vec2(2., 0.)),
                    (vec2(-3., 5.), vec2(2., 0.)),
                ] {
                    p.ui.painter()
                        .line_segment([right + a * p.scale, right + b * p.scale], pen);
                }
            }
            (action.clicked(), rect)
        };
        // Make the left item first so Tab and the D-pad read each row left to right.
        let (width, beside) = match choice {
            Choice::Garage => (171., Some((220., 129., "Replays", Choice::ReplayLibrary))),
            Choice::Courses => (171., Some((220., 129., "Field guide", Choice::FieldGuide))),
            Choice::SelectSkirmish => (
                171.,
                Some((220., 129., "Basic training", Choice::BasicTraining)),
            ),
            Choice::Settings => (
                171.,
                Some((220., 129., account_label.as_str(), Choice::Account)),
            ),
            Choice::SelectHost => (171., Some((220., 129., "Join a match", Choice::Browse))),
            _ => (309., None),
        };
        if row(40., width, label, label, false).0 {
            selected = Some(choice);
        }
        if let Some((x, w, title, action)) = beside {
            // The account button carries what waits: invites, friend
            // requests and "added you".
            let count = (action == Choice::Account)
                .then(|| notify::waiting(m.account))
                .filter(|&n| n > 0);
            let said = match count {
                Some(n) => format!("{title} · {n} waiting"),
                None => title.to_owned(),
            };
            let (clicked, rect) = row(x, w, title, &said, false);
            if clicked {
                selected = Some(action);
            }
            if let Some(n) = count {
                let centre = rect.right_top() + vec2(-14., 2.) * p.scale;
                p.ui.painter().circle_filled(centre, 12. * p.scale, red);
                p.ui.painter().text(
                    centre,
                    Align2::CENTER_CENTER,
                    if n > 9 {
                        "9+".to_owned()
                    } else {
                        n.to_string()
                    },
                    FontId::new(15. * p.scale, FontFamily::Name("Display".into())),
                    stock,
                );
            }
        }
    }
    progress::challenges_panel(p, screen, m.settings, m.now);
    if p.fullscreen_button(screen, m.settings) {
        selected = Some(Choice::Fullscreen);
    }
    if !m.status.is_empty() {
        let bounds = p.rect(40., base + 607., 309., 55.);
        let painter = p.ui.painter().with_clip_rect(bounds);
        let message = painter.layout(
            m.status.to_owned(),
            FontId::proportional(14. * p.scale),
            red,
            bounds.width(),
        );
        painter.galley(bounds.min, message, red);
        p.announce(bounds, egui::Id::new("programme status"), m.status);
    }
    selected
}
