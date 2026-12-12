//! The menus' own controls: sliders that say what their value means, toggles,
//! chip rows and buttons in the slate-and-orange look of [`Panel`] buttons,
//! for pages that lay out in a flow (Game options) as well as by position.
use super::*;
use std::ops::RangeInclusive;

/// The menu buttons' slate.
pub(super) const SLATE: Color32 = Color32::from_rgb(49, 64, 69);
/// The paper-coloured setup pages' unselected chip.
const SAND: Color32 = Color32::from_rgb(221, 209, 182);
/// The clear space between a button's label and its arrow.
const ARROW_GAP: f32 = 10.;

/// The colours a control takes on the page behind it.
pub(super) struct Look {
    label: Color32,
    value: Color32,
    track: Color32,
    knob: Color32,
    chip: Color32,
    chip_text: Color32,
    active: Color32,
    active_text: Color32,
    hot: Color32,
}
/// On the dark slanted panel.
pub(super) const ON_INK: Look = Look {
    label: MINT,
    value: PAPER,
    track: SLATE,
    knob: PAPER,
    chip: SLATE,
    chip_text: PAPER,
    active: ORANGE,
    active_text: INK,
    hot: MINT,
};
/// On the paper setup pages (Arena skirmish, Host a match).
pub(super) const ON_PAPER: Look = Look {
    label: INK,
    value: INK,
    track: SAND,
    knob: INK,
    chip: SAND,
    chip_text: INK,
    active: INK,
    active_text: PAPER,
    hot: Color32::WHITE,
};

#[cfg(test)]
thread_local! {
    /// Every menu button's label and arrow, as painted, for the layout tests.
    pub(super) static BUTTON_FACES: std::cell::RefCell<Vec<(String, Rect, Rect)>> =
        const { std::cell::RefCell::new(Vec::new()) };
    /// Every button label and the text painted for it, for the menu audit:
    /// the two differ when a label was cut short with an ellipsis.
    pub(super) static PAINTED_LABELS: std::cell::RefCell<Vec<(String, String)>> =
        const { std::cell::RefCell::new(Vec::new()) };
}

/// Note `label` as painted `galley`, for the menu audit.
#[cfg(test)]
fn note_painted(label: &str, galley: &egui::Galley) {
    PAINTED_LABELS.with(|labels| {
        labels
            .borrow_mut()
            .push((label.to_owned(), galley.text().to_owned()))
    });
}

/// Paint a menu button's label and its ">" arrow in `rect`. A label too long
/// for the room before the arrow shrinks a little, then shortens with an
/// ellipsis, so the two never touch. `k` scales the face with the height.
/// Returns the label's and the arrow's rects.
pub(super) fn button_face(
    painter: &egui::Painter,
    rect: Rect,
    scale: f32,
    k: f32,
    label: &str,
    inks: (Color32, Color32),
) -> (Rect, Rect) {
    let (text, arrow, _) = column_button_face(painter, rect, scale, (k, None), label, inks);
    (text, arrow)
}

/// [`button_face`] for a button in a column, its label no larger than
/// `cap` (the size the column's longest label needs). Also returns the
/// size this label alone would take, for the column's next frame.
pub(super) fn column_button_face(
    painter: &egui::Painter,
    rect: Rect,
    scale: f32,
    (k, cap): (f32, Option<f32>),
    label: &str,
    (label_ink, arrow_ink): (Color32, Color32),
) -> (Rect, Rect, f32) {
    let arrow_font = fonts::proportional(16. * k * scale);
    let arrow = painter.layout_no_wrap(">".to_owned(), arrow_font.clone(), arrow_ink);
    // The label and its arrow each stand in the middle of the button, by
    // their glyph boxes.
    let arrow_at = pos2(
        rect.right() - 26. * scale,
        centred_top(painter, &arrow_font, rect),
    );
    let arrow_rect = Rect::from_min_size(arrow_at, arrow.size());
    let left = rect.left() + 13. * scale;
    let room = (arrow_rect.left() - ARROW_GAP * scale - left).max(scale);
    let display = |size: f32| fonts::new(size * scale, FontFamily::Name("Display".into()));
    let full = 24. * k;
    // A larger menu text size may give back its growth before the label
    // shrinks below the standard's own limit.
    let floor = full * 0.8 / fonts::factor();
    let mut size = full;
    let mut galley = painter.layout_no_wrap(label.to_owned(), display(size), label_ink);
    while galley.size().x > room && size > floor {
        size -= 0.5 * k;
        galley = painter.layout_no_wrap(label.to_owned(), display(size), label_ink);
    }
    let own = size;
    if let Some(cap) = cap.filter(|&cap| cap < size && cap >= floor) {
        size = cap;
        galley = painter.layout_no_wrap(label.to_owned(), display(size), label_ink);
    }
    // Nor may a larger size stand taller than the button.
    let tallest = rect.height() - 2. * label_clear(scale);
    let tall = |size: f32| glyph_box(painter, &display(size)).span();
    while tall(size) > tallest && size > floor {
        size -= 0.5 * k;
        galley = painter.layout_no_wrap(label.to_owned(), display(size), label_ink);
    }
    if galley.size().x > room {
        galley = fitted(painter, label, &display(size), label_ink, room);
    }
    let at = ink_inside(
        rect,
        &galley,
        pos2(left, centred_top(painter, &display(size), rect)),
        0.,
    );
    let label_rect = Rect::from_min_size(at, galley.size());
    #[cfg(test)]
    note_painted(label, &galley);
    painter.galley(at, galley, label_ink);
    painter.galley(arrow_at, arrow, arrow_ink);
    #[cfg(test)]
    BUTTON_FACES.with(|faces| {
        faces
            .borrow_mut()
            .push((label.to_owned(), label_rect, arrow_rect))
    });
    (label_rect, arrow_rect, own)
}

