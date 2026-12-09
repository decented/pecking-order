//! The practice courses' HUD: the run's clock, section and hits while
//! riding, the Gorge Run's rockfall warnings, and after the finish a
//! results card that sets this run against every steering setup ridden on
//! the same course.
use super::*;
use crate::gallery_runs::summaries;
use peck_session::BEAM_SPEED;
use peck_session::gallery::{
    BoulderState, Drill, FALL_TICKS, FUSE_HITS, GateState, Medal, Pair, RunTwist, TargetKind,
    charge_speed,
};
use peck_session::{ArenaId, EGG_FULL, GalleryView, TargetState};

const BACKING: Color32 = Color32::from_rgba_premultiplied(20, 30, 35, 224);
const CARD: Color32 = Color32::from_rgb(20, 30, 35);
const GOOD: Color32 = Color32::from_rgb(110, 214, 150);
const FAIR: Color32 = Color32::from_rgb(240, 190, 80);
const POOR: Color32 = Color32::from_rgb(222, 96, 80);
const STONE: Color32 = Color32::from_rgb(196, 122, 86);

fn setup_label(m: &Menu<'_>) -> String {
    format!(
        "{} · drift {}",
        m.settings.steering.label(),
        m.settings.drift.label().to_lowercase()
    )
}

/// The course, its level and any twist.
fn course_title(g: &GalleryView) -> String {
    let mut title = format!(
        "{} {}",
        course_name(g),
        g.setup.level.label().to_uppercase()
    );
    if g.setup.twist != RunTwist::None {
        title += &format!(" · {}", g.setup.twist.label().to_uppercase());
    }
    title
}

fn course_name(g: &GalleryView) -> &'static str {
    match g.map {
        ArenaId::GorgeRun => "GORGE RUN",
        ArenaId::Narrows => "THE NARROWS",
        _ => "GALLOP GALLERY",
    }
}

