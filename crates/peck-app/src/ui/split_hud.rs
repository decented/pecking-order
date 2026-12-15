//! Split-screen: where each local player's view goes, and the compact HUD
//! drawn over an extra player's view.

use super::play_hud::{
    CentreCue, FragStyle, after_death_card, death_cause, death_recap, death_record, frag_moment,
    frag_showing, joust_side, joust_warning, keep_death, lane_holder, recap_of, side_slot,
    speed_gauge, wall_wedge_notice,
};
use super::*;
use egui::Vec2;

/// What an extra local player's HUD shows.
/// Where the frame keeps the chosen reticle style for the guests' views.
pub(super) const RETICLE: &str = "guest reticle";

#[derive(Default)]
pub struct GuestHud {
    /// 2 to 4.
    pub number: usize,
    pub frame: Option<Snapshot>,
    pub scores: Vec<peck_session::ScoreEntry>,
    /// The kill feed as this player's game has told it.
    pub kills: Vec<KillRecord>,
    /// The guest's own shortcuts for the slot, gadget and remount hints.
    pub bindings: crate::gamepad::Bindings,
    /// How to lower the beak on the guest's controller: "Hold RB".
    pub peck_verb: String,
    /// This player's Run forward is latched (a toggle or Cruise).
    pub cruise: bool,
    /// Pinned head-on against a wall: say how to back off.
    pub wall_wedged: bool,
    /// The guest's camera: its view-projection and heading.
    pub matrix: glam::Mat4,
    pub camera_yaw: i16,
    /// Reduce combat flashes: the joust warning holds steady.
    pub calm: bool,
    /// Reduce motion: the frag word fades in place, with no pop.
    pub still: bool,
    /// Hide the ground name beside the speed (Accessibility).
    pub hide_ground: bool,
}

/// How long player 1's part says a couch rider joins the next match.
pub const COUCH_NOTE_SECONDS: f32 = 8.;
/// The couch note's text size, and the smaller chip's that follows it.
pub const COUCH_NOTE_SIZE: f32 = 15.;
pub const COUCH_CHIP_SIZE: f32 = 13.;

/// Player 1's word on the couch riders `waiting` (their numbers) for the
/// next match. ">" as on the menu buttons: the HUD font has no arrow.
pub fn couch_note_line(waiting: &[usize]) -> String {
    match waiting {
        [one] => format!("Player {one} joins next match  ·  Pause > Restart to start now"),
        _ => {
            let names: Vec<String> = waiting.iter().map(usize::to_string).collect();
            format!(
                "Players {} join next match  ·  Pause > Restart to start now",
                names.join(" and ")
            )
        }
    }
}

/// Player 1's chip on the couch riders `waiting` (their numbers), kept up
/// after the note until the next match: they have no part till then.
pub fn couch_chip_line(waiting: &[usize]) -> String {
    let names: Vec<String> = waiting.iter().map(|n| format!("P{n}")).collect();
    match waiting {
        [_] => format!("{} waiting  ·  joins next match", names[0]),
        _ => format!("{} waiting  ·  join next match", names.join(" and ")),
    }
}

/// The couch note's opacity `age` seconds after the join, or `None` once
/// it is gone: it fades over its last half second unless motion is
/// reduced.
pub fn couch_note_fade(age: f32, reduce_motion: bool) -> Option<f32> {
    if !(0. ..COUCH_NOTE_SECONDS).contains(&age) {
        return None;
    }
    Some(if reduce_motion {
        1.
    } else {
        ((COUCH_NOTE_SECONDS - age) / 0.5).clamp(0., 1.)
    })
}

/// Player 1's note, `line`, in their `part` of the window (all of it while
/// couch riders only wait), `size` points at most: top centre, stepped
/// below the HUD's panels and cards (and a notification chip).
pub fn paint_couch_note(
    ui: &mut Ui,
    part: [f32; 4],
    line: &str,
    size: f32,
    large: bool,
    fade: f32,
) {
    let rect = part_rect(ui.max_rect(), part);
    // The whole window takes the riding HUD's own scale.
    let scale = if part == FULL_PART {
        base_interface_scale(rect.size(), large)
    } else {
        split_hud_scale(rect.size(), large)
    };
    let painter = ui.painter_at(rect);
    let room = rect.width() - 40. * scale;
    let mut size = size;
    let galley = loop {
        let galley =
            painter.layout_no_wrap(line.to_owned(), FontId::proportional(size * scale), PAPER);
        if galley.size().x <= room || size <= 9. {
            break galley;
        }
        size -= 0.5;
    };
    let plate = Rect::from_center_size(
        pos2(
            rect.center().x,
            rect.top() + 12. * scale + galley.size().y * 0.5 + 5. * scale,
        ),
        galley.size() + vec2(24., 10.) * scale,
    );
    let ctx = ui.ctx();
    let mut avoid = ctx
        .data(|d| d.get_temp::<HudPlates>(HudLoad::plates()))
        .map(|plates| plates.panels)
        .unwrap_or_default();
    // An invite chip drawn this frame (notify's "notify chip"), and every
    // text already painted in the part: a challenge chip, the top notice.
    avoid.extend(ctx.data(|d| {
        d.get_temp::<Option<Rect>>(egui::Id::new("notify chip"))
            .flatten()
    }));
    fn texts(shape: &egui::Shape, part: Rect, out: &mut Vec<Rect>) {
        match shape {
            egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => {
                let ink = t.visual_bounding_rect();
                if ink.intersects(part) {
                    out.push(ink);
                }
            }
            egui::Shape::Vec(v) => v.iter().for_each(|s| texts(s, part, out)),
            _ => {}
        }
    }
    ctx.graphics(|g| {
        if let Some(list) = g.get(ui.layer_id()) {
            for clipped in list.all_entries() {
                texts(&clipped.shape, rect, &mut avoid);
            }
        }
    });
    let mut plate = plate;
    for _ in 0..8 {
        let margin = plate.expand(6. * scale);
        let Some(below) = avoid
            .iter()
            .filter(|r| r.intersects(margin))
            .map(|r| r.bottom())
            .reduce(f32::max)
        else {
            break;
        };
        plate = plate.translate(vec2(0., below + 8. * scale - plate.top()));
    }
    painter.rect_filled(
        plate,
        3. * scale,
        Color32::from_rgba_unmultiplied(20, 30, 35, 224).gamma_multiply(fade),
    );
    painter.rect_filled(
        Rect::from_min_size(plate.min, vec2(5. * scale, plate.height())),
        2. * scale,
        MINT.gamma_multiply(fade),
    );
    let at = plate.center() - galley.size() * 0.5 + vec2(2.5 * scale, 0.);
    painter.galley(at, galley, PAPER.gamma_multiply(fade));
    #[cfg(test)]
    ctx.data_mut(|d| d.insert_temp(egui::Id::new("couch note"), plate));
}

/// The whole window as a part.
pub const FULL_PART: [f32; 4] = [0., 0., 1., 1.];

/// Where each couch guest's controls sheet draws, by slot (index 0 is
/// player 1's part, unused): a riding guest's over their own part; a
/// guest `waiting` for the next match (their numbers), who has no part
/// while player 1 rides full screen, over the part they take next match.
/// Not centred: there it would cover player 1's reticle, and the parts
/// next match never overlap each other.
pub fn sheet_parts(guests: usize, waiting: &[usize]) -> Vec<[f32; 4]> {
    let riding = (2..2 + guests).filter(|n| !waiting.contains(n)).count();
    let now = split_parts(1 + riding);
    let next = split_parts(1 + guests);
    let mut out = vec![now[0]];
    let mut seat = 0;
    for n in 2..2 + guests {
        if waiting.contains(&n) {
            out.push(next[n - 1]);
        } else {
            seat += 1;
            out.push(now[seat]);
        }
    }
    out
}

/// The parts of the window for `players` local players, as x, y, width and
/// height fractions. Two stack, so both keep the full width; three and four
/// take quarters.
pub fn split_parts(players: usize) -> Vec<[f32; 4]> {
    match players {
        0 | 1 => vec![[0., 0., 1., 1.]],
        2 => vec![[0., 0., 1., 0.5], [0., 0.5, 1., 0.5]],
        n => [
            [0., 0., 0.5, 0.5],
            [0.5, 0., 0.5, 0.5],
            [0., 0.5, 0.5, 0.5],
            [0.5, 0.5, 0.5, 0.5],
        ]
        .into_iter()
        .take(n.min(4))
        .collect(),
    }
}

