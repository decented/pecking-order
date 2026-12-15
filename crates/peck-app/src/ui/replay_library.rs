use super::*;
use crate::saved_media::{Act, Gallery, Item, Kind, Thumb};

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
    if let Some(choice) = tabs(p, base, m.media.open) {
        return Some(choice);
    }
    if m.media.open {
        return clips_and_photos(p, base, m.media, m.status);
    }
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
        egui::UiBuilder::new().max_rect(p.rect(28., base + 156., 628., 30.)),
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
        egui::UiBuilder::new().max_rect(p.rect(28., base + 190., 628., 30.)),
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
    let bounds = p.rect(28., base + 228., 628., list_bottom - 228.);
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
            base + 230.,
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
    footer_status(p, base, m.status);
    if chip(p, [28., base + 587., 126., 34.], "Main menu", false) {
        return Some(Choice::Home);
    }
    if !m.replay_scan && chip(p, [162., base + 587., 128., 34.], "Refresh list", false) {
        return Some(Choice::ReplayLibrary);
    }
    choice
}

/// How the last thing went, beside the page's foot buttons.
fn footer_status(p: &Panel<'_>, base: f32, status: &str) {
    if status.is_empty() {
        return;
    }
    let bounds = p.rect(302., base + 587., 354., 46.);
    let message = fit_layout(
        p.ui.painter(),
        status.to_owned(),
        fonts::proportional(15. * p.scale),
        INK,
        bounds.width(),
    );
    p.ui.painter()
        .with_clip_rect(bounds)
        .galley(bounds.min, message, INK);
    p.announce(bounds, egui::Id::new("replay library error"), status);
}

/// Recordings, or Clips and photos.
fn tabs(p: &mut Panel<'_>, base: f32, open: bool) -> Option<Choice> {
    let (scale, mut shown) = (p.scale, open);
    let changed =
        p.ui.scope_builder(
            egui::UiBuilder::new()
                .id_salt("replay tabs")
                .max_rect(p.rect(28., base + 120., 628., 30.)),
            |ui| {
                widgets::choices(
                    ui,
                    scale,
                    None,
                    &mut shown,
                    &[(false, "Recordings"), (true, "Clips and photos")],
                    |text| format!("Show {text}"),
                    &widgets::ON_PAPER,
                )
            },
        )
        .inner;
    changed.then_some(Choice::Media(Act::Tab(shown)))
}

/// One tile: a picture over its caption, three to a row.
const TILE_W: f32 = 198.;
const TILE_GAP: f32 = 8.;
const TILE_PICTURE: f32 = TILE_W * 9. / 16.;
const TILE_CAPTION: f32 = 48.;
const TILES: usize = 3;

/// A line at the menu text size that gives back its growth, then its end,
/// to stay within `room` pixels.
fn grown(
    painter: &egui::Painter,
    text: &str,
    (size, family): (f32, FontFamily),
    color: Color32,
    room: f32,
) -> (std::sync::Arc<egui::Galley>, FontId) {
    let mut factor = fonts::factor();
    loop {
        let font = FontId::new(size * factor, family.clone());
        let galley = painter.layout_no_wrap(text.to_owned(), font.clone(), color);
        if galley.size().x <= room {
            return (galley, font);
        }
        if factor <= 1. {
            return (fitted(painter, text, &font, color, room), font);
        }
        factor = (factor - 0.03).max(1.);
    }
}