/// The glyph box of a line of text in `font`, as an offset from the top
/// of its galley: from the top of the tallest capital to the foot of the
/// deepest descender (measured on "HJgy"), so every label in one font
/// stands in the same box whatever letters it uses. Labels are centred on
/// this box in their buttons, and the menu audit measures them by it.
pub(super) fn glyph_box(painter: &egui::Painter, font: &FontId) -> egui::Rangef {
    let bounds = painter
        .layout_no_wrap("HJgy".to_owned(), font.clone(), Color32::WHITE)
        .mesh_bounds;
    bounds.y_range()
}

/// The clear space a label keeps from its button's top and foot: two
/// pixels at least (what the menu audit asks, and a quarter over for
/// rounding), more on a larger button.
pub(super) fn label_clear(scale: f32) -> f32 {
    (2. * scale).max(2.25)
}

/// Where a line of text in `font` starts (its galley's top) to stand in
/// the middle of `rect`, up and down, by its [`glyph_box`].
pub(super) fn centred_top(painter: &egui::Painter, font: &FontId, rect: Rect) -> f32 {
    rect.center().y - glyph_box(painter, font).center()
}

/// The glyph box of `galley` laid out in `font`: from its first row's
/// capitals to its last row's descenders, as an offset from its top.
pub(super) fn glyph_block(
    painter: &egui::Painter,
    galley: &egui::Galley,
    font: &FontId,
) -> egui::Rangef {
    let line = glyph_box(painter, font);
    let first = galley.rows.first().map_or(0., |row| row.pos.y);
    let last = galley.rows.last().map_or(0., |row| row.pos.y);
    egui::Rangef::new(first + line.min, last + line.max)
}

/// The height a control in a flow takes for a label in `font`: `least`,
/// or the label's glyph box and `pad` above and below it when that is
/// taller, so a larger menu text size makes the control taller rather than
/// its label smaller.
pub(super) fn label_height(painter: &egui::Painter, font: &FontId, least: f32, pad: f32) -> f32 {
    // Never closer than the clear space every label keeps, and a little
    // over for rounding.
    least.max(glyph_box(painter, font).span() + 2. * pad.max(label_clear(1.)))
}

fn display(size: f32) -> FontId {
    fonts::new(size, FontFamily::Name("Display".into()))
}

/// A slider in the game's look: the setting's name above (unless
/// `show_name` is off and the page labels it), a track with an orange fill,
/// and the value as a person reads it ("78°", "45%", "7 bots"), never a raw
/// number. Left and Right step it while it has focus.
#[allow(clippy::too_many_arguments)]
pub(super) fn slider<N: egui::emath::Numeric>(
    ui: &mut Ui,
    scale: f32,
    name: &str,
    show_name: bool,
    value: &mut N,
    range: RangeInclusive<N>,
    step: f64,
    format: impl Fn(f64) -> String,
    look: &Look,
) -> egui::Response {
    let row = 28. * scale;
    let height = if show_name { row + 20. * scale } else { row };
    let (rect, mut response) = ui.allocate_exact_size(
        vec2(ui.available_width(), height),
        egui::Sense::click_and_drag(),
    );
    note_hover(&response);
    let (lo, hi) = (range.start().to_f64(), range.end().to_f64());
    let old = value.to_f64();
    let mut v = old;
    let value_width = 62. * scale;
    let row_top = rect.bottom() - row;
    let track = Rect::from_min_max(
        pos2(rect.left() + 6. * scale, row_top + 11. * scale),
        pos2(
            rect.right() - value_width - 6. * scale,
            row_top + 17. * scale,
        ),
    );
    if response.is_pointer_button_down_on()
        && let Some(pos) = response.interact_pointer_pos()
    {
        let t = ((pos.x - track.left()) / track.width().max(1.)).clamp(0., 1.);
        v = lo + f64::from(t) * (hi - lo);
    }
    let mut steps = 0i32;
    if response.has_focus() {
        ui.memory_mut(|m| {
            m.set_focus_lock_filter(
                response.id,
                egui::EventFilter {
                    horizontal_arrows: true,
                    ..Default::default()
                },
            )
        });
        ui.input(|input| {
            steps += input.num_presses(egui::Key::ArrowRight) as i32;
            steps -= input.num_presses(egui::Key::ArrowLeft) as i32;
        });
    }
    ui.input(|input| {
        use egui::accesskit::Action;
        steps += input.num_accesskit_action_requests(response.id, Action::Increment) as i32;
        steps -= input.num_accesskit_action_requests(response.id, Action::Decrement) as i32;
    });
    if steps != 0 {
        v = old + f64::from(steps) * step;
    }
    if v != old {
        v = (lo + ((v - lo) / step).round() * step).clamp(lo, hi);
        if N::INTEGRAL {
            v = v.round();
        }
        if v != old {
            *value = N::from_f64(v);
            response.mark_changed();
        }
    }
    let text = format(v);
    let hot = lit(&response) || response.dragged();
    let painter = ui.painter();
    if show_name {
        painter.text(
            rect.left_top(),
            Align2::LEFT_TOP,
            name,
            fonts::proportional(15. * scale),
            look.label,
        );
    }
    painter.text(
        pos2(rect.right() - 3. * scale, row_top + 14. * scale),
        Align2::RIGHT_CENTER,
        &text,
        // The value sits in the track's row: it grows only a little.
        FontId::new(
            if show_name { 21. } else { 18. } * scale * fonts::factor().min(1.08),
            FontFamily::Name("Display".into()),
        ),
        look.value,
    );
    painter.rect_filled(track, 3. * scale, look.track);
    let t = if hi > lo {
        ((v - lo) / (hi - lo)).clamp(0., 1.) as f32
    } else {
        0.
    };
    let x = track.left() + t * track.width();
    painter.rect_filled(
        Rect::from_min_max(track.left_top(), pos2(x, track.bottom())),
        3. * scale,
        ORANGE,
    );
    let knob = Rect::from_center_size(pos2(x, track.center().y), vec2(11., 24.) * scale);
    painter.rect_filled(knob, 2. * scale, if hot { look.hot } else { look.knob });
    if response.has_focus() {
        painter.rect_stroke(
            Rect::from_min_max(
                pos2(rect.left() - 4. * scale, row_top),
                pos2(rect.right() + 4. * scale, rect.bottom()),
            ),
            3. * scale,
            Stroke::new(2. * scale, MINT),
            egui::StrokeKind::Inside,
        );
    }
    response.widget_info(|| egui::WidgetInfo::slider(true, v, name));
    response.ctx.accesskit_node_builder(response.id, |node| {
        use egui::accesskit::Action;
        node.set_label(name);
        node.set_value(text.as_str());
        node.set_min_numeric_value(lo);
        node.set_max_numeric_value(hi);
        node.set_numeric_value_step(step);
        if v < hi {
            node.add_action(Action::Increment);
        }
        if v > lo {
            node.add_action(Action::Decrement);
        }
    });
    response
}

