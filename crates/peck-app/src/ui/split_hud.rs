//! Split-screen: where each local player's view goes, and the compact HUD
//! drawn over an extra player's view.

use super::*;

/// What an extra local player's HUD shows.
pub struct GuestHud {
    /// 2 to 4.
    pub number: usize,
    pub frame: Option<Snapshot>,
    pub scores: Vec<peck_session::ScoreEntry>,
    /// What the guest's controller calls Use, for the Breakaway gadget.
    pub use_key: &'static str,
    /// This player's Run forward is latched (a toggle or Cruise).
    pub cruise: bool,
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
        let painter = ui.painter_at(rect);
        // Each view is small, so its HUD reads a size up from the menus'.
        guest_hud(
            &painter,
            rect,
            hud,
            interface_scale(rect.size(), large) * 1.4,
        );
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

fn guest_hud(p: &egui::Painter, rect: Rect, hud: &GuestHud, scale: f32) {
    let font = |size: f32| FontId::proportional(size * scale);
    let text = |pos: Pos2, align: Align2, size: f32, text: &str, color: Color32| {
        p.text(pos, align, text, font(size), color);
    };
    let pad = 14. * scale;
    let tag = format!("P{}", hud.number);
    let Some(s) = &hud.frame else {
        p.rect_filled(rect, 0., INK);
        text(
            rect.center(),
            Align2::CENTER_CENTER,
            26.,
            &format!("Player {} joining…", hud.number),
            PAPER,
        );
        return;
    };
    text(
        rect.left_top() + vec2(pad, pad),
        Align2::LEFT_TOP,
        22.,
        &tag,
        MINT,
    );
    let centre = rect.center();
    let thrown = s.own.kit.foot_ticks > 0;
    if let Some(g) = &s.gallery {
        course_hud(p, rect, g, s, scale);
    }
    if s.own.dead > 0 {
        p.rect_filled(rect, 0., Color32::from_rgba_unmultiplied(20, 30, 35, 140));
        let finished = s.outcome.is_some();
        let line = if finished {
            "Match complete".to_owned()
        } else {
            format!(
                "Back on the grid in {:.1} s",
                f32::from(s.own.dead) / peck_session::HZ as f32
            )
        };
        text(centre, Align2::CENTER_CENTER, 28., &line, PAPER);
    } else {
        let r = 9. * scale;
        let stroke = egui::Stroke::new(2. * scale, PAPER);
        p.circle_stroke(centre, r, stroke);
        p.circle_filled(centre, 1.8 * scale, PAPER);
        if thrown {
            text(
                centre + vec2(0., 60. * scale),
                Align2::CENTER_CENTER,
                22.,
                "THROWN · run back and jump into the saddle",
                ORANGE,
            );
        }
    }
    // Breakaway: the laser's level, the gadget, the EMP and the crates.
    if s.own.dead == 0 {
        let aim = peck_session::Input {
            yaw: s.own.yaw,
            pitch: s.own.pitch,
            ..Default::default()
        }
        .direction();
        super::breakaway_hud::overlay(
            p,
            rect,
            scale / 1.4,
            centre,
            None,
            s,
            aim,
            hud.use_key,
            super::breakaway_hud::crate_labels(s, false),
        );
    }
    // Bottom left: grip or health, and speed.
    let bottom = rect.bottom() - pad;
    let hp = s.own.hp.max(0);
    let danger = hp <= 25;
    let label = if thrown {
        "THROWN".to_owned()
    } else if wording::knock_offs() {
        format!("{hp} GRIP")
    } else {
        format!("{hp} HP")
    };
    text(
        pos2(rect.left() + pad, bottom - 26. * scale),
        Align2::LEFT_BOTTOM,
        24.,
        &label,
        if danger { ORANGE } else { PAPER },
    );
    let bar = Rect::from_min_size(
        pos2(rect.left() + pad, bottom - 18. * scale),
        vec2(150. * scale, 7. * scale),
    );
    p.rect_filled(bar, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 200));
    let mut fill = bar;
    fill.set_width(bar.width() * (f32::from(hp) / 100.).clamp(0., 1.));
    p.rect_filled(fill, 2., if danger { ORANGE } else { MINT });
    text(
        pos2(rect.left() + pad, bottom),
        Align2::LEFT_BOTTOM,
        15.,
        &if hud.cruise && s.own.kit.foot_ticks == 0 {
            format!("{:.0} m/s · CRUISE", s.own.speed())
        } else {
            format!("{:.0} m/s", s.own.speed())
        },
        PAPER,
    );
    // Bottom right: weapon, score and place.
    let right = rect.right() - pad;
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
    text(
        pos2(right, bottom),
        Align2::RIGHT_BOTTOM,
        15.,
        &weapon,
        PAPER,
    );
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
        text(
            pos2(right, bottom - 22. * scale),
            Align2::RIGHT_BOTTOM,
            22.,
            &line,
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
