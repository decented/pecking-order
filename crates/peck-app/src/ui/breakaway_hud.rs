//! Breakaway (v52): the laser's level and charge, the gadget in hand, the
//! EMP's warning, the hot egg's fuse and where the crates are.
use super::*;

pub(super) fn gadget_colour(gadget: peck_session::Gadget) -> Color32 {
    let [r, g, b] = crate::equipment::gadget_color(gadget);
    Color32::from_rgb((r * 255.) as u8, (g * 255.) as u8, (b * 255.) as u8)
}

/// The held gadget's prompt shows for this long after the gadget (or its use
/// count) changes, ticks…
const GADGET_PROMPT_TICKS: u32 = 3 * 60;
/// …and for this long after a rival was last in its reach…
const GADGET_LINGER_TICKS: u32 = 60;
/// …then fades out over this long.
const GADGET_FADE_TICKS: u32 = 30;

/// How much of the held gadget's prompt shows this frame, 0 to 1: full for
/// three seconds after it changes and while a rival is in reach, then it
/// fades, so it doesn't sit under the sight for a whole match. `held` is the
/// gadget's code and use count.
pub(super) fn gadget_prompt(ctx: &egui::Context, tick: u32, held: (u8, u8), in_range: bool) -> f32 {
    // What was held, the last tick seen, and the tick the prompt shows until.
    let id = egui::Id::new("gadget prompt");
    let until = ctx.data_mut(|d| {
        let (was, last, until) =
            d.get_temp_mut_or_insert_with(id, || (held, tick, tick + GADGET_PROMPT_TICKS));
        // A new gadget, a use spent, or a new match (the clock went back).
        if *was != held || tick < *last {
            *until = tick + GADGET_PROMPT_TICKS;
        }
        if in_range {
            *until = (*until).max(tick + GADGET_LINGER_TICKS);
        }
        (*was, *last) = (held, tick);
        *until
    });
    (until.saturating_sub(tick) as f32 / GADGET_FADE_TICKS as f32).min(1.)
}

fn plate(
    painter: &egui::Painter,
    at: Pos2,
    text: String,
    size: f32,
    fill: Color32,
    ink: Color32,
) -> Rect {
    let galley = painter.layout_no_wrap(
        text,
        FontId::new(size, FontFamily::Name("Display".into())),
        ink,
    );
    let rect = Rect::from_center_size(at, galley.size() + vec2(14., 6.) * (size / 15.));
    painter.rect_filled(rect, 3., fill);
    painter.galley(rect.center() - galley.size() * 0.5, galley, ink);
    rect
}

/// An off-screen crate's name plate and the arrow beside it that points the
/// way.
#[derive(Debug)]
pub(super) struct EdgeMarker {
    pub plate: Rect,
    pub arrow: [Pos2; 3],
}

/// Where an off-screen crate's marker goes: a plate of `plate_size` pinned
/// toward `dir` (screen space, y down) and its arrow, both inside `edge`.
/// The arrow starts just outside the plate, clear of its name on every side.
pub(super) fn edge_marker(
    edge: Rect,
    dir: egui::Vec2,
    plate_size: egui::Vec2,
    scale: f32,
) -> EdgeMarker {
    let dir = if dir.length_sq() > 1e-6 {
        dir.normalized()
    } else {
        vec2(0., -1.)
    };
    let (gap, length, half_width) = (2. * scale, 10. * scale, 6. * scale);
    let half = plate_size * 0.5;
    let side = vec2(-dir.y, dir.x);
    // How far along `dir` the arrow's base must sit for the whole triangle
    // to clear the plate past one of its sides: the base's corners reach
    // back by `half_width` across the arrow.
    let (ax, ay) = (dir.x.abs(), dir.y.abs());
    let past_x = if ax > 1e-4 {
        (half.x + gap + half_width * ay) / ax
    } else {
        f32::INFINITY
    };
    let past_y = if ay > 1e-4 {
        (half.y + gap + half_width * ax) / ay
    } else {
        f32::INFINITY
    };
    let base = past_x.min(past_y);
    let shape = |centre: Pos2| {
        let foot = centre + dir * base;
        (
            Rect::from_center_size(centre, plate_size),
            [
                centre + dir * (base + length),
                foot + side * half_width,
                foot - side * half_width,
            ],
        )
    };
    // The tip on the edge, where the ray from the middle leaves it; then
    // the plate and arrow moved in until both are inside.
    let span = edge.size() * 0.5;
    let reach = (span.x / ax.max(1e-3)).min(span.y / ay.max(1e-3));
    let mut centre = edge.center() + dir * (reach - base - length);
    let (plate, arrow) = shape(centre);
    let bounds = plate.union(Rect::from_points(&arrow));
    let shift = |lo: f32, hi: f32, min: f32, max: f32| {
        if hi - lo > max - min {
            (min + max) * 0.5 - (lo + hi) * 0.5
        } else if lo < min {
            min - lo
        } else if hi > max {
            max - hi
        } else {
            0.
        }
    };
    centre += vec2(
        shift(bounds.left(), bounds.right(), edge.left(), edge.right()),
        shift(bounds.top(), bounds.bottom(), edge.top(), edge.bottom()),
    );
    let (plate, arrow) = shape(centre);
    EdgeMarker { plate, arrow }
}

