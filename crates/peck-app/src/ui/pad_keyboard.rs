//! A keyboard for the pad. When a text field gets focus from the pad (or A
//! is pressed on it), a panel of keys opens beside it: the D-pad moves over
//! the keys, A types one, X deletes, Y types a space, Start is Done and B
//! closes it. A room code gets its own layout: six slots from the code
//! alphabet, spaced as the game shows codes ("KMT RWX").
//!
//! The desktop sends the pad's presses here (see [`feed`]) instead of turning
//! them into key events while the panel is open.
use super::*;

/// A pad button press, as the keyboard reads it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PadPress {
    Up,
    Down,
    Left,
    Right,
    /// Type the chosen key.
    A,
    /// Close the keyboard.
    B,
    /// Delete the last character.
    X,
    /// Type a space.
    Y,
    /// Done.
    Start,
}

/// Which keys a field offers.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Layout {
    /// A room code: the code alphabet in six slots, or a pasted invite.
    Code,
    /// Letters, digits and a little punctuation.
    Full,
}

/// A text field the keyboard can type into.
#[derive(Clone, Copy)]
pub(super) struct Field {
    /// The field's name over the keys, in capitals.
    pub name: &'static str,
    pub layout: Layout,
    /// The most characters the field takes.
    pub limit: usize,
    /// Start the text and each word with a capital (a name, not a link).
    pub capitals: bool,
    /// Show dots, not the text (a link that carries a secret).
    pub secret: bool,
}

impl Field {
    pub(super) const fn code(name: &'static str) -> Self {
        Self {
            name,
            layout: Layout::Code,
            limit: 512,
            capitals: false,
            secret: false,
        }
    }
    pub(super) const fn name(name: &'static str, limit: usize) -> Self {
        Self {
            name,
            layout: Layout::Full,
            limit,
            capitals: true,
            secret: false,
        }
    }
    pub(super) const fn link(name: &'static str) -> Self {
        Self {
            name,
            layout: Layout::Full,
            limit: 2048,
            capitals: false,
            secret: false,
        }
    }
    pub(super) const fn secret(name: &'static str) -> Self {
        Self {
            secret: true,
            ..Self::link(name)
        }
    }
}

/// The 24 letters a room code uses: no I and no O.
pub(super) const CODE_ALPHABET: &str = "ABCDEFGHJKLMNPQRSTUVWXYZ";
/// Letters in a room code.
const CODE_LEN: usize = 6;

#[derive(Clone, Copy, PartialEq, Debug)]
enum Key {
    Char(char),
    Shift,
    Space,
    Back,
    Paste,
    Done,
}

impl Key {
    fn label(self, upper: bool) -> String {
        match self {
            Key::Char(c) if upper => c.to_uppercase().collect(),
            Key::Char(c) => c.to_string(),
            Key::Shift => "Shift".into(),
            Key::Space => "Space".into(),
            Key::Back => "Delete".into(),
            Key::Paste => "Paste".into(),
            Key::Done => "Done".into(),
        }
    }
}

const FULL_ROWS: [&str; 4] = ["1234567890", "qwertyuiop", "asdfghjkl'", "zxcvbnm-./"];
const CODE_ROWS: [&str; 3] = ["ABCDEFGH", "JKLMNPQR", "STUVWXYZ"];

/// Each row's keys with their widths in columns.
fn rows(layout: Layout) -> Vec<Vec<(Key, u8)>> {
    let letters = |rows: &[&str]| -> Vec<Vec<(Key, u8)>> {
        rows.iter()
            .map(|row| row.chars().map(|c| (Key::Char(c), 1)).collect())
            .collect()
    };
    match layout {
        Layout::Full => {
            let mut rows = letters(&FULL_ROWS);
            rows.push(vec![
                (Key::Shift, 2),
                (Key::Space, 2),
                (Key::Back, 2),
                (Key::Paste, 2),
                (Key::Done, 2),
            ]);
            rows
        }
        Layout::Code => {
            let mut rows = letters(&CODE_ROWS);
            rows.push(vec![(Key::Back, 2), (Key::Paste, 3), (Key::Done, 3)]);
            rows
        }
    }
}

/// The open keyboard, kept between frames.
#[derive(Clone, Copy)]
struct Open {
    /// The text field it types into.
    target: egui::Id,
    row: usize,
    key: usize,
    /// The next letter is a capital.
    shift: bool,
    /// The field was painted this frame.
    seen: bool,
    /// Where the panel was drawn, so a click on it keeps the field's focus.
    panel: Rect,
}

fn state_id() -> egui::Id {
    egui::Id::new("pad keyboard")
}
fn presses_id() -> egui::Id {
    egui::Id::new("pad keyboard presses")
}
fn paste_id() -> egui::Id {
    egui::Id::new("pad keyboard paste")
}
fn controller_id() -> egui::Id {
    egui::Id::new("pad keyboard controller")
}

