use super::*;

/// The library's rows: the part to press to watch, then Keep and Delete.
const ROW_W: f32 = 610.;
const ROW_H: f32 = 54.;
const KEEP_W: f32 = 64.;
const DELETE_W: f32 = 84.;
const GAP: f32 = 6.;

pub(super) fn replay_library(
    p: &mut Panel<'_>,
    screen: Rect,
    base: f32,
    m: Menu<'_>,
) -> Option<Choice> {
    use crate::viewer::ReplayKind;
    let height = screen.height() / p.scale;
    p.ui.painter()
        .rect_filled(p.rect(0., 0., 687., height), 0., PAPER);
    p.text(26., base + 32., 52., "REPLAYS", INK, true);
    let (_, entered) = widgets::text_field(
        p,
        [264., base + 60., 252., 31.],
        m.replay_path,
        "Path to a .peck recording",
        (
            "Recording file path",
            pad_keyboard::Field::link("RECORDING FILE"),
        ),
    );
    if p.button(527., base + 55., 129., "Open file", false) || entered {
        return Some(Choice::OpenRecording);
    }
    if m.can_drop_recordings {
        let drop_hint = "Or drop a .peck recording here to watch it.";
        p.text(264., base + 96., 14., drop_hint, INK, false);
        p.accessible_label(
            p.rect(264., base + 96., 392., 20.),
            egui::Id::new("replay drop hint"),
            drop_hint,
        );
    }
    let filter_id = egui::Id::new("replay filters");
    let (mut mode, mut arena) = p.ui.data(|data| {
        data.get_temp::<(Option<ReplayKind>, Option<peck_session::ArenaId>)>(filter_id)
            .unwrap_or_default()
    });
    let scale = p.scale;
    let modes = [
        (None, "All modes"),
        (Some(ReplayKind::Solo), "Solo"),
        (Some(ReplayKind::Lan), "LAN"),
        (Some(ReplayKind::Practice), "Movement course"),
        (Some(ReplayKind::TargetPractice), "Firing range"),
    ];
    let arenas: Vec<(Option<peck_session::ArenaId>, &str)> = std::iter::once((None, "All arenas"))
        .chain(
            peck_session::ArenaId::ALL
                .into_iter()
                // Nine arenas share the row: each by one word.
                .map(|map| (Some(map), arena::short_name(map))),
        )
        .collect();
    p.ui.scope_builder(
        egui::UiBuilder::new().max_rect(p.rect(28., base + 120., 628., 30.)),
        |ui| {
            widgets::choices(
                ui,
                scale,
                None,
                &mut mode,
                &modes,
                |text| format!("Show {text} replays"),
                &widgets::ON_PAPER,
            )
        },
    );
    p.ui.scope_builder(
        egui::UiBuilder::new().max_rect(p.rect(28., base + 156., 628., 30.)),
        |ui| {
            widgets::choices(
                ui,
                scale,
                None,
                &mut arena,
                &arenas,
                |text| format!("Show replays on {text}"),
                &widgets::ON_PAPER,
            )
        },
    );
    p.ui.data_mut(|data| data.insert_temp(filter_id, (mode, arena)));
    let unreadable = m.replay_unreadable.filter(|u| !u.paths.is_empty());
    let list_bottom = if unreadable.is_some() { 534. } else { 575. };
    let bounds = p.rect(28., base + 196., 628., list_bottom - 196.);
    let mut choice = None;
    let visible_entries: Vec<_> = m
        .saved_replays
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            mode.is_none_or(|kind| entry.kind == kind) && arena.is_none_or(|map| entry.arena == map)
        })
        .collect();
    if visible_entries.is_empty() {
        p.text(
            28.,
            base + 198.,
            19.,
            if m.replay_scan {
                "Loading recordings…"
            } else if mode.is_some() || arena.is_some() {
                "No recordings match these filters."
            } else {
                "Play a match to save a replay."
            },
            INK,
            false,
        );
    } else {
        let now = std::time::SystemTime::now();
        // A row stands as tall as its title and the line under it at the
        // menu text size.
        let grow = (p.line_grow(22., true), p.line_grow(15., false));
        let row_h = ROW_H + grow.0 + grow.1;
        let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(bounds));
        body.spacing_mut().item_spacing.y = 5. * scale;
        choice = egui::ScrollArea::vertical()
            .id_salt((
                "saved-replays",
                mode.map(|kind| kind as u8),
                arena.map(|map| map as u8),
            ))
            .max_height(bounds.height())
            .show_rows(
                &mut body,
                row_h * scale,
                visible_entries.len(),
                |ui, visible| {
                    let mut choice = None;
                    for row_index in visible {
                        let (index, entry) = visible_entries[row_index];
                        if let Some(picked) = replay_row(ui, (scale, grow), now, index, entry) {
                            choice = Some(picked);
                        }
                    }
                    choice
                },
            )
            .inner;
    }
    if let Some(unreadable) = unreadable {
        let label = unreadable.label();
        p.fit_text(28., base + 549., 15., (&label, ""), INK, false, 486.);
        p.accessible_label(
            p.rect(28., base + 547., 486., 22.),
            egui::Id::new("unreadable recordings"),
            &label,
        );
        if p.confirm_button(527., base + 539., 129., "Remove", "Sure?") {
            choice = Some(Choice::RemoveUnreadable);
        }
    }
    if !m.status.is_empty() {
        let bounds = p.rect(302., base + 587., 354., 46.);
        let message = fit_layout(
            p.ui.painter(),
            m.status.to_owned(),
            fonts::proportional(15. * p.scale),
            INK,
            bounds.width(),
        );
        p.ui.painter()
            .with_clip_rect(bounds)
            .galley(bounds.min, message, INK);
        p.announce(bounds, egui::Id::new("replay library error"), m.status);
    }
    if chip(p, [28., base + 587., 126., 34.], "Main menu", false) {
        return Some(Choice::Home);
    }
    if !m.replay_scan && chip(p, [162., base + 587., 128., 34.], "Refresh list", false) {
        return Some(Choice::ReplayLibrary);
    }
    choice
}

