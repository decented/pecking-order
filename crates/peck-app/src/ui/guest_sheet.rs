//! A couch guest's own controls sheet ("P2 controls"): their invert,
//! stick sensitivity, aim assist, response curves, hold-or-toggle choices and
//! pad buttons. It opens with Start on that guest's pad, in their part of
//! the screen, and their pad works it; player 1's settings stay as they are.
use super::options::{
    Axis, DEADZONE_HINT, RESET_STICKS, RESPONSE_HINT, VERTICAL_HINT, focus_in_pass,
};
use super::*;
use crate::controls::{self, PadControls};
use gilrs::Button;

/// One line of the sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Row {
    Invert,
    Slider(Axis),
    Assist,
    Swap,
    ResetSticks,
    /// Hold or toggle for this action.
    Hold(usize),
    Cruise,
    /// This action's pad button.
    Bind(usize),
    /// Copy player 1's settings.
    SameAsP1,
    Done,
}

fn rows() -> Vec<Row> {
    let mut out = vec![
        Row::Invert,
        Row::Slider(Axis::Sensitivity),
        Row::Assist,
        Row::Slider(Axis::Vertical),
        Row::Slider(Axis::MoveResponse),
        Row::Slider(Axis::AimResponse),
        Row::Slider(Axis::MoveDeadzone),
        Row::Slider(Axis::AimDeadzone),
        Row::Slider(Axis::Rumble),
        Row::Swap,
        Row::ResetSticks,
    ];
    out.extend(controls::TOGGLEABLE.iter().map(|&a| Row::Hold(a)));
    out.push(Row::Cruise);
    out.extend(crate::gamepad::ACTIONS.iter().map(|&a| Row::Bind(a)));
    out.extend([Row::SameAsP1, Row::Done]);
    out
}

/// How far a stick goes to step the cursor once, and back to step again.
const STICK_STEP: f32 = 0.6;
const STICK_REST: f32 = 0.3;

/// A guest's open sheet: the cursor and a button being bound.
#[derive(Clone, Debug, Default)]
pub struct GuestSheet {
    pub sample: Option<crate::gamepad::StickSample>,
    row: usize,
    /// The action whose button the sheet is waiting for.
    listening: Option<usize>,
    note: Option<String>,
    /// The stick's last step, by axis, so a push steps once.
    stick: (i8, i8),
    /// An already deflected stick belongs to the previous screen or pad.
    waiting_for_rest: bool,
    /// A newly assigned movement stick may already be deflected.
    last_swapped: Option<bool>,
    /// Bring the cursor's row into view on the next paint.
    follow: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Nav {
    Up,
    Down,
    Left,
    Right,
    Press,
    Back,
}

impl GuestSheet {
    pub fn open() -> Self {
        Self {
            follow: true,
            ..Default::default()
        }
    }

    pub fn wait_for_neutral(&mut self) {
        // A pending remap belongs to the pad that started it.
        self.listening = None;
        self.sample = None;
        self.waiting_for_rest = true;
        self.stick = (0, 0);
    }

    pub fn enter_from(&mut self, stick: glam::Vec2) {
        if stick.abs().max_element() >= STICK_REST {
            self.wait_for_neutral();
        }
    }