/// A slider placed at panel coordinates.
#[allow(clippy::too_many_arguments)]
pub(super) fn slider_at<N: egui::emath::Numeric>(
    p: &mut Panel<'_>,
    [x, y, w]: [f32; 3],
    name: &str,
    show_name: bool,
    value: &mut N,
    range: RangeInclusive<N>,
    step: f64,
    format: impl Fn(f64) -> String,
    look: &Look,
) -> egui::Response {
    let scale = p.scale;
    let rect = p.rect(x, y, w, if show_name { 48. } else { 28. });
    p.ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| {
        slider(ui, scale, name, show_name, value, range, step, format, look)
    })
    .inner
}

/// "45%", or `zero` at the bottom of the range.
pub(super) fn percent(zero: &'static str) -> impl Fn(f64) -> String {
    move |v| {
        if v <= 0.0005 {
            zero.to_owned()
        } else {
            format!("{:.0}%", v * 100.)
        }
    }
}

/// A check box in the game's look, its label wrapping beside the box.
pub(super) fn toggle(
    ui: &mut Ui,
    scale: f32,
    on: &mut bool,
    label: &str,
    enabled: bool,
    look: &Look,
) -> egui::Response {
    let width = ui.available_width();
    let ink = if enabled {
        look.value
    } else {
        look.value.gamma_multiply(0.45)
    };
    let font = fonts::proportional(16. * scale);
    let galley = fit_layout(
        ui.painter(),
        label.to_owned(),
        font.clone(),
        ink,
        width - 34. * scale,
    );
    // Its lines stand in the middle of the row by their glyph boxes, three
    // points clear above and below.
    let font = galley
        .job
        .sections
        .first()
        .map_or(font, |s| s.format.font_id.clone());
    let block = glyph_block(ui.painter(), &galley, &font);
    let height = (block.span() + 2. * (3. * scale).max(label_clear(1.))).max(28. * scale);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, mut response) = ui.allocate_exact_size(vec2(width, height), sense);
    note_hover(&response);
    if enabled && response.clicked() {
        *on = !*on;
        response.mark_changed();
    }
    let hot = enabled && lit(&response);
    let painter = ui.painter();
    let label_top = rect.center().y - block.center();
    // The box stands level with the first line.
    let first = label_top + glyph_box(painter, &font).center();
    let check = Rect::from_center_size(
        pos2(rect.left() + 11. * scale, first),
        vec2(22., 22.) * scale,
    );
    let fill = if *on { ORANGE } else { look.track };
    painter.rect_filled(
        check,
        2. * scale,
        if enabled {
            fill
        } else {
            fill.gamma_multiply(0.45)
        },
    );
    if hot {
        painter.rect_stroke(
            check,
            2. * scale,
            Stroke::new(2. * scale, look.hot),
            egui::StrokeKind::Outside,
        );
    }
    if *on {
        let c = check.center();
        painter.line(
            vec![
                c + vec2(-6., 0.) * scale,
                c + vec2(-2., 5.) * scale,
                c + vec2(6., -5.) * scale,
            ],
            Stroke::new(3. * scale, INK),
        );
    }
    painter.galley(pos2(rect.left() + 32. * scale, label_top), galley, ink);
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::WidgetType::Checkbox, enabled, *on, label)
    });
    response
}

/// A row of chips, one of them chosen, after an optional `label` in a
/// left column `label_width` wide. `a11y` names each chip for a screen
/// reader. Returns whether the choice changed.
#[allow(clippy::too_many_arguments)]
pub(super) fn choices<T: PartialEq + Copy>(
    ui: &mut Ui,
    scale: f32,
    label: Option<(&str, f32)>,
    current: &mut T,
    options: &[(T, &str)],
    a11y: impl Fn(&str) -> String,
    look: &Look,
) -> bool {
    let (rect, _) = ui.allocate_exact_size(
        vec2(ui.available_width(), 30. * scale),
        egui::Sense::hover(),
    );
    let mut left = rect.left();
    if let Some((text, width)) = label {
        // A larger menu text size gives back its growth before the label
        // would reach the chips.
        let mut factor = fonts::factor();
        let layout = |factor: f32| {
            ui.painter().layout_no_wrap(
                text.to_owned(),
                FontId::proportional(15. * scale * factor),
                look.label,
            )
        };
        let mut galley = layout(factor);
        while factor > 1. && galley.size().x > (width - 6.) * scale {
            factor = (factor - 0.03).max(1.);
            galley = layout(factor);
        }
        let at = pos2(left, rect.center().y - galley.size().y * 0.5);
        ui.painter().galley(at, galley, look.label);
        left += width * scale;
    }
    let (gap, pad) = (6. * scale, 18. * scale);
    let room = rect.right() - left;
    let widths = |size: f32| -> Vec<f32> {
        options
            .iter()
            .map(|(_, text)| {
                ui.painter()
                    .layout_no_wrap((*text).to_owned(), display(size * scale), INK)
                    .size()
                    .x
                    + pad
            })
            .collect()
    };
    // Chips grow a little with the menu text size, no taller than they are.
    let mut size = 20f32.min(22. / fonts::factor());
    let total = |w: &[f32]| w.iter().sum::<f32>() + gap * (w.len() as f32 - 1.);
    while size > 13. && total(&widths(size)) > room {
        size -= 0.5;
    }
    let widths = widths(size);
    let mut changed = false;
    let mut x = left;
    for ((value, text), width) in options.iter().zip(widths) {
        let chip = Rect::from_min_size(pos2(x, rect.top()), vec2(width, rect.height()));
        let id = ui.id().with(("chip", a11y(text)));
        let response = ui.interact(chip, id, egui::Sense::click());
        note_hover(&response);
        if response.clicked() && *current != *value {
            *current = *value;
            changed = true;
        }
        let active = *current == *value;
        let hot = lit(&response);
        let (bg, ink) = if active {
            (look.active, look.active_text)
        } else if hot {
            (look.hot, INK)
        } else {
            (look.chip, look.chip_text)
        };
        ui.painter().rect_filled(chip, 2. * scale, bg);
        if active && hot {
            ui.painter().rect_stroke(
                chip,
                2. * scale,
                Stroke::new(2. * scale, look.hot),
                egui::StrokeKind::Inside,
            );
        }
        let font = display(size * scale);
        let galley = ui
            .painter()
            .layout_no_wrap((*text).to_owned(), font.clone(), ink);
        let at = pos2(
            chip.center().x - galley.size().x * 0.5,
            centred_top(ui.painter(), &font, chip),
        );
        ui.painter().galley(at, galley, ink);
        accessible_radio(response, &a11y(text), active);
        x += width + gap;
    }
    changed
}