/// The panel in the top left while riding, and the Gorge Run's rockfall
/// banner.
pub(super) fn status(p: &Panel<'_>, g: &GalleryView, s: &Snapshot, m: &Menu<'_>) {
    let painter = p.ui.painter();
    let l = g.layout();
    painter.rect_filled(p.rect(20., 17., 360., 104.), 2., BACKING);
    p.text(
        32.,
        23.,
        14.,
        &if m.ghost.daily.is_some() {
            // The daily title is long enough on its own.
            daily_title(g, m)
        } else {
            format!(
                "{}  /  {}",
                daily_title(g, m),
                setup_label(m).to_uppercase()
            )
        },
        MINT,
        false,
    );
    let retry = m.settings.key(9);
    let gorge = !l.boulders.is_empty();
    let (headline, detail) = match (g.started, g.finished) {
        (None, _) if gorge => (
            "DROP IN".to_owned(),
            match g.setup.twist {
                RunTwist::None => format!("Rockfalls only break at a gallop  ·  {retry} restarts"),
                RunTwist::EggsOnly => "Eggs only: the laser scores nothing".to_owned(),
                RunTwist::OneShot => "One shot: a weak egg and the rocks win".to_owned(),
                RunTwist::Glass => "Glass bird: one bump and it's over".to_owned(),
            },
        ),
        (None, _) => (
            "RIDE TO THE GATE".to_owned(),
            format!("The clock starts under the gantry  ·  {retry} restarts"),
        ),
        (Some(_), None) => {
            let section = g.section();
            let name = l
                .sections
                .get(usize::from(section.max(1) - 1))
                .copied()
                .unwrap_or("");
            let smashed = g
                .boulders
                .iter()
                .filter(|b| matches!(b, BoulderState::Smashed { .. }))
                .count();
            let rocks = if gorge {
                format!("  ·  rockfalls {smashed} of {}", l.boulders.len())
            } else {
                String::new()
            };
            (
                format!("{:>5.1} s   {section} {}", g.elapsed(), name.to_uppercase()),
                format!(
                    "Hits {} of {}{rocks}  ·  bumps {}  ·  {retry} restarts",
                    g.stats.hits,
                    g.stats.hits + g.stats.missed,
                    g.stats.bumps
                ),
            )
        }
        (Some(_), Some(_)) if g.blocked_by.is_some() => {
            ("BLOCKED".to_owned(), format!("{retry} rides again"))
        }
        (Some(_), Some(_)) if g.caught => (
            "CAUGHT".to_owned(),
            format!("The dust storm  ·  {retry} rides again"),
        ),
        (Some(_), Some(_)) if g.shattered => (
            "SHATTERED".to_owned(),
            format!("Glass bird  ·  {retry} rides again"),
        ),
        (Some(_), Some(_)) if gorge => (
            format!("CLEARED  {:.1} s", g.elapsed()),
            format!("{retry} rides again"),
        ),
        (Some(_), Some(_)) => (
            format!("FINISHED  {:.2} s", g.elapsed()),
            format!("{retry} rides again"),
        ),
    };
    p.text(31., 41., 25., &headline, PAPER, true);
    p.text(32., 74., 14., &detail, PAPER, false);
    // Progress down the course.
    let along = (g.best / g.length()).clamp(0., 1.);
    let bar = p.rect(32., 100., 336., 8.);
    painter.rect_filled(bar, 2., Color32::from_gray(60));
    let mut done = bar;
    done.set_width(bar.width() * along);
    painter.rect_filled(done, 2., MINT);
    if l.closed() {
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
    // The rockfalls along the bar: stone standing, mint broken.
    for (b, state) in l.boulders.iter().zip(&g.boulders) {
        let x = bar.left() + bar.width() * (b.along / g.length()).clamp(0., 1.);
        let colour = match state {
            BoulderState::Smashed { .. } => MINT,
            BoulderState::Blocked { .. } => POOR,
            _ => STONE,
        };
        painter.circle_filled(Pos2::new(x, bar.center().y), 5., colour);
    }
    if g.shared() {
        standings(p, g);
    } else if let Some(behind) = m.ghost.behind.filter(|_| g.finished.is_none()) {
        ghost_line(p, behind, m.ghost.best, m.ghost.rival.as_deref());
    }
    if g.finished.is_none() && !rockfall_banner(p, g, s, m) {
        course_banner(p, g, s);
    }
}

/// The course's title, as the daily gorge when it is that.
fn daily_title(g: &GalleryView, m: &Menu<'_>) -> String {
    match m.ghost.daily {
        Some(day) => format!(
            "DAILY {} · {}",
            crate::ghost::day_label(day).to_uppercase(),
            course_title(g)
        ),
        None => course_title(g),
    }
}

/// How you're doing against the ghost of your best run here.
fn ghost_line(p: &Panel<'_>, behind: f32, best: Option<i32>, rival: Option<&str>) {
    let painter = p.ui.painter();
    painter.rect_filled(p.rect(20., 125., 360., 30.), 2., BACKING);
    let (gap, colour) = if behind <= 0. {
        (format!("{:.1} s AHEAD", -behind), MINT)
    } else {
        (format!("{behind:.1} s BEHIND"), ORANGE)
    };
    // A friend's ghost on the daily gorge goes by their name.
    let who = rival.map_or("GHOST".to_owned(), |name| {
        let name: String = name.chars().take(12).collect();
        name.to_uppercase()
    });
    p.text(32., 131., 16., &format!("{who}  {gap}"), colour, true);
    if let Some(best) = best {
        p.text(230., 133., 13., &format!("its score {best}"), PAPER, false);
    }
}

/// Riders sharing the course: the team's score in co-op, everyone's in
/// versus, whose targets are whose, and the slipstream.
fn standings(p: &Panel<'_>, g: &GalleryView) {
    let painter = p.ui.painter();
    painter.rect_filled(p.rect(20., 125., 360., 52.), 2., BACKING);
    let you = usize::from(g.you);
    // As the flags in `fairground` are coloured.
    let mine = ["ORANGE", "TEAL", "PURPLE", "YELLOW"][you % 4];
    let line = match g.setup.pair {
        Pair::Coop => format!("CO-OP  ·  TEAM {}", g.score()),
        Pair::Versus => g
            .riders
            .iter()
            .enumerate()
            .map(|(i, r)| format!("P{} {}", i + 1, r.score))
            .collect::<Vec<_>>()
            .join("   "),
    };
    p.text(32., 130., 18., &line, PAPER, true);
    let note = match g.setup.pair {
        Pair::Coop => format!("Yours fly {mine} flags: only you can drop them"),
        Pair::Versus => format!("Yours fly {mine}  ·  shoot a rival's first for +50"),
    };
    let note = if g.drafting {
        format!("SLIPSTREAM  ·  {note}")
    } else {
        note
    };
    p.text(
        32.,
        154.,
        13.,
        &note,
        if g.drafting { MINT } else { PAPER },
        false,
    );
}

/// A banner above the sight.
fn banner(p: &Panel<'_>, title: &str, colour: Color32, line: &str, line_colour: Color32) {
    let w = p.ui.max_rect().width() / p.scale;
    let x = w * 0.5 - 250.;
    let y = 150.;
    p.ui.painter()
        .rect_filled(p.rect(x, y, 500., 60.), 3., BACKING);
    p.text(x + 14., y + 6., 22., title, colour, true);
    p.text(x + 14., y + 36., 15., line, line_colour, false);
}

/// When no rockfall is up: a crash, a prospector hit, a gate just ridden or
/// coming, or mud ahead.
fn course_banner(p: &Panel<'_>, g: &GalleryView, s: &Snapshot) {
    let l = g.layout();
    let recent = |at: u32, ticks: u32| g.tick.saturating_sub(at) < ticks;
    if let Some(at) = g.stung_at
        && recent(at, 90)
    {
        banner(p, "HIT  -75", POOR, "A fed's shot shoved the bird", PAPER);
        return;
    }
    if !g.shots.is_empty() {
        banner(
            p,
            "INCOMING",
            POOR,
            "Slide under it or hop over it, or steer out of its line",
            PAPER,
        );
        return;
    }
    if let (Some(at), Some(c)) = (g.chase_at, l.chase)
        && at < c.to
    {
        let gap = g.along - at;
        banner(
            p,
            &format!("DUST STORM  {gap:.0} m BEHIND"),
            if gap < 15. { POOR } else { FAIR },
            &format!(
                "Keep galloping: it rolls at about {:.0} m/s until the rockfall",
                c.speed_on(g.setup.level)
            ),
            PAPER,
        );
        return;
    }
    for (index, (t, state)) in l.targets.iter().zip(&g.targets).enumerate() {
        if t.kind == TargetKind::Fuse && matches!(state, TargetState::Up { .. }) {
            let burn = g.burns.get(index).copied().unwrap_or(0);
            let line = if s.own.speed() < BEAM_SPEED {
                format!(
                    "Only a held beam lights it: gallop past {BEAM_SPEED:.0} m/s and hold on it"
                )
            } else {
                format!(
                    "Hold the beam on it: {}%",
                    u32::from(burn) * 100 / u32::from(FUSE_HITS)
                )
            };
            banner(p, "FUSE", FAIR, &line, PAPER);
            return;
        }
    }
    if let Some(at) = g.crashed_at
        && recent(at, 120)
    {
        banner(
            p,
            "CRASH  -150",
            POOR,
            "Too fast into the rock: the bird stumbled and the egg lost its charge",
            PAPER,
        );
        return;
    }
    let shot_innocent = l.targets.iter().zip(&g.targets).any(|(t, state)| {
        t.kind.innocent() && matches!(state, TargetState::Hit { at, .. } if recent(*at, 120))
    });
    if shot_innocent {
        banner(
            p,
            "PROSPECTOR HIT  -200",
            POOR,
            "Blue overalls, white beard: hold your fire",
            PAPER,
        );
        return;
    }
    for (gate, state) in l.gates.iter().zip(&g.gates) {
        match *state {
            GateState::Made { at, tenths } if recent(at, 100) => {
                banner(
                    p,
                    "GATE MADE  +150",
                    GOOD,
                    &format!(
                        "{:.1} m/s through it: it asked {:.0}",
                        f32::from(tenths) / 10.,
                        g.setup.gate_speed(gate)
                    ),
                    PAPER,
                );
                return;
            }
            GateState::Slow { at, tenths } if recent(at, 150) => {
                banner(
                    p,
                    "GATE MISSED: TOO SLOW",
                    POOR,
                    &format!(
                        "{:.1} m/s through it: it asks {:.0}. Carry speed out of the corner",
                        f32::from(tenths) / 10.,
                        g.setup.gate_speed(gate)
                    ),
                    PAPER,
                );
                return;
            }
            GateState::Waiting if (0. ..70.).contains(&(gate.along - g.along)) => {
                let speed = s.own.speed();
                banner(
                    p,
                    &format!("SPEED GATE  {:.0} m", gate.along - g.along),
                    FAIR,
                    &format!(
                        "Through it at {:.0} m/s or faster  ·  you: {speed:.1}",
                        g.setup.gate_speed(gate)
                    ),
                    if speed >= g.setup.gate_speed(gate) {
                        GOOD
                    } else {
                        PAPER
                    },
                );
                return;
            }
            _ => {}
        }
    }
    for m in l.mud {
        let ahead = m[0] - g.along;
        if (-(m[1] - m[0])..60.).contains(&ahead) {
            let line = if ahead > 0. {
                format!("{ahead:.0} m: hit it at a gallop or bog down below a trot")
            } else {
                "Keep forward: it drags at the bird".to_owned()
            };
            banner(p, "MUD", FAIR, &line, PAPER);
            return;
        }
    }
}

/// Above the sight while a rockfall stands ahead: how far, what it takes,
/// and the egg in hand; and after a weak egg, by how much it fell short.
fn rockfall_banner(p: &Panel<'_>, g: &GalleryView, s: &Snapshot, m: &Menu<'_>) -> bool {
    let Some((_, b, state)) = g.next_boulder() else {
        return false;
    };
    let BoulderState::Down {
        since,
        weak_at,
        weak_charge,
    } = state
    else {
        return false;
    };
    let ahead = b.along - g.along;
    if ahead > 140. {
        return false;
    }
    let w = p.ui.max_rect().width() / p.scale;
    let painter = p.ui.painter();
    let landed = g.tick >= since + FALL_TICKS;
    let needed = g.egg_need(b);
    let need = charge_speed(needed);
    let egg_in_hand = s.own.kit.handheld() == Weapon::Egg;
    let charge = s.own.kit.charge;
    let (title, colour) = if !landed {
        ("ROCKFALL!".to_owned(), POOR)
    } else {
        (format!("ROCKFALL  {ahead:.0} m"), FAIR)
    };
    let weak = weak_at != 0 && g.tick.saturating_sub(weak_at) < 150;
    let line = if weak {
        format!(
            "TOO SLOW: that egg was {}%, about {:.0} m/s. It needs {}%, {:.0} m/s",
            u32::from(weak_charge) * 100 / u32::from(EGG_FULL),
            charge_speed(weak_charge),
            u32::from(needed) * 100 / u32::from(EGG_FULL),
            need
        )
    } else if !egg_in_hand {
        format!(
            "Take the egg ({}) and gallop at {need:.0} m/s to charge it",
            m.settings.key(13)
        )
    } else if charge >= needed {
        "FULL CHARGE: let it fly".to_owned()
    } else {
        format!(
            "Egg {}%: gallop at {need:.0} m/s to fill it",
            u32::from(charge) * 100 / u32::from(EGG_FULL)
        )
    };
    let x = w * 0.5 - 250.;
    let y = 150.;
    painter.rect_filled(p.rect(x, y, 500., 60.), 3., BACKING);
    p.text(x + 14., y + 6., 22., &title, colour, true);
    p.text(
        x + 14.,
        y + 36.,
        15.,
        &line,
        if weak { POOR } else { PAPER },
        false,
    );
    if egg_in_hand {
        // The egg's charge against what this rockfall takes.
        let bar = p.rect(x + 300., y + 14., 186., 10.);
        painter.rect_filled(bar, 2., Color32::from_gray(60));
        let mut done = bar;
        done.set_width(bar.width() * f32::from(charge) / f32::from(EGG_FULL));
        painter.rect_filled(done, 2., if charge >= needed { GOOD } else { FAIR });
        let mark = bar.left() + bar.width() * f32::from(needed) / f32::from(EGG_FULL);
        painter.line_segment(
            [
                Pos2::new(mark - 1., bar.top() - 3.),
                Pos2::new(mark - 1., bar.bottom() + 3.),
            ],
            egui::Stroke::new(2_f32, PAPER),
        );
    }
    true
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

fn medal_colour(medal: Medal) -> Color32 {
    match medal {
        Medal::Bronze => Color32::from_rgb(205, 127, 70),
        Medal::Silver => Color32::from_rgb(200, 206, 212),
        Medal::Gold => Color32::from_rgb(255, 205, 70),
    }
}

/// The card after the finish: this run, its sections and every setup.
pub(super) fn results(p: &Panel<'_>, screen: Rect, scale: f32, g: &GalleryView, m: &Menu<'_>) {
    let w = screen.width() / scale;
    let width = 680.;
    // The run's XP card rides beside the results when there is room, and
    // below them, the results lifted, when there is not.
    let award = m.award.filter(|r| r.course.is_some());
    let gap = 12.;
    let beside = w >= width + gap + progress::CARD_WIDTH + 12.;
    let (x, y) = match award {
        Some(_) if beside => (
            ((w - width - gap - progress::CARD_WIDTH) * 0.5).max(6.),
            112.,
        ),
        Some(_) => ((w * 0.5 - width * 0.5).max(10.), 24.),
        None => ((w * 0.5 - width * 0.5).max(10.), 112.),
    };
    if let Some(report) = award {
        let h = screen.height() / scale;
        let (left, top) = if beside {
            (x + width + gap, y)
        } else {
            ((w - progress::CARD_WIDTH) * 0.5, y + 470. + 8.)
        };
        progress::xp_card(
            p,
            left,
            top,
            h - 10. - top,
            report,
            &m.settings.progress,
            m.xp_seconds,
            m.settings.accessibility.reduce_motion,
        );
    }
    let painter = p.ui.painter();
    let l = g.layout();
    painter.rect_filled(p.rect(x, y, width, 470.), 4., CARD);
    let s = g.stats;
    p.text(
        x + 22.,
        y + 16.,
        15.,
        &format!(
            "{}  /  {}",
            daily_title(g, m),
            setup_label(m).to_uppercase()
        ),
        MINT,
        false,
    );
    let headline = match g.blocked_by {
        Some(i) => format!("BLOCKED AT ROCKFALL {}", i + 1),
        None if g.shattered => "SHATTERED".to_owned(),
        None if g.caught => "CAUGHT BY THE STORM".to_owned(),
        None => "CLEARED".to_owned(),
    };
    p.text(
        x + 22.,
        y + 36.,
        40.,
        &headline,
        if g.cleared() { PAPER } else { POOR },
        true,
    );
    // The medal, as a badge on the right.
    if let Some(medal) = g.medal() {
        let centre = p.xy(x + width - 62., y + 58.);
        painter.circle_filled(centre, 38. * scale, medal_colour(medal));
        painter.circle_stroke(
            centre,
            31. * scale,
            Stroke::new(2. * scale, INK.gamma_multiply(0.5)),
        );
        painter.text(
            centre,
            Align2::CENTER_CENTER,
            medal.label(),
            FontId::new(17. * scale, FontFamily::Name("Display".into())),
            INK,
        );
    }
    // Four tiles: score, time, hits and momentum.
    let momentum = Medal::momentum(s.momentum());
    let tiles = [
        ("POINTS", g.score().to_string(), PAPER),
        ("TIME", format!("{:.1} s", g.elapsed()), PAPER),
        (
            "HITS",
            format!("{} / {}", s.hits, s.hits + s.missed),
            ratio_colour(s.hits.min(255) as u8, (s.hits + s.missed).min(255) as u8),
        ),
        (
            "MOMENTUM",
            format!("{:.0}%", s.momentum() * 100.),
            momentum.map_or(PAPER, medal_colour),
        ),
    ];
    let tile_w = (width - 44. - 3. * 10.) / 4.;
    for (i, (label, value, colour)) in tiles.into_iter().enumerate() {
        let tx = x + 22. + i as f32 * (tile_w + 10.);
        painter.rect_filled(
            p.rect(tx, y + 104., tile_w, 66.),
            3.,
            Color32::from_rgb(33, 46, 52),
        );
        p.text(tx + 12., y + 110., 12., label, MINT, true);
        p.text(tx + 12., y + 126., 32., &value, colour, true);
    }
    // The rest in one line.
    let mut parts = Vec::new();
    if !l.boulders.is_empty() {
        parts.push(format!("rockfalls {} of {}", s.smashed, l.boulders.len()));
        if s.weak > 0 {
            parts.push(format!("eggs too slow {}", s.weak));
        }
    }
    if !l.gates.is_empty() {
        parts.push(format!("speed gates {} of {}", s.gates_made, l.gates.len()));
    }
    parts.push(format!("{:.1} m/s average", s.average_speed()));
    parts.push(format!("{:.2} s to hit", s.time_to_hit()));
    parts.push(format!("bumps {}", s.bumps));
    if s.crashes > 0 {
        parts.push(format!("crashes {}", s.crashes));
    }
    if s.shots > 0 {
        parts.push(format!("shot {} of {}", s.shot_hits, s.shots));
    }
    let fuses = l
        .targets
        .iter()
        .filter(|t| t.kind == TargetKind::Fuse)
        .count();
    if fuses > 0 {
        parts.push(format!("fuses {} of {fuses}", s.fuses));
    }
    if s.innocents > 0 {
        parts.push(format!("prospectors hit {}", s.innocents));
    }
    let detail = painter.layout(
        parts.join("   ·   "),
        FontId::proportional(14. * scale),
        PAPER,
        (width - 44.) * scale,
    );
    painter.galley(p.xy(x + 22., y + 180.), detail, PAPER);
    // Hits by skill.
    p.text(x + 22., y + 222., 12., "SKILLS", MINT, true);
    let mut dx = x + 22.;
    let skill_w = (width - 44. - 3. * 8.) / 4.;
    for (i, drill) in Drill::ALL.into_iter().enumerate() {
        let (hits, targets) = (s.drill_hits[i], s.drill_targets[i]);
        let r = p.rect(dx, y + 238., skill_w, 26.);
        painter.rect_filled(r, 2., ratio_colour(hits, targets).gamma_multiply(0.85));
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            if targets == 0 {
                format!("{}  —", drill.label())
            } else {
                format!("{}  {hits}/{targets}", drill.label())
            },
            FontId::proportional(13. * scale),
            INK,
        );
        dx += skill_w + 8.;
    }
    // Hits by section.
    p.text(x + 22., y + 274., 12., "SECTION BY SECTION", MINT, true);
    let cell = (width - 44.) / 12.;
    for i in 0..12 {
        let r = p.rect(x + 22. + i as f32 * cell, y + 290., cell - 4., 26.);
        painter.rect_filled(r, 2., ratio_colour(s.section_hits[i], s.section_targets[i]));
        painter.text(
            r.center(),
            Align2::CENTER_CENTER,
            format!("{}/{}", s.section_hits[i], s.section_targets[i]),
            FontId::proportional(12. * scale),
            INK,
        );
    }
    // Every steering setup ridden here: the median of its last five runs.
    let columns = [
        (0., "YOUR STEERING SETUPS  (median of last 5 runs)"),
        (330., "Runs"),
        (380., "Score"),
        (440., "Best"),
        (495., "Time"),
        (545., "Hits"),
        (590., "Bumps"),
    ];
    let top = y + 328.;
    for (cx, label) in columns {
        p.text(x + 22. + cx, top, 12., label, MINT, cx == 0.);
    }
    let current = (m.settings.steering, m.settings.drift);
    for (row, sum) in summaries(&m.settings.gallery_runs, g.map, g.setup)
        .iter()
        .take(3)
        .enumerate()
    {
        let ry = top + 20. + row as f32 * 20.;
        let mine = (sum.scheme, sum.drift) == current;
        if mine {
            painter.rect_filled(
                p.rect(x + 16., ry - 2., width - 32., 19.),
                2.,
                MINT.gamma_multiply(0.18),
            );
        }
        let cells = [
            format!("{}  ·  drift {}", sum.scheme.label(), sum.drift.label()),
            sum.runs.to_string(),
            sum.median_score.to_string(),
            sum.best_score.to_string(),
            format!("{:.1}", sum.median_seconds),
            format!("{:.0}", sum.median_hits),
            format!("{:.0}", sum.median_bumps),
        ];
        for ((cx, _), text) in columns.iter().zip(cells) {
            p.text(x + 22. + cx, ry, 13., &text, PAPER, false);
        }
    }
    // Your best here and the ghost.
    let foot = y + 412.;
    painter.line_segment(
        [p.xy(x + 22., foot - 6.), p.xy(x + width - 22., foot - 6.)],
        Stroke::new(scale, Color32::from_rgb(60, 76, 82)),
    );
    let key = crate::gallery_runs::medal_key(g);
    let mut notes = Vec::new();
    if let Some(best) = m.settings.course_medals.get(&key) {
        notes.push((
            format!("Best on {}: {}", g.setup.level.label(), best.label()),
            MINT,
        ));
    }
    if !g.shared() {
        if m.ghost.beaten {
            notes.push(("New ghost: it rides with you next time".to_owned(), MINT));
        } else if let (Some(best), Some(name)) = (m.ghost.best, m.ghost.rival.as_deref()) {
            notes.push((format!("{name}'s ghost: {best} points"), PAPER));
        } else if let Some(best) = m.ghost.best {
            notes.push((format!("Ghost to beat: {best} points"), PAPER));
        }
    }
    let mut nx = x + 22.;
    for (text, colour) in notes {
        p.text(nx, foot, 14., &text, colour, false);
        nx += 230.;
    }
    let (again, menu) = if m.settings.controller_active {
        ("View", "Start")
    } else {
        (m.settings.key(9), "Esc")
    };
    p.text(
        x + 22.,
        foot + 24.,
        17.,
        &format!("{again}  ride again        {menu}  change the setup or leave"),
        PAPER,
        true,
    );
}
