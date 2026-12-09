//! Split-screen: where each local player's view goes, and the compact HUD
//! drawn over an extra player's view.

use super::play_hud::{death_recap, joust_warning, lower_the_beak, speed_gauge, wall_wedge_notice};
use super::*;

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

/// Paint the menus and the main player's HUD, inside `part` of the window
/// when split-screen is on.
pub fn paint_in(ui: &mut Ui, part: Option<[f32; 4]>, m: Menu<'_>) -> Option<Choice> {
    let Some(part) = part else {
        return paint(ui, m);
    };
    let rect = part_rect(ui.max_rect(), part);
    ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |u| {
        u.set_clip_rect(rect);
        paint(u, m)
    })
    .inner
}

/// The extra players' HUDs and the lines between the views.
pub fn paint_guests(ui: &mut Ui, parts: &[[f32; 4]], guests: &[GuestHud], large: bool) {
    let full = ui.max_rect();
    for (part, hud) in parts.iter().skip(1).zip(guests) {
        let rect = part_rect(full, *part);
        // Each view is small, so its HUD reads a size up from the menus'.
        guest_hud(ui, rect, hud, interface_scale(rect.size(), large) * 1.4);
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