/// A menu button in a flow: the [`Panel`] button's face, 32 high (taller
/// when a larger menu text size needs it) and as wide as its label needs.
pub(super) fn button(ui: &mut Ui, scale: f32, label: &str, enabled: bool) -> bool {
    let k = 32. / 41.;
    let font = display(24. * k * scale);
    let text = ui
        .painter()
        .layout_no_wrap(label.to_owned(), font.clone(), PAPER)
        .size()
        .x;
    let width = (text + (13. + 26. + ARROW_GAP + 10.) * scale).min(ui.available_width());
    let height = label_height(ui.painter(), &font, 32. * scale, 4. * scale);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    accessible_button(&response, label);
    if !enabled {
        response
            .ctx
            .accesskit_node_builder(response.id, |node| node.set_disabled());
    }
    note_hover(&response);
    let hot = enabled && lit(&response);
    let (bg, ink) = if hot {
        (MINT, INK)
    } else if enabled {
        (SLATE, PAPER)
    } else {
        (SLATE.gamma_multiply(0.6), PAPER.gamma_multiply(0.45))
    };
    ui.painter().rect_filled(rect, 2. * scale, bg);
    button_face(ui.painter(), rect, scale, k, label, (ink, ink));
    enabled && response.clicked()
}

/// A small button for a list row (Invite, Join, Remove): the menus' slate
/// with its label in the display face, `w` wide (or the row's width when
/// `w` is `None`) and 26 high (taller when a larger menu text size needs
/// it), mint under the pointer or pad focus, orange when `hot`. `said` is
/// what a screen reader announces.
pub(super) fn row_button(
    ui: &mut Ui,
    scale: f32,
    w: Option<f32>,
    label: &str,
    said: &str,
    state: (bool, bool),
) -> egui::Response {
    let height = label_height(ui.painter(), &display(17. * scale), 26. * scale, 3. * scale);
    sized_row_button(ui, scale, (w, height), label, said, state)
}

/// A [`row_button`] exactly `h` pixels high, for a row of fixed height:
/// its label grows no taller than the row lets it.
pub(super) fn sized_row_button(
    ui: &mut Ui,
    scale: f32,
    (w, height): (Option<f32>, f32),
    label: &str,
    said: &str,
    (enabled, hot): (bool, bool),
) -> egui::Response {
    let width = w.map_or(ui.available_width(), |w| w * scale);
    let sense = if enabled {
        egui::Sense::click()
    } else {
        egui::Sense::hover()
    };
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), sense);
    accessible_button(&response, said);
    if !enabled {
        response
            .ctx
            .accesskit_node_builder(response.id, |node| node.set_disabled());
    }
    note_hover(&response);
    let lit = enabled && lit(&response);
    let (bg, ink) = if lit {
        (MINT, INK)
    } else if !enabled {
        (SLATE.gamma_multiply(0.6), PAPER.gamma_multiply(0.45))
    } else if hot {
        (ORANGE, INK)
    } else {
        (SLATE, PAPER)
    };
    let painter = ui.painter();
    painter.rect_filled(rect, 2. * scale, bg);
    let room = rect.width() - 14. * scale;
    let mut size = 17.;
    let mut galley = painter.layout_no_wrap(label.to_owned(), display(size * scale), ink);
    // A larger menu text size gives back its growth before the label is cut.
    while galley.size().x > room && size > 13. / fonts::factor() {
        size -= 0.5;
        galley = painter.layout_no_wrap(label.to_owned(), display(size * scale), ink);
    }
    // Nor may a larger size stand taller than the button.
    // The same height for every label: its glyph box.
    let tall = |size: f32| glyph_box(painter, &display(size * scale)).span();
    while tall(size) > rect.height() - 2. * label_clear(scale) && size > 13. / fonts::factor() {
        size -= 0.5;
        galley = painter.layout_no_wrap(label.to_owned(), display(size * scale), ink);
    }
    if galley.size().x > room {
        galley = fitted(painter, label, &display(size * scale), ink, room);
    }
    #[cfg(test)]
    note_painted(label, &galley);
    let at = ink_inside(
        rect,
        &galley,
        pos2(
            rect.center().x - galley.size().x * 0.5,
            centred_top(painter, &display(size * scale), rect),
        ),
        0.,
    );
    painter.galley(at, galley, ink);
    response
}

