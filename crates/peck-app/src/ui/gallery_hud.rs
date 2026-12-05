//! The Gallop Gallery's HUD: the run's clock, section and hits while
//! riding, and after the gate a results card that sets this run against
//! every steering setup ridden so far.
use super::*;
use crate::gallery_runs::summaries;
use peck_session::GalleryView;
use peck_session::gallery::course;

const BACKING: Color32 = Color32::from_rgba_premultiplied(20, 30, 35, 224);
const CARD: Color32 = Color32::from_rgb(20, 30, 35);
const GOOD: Color32 = Color32::from_rgb(110, 214, 150);
const FAIR: Color32 = Color32::from_rgb(240, 190, 80);
const POOR: Color32 = Color32::from_rgb(222, 96, 80);

fn setup_label(m: &Menu<'_>) -> String {
    format!(
        "{} · drift {}",
        m.settings.steering.label(),
        m.settings.drift.label().to_lowercase()
    )
}

/// The panel in the top left while riding.
pub(super) fn status(p: &Panel<'_>, g: &GalleryView, m: &Menu<'_>) {
    let painter = p.ui.painter();
    painter.rect_filled(p.rect(20., 17., 360., 104.), 2., BACKING);
    p.text(
        32.,
        23.,
        14.,
        &format!("GALLOP GALLERY  /  {}", setup_label(m).to_uppercase()),
        MINT,
        false,
    );
    let retry = m.settings.key(9);
    let (headline, detail) = match (g.started, g.finished) {
        (None, _) => (
            "RIDE TO THE GATE".to_owned(),
            format!("The clock starts under the gantry  ·  {retry} restarts"),
        ),
        (Some(_), None) => {
            let section = g.section();
            let name = course::SECTIONS
                .get(usize::from(section.max(1) - 1))
                .copied()
                .unwrap_or("");
            (
                format!("{:>5.1} s   {section} {}", g.elapsed(), name.to_uppercase()),
                format!(
                    "Hits {} of {}  ·  bumps {}  ·  {retry} restarts",
                    g.stats.hits,
                    g.stats.hits + g.stats.missed,
                    g.stats.bumps
                ),
            )
        }
        (Some(_), Some(_)) => (
            format!("FINISHED  {:.2} s", g.elapsed()),
            format!("{retry} rides again"),
        ),
    };
    p.text(31., 41., 25., &headline, PAPER, true);
    p.text(32., 74., 14., &detail, PAPER, false);
    // Progress over the two laps.
    let along = (g.best / GalleryView::length()).clamp(0., 1.);
    let bar = p.rect(32., 100., 336., 8.);
    painter.rect_filled(bar, 2., Color32::from_gray(60));
    let mut done = bar;
    done.set_width(bar.width() * along);
    painter.rect_filled(done, 2., MINT);
    // The lap halfway mark.
    let half = bar.left() + bar.width() * 0.5;
    painter.line_segment(
        [
            Pos2::new(half, bar.top() - 2.),
            Pos2::new(half, bar.bottom() + 2.),
        ],
        egui::Stroke::new(1.5_f32, PAPER),
    );
}

fn ratio_colour(hits: u8, targets: u8) -> Color32 {
    if targets == 0 {
        return Color32::from_gray(80);
    }
    let r = f32::from(hits) / f32::from(targets);
    if r >= 0.99 {
        GOOD
    } else if r >= 0.5 {
        FAIR
    } else {
        POOR
    }
}

/// The card after the finish: this run, its sections and every setup.
pub(super) fn results(p: &Panel<'_>, screen: Rect, scale: f32, g: &GalleryView, m: &Menu<'_>) {
    let w = screen.width() / scale;
    let x = (w * 0.5 - 330.).max(10.);
    let y = 136.;
    let painter = p.ui.painter();
    painter.rect_filled(p.rect(x, y, 660., 420.), 4., CARD);
    let s = g.stats;
    p.text(
        x + 20.,
        y + 14.,
        15.,
        &setup_label(m).to_uppercase(),
        MINT,
        false,
    );
    p.text(
        x + 20.,
        y + 34.,
        30.,
        &format!("{} POINTS   {:.2} s", g.score(), g.elapsed()),
        PAPER,
        true,
    );
    let lines = [
        format!(
            "Hits {} of {}   ·   {:.2} s pop-up to hit   ·   {:.1} m/s average",
            s.hits,
            s.hits + s.missed,
            s.time_to_hit(),
            s.average_speed()
        ),
        format!(
            "Below a trot {:.1} s   ·   galloping {:.1} s   ·   off the track {:.1} s   ·   {:.1} m off the line   ·   bumps {}",
            s.slow_ticks as f32 / 60.,
            s.fast_ticks as f32 / 60.,
            s.off_ticks as f32 / 60.,
            s.line_error_m(),
            s.bumps
        ),
    ];
    for (i, line) in lines.iter().enumerate() {
        p.text(x + 20., y + 76. + i as f32 * 20., 14., line, PAPER, false);
    }
    // Hits by section.
    let cell = 620. / 12.;
    for i in 0..12 {
        let r = p.rect(x + 20. + i as f32 * cell, y + 124., cell - 4., 30.);
        painter.rect_filled(r, 2., ratio_colour(s.section_hits[i], s.section_targets[i]));
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            format!("{} {}/{}", i + 1, s.section_hits[i], s.section_targets[i]),
            FontId::proportional(11. * scale),
            INK,
        );
    }
    // Every setup ridden: the median of its last five runs.
    let columns = [
        (0., "Setup (median of last 5)"),
        (270., "Runs"),
        (315., "Score"),
        (375., "Best"),
        (430., "Time"),
        (490., "Hits"),
        (540., "To hit"),
        (595., "Bumps"),
    ];
    let top = y + 170.;
    for (cx, label) in columns {
        p.text(x + 20. + cx, top, 12., label, MINT, false);
    }
    let current = (m.settings.steering, m.settings.drift);
    for (row, sum) in summaries(&m.settings.gallery_runs)
        .iter()
        .take(9)
        .enumerate()
    {
        let ry = top + 20. + row as f32 * 21.;
        let mine = (sum.scheme, sum.drift) == current;
        if mine {
            painter.rect_filled(
                p.rect(x + 14., ry - 2., 632., 20.),
                2.,
                MINT.gamma_multiply(0.18),
            );
        }
        let cells = [
            format!("{} · {}", sum.scheme.label(), sum.drift.label()),
            sum.runs.to_string(),
            sum.median_score.to_string(),
            sum.best_score.to_string(),
            format!("{:.1}", sum.median_seconds),
            format!("{:.0}", sum.median_hits),
            format!("{:.2}", sum.median_time_to_hit),
            format!("{:.0}", sum.median_bumps),
        ];
        for ((cx, _), text) in columns.iter().zip(cells) {
            p.text(x + 20. + cx, ry, 13., &text, PAPER, false);
        }
    }
    p.text(
        x + 20.,
        y + 392.,
        14.,
        &format!(
            "{} rides again  ·  Esc to change steering  ·  every run is saved to gallery-runs.csv",
            m.settings.key(9)
        ),
        MINT,
        false,
    );
}