/// Hand the pad's presses since the last frame to the keyboard.
pub fn feed(ctx: &egui::Context, presses: impl IntoIterator<Item = PadPress>) {
    let presses: Vec<PadPress> = presses.into_iter().collect();
    if presses.is_empty() {
        return;
    }
    ctx.data_mut(|data| {
        data.get_temp_mut_or_default::<Vec<PadPress>>(presses_id())
            .extend(presses)
    });
    ctx.request_repaint();
}

/// Whether the keyboard is open, so the pad's presses belong to it.
pub fn is_open(ctx: &egui::Context) -> bool {
    ctx.data(|data| data.get_temp::<Open>(state_id()).is_some())
}

/// Whether the Paste key was pressed: the desktop then pastes the clipboard
/// into the field.
pub fn take_paste(ctx: &egui::Context) -> bool {
    ctx.data_mut(|data| data.remove_temp::<bool>(paste_id()).unwrap_or(false))
}

/// Before a frame's pages: whether the pad is the device in use.
pub(super) fn begin(ctx: &egui::Context, controller: bool) {
    ctx.data_mut(|data| {
        data.insert_temp(controller_id(), controller);
        if let Some(mut open) = data.get_temp::<Open>(state_id()) {
            open.seen = false;
            data.insert_temp(state_id(), open);
        }
    });
}

/// Close the keyboard and let go of its field, such as between captures.
#[cfg(test)]
pub(super) fn close(ctx: &egui::Context) {
    ctx.data_mut(|data| data.remove::<Open>(state_id()));
    ctx.memory_mut(|memory| {
        if let Some(id) = memory.focused() {
            memory.surrender_focus(id);
        }
    });
}

/// After a frame's pages: a keyboard whose field wasn't drawn closes, and
/// presses nobody read are dropped.
pub(super) fn end(ctx: &egui::Context) {
    ctx.data_mut(|data| {
        if data
            .get_temp::<Open>(state_id())
            .is_some_and(|open| !open.seen)
        {
            data.remove::<Open>(state_id());
        }
        data.remove::<Vec<PadPress>>(presses_id());
    });
}

fn take_presses(ctx: &egui::Context) -> Vec<PadPress> {
    ctx.data_mut(|data| data.remove_temp::<Vec<PadPress>>(presses_id()))
        .unwrap_or_default()
}

/// A room code's letters, if `text` is one being typed (spaces and dashes
/// aside, only code letters, at most six).
fn code_letters(text: &str) -> Option<String> {
    let mut letters = String::new();
    for c in text.chars().filter(|c| !c.is_whitespace() && *c != '-') {
        let c = c.to_ascii_uppercase();
        if !CODE_ALPHABET.contains(c) || letters.len() >= CODE_LEN {
            return None;
        }
        letters.push(c);
    }
    Some(letters)
}

/// A code's letters as the game shows them: "KMT RWX".
fn spaced(letters: &str) -> String {
    if letters.len() > 3 {
        format!("{} {}", &letters[..3], &letters[3..])
    } else {
        letters.to_owned()
    }
}

/// Whether the next letter of a name starts a word.
fn word_start(text: &str) -> bool {
    text.is_empty() || text.ends_with(' ')
}

/// What a key press did.
enum Typed {
    Edited,
    Done,
    Nothing,
}

fn type_key(key: Key, text: &mut String, field: Field, open: &mut Open) -> Typed {
    match field.layout {
        Layout::Code => {
            let letters = code_letters(text);
            match key {
                Key::Char(c) => {
                    let mut letters = letters.unwrap_or_default();
                    if letters.len() < CODE_LEN {
                        letters.push(c);
                    }
                    *text = spaced(&letters);
                }
                Key::Back => match letters {
                    Some(mut letters) => {
                        letters.pop();
                        *text = spaced(&letters);
                    }
                    // A pasted invite goes in one press.
                    None => text.clear(),
                },
                Key::Done => return Typed::Done,
                Key::Paste | Key::Shift | Key::Space => return Typed::Nothing,
            }
        }
        Layout::Full => {
            let room = text.chars().count() < field.limit;
            match key {
                Key::Char(c) if room => {
                    if open.shift {
                        text.extend(c.to_uppercase());
                    } else {
                        text.push(c);
                    }
                    open.shift = field.capitals && word_start(text);
                }
                Key::Space if room && !word_start(text) => {
                    text.push(' ');
                    open.shift = field.capitals;
                }
                Key::Back => {
                    text.pop();
                    open.shift = field.capitals && word_start(text);
                }
                Key::Shift => {
                    open.shift = !open.shift;
                    return Typed::Nothing;
                }
                Key::Done => return Typed::Done,
                _ => return Typed::Nothing,
            }
        }
    }
    Typed::Edited
}

