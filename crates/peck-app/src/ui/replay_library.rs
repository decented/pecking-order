use super::*;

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
    let path_field = p.ui.put(
        p.rect(264., base + 60., 252., 31.),
        egui::TextEdit::singleline(m.replay_path).hint_text("Path to a .peck recording"),
    );
    let submitted =
        path_field.lost_focus() && p.ui.input(|inbox| inbox.key_pressed(egui::Key::Enter));
    accessible_name(path_field, "Recording file path");
    if p.button(527., base + 55., 129., "Open file", false) || submitted {
        return Some(Choice::OpenRecording);
    }
    if m.can_drop_recordings {
        let drop_hint = "Drop a .peck recording here to watch it.";
        p.text(346., base + 113., 15., drop_hint, INK, false);
        p.accessible_label(
            p.rect(346., base + 113., 310., 22.),
            egui::Id::new("replay drop hint"),
            drop_hint,
        );
    }
    let filter_id = egui::Id::new("replay filters");
    let (mut mode, mut arena) = p.ui.data(|data| {
        data.get_temp::<(Option<ReplayKind>, Option<peck_session::ArenaId>)>(filter_id)
            .unwrap_or_default()
    });
    p.ui.scope_builder(
        egui::UiBuilder::new().max_rect(p.rect(28., base + 105., 628., 31.)),
        |ui| {
            ui.visuals_mut().override_text_color = Some(PAPER);
            ui.horizontal(|ui| {
                egui::ComboBox::from_id_salt("replay mode")
                    .selected_text(mode.map_or("All modes", ReplayKind::label))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut mode, None, "All modes");
                        for kind in [
                            ReplayKind::Solo,
                            ReplayKind::Lan,
                            ReplayKind::Practice,
                            ReplayKind::TargetPractice,
                        ] {
                            ui.selectable_value(&mut mode, Some(kind), kind.label());
                        }
                    });
                egui::ComboBox::from_id_salt("replay arena")
                    .selected_text(arena.map_or("All arenas", peck_session::ArenaId::title))
                    .show_ui(ui, |ui| {
                        ui.selectable_value(&mut arena, None, "All arenas");
                        for map in peck_session::ArenaId::ALL {
                            ui.selectable_value(&mut arena, Some(map), map.title());
                        }
                    });
            });
        },
    );
    p.ui.data_mut(|data| data.insert_temp(filter_id, (mode, arena)));
    let bounds = p.rect(28., base + 151., 628., 422.);
    let scale = p.scale;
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
            base + 153.,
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
                54. * scale,
                visible_entries.len(),
                |ui, visible| {
                    let mut choice = None;
                    for row_index in visible {
                        let (index, entry) = visible_entries[row_index];
                        let (row, response) = ui.allocate_exact_size(
                            vec2(610. * scale, 54. * scale),
                            egui::Sense::click(),
                        );
                        let selected = response.hovered() || response.has_focus();
                        let foreground = if selected { PAPER } else { INK };
                        let fill = if selected {
                            INK
                        } else {
                            Color32::from_rgb(226, 213, 188)
                        };
                        let painter = ui.painter().with_clip_rect(row);
                        painter.rect_filled(row, 2., fill);
                        painter.text(
                            row.min + vec2(12., 3.) * scale,
                            Align2::LEFT_TOP,
                            entry.arena.title(),
                            fonts::new(22. * scale, FontFamily::Name("Display".into())),
                            foreground,
                        );
                        let age = entry.age(now);
                        painter.text(
                            row.right_top() + vec2(-12., 8.) * scale,
                            Align2::RIGHT_TOP,
                            &age,
                            fonts::proportional(15. * scale),
                            if selected { MINT } else { INK },
                        );
                        let name = entry.path.file_stem().unwrap_or_default().to_string_lossy();
                        let duration = entry.duration.map_or_else(String::new, |ticks| {
                            let secs = ticks / peck_session::HZ;
                            if secs == 0 {
                                "  ·  <1 s".into()
                            } else if secs < 3600 {
                                format!("  ·  {}:{:02}", secs / 60, secs % 60)
                            } else {
                                format!(
                                    "  ·  {}:{:02}:{:02}",
                                    secs / 3600,
                                    secs / 60 % 60,
                                    secs % 60
                                )
                            }
                        });
                        let status = if entry.interrupted {
                            "  ·  Partial file"
                        } else {
                            ""
                        };
                        accessible_button(
                            &response,
                            &format!(
                                "{}, {}{duration}{status} {age}",
                                entry.arena.title(),
                                entry.kind.label()
                            ),
                        );
                        painter.text(
                            row.min + vec2(12., 31.) * scale,
                            Align2::LEFT_TOP,
                            format!("{}{duration}{status}", entry.kind.label()),
                            fonts::proportional(15. * scale),
                            foreground,
                        );
                        if response.on_hover_text(name).clicked() {
                            choice = Some(Choice::WatchRecording(index));
                        }
                    }
                    choice
                },
            )
            .inner;
    }
    if !m.status.is_empty() {
        let bounds = p.rect(302., base + 577., 354., 56.);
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