fn part_rect(full: Rect, [x, y, w, h]: [f32; 4]) -> Rect {
    Rect::from_min_size(
        full.min + vec2(x * full.width(), y * full.height()),
        vec2(w * full.width(), h * full.height()),
    )
}

thread_local! {
    /// The scale `interface_scale` gives while a split part is drawing.
    static SCALE: std::cell::Cell<Option<f32>> = const { std::cell::Cell::new(None) };
}

/// The scale fixed for the part being drawn, if any.
pub(super) fn scale_override() -> Option<f32> {
    SCALE.with(std::cell::Cell::get)
}

/// Draw `paint` with `interface_scale` fixed at `scale`.
pub(super) fn with_scale<T>(scale: f32, paint: impl FnOnce() -> T) -> T {
    let before = SCALE.with(|s| s.replace(Some(scale)));
    let out = paint();
    SCALE.with(|s| s.set(before));
    out
}

/// The riding HUD's scale in a split part of `part` points: the same for
/// player 1 and for every guest, a size up from the menus' because each
/// view is small.
pub fn split_hud_scale(part: Vec2, large: bool) -> f32 {
    base_interface_scale(part, large) * 1.4
}

/// The menus' design canvas: the narrowest the pages are laid out for, and
/// the height they need.
const MENU_CANVAS: Vec2 = vec2(1020., 680.);

/// A menu page in a split part of `part` points, in a window of `window`:
/// its scale and the canvas it lays out on. The scale is never under three
/// quarters of the whole window's (nor the smallest scale), unless the
/// part is too narrow for the menus' canvas at it. The canvas is the
/// part, grown to the menus' canvas at that scale: where it is larger than
/// the part, the page scrolls inside it.
pub fn split_menu_canvas(part: Vec2, window: Vec2) -> (f32, Vec2) {
    let floor = base_interface_scale(part, false).max(base_interface_scale(window, false) * 0.75);
    let scale = floor.min((part.x / MENU_CANVAS.x).max(MIN_INTERFACE_SCALE));
    (scale, part.max(MENU_CANVAS * scale))
}

/// Keep each Pause column intact at the minimum menu scale. On a small
/// quarter screen the right edge of the left column is visible, but only
/// a sliver of the second column fits. Centre the cards below the actions.
pub(super) fn pause_cards_offset(canvas: Vec2, part: Vec2, scale: f32) -> Vec2 {
    if canvas.x > part.x + 0.5 && part.x >= 460. * scale {
        // The widest card is 424 units, with a 20-unit right margin.
        vec2(part.x * 0.5 + (212. + 20.) * scale - canvas.x, canvas.y)
    } else {
        Vec2::ZERO
    }
}

fn menu_room(page: Page, canvas: Vec2, part: Vec2, scale: f32) -> Vec2 {
    let content = if page == Page::Pause && pause_cards_offset(canvas, part, scale).y > 0. {
        vec2(part.x, canvas.y * 2.)
    } else {
        canvas
    };
    (content - part).max(Vec2::ZERO)
}

/// A split part's menu scroll: the page it is for, how far it has
/// scrolled, the control the pad or keys last focused, and, when the last
/// frame's input moved focus down (Tab, the pad's Down, or Down arrow),
/// the control it moved from.
#[derive(Clone, Copy, Default)]
struct Scroll {
    page: Option<Page>,
    offset: Vec2,
    focus: Option<egui::Id>,
    down_from: Option<Option<egui::Id>>,
}

/// The menu column's right edge on the menus' canvas: the buttons run
/// from 40 and are 297 wide. The part's up and down arrows sit beside it.
const COLUMN_RIGHT: f32 = 40. + 297.;

fn scroll_id() -> egui::Id {
    egui::Id::new("split menu scroll")
}

/// Paint the menus and the main player's HUD, inside `part` of the window
/// when split-screen is on. The riding HUD takes the split HUD scale; a
/// menu page lays out on its canvas, scrolled inside the part.
pub fn paint_in(ui: &mut Ui, part: Option<[f32; 4]>, m: Menu<'_>) -> Option<Choice> {
    let Some(part) = part else {
        return paint(ui, m);
    };
    let full = ui.max_rect();
    let rect = part_rect(full, part);
    if m.page == Page::Play {
        let scale = split_hud_scale(rect.size(), m.settings.accessibility.large_hud);
        return with_scale(scale, || paint_child(ui, rect, rect, m));
    }
    let page = m.page;
    let (scale, canvas) = split_menu_canvas(rect.size(), full.size());
    let ctx = ui.ctx().clone();
    let mut scroll = ctx
        .data(|d| d.get_temp::<Scroll>(scroll_id()))
        .filter(|s| s.page == Some(page))
        .unwrap_or(Scroll {
            page: Some(page),
            ..Default::default()
        });
    let room = menu_room(page, canvas, rect.size(), scale);
    // The wheel over the part scrolls it (sideways when only that is left).
    if ctx.pointer_hover_pos().is_some_and(|p| rect.contains(p)) {
        let wheel = ctx.input(|i| i.smooth_scroll_delta);
        let wheel = if room.y > 0. || wheel.x != 0. {
            wheel
        } else {
            vec2(wheel.y, 0.)
        };
        scroll.offset -= wheel;
    }
    scroll.offset = scroll.offset.clamp(Vec2::ZERO, room);
    let at = Rect::from_min_size(rect.min - scroll.offset, canvas);
    let choice = with_scale(scale, || paint_child(ui, at, rect, m));
    // A newly focused control (the pad's D-pad, or Tab) scrolls into view.
    let focus = ctx.memory(|mem| mem.focused());
    let down = ctx.input(|i| {
        i.events.iter().any(|e| match e {
            egui::Event::Key {
                key: egui::Key::Tab,
                pressed: true,
                modifiers,
                ..
            } => !modifiers.shift,
            egui::Event::Key {
                key: egui::Key::ArrowDown,
                pressed: true,
                modifiers,
                ..
            } => !modifiers.any(),
            _ => false,
        })
    });
    let down_from = down.then_some(scroll.focus);
    // A column of non-interactive cards can be taller than one view.
    // Page through it with some overlap so Down cannot skip a whole card.
    let next_page = (scroll.offset.y + rect.height() * 0.8).min(room.y);
    if scroll
        .down_from
        .is_some_and(|from| from.is_some() && from == focus)
        && scroll.offset.y < room.y - 0.5
    {
        // Down on the last control went nowhere. Show the next part.
        scroll.offset.y = next_page;
        ctx.request_repaint();
    } else if focus != scroll.focus {
        // Tab clears focus for one frame between the last and first
        // buttons. Remember the departing control through that gap.
        let prior = scroll.focus.or(scroll.down_from.flatten());
        let was = prior.and_then(|id| ctx.read_response(id));
        let seen = focus.and_then(|id| ctx.read_response(id));
        if let (Some(was), Some(seen)) = (&was, &seen)
            && wraps_early(
                scroll.down_from.is_some() || down,
                was.rect,
                seen.rect,
                scroll.offset,
                room,
            )
        {
            // Down from the last control: show the rest of the page (Rider
            // controls, the cards beside it) before focus wraps to the top.
            scroll.offset.y = next_page;
            scroll.focus = Some(was.id);
            ctx.memory_mut(|mem| mem.request_focus(was.id));
            ctx.request_repaint();
        } else {
            scroll.focus = focus;
            if let Some(seen) = seen {
                scroll.offset = (scroll.offset + into_view(seen.rect, rect, 24. * scale))
                    .clamp(Vec2::ZERO, room);
                ctx.request_repaint();
            }
        }
    }
    scroll.down_from = down_from;
    let column = rect.left() - scroll.offset.x + COLUMN_RIGHT * scale;
    more_cues(ui, rect, column, scroll.offset, room, scale);
    ctx.data_mut(|d| d.insert_temp(scroll_id(), scroll));
    choice
}