/// Move the selection by one key, keeping the column when changing rows.
fn step(rows: &[Vec<(Key, u8)>], open: &mut Open, press: PadPress) {
    let start = |row: &[(Key, u8)], key: usize| -> u32 {
        row[..key].iter().map(|(_, w)| u32::from(*w)).sum()
    };
    match press {
        PadPress::Left | PadPress::Right => {
            let n = rows[open.row].len();
            open.key = if press == PadPress::Left {
                (open.key + n - 1) % n
            } else {
                (open.key + 1) % n
            };
        }
        PadPress::Up | PadPress::Down => {
            let row = &rows[open.row];
            // The middle of the chosen key, in half columns.
            let middle = 2 * start(row, open.key) + u32::from(row[open.key].1);
            let n = rows.len();
            open.row = if press == PadPress::Up {
                (open.row + n - 1) % n
            } else {
                (open.row + 1) % n
            };
            let next = &rows[open.row];
            open.key = (0..next.len())
                .find(|&k| 2 * (start(next, k) + u32::from(next[k].1)) > middle)
                .unwrap_or(next.len() - 1);
        }
        _ => {}
    }
}

/// The panel's size in panel units, and its key size.
fn measures(layout: Layout) -> (egui::Vec2, egui::Vec2) {
    match layout {
        Layout::Full => (vec2(460., 290.), vec2(40., 34.)),
        Layout::Code => (vec2(420., 262.), vec2(46., 34.)),
    }
}
const PAD: f32 = 12.;
const GAP: f32 = 4.;
/// The header's height: the field's name and what's typed.
const HEADER: f32 = 58.;

/// The panel's scale: the page's times the menu text size, giving back
/// growth (never below the page's) so a panel of `size` units fits inside
/// `screen`.
fn text_scale(page: f32, size: egui::Vec2, screen: Rect) -> f32 {
    let room = screen.shrink(4. * page).size();
    (page * super::fonts::factor())
        .min(room.x / size.x)
        .min(room.y / size.y)
        .max(page)
}

/// Where the panel goes: below the field, else above it, else beside it,
/// always inside the screen and never over the field.
fn place(field: Rect, size: egui::Vec2, screen: Rect, scale: f32) -> Rect {
    let margin = 8. * scale;
    let inside = screen.shrink(4. * scale);
    let clamp_x = |x: f32| x.clamp(inside.left(), (inside.right() - size.x).max(inside.left()));
    let clamp_y = |y: f32| y.clamp(inside.top(), (inside.bottom() - size.y).max(inside.top()));
    let candidates = [
        Rect::from_min_size(pos2(clamp_x(field.left()), field.bottom() + margin), size),
        Rect::from_min_size(
            pos2(clamp_x(field.left()), field.top() - margin - size.y),
            size,
        ),
        Rect::from_min_size(
            pos2(
                clamp_x(field.right() + margin),
                clamp_y(field.center().y - size.y * 0.5),
            ),
            size,
        ),
        Rect::from_min_size(
            pos2(
                clamp_x(field.left() - margin - size.x),
                clamp_y(field.center().y - size.y * 0.5),
            ),
            size,
        ),
    ];
    candidates
        .into_iter()
        .find(|r| inside.contains_rect(*r) && !r.intersects(field))
        .unwrap_or_else(|| {
            Rect::from_min_size(pos2(clamp_x(field.left()), clamp_y(field.top())), size)
        })
}

