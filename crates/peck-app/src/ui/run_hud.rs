//! Furthest run on screen (v46): metres on the score line, your run, the
//! pecking order ladder, a rank and run over every rival, the crown marked
//! for everyone, and the final furlong.
use super::*;
use peck_session::RunView;

/// The crown's colour. Nothing else on the HUD uses it.
pub const CROWN_GOLD: Color32 = Color32::from_rgb(255, 206, 72);
const LADDER_ROWS: usize = 4;

/// Riders in pecking order: metres, then id, as the match decides it.
fn ladder(scores: &[ScoreEntry]) -> Vec<ScoreEntry> {
    let mut rows = scores.to_vec();
    rows.sort_by_key(|row| (std::cmp::Reverse(row.frags), row.id));
    rows
}

/// `id`'s place in the pecking order, from 1.
fn place(scores: &[ScoreEntry], id: u64) -> Option<u8> {
    ladder(scores)
        .iter()
        .position(|row| row.id == id)
        .map(|i| (i + 1).min(255) as u8)
}

/// The second HUD line: the final furlong, or your place and your run.
pub(super) fn status_line(scores: &[ScoreEntry], id: u64, view: &RunView) -> (String, bool) {
    let run = view.run;
    if view.furlong {
        return (
            format!("FINAL FURLONG  ·  double metres  ·  run {run} m"),
            true,
        );
    }
    let place = place(scores, id).unwrap_or(scores.len().min(255) as u8);
    let crowned = view.crown == id;
    let who = if crowned {
        "You wear the crown".to_owned()
    } else {
        format!("{} of {}", place_ordinal(place), scores.len())
    };
    (format!("{who}  ·  your run {run} m"), false)
}

/// The top of the pecking order under the score panel, with your own row
/// when you're further down. Returns the bottom edge.
pub(super) fn ladder_board(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    scores: &[ScoreEntry],
    id: u64,
    view: &RunView,
) -> f32 {
    let rows = ladder(scores);
    let own = rows.iter().position(|row| row.id == id);
    let mut shown: Vec<(usize, &ScoreEntry)> = rows.iter().enumerate().take(LADDER_ROWS).collect();
    if let Some(own) = own.filter(|&i| i >= LADDER_ROWS) {
        shown.pop();
        shown.push((own, &rows[own]));
    }
    let height = 6. + 19. * shown.len() as f32;
    let rect = p.rect(left, top, 200., height);
    p.ui.painter()
        .rect_filled(rect, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 200));
    for (line, (index, row)) in shown.into_iter().enumerate() {
        let y = top + 4. + 19. * line as f32;
        let mine = row.id == id;
        let colour = if row.id == view.crown {
            CROWN_GOLD
        } else if mine {
            MINT
        } else {
            PAPER
        };
        p.text(left + 8., y, 13., &format!("{}", index + 1), colour, mine);
        if row.id == view.crown {
            crown_glyph(
                p.ui.painter(),
                p.xy(left + 31., y + 8.),
                13. * p.scale,
                CROWN_GOLD,
            );
        }
        let name = if mine {
            "You".into()
        } else {
            race_name(scores, row.id, usize::from(row.rider))
        };
        p.text(left + 44., y, 13., &name, colour, mine);
        let metres = format!("{} m", row.frags);
        let galley = p.ui.painter().layout_no_wrap(
            metres.clone(),
            FontId::proportional(13. * p.scale),
            colour,
        );
        let width = galley.size().x / p.scale;
        p.text(left + 192. - width, y, 13., &metres, colour, mine);
    }
    top + height
}

/// A small crown: three points on a band.
pub(super) fn crown_glyph(painter: &egui::Painter, centre: Pos2, size: f32, colour: Color32) {
    let w = size * 0.5;
    let h = size * 0.38;
    let points = vec![
        centre + vec2(-w, h),
        centre + vec2(-w, -h * 0.6),
        centre + vec2(-w * 0.5, h * 0.1),
        centre + vec2(0., -h),
        centre + vec2(w * 0.5, h * 0.1),
        centre + vec2(w, -h * 0.6),
        centre + vec2(w, h),
    ];
    painter.add(egui::Shape::Path(egui::epaint::PathShape {
        points,
        closed: true,
        fill: colour,
        stroke: Stroke::new(1_f32, INK).into(),
    }));
}