    /// One frame of this guest's pad: its button changes and movement
    /// stick. Returns `false` when the sheet closes.
    pub fn pad(
        &mut self,
        buttons: &[(Button, bool)],
        stick: glam::Vec2,
        mine: &mut PadControls,
        p1: &PadControls,
    ) -> bool {
        let mut open = true;
        let swapped = mine.sticks.swapped;
        if self
            .last_swapped
            .replace(swapped)
            .is_some_and(|old| old != swapped)
        {
            self.waiting_for_rest = true;
            self.stick = (0, 0);
        }
        // Buttons, including Back, still work while the stick returns to rest.
        let stick = if self.waiting_for_rest {
            self.waiting_for_rest = stick.abs().max_element() >= STICK_REST;
            glam::Vec2::ZERO
        } else {
            stick
        };
        let step = |value: f32, last: i8| -> (i8, Option<i8>) {
            if value.abs() >= STICK_STEP {
                let now = value.signum() as i8;
                (now, (now != last).then_some(now))
            } else if value.abs() < STICK_REST {
                (0, None)
            } else {
                (last, None)
            }
        };
        let (x, moved_x) = step(stick.x, self.stick.0);
        let (y, moved_y) = step(stick.y, self.stick.1);
        self.stick = (x, y);
        if self.listening.is_none() {
            match moved_y {
                Some(1) => open &= self.nav(Nav::Up, mine, p1),
                Some(_) => open &= self.nav(Nav::Down, mine, p1),
                None => {}
            }
            match moved_x {
                Some(1) => open &= self.nav(Nav::Right, mine, p1),
                Some(_) => open &= self.nav(Nav::Left, mine, p1),
                None => {}
            }
        }
        for &(button, pressed) in buttons {
            if !pressed || !open {
                continue;
            }
            if let Some(action) = self.listening {
                self.bind(action, button, mine);
                continue;
            }
            let nav = match button {
                Button::DPadUp => Nav::Up,
                Button::DPadDown => Nav::Down,
                Button::DPadLeft => Nav::Left,
                Button::DPadRight => Nav::Right,
                Button::South => Nav::Press,
                Button::East | Button::Start => Nav::Back,
                _ => continue,
            };
            open &= self.nav(nav, mine, p1);
        }
        open
    }

    /// A button pressed while the sheet listens for `action`'s.
    fn bind(&mut self, action: usize, button: Button, mine: &mut PadControls) {
        let name = controls::KEYS[action].0;
        if button == Button::Start {
            self.listening = None;
            self.note = Some("Cancelled.".into());
            return;
        }
        if !crate::gamepad::BUTTONS.contains(&button) {
            self.note = Some("That button stays with the game. Try another, or Start.".into());
            return;
        }
        let moved = mine.bindings.press(action, button);
        let at = crate::gamepad::button_name(button);
        self.note = Some(match moved {
            Some(other) => format!(
                "{name} on {at}. {} moved to {}.",
                controls::KEYS[other].0,
                mine.bindings.label(other).unwrap_or("nothing")
            ),
            None => format!("{name} on {at}."),
        });
        self.listening = None;
    }

    /// Move or act; `false` closes the sheet.
    fn nav(&mut self, nav: Nav, mine: &mut PadControls, p1: &PadControls) -> bool {
        let visible = rows();
        let row = visible[self.row];
        self.follow = true;
        let way = |forward: bool| if forward { 1 } else { -1 };
        match nav {
            Nav::Back => return false,
            Nav::Up | Nav::Down => {
                let n = visible.len() as i32;
                self.row = (self.row as i32 + way(nav == Nav::Down)).rem_euclid(n) as usize;
                self.note = None;
            }
            Nav::Left | Nav::Right => adjust(row, way(nav == Nav::Right), mine),
            Nav::Press => match row {
                Row::Bind(action) => {
                    self.listening = Some(action);
                    self.note = None;
                }
                Row::SameAsP1 => {
                    self.copy_p1(mine, p1);
                }
                Row::Done => return false,
                Row::Slider(_) => {}
                Row::ResetSticks => self.reset_sticks(mine),
                _ => adjust(row, 1, mine),
            },
        }
        true
    }

    fn reset_sticks(&mut self, mine: &mut PadControls) {
        mine.sticks = Default::default();
        self.note = Some("Stick tuning reset.".into());
    }