/// Give `field_response`'s text field the pad keyboard: open it when the
/// field gets focus from the pad, or on A; type into `text`. Returns true
/// when the player pressed Done.
pub(super) fn attach(
    p: &mut Panel<'_>,
    response: &egui::Response,
    text: &mut String,
    field: Field,
) -> bool {
    let ctx = p.ui.ctx().clone();
    let id = response.id;
    let controller = ctx.data(|data| data.get_temp::<bool>(controller_id()).unwrap_or(false));
    let current = ctx.data(|data| data.get_temp::<Open>(state_id()));
    let mut open = match current {
        Some(open) if open.target == id => open,
        // Another field's keyboard: not ours to touch.
        Some(_) => return false,
        None => {
            let asked = response.has_focus()
                && controller
                && (response.gained_focus() || {
                    let presses = take_presses(&ctx);
                    let a = presses.contains(&PadPress::A);
                    if !a {
                        feed(&ctx, presses);
                    }
                    a
                });
            if !asked {
                return false;
            }
            let start = match field.layout {
                Layout::Full => (1, 0),
                Layout::Code => (0, 0),
            };
            Open {
                target: id,
                row: start.0,
                key: start.1,
                shift: field.capitals && word_start(text),
                seen: true,
                panel: Rect::NOTHING,
            }
        }
    };
    let close = |ctx: &egui::Context| ctx.data_mut(|data| data.remove::<Open>(state_id()));
    if !response.has_focus() {
        // A click or tap on the keys keeps the field's focus.
        let on_panel = ctx
            .input(|i| i.pointer.interact_pos())
            .is_some_and(|pos| open.panel.contains(pos));
        if on_panel {
            ctx.memory_mut(|memory| memory.request_focus(id));
        } else {
            close(&ctx);
            return false;
        }
    }
    open.seen = true;
    let rows = rows(field.layout);
    let mut done = false;
    let mut edited = false;
    let mut closed = false;
    let ask_paste = || {
        ctx.data_mut(|data| data.insert_temp(paste_id(), true));
    };
    for press in take_presses(&ctx) {
        let key = match press {
            PadPress::A => rows[open.row][open.key].0,
            PadPress::X => Key::Back,
            PadPress::Y => Key::Space,
            PadPress::Start => Key::Done,
            PadPress::B => {
                closed = true;
                break;
            }
            nav => {
                step(&rows, &mut open, nav);
                continue;
            }
        };
        match type_key(key, text, field, &mut open) {
            Typed::Edited => edited = true,
            Typed::Done => done = true,
            Typed::Nothing if key == Key::Paste => ask_paste(),
            Typed::Nothing => {}
        }
        if done {
            break;
        }
    }
    // The keys under a pointer or a finger, all of it at the menu text
    // size, as large as the screen leaves room for.
    let (size, key_size) = measures(field.layout);
    let screen = p.ui.clip_rect();
    let mut scale = text_scale(p.scale, size, screen);
    let mut panel = place(response.rect, size * scale, screen, scale);
    // Larger, it may only fit over the field: smaller again until it doesn't.
    while scale > p.scale && panel.intersects(response.rect) {
        scale = (scale - 0.03 * p.scale).max(p.scale);
        panel = place(response.rect, size * scale, screen, scale);
    }
    open.panel = panel;
    if !done && !closed {
        let (clicked, pointed) =
            paint_panel(&ctx, panel, scale, key_size, &rows, &open, text, field);
        if let Some((row, key)) = pointed {
            open.row = row;
            open.key = key;
        }
        if let Some((row, key)) = clicked {
            open.row = row;
            open.key = key;
            let key = rows[row][key].0;
            match type_key(key, text, field, &mut open) {
                Typed::Edited => edited = true,
                Typed::Done => done = true,
                Typed::Nothing if key == Key::Paste => ask_paste(),
                Typed::Nothing => {}
            }
            ctx.memory_mut(|memory| memory.request_focus(id));
        }
    }
    if edited {
        // The caret follows what was typed.
        if let Some(mut state) = egui::text_edit::TextEditState::load(&ctx, id) {
            let end = egui::text::CCursor::new(text.chars().count());
            state
                .cursor
                .set_char_range(Some(egui::text::CCursorRange::one(end)));
            state.store(&ctx, id);
        }
        ctx.request_repaint();
    }
    if done || closed {
        close(&ctx);
    } else {
        ctx.data_mut(|data| data.insert_temp(state_id(), open));
    }
    done
}