/// `at`, moved up or down as little as it takes for `galley`'s glyphs
/// to stand `margin` inside `rect`'s top and foot: a larger text size's
/// label stays inside its button.
pub(super) fn ink_inside(rect: Rect, galley: &egui::Galley, mut at: Pos2, margin: f32) -> Pos2 {
    if fonts::factor() <= 1. {
        return at;
    }
    let ink = galley.mesh_bounds.translate(at.to_vec2());
    at.y -= (ink.bottom() - (rect.bottom() - margin)).max(0.);
    let ink = galley.mesh_bounds.translate(at.to_vec2());
    at.y += (rect.top() + margin - ink.top()).max(0.);
    at
}

/// A [`row_button`] that asks twice, for an action that can't be undone
/// (Delete): the first press arms it for three seconds and its label asks
/// again ("Sure?"); the second does it. `key` names the thing it acts on,
/// so focus and the armed state stay with it while the label changes.
pub(super) fn confirm_row_button(
    ui: &mut Ui,
    scale: f32,
    w: f32,
    (label, again): (&str, &str),
    said: &str,
    key: egui::Id,
) -> bool {
    let now = ui.input(|input| input.time);
    let armed = ui
        .data(|data| data.get_temp::<f64>(key))
        .is_some_and(|at| now - at < CONFIRM_SECONDS);
    if armed {
        ui.ctx()
            .request_repaint_after(std::time::Duration::from_millis(250));
    }
    let asked = format!("{said}: press again to confirm");
    let response = row_button(
        ui,
        scale,
        Some(w),
        if armed { again } else { label },
        if armed { &asked } else { said },
        (true, armed),
    );
    let clicked = response.clicked();
    if clicked && !armed {
        ui.data_mut(|data| data.insert_temp(key, now));
    } else if clicked || !armed {
        ui.data_mut(|data| data.remove::<f64>(key));
    }
    clicked && armed
}

/// A one-line text field in the paper pages' look (ink on sand, the menus'
/// type), with the pad keyboard: it opens when the field gets focus from the
/// pad. `name` is what a screen reader calls it, and in capitals heads the
/// pad keyboard. Returns the field and whether the player entered it (Enter,
/// or Done on the pad keyboard).
pub(super) fn text_field(
    p: &mut Panel<'_>,
    [x, y, w, h]: [f32; 4],
    text: &mut String,
    hint: &str,
    (name, pad): (&str, super::pad_keyboard::Field),
) -> (egui::Response, bool) {
    let scale = p.scale;
    let rect = p.rect(x, y, w, h);
    let field = p.ui.put(
        rect,
        egui::TextEdit::singleline(text)
            .hint_text(egui::RichText::new(hint).color(INK.gamma_multiply(0.55)))
            .font(FontId::proportional(16. * scale))
            .text_color(INK)
            .background_color(SAND)
            .margin(vec2(8. * scale, 5. * scale)),
    );
    if field.has_focus() {
        p.ui.painter().rect_stroke(
            rect,
            2. * scale,
            Stroke::new(2. * scale, ORANGE),
            egui::StrokeKind::Outside,
        );
    }
    let left = field.lost_focus();
    let done = super::pad_keyboard::attach(p, &field, text, pad);
    accessible_name(field.clone(), name);
    let entered = done || left && p.ui.input(|i| i.key_pressed(egui::Key::Enter));
    (field, entered)
}

/// A section heading in the display face.
pub(super) fn heading(ui: &mut Ui, scale: f32, text: &str) {
    let galley = ui
        .painter()
        .layout_no_wrap(text.to_owned(), display(21. * scale), MINT);
    let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    ui.painter().galley(rect.min, galley, MINT);
}

/// A wrapped line of plain text.
pub(super) fn paragraph(ui: &mut Ui, scale: f32, text: &str, color: Color32) {
    let galley = fit_layout(
        ui.painter(),
        text.to_owned(),
        fonts::proportional(15. * scale),
        color,
        ui.available_width(),
    );
    let (rect, response) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
    response.widget_info(|| egui::WidgetInfo::labeled(egui::WidgetType::Label, true, text));
    ui.painter().galley(rect.min, galley, color);
}