/// Paint `m` laid out in `canvas`, clipped to `clip`, in a child that
/// leaves the window's own rect as it was (a scope would grow it to hold a
/// canvas scrolled past the part, and move the guests' views).
fn paint_child(ui: &mut Ui, canvas: Rect, clip: Rect, m: Menu<'_>) -> Option<Choice> {
    let mut child = ui.new_child(egui::UiBuilder::new().max_rect(canvas));
    child.set_clip_rect(clip);
    paint(&mut child, m)
}

/// How far to scroll so `seen` lies inside `view`, `margin` in from its
/// edges where there is room.
fn into_view(seen: Rect, view: Rect, margin: f32) -> Vec2 {
    let want = view.shrink2((Vec2::splat(margin)).min(view.size() * 0.25));
    let mut shift = Vec2::ZERO;
    for axis in 0..2 {
        let (lo, hi) = (seen.min[axis], seen.max[axis]);
        if hi > want.max[axis] {
            // Its far edge in, but never its near edge out.
            shift[axis] = (hi - want.max[axis]).min(lo - want.min[axis]);
        } else if lo < want.min[axis] {
            shift[axis] = lo - want.min[axis];
        }
    }
    shift
}

/// Whether focus moving forward from `was` to `seen`, a control above it,
/// is the wrap from the page's last control to its first while the foot of
/// the page is still out of view below.
fn wraps_early(forward: bool, was: Rect, seen: Rect, offset: Vec2, room: Vec2) -> bool {
    forward && seen.top() < was.top() - 1. && offset.y < room.y - 0.5
}

/// Arrows at the edges of a part with more of its page out of view: up and
/// down beside the menu column, whose right edge is at `column`, left and
/// right at the part's sides.
fn more_cues(ui: &Ui, rect: Rect, column: f32, offset: Vec2, room: Vec2, scale: f32) {
    let painter = ui.painter_at(rect);
    let size = 9. * scale.max(0.75);
    if rect.width() < 4. * size || rect.height() < 4. * size {
        return;
    }
    let arrow = |tip: Pos2, back: Vec2| {
        let side = vec2(back.y, -back.x) * 0.8;
        painter.add(egui::Shape::convex_polygon(
            vec![tip, tip + back + side, tip + back - side],
            MINT,
            egui::Stroke::new(1.5_f32, INK),
        ));
    };
    let pad = size * 0.6;
    let x = (column + 2. * size).clamp(rect.left() + 2. * size, rect.right() - 2. * size);
    if offset.y > 0.5 {
        arrow(pos2(x, rect.top() + pad), vec2(0., size));
    }
    if offset.y < room.y - 0.5 {
        arrow(pos2(x, rect.bottom() - pad), vec2(0., -size));
    }
    if offset.x > 0.5 {
        arrow(pos2(rect.left() + pad, rect.center().y), vec2(size, 0.));
    }
    if offset.x < room.x - 0.5 {
        arrow(pos2(rect.right() - pad, rect.center().y), vec2(-size, 0.));
    }
}

/// The extra players' HUDs and the lines between the views.
pub fn paint_guests(ui: &mut Ui, parts: &[[f32; 4]], guests: &[GuestHud], large: bool) {
    let full = ui.max_rect();
    for (part, hud) in parts.iter().skip(1).zip(guests) {
        let rect = part_rect(full, *part);
        // Each view is small, so its HUD reads a size up from the menus'.
        guest_hud(ui, rect, hud, split_hud_scale(rect.size(), large));
    }
    let painter = ui.painter();
    for part in parts.iter().skip(1) {
        let rect = part_rect(full, *part);
        let stroke = egui::Stroke::new(3_f32, INK);
        if part[1] > 0. {
            painter.hline(rect.x_range(), rect.top(), stroke);
        }
        if part[0] > 0. {
            painter.vline(rect.left(), rect.y_range(), stroke);
        }
    }
}

/// The LAN lobby's note on adding players to this screen.
pub fn paint_split_hint(ui: &mut Ui, players: usize) {
    let full = ui.max_rect();
    let scale = interface_scale(full.size(), false);
    let line = if players > 1 {
        format!(
            "{players} players on this screen  ·  Y on another controller adds one  ·  B on a guest's controller leaves"
        )
    } else {
        "Split-screen: press Y on a controller to add a player on this screen".to_owned()
    };
    let pos = pos2(full.center().x, full.bottom() - 18. * scale);
    let galley = ui
        .painter()
        .layout_no_wrap(line, FontId::proportional(16. * scale), PAPER);
    let back = Rect::from_center_size(pos - vec2(0., galley.size().y * 0.5), galley.size())
        .expand(8. * scale);
    ui.painter()
        .rect_filled(back, 3., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
    ui.painter()
        .galley(back.min + vec2(8. * scale, 8. * scale), galley, PAPER);
}

/// A couch guest's HUD over their part `rect` of the window, drawn with the
/// main HUD's own pieces at `scale`: the speed gauge, the joust warning and
/// BEAK DOWN, the wall-wedge cue, a two-line kill feed and the death recap.
/// Corners only: the tag top left, the feed top right, the gauge and health
/// bottom left, the weapon and score bottom right.
pub(super) fn guest_hud(ui: &mut Ui, rect: Rect, hud: &GuestHud, scale: f32) {
    let ctx = ui.ctx().clone();
    HudLoad::aside(&ctx, || {
        ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |u| {
            u.set_clip_rect(rect);
            let p = Panel {
                ui: u,
                origin: rect.min,
                scale,
            };
            guest_panels(&p, rect, hud);
        });
    });
}