/// The saved photos and clips, newest first, or the open one.
fn clips_and_photos(
    p: &mut Panel<'_>,
    base: f32,
    media: &mut Gallery,
    status: &str,
) -> Option<Choice> {
    media.tend(p.ui.ctx());
    if media.view.is_none() {
        p.ui.data_mut(|data| data.remove::<egui::Id>(opened()));
    }
    let intro = "Photos and clips you saved from replays. Choose one to save a copy, find its file or delete it.";
    let bounds = p.rect(264., base + 60., 392., 56.);
    let words = fit_layout(
        p.ui.painter(),
        intro.to_owned(),
        fonts::proportional(15. * p.scale),
        INK,
        bounds.width(),
    );
    p.ui.painter().galley(bounds.min, words, INK);
    p.accessible_label(bounds, egui::Id::new("clips and photos intro"), intro);
    let mut choice = if media.view.is_some() {
        open_one(p, base, media)
    } else if media.items.is_empty() {
        let words = if media.scanning() {
            "Loading clips and photos…"
        } else {
            "No photos or clips yet. Watch a recording and pause on a good moment. Photo mode (P) saves a picture. Save clip (C) saves the few seconds around it as a looping clip."
        };
        let bounds = p.rect(28., base + 170., 600., 120.);
        let galley = fit_layout(
            p.ui.painter(),
            words.to_owned(),
            fonts::proportional(19. * p.scale),
            INK,
            bounds.width(),
        );
        p.ui.painter().galley(bounds.min, galley, INK);
        p.accessible_label(bounds, egui::Id::new("no clips or photos"), words);
        None
    } else {
        tiles(p, base, media)
    };
    footer_status(p, base, status);
    if chip(p, [28., base + 587., 126., 34.], "Main menu", false) {
        choice = Some(Choice::Home);
    }
    if media.view.is_some() {
        if chip(p, [162., base + 587., 128., 34.], "Back to all", false) {
            choice = Some(Choice::Media(Act::Close));
        }
    } else if !media.scanning() && chip(p, [162., base + 587., 128., 34.], "Refresh list", false) {
        choice = Some(Choice::Media(Act::Refresh));
    }
    choice
}

/// What names a tile, for focus and the screen reader.
fn tile_id(item: &Item) -> egui::Id {
    egui::Id::new(("saved media", &item.path))
}

/// Where the open item's id is kept, to tell the frame it opens.
fn opened() -> egui::Id {
    egui::Id::new("saved media open")
}

fn tiles(p: &mut Panel<'_>, base: f32, media: &mut Gallery) -> Option<Choice> {
    let scale = p.scale;
    let grow = (p.line_grow(18., true), p.line_grow(14., false));
    let tile_h = TILE_PICTURE + TILE_CAPTION + grow.0 + grow.1;
    let bounds = p.rect(28., base + 160., 628., 415.);
    let refocus = media.refocus.take();
    if let Some(item) = refocus.and_then(|path| media.items.iter().find(|i| i.path == path)) {
        p.ui.memory_mut(|m| m.request_focus(tile_id(item)));
    }
    if let Some(first) = media.items.first() {
        mark_primary(p.ui.ctx(), tile_id(first));
    }
    let now = std::time::SystemTime::now();
    let mut body = p.ui.new_child(egui::UiBuilder::new().max_rect(bounds));
    body.spacing_mut().item_spacing.y = TILE_GAP * scale;
    let rows = media.items.len().div_ceil(TILES);
    egui::ScrollArea::vertical()
        .id_salt("saved-media")
        .max_height(bounds.height())
        .show_rows(&mut body, tile_h * scale, rows, |ui, visible| {
            let mut choice = None;
            media.trim_thumbs(visible.start * TILES..visible.end * TILES);
            for row in visible {
                let (space, _) =
                    ui.allocate_exact_size(vec2(ROW_W, tile_h) * scale, egui::Sense::hover());
                for column in 0..TILES {
                    let index = row * TILES + column;
                    if index >= media.items.len() {
                        break;
                    }
                    let at = space.min + vec2(column as f32 * (TILE_W + TILE_GAP), 0.) * scale;
                    let rect = Rect::from_min_size(at, vec2(TILE_W, tile_h) * scale);
                    if tile(ui, (rect, scale, grow.0), now, media, index) {
                        choice = Some(Choice::Media(Act::View(index)));
                    }
                }
            }
            choice
        })
        .inner
}