    fn copy_p1(&mut self, mine: &mut PadControls, p1: &PadControls) {
        *mine = p1.clone();
        self.note = Some("Set as player 1's.".into());
    }
}

/// Step `row`'s value one way (`1` or `-1`); a two-way choice flips.
fn adjust(row: Row, way: i32, mine: &mut PadControls) {
    match row {
        Row::Invert => mine.invert_y = !mine.invert_y,
        Row::Assist => mine.aim_assist = !mine.aim_assist,
        Row::Cruise => mine.cruise = !mine.cruise,
        Row::Hold(action) => mine.toggles ^= 1 << action,
        Row::Slider(axis) => axis.adjust(way, &mut mine.sensitivity, &mut mine.sticks),
        Row::Swap => mine.sticks.swapped = !mine.sticks.swapped,
        Row::ResetSticks | Row::Bind(_) | Row::SameAsP1 | Row::Done => {}
    }
}

/// The sheet's size for a player's part of the window: a size up from the
/// menus', as their HUD is.
fn sheet_scale(size: egui::Vec2) -> f32 {
    (interface_scale(size, false) * 1.4)
        .min(1.3)
        .min(size.x / 420.)
        .min(size.y / 240.)
}

/// Paint each open sheet in its player's part of the window (`parts`, as
/// [`split_parts`] gives them, player 1's first).
pub fn paint_guest_sheets(
    ui: &mut Ui,
    parts: &[[f32; 4]],
    sheets: &mut [Option<GuestSheet>],
    settings: &mut Settings,
    p1_events: &[egui::Event],
) {
    // P1's menus have already handled these events. Leave real keyboard,
    // pointer and accessibility input available to the focused guest widget.
    if !p1_events.is_empty() {
        ui.input_mut(|input| {
            input.events.retain(|event| {
                !matches!(event, egui::Event::Key { .. }) || !p1_events.contains(event)
            });
        });
    }
    let full = ui.max_rect();
    let p1 = settings.pad_controls();
    let text_size = settings.accessibility.text_size;
    for (slot, (part, sheet)) in parts.iter().skip(1).zip(sheets.iter_mut()).enumerate() {
        let Some(open) = sheet else {
            continue;
        };
        let [x, y, w, h] = *part;
        let rect = Rect::from_min_size(
            full.min + vec2(x * full.width(), y * full.height()),
            vec2(w * full.width(), h * full.height()),
        );
        let mine = &mut settings.guest_controls[slot.min(2)];
        if !paint_sheet(ui, rect, slot + 2, text_size, open, mine, &p1) {
            *sheet = None;
        }
    }
}

/// Paint player `number`'s sheet over `rect`, their part of the window.
/// A pointer works it too. Returns `false` when Done was clicked.
pub fn paint_sheet(
    ui: &mut Ui,
    rect: Rect,
    number: usize,
    text_size: TextSize,
    sheet: &mut GuestSheet,
    mine: &mut PadControls,
    p1: &PadControls,
) -> bool {
    fonts::set(text_size.factor());
    let open = ui
        .scope_builder(
            egui::UiBuilder::new()
                .max_rect(rect)
                .id_salt(("guest controls sheet", number)),
            |ui| {
                ui.set_clip_rect(rect.intersect(ui.clip_rect()));
                sheet_body(ui, rect, number, sheet, mine, p1)
            },
        )
        .inner;
    fonts::set(1.);
    open
}

fn sheet_body(
    ui: &mut Ui,
    rect: Rect,
    number: usize,
    sheet: &mut GuestSheet,
    mine: &mut PadControls,
    p1: &PadControls,
) -> bool {
    let scale = sheet_scale(rect.size());
    let painter = ui.painter().clone();
    painter.rect_filled(rect, 0., Color32::from_rgba_unmultiplied(23, 34, 39, 240));
    let margin = 12. * scale;
    let mut inner = rect.shrink(margin);
    // In a wide part, one readable column.
    let room = inner.width();
    inner.set_width(room.min(760. * scale));
    inner = inner.translate(vec2((room - inner.width()) * 0.5, 0.));
    let title = painter.layout_no_wrap(
        format!("P{number} controls"),
        fonts::new(22. * scale, FontFamily::Name("Display".into())),
        MINT,
    );
    let title_size = title.size();
    painter.galley(inner.min, title, MINT);
    let choices = rows();
    // A controller user has no hover cue. Keep the position visible even
    // when a binding confirmation replaces the navigation tip.
    let position = painter.layout_no_wrap(
        format!("{} / {}", sheet.row + 1, choices.len()),
        fonts::proportional(15. * scale),
        PAPER,
    );
    if title_size.x + position.size().x + 12. * scale <= inner.width() {
        let top = inner.top() + (title_size.y - position.size().y).max(0.) * 0.5;
        painter.galley(
            pos2(inner.right() - position.size().x, top),
            position,
            PAPER,
        );
    }
    let (line, tint) = match (&sheet.note, sheet.listening) {
        (_, Some(action)) => (
            format!(
                "Press a button for {} · Start cancels",
                controls::KEYS[action].0
            ),
            ORANGE,
        ),
        (Some(note), None) => (note.clone(), ORANGE),
        (None, None) => (
            "D-pad up and down to choose · left and right to change · A sets · B is done".into(),
            PAPER,
        ),
    };
    let hint = fit_layout(
        &painter,
        line.clone(),
        fonts::proportional(14. * scale),
        tint,
        inner.width(),
    );
    let hint_top = inner.top() + title_size.y + 2. * scale;
    let hint_height = hint.size().y;
    painter.galley(pos2(inner.left(), hint_top), hint, tint);
    let body = Rect::from_min_max(
        pos2(inner.left(), hint_top + hint_height + 6. * scale),
        inner.max,
    );
    let mut open = true;
    let follow = std::mem::take(&mut sheet.follow);
    ui.scope_builder(egui::UiBuilder::new().max_rect(body), |ui| {
        let scroll = &mut ui.spacing_mut().scroll;
        scroll.dormant_background_opacity = 0.5;
        scroll.dormant_handle_opacity = 1.;
        scroll.floating_width = (4. * scale).max(2.);
        egui::ScrollArea::vertical()
            .id_salt("guest controls rows")
            .auto_shrink([false, false])
            .max_height(body.height())
            .min_scrolled_height(0.)
            .animated(false)
            .show(ui, |ui| {
                // Room around the rows for the cursor's frame, and for the
                // scroll bar on the right.
                egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        left: (5. * scale) as i8,
                        right: (12. * scale) as i8,
                        top: (4. * scale) as i8,
                        bottom: (4. * scale) as i8,
                    })
                    .show(ui, |ui| {
                        ui.spacing_mut().item_spacing.y = 4. * scale;
                        for (i, row) in choices.into_iter().enumerate() {
                            if let Row::Hold(_) | Row::Bind(_) | Row::SameAsP1 = row {
                                let first = match row {
                                    Row::Hold(a) => a == controls::TOGGLEABLE[0],
                                    Row::Bind(a) => a == crate::gamepad::ACTIONS[0],
                                    _ => false,
                                };
                                if first {
                                    widgets::rule(ui, scale);
                                }
                            }
                            let hint = match row {
                                Row::Slider(Axis::Vertical) => Some(VERTICAL_HINT),
                                Row::Slider(Axis::MoveResponse) => Some(RESPONSE_HINT),
                                Row::Slider(Axis::MoveDeadzone) => Some(DEADZONE_HINT),
                                _ => None,
                            };
                            if let Some(text) = hint {
                                widgets::paragraph(ui, scale, text, PAPER);
                            }
                            if row == Row::Done {
                                // Done sits beside Same as player 1's.
                                continue;
                            }
                            let before = focus_in_pass(ui);
                            let response =
                                ui.scope(|ui| {
                                    if row == Row::SameAsP1 {
                                        return ui
                                            .horizontal(|ui| {
                                                let mut done = false;
                                                let same =
                                                    widgets::button(ui, scale, "Same as P1", true);
                                                let same_rect = ui.min_rect();
                                                done |= widgets::button(ui, scale, "Done", true);
                                                (same, done, same_rect)
                                            })
                                            .inner;
                                    }
                                    paint_row(ui, scale, row, sheet, mine);
                                    if let Row::Slider(
                                        axis @ (Axis::MoveDeadzone | Axis::AimDeadzone),
                                    ) = row
                                        && let Some(sample) = sheet.sample
                                    {
                                        stick_meter::guest(
                                            ui,
                                            scale,
                                            mine.sticks,
                                            sample,
                                            axis == Axis::AimDeadzone,
                                        );
                                    }
                                    (false, false, Rect::NOTHING)
                                });
                            let (same, done, same_rect) = response.inner;
                            let focused = focus_in_pass(ui)
                                .filter(|id| Some(*id) != before)
                                .and_then(|id| ui.ctx().read_response(id))
                                .filter(|r| r.gained_focus());
                            let pointer = response.response.contains_pointer()
                                && ui.input(|i| i.pointer.any_pressed());
                            let point = if pointer {
                                ui.input(|i| i.pointer.interact_pos())
                            } else {
                                focused.as_ref().map(|r| r.rect.center())
                            };
                            if let Some(point) = point {
                                let on_done = row == Row::SameAsP1 && !same_rect.contains(point);
                                sheet.row = i + usize::from(on_done);
                                sheet.note = None;
                            }
                            let here = sheet.row;
                            if same {
                                sheet.copy_p1(mine, p1);
                            }
                            if done {
                                open = false;
                            }
                            let full = response.response.rect;
                            // The cursor: a mint frame around its row, or around
                            // Same as P1 or Done on the last line.
                            let cursor = if row == Row::SameAsP1 {
                                if here == i {
                                    Some(same_rect)
                                } else if here == i + 1 {
                                    Some(Rect::from_min_max(
                                        pos2(
                                            same_rect.right() + ui.spacing().item_spacing.x,
                                            full.top(),
                                        ),
                                        pos2(full.right(), full.bottom()),
                                    ))
                                } else {
                                    None
                                }
                            } else {
                                (here == i).then_some(full)
                            };
                            if let Some(cursor) = cursor {
                                ui.painter().rect_stroke(
                                    cursor.expand(2. * scale),
                                    2. * scale,
                                    Stroke::new(2. * scale, MINT),
                                    egui::StrokeKind::Outside,
                                );
                                if follow
                                    || (focused.is_some()
                                        && !pointer
                                        && ui.input(|i| i.pointer.delta() == egui::Vec2::ZERO))
                                {
                                    ui.scroll_to_rect(full.expand(4. * scale), None);
                                }
                            }
                        }
                    });
            });
    });
    open
}