fn guest_panels(p: &Panel<'_>, rect: Rect, hud: &GuestHud) {
    let scale = p.scale;
    let painter = p.ui.painter().clone();
    let font = |size: f32| FontId::proportional(size * scale);
    let display = |size: f32| FontId::new(size * scale, FontFamily::Name("Display".into()));
    let (w, h) = (rect.width() / scale, rect.height() / scale);
    let pad = 14.;
    let player = hud.number.saturating_sub(1);
    let Some(s) = &hud.frame else {
        waiting_plate(&painter, rect, hud, scale);
        return;
    };
    p.text(pad, pad, 22., &format!("P{}", hud.number), MINT, true);
    // Kept every frame, alive or not, so the recap has the life's last 3 s.
    let tally = hurt::tally(p.ui.ctx(), s, player);
    let centre = rect.center();
    let thrown = s.own.kit.foot_ticks > 0;
    let feed = || {
        if s.gallery.is_some() || s.practice {
            return;
        }
        let awards = peck_session::medals(&hud.kills, s.id);
        feed_panel(
            p,
            (w - pad, pad),
            (s.tick, s.id),
            (&hud.kills, &hud.scores, &awards),
            2,
            egui::Id::new(("kill feed", player)),
        );
    };
    if let Some(g) = &s.gallery {
        course_hud(&painter, rect, g, s, scale);
    }
    if s.own.dead > 0 {
        painter.rect_filled(rect, 0., Color32::from_rgba_unmultiplied(20, 30, 35, 140));
        // Who got you and when you're back, then how you went down.
        let card = 300_f32.min(w - 2. * pad);
        let x = (w - card) * 0.5;
        let y = pad + 30.;
        let back = p.rect(x, y, card, 64.);
        painter.rect_filled(back, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
        let record = death_record(&hud.kills, s, &tally);
        let cause = death_cause(s, record, &hud.scores);
        p.fit_text(
            x + 12.,
            y + 6.,
            15.,
            (&cause, ""),
            ORANGE,
            false,
            card - 24.,
        );
        let finished = s.outcome.is_some();
        let headline = if finished {
            "Match complete".to_owned()
        } else {
            format!("Back on the grid in {:.1} s", countdown_seconds(s.own.dead))
        };
        p.fit_text(
            x + 12.,
            y + 28.,
            24.,
            (&headline, ""),
            PAPER,
            true,
            card - 24.,
        );
        if !finished && !s.practice && s.gallery.is_none() {
            let recap = recap_of(s, record, &hud.scores, &tally);
            keep_death(p.ui.ctx(), player, s, record, &cause, recap.clone(), &tally);
            death_recap(
                p,
                (x, y + 70.),
                &recap,
                player,
                // A guest's part is already scaled to its screen share.
                1.,
            );
        }
        feed();
        return;
    }
    // Back on the grid: how you went down, under the tag and left of the
    // feed, for 6 s or until you fire.
    let recap = if let Some(last) = hurt::last_death(p.ui.ctx(), s, player)
        && let Some(opacity) = last.card_opacity(s.tick).filter(|_| !s.practice)
    {
        let width = 300_f32.min(w * 0.5 + 140. - pad).min(w - 2. * pad);
        // A guest's part is already scaled to its screen share.
        after_death_card(p, (pad, pad + 32., width), &last, opacity, player, 1.)
    } else {
        Rect::NOTHING
    };
    // Hits taken: an arc round the sight towards each shooter.
    let hits = hurt::ledger(p.ui.ctx(), &s.own, s.tick, player);
    hurt::draw(
        &painter,
        &hits,
        s.tick,
        hud.camera_yaw,
        rect,
        centre,
        scale,
        hud.calm,
    );
    let style: ReticleStyle =
        p.ui.ctx()
            .data(|d| d.get_temp(egui::Id::new(RETICLE)))
            .unwrap_or_default();
    match style {
        ReticleStyle::Dot => {
            painter.circle_filled(centre, (3.5 * scale).max(2.5), INK);
            painter.circle_filled(centre, (1.9 * scale).max(1.2), Color32::WHITE);
        }
        ReticleStyle::Bold => {
            painter.circle_stroke(centre, 11. * scale, egui::Stroke::new(5.5 * scale, INK));
            painter.circle_stroke(centre, 11. * scale, egui::Stroke::new(3. * scale, PAPER));
            painter.circle_filled(centre, 3.8 * scale, INK);
            painter.circle_filled(centre, 2.6 * scale, PAPER);
        }
        ReticleStyle::Standard => {
            let ring = egui::Stroke::new(2. * scale, PAPER);
            painter.circle_stroke(centre, 9. * scale, ring);
            painter.circle_filled(centre, 1.8 * scale, PAPER);
        }
    }
    let aim = peck_session::Input {
        yaw: s.own.yaw,
        pitch: s.own.pitch,
        ..Default::default()
    }
    .direction();
    let use_key = hud.bindings.label(crate::controls::USE_ACTION);
    let hint = super::breakaway_hud::GadgetHint::for_rider(
        p.ui.ctx(),
        s,
        aim,
        use_key.unwrap_or("Use"),
        hud.still || hud.calm,
        false,
    );
    let frag = s.gallery.is_none() && frag_showing(s, false);
    let beak = !thrown && hint.show_beak(s, !frag);
    let lane = lane_holder([
        frag.then_some(CentreCue::Frag),
        beak.then_some(CentreCue::Joust),
        Some(CentreCue::Pickup),
    ]);
    // Under a frag the joust's plate moves beside the sight.
    let beside = (lane == Some(CentreCue::Frag)).then(|| joust_side(s, hud.camera_yaw));
    let show_slots = s.version >= LOADOUT_VERSION && !s.practice && s.own.hp > 0;
    let compact = show_slots && w < 750.;
    // The compact score and health sit above the two-row inventory.
    // If a reminder would land on either, put it above the sight.
    let hud_top = rect.bottom() - (pad + if compact { 100. } else { 102. }) * scale;
    let plate = |offset: f32,
                 side: Option<f32>,
                 line: String,
                 (fill, ink): (Color32, Color32),
                 face: FontId| {
        let text = painter.layout_no_wrap(line, face, ink);
        let size = text.size() + vec2(14., 5.) * scale;
        let back = match side {
            Some(side) => side_slot(rect, centre, size, side, scale),
            None => {
                let below = centre.y + offset * scale;
                let y = if below + size.y * 0.5 > hud_top {
                    centre.y - offset * scale
                } else {
                    below
                };
                Rect::from_center_size(pos2(centre.x, y), size)
            }
        };
        let back = back.translate(rect.shrink(4. * scale).clamp(back.center()) - back.center());
        painter.rect_filled(back, 3., fill);
        painter.galley(back.center() - text.size() * 0.5, text, ink);
    };
    if thrown {
        let line = if s.version >= CRATE_WEAPONS_VERSION
            && let Some(key) = use_key
        {
            format!("THROWN · Run back and jump on or press {key}")
        } else {
            "THROWN · run back and jump into the saddle".to_owned()
        };
        plate(
            60.,
            None,
            line,
            (INK.gamma_multiply(0.7), ORANGE),
            font(18.),
        );
    } else if s.couched {
        plate(
            44.,
            beside,
            if s.charging() && super::play_hud::charge_full(p.ui.ctx(), s) {
                "FULL POWER"
            } else {
                "BEAK DOWN"
            }
            .to_owned(),
            (run_hud::CROWN_GOLD, INK),
            display(15.),
        );
    } else if beak {
        plate(
            44.,
            beside,
            match use_key {
                Some(key) if s.version >= peck_session::WEAPONS_VERSION => {
                    format!("Hold {key}  ·  Charge the joust")
                }
                _ => format!("{}  ·  Lower the beak", hud.peck_verb),
            },
            (INK.gamma_multiply(0.7), PAPER),
            font(13.),
        );
    }
    if let Some(cue) = wall_wedge_notice(hud.wall_wedged, "Stick back") {
        plate(96., None, cue, (INK.gamma_multiply(0.7), ORANGE), font(15.));
    }
    let project = |world| {
        let clip = hud.matrix * crate::scene::graphics(world).extend(1.);
        (clip.w > 0.001).then(|| {
            rect.center() + vec2(clip.x * rect.width(), -clip.y * rect.height()) / (2. * clip.w)
        })
    };
    // Breakaway: the laser's level, the gadget, the EMP and the crates.
    super::breakaway_hud::overlay(
        &painter,
        rect,
        scale / 1.4,
        centre,
        Some(&project),
        s,
        aim,
        hint,
        lane == Some(CentreCue::Pickup),
        super::breakaway_hud::crate_labels(s, false),
        hud.still || hud.calm,
        recap,
    );
    // The joust: a gold arc on the side a lowered beak comes from.
    for threat in crate::rider_cues::joust_threats(s).iter().take(2) {
        joust_warning(
            &painter,
            rect,
            scale,
            threat,
            hud.camera_yaw,
            &project,
            s.tick,
            hud.calm,
        );
    }
    let dealt = super::hit_marks::tally(p.ui.ctx(), s, player);
    super::hit_marks::draw(
        &painter,
        &dealt,
        s.tick,
        &project,
        rect,
        scale,
        hud.calm || hud.still,
    );
    // A hit lands: the main HUD's X, at the part's scale.
    if s.own.confirmed_hit > 0 && s.tick.saturating_sub(s.own.confirmed_hit) < 13 {
        let t = s.tick.saturating_sub(s.own.confirmed_hit) as f32 / 13.;
        let weight = super::hit_marks::marker_weight(dealt.landed(s.own.confirmed_hit));
        for d in [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)] {
            let line = [
                centre + d * (5. + 2. * t) * scale,
                centre + d * (5. + 4. * weight + 2. * t) * scale,
            ];
            painter.line_segment(
                line,
                Stroke::new(3. * weight * scale, INK.gamma_multiply(1. - t)),
            );
            painter.line_segment(
                line,
                Stroke::new(1.6 * weight * scale, PAPER.gamma_multiply(1. - t)),
            );
        }
    }
    // A frag: the word, the X and the victim; an unseat: UNSEATED.
    if s.gallery.is_none() {
        frag_moment(
            p,
            rect,
            s,
            (&hud.kills, &hud.scores),
            (centre, centre),
            FragStyle {
                target_practice: false,
                calm: hud.calm || hud.still,
                guest: true,
            },
        );
    }
    // Bottom left: the speed gauge, with health beside it.
    let primary = s.primary_sight(aim).weapon;
    speed_gauge(p, h - pad + 20., s, primary, hud.cruise, !hud.hide_ground);
    let hp = s.own.hp.max(0);
    let danger = hp <= 25;
    let label = if thrown {
        "THROWN".to_owned()
    } else if wording::knock_offs() {
        format!("{hp} GRIP")
    } else {
        format!("{hp} HP")
    };
    let left = if compact { 20. } else { 204. };
    // In a small part the slipstream chip sits where the number was.
    let lifted = compact && crate::rider_cues::drafting(s);
    p.text(
        left,
        h - pad
            - match (compact, lifted) {
                (_, true) => 115.,
                (true, _) => 98.,
                _ => 46.,
            },
        if compact { 16. } else { 22. },
        &label,
        if danger { ORANGE } else { PAPER },
        true,
    );
    let bar = if compact {
        p.rect(left, h - pad - 76., 176., 5.)
    } else {
        p.rect(left, h - pad - 14., 96., 7.)
    };
    painter.rect_filled(bar, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 200));
    let mut fill = bar;
    fill.set_width(bar.width() * (f32::from(hp) / 100.).clamp(0., 1.));
    painter.rect_filled(fill, 2., if danger { ORANGE } else { MINT });
    // Bottom right: weapon, score and place.
    let right = rect.right() - pad * scale;
    let bottom = rect.bottom() - pad * scale;
    let kit = &s.own.kit;
    // In the compact grid the active cell already names the weapon and ammo.
    if !compact {
        let weapon = match kit.selected {
            _ if s.in_hand() == Weapon::Sling => "Slingshot".to_owned(),
            0 => "Laser eyes".to_owned(),
            n => kit
                .slots
                .get(usize::from(n) - 1)
                .filter(|slot| slot.ammo > 0)
                .map_or("Laser eyes".to_owned(), |slot| {
                    if slot.weapon == Weapon::Zap && s.version >= peck_session::WEAPONS_VERSION {
                        return format!(
                            "{} · {:.1} s",
                            slot.weapon.name(),
                            f32::from(slot.ammo) / 10.
                        );
                    }
                    format!("{} · {}", slot.weapon.name(), slot.ammo)
                }),
        };
        painter.text(
            pos2(right, bottom),
            Align2::RIGHT_BOTTOM,
            weapon,
            font(15.),
            PAPER,
        );
    }
    let slots = if show_slots {
        let y = h - pad - if compact { 57. } else { 73. };
        let hints = SlotHints::new(s.version, |action| hud.bindings.label(action));
        let slots = loadout_strip(p, w - pad, y, *kit, primary, hints, compact);
        super::breakaway_hud::held_gadget_row(p, s, slots, hint)
    } else {
        Rect::NOTHING
    };
    // In the grid layout the rank and health share the inventory's left edge.
    // Clear them as well when the player looks away from the line of travel.
    let lower = if compact {
        slots.union(Rect::from_min_max(pos2(rect.left(), hud_top), rect.max))
    } else {
        slots
    };
    super::breakaway_hud::heading_strip(&painter, rect, scale / 1.4, s, aim, lower);
    feed();
    if s.gallery.is_some() {
        return;
    }
    let mut ranked = hud.scores.clone();
    ranked.sort_by_key(|e| std::cmp::Reverse(e.frags));
    if let Some(i) = ranked.iter().position(|e| e.id == s.id) {
        let line = format!(
            "{}  ·  {} of {}",
            ranked[i].frags,
            place_ordinal((i + 1).min(255) as u8),
            ranked.len()
        );
        painter.text(
            if compact {
                p.xy(196., h - pad - 79.)
            } else {
                pos2(right, bottom - 22. * scale)
            },
            Align2::RIGHT_BOTTOM,
            line,
            display(if compact { 15. } else { 20. }),
            PAPER,
        );
    }
}