/// Each rival in sight: their place and their run, over their head.
pub(super) fn overheads(
    p: &Panel<'_>,
    screen: Rect,
    s: &Snapshot,
    view: &RunView,
    scores: &[ScoreEntry],
    project: impl Fn(glam::Vec3) -> Option<Pos2>,
    viewpoint: glam::Vec3,
) {
    let scale = p.scale;
    for rival in s.others.iter().filter(|o| o.mounted && o.id != view.crown) {
        let at = peck_session::unpack(rival.xyz) + glam::Vec3::Y * 2.75;
        let Some(point) = project(at) else { continue };
        if !screen.shrink(12. * scale).contains(point)
            || s.arena.map.occluded(viewpoint, at)
            || (at - s.own.pos).length() > 60.
        {
            continue;
        }
        let rank =
            place(scores, rival.id).map_or(String::new(), |n| format!("{}  ", place_ordinal(n)));
        let painter = p.ui.painter();
        let text = painter.layout_no_wrap(
            format!("{rank}{} m", rival.run),
            FontId::proportional((12. * scale).max(10.)),
            PAPER,
        );
        let plate = Rect::from_center_size(point, text.size() + vec2(8., 3.) * scale);
        painter.rect_filled(plate, 2., INK.gamma_multiply(0.8));
        painter.galley(plate.center() - text.size() * 0.5, text, PAPER);
    }
}

/// The crown, marked for everyone through walls, or at the screen's edge.
pub(super) fn crown_marker(
    p: &Panel<'_>,
    screen: Rect,
    s: &Snapshot,
    view: &RunView,
    matrix: glam::Mat4,
    scores: &[ScoreEntry],
) {
    if view.crown == 0 || view.crown == s.id {
        return;
    }
    let at = peck_session::unpack(view.crown_at)
        + glam::Vec3::Y * if view.crown_mounted { 3.5 } else { 2.5 };
    let point = cake_hud::edge_point(p, screen, matrix, at);
    let painter = p.ui.painter();
    let size = 16. * p.scale;
    painter.circle_filled(point, size * 0.72, INK);
    painter.circle_stroke(point, size * 0.72, Stroke::new(2. * p.scale, CROWN_GOLD));
    crown_glyph(painter, point, size * 0.95, CROWN_GOLD);
    let character = scores
        .iter()
        .find(|row| row.id == view.crown)
        .map_or(0, |row| usize::from(row.rider));
    let run = s
        .others
        .iter()
        .find(|o| o.id == view.crown)
        .map(|o| format!("  ·  run {} m", o.run))
        .unwrap_or_default();
    let text = format!("{}{run}", race_name(scores, view.crown, character));
    let galley = painter.layout_no_wrap(
        text,
        FontId::proportional((12. * p.scale).max(10.)),
        CROWN_GOLD,
    );
    let plate = Rect::from_center_size(
        point - vec2(0., size * 1.35),
        galley.size() + vec2(10., 4.) * p.scale,
    );
    painter.rect_filled(plate, 2., INK.gamma_multiply(0.9));
    painter.galley(plate.center() - galley.size() * 0.5, galley, CROWN_GOLD);
}

/// The results card's Furthest run line: your longest run, furthest throw
/// and time in the saddle.
pub(super) fn result_line(view: &RunView) -> String {
    format!(
        "Longest run {} m   ·   Longest flight {} m   ·   {}:{:02} in the saddle",
        view.longest,
        view.flight,
        view.ridden / 60,
        view.ridden % 60
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: u64, metres: i16) -> ScoreEntry {
        ScoreEntry {
            id,
            frags: metres,
            rider: 0,
            team: 0,
        }
    }

    #[test]
    fn the_status_line_names_your_place_your_run_and_the_furlong() {
        let scores = [row(2, 900), row(1, 400), row(3, 100)];
        let view = RunView {
            run: 120,
            crown: 2,
            ..Default::default()
        };
        assert_eq!(
            status_line(&scores, 1, &view).0,
            "2nd of 3  ·  your run 120 m"
        );
        assert_eq!(
            status_line(&scores, 2, &view).0,
            "You wear the crown  ·  your run 120 m"
        );
        let furlong = RunView {
            furlong: true,
            ..view
        };
        let (line, urgent) = status_line(&scores, 1, &furlong);
        assert!(line.starts_with("FINAL FURLONG") && urgent);
    }

    #[test]
    fn the_ladder_ranks_by_metres_then_id() {
        let scores = [row(3, 100), row(1, 400), row(2, 400)];
        let order: Vec<u64> = ladder(&scores).iter().map(|r| r.id).collect();
        assert_eq!(order, [1, 2, 3]);
        assert_eq!(place(&scores, 3), Some(3));
    }

    #[test]
    fn the_results_line_reads_runs_flights_and_saddle_time() {
        let view = RunView {
            longest: 640,
            flight: 22,
            ridden: 252,
            ..Default::default()
        };
        assert_eq!(
            result_line(&view),
            "Longest run 640 m   ·   Longest flight 22 m   ·   4:12 in the saddle"
        );
    }
}