/// A row's label column, in units of `scale`.
const LABEL_WIDTH: f32 = 190.;

fn paint_row(ui: &mut Ui, scale: f32, row: Row, sheet: &mut GuestSheet, mine: &mut PadControls) {
    let look = &widgets::ON_INK;
    // The label column: narrower in a narrow part, so the chips keep room.
    let label_width = (ui.available_width() / scale * 0.4).min(LABEL_WIDTH);
    let label = Some((row_name(row), label_width));
    let on_off = [(false, "Off"), (true, "On")];
    let a11y = |name: &'static str| move |chip: &str| format!("{name}: {chip}");
    match row {
        Row::Invert => {
            widgets::choices(
                ui,
                scale,
                label,
                &mut mine.invert_y,
                &on_off,
                a11y("Invert look"),
                look,
            );
        }
        Row::Assist => {
            widgets::choices(
                ui,
                scale,
                label,
                &mut mine.aim_assist,
                &on_off,
                a11y("Aim assist"),
                look,
            );
        }
        Row::Cruise => {
            widgets::choices(
                ui,
                scale,
                label,
                &mut mine.cruise,
                &on_off,
                a11y("Cruise"),
                look,
            );
        }
        Row::Swap => {
            widgets::choices(
                ui,
                scale,
                label,
                &mut mine.sticks.swapped,
                &on_off,
                a11y("Swap sticks"),
                look,
            );
        }
        Row::ResetSticks => {
            if widgets::button(ui, scale, RESET_STICKS, true) {
                sheet.reset_sticks(mine);
            }
        }
        Row::Hold(action) => {
            let mut toggled = mine.toggles & (1 << action) != 0;
            let name = controls::KEYS[action].0;
            if widgets::choices(
                ui,
                scale,
                Some((name, label_width)),
                &mut toggled,
                &[(false, "Hold"), (true, "Toggle")],
                |chip| format!("{name}: {chip}"),
                look,
            ) {
                mine.toggles ^= 1 << action;
            }
        }
        Row::Slider(axis) => {
            ui.horizontal(|ui| {
                let width = label_width * scale - ui.spacing().item_spacing.x;
                let galley = fit_layout(
                    ui.painter(),
                    row_name(row).to_owned(),
                    fonts::proportional(15. * scale),
                    MINT,
                    width,
                );
                let (rect, _) = ui.allocate_exact_size(
                    vec2(width, galley.size().y.max(28. * scale)),
                    egui::Sense::hover(),
                );
                ui.painter().galley(
                    pos2(rect.left(), rect.center().y - galley.size().y * 0.5),
                    galley,
                    MINT,
                );
                axis.slider(ui, scale, &mut mine.sensitivity, &mut mine.sticks, false);
            });
        }
        Row::Bind(action) => bind_row(ui, scale, action, sheet, mine),
        Row::SameAsP1 | Row::Done => {}
    }
}