#[cfg(test)]
thread_local! {
    /// Player 1's couch note for a test page drawn in a split part.
    /// Its line and size; over the whole window with no split part.
    pub(super) static TEST_COUCH_NOTE: std::cell::RefCell<Option<(String, f32)>> =
        const { std::cell::RefCell::new(None) };
}

/// The test pages' hook: player 1's couch note over their part, as the
/// desktop draws it after the page.
#[cfg(test)]
pub(super) fn test_couch_note(ui: &mut Ui, large: bool) {
    if let Some((line, size)) = TEST_COUCH_NOTE.with(|n| n.borrow().clone()) {
        let part = TEST_SPLIT_PART
            .with(std::cell::Cell::get)
            .unwrap_or(FULL_PART);
        paint_couch_note(ui, part, &line, size, large, 1.);
    }
}

/// A guest's part before their rider is in the game, joining a room.
/// Start opens their controls sheet. (A couch rider who joined an arena
/// match under way has no part till the next: player 1's chip says so.)
fn waiting_plate(painter: &egui::Painter, rect: Rect, hud: &GuestHud, scale: f32) {
    painter.rect_filled(rect, 0., INK);
    let room = rect.width() - 32. * scale;
    // The headline gives back size to fit the part.
    let fit = |text: String, mut size: f32, color: Color32| loop {
        let galley =
            painter.layout_no_wrap(text.clone(), FontId::proportional(size * scale), color);
        if galley.size().x <= room || size <= 10. {
            break galley;
        }
        size -= 1.;
    };
    let headline = format!("Player {} joining…", hud.number);
    let top = fit(headline, 26., PAPER);
    let hint = fit("Start: your controls".to_owned(), 16., MINT);
    let gap = 10. * scale;
    let height = top.size().y + gap + hint.size().y;
    let y = rect.center().y - height * 0.5;
    let x = |g: &std::sync::Arc<egui::Galley>| rect.center().x - g.size().x * 0.5;
    let at = pos2(x(&hint), y + top.size().y + gap);
    painter.galley(pos2(x(&top), y), top, PAPER);
    painter.galley(at, hint, MINT);
}