/// With `prompt` false a higher cue holds the lane under the sight, and the
/// gadget's prompt waits.
#[allow(clippy::too_many_arguments)]
pub(super) fn breakaway_hud(
    p: &Panel<'_>,
    screen: Rect,
    scale: f32,
    centre: Pos2,
    project: &dyn Fn(glam::Vec3) -> Option<Pos2>,
    s: &peck_session::Snapshot,
    m: &Menu<'_>,
    prompt: bool,
) {
    overlay(
        p.ui.painter(),
        screen,
        scale,
        centre,
        Some(project),
        s,
        m.aim,
        (m.settings.key(6), prompt),
        crate_labels(s, m.settings.newcomer()),
    );
}

/// How many crates get a label: the nearest two, or for a newcomer the
/// nearest one while riding and none on foot.
pub(super) fn crate_labels(s: &peck_session::Snapshot, newcomer: bool) -> usize {
    match (newcomer, s.own.kit.foot_ticks > 0) {
        (false, _) => 2,
        (true, false) => 1,
        (true, true) => 0,
    }
}

/// The Breakaway HUD inside `screen`, for the main player or a split-screen
/// guest. Without `project`, crates show as arrows at the edge. The gadget's
/// prompt, under the sight, shows only while `prompt` (the lane is free).
#[allow(clippy::too_many_arguments)]
pub(super) fn overlay(
    painter: &egui::Painter,
    screen: Rect,
    scale: f32,
    centre: Pos2,
    project: Option<&dyn Fn(glam::Vec3) -> Option<Pos2>>,
    s: &peck_session::Snapshot,
    aim: glam::Vec3,
    (use_key, prompt): (&str, bool),
    crate_labels: usize,
) {
    let Some(b) = s.breakaway else {
        return;
    };
    let mounted = s.own.kit.foot_ticks == 0 && s.own.hp > 0;
    // Laser Eyes: a ring round the sight, its level and what's left.
    if mounted && s.own.kit.handheld() == Weapon::Laser {
        let tier = match peck_session::LaserTier::at(s.own.speed()) {
            _ if b.beam => peck_session::LaserTier::Beam,
            peck_session::LaserTier::Blink if s.version >= peck_session::ARMED_VERSION => {
                peck_session::LaserTier::Cold
            }
            tier => tier,
        };
        // One speed vocabulary: the ring names the speed band the gauge
        // shows (trot, gallop, redline), never a second set of laser words.
        let band = peck_session::SpeedBand::of(s.own.speed());
        let (colour, word) = match tier {
            peck_session::LaserTier::Beam => (
                Color32::from_rgb(255, 236, 170),
                band.max(peck_session::SpeedBand::Gallop).name(),
            ),
            peck_session::LaserTier::Pulse => (Color32::from_rgb(255, 170, 60), band.name()),
            // Below a trot nothing fires: the ring goes grey and says why.
            peck_session::LaserTier::Cold => (Color32::from_gray(205), "RUN TO FIRE"),
            _ => (Color32::from_rgb(230, 80, 50), band.name()),
        };
        let left = if s.own.overheat > 0 {
            0.
        } else {
            (1. - s.own.heat / 100.).clamp(0., 1.)
        };
        let radius = 22. * scale;
        let full = std::f32::consts::TAU;
        let steps = 40;
        let arc = |fraction: f32, colour: Color32, width: f32| {
            let n = ((steps as f32 * fraction).ceil() as usize).max(1);
            let points: Vec<Pos2> = (0..=n)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2 + full * fraction * i as f32 / n as f32;
                    centre + vec2(a.cos(), a.sin()) * radius
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(width, colour)));
        };
        arc(1., INK.gamma_multiply(0.45), 3. * scale);
        if tier == peck_session::LaserTier::Beam {
            arc(1., colour, 3. * scale);
        } else if left > 0. {
            arc(left, colour, 3. * scale);
        }
        let label = if s.own.overheat > 0 {
            "EMPTY · RUN TO REFILL".to_owned()
        } else {
            word.to_owned()
        };
        let text = painter.layout_no_wrap(
            label,
            FontId::new(11. * scale, FontFamily::Name("Display".into())),
            colour,
        );
        painter.galley(
            centre + vec2(-text.size().x * 0.5, radius + 6. * scale),
            text,
            colour,
        );
    }
    // The egg launcher (v55): a ring that fills as the egg grows.
    if mounted && s.own.kit.handheld() == Weapon::Egg && s.version >= peck_session::CHARGED_VERSION
    {
        let charge = f32::from(s.own.kit.charge) / f32::from(peck_session::EGG_FULL);
        let full = s.own.kit.charge >= peck_session::EGG_FULL;
        let cold = s.own.speed() < peck_session::PULSE_SPEED;
        let pulse = 0.75 + 0.25 * (s.tick as f32 * 0.35).sin();
        let colour = if full {
            Color32::from_rgb(255, 214, 90).gamma_multiply(pulse)
        } else if cold {
            Color32::from_gray(205)
        } else {
            Color32::from_rgb(255, 150, 50)
        };
        let radius = 22. * scale;
        let n = 40;
        let arc = |fraction: f32, colour: Color32, width: f32| {
            let steps = ((n as f32 * fraction).ceil() as usize).max(1);
            let points: Vec<Pos2> = (0..=steps)
                .map(|i| {
                    let a = -std::f32::consts::FRAC_PI_2
                        + std::f32::consts::TAU * fraction * i as f32 / steps as f32;
                    centre + vec2(a.cos(), a.sin()) * radius
                })
                .collect();
            painter.add(egui::Shape::line(points, Stroke::new(width, colour)));
        };
        arc(1., INK.gamma_multiply(0.45), 3. * scale);
        if charge > 0. {
            arc(charge, colour, if full { 5. } else { 3. } * scale);
        }
        let label = if cold {
            "RUN TO FIRE".to_owned()
        } else if full {
            "FULL EGG · BIG BLAST".to_owned()
        } else {
            format!("EGG {:.0}%", charge * 100.)
        };
        let text = painter.layout_no_wrap(
            label,
            FontId::new(11. * scale, FontFamily::Name("Display".into())),
            colour,
        );
        painter.galley(
            centre + vec2(-text.size().x * 0.5, radius + 6. * scale),
            text,
            colour,
        );
    }
    // The heading strip: where the bird runs against where you look.
    if mounted && let Some(line) = crate::steering::heading(&s.own) {
        let look = aim.x.atan2(aim.z);
        let off = crate::steering::wrap(line - look);
        let span = 2.1_f32;
        let half = 150. * scale;
        let y = screen.bottom() - 128. * scale;
        let mid = pos2(screen.center().x, y);
        let strip = Rect::from_center_size(mid, vec2(half * 2. + 12. * scale, 14. * scale));
        HudLoad::panel(painter.ctx(), strip);
        painter.rect_filled(
            strip,
            3.,
            INK.gamma_multiply(0.55),
        );
        for k in -4..=4 {
            let x = mid.x + half * (k as f32 * 0.5) / span;
            let tall = if k == 0 { 6. } else { 3. } * scale;
            painter.line_segment(
                [pos2(x, y - tall), pos2(x, y + tall)],
                Stroke::new(
                    1.5 * scale,
                    PAPER.gamma_multiply(if k == 0 { 0.95 } else { 0.4 }),
                ),
            );
        }
        let away = off.abs() > 0.35;
        let colour = if away {
            Color32::from_rgb(255, 170, 60)
        } else {
            MINT
        };
        let x = mid.x + half * (off / span).clamp(-1., 1.);
        let tip = if off.abs() > span {
            // Behind you: an arrow at the end it lies past.
            let d = off.signum() * 7. * scale;
            vec![
                pos2(x + d, y),
                pos2(x - d * 0.4, y - 6. * scale),
                pos2(x - d * 0.4, y + 6. * scale),
            ]
        } else {
            vec![
                pos2(x, y - 7. * scale),
                pos2(x + 6. * scale, y + 5. * scale),
                pos2(x - 6. * scale, y + 5. * scale),
            ]
        };
        painter.add(egui::Shape::convex_polygon(tip, colour, Stroke::NONE));
        if away {
            let text = painter.layout_no_wrap(
                "BIRD".to_owned(),
                FontId::new(10. * scale, FontFamily::Name("Display".into())),
                colour,
            );
            painter.galley(pos2(x - text.size().x * 0.5, y + 8. * scale), text, colour);
        }
    }
    // The gadget in hand, and what Use does with it.
    let gadget = b.gadget();
    let shown = if mounted && gadget != peck_session::Gadget::None {
        // A rival in the gadget's reach: for the lasso, in front too; the
        // rod's EMP wants a crowd, two or more.
        let in_range = gadget.reach().is_some_and(|reach| {
            let near = s
                .others
                .iter()
                .filter(|r| {
                    let to = peck_session::unpack(r.xyz) - s.own.pos;
                    r.id != s.id
                        && r.hp > 0
                        && to.length() < reach
                        && (gadget != peck_session::Gadget::Lasso
                            || to.normalize_or_zero().dot(aim.normalize_or_zero()) > 0.9)
                })
                .count();
            near >= if gadget == peck_session::Gadget::Rod { 2 } else { 1 }
        });
        gadget_prompt(painter.ctx(), s.tick, (b.gadget, b.uses), in_range)
    } else {
        0.
    };
    if shown > 0. && prompt {
        let mut faded = painter.clone();
        faded.multiply_opacity(shown);
        let painter = &faded;
        let uses = if gadget.uses() > 1 {
            format!(" ×{}", b.uses)
        } else {
            String::new()
        };
        let rect = plate(
            painter,
            centre + vec2(0., 72. * scale),
            format!("{use_key}  ·  {}{uses}", gadget.name().to_uppercase()),
            14. * scale,
            gadget_colour(gadget),
            INK,
        );
        let hint = painter.layout_no_wrap(
            gadget.hint().to_owned(),
            FontId::proportional(12. * scale),
            PAPER,
        );
        let back = Rect::from_center_size(
            rect.center_bottom() + vec2(0., 4. * scale + hint.size().y * 0.5),
            hint.size() + vec2(10., 2.) * scale,
        );
        painter.rect_filled(back, 3., INK.gamma_multiply(0.7));
        painter.galley(back.center() - hint.size() * 0.5, hint, PAPER);
    }
    // The EMP: get out of the ring.
    if b.emp > 0 {
        let seconds = f32::from(b.emp) / peck_session::HZ as f32;
        let flash = (s.tick / 8) % 2 == 0;
        plate(
            painter,
            pos2(screen.center().x, screen.top() + 120. * scale),
            format!("EMP!  RIDE OUT OF THE RING  {seconds:.1}"),
            24. * scale,
            if flash {
                Color32::from_rgb(220, 40, 30)
            } else {
                Color32::from_rgb(255, 200, 40)
            },
            if flash { PAPER } else { INK },
        );
    }
    // The hot egg on your saddle.
    if b.egg > 0 {
        let seconds = f32::from(b.egg) / peck_session::HZ as f32;
        plate(
            painter,
            pos2(screen.center().x, screen.top() + 160. * scale),
            format!("HOT EGG  {seconds:.1}  ·  ride past a rival to pass it on"),
            18. * scale,
            Color32::from_rgb(255, 120, 20),
            INK,
        );
    }
    // The nearest crates, wherever they are: an arrow on the edge for those
    // behind.
    let mut crates: Vec<_> = s
        .arena
        .objects
        .iter()
        .filter(|o| o.kind == peck_session::ObjectKind::Crate)
        .collect();
    crates.sort_by(|a, b| {
        let da = (peck_session::unpack(a.xyz) - s.own.pos)
            .with_y(0.)
            .length_squared();
        let db = (peck_session::unpack(b.xyz) - s.own.pos)
            .with_y(0.)
            .length_squared();
        da.total_cmp(&db)
    });
    for o in crates.into_iter().take(crate_labels) {
        let gadget = peck_session::Gadget::from_code(o.yaw.clamp(0, 8) as u8);
        let at = peck_session::unpack(o.xyz) + glam::Vec3::Y * 3.;
        let distance = (at - s.own.pos).with_y(0.).length();
        let colour = gadget_colour(gadget);
        // Keep clear of the speed and grip panels along the bottom.
        let edge = Rect::from_min_max(
            screen.min + vec2(90., 40.) * scale,
            screen.max - vec2(90., 110.) * scale,
        );
        let point = project
            .and_then(|project| project(at))
            .filter(|pt| edge.contains(*pt));
        let text = format!("{}  {distance:.0} m", gadget.name().to_uppercase());
        HudLoad::world_label(painter, true, || match point {
            Some(point) => plate(painter, point, text, 13. * scale, colour, INK),
            None => {
                // Off screen: an arrow at the edge, pointing the way.
                let look = aim.with_y(0.).normalize_or_zero();
                let to = (at - s.own.pos).with_y(0.).normalize_or_zero();
                let right = glam::Vec3::new(look.z, 0., -look.x);
                let (x, y) = (to.dot(right), -to.dot(look));
                let size = 12. * scale;
                let galley = painter.layout_no_wrap(
                    text,
                    FontId::new(size, FontFamily::Name("Display".into())),
                    INK,
                );
                let marker = edge_marker(
                    edge,
                    vec2(x, y),
                    galley.size() + vec2(14., 6.) * (size / 15.),
                    scale,
                );
                painter.add(egui::Shape::convex_polygon(
                    marker.arrow.to_vec(),
                    colour,
                    Stroke::NONE,
                ));
                painter.rect_filled(marker.plate, 3., colour);
                painter.galley(marker.plate.center() - galley.size() * 0.5, galley, INK);
                marker.plate.union(Rect::from_points(&marker.arrow))
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round 17: an off-screen crate's arrow never covers its name, and the
    /// plate and arrow stay inside the edge, in 16 directions round the
    /// circle, for a short and a long name, at two scales.
    #[test]
    fn an_edge_markers_arrow_never_covers_its_name() {
        for scale in [1., 0.6] {
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(1280., 720.) * scale);
            let edge = Rect::from_min_max(
                screen.min + vec2(90., 40.) * scale,
                screen.max - vec2(90., 110.) * scale,
            );
            for text in [vec2(46., 12.), vec2(152., 14.)] {
                let text = text * scale;
                let plate_size = text + vec2(14., 6.) * 0.8 * scale;
                for i in 0..16 {
                    let angle = i as f32 * std::f32::consts::TAU / 16.;
                    let dir = vec2(angle.sin(), -angle.cos());
                    let m = edge_marker(edge, dir, plate_size, scale);
                    let name = Rect::from_center_size(m.plate.center(), text);
                    let arrow = Rect::from_points(&m.arrow);
                    assert!(
                        !arrow.intersects(m.plate),
                        "{i}/16 at {scale}: the arrow {arrow:?} touches the plate {:?}",
                        m.plate
                    );
                    assert!(!arrow.intersects(name), "{i}/16: the arrow covers the name");
                    for (what, r) in [("plate", m.plate), ("arrow", arrow)] {
                        assert!(
                            edge.expand(0.01).contains_rect(r),
                            "{i}/16 at {scale}: the {what} {r:?} leaves {edge:?}"
                        );
                    }
                    // The arrow points the way: its tip is further along `dir`.
                    let tip = m.arrow[0] - m.plate.center();
                    assert!(tip.normalized().dot(dir) > 0.99, "{i}/16 points {tip:?}");
                }
            }
        }
    }
}