/// One photo or clip to press. Returns whether it was.
fn tile(
    ui: &mut Ui,
    (rect, scale, grow): (Rect, f32, f32),
    now: std::time::SystemTime,
    media: &mut Gallery,
    index: usize,
) -> bool {
    let item = media.items[index].clone();
    let response = ui.interact(rect, tile_id(&item), egui::Sense::click());
    note_hover(&response);
    let selected = lit(&response);
    // Keys bring the next row into view; the mouse moves nothing.
    if response.gained_focus() && ui.input(|i| i.pointer.delta() == egui::Vec2::ZERO) {
        ui.scroll_to_rect(rect.expand2(vec2(0., rect.height() * 0.4)), None);
    }
    let (fill, ink, accent) = if selected {
        (INK, PAPER, MINT)
    } else {
        (Color32::from_rgb(226, 213, 188), INK, INK)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 2., fill);
    let picture = Rect::from_min_size(rect.min, vec2(TILE_W, TILE_PICTURE) * scale);
    let thumb = media.thumb(index);
    if let Some(Thumb::Ready(texture)) = thumb {
        show_picture(painter, picture, texture);
    } else {
        painter.rect_filled(picture, 2., widgets::SLATE);
        let words = match thumb {
            Some(Thumb::Broken) => "Doesn’t open",
            _ => "Loading…",
        };
        let face = (15. * scale, FontFamily::Proportional);
        let (galley, _) = grown(painter, words, face, PAPER, picture.width());
        painter.galley(picture.center() - galley.size() * 0.5, galley, PAPER);
    }
    // Two lines, centred under the picture by their glyph boxes.
    let left = rect.left() + 9. * scale;
    let room = rect.width() - 18. * scale;
    let age = crate::viewer::age(item.modified, now);
    let small = || (14. * scale, FontFamily::Proportional);
    let (age_galley, _) = grown(painter, &age, small(), accent, room * 0.6);
    let face = (18. * scale, FontFamily::Name("Display".into()));
    let title_room = room - age_galley.size().x - 8. * scale;
    let (title, title_font) = grown(painter, item.kind.label(), face, ink, title_room);
    let detail = format!("{}  ·  {}", item.date(), item.size());
    let (line, line_font) = grown(painter, &detail, small(), ink, room);
    let second = (24. + grow) * scale;
    let top = widgets::glyph_box(painter, &title_font).min;
    let foot = second + widgets::glyph_box(painter, &line_font).max;
    let middle = (picture.bottom() + rect.bottom()) * 0.5;
    let y = middle - (top + foot) * 0.5;
    let age_x = rect.right() - 9. * scale - age_galley.size().x;
    // The age stands on the title's line.
    let age_y = y + (title.size().y - age_galley.size().y) * 0.5;
    painter.galley(pos2(left, y), title, ink);
    painter.galley(pos2(age_x, age_y), age_galley, accent);
    painter.galley(pos2(left, y + second), line, ink);
    accessible_button(
        &response,
        &format!(
            "{}, {age}, {}, {}",
            item.kind.label(),
            item.date(),
            item.size()
        ),
    );
    response.clicked()
}

/// `texture` whole inside `room`, on a dark ground.
fn show_picture(painter: &egui::Painter, room: Rect, texture: &egui::TextureHandle) {
    painter.rect_filled(room, 2., INK);
    let size = texture.size_vec2();
    let fit = (room.width() / size.x).min(room.height() / size.y);
    painter.image(
        texture.id(),
        Rect::from_center_size(room.center(), size * fit),
        Rect::from_min_max(pos2(0., 0.), pos2(1., 1.)),
        Color32::WHITE,
    );
}

const SAVE_AS: &str = "Save as…";