/// "1:59", "<1 s", "1:02:03".
fn length(ticks: u32) -> String {
    let secs = ticks / peck_session::HZ;
    if secs == 0 {
        "<1 s".into()
    } else if secs < 3600 {
        format!("{}:{:02}", secs / 60, secs % 60)
    } else {
        format!("{}:{:02}:{:02}", secs / 3600, secs / 60 % 60, secs % 60)
    }
}

/// One saved replay: arena and age over what it was and how it went, to
/// press to watch; then Keep and Delete.
fn replay_row(
    ui: &mut Ui,
    (scale, grow): (f32, (f32, f32)),
    now: std::time::SystemTime,
    index: usize,
    entry: &crate::viewer::SavedReplay,
) -> Option<Choice> {
    let row_h = ROW_H + grow.0 + grow.1;
    let (row, _) = ui.allocate_exact_size(vec2(ROW_W, row_h) * scale, egui::Sense::hover());
    let watch_w = ROW_W - KEEP_W - DELETE_W - 2. * GAP;
    let watch = Rect::from_min_size(row.min, vec2(watch_w, row_h) * scale);
    let key = egui::Id::new(("saved replay", &entry.path));
    let response = ui.interact(watch, key.with("watch"), egui::Sense::click());
    note_hover(&response);
    let selected = lit(&response);
    let foreground = if selected { PAPER } else { INK };
    let fill = if selected {
        INK
    } else {
        Color32::from_rgb(226, 213, 188)
    };
    let painter = ui.painter().with_clip_rect(watch);
    painter.rect_filled(watch, 2., fill);
    let age = entry.age(now);
    // The title over its detail line, the two centred in the row by their
    // glyph boxes: `drop` moves both (and the age beside the title) down
    // from where they stand at the row's top.
    let title_font = fonts::new(22. * scale, FontFamily::Name("Display".into()));
    let detail_font = fonts::proportional(15. * scale);
    let block = (
        3. * scale + widgets::glyph_box(&painter, &title_font).min,
        (31. + grow.0) * scale + widgets::glyph_box(&painter, &detail_font).max,
    );
    let drop = watch.height() * 0.5 - (block.0 + block.1) * 0.5;
    let age_galley = painter.layout_no_wrap(
        age.clone(),
        fonts::proportional(15. * scale),
        if selected { MINT } else { INK },
    );
    let age_at = pos2(
        watch.right() - 12. * scale - age_galley.size().x,
        watch.top() + 8. * scale + drop,
    );
    let title_room = age_at.x - watch.left() - 24. * scale;
    let title = fitted(
        &painter,
        entry.arena.title(),
        &title_font,
        foreground,
        title_room,
    );
    painter.galley(
        watch.min + vec2(12. * scale, 3. * scale + drop),
        title,
        foreground,
    );
    painter.galley(age_at, age_galley, if selected { MINT } else { INK });
    let mut line = entry.summary();
    if let Some(ticks) = entry.duration {
        line.push_str("  ·  ");
        line.push_str(&length(ticks));
    }
    if entry.interrupted {
        line.push_str("  ·  Partial file");
    }
    let detail = fitted(
        &painter,
        &line,
        &detail_font,
        foreground,
        watch.width() - 24. * scale,
    );
    painter.galley(
        watch.min + vec2(12. * scale, (31. + grow.0) * scale + drop),
        detail,
        foreground,
    );
    let kept = entry.starred();
    accessible_button(
        &response,
        &format!(
            "{}, {line}{}, {age}",
            entry.arena.title(),
            if kept { ", kept" } else { "" }
        ),
    );
    let name = entry.path.file_stem().unwrap_or_default().to_string_lossy();
    let mut choice = response
        .on_hover_text(name)
        .clicked()
        .then_some(Choice::WatchRecording(index));
    let button_top = row.top() + (row_h - 26.) * 0.5 * scale;
    let keep_rect = Rect::from_min_size(
        pos2(watch.right() + GAP * scale, button_top),
        vec2(KEEP_W, 26.) * scale,
    );
    let delete_rect = Rect::from_min_size(
        pos2(keep_rect.right() + GAP * scale, button_top),
        vec2(DELETE_W, 26.) * scale,
    );
    // Children inside the row: the row alone moves the list's cursor on.
    let mut keep = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(keep_rect)
            .id_salt(key.with("keep")),
    );
    let said = if kept {
        "Kept: press to let the trim remove it"
    } else {
        "Keep this replay: the trim never removes it"
    };
    let label = if kept { "Kept" } else { "Keep" };
    if widgets::row_button(&mut keep, scale, Some(KEEP_W), label, said, (true, kept)).clicked() {
        choice = Some(Choice::KeepRecording(index));
    }
    let mut delete = ui.new_child(
        egui::UiBuilder::new()
            .max_rect(delete_rect)
            .id_salt(key.with("delete button")),
    );
    if widgets::confirm_row_button(
        &mut delete,
        scale,
        DELETE_W,
        ("Delete", "Sure?"),
        &format!("Delete this replay of {}", entry.arena.title()),
        key.with("delete"),
    ) {
        choice = Some(Choice::DeleteRecording(index));
    }
    choice
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::replay_files::{ReplayMeta, ReplayResult, Unreadable};
    use crate::viewer::{ReplayKind, SavedReplay};
    use std::time::{Duration, SystemTime};

    /// A library with a kept LAN match, a solo match and a course, and two
    /// recordings that don't open.
    pub(crate) fn library() -> (Vec<SavedReplay>, Option<Unreadable>) {
        let now = SystemTime::now();
        let entry = |name: &str, arena, kind, mode: Option<&str>, meta, ago: u64| SavedReplay {
            path: std::path::PathBuf::from(format!("/nowhere/{name}.peck")),
            arena,
            kind,
            mode: mode.map(str::to_owned),
            duration: Some(119 * peck_session::HZ),
            interrupted: false,
            meta,
            modified: now - Duration::from_secs(ago),
        };
        let result = |place, field, frags, medals| ReplayMeta {
            result: Some(ReplayResult {
                place,
                field,
                frags,
                medals,
                ..Default::default()
            }),
            ..Default::default()
        };
        let list = vec![
            entry(
                "match-3",
                peck_session::ArenaId::Coop,
                ReplayKind::Lan,
                Some("Speed kills"),
                Some(ReplayMeta {
                    starred: true,
                    ..result(2, 4, 6, 2)
                }),
                120,
            ),
            entry(
                "match-2",
                peck_session::ArenaId::Thornwatch,
                ReplayKind::Solo,
                Some("King of the Cake"),
                Some(result(11, 12, 0, 0)),
                7200,
            ),
            entry(
                "match-1",
                peck_session::ArenaId::RedGorge,
                ReplayKind::Practice,
                None,
                None,
                90_000,
            ),
        ];
        let unreadable = Unreadable {
            paths: vec!["/nowhere/a.peck".into(), "/nowhere/b.peck".into()],
            bytes: 21 << 20,
        };
        (list, Some(unreadable))
    }

    fn draw(ctx: &egui::Context, size: (f32, f32), events: Vec<egui::Event>) -> Vec<String> {
        TEST_REPLAYS.with(|r| *r.borrow_mut() = library());
        let blank = ctx.load_texture(
            "blank",
            egui::ColorImage::new([1, 1], vec![INK]),
            Default::default(),
        );
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1));
        let mut shot = crate::ui::account::tests::shot(Page::ReplayLibrary, AccountView::default());
        let out = paint_page_with(ctx, screen, &mut shot, &blank, events);
        TEST_REPLAYS.with(|r| *r.borrow_mut() = Default::default());
        let mut texts = Vec::new();
        fn collect(shape: &egui::Shape, out: &mut Vec<String>) {
            match shape {
                egui::Shape::Text(t) => out.push(t.galley.text().to_owned()),
                egui::Shape::Vec(v) => v.iter().for_each(|s| collect(s, out)),
                _ => {}
            }
        }
        for clipped in &out.shapes {
            collect(&clipped.shape, &mut texts);
        }
        texts
    }

    /// A context with the menus' display face bound.
    fn fonted() -> egui::Context {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let proportional = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), proportional);
        ctx.set_fonts(fonts);
        ctx
    }

    #[test]
    fn each_row_says_how_the_match_went() {
        let ctx = fonted();
        draw(&ctx, (1280., 720.), Vec::new());
        let texts = draw(&ctx, (1280., 720.), Vec::new());
        let all = texts.join("\n");
        assert!(
            all.contains("LAN match  ·  Speed kills  ·  2nd of 4  ·  6 frags  ·  2 medals"),
            "{all}"
        );
        assert!(all.contains("Kept"), "{all}");
        assert!(all.contains("Delete"), "{all}");
        assert!(
            all.contains("2 old or unreadable recordings  ·  21 MB"),
            "{all}"
        );
        assert!(all.contains("Remove"), "{all}");
    }

    /// Delete asks again before it acts: the first press only arms it.
    #[test]
    fn delete_takes_two_presses() {
        let ctx = fonted();
        let click = |at: Pos2| {
            vec![
                egui::Event::PointerMoved(at),
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::PointerButton {
                    pos: at,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ]
        };
        draw(&ctx, (1280., 720.), Vec::new());
        // The first row's Delete sits past its Keep, right of the row's
        // watch area.
        let path = std::path::PathBuf::from("/nowhere/match-3.peck");
        let watch_id = egui::Id::new(("saved replay", &path)).with("watch");
        let watch = ctx
            .viewport(|v| v.prev_pass.widgets.get(watch_id).map(|w| w.rect))
            .expect("the first row");
        let k = watch.height() / ROW_H;
        let delete = pos2(
            watch.right() + (GAP + KEEP_W + GAP + DELETE_W * 0.5) * k,
            watch.center().y,
        );
        TEST_CHOICE.with(|c| c.set(None));
        let texts = draw(&ctx, (1280., 720.), click(delete));
        assert!(TEST_CHOICE.with(std::cell::Cell::get).is_none());
        let texts = if texts.iter().any(|t| t == "Sure?") {
            texts
        } else {
            draw(&ctx, (1280., 720.), Vec::new())
        };
        assert!(texts.iter().any(|t| t == "Sure?"), "{texts:?}");
        draw(&ctx, (1280., 720.), click(delete));
        assert!(
            matches!(
                TEST_CHOICE.with(std::cell::Cell::get),
                Some(Choice::DeleteRecording(0))
            ),
            "the second press deletes the first row"
        );
    }

    /// The library with recordings, kept and not, and unreadable files:
    /// `replays-library.png` at 1280×720, 1080×648 and 660×440.
    /// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_replays_library -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_replays_library() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        for (name, w, h) in [
            ("replays-library.png", 1280, 720),
            ("replays-library-1080.png", 1080, 648),
            ("replays-library-660.png", 660, 440),
        ] {
            TEST_REPLAYS.with(|r| *r.borrow_mut() = library());
            let shot = crate::ui::account::tests::shot(Page::ReplayLibrary, AccountView::default());
            let result = capture_menus(&mut [(dir.join(name), w, h, shot)]);
            TEST_REPLAYS.with(|r| *r.borrow_mut() = Default::default());
            result?;
        }
        Ok(())
    }
}