fn row_name(row: Row) -> &'static str {
    match row {
        Row::Invert => "Invert look",
        Row::Slider(Axis::Sensitivity) => "Stick aim",
        Row::Assist => "Aim assist",
        Row::Slider(Axis::MoveDeadzone) => "Move deadzone",
        Row::Slider(Axis::Vertical) => "Vertical scale",
        Row::Slider(axis) => axis.label(),
        Row::Swap => "Swap sticks",
        Row::ResetSticks => RESET_STICKS,
        Row::Cruise => "Cruise",
        Row::Hold(action) | Row::Bind(action) => controls::KEYS[action].0,
        Row::SameAsP1 => "Same as P1",
        Row::Done => "Done",
    }
}

/// An action and its pad button; a click listens for a new one.
fn bind_row(ui: &mut Ui, scale: f32, action: usize, sheet: &mut GuestSheet, mine: &PadControls) {
    let name = controls::KEYS[action].0;
    let button = mine.bindings.label(action).unwrap_or("Unbound");
    let listening = sheet.listening == Some(action);
    // The row stands as tall as its name and button need, each centred
    // in it by its glyph box.
    let name_font = fonts::proportional(15. * scale);
    let key_font = fonts::new(16. * scale, FontFamily::Name("Display".into()));
    let pad = (2. * scale).max(2.5);
    let height = widgets::label_height(ui.painter(), &key_font, 24. * scale, pad)
        .max(widgets::label_height(ui.painter(), &name_font, 0., pad));
    let (rect, response) =
        ui.allocate_exact_size(vec2(ui.available_width(), height), egui::Sense::click());
    accessible_button(&response, &format!("{name}, {button}"));
    let hot = listening || response.hovered();
    let painter = ui.painter();
    if hot {
        painter.rect_filled(rect, 2., MINT);
    } else {
        painter.rect_filled(rect, 2., widgets::SLATE);
    }
    let (name_ink, key_ink) = if hot { (INK, INK) } else { (PAPER, MINT) };
    let name_galley = painter.layout_no_wrap(name.to_owned(), name_font.clone(), name_ink);
    painter.galley(
        pos2(
            rect.left() + 7. * scale,
            widgets::centred_top(painter, &name_font, rect),
        ),
        name_galley,
        name_ink,
    );
    let key_galley = painter.layout_no_wrap(
        if listening {
            "Listening…".to_owned()
        } else {
            button.to_owned()
        },
        key_font.clone(),
        key_ink,
    );
    painter.galley(
        pos2(
            rect.left() + rect.width() * 0.62,
            widgets::centred_top(painter, &key_font, rect),
        ),
        key_galley,
        key_ink,
    );
    if response.clicked() {
        sheet.listening = Some(action);
        sheet.note = None;
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    fn press(sheet: &mut GuestSheet, button: Button, mine: &mut PadControls) -> bool {
        sheet.pad(
            &[(button, true), (button, false)],
            glam::Vec2::ZERO,
            mine,
            &PadControls::default(),
        )
    }

    /// The pad works every row: invert flips, the stick steps once per push,
    /// a binding swaps, B closes.
    #[test]
    fn a_guest_pad_works_the_sheet() {
        let mut mine = PadControls::default();
        let mut sheet = GuestSheet::open();
        assert!(press(&mut sheet, Button::South, &mut mine));
        assert!(mine.invert_y, "A on Invert look flips it");
        // Down to Stick aim with the stick, held: one step.
        for _ in 0..5 {
            sheet.pad(&[], glam::vec2(0., -1.), &mut mine, &PadControls::default());
        }
        assert_eq!(rows()[sheet.row], Row::Slider(Axis::Sensitivity));
        press(&mut sheet, Button::DPadRight, &mut mine);
        assert!((mine.sensitivity - 1.05).abs() < 1e-4);
        // To Fire / charge's button, and bind it to RB.
        let fire = rows()
            .iter()
            .position(|r| *r == Row::Bind(controls::PRIMARY_FIRE))
            .unwrap();
        sheet.row = fire;
        press(&mut sheet, Button::South, &mut mine);
        assert_eq!(sheet.listening, Some(controls::PRIMARY_FIRE));
        press(&mut sheet, Button::RightTrigger, &mut mine);
        assert_eq!(
            mine.bindings.button(controls::PRIMARY_FIRE),
            Some(Button::RightTrigger)
        );
        assert_eq!(
            mine.bindings.button(controls::PECK),
            Some(Button::RightTrigger2)
        );
        // Bound, the sheet takes B as Back again: it closes.
        assert!(!press(&mut sheet, Button::East, &mut mine));
        // Same as P1 copies player 1's.
        let mut sheet = GuestSheet::open();
        sheet.row = rows().iter().position(|r| *r == Row::SameAsP1).unwrap();
        press(&mut sheet, Button::South, &mut mine);
        assert_eq!(mine, PadControls::default());
    }

    #[test]
    fn a_replacement_pad_cannot_complete_the_previous_pads_binding() {
        let mut sheet = GuestSheet::open();
        let mut mine = PadControls::default();
        sheet.row = rows()
            .iter()
            .position(|r| *r == Row::Bind(controls::PRIMARY_FIRE))
            .unwrap();
        assert!(press(&mut sheet, Button::South, &mut mine));
        assert_eq!(sheet.listening, Some(controls::PRIMARY_FIRE));
        sheet.wait_for_neutral();
        assert!(!press(&mut sheet, Button::East, &mut mine));
        assert_eq!(mine, PadControls::default());
    }

    #[test]
    fn a_swap_waits_for_the_new_movement_stick_to_rest() {
        let mut sheet = GuestSheet::open();
        let mut mine = PadControls::default();
        sheet.row = rows().iter().position(|r| *r == Row::Swap).unwrap();
        assert!(press(&mut sheet, Button::South, &mut mine));
        assert!(mine.sticks.swapped);
        for x in [0.95, 0.5, -1., 0.] {
            assert!(sheet.pad(&[], glam::vec2(x, 0.), &mut mine, &PadControls::default()));
            assert!(mine.sticks.swapped);
        }
        assert!(sheet.pad(&[], glam::Vec2::X, &mut mine, &PadControls::default()));
        assert!(!mine.sticks.swapped);
    }

    #[test]
    fn guest_pad_tunes_each_axis_and_resets_only_its_sticks() {
        let mut sheet = GuestSheet::open();
        let mut mine = PadControls::default();
        for row in rows() {
            assert_eq!(rows()[sheet.row], row);
            match row {
                Row::Slider(axis) => {
                    let before = mine.clone();
                    press(&mut sheet, Button::DPadRight, &mut mine);
                    assert_ne!(mine, before, "{axis:?}");
                    press(&mut sheet, Button::DPadLeft, &mut mine);
                    assert_eq!(mine, before, "{axis:?}");
                    press(&mut sheet, Button::DPadRight, &mut mine);
                }
                Row::Invert | Row::Assist | Row::Swap => {
                    press(&mut sheet, Button::South, &mut mine);
                }
                Row::ResetSticks => {
                    assert!(mine.sticks.swapped);
                    assert_eq!(mine.sticks.vertical_scale, 1.05);
                    assert_eq!(mine.sticks.move_response, 1.05);
                    assert_eq!(mine.sticks.aim_response, 1.75);
                    assert_eq!(mine.sticks.steering_deadzone, 0.19);
                    assert_eq!(mine.sticks.aim_deadzone, 0.17);
                    assert_eq!(mine.sticks.rumble, 0.71);
                    let mut expected = mine.clone();
                    expected.sticks = Default::default();
                    press(&mut sheet, Button::South, &mut mine);
                    assert_eq!(mine, expected);
                    return;
                }
                _ => unreachable!(),
            }
            press(&mut sheet, Button::DPadDown, &mut mine);
        }
        panic!("Missing reset row");
    }

    #[test]
    fn the_main_pads_arrow_does_not_adjust_a_focused_guest_slider() {
        let ctx = options::tuning_context();
        let mut settings = Settings::default();
        let mut sheets = [Some(GuestSheet::open())];
        let parts = [[0., 0., 0.5, 1.], [0.5, 0., 0.5, 1.]];
        let mut paint = |events: Vec<egui::Event>, from_p1: bool, settings: &mut Settings| {
            let raw = egui::RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.))),
                events: events.clone(),
                ..Default::default()
            };
            ctx.run_ui(raw, |ui| {
                paint_guest_sheets(
                    ui,
                    &parts,
                    &mut sheets,
                    settings,
                    if from_p1 { &events } else { &[] },
                );
            })
        };
        let _ = paint(vec![], false, &mut settings);
        let update = paint(vec![], false, &mut settings)
            .platform_output
            .accesskit_update
            .unwrap();
        let (node, _) = update
            .nodes
            .iter()
            .find(|(_, n)| n.label() == Some(Axis::Sensitivity.label()))
            .unwrap();
        let slider = ctx.viewport(|v| {
            v.prev_pass
                .widgets
                .layers()
                .flat_map(|(_, widgets)| widgets.iter())
                .find(|w| w.id.accesskit_id() == *node)
                .unwrap()
                .id
        });
        let tap = |physical_key| {
            [true, false]
                .map(|pressed| egui::Event::Key {
                    key: egui::Key::ArrowRight,
                    physical_key,
                    pressed,
                    repeat: false,
                    modifiers: egui::Modifiers::NONE,
                })
                .to_vec()
        };
        ctx.memory_mut(|m| m.request_focus(slider));
        let before = settings.guest_controls[0].sensitivity;
        let _ = paint(tap(None), true, &mut settings);
        assert_eq!(settings.guest_controls[0].sensitivity, before);
        ctx.memory_mut(|m| m.request_focus(slider));
        let _ = paint(tap(Some(egui::Key::ArrowRight)), false, &mut settings);
        assert!((settings.guest_controls[0].sensitivity - before - 0.05).abs() < 1e-5);
        let sheet = sheets[0].as_mut().unwrap();
        let mine = &mut settings.guest_controls[0];
        press(sheet, Button::DPadDown, mine);
        press(sheet, Button::DPadRight, mine);
        assert!((mine.sensitivity - before - 0.10).abs() < 1e-5);
    }

    #[test]
    fn tiny_guest_sheet_scrolls_to_each_pad_slider_and_reset() {
        let ctx = options::tuning_context();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(330., 220.));
        let mut sheet = GuestSheet::open();
        sheet.sample = Some(audit_sample());
        let mut mine = PadControls::default();
        let p1 = PadControls::default();
        for (index, row) in rows().into_iter().enumerate() {
            assert_eq!(sheet.row, index);
            let mut paint = || {
                ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| {
                        paint_sheet(ui, screen, 2, TextSize::Huge, &mut sheet, &mut mine, &p1);
                    },
                )
            };
            let _ = paint();
            let update = paint().platform_output.accesskit_update.unwrap();
            let label = match row {
                Row::Slider(axis) => Some(axis.label()),
                Row::ResetSticks => Some(RESET_STICKS),
                _ => None,
            };
            if let Some(label) = label {
                let (id, _) = update
                    .nodes
                    .iter()
                    .find(|(_, node)| node.label() == Some(label))
                    .unwrap();
                let visible = ctx.viewport(|v| {
                    v.prev_pass
                        .widgets
                        .layers()
                        .flat_map(|(_, widgets)| widgets.iter())
                        .any(|w| {
                            w.id.accesskit_id() == *id && w.interact_rect.contains_rect(w.rect)
                        })
                });
                assert!(visible, "{label} was clipped");
            }
            press(&mut sheet, Button::DPadDown, &mut mine);
        }
    }

    /// A sheet open for the menu audit: P2's, the cursor on Aim assist.
    pub(in crate::ui) fn audit_sheet() -> (GuestSheet, PadControls) {
        let mut mine = PadControls {
            invert_y: true,
            toggles: 1 << controls::PRIMARY_FIRE,
            ..Default::default()
        };
        mine.bindings
            .press(controls::PRIMARY_FIRE, Button::RightTrigger);
        let sheet = GuestSheet {
            row: 2,
            note: Some("Fire / charge on RB. Peck moved to RT.".into()),
            follow: true,
            ..Default::default()
        };
        (sheet, mine)
    }

    fn audit_sample() -> crate::gamepad::StickSample {
        crate::gamepad::StickSample {
            left: glam::vec2(0.12, 0.),
            right: glam::vec2(-0.6, 0.8),
        }
    }

    pub(in crate::ui) fn audit_sticks() -> (GuestSheet, PadControls) {
        let mut sheet = GuestSheet::open();
        sheet.row = rows()
            .iter()
            .position(|r| *r == Row::Slider(Axis::MoveDeadzone))
            .unwrap();
        sheet.sample = Some(audit_sample());
        (sheet, PadControls::default())
    }
}