/// Draw the keyboard in `panel`, on top of the page. Returns a key clicked
/// with the pointer, and the key the pointer moved onto.
#[allow(clippy::too_many_arguments)]
fn paint_panel(
    ctx: &egui::Context,
    panel: Rect,
    scale: f32,
    key_size: egui::Vec2,
    rows: &[Vec<(Key, u8)>],
    open: &Open,
    text: &str,
    field: Field,
) -> (Option<(usize, usize)>, Option<(usize, usize)>) {
    let area_id = open.target.with("pad keyboard panel");
    egui::Area::new(area_id)
        .order(egui::Order::Foreground)
        .fixed_pos(panel.min)
        .fade_in(false)
        .show(ctx, |ui| {
            let (_, _) = ui.allocate_exact_size(panel.size(), egui::Sense::hover());
            let painter = ui.painter();
            painter.rect_filled(
                panel,
                3. * scale,
                Color32::from_rgba_unmultiplied(20, 30, 35, 246),
            );
            painter.rect_filled(
                Rect::from_min_size(panel.min, vec2(panel.width(), 3. * scale)),
                0.,
                ORANGE,
            );
            let at = |x: f32, y: f32| panel.min + vec2(x, y) * scale;
            let display = |size: f32| FontId::new(size * scale, FontFamily::Name("Display".into()));
            painter.text(
                at(PAD, PAD - 2.),
                Align2::LEFT_TOP,
                field.name,
                FontId::proportional(13. * scale),
                MINT,
            );
            let inner = panel.width() / scale - 2. * PAD;
            match field.layout {
                Layout::Code => {
                    // Six slots, a gap after the third, as codes are shown.
                    let letters = code_letters(text);
                    let shown: Vec<char> = letters.as_deref().unwrap_or("").chars().collect();
                    let (w, gap, mid) = (34., 6., 18.);
                    let total = 6. * w + 5. * gap + mid - gap;
                    let left = PAD + (inner - total) * 0.5;
                    for i in 0..CODE_LEN {
                        let x = left + i as f32 * (w + gap) + if i >= 3 { mid - gap } else { 0. };
                        let slot = Rect::from_min_size(at(x, PAD + 14.), vec2(w, 38.) * scale);
                        painter.rect_filled(slot, 2. * scale, widgets::SLATE);
                        let next = i == shown.len() && letters.is_some();
                        if next {
                            painter.rect_filled(
                                Rect::from_min_max(
                                    pos2(slot.left(), slot.bottom() - 3. * scale),
                                    slot.max,
                                ),
                                0.,
                                ORANGE,
                            );
                        }
                        if let Some(c) = shown.get(i) {
                            painter.text(
                                slot.center(),
                                Align2::CENTER_CENTER,
                                c,
                                display(28.),
                                PAPER,
                            );
                        }
                    }
                    if letters.is_none() && !text.is_empty() {
                        painter.text(
                            at(PAD, PAD + 56.),
                            Align2::LEFT_BOTTOM,
                            "An invite is pasted: Delete clears it.",
                            FontId::proportional(12. * scale),
                            PAPER,
                        );
                    }
                }
                Layout::Full => {
                    let bounds = Rect::from_min_size(at(PAD, PAD + 16.), vec2(inner, 32.) * scale);
                    painter.rect_filled(bounds, 2. * scale, widgets::SLATE);
                    let count = format!("{} / {}", text.chars().count(), field.limit);
                    let counter =
                        painter.layout_no_wrap(count, FontId::proportional(12. * scale), MINT);
                    let room = bounds.width() - counter.size().x - 30. * scale;
                    let font = FontId::proportional(17. * scale);
                    let shown: String = if field.secret {
                        text.chars().map(|_| '•').collect()
                    } else {
                        text.to_owned()
                    };
                    let mut galley = painter.layout_no_wrap(shown.clone(), font.clone(), PAPER);
                    // A long line shows its end, where the typing is.
                    let mut skip = 0;
                    let chars: Vec<char> = shown.chars().collect();
                    while galley.size().x > room && skip < chars.len() {
                        skip += 1;
                        let tail: String = std::iter::once('…')
                            .chain(chars[skip..].iter().copied())
                            .collect();
                        galley = painter.layout_no_wrap(tail, font.clone(), PAPER);
                    }
                    let text_at = pos2(
                        bounds.left() + 9. * scale,
                        bounds.center().y - galley.size().y * 0.5,
                    );
                    let caret_x = text_at.x + galley.size().x + 2. * scale;
                    painter.galley(text_at, galley, PAPER);
                    painter.rect_filled(
                        Rect::from_center_size(
                            pos2(caret_x, bounds.center().y),
                            vec2(2., 20.) * scale,
                        ),
                        0.,
                        ORANGE,
                    );
                    if !counter.is_empty() {
                        let counter_at = pos2(
                            bounds.right() - 8. * scale - counter.size().x,
                            bounds.center().y - counter.size().y * 0.5,
                        );
                        painter.galley(counter_at, counter, MINT);
                    }
                }
            }
            // The keys.
            let mut clicked = None;
            let top = PAD + HEADER;
            let keys: Vec<(usize, usize, Key, Rect)> = rows
                .iter()
                .enumerate()
                .flat_map(|(r, row)| {
                    let mut column = 0u8;
                    row.iter().enumerate().map(move |(k, &(key, width))| {
                        let x = PAD + f32::from(column) * (key_size.x + GAP);
                        let y = top + r as f32 * (key_size.y + GAP);
                        let w = f32::from(width) * key_size.x + f32::from(width - 1) * GAP;
                        column += width;
                        (
                            r,
                            k,
                            key,
                            Rect::from_min_size(at(x, y), vec2(w, key_size.y) * scale),
                        )
                    })
                })
                .collect();
            // The pointer moving onto a key takes the pad's cursor there, so
            // one key is lit and A types the key that shows. A pointer
            // resting still leaves the cursor to the pad.
            let pointed = ui
                .input(|i| (i.pointer.delta() != egui::Vec2::ZERO).then(|| i.pointer.hover_pos()))
                .flatten()
                .and_then(|pos| keys.iter().find(|(.., rect)| rect.contains(pos)))
                .map(|&(r, k, ..)| (r, k));
            let cursor = pointed.unwrap_or((open.row, open.key));
            {
                for &(r, k, key, rect) in &keys {
                    let response = ui.interact(rect, area_id.with((r, k)), egui::Sense::CLICK);
                    let label = key.label(open.shift);
                    let said = match key {
                        Key::Char(_) => format!("Type {label}"),
                        _ => label.clone(),
                    };
                    accessible_button(&response, &said);
                    note_hover(&response);
                    let chosen = cursor == (r, k);
                    let (bg, ink) = if chosen {
                        (MINT, INK)
                    } else if key == Key::Done {
                        (ORANGE, INK)
                    } else if key == Key::Shift && open.shift {
                        (PAPER, INK)
                    } else {
                        (widgets::SLATE, PAPER)
                    };
                    let painter = ui.painter();
                    painter.rect_filled(rect, 2. * scale, bg);
                    if chosen {
                        painter.rect_stroke(
                            rect,
                            2. * scale,
                            Stroke::new(2. * scale, PAPER),
                            egui::StrokeKind::Inside,
                        );
                    }
                    let size = if matches!(key, Key::Char(_)) {
                        22.
                    } else {
                        18.
                    };
                    painter.text(
                        rect.center(),
                        Align2::CENTER_CENTER,
                        label,
                        display(size),
                        ink,
                    );
                    if response.clicked() {
                        clicked = Some((r, k));
                    }
                }
            }
            // What each button does, with its glyph.
            let hints: &[(&str, &str)] = match field.layout {
                Layout::Full => &[
                    ("A", "Type"),
                    ("X", "Delete"),
                    ("Y", "Space"),
                    ("Start", "Done"),
                    ("B", "Close"),
                ],
                Layout::Code => &[
                    ("A", "Type"),
                    ("X", "Delete"),
                    ("Start", "Done"),
                    ("B", "Close"),
                ],
            };
            let mut x = panel.left() + PAD * scale;
            let y = panel.bottom() - (PAD + 18.) * scale;
            let painter = ui.painter();
            for (glyph, word) in hints {
                x += pad_glyph(painter, pos2(x, y), scale, glyph) + 5. * scale;
                let galley = painter.layout_no_wrap(
                    (*word).to_owned(),
                    FontId::proportional(13. * scale),
                    PAPER,
                );
                let width = galley.size().x;
                painter.galley(
                    pos2(x, y + (18. * scale - galley.size().y) * 0.5),
                    galley,
                    PAPER,
                );
                x += width + 14. * scale;
            }
            (clicked, pointed)
        })
        .inner
}

