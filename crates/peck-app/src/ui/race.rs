use super::*;

pub(super) const CARD_WIDTH: f32 = 390.;
pub(super) const PROGRESS_WIDTH: f32 = 304.;
pub(super) const PROGRESS_MARGIN: f32 = 18.;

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
    let left = p.xy(CARD_WIDTH, 0.).x.min(screen.right());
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
    if !m.world_visible && art.is_positive() {
        p.ui.painter().image(
            m.menu_art.id(),
            art,
            still_crop(screen, art, m.menu_art.aspect_ratio()),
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
    // The crest's lockup sits between the crest and the rule under it: it
    // holds two lines up to Largest text, its second a line height below
    // the first.
    held_at_largest(|| {
        p.text(112., top + 8., 17., "THE COOP", carbon, true);
        let below = top + 27. + p.line_grow(17., true);
        p.text(112., below, 12., "SALT FLATS CIRCUIT", green, false);
    });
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
        false,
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
    // Each column's labels share one size: the largest at which every one
    // of them fits its row, as measured.
    let half_rows = [
        "Arena skirmish",
        "Courses",
        "Rider garage",
        "Host a match",
        "Settings",
    ];
    let right_rows = [
        "Replays",
        "Field guide",
        "Basic training",
        account_label.as_str(),
        "Join a match",
    ];
    let full_rows = [cup_label.as_str(), "Quit"];
    let fit = |titles: &[&str], room: f32| home_label_size(p, titles, room);
    let left_size =
        fit(&half_rows, 171. - LABEL_ROOM).min(fit(&full_rows, 309. - LABEL_ROOM - 30.));
    // The account's row also holds its waiting count.
    let badge = if notify::waiting(m.account) > 0 {
        28.
    } else {
        0.
    };
    let right_size = fit(&right_rows, 129. - LABEL_ROOM)
        .min(fit(&[account_label.as_str()], 129. - LABEL_ROOM - badge));
    for (i, (label, choice)) in entries.into_iter().enumerate() {
        let y = base + 305. + i as f32 * row_step;
        let row = |x: f32, w: f32, title: &str, said: &str, primary: bool| {
            let rect = p.rect(x, y, w, 40.);
            let action =
                p.ui.interact(rect, egui::Id::new(title), egui::Sense::click());
            accessible_button(&action, said);
            let active = primary || lit(&action);
            if active {
                p.ui.painter()
                    .rect_filled(rect, 0., if primary { red } else { green });
            } else {
                p.ui.painter().line_segment(
                    [rect.left_bottom(), rect.right_bottom()],
                    Stroke::new(p.scale, rule),
                );
            }
            let size = if x > 40. { right_size } else { left_size };
            // The label stands in the middle of its row by its glyph box.
            p.text_level(
                (x + 8., y + 20., None, Some(40.)),
                size,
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
                // Inside the row, so the count never leaves its button,
                // level with its label: both stand on the row's middle.
                let centre = pos2(rect.right() - 16. * p.scale, rect.center().y);
                p.ui.painter().circle_filled(centre, 11. * p.scale, red);
                let font = fonts::new(15. * p.scale, FontFamily::Name("Display".into()));
                let count = p.ui.painter().layout_no_wrap(
                    if n > 9 {
                        "9+".to_owned()
                    } else {
                        n.to_string()
                    },
                    font.clone(),
                    stock,
                );
                let at = pos2(
                    centre.x - count.size().x * 0.5,
                    widgets::centred_top(p.ui.painter(), &font, rect),
                );
                p.ui.painter().galley(at, count, stock);
            }
        }
    }
    if progress::challenges_panel(p, screen, m.settings, m.now) {
        selected = Some(Choice::ServiceRecord);
    }
    if let Some(notice) = m.update
        && update_chip(p, screen, notice)
    {
        selected = Some(Choice::DownloadUpdate);
    }
    if p.fullscreen_button(screen, m.settings) {
        selected = Some(Choice::Fullscreen);
    }
    version_corner(p, screen);
    if !m.status.is_empty() {
        let bounds = p.rect(40., base + 607., 309., 55.);
        let painter = p.ui.painter().with_clip_rect(bounds);
        let message = fit_layout(
            &painter,
            m.status.to_owned(),
            fonts::proportional(14. * p.scale),
            red,
            bounds.width(),
        );
        painter.galley(bounds.min, message, red);
        p.announce(bounds, egui::Id::new("programme status"), m.status);
    }
    selected
}

/// The build's version, small in Home's bottom-right corner.
fn version_corner(p: &mut Panel<'_>, screen: Rect) {
    let line = super::version_corner();
    let galley = p.line_galley(0., 13., &line, PAPER, false, None);
    let size = galley.size() / p.scale;
    let (right, bottom) = (
        screen.width() / p.scale - 18.,
        screen.height() / p.scale - 10.,
    );
    let at = p.xy(right - size.x, bottom - size.y);
    let back = Rect::from_min_size(at, galley.size()).expand(4. * p.scale);
    p.ui.painter().rect_filled(back, 3., INK);
    p.ui.painter().galley(at, galley, PAPER);
    p.announce(
        back,
        egui::Id::new("version corner"),
        &format!("Version {line}"),
    );
}

fn still_crop(screen: Rect, art: Rect, source_aspect: f32) -> Rect {
    let (left, right) = home_backdrop_gap((art.left() - screen.left()) / screen.width());
    let target = pos2(
        screen.left() + (left + right) * screen.width() * 0.5,
        screen.center().y,
    );
    // The foreground rider in the Coop still, between the rider's visor and the bird's eyes.
    let anchor = vec2(0.62, 0.58);
    // Keep covering the arena side of the screen as the portrait shifts left.
    let width = ((target.x - art.left()) / anchor.x)
        .max((art.right() - target.x) / (1. - anchor.x))
        .max((target.y - art.top()) * source_aspect / anchor.y)
        .max((art.bottom() - target.y) * source_aspect / (1. - anchor.y));
    let size = vec2(width, width / source_aspect);
    let origin = target - anchor * size;
    let uv = |point: Pos2| {
        let at = (point - origin) / size;
        pos2(at.x.clamp(0., 1.), at.y.clamp(0., 1.))
    };
    Rect::from_min_max(uv(art.min), uv(art.max))
}

/// Home's quiet "a newer version is out" chip, over the art at the top left.
/// Its Download opens the release page; an apt install is told to run its
/// software updates instead. True when Download is pressed.
fn update_chip(p: &mut Panel<'_>, screen: Rect, notice: &crate::update::Notice) -> bool {
    let (x, y) = (CARD_WIDTH + 16., 18.);
    let w = (screen.width() / p.scale - x - 276.).min(330.);
    if w < 180. {
        return false;
    }
    let title = format!("Pecking Order {} is out", notice.version);
    let h = if notice.apt { 52. } else { 40. };
    p.ui.painter().rect_filled(p.rect(x, y, w, h), 3., INK);
    if notice.apt {
        p.text_in((x + 12., y + 6., w - 24.), 16., &title, MINT, true);
        p.text_in(
            (x + 12., y + 29., w - 24.),
            13.,
            "Run your software updates to get it.",
            PAPER,
            false,
        );
        p.announce(
            p.rect(x, y, w, h),
            egui::Id::new("update chip"),
            &format!("{title}. Run your software updates to get it."),
        );
        return false;
    }
    let button_w = 104.;
    p.text_in(
        (x + 12., y + 9., w - button_w - 30.),
        16.,
        &title,
        MINT,
        true,
    );
    p.announce(
        p.rect(x, y, w - button_w - 18., h),
        egui::Id::new("update chip"),
        &title,
    );
    let download = p.small_button(
        egui::Id::new("update download"),
        x + w - button_w - 7.,
        y + 7.,
        button_w,
        "Download",
        true,
    );
    accessible_name(
        download.clone(),
        &format!("Download Pecking Order {}", notice.version),
    );
    download.clicked()
}

/// The Home rows' label size, when it fits.
const HOME_LABEL: f32 = 24.;
/// A Home row's label inset and the clear space at its right end.
const LABEL_ROOM: f32 = 16.;

/// The largest label size, up to [`HOME_LABEL`], at which every one of
/// `titles` fits in `room` (panel units), as the display face measures them.
fn home_label_size(p: &Panel<'_>, titles: &[&str], room: f32) -> f32 {
    let painter = p.ui.painter();
    let width = |title: &str, size: f32| {
        painter
            .layout_no_wrap(
                title.to_owned(),
                fonts::new(size * p.scale, FontFamily::Name("Display".into())),
                INK,
            )
            .size()
            .x
    };
    let mut size = HOME_LABEL;
    while size > 15. && titles.iter().any(|t| width(t, size) > room * p.scale) {
        size -= 0.5;
    }
    size
}

#[cfg(test)]
mod tests {
    use super::*;

    fn context() -> (egui::Context, egui::TextureHandle) {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "barlow".into(),
            std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
                "../../../../assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf"
            ))),
        );
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), vec!["barlow".into()]);
        ctx.set_fonts(fonts);
        ctx.enable_accesskit();
        let blank = ctx.load_texture(
            "blank",
            egui::ColorImage::new([1, 1], vec![INK]),
            Default::default(),
        );
        (ctx, blank)
    }

    fn press(key: egui::Key) -> Vec<egui::Event> {
        [true, false]
            .map(|pressed| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: Default::default(),
            })
            .to_vec()
    }

    fn visible(output: &egui::FullOutput, label: &str) -> bool {
        output.shapes.iter().any(|clipped| {
            let egui::Shape::Text(text) = &clipped.shape else {
                return false;
            };
            let ink = text.galley.mesh_bounds.translate(text.pos.to_vec2());
            text.galley.text() == label && clipped.clip_rect.expand(0.5).contains_rect(ink)
        })
    }

    #[test]
    fn compact_home_reveals_unabridged_weekly_objectives_with_menu_focus() {
        for size in [vec2(660., 440.), vec2(640., 360.)] {
            let (ctx, blank) = context();
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let mut shot = account::tests::shot(Page::Home, AccountView::default());
            shot.settings.accessibility.text_size = TextSize::Huge;
            let progress = &shot.settings.progress;
            shot.now = (0..27)
                .map(|week| 1_765_324_800 + week * 604_800)
                .max_by_key(|&now| {
                    progress
                        .challenges(now)
                        .map(|view| view.def.name.len())
                        .iter()
                        .sum::<usize>()
                })
                .unwrap();
            let objectives = progress.challenges(shot.now).map(|view| view.def.name);
            let next = crate::level_rewards::next_line(progress.level());
            let start = paint_page(&ctx, screen, &mut shot, &blank);
            assert!(visible(&start, &next));
            assert!(visible(&start, "Service record"));
            assert!(objectives.iter().all(|label| !visible(&start, label)));

            let toggle = egui::Id::new("home weekly challenges expanded");
            for _ in 0..24 {
                if ctx.memory(|memory| memory.has_focus(toggle)) {
                    break;
                }
                paint_page_with(&ctx, screen, &mut shot, &blank, press(egui::Key::Tab));
            }
            assert!(ctx.memory(|memory| memory.has_focus(toggle)));
            // The desktop translates pad A into the same Enter event.
            paint_page_with(&ctx, screen, &mut shot, &blank, press(egui::Key::Enter));
            let expanded = paint_page(&ctx, screen, &mut shot, &blank);
            assert!(visible(&expanded, "Hide weekly challenges"));
            assert!(visible(&expanded, &next));
            assert!(visible(&expanded, "Service record"));
            for label in objectives {
                assert!(visible(&expanded, label), "{size:?} clipped {label}");
            }
            assert!(ctx.memory(|memory| memory.has_focus(toggle)));
        }
    }

    #[test]
    fn the_opening_skip_remains_visible_at_huge_text() {
        let (ctx, blank) = context();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(660., 440.));
        let mut shot = account::tests::shot(Page::Intro, AccountView::default());
        shot.settings.accessibility.text_size = TextSize::Huge;
        shot.settings.accessibility.reduce_motion = true;
        for (pad, label) in [
            (false, "Skip opening   [Space]"),
            (true, "Skip opening   [A]"),
        ] {
            shot.settings.controller_active = pad;
            let output = paint_page(&ctx, screen, &mut shot, &blank);
            assert!(visible(&output, label));
        }
    }

    #[test]
    fn home_still_leaves_the_visor_and_eyes_between_the_cards() {
        for size in [vec2(1280., 720.), vec2(660., 440.), vec2(640., 360.)] {
            let screen = Rect::from_min_size(Pos2::ZERO, size);
            let card = CARD_WIDTH * interface_scale(size, false);
            let art = Rect::from_min_max(pos2(card, 0.), screen.max);
            let uv = still_crop(screen, art, 1280. / 1152.);
            let (left, right) = home_backdrop_gap(card / size.x);
            for portrait_x in [0.565, 0.657] {
                let x = art.left() + art.width() * (portrait_x - uv.left()) / uv.width();
                assert!((left..right).contains(&(x / size.x)), "{size:?} {x}");
            }
        }
    }
}

#[cfg(test)]
mod version_tests {
    use super::super::account::tests::{shot, texts};
    use super::*;

    /// Home's corner and Settings both say which build this is.
    #[test]
    fn home_and_settings_show_the_version() {
        let this = crate::update::THIS;
        let rules = peck_session::VERSION.to_string();
        let home = texts(&mut shot(Page::Home, AccountView::default()));
        assert!(
            home.iter()
                .any(|t| t == &format!("Version {this} · rules {rules}")),
            "{home:?}"
        );
        let settings = texts(&mut shot(Page::Settings, AccountView::default()));
        assert!(
            settings
                .iter()
                .any(|t| t == &format!("Version {this} (rules {rules})")),
            "{settings:?}"
        );
    }
}