/// A couch rider's course: where they are, the score, whose targets are
/// theirs, and the one thing to act on now.
fn course_hud(
    p: &egui::Painter,
    rect: Rect,
    g: &peck_session::GalleryView,
    s: &Snapshot,
    scale: f32,
) {
    use peck_session::gallery::{BoulderState, Pair};
    let font = |size: f32| FontId::proportional(size * scale);
    let text = |pos: Pos2, align: Align2, size: f32, text: &str, color: Color32| {
        p.text(pos, align, text, font(size), color);
    };
    let pad = 14. * scale;
    let l = g.layout();
    let left = rect.left() + pad + 44. * scale;
    let top = rect.top() + pad;
    let mine = ["ORANGE", "TEAL", "PURPLE", "YELLOW"][usize::from(g.you) % 4];
    let headline = match g.finished {
        Some(_) if g.blocked_by.is_some() => "BLOCKED".to_owned(),
        Some(_) if g.caught => "CAUGHT BY THE STORM".to_owned(),
        Some(_) if g.shattered => "SHATTERED".to_owned(),
        Some(_) => format!("CLEARED  {:.1} s", g.elapsed()),
        None if g.started.is_none() => "DROP IN".to_owned(),
        None => {
            let section = g.section();
            l.sections
                .get(usize::from(section.max(1) - 1))
                .copied()
                .unwrap_or("")
                .to_uppercase()
        }
    };
    text(pos2(left, top), Align2::LEFT_TOP, 20., &headline, PAPER);
    let score = match g.setup.pair {
        Pair::Coop if g.shared() => format!("Team {}  ·  yours fly {mine}", g.score()),
        _ => format!("{} points  ·  yours fly {mine}", g.own_score()),
    };
    text(
        pos2(left, top + 26. * scale),
        Align2::LEFT_TOP,
        14.,
        &score,
        PAPER,
    );
    // Progress down the course.
    let bar = Rect::from_min_size(
        pos2(left, top + 48. * scale),
        vec2(180. * scale, 6. * scale),
    );
    p.rect_filled(bar, 2., Color32::from_gray(60));
    let mut done = bar;
    done.set_width(bar.width() * (g.best / g.length()).clamp(0., 1.));
    p.rect_filled(done, 2., MINT);
    // The one thing to act on.
    let warning = if g.finished.is_some() {
        Some(("Retry rides again for everyone".to_owned(), PAPER))
    } else if g.stung_at.is_some_and(|at| g.tick.saturating_sub(at) < 90) {
        Some(("HIT  -75".to_owned(), ORANGE))
    } else if !g.shots.is_empty() {
        Some(("INCOMING  ·  slide or hop".to_owned(), ORANGE))
    } else if let Some((_, b, BoulderState::Down { .. })) = g.next_boulder()
        && b.along - g.along < 120.
    {
        let need = u32::from(g.egg_need(b));
        let charge = u32::from(s.own.kit.charge);
        let colour = if charge >= need { MINT } else { ORANGE };
        Some((
            format!(
                "ROCKFALL {:.0} m  ·  egg {charge}% of {need}%{}",
                b.along - g.along,
                if g.shared() && g.setup.pair == Pair::Coop {
                    " · both throw"
                } else {
                    ""
                }
            ),
            colour,
        ))
    } else if let (Some(at), Some(c)) = (g.chase_at, l.chase)
        && at < c.to
    {
        Some((format!("DUST STORM {:.0} m behind", g.along - at), ORANGE))
    } else if g.drafting {
        Some(("SLIPSTREAM".to_owned(), MINT))
    } else {
        None
    };
    if let Some((line, colour)) = warning {
        text(
            pos2(rect.center().x, rect.top() + rect.height() * 0.22),
            Align2::CENTER_CENTER,
            18.,
            &line,
            colour,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round 18: in a split screen, player 1's riding HUD draws at the
    /// guests' scale for the same part size (it was the menus' 0.53).
    #[test]
    fn player_one_and_the_guests_share_the_split_hud_scale() {
        let mut s = Settings::default();
        for (window, players) in [((1280., 720.), 2), ((1080., 648.), 2), ((1280., 720.), 4)] {
            for large in [false, true] {
                s.accessibility.large_hud = large;
                let parts = split_parts(players);
                let full = Rect::from_min_size(Pos2::ZERO, vec2(window.0, window.1));
                TEST_SPLIT_PART.with(|p| p.set(Some(parts[0])));
                crate::ui::hud_audit::draw_sized(&s, window);
                TEST_SPLIT_PART.with(|p| p.set(None));
                let p1 = TEST_LAST_SCALE.with(std::cell::Cell::get);
                // Every guest's part is the same size as player 1's.
                for part in &parts[1..] {
                    let guest = split_hud_scale(part_rect(full, *part).size(), large);
                    assert!(
                        (p1 - guest).abs() < 1e-5,
                        "{window:?} {players}: {p1} vs {guest}"
                    );
                }
                assert!(p1 > 0.7, "{window:?} {players}: {p1}");
            }
        }
    }

    #[test]
    fn coop_xl_title_and_minimap_fit_player_ones_split() {
        use peck_session::{ArenaId, Game, Rules};
        let map = ArenaId::CoopXl;
        let game = Game::new(
            Rules {
                map,
                bots: 3,
                ..Rules::default()
            },
            11,
        );
        let frame = game.snapshot(1001).unwrap();
        let scores: Vec<_> = game.scores().collect();
        let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.));
        let mut settings = Settings {
            map,
            ..Settings::default()
        };
        for players in 2..=4 {
            let part = split_parts(players)[0];
            let bounds = part_rect(screen, part);
            for large in [false, true] {
                settings.accessibility.large_hud = large;
                TEST_SPLIT_PART.with(|p| p.set(Some(part)));
                let drawn = super::super::hud_audit::draw_with(
                    &frame,
                    &scores,
                    &[],
                    &settings,
                    Default::default(),
                );
                TEST_SPLIT_PART.with(|p| p.set(None));
                let title = inks(&drawn.shapes)
                    .into_iter()
                    .find(|(text, _)| text == map.title())
                    .unwrap()
                    .1;
                assert!(bounds.contains_rect(title));
                let scale = split_hud_scale(bounds.size(), large);
                let size = vec2(140., 222.) * (0.63 * scale);
                let plan = drawn
                    .shapes
                    .iter()
                    .find_map(|shape| match &shape.shape {
                        egui::Shape::Mesh(mesh) => {
                            let rect = mesh.calc_bounds();
                            ((rect.size() - size).length() < 0.1).then_some(rect)
                        }
                        _ => None,
                    })
                    .expect("minimap terrain");
                assert!(bounds.contains_rect(plan.expand(3. * scale)));
                assert!(!title.intersects(plan));
            }
        }
    }

    /// A newly focused control is scrolled into view, near edge first.
    #[test]
    fn a_focused_control_scrolls_into_view() {
        let view = Rect::from_min_size(Pos2::ZERO, vec2(400., 200.));
        let inside = Rect::from_min_size(pos2(50., 50.), vec2(100., 30.));
        assert_eq!(into_view(inside, view, 10.), Vec2::ZERO);
        let below = Rect::from_min_size(pos2(50., 300.), vec2(100., 30.));
        assert_eq!(into_view(below, view, 10.), vec2(0., 140.));
        let above = Rect::from_min_size(pos2(50., -60.), vec2(100., 30.));
        assert_eq!(into_view(above, view, 10.), vec2(0., -70.));
        let right = Rect::from_min_size(pos2(450., 50.), vec2(100., 30.));
        assert_eq!(into_view(right, view, 10.), vec2(160., 0.));
    }

    /// Every non-blank text painted in `shapes`, with its ink.
    fn inks(shapes: &[egui::epaint::ClippedShape]) -> Vec<(String, Rect)> {
        fn walk(shape: &egui::Shape, out: &mut Vec<(String, Rect)>) {
            match shape {
                egui::Shape::Text(t) if !t.galley.text().trim().is_empty() => out.push((
                    t.galley.text().to_owned(),
                    t.galley.mesh_bounds.translate(t.pos.to_vec2()),
                )),
                egui::Shape::Vec(v) => v.iter().for_each(|s| walk(s, out)),
                _ => {}
            }
        }
        let mut out = Vec::new();
        for clipped in shapes {
            walk(&clipped.shape, &mut out);
        }
        out
    }

    #[test]
    fn a_guest_joust_prompt_clears_the_score_and_full_inventory() {
        let (mut frame, scores) = super::super::hud_audit::guest_frame(24.);
        frame.own.pos = glam::Vec3::ZERO;
        let mut rider = frame.own;
        rider.pos = glam::Vec3::Z * 12.;
        frame.others = vec![peck_session::Remote::from_rider(2, rider, frame.tick)];
        let gear = frame.breakaway.as_mut().unwrap();
        gear.gadget = peck_session::Gadget::Hook.code();
        gear.uses = 4;
        let mut hud = GuestHud {
            number: 4,
            scores,
            peck_verb: "Hold RB".into(),
            ..Default::default()
        };
        for couched in [false, true] {
            frame.couched = couched;
            hud.frame = Some(frame.clone());
            for size in [vec2(330., 220.), vec2(540., 324.), vec2(640., 360.)] {
                let part = Rect::from_min_size(Pos2::ZERO, size);
                let ctx = super::super::hud_audit::audit_context();
                for large in [false, true] {
                    let out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(part),
                            ..Default::default()
                        },
                        |ui| guest_hud(ui, part, &hud, split_hud_scale(size, large)),
                    );
                    let text = inks(&out.shapes);
                    let (_, cue) = text
                        .iter()
                        .find(|(t, _)| {
                            t.contains("Lower the beak")
                                || t.contains("Charge the joust")
                                || t == "BEAK DOWN"
                        })
                        .unwrap();
                    assert!(text.iter().any(|(t, _)| t.contains(" of ")));
                    assert!(part.contains_rect(*cue));
                    for (label, ink) in &text {
                        if label.contains(" of ")
                            || label.contains("HOOK WALL")
                            || label.contains(" HP")
                        {
                            assert!(
                                !cue.intersects(*ink),
                                "{size:?} {large} {cue:?} covers {label} {ink:?}"
                            );
                        }
                    }
                }
            }
        }
    }

    #[test]
    fn the_travel_caption_clears_a_full_guest_inventory_and_rank() {
        use super::super::hud_audit::{audit_context, gadget_frame, guest_frame};
        let ctx = audit_context();
        let mut frame = gadget_frame(peck_session::Gadget::Lasso);
        frame.own.kit.slots = [Weapon::Egg, Weapon::Seed, Weapon::Zap]
            .map(|weapon| peck_session::Slot { weapon, ammo: 12 });
        frame.own.kit.selected = 3;
        frame.arena.objects.clear();
        let mut hud = GuestHud {
            scores: guest_frame(12.).1,
            frame: Some(frame),
            calm: true,
            still: true,
            ..Default::default()
        };
        for n in 2..=4 {
            hud.number = n;
            for window in [vec2(660., 440.), vec2(800., 600.), vec2(1280., 720.)] {
                let screen = Rect::from_min_size(Pos2::ZERO, window);
                let part = part_rect(screen, split_parts(n)[n - 1]);
                for travel in [glam::Vec3::NEG_X, glam::Vec3::X, glam::Vec3::NEG_Z] {
                    hud.frame.as_mut().unwrap().own.vel = travel * 22.;
                    let out = ctx.run_ui(
                        egui::RawInput {
                            screen_rect: Some(screen),
                            ..Default::default()
                        },
                        |ui| guest_hud(ui, part, &hud, split_hud_scale(part.size(), true)),
                    );
                    let text = inks(&out.shapes);
                    let bird = text.iter().find(|(t, _)| t == "BIRD").unwrap().1;
                    assert!(part.contains_rect(bird));
                    for (label, ink) in text {
                        assert!(
                            label == "BIRD" || !bird.expand(1.).intersects(ink),
                            "{n} players {window:?} {travel:?} {bird:?} overlaps {label} {ink:?}"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn a_guests_gadget_action_and_range_prompt_fit_their_part() {
        use peck_session::Gadget;
        let (mut frame, _) = super::super::hud_audit::crate_frame(135.);
        let gear = frame.breakaway.as_mut().unwrap();
        gear.gadget = Gadget::Hook.code();
        gear.uses = 4;
        frame.own.pitch = 32767; // Open sky, no anchor.
        let mut hud = GuestHud {
            number: 4,
            frame: Some(frame),
            ..Default::default()
        };
        hud.bindings
            .assign(crate::controls::USE_ACTION, gilrs::Button::DPadDown);
        for control in ["HOLD D-pad down", "BIND USE"] {
            if control == "BIND USE" {
                hud.bindings
                    .assign(crate::controls::THIRD_PICKUP, gilrs::Button::DPadDown);
            }
            for window in [vec2(660., 440.), vec2(800., 600.), vec2(1280., 720.)] {
                let screen = Rect::from_min_size(Pos2::ZERO, window);
                let part = part_rect(screen, split_parts(4)[3]);
                let ctx = super::super::hud_audit::audit_context();
                let out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| guest_hud(ui, part, &hud, split_hud_scale(part.size(), true)),
                );
                let text = inks(&out.shapes);
                let binding = text.iter().find(|(t, _)| t == control).unwrap().1;
                let action = text
                    .iter()
                    .find(|(t, _)| t.contains("HOOK WALL") && t.contains("4 LEFT"))
                    .unwrap()
                    .1;
                let row = binding.union(action);
                assert!(part.contains_rect(row), "{window:?}: {row:?}");
                for (other, ink) in text
                    .iter()
                    .filter(|(t, _)| t != control && !t.contains("HOOK WALL"))
                {
                    let overlap = row.intersect(*ink);
                    assert!(
                        !(overlap.is_positive() && overlap.area() > 1.),
                        "{window:?}: gadget row overlaps {other}"
                    );
                }
                for label in [
                    format!("{control}  ·  HOOK 36 m ×4"),
                    "Aim at a wall · hold to swing".into(),
                ] {
                    let ink = text.iter().find(|(t, _)| t == &label).unwrap().1;
                    assert!(part.contains_rect(ink), "{window:?}: {label} {ink:?}");
                }
            }
        }
    }

    /// Round 19, then 20: player 1's note on a couch rider waiting for the
    /// next match, and the chip that follows it, sit in their part (the
    /// whole window while every guest waits), on no other text of the
    /// riding HUD (nor a challenge chip), at every text size, with and
    /// without Larger match HUD, alone and in two and four player splits.
    #[test]
    fn player_ones_couch_note_lies_clear_of_the_hud() {
        let line = couch_note_line(&[2]);
        assert_eq!(
            line,
            "Player 2 joins next match  ·  Pause > Restart to start now"
        );
        assert_eq!(
            couch_note_line(&[2, 3]),
            "Players 2 and 3 join next match  ·  Pause > Restart to start now"
        );
        let chip = couch_chip_line(&[2]);
        assert_eq!(chip, "P2 waiting  ·  joins next match");
        assert_eq!(
            couch_chip_line(&[3, 4]),
            "P3 and P4 waiting  ·  join next match"
        );
        let mut s = Settings::default();
        for (window, players) in [
            ((1280., 720.), 1),
            ((1080., 648.), 1),
            ((800., 600.), 1),
            ((1280., 720.), 2),
            ((1080., 648.), 2),
            ((1280., 720.), 4),
        ] {
            for text in [
                TextSize::Standard,
                TextSize::Large,
                TextSize::Largest,
                TextSize::Huge,
            ] {
                for (large, challenge) in [(false, false), (true, false), (false, true)] {
                    for (line, size) in [
                        (line.clone(), COUCH_NOTE_SIZE),
                        (chip.clone(), COUCH_CHIP_SIZE),
                    ] {
                        s.accessibility.text_size = text;
                        s.accessibility.large_hud = large;
                        let part = split_parts(players)[0];
                        let full = Rect::from_min_size(Pos2::ZERO, vec2(window.0, window.1));
                        let rect = part_rect(full, part);
                        TEST_SPLIT_PART.with(|p| p.set((players > 1).then_some(part)));
                        TEST_COUCH_NOTE.with(|n| *n.borrow_mut() = Some((line.clone(), size)));
                        TEST_CHALLENGE.with(|c| {
                            *c.borrow_mut() =
                                challenge.then(|| ("Take Revenge twice  ·  1 of 2".to_owned(), 1.))
                        });
                        let drawn = crate::ui::hud_audit::draw_sized(&s, window);
                        TEST_SPLIT_PART.with(|p| p.set(None));
                        TEST_COUCH_NOTE.with(|n| *n.borrow_mut() = None);
                        TEST_CHALLENGE.with(|c| *c.borrow_mut() = None);
                        let texts = inks(&drawn.shapes);
                        let case = format!(
                            "{window:?} {players} {text:?} large {large} challenge {challenge} {line}"
                        );
                        let (_, note) = texts
                            .iter()
                            .find(|(t, _)| *t == line)
                            .unwrap_or_else(|| panic!("{case}: no note"));
                        assert!(
                            rect.contains_rect(*note),
                            "{case}: {note:?} out of {rect:?}"
                        );
                        for (other, ink) in texts.iter().filter(|(t, _)| *t != line) {
                            let both = note.intersect(*ink);
                            assert!(
                                !(both.is_positive() && both.area() > 1.),
                                "{case}: the note is on \"{other}\""
                            );
                        }
                    }
                }
            }
        }
    }

    /// Round 20: a guest waiting for the next match has no part while
    /// player 1 rides; their controls sheet draws where they ride next.
    /// A riding guest's sheet stays on their own part.
    #[test]
    fn a_waiting_guests_sheet_draws_where_they_ride_next() {
        // Player 2 waits alone: player 1 keeps the window, P2's sheet
        // takes the lower half, clear of player 1's reticle.
        assert_eq!(sheet_parts(1, &[2]), vec![FULL_PART, [0., 0.5, 1., 0.5]]);
        // Nobody waits: the parts as split-screen draws them.
        assert_eq!(sheet_parts(1, &[]), split_parts(2));
        assert_eq!(sheet_parts(3, &[]), split_parts(4));
        // P2 rides, P3 waits: P2 keeps the lower half, P3's sheet takes
        // their quarter of next match.
        assert_eq!(
            sheet_parts(2, &[3]),
            vec![[0., 0., 1., 0.5], [0., 0.5, 1., 0.5], [0., 0.5, 0.5, 0.5]]
        );
        // Two waiting: their sheets never overlap.
        let both = sheet_parts(2, &[2, 3]);
        assert_eq!(both[0], FULL_PART);
        let rect = |[x, y, w, h]: [f32; 4]| Rect::from_min_size(pos2(x, y), vec2(w, h));
        assert!(!rect(both[1]).intersects(rect(both[2]).shrink(0.001)));
    }

    /// Round 19: a guest's part before they ride, joining a room, says
    /// Start opens their controls, on lines that fit the part and keep off
    /// each other. (A couch rider waiting for the next match has no part.)
    #[test]
    fn a_joining_guest_part_says_how_to_open_controls() {
        let ctx = egui::Context::default();
        for size in [(540., 324.), (640., 360.), (1280., 360.)] {
            {
                let part = Rect::from_min_size(pos2(0., size.1), vec2(size.0, size.1));
                let screen = Rect::from_min_size(Pos2::ZERO, vec2(size.0, size.1 * 2.));
                let hud = GuestHud {
                    number: 2,
                    ..Default::default()
                };
                let scale = split_hud_scale(part.size(), false);
                let out = ctx.run_ui(
                    egui::RawInput {
                        screen_rect: Some(screen),
                        ..Default::default()
                    },
                    |ui| guest_hud(ui, part, &hud, scale),
                );
                let texts = inks(&out.shapes);
                let said: Vec<&str> = texts.iter().map(|(t, _)| t.as_str()).collect();
                let headline = "Player 2 joining…";
                assert_eq!(said, [headline, "Start: your controls"], "{size:?}");
                let (a, b) = (texts[0].1, texts[1].1);
                assert!(part.contains_rect(a) && part.contains_rect(b), "{size:?}");
                assert!(a.bottom() <= b.top(), "{size:?}: {a:?} over {b:?}");
            }
        }
    }

    /// Round 19: a pad alone (Down is Tab) in a split Pause, top half of
    /// 1280x720: Down reaches every control, then shows the foot of the
    /// page (Rider controls), then wraps to the top. Keyboard Down arrows
    /// also bring the foot into view.
    #[test]
    fn a_pad_alone_reaches_the_foot_of_a_split_pause() {
        check_split_pause(vec2(1280., 720.), 2);
    }

    #[test]
    fn the_smallest_quarter_screen_stacks_pause_cards_in_view() {
        check_split_pause(vec2(660., 440.), 4);
    }

    fn check_split_pause(window: Vec2, players: usize) {
        use peck_session::{ArenaId, Game, Rules, Twists, authority::*};
        let mut game = Game::new(
            Rules {
                map: ArenaId::Coop,
                bots: 3,
                twists: Twists::STANDARD,
                ..Rules::default()
            },
            11,
        );
        for tick in 1..=60 {
            game.tick(Time::at_tick(tick, peck_session::HZ).unwrap())
                .unwrap();
        }
        let frame = game.snapshot(1001).unwrap();
        let scores: Vec<_> = game.scores().collect();
        let part = split_parts(players)[0];
        let rect = part_rect(Rect::from_min_size(Pos2::ZERO, window), part);
        let (scale, canvas) = split_menu_canvas(rect.size(), window);
        let room = menu_room(Page::Pause, canvas, rect.size(), scale);
        assert_eq!(room.x, 0., "Pause needs no horizontal panning");
        assert!(room.y > 50., "the Pause scrolls in the part: {room:?}");
        for key in [egui::Key::Tab, egui::Key::ArrowDown] {
            let ctx = egui::Context::default();
            let mut fonts = egui::FontDefinitions::default();
            let proportional = fonts.families[&FontFamily::Proportional].clone();
            fonts
                .families
                .insert(FontFamily::Name("Display".into()), proportional);
            ctx.set_fonts(fonts);
            let blank = ctx.load_texture(
                "blank",
                egui::ColorImage::new([1, 1], vec![INK]),
                Default::default(),
            );
            let mut shot = MenuCapture {
                page: Page::Pause,
                frame: Some(&frame),
                scores: &scores,
                kills: &[],
                settings: Settings {
                    controller_active: key == egui::Key::Tab,
                    ..Settings::default()
                },
                heat: false,
                award: None,
                xp_seconds: 0.,
                now: 0,
                training: Default::default(),
                account: AccountView::default(),
                relays: RelaysView::default(),
                lobby: None,
                next_ride: None,
                replay_available: false,
                lan_role: None,
                rematch: None,
            };
            let press = |key| {
                [true, false]
                    .map(|pressed| egui::Event::Key {
                        key,
                        physical_key: None,
                        pressed,
                        repeat: false,
                        modifiers: Default::default(),
                    })
                    .to_vec()
            };
            TEST_SPLIT_PART.with(|p| p.set(Some(part)));
            let screen = Rect::from_min_size(Pos2::ZERO, window);
            let offset = || {
                ctx.data(|d| d.get_temp::<Scroll>(scroll_id()))
                    .map_or(Vec2::ZERO, |s| s.offset)
            };
            paint_page(&ctx, screen, &mut shot, &blank);
            paint_page(&ctx, screen, &mut shot, &blank);
            // Focus the first control, as the first Down does (the desktop
            // turns a first Down arrow into Tab).
            paint_page_with(&ctx, screen, &mut shot, &blank, press(egui::Key::Tab));
            let mut focused = std::collections::HashSet::new();
            let (mut foot, mut wrapped) = (false, false);
            let mut panels = std::collections::HashSet::new();
            for _ in 0..40 {
                paint_page_with(&ctx, screen, &mut shot, &blank, press(key));
                paint_page(&ctx, screen, &mut shot, &blank);
                let output = paint_page(&ctx, screen, &mut shot, &blank);
                if players == 4 {
                    for (text, bounds) in inks(&output.shapes) {
                        if matches!(text.as_str(), "THIS WEEK" | "COMBAT BASICS") {
                            assert!(
                                bounds.left() >= rect.left() && bounds.right() <= rect.right(),
                                "{text} was cut at the side of {rect:?}: {bounds:?}"
                            );
                            if rect.contains_rect(bounds) {
                                panels.insert(text);
                            }
                        }
                    }
                }
                if let Some(id) = ctx.memory(|m| m.focused()) {
                    focused.insert(id);
                }
                if offset().y >= room.y - 0.5 {
                    foot = true;
                } else if foot && offset().y < room.y - 1. {
                    wrapped = true;
                    break;
                }
            }
            TEST_SPLIT_PART.with(|p| p.set(None));
            if players == 4 {
                assert_eq!(panels.len(), 2, "{key:?} only reached {panels:?}");
            }
            // The skirmish has a single column of full-width actions.
            let want = if key == egui::Key::Tab { 5 } else { 4 };
            assert!(focused.len() >= want, "{key:?}: {} controls", focused.len());
            assert!(focused.contains(&egui::Id::new(("confirm", "Restart match"))));
            assert!(foot, "{key:?}: the foot of the page comes into view");
            if key == egui::Key::Tab {
                assert!(wrapped, "then Down wraps to the top");
            }
        }
    }

    /// Round 19: Down on the page's last control first shows the rest of
    /// the page below it; only then does focus wrap to the top.
    #[test]
    fn down_from_the_last_control_shows_the_foot_of_the_page_first() {
        let last = Rect::from_min_size(pos2(40., 500.), vec2(297., 44.));
        let first = Rect::from_min_size(pos2(40., 185.), vec2(297., 44.));
        let room = vec2(0., 300.);
        assert!(wraps_early(true, last, first, vec2(0., 120.), room));
        assert!(!wraps_early(true, last, first, room, room), "at the foot");
        assert!(!wraps_early(false, last, first, Vec2::ZERO, room), "Up");
        assert!(!wraps_early(true, first, last, Vec2::ZERO, room), "down");
    }

    #[test]
    fn parts_cover_the_window_without_overlap() {
        for n in 1..=4 {
            let parts = split_parts(n);
            assert_eq!(parts.len(), n);
            let area: f32 = parts.iter().map(|p| p[2] * p[3]).sum();
            if n != 3 {
                assert!((area - 1.).abs() < 1e-6, "{n} players cover {area}");
            }
            for (i, a) in parts.iter().enumerate() {
                for b in &parts[i + 1..] {
                    let overlap_x = a[0] < b[0] + b[2] && b[0] < a[0] + a[2];
                    let overlap_y = a[1] < b[1] + b[3] && b[1] < a[1] + a[3];
                    assert!(!(overlap_x && overlap_y));
                }
            }
        }
    }
}