/// The open photo or clip, large, over what can be done with it.
fn open_one(p: &mut Panel<'_>, base: f32, media: &Gallery) -> Option<Choice> {
    let view = media.view.as_ref()?;
    let item = &view.item;
    let key = tile_id(item);
    // As it opens, the keys and the pad start from Save as.
    let before = p.ui.data_mut(|data| {
        let before = data.get_temp::<egui::Id>(opened());
        data.insert_temp(opened(), key);
        before
    });
    if before != Some(key) {
        p.ui.memory_mut(|m| m.request_focus(egui::Id::new(SAVE_AS)));
    }
    let caption_y = 529. - p.line_h(16., false);
    let picture = p.rect(28., base + 160., 628., caption_y - 6. - 160.);
    let painter = p.ui.painter();
    if let Some(texture) = &view.texture {
        show_picture(painter, picture, texture);
    } else {
        painter.rect_filled(picture, 2., widgets::SLATE);
        let words = if view.broken {
            "This file doesn’t open. It may be damaged."
        } else {
            "Loading…"
        };
        let face = (19. * p.scale, FontFamily::Proportional);
        let (galley, _) = grown(painter, words, face, PAPER, picture.width() * 0.9);
        painter.galley(picture.center() - galley.size() * 0.5, galley, PAPER);
    }
    let kind = item.kind.label();
    let age = crate::viewer::age(item.modified, std::time::SystemTime::now());
    let caption = format!("{kind}  ·  {}  ·  {age}  ·  {}", item.date(), item.size());
    p.fit_text(28., base + caption_y, 16., (&caption, ""), INK, false, 628.);
    p.accessible_label(picture, egui::Id::new("saved media picture"), &caption);
    let y = base + 535.;
    let mut choice = None;
    if p.button(28., y, 148., SAVE_AS, true) {
        choice = Some(Act::SaveAs);
    }
    if p.button(186., y, 192., "Show in folder", false) {
        choice = Some(Act::ShowFolder);
    }
    if item.kind == Kind::Clip {
        let label = if view.playing { "Pause" } else { "Play" };
        let id = egui::Id::new("play saved clip");
        if p.button_with_id(id, 388., y, 124., label, false).clicked() {
            choice = Some(Act::Play);
        }
    }
    if before != Some(key) {
        // One armed for another file asks again.
        p.ui.data_mut(|data| data.remove::<f64>(egui::Id::new(("confirm", "Delete"))));
    }
    if p.confirm_button(522., y, 134., "Delete", "Sure?") {
        choice = Some(Act::Delete);
    }
    choice.map(Choice::Media)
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

    /// One frame of Clips and photos at `size`, through the desktop's arrow
    /// handling. Returns the texts painted and the choice made.
    fn frame(
        ctx: &egui::Context,
        size: (f32, f32),
        mut events: Vec<egui::Event>,
    ) -> (Vec<String>, Option<Choice>) {
        TEST_CHOICE.with(|c| c.set(None));
        arrow_focus(ctx, &mut events);
        let texts = draw(ctx, size, events);
        (texts, TEST_CHOICE.with(std::cell::Cell::get))
    }

    fn act_of(choice: Option<Choice>) -> Option<Act> {
        match choice {
            Some(Choice::Media(act)) => Some(act),
            _ => None,
        }
    }

    fn press(key: egui::Key) -> Vec<egui::Event> {
        [true, false]
            .map(|pressed| egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed,
                repeat: false,
                modifiers: egui::Modifiers::NONE,
            })
            .to_vec()
    }

    const SMALL: (f32, f32) = (660., 440.);

    #[test]
    fn an_empty_gallery_says_how_to_fill_it() {
        let ctx = fonted();
        TEST_MEDIA.with(|g| g.borrow_mut().open = true);
        let texts = frame(&ctx, SMALL, vec![]).0.join("\n");
        TEST_MEDIA.with(|g| g.take());
        assert!(texts.contains("No photos or clips yet"), "{texts}");
        assert!(texts.contains("Save clip (C)"), "{texts}");
    }

    /// The whole of it from the keys alone: into the list, down past the
    /// rows on screen, open one, and delete it with two presses.
    #[test]
    fn the_keys_reach_every_tile_and_delete_takes_two_presses() {
        let ctx = fonted();
        let gallery = crate::saved_media::tests::made_up(&ctx, None);
        let ids: Vec<_> = gallery.items.iter().map(tile_id).collect();
        TEST_MEDIA.with(|g| *g.borrow_mut() = gallery);
        let focused = || ctx.memory(|m| m.focused());
        frame(&ctx, SMALL, vec![]);
        frame(&ctx, SMALL, vec![]);
        // The first Right starts from the newest.
        frame(&ctx, SMALL, press(egui::Key::ArrowRight));
        frame(&ctx, SMALL, vec![]);
        assert_eq!(focused(), Some(ids[1]));
        frame(&ctx, SMALL, press(egui::Key::ArrowLeft));
        for want in [ids[3], ids[6]] {
            // The scroll that follows focus takes a few frames.
            for _ in 0..40 {
                frame(&ctx, SMALL, vec![]);
            }
            frame(&ctx, SMALL, press(egui::Key::ArrowDown));
            frame(&ctx, SMALL, vec![]);
            assert_eq!(focused(), Some(want));
        }
        let (_, choice) = frame(&ctx, SMALL, press(egui::Key::Enter));
        assert_eq!(act_of(choice), Some(Act::View(6)));
        let open = crate::saved_media::tests::made_up(&ctx, Some(6));
        TEST_MEDIA.with(|g| *g.borrow_mut() = open);
        frame(&ctx, SMALL, vec![]);
        assert_eq!(focused(), Some(egui::Id::new(SAVE_AS)));
        let (_, choice) = frame(&ctx, SMALL, press(egui::Key::Enter));
        assert_eq!(act_of(choice), Some(Act::SaveAs));
        let delete = egui::Id::new(("confirm", "Delete"));
        ctx.memory_mut(|m| m.request_focus(delete));
        let (_, choice) = frame(&ctx, SMALL, press(egui::Key::Enter));
        assert_eq!(act_of(choice), None, "the first press only asks");
        let (texts, _) = frame(&ctx, SMALL, vec![]);
        assert!(texts.iter().any(|t| t == "Sure?"), "{texts:?}");
        let (_, choice) = frame(&ctx, SMALL, press(egui::Key::Enter));
        assert_eq!(act_of(choice), Some(Act::Delete));
        // Another file's Delete is never armed by the last one's.
        frame(&ctx, SMALL, press(egui::Key::Enter));
        let other = crate::saved_media::tests::made_up(&ctx, Some(2));
        TEST_MEDIA.with(|g| *g.borrow_mut() = other);
        frame(&ctx, SMALL, vec![]);
        let (texts, _) = frame(&ctx, SMALL, vec![]);
        assert!(!texts.iter().any(|t| t == "Sure?"), "{texts:?}");
        TEST_MEDIA.with(|g| g.take());
    }

    #[test]
    fn the_tabs_switch_between_recordings_and_clips() {
        let ctx = fonted();
        let size = (1280., 720.);
        frame(&ctx, size, vec![]);
        // The second chip of the tab row, by its accessible name.
        let mut found = None;
        for _ in 0..20 {
            let (_, choice) = frame(&ctx, size, press(egui::Key::Tab));
            assert!(choice.is_none());
            let (_, choice) = frame(&ctx, size, press(egui::Key::Enter));
            if act_of(choice).is_some() {
                found = act_of(choice);
                break;
            }
        }
        assert_eq!(found, Some(Act::Tab(true)));
    }

    /// Clips and photos with sample files, its empty page and an open clip
    /// and photo, at 1280×720 and 660×440, and the list with Huge text.
    /// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_clips_and_photos -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_clips_and_photos() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        let data = dir.join("sample-data");
        // From an earlier capture.
        let _ = std::fs::remove_dir_all(&data);
        std::fs::create_dir_all(&data)?;
        crate::saved_media::tests::samples(&data);
        let nothing = dir.join("no-data");
        for (name, w, h, data, view, huge) in [
            ("clips-list", 1280, 720, &data, None, false),
            ("clips-list-660", 660, 440, &data, None, false),
            ("clips-list-660-huge", 660, 440, &data, None, true),
            ("clips-empty", 1280, 720, &nothing, None, false),
            ("clips-open-clip", 1280, 720, &data, Some(0), false),
            ("clips-open-photo-660-huge", 660, 440, &data, Some(1), true),
        ] {
            TEST_MEDIA_FROM.with(|m| *m.borrow_mut() = Some((data.clone(), view)));
            let mut shot =
                crate::ui::account::tests::shot(Page::ReplayLibrary, AccountView::default());
            if huge {
                shot.settings.accessibility.text_size = TextSize::Huge;
            }
            let file = dir.join(format!("{name}.png"));
            let result = capture_menus(&mut [(file, w, h, shot)]);
            TEST_MEDIA_FROM.with(|m| m.take());
            TEST_MEDIA.with(|g| g.take());
            result?;
        }
        Ok(())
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
