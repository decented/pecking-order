//! Split-screen: where each local player's view goes, and the compact HUD
//! drawn over an extra player's view.

use super::play_hud::{
    FragStyle, death_recap, frag_moment, joust_warning, lower_the_beak, speed_gauge,
    wall_wedge_notice,
};
use super::*;
use egui::Vec2;

/// What an extra local player's HUD shows.
#[derive(Default)]
pub struct GuestHud {
    /// 2 to 4.
    pub number: usize,
    pub frame: Option<Snapshot>,
    pub scores: Vec<peck_session::ScoreEntry>,
    /// The kill feed as this player's game has told it.
    pub kills: Vec<KillRecord>,
    /// What the guest's controller calls Use, for the Breakaway gadget.
    pub use_key: &'static str,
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

/// A split part's menu scroll: the page it is for, how far it has
/// scrolled, and the control the pad or keys last focused.
#[derive(Clone, Copy, Default)]
struct Scroll {
    page: Option<Page>,
    offset: Vec2,
    focus: Option<egui::Id>,
}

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
    let room = (canvas - rect.size()).max(Vec2::ZERO);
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
    if focus != scroll.focus {
        scroll.focus = focus;
        if let Some(seen) = focus.and_then(|id| ctx.read_response(id)) {
            scroll.offset =
                (scroll.offset + into_view(seen.rect, rect, 24. * scale)).clamp(Vec2::ZERO, room);
            ctx.request_repaint();
        }
    }
    more_cues(ui, rect, scroll.offset, room, scale);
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

/// Arrows at the edges of a part with more of its page out of view.
fn more_cues(ui: &Ui, rect: Rect, offset: Vec2, room: Vec2, scale: f32) {
    let painter = ui.painter_at(rect);
    let size = 9. * scale.max(0.75);
    let arrow = |tip: Pos2, back: Vec2| {
        let side = vec2(back.y, -back.x) * 0.8;
        painter.add(egui::Shape::convex_polygon(
            vec![tip, tip + back + side, tip + back - side],
            MINT,
            egui::Stroke::new(1.5_f32, INK),
        ));
    };
    let pad = size * 0.6;
    if offset.y > 0.5 {
        arrow(pos2(rect.center().x, rect.top() + pad), vec2(0., size));
    }
    if offset.y < room.y - 0.5 {
        arrow(pos2(rect.center().x, rect.bottom() - pad), vec2(0., -size));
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
        painter.rect_filled(rect, 0., INK);
        painter.text(
            rect.center(),
            Align2::CENTER_CENTER,
            format!("Player {} joining…", hud.number),
            font(26.),
            PAPER,
        );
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
        let weapon = s.own.hit_by.name();
        let cause = match s
            .own
            .attacker_rider
            .map(usize::from)
            .filter(|&r| r < crate::garage::COUNCIL.len())
        {
            Some(rider) => match s.eliminated_by {
                Some(id) => format!("{}  ·  {weapon}", race_name(&hud.scores, id, rider)),
                None => format!("Rival {}  ·  {weapon}", crate::garage::COUNCIL[rider].name),
            },
            None => format!("Eliminated by {weapon}"),
        };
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
            death_recap(
                p,
                (x, y + 70.),
                s,
                (&hud.kills, &hud.scores),
                &tally,
                player,
                // A guest's part is already scaled to its screen share.
                1.,
            );
        }
        feed();
        return;
    }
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
    let ring = egui::Stroke::new(2. * scale, PAPER);
    painter.circle_stroke(centre, 9. * scale, ring);
    painter.circle_filled(centre, 1.8 * scale, PAPER);
    // A plate under the sight: what to do about the joust or the wall.
    let plate = |offset: f32, line: String, fill: Color32, ink: Color32, face: FontId| {
        let text = painter.layout_no_wrap(line, face, ink);
        let back = Rect::from_center_size(
            centre + vec2(0., offset * scale),
            text.size() + vec2(14., 5.) * scale,
        );
        let back = back.translate(rect.shrink(4. * scale).clamp(back.center()) - back.center());
        painter.rect_filled(back, 3., fill);
        painter.galley(back.center() - text.size() * 0.5, text, ink);
    };
    if thrown {
        plate(
            60.,
            "THROWN · run back and jump into the saddle".to_owned(),
            INK.gamma_multiply(0.7),
            ORANGE,
            font(18.),
        );
    } else if s.couched {
        plate(
            44.,
            "BEAK DOWN".to_owned(),
            run_hud::CROWN_GOLD,
            INK,
            display(15.),
        );
    } else if lower_the_beak(s) {
        plate(
            44.,
            format!("{}  ·  Lower the beak", hud.peck_verb),
            INK.gamma_multiply(0.7),
            PAPER,
            font(13.),
        );
    }
    if let Some(cue) = wall_wedge_notice(hud.wall_wedged, "Stick back") {
        plate(96., cue, INK.gamma_multiply(0.7), ORANGE, font(15.));
    }
    // Breakaway: the laser's level, the gadget, the EMP and the crates.
    let aim = peck_session::Input {
        yaw: s.own.yaw,
        pitch: s.own.pitch,
        ..Default::default()
    }
    .direction();
    super::breakaway_hud::overlay(
        &painter,
        rect,
        scale / 1.4,
        centre,
        None,
        s,
        aim,
        hud.use_key,
        super::breakaway_hud::crate_labels(s, false),
    );
    // The joust: a gold arc on the side a lowered beak comes from.
    let project = |world| {
        let clip = hud.matrix * crate::scene::graphics(world).extend(1.);
        (clip.w > 0.001).then(|| {
            rect.center() + vec2(clip.x * rect.width(), -clip.y * rect.height()) / (2. * clip.w)
        })
    };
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
    // A hit lands: the main HUD's X, at the part's scale.
    if s.own.confirmed_hit > 0 && s.tick.saturating_sub(s.own.confirmed_hit) < 13 {
        let t = s.tick.saturating_sub(s.own.confirmed_hit) as f32 / 13.;
        for d in [vec2(1., 1.), vec2(-1., 1.), vec2(-1., -1.), vec2(1., -1.)] {
            let line = [
                centre + d * (5. + 2. * t) * scale,
                centre + d * (9. + 2. * t) * scale,
            ];
            painter.line_segment(line, Stroke::new(3. * scale, INK.gamma_multiply(1. - t)));
            painter.line_segment(line, Stroke::new(1.6 * scale, PAPER.gamma_multiply(1. - t)));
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
    speed_gauge(p, h - pad + 20., s, primary, hud.cruise);
    let hp = s.own.hp.max(0);
    let danger = hp <= 25;
    let label = if thrown {
        "THROWN".to_owned()
    } else if wording::knock_offs() {
        format!("{hp} GRIP")
    } else {
        format!("{hp} HP")
    };
    let left = 196. + 8.;
    p.text(
        left,
        h - pad - 46.,
        22.,
        &label,
        if danger { ORANGE } else { PAPER },
        true,
    );
    let bar = p.rect(left, h - pad - 14., 96., 7.);
    painter.rect_filled(bar, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 200));
    let mut fill = bar;
    fill.set_width(bar.width() * (f32::from(hp) / 100.).clamp(0., 1.));
    painter.rect_filled(fill, 2., if danger { ORANGE } else { MINT });
    // Bottom right: weapon, score and place.
    let right = rect.right() - pad * scale;
    let bottom = rect.bottom() - pad * scale;
    let kit = &s.own.kit;
    let weapon = match kit.selected {
        0 => "Laser eyes".to_owned(),
        n => kit
            .slots
            .get(usize::from(n) - 1)
            .filter(|slot| slot.ammo > 0)
            .map_or("Laser eyes".to_owned(), |slot| {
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
            pos2(right, bottom - 22. * scale),
            Align2::RIGHT_BOTTOM,
            line,
            display(20.),
            PAPER,
        );
    }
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