/// A thin rule between groups.
pub(super) fn rule(ui: &mut Ui, scale: f32) {
    let (rect, _) =
        ui.allocate_exact_size(vec2(ui.available_width(), 7. * scale), egui::Sense::hover());
    ui.painter().rect_filled(
        Rect::from_min_size(rect.left_center(), vec2(rect.width(), 1. * scale)),
        0.,
        SLATE,
    );
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::account::tests::shot;
    use crate::ui::options::{Axis, Tab};

    /// A context with the game's own display face, so text measures as drawn.
    fn context() -> egui::Context {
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
        ctx
    }

    /// Paint a page twice (the second with the first's measurements) and
    /// return the accessibility tree update.
    fn page_update(
        ctx: &egui::Context,
        shot: &mut MenuCapture<'_>,
        tab: Option<Tab>,
    ) -> egui::accesskit::TreeUpdate {
        if let Some(tab) = tab {
            ctx.data_mut(|data| data.insert_temp(crate::ui::options::tab_id(), tab));
        }
        let blank = ctx.load_texture(
            "blank",
            egui::ColorImage::new([1, 1], vec![INK]),
            Default::default(),
        );
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        paint_page(ctx, screen, shot, &blank);
        BUTTON_FACES.with(|faces| faces.borrow_mut().clear());
        let out = paint_page(ctx, screen, shot, &blank);
        out.platform_output.accesskit_update.unwrap()
    }

    fn page_texts(
        ctx: &egui::Context,
        shot: &mut MenuCapture<'_>,
        tab: Option<Tab>,
    ) -> Vec<String> {
        page_update(ctx, shot, tab)
            .nodes
            .iter()
            .flat_map(|(_, n)| [n.label(), n.value()])
            .flatten()
            .map(str::to_owned)
            .collect()
    }

    /// A number with a decimal point and nothing to say what it is: "0.000", "1.00".
    fn raw_float(text: &str) -> bool {
        let t = text.trim();
        t.contains('.') && t.parse::<f64>().is_ok()
    }

    fn live() -> (Snapshot, Vec<ScoreEntry>) {
        use peck_session::{Game, Rules, authority::*};
        let mut game = Game::new(
            Rules {
                bots: 4,
                seats: 8,
                twists: peck_session::Twists::STANDARD,
                ..Rules::default()
            },
            5,
        );
        for tick in 1..=3 * peck_session::HZ {
            game.tick(Time::at_tick(u64::from(tick), peck_session::HZ).unwrap())
                .unwrap();
        }
        let mut scores: Vec<_> = game.scores().collect();
        scores.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
        let own = scores[0].id;
        (game.snapshot(own).unwrap(), scores)
    }

    const TABS: [Tab; 5] = [
        Tab::Graphics,
        Tab::Audio,
        Tab::Gameplay,
        Tab::Controller,
        Tab::HouseRules,
    ];

    #[test]
    fn the_skirmish_bot_count_lives_on_the_skirmish_page_not_in_settings() {
        let settings = page_texts(
            &context(),
            &mut shot(Page::Settings, AccountView::default()),
            None,
        );
        assert!(
            !settings
                .iter()
                .any(|t| t.contains("bots") || t.contains("Opponents")),
            "{settings:?}"
        );
        for tab in TABS {
            let options = page_texts(
                &context(),
                &mut shot(Page::Advanced, AccountView::default()),
                Some(tab),
            );
            assert!(
                !options.iter().any(|t| t.contains("Skirmish bot")),
                "{options:?}"
            );
        }
        let skirmish = page_texts(
            &context(),
            &mut shot(Page::SkirmishSelect, AccountView::default()),
            None,
        );
        assert!(skirmish.iter().any(|t| t == "Opponents"), "{skirmish:?}");
        assert!(skirmish.iter().any(|t| t == "7 bots"), "{skirmish:?}");
        let host = page_texts(
            &context(),
            &mut shot(Page::HostSelect, AccountView::default()),
            None,
        );
        assert!(host.iter().any(|t| t == "Bot fill"), "{host:?}");
        assert!(host.iter().any(|t| t == "No bots"), "{host:?}");
    }

    #[test]
    fn arena_controls_replace_handling_selectors_on_gameplay_courses_and_pause() {
        let ctx = context();
        let (frame, scores) = live();
        for (page, tab, expected) in [
            (Page::Advanced, Some(Tab::Gameplay), "Mouse vertical scale"),
            (Page::Advanced, Some(Tab::Controller), "Movement deadzone"),
            (Page::Courses, None, "Movement course"),
            (Page::Pause, None, "Camera"),
        ] {
            let mut menu = shot(page, AccountView::default());
            if page == Page::Pause {
                menu.frame = Some(&frame);
                menu.scores = &scores;
            }
            let labels = page_texts(&ctx, &mut menu, tab);
            assert!(labels.iter().any(|l| l.starts_with(expected)), "{labels:?}");
            for retired in [
                "Steering:",
                "View drift:",
                "Steer  ",
                "Drift  ",
                "Steady aim",
                "Look to steer",
            ] {
                assert!(!labels.iter().any(|l| l.starts_with(retired)), "{labels:?}");
            }
        }
    }

    #[test]
    fn personal_sliders_expose_their_ranges_and_steps_to_assistive_tech() {
        let mut menu = shot(Page::Advanced, AccountView::default());
        let mouse = page_update(&context(), &mut menu, Some(Tab::Gameplay));
        let pad = page_update(&context(), &mut menu, Some(Tab::Controller));
        for (tree, name, min, max, step) in [
            (&mouse, "Mouse vertical scale", 0.25, 2., 0.05),
            (&pad, Axis::Vertical.label(), 0.25, 2., 0.05),
            (&pad, Axis::MoveResponse.label(), 1., 2.5, 0.05),
            (&pad, Axis::AimResponse.label(), 1., 2.5, 0.05),
            (&pad, Axis::MoveDeadzone.label(), 0., 0.5, 0.01),
            (&pad, Axis::AimDeadzone.label(), 0., 0.5, 0.01),
            (&pad, Axis::Rumble.label(), 0., 1., 0.01),
        ] {
            let (_, node) = tree
                .nodes
                .iter()
                .find(|(_, node)| node.label() == Some(name))
                .unwrap_or_else(|| panic!("missing slider {name}"));
            assert_eq!(node.min_numeric_value(), Some(min), "{name}");
            assert_eq!(node.max_numeric_value(), Some(max), "{name}");
            assert_eq!(node.numeric_value_step(), Some(step), "{name}");
        }
    }

    #[test]
    fn settings_pages_show_values_a_person_reads_not_raw_floats() {
        let mut quiet = shot(Page::Settings, AccountView::default());
        quiet.settings.master_volume = 0.;
        quiet.settings.sensitivity = 1.;
        let settings = page_texts(&context(), &mut quiet, None);
        for want in ["78°", "1.00×", "Muted"] {
            assert!(
                settings.iter().any(|t| t == want),
                "{want} missing: {settings:?}"
            );
        }
        let mut pages = vec![settings];
        for tab in TABS {
            let mut options = shot(Page::Advanced, AccountView::default());
            options.settings.master_volume = 0.;
            pages.push(page_texts(&context(), &mut options, Some(tab)));
        }
        pages.push(page_texts(
            &context(),
            &mut shot(Page::Accessibility, AccountView::default()),
            None,
        ));
        for (i, texts) in pages.iter().enumerate() {
            // Only the two dimensionless response exponents use bare decimals.
            let raw: Vec<_> = texts
                .iter()
                .filter(|t| raw_float(t))
                .map(String::as_str)
                .collect();
            if i > 0 && TABS.get(i - 1) == Some(&Tab::Controller) {
                assert_eq!(raw.len(), 2, "{texts:?}");
                for pair in [["Move response", "1.00"], ["Aim response", "1.70"]] {
                    assert!(texts.windows(2).any(|row| row == pair), "{texts:?}");
                }
            } else {
                assert!(raw.is_empty(), "page {i} shows raw numbers {raw:?}");
            }
        }
        // Each tab's sliders say what their values are.
        for want in ["60 fps", "100%"] {
            assert!(pages[1].iter().any(|t| t == want), "{want}: {:?}", pages[1]);
        }
        for want in ["Muted", "55%", "32%"] {
            assert!(pages[2].iter().any(|t| t == want), "{want}: {:?}", pages[2]);
        }
        assert!(pages[3].iter().any(|t| t == "25%"), "{:?}", pages[3]);
    }

    #[test]
    fn button_labels_keep_clear_of_their_arrows() {
        let ctx = context();
        let mut seen = Vec::new();
        let check = |seen: &mut Vec<String>| {
            BUTTON_FACES.with(|faces| {
                for (label, text, arrow) in faces.borrow().iter() {
                    assert!(
                        text.right() + 4. <= arrow.left(),
                        "\"{label}\" runs into its arrow: {text:?} {arrow:?}"
                    );
                    seen.push(label.clone());
                }
            })
        };
        for page in [
            Page::Settings,
            Page::Home,
            Page::SkirmishSelect,
            Page::Accessibility,
        ] {
            page_texts(&ctx, &mut shot(page, AccountView::default()), None);
            check(&mut seen);
        }
        for tab in TABS {
            page_texts(
                &ctx,
                &mut shot(Page::Advanced, AccountView::default()),
                Some(tab),
            );
            check(&mut seen);
        }
        let (frame, scores) = live();
        let mut pause = shot(Page::Pause, AccountView::default());
        pause.frame = Some(&frame);
        pause.scores = &scores;
        page_texts(&ctx, &mut pause, None);
        check(&mut seen);
        for want in [
            "Watch opening",
            "Use recommended",
            "Camera",
            "Restart match",
            "Reset mouse vertical scale",
            crate::ui::options::RESET_STICKS,
        ] {
            assert!(
                seen.iter().any(|l| l.starts_with(want)),
                "no {want} button painted: {seen:?}"
            );
        }
        // A label far too long for its button shortens rather than overlapping.
        let painter = ctx.layer_painter(egui::LayerId::background());
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(120., 41.));
        let (text, arrow) = button_face(
            &painter,
            rect,
            1.,
            1.,
            "A label far longer than any button",
            (PAPER, PAPER),
        );
        assert!(text.right() + 4. <= arrow.left(), "{text:?} {arrow:?}");
    }

    #[test]
    fn a_rider_who_never_signs_in_rides_under_their_own_name() {
        let (frame, scores) = live();
        let own = frame.id;
        let character = usize::from(scores.iter().find(|s| s.id == own).unwrap().rider);
        let tagged = |name: &str| format!("{name} · {}", crate::garage::COUNCIL[character].name);
        // The Settings page edits it.
        let mut settings = shot(Page::Settings, AccountView::default());
        settings.settings.rider_name = "Wren Tally".into();
        let texts = page_texts(&context(), &mut settings, None);
        assert!(texts.iter().any(|t| t == "Rider name"), "{texts:?}");
        assert!(texts.iter().any(|t| t == "Wren Tally"), "{texts:?}");
        // The standings name the player's own row with it.
        let mut results = shot(Page::Results, AccountView::default());
        results.frame = Some(&frame);
        results.scores = &scores;
        results.settings.rider_name = "  Wren Tally ".into();
        let texts = page_texts(&context(), &mut results, None);
        let row = texts
            .iter()
            .find(|t| t.starts_with("Place ") && t.contains(", you"))
            .unwrap_or_else(|| panic!("no own row: {texts:?}"));
        assert!(row.contains(&tagged("Wren Tally")), "{row}");
        // The name tag over the riding HUD reads the same.
        let mut play = shot(Page::Play, AccountView::default());
        play.frame = Some(&frame);
        play.scores = &scores;
        play.settings.rider_name = "Wren Tally".into();
        page_texts(&context(), &mut play, None);
        assert_eq!(race_name(&scores, own, character), tagged("Wren Tally"));
        // Only the player's own seat takes it.
        let other = scores.iter().find(|s| s.id != own).unwrap();
        assert!(!race_name(&scores, other.id, usize::from(other.rider)).contains("Wren"));
        // Unset, the character's name as before.
        play.settings.rider_name = " ".into();
        page_texts(&context(), &mut play, None);
        assert_eq!(
            race_name(&scores, own, character),
            crate::garage::COUNCIL[character].name.as_str()
        );
        // Signed in, the My Signet name wins.
        let mut signed = shot(
            Page::Play,
            AccountView {
                name: Some("Alex Rider".into()),
                ..Default::default()
            },
        );
        signed.frame = Some(&frame);
        signed.scores = &scores;
        signed.settings.rider_name = "Wren Tally".into();
        page_texts(&context(), &mut signed, None);
        assert!(!race_name(&scores, own, character).contains("Wren"));
        // The LAN lobby's roster shows it on the player's own row.
        let lobby = peck_session::LobbyStatus {
            arena: Default::default(),
            riders: vec![
                peck_session::LobbyRider {
                    id: 1,
                    character: 0,
                },
                peck_session::LobbyRider {
                    id: 2,
                    character: 3,
                },
            ],
            seats: 4,
            countdown: None,
            mode: Default::default(),
            bots: 0,
            difficulty: 1,
            round: 1,
        };
        let mut waiting = shot(Page::Waiting, AccountView::default());
        waiting.lobby = Some((&lobby, ""));
        waiting.settings.rider_name = "Wren Tally".into();
        TEST_LOBBY_RIDER.with(|r| r.set(Some(2)));
        let texts = page_texts(&context(), &mut waiting, None);
        TEST_LOBBY_RIDER.with(|r| r.set(None));
        let mine = format!("Wren Tally · {}, you", crate::garage::COUNCIL[3].name);
        assert!(
            texts.iter().any(|t| *t == mine),
            "{mine} missing: {texts:?}"
        );
    }

    /// A hosted lobby: the host (seat 1, signed in as Alex Rider) and two
    /// guests, both removable.
    fn hosted_lobby() -> (peck_session::LobbyStatus, AccountView) {
        let rider = |id, character| peck_session::LobbyRider { id, character };
        let lobby = peck_session::LobbyStatus {
            arena: Default::default(),
            riders: vec![rider(1, 0), rider(2, 3), rider(3, 5)],
            seats: 4,
            countdown: None,
            mode: Default::default(),
            bots: 0,
            difficulty: 1,
            round: 1,
        };
        let account = AccountView {
            name: Some("Alex Rider".into()),
            roster_names: std::collections::BTreeMap::from([
                (1, "Alex Rider".into()),
                (2, "Sam Jones".into()),
                (3, "Lee Park".into()),
            ]),
            ..Default::default()
        };
        (lobby, account)
    }

    fn hosting(removable: &[u64], held: &[u64], news: Option<&str>, rejoin: Option<u64>) {
        TEST_HOSTING.with(|h| {
            *h.borrow_mut() = (
                removable.to_vec(),
                held.to_vec(),
                news.map(str::to_owned),
                rejoin,
            )
        });
    }

    /// The host's lobby offers Remove, and Remove and block, on every
    /// guest's row, by the person's name; never on the host's own row.
    #[test]
    fn the_host_lobby_offers_remove_on_each_guest_row_only() {
        let (lobby, account) = hosted_lobby();
        let mut waiting = shot(Page::Waiting, account);
        waiting.lobby = Some((&lobby, ""));
        TEST_LOBBY_RIDER.with(|r| r.set(Some(1)));
        hosting(&[2, 3], &[], Some("Sam Jones is back"), None);
        let texts = page_texts(&context(), &mut waiting, None);
        TEST_LOBBY_RIDER.with(|r| r.set(None));
        hosting(&[], &[], None, None);
        for name in ["Sam Jones", "Lee Park"] {
            for action in ["Remove", "Remove and block"] {
                let said = format!("{action} {name}");
                assert!(texts.contains(&said), "{said} missing: {texts:?}");
            }
        }
        assert!(
            !texts
                .iter()
                .any(|t| t.contains("Remove Alex Rider")
                    || t.contains("Remove and block Alex Rider")),
            "the host's own row offers removal: {texts:?}"
        );
        assert!(texts.iter().any(|t| t == "Sam Jones is back"), "{texts:?}");
    }

    /// A guest's lobby offers no removal at all.
    #[test]
    fn a_guest_lobby_offers_no_remove() {
        let (lobby, account) = hosted_lobby();
        let mut waiting = shot(Page::Waiting, account);
        waiting.lobby = Some((&lobby, ""));
        waiting.lan_role = Some(LanRole::Guest);
        TEST_LOBBY_RIDER.with(|r| r.set(Some(2)));
        hosting(&[1, 3], &[], None, None);
        let texts = page_texts(&context(), &mut waiting, None);
        TEST_LOBBY_RIDER.with(|r| r.set(None));
        hosting(&[], &[], None, None);
        assert!(!texts.iter().any(|t| t.starts_with("Remove")), "{texts:?}");
    }

    /// Mid-match, the host's Pause page lists the guests with Remove and
    /// Block, a held seat marked as dropped.
    #[test]
    fn the_host_pause_page_lists_riders_to_remove() {
        let (frame, scores) = live();
        let guests: Vec<u64> = scores
            .iter()
            .map(|e| e.id)
            .filter(|&id| id != frame.id)
            .take(2)
            .collect();
        let mut pause = shot(Page::Pause, AccountView::default());
        pause.frame = Some(&frame);
        pause.scores = &scores;
        pause.lan_role = Some(LanRole::Host);
        hosting(&guests, &guests[..1], None, None);
        let texts = page_texts(&context(), &mut pause, None);
        hosting(&[], &[], None, None);
        assert_eq!(
            texts
                .iter()
                .filter(|t| t.starts_with("Remove and block "))
                .count(),
            2,
            "{texts:?}"
        );
        assert!(
            texts.iter().any(|t| t.ends_with(", dropped, seat held")),
            "{texts:?}"
        );
    }

    /// After the link to a room dropped, the Join page offers Rejoin with
    /// the seconds left; without one, it doesn't.
    #[test]
    fn the_join_page_offers_rejoin_after_a_drop() {
        hosting(&[], &[], None, Some(42));
        let texts = page_texts(
            &context(),
            &mut shot(Page::Join, AccountView::default()),
            None,
        );
        hosting(&[], &[], None, None);
        assert!(texts.iter().any(|t| t == "Rejoin"), "{texts:?}");
        assert!(
            texts
                .iter()
                .any(|t| t.contains("while the host holds your seat")),
            "{texts:?}"
        );
        let texts = page_texts(
            &context(),
            &mut shot(Page::Join, AccountView::default()),
            None,
        );
        assert!(!texts.iter().any(|t| t == "Rejoin"), "{texts:?}");
    }

    /// The host's lobby with Sam Jones's Remove pressed once, awaiting the
    /// second press; and a guest's Join page offering Rejoin.
    /// `PECK_CAPTURE_DIR=dir cargo test --release -p pecking-order capture_lobby_remove -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_lobby_remove() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        let (lobby, account) = hosted_lobby();
        let mut waiting = shot(Page::Waiting, account);
        waiting.lobby = Some((&lobby, ""));
        TEST_LOBBY_RIDER.with(|r| r.set(Some(1)));
        TEST_REMOVE_ARMED.with(|r| r.set(Some((2, false))));
        hosting(&[2, 3], &[], Some("Lee Park is back"), None);
        let lobby_shot = capture_menus(&mut [(dir.join("lobby-remove.png"), 1280, 720, waiting)]);
        TEST_REMOVE_ARMED.with(|r| r.set(None));
        TEST_LOBBY_RIDER.with(|r| r.set(None));
        hosting(&[], &[], None, Some(42));
        let join = shot(Page::Join, AccountView::default());
        let join_shot = capture_menus(&mut [(dir.join("join-rejoin.png"), 1280, 720, join)]);
        hosting(&[], &[], None, None);
        lobby_shot?;
        join_shot
    }
}