/// A pad button's glyph: its name on a paper cap, 18 high. Returns its width.
pub(super) fn pad_glyph(painter: &egui::Painter, at: Pos2, scale: f32, name: &str) -> f32 {
    let galley = painter.layout_no_wrap(
        name.to_owned(),
        FontId::new(13. * scale, FontFamily::Name("Display".into())),
        INK,
    );
    let h = 18. * scale;
    let w = (galley.size().x + 10. * scale).max(h);
    let cap = Rect::from_min_size(at, vec2(w, h));
    painter.rect_filled(cap, h * 0.5, PAPER);
    painter.galley(cap.center() - galley.size() * 0.5, galley, INK);
    w
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ui::account::tests::shot;

    #[test]
    fn the_code_alphabet_is_the_room_codes() {
        let all: String = CODE_ROWS.concat();
        assert_eq!(all, CODE_ALPHABET);
        for chunk in CODE_ALPHABET.as_bytes().chunks(6) {
            let code = std::str::from_utf8(chunk).unwrap();
            if code.len() == 6 {
                assert!(peck_session::room_code(code).is_some(), "{code}");
            }
        }
        assert_eq!(spaced("KMTRWX"), "KMT RWX");
        assert_eq!(code_letters("kmt-rwx").as_deref(), Some("KMTRWX"));
        assert_eq!(code_letters("pecking-order://keep/x"), None);
    }

    fn context() -> egui::Context {
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        let proportional = fonts.families[&FontFamily::Proportional].clone();
        fonts
            .families
            .insert(FontFamily::Name("Display".into()), proportional);
        ctx.set_fonts(fonts);
        ctx
    }

    fn tab() -> Vec<egui::Event> {
        [true, false]
            .map(|pressed| egui::Event::Key {
                key: egui::Key::Tab,
                physical_key: None,
                pressed,
                repeat: false,
                modifiers: Default::default(),
            })
            .to_vec()
    }

    /// A pad driving a page: D-pad Down until a field opens the keyboard.
    struct Couch {
        ctx: egui::Context,
        blank: egui::TextureHandle,
        screen: Rect,
    }

    impl Couch {
        fn new(w: f32, h: f32) -> Self {
            let ctx = context();
            let blank = ctx.load_texture(
                "blank",
                egui::ColorImage::new([1, 1], vec![INK]),
                Default::default(),
            );
            Self {
                ctx,
                blank,
                screen: Rect::from_min_size(Pos2::ZERO, vec2(w, h)),
            }
        }
        fn frame(&self, shot: &mut MenuCapture<'_>, events: Vec<egui::Event>) -> egui::FullOutput {
            paint_page_with(&self.ctx, self.screen, shot, &self.blank, events)
        }
        fn press(&self, shot: &mut MenuCapture<'_>, presses: &[PadPress]) {
            for &press in presses {
                feed(&self.ctx, [press]);
                self.frame(shot, Vec::new());
            }
        }
        /// D-pad Down (a Tab, as the desktop sends it) until the keyboard opens.
        fn focus_field(&self, shot: &mut MenuCapture<'_>) {
            self.frame(shot, Vec::new());
            for _ in 0..40 {
                if is_open(&self.ctx) {
                    return;
                }
                self.frame(shot, tab());
            }
            panic!("no field opened the pad keyboard");
        }
        fn open(&self) -> Open {
            self.ctx
                .data(|data| data.get_temp::<Open>(state_id()))
                .expect("keyboard open")
        }
        /// Move to the key typing `c` and press A.
        fn type_char(&self, shot: &mut MenuCapture<'_>, layout: Layout, c: char) {
            let rows = rows(layout);
            let (row, key) = rows
                .iter()
                .enumerate()
                .find_map(|(r, row)| {
                    row.iter()
                        .position(|(k, _)| *k == Key::Char(c))
                        .map(|k| (r, k))
                })
                .unwrap_or_else(|| panic!("no key for {c}"));
            while self.open().row != row {
                let press = if self.open().row < row {
                    PadPress::Down
                } else {
                    PadPress::Up
                };
                self.press(shot, &[press]);
            }
            while self.open().key != key {
                let press = if self.open().key < key {
                    PadPress::Right
                } else {
                    PadPress::Left
                };
                self.press(shot, &[press]);
            }
            self.press(shot, &[PadPress::A]);
        }
    }

    #[test]
    fn a_pad_spells_a_room_code_and_joins_with_start() {
        let couch = Couch::new(1280., 720.);
        let mut join = shot(Page::Join, AccountView::default());
        join.settings.controller_active = true;
        TEST_ADDRESS.with(|a| a.borrow_mut().clear());
        couch.focus_field(&mut join);
        for c in "KMTRWX".chars() {
            couch.type_char(&mut join, Layout::Code, c);
        }
        // A seventh letter has no slot.
        couch.type_char(&mut join, Layout::Code, 'A');
        assert_eq!(TEST_ADDRESS.with(|a| a.borrow().clone()), "KMT RWX");
        TEST_CHOICE.with(|c| c.set(None));
        couch.press(&mut join, &[PadPress::Start]);
        assert!(
            TEST_CHOICE.with(std::cell::Cell::get) == Some(Choice::Address),
            "Done joins by code"
        );
        assert!(!is_open(&couch.ctx));
        assert_eq!(
            peck_session::room_code(&TEST_ADDRESS.with(|a| a.borrow().clone())).as_deref(),
            Some("KMTRWX")
        );
        // X deletes, a letter at a time, and B closes without joining.
        let mut join = shot(Page::Join, AccountView::default());
        join.settings.controller_active = true;
        TEST_ADDRESS.with(|a| *a.borrow_mut() = "KMT R".into());
        let couch = Couch::new(660., 440.);
        couch.focus_field(&mut join);
        couch.press(&mut join, &[PadPress::X, PadPress::X]);
        assert_eq!(TEST_ADDRESS.with(|a| a.borrow().clone()), "KM");
        TEST_CHOICE.with(|c| c.set(None));
        couch.press(&mut join, &[PadPress::B]);
        assert!(!is_open(&couch.ctx));
        assert!(TEST_CHOICE.with(std::cell::Cell::get).is_none());
        // A on the still-focused field opens it again.
        couch.press(&mut join, &[PadPress::A]);
        assert!(is_open(&couch.ctx));
        TEST_ADDRESS.with(|a| a.borrow_mut().clear());
    }

    #[test]
    fn a_pad_names_the_rider_within_the_limit() {
        let couch = Couch::new(1280., 720.);
        let mut settings = shot(Page::Settings, AccountView::default());
        settings.settings.controller_active = true;
        couch.focus_field(&mut settings);
        for c in "wren".chars() {
            couch.type_char(&mut settings, Layout::Full, c);
        }
        couch.press(&mut settings, &[PadPress::Y]);
        for c in "tallowby".chars() {
            couch.type_char(&mut settings, Layout::Full, c);
        }
        couch.press(&mut settings, &[PadPress::Start]);
        assert!(!is_open(&couch.ctx));
        assert_eq!(settings.settings.rider_name, "Wren Tallowby");
        assert_eq!(
            settings.settings.local_name().as_deref(),
            Some("Wren Tallowby")
        );
        // The name stops at the field's limit.
        settings.settings.rider_name = "Abcdefghijklmnopqrstuvw".into();
        couch.press(&mut settings, &[PadPress::A]);
        assert!(is_open(&couch.ctx));
        couch.type_char(&mut settings, Layout::Full, 'x');
        couch.type_char(&mut settings, Layout::Full, 'y');
        assert_eq!(
            settings.settings.rider_name.chars().count(),
            RIDER_NAME_LIMIT
        );
        assert!(settings.settings.rider_name.ends_with('x'));
    }

    /// Round 16: the Garage's rider search and its plumage hex take the pad.
    #[test]
    fn a_pad_searches_the_council_and_mixes_a_plumage_hex() {
        let couch = Couch::new(1280., 720.);
        let mut garage = shot(Page::Garage, AccountView::default());
        garage.settings.controller_active = true;
        couch.focus_field(&mut garage);
        for c in "ki".chars() {
            couch.type_char(&mut garage, Layout::Full, c);
        }
        couch.press(&mut garage, &[PadPress::Start]);
        assert!(!is_open(&couch.ctx));
        let shelf = couch
            .ctx
            .data(|d| d.get_temp::<GarageShelf>(egui::Id::new("garage-shelf")))
            .expect("shelf");
        assert_eq!(shelf.search, "ki");
        assert_eq!(shelf.page, 0);

        // My ostrich: the first field is the plumage hex.
        let couch = Couch::new(1280., 720.);
        let mut garage = shot(Page::Garage, AccountView::default());
        garage.settings.controller_active = true;
        couch.ctx.data_mut(|d| {
            d.insert_temp(
                egui::Id::new("garage-shelf"),
                GarageShelf {
                    mount: true,
                    ..Default::default()
                },
            )
        });
        couch.focus_field(&mut garage);
        for c in "e05a2b".chars() {
            couch.type_char(&mut garage, Layout::Full, c);
        }
        couch.press(&mut garage, &[PadPress::Start]);
        let looks = peck_session::Appearance::unpack(garage.settings.livery);
        assert_eq!(looks.coat_rgb, Some([0xe0, 0x5a, 0x2b]));
    }

    #[test]
    fn a_keyboard_user_never_sees_the_pad_keyboard() {
        let couch = Couch::new(1280., 720.);
        let mut join = shot(Page::Join, AccountView::default());
        join.settings.controller_active = false;
        couch.frame(&mut join, Vec::new());
        for _ in 0..20 {
            couch.frame(&mut join, tab());
            assert!(!is_open(&couch.ctx));
        }
    }

    #[test]
    fn the_panel_stays_on_screen_and_off_its_field() {
        for (w, h) in [(1280., 720.), (1080., 648.), (660., 440.)] {
            for page in [Page::Join, Page::Settings] {
                let couch = Couch::new(w, h);
                let mut s = shot(page, AccountView::default());
                s.settings.controller_active = true;
                couch.focus_field(&mut s);
                couch.frame(&mut s, Vec::new());
                let open = couch.open();
                let field = couch
                    .ctx
                    .memory(|m| m.focused())
                    .and_then(|id| couch.ctx.read_response(id))
                    .expect("focused field")
                    .rect;
                assert!(
                    couch.screen.contains_rect(open.panel),
                    "{w}x{h} {:?}",
                    open.panel
                );
                assert!(!open.panel.intersects(field), "{w}x{h} covers its field");
            }
        }
    }

    /// The glyph height of `text` as painted in `out` (the tallest, if
    /// painted more than once).
    pub(in crate::ui) fn ink_height(out: &egui::FullOutput, text: &str) -> f32 {
        fn walk(shape: &egui::Shape, text: &str, best: &mut f32) {
            match shape {
                egui::Shape::Text(t) if t.galley.text() == text => {
                    *best = best.max(t.galley.mesh_bounds.height());
                }
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, text, best)),
                _ => {}
            }
        }
        let mut best = 0f32;
        for clipped in &out.shapes {
            walk(&clipped.shape, text, &mut best);
        }
        best
    }

    /// Round 18: the keyboard follows the menu text size: its letters stand
    /// taller by the size's factor, and it still fits the screen and leaves
    /// its field clear.
    #[test]
    fn the_pad_keyboard_grows_with_the_menu_text_size() {
        let height = |text: TextSize, w: f32, h: f32| {
            let couch = Couch::new(w, h);
            // Glyphs measured finer than whole pixels.
            couch.ctx.set_pixels_per_point(8.);
            let mut join = shot(Page::Join, AccountView::default());
            join.settings.controller_active = true;
            join.settings.accessibility.text_size = text;
            couch.focus_field(&mut join);
            let out = couch.frame(&mut join, Vec::new());
            let open = couch.open();
            let field = couch
                .ctx
                .memory(|m| m.focused())
                .and_then(|id| couch.ctx.read_response(id))
                .expect("focused field")
                .rect;
            assert!(couch.screen.contains_rect(open.panel), "{text:?} {w}x{h}");
            assert!(
                !open.panel.intersects(field),
                "{text:?} {w}x{h} covers its field"
            );
            (
                ink_height(&out, "ROOM CODE OR INVITE"),
                ink_height(&out, "Done"),
            )
        };
        let standard = height(TextSize::Standard, 1280., 720.);
        for text in [TextSize::Largest, TextSize::Huge] {
            let grown = height(text, 1280., 720.);
            for (a, b) in [(standard.0, grown.0), (standard.1, grown.1)] {
                assert!(a > 0., "{text:?}: nothing measured");
                assert!(
                    (b - a * text.factor()).abs() <= 0.5,
                    "{text:?}: {a} → {b}, want ×{}",
                    text.factor()
                );
            }
            // The smallest screen: smaller again, but on screen and clear.
            height(text, 660., 440.);
        }
    }

    /// The keyboard over Join a match and Settings, at the desktop's size
    /// and the smallest.
    /// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_pad_keyboard -- --ignored`
    #[test]
    #[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
    fn capture_pad_keyboard() -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
        std::fs::create_dir_all(&dir)?;
        let mut shots = Vec::new();
        for (w, h) in [(1280u32, 720u32), (660, 440)] {
            for (name, page) in [("code", Page::Join), ("name", Page::Settings)] {
                let mut s = shot(page, AccountView::default());
                s.settings.controller_active = true;
                if page == Page::Settings {
                    s.settings.rider_name = "Wren Tal".into();
                }
                shots.push((
                    dir.join(format!("pad-keyboard-{name}-{w}x{h}.png")),
                    w,
                    h,
                    s,
                ));
            }
        }
        TEST_PAD_KEYBOARD.with(|k| k.set(true));
        TEST_ADDRESS.with(|a| *a.borrow_mut() = "KMT R".into());
        let result = capture_menus(&mut shots);
        TEST_PAD_KEYBOARD.with(|k| k.set(false));
        TEST_ADDRESS.with(|a| a.borrow_mut().clear());
        result
    }
}
