//! King of the Cake on screen: the score race, the hold meter, the cake and
//! carrier marker (seen through walls), the minimap icon, the cake feed,
//! standings by cake points and the result card.
use super::*;
use peck_session::{CakeEventKind, CakeView, HZ};

/// The cake's colour on screen. No team, weapon or pickup uses it.
pub const CAKE_PINK: Color32 = Color32::from_rgb(255, 104, 178);
/// Cake feed lines stay up this long.
const CAKE_FEED_TICKS: u32 = 5 * 60;
/// One line for the mode selector.

/// Cake points (whole seconds held) for `id`.
fn points(cake: &CakeView, id: u64) -> u32 {
    cake.points(id)
}

/// Riders sorted for a cake table: held ticks, then frags, then id.
fn ranked(scores: &[ScoreEntry], cake: &CakeView) -> Vec<ScoreEntry> {
    let mut rows = scores.to_vec();
    rows.sort_by_key(|row| {
        (
            std::cmp::Reverse(cake.held_by(row.id)),
            std::cmp::Reverse(row.frags),
            row.id,
        )
    });
    rows
}

/// The leader other than `id`, and their held ticks.
fn rival_leader(scores: &[ScoreEntry], cake: &CakeView, id: u64) -> Option<(ScoreEntry, u32)> {
    ranked(scores, cake)
        .into_iter()
        .find(|row| row.id != id)
        .map(|row| (row, cake.held_by(row.id)))
}

/// The race line under the score: who leads, by how much, or who holds it.
fn race_line(scores: &[ScoreEntry], cake: &CakeView, id: u64) -> (String, bool) {
    let own = cake.held_by(id);
    let Some((rival, theirs)) = rival_leader(scores, cake, id) else {
        return ("Waiting for a rival".into(), false);
    };
    let name = race_name(scores, rival.id, usize::from(rival.rider));
    let (mine, best) = (own / HZ, theirs / HZ);
    let point = mine.max(best) + 10 >= cake.target_points();
    let line = match mine.cmp(&best) {
        _ if mine == 0 && best == 0 => "Nobody has scored yet".into(),
        std::cmp::Ordering::Greater => format!("You lead {name} by {}", mine - best),
        std::cmp::Ordering::Equal => format!("Level with {name} on {mine}"),
        std::cmp::Ordering::Less => format!("{name} leads on {best}"),
    };
    (line, point)
}

/// The score race in the status panel: your points out of the target, the clock,
/// who leads, and a hold meter with the leader's mark on it.
pub(super) fn status(
    p: &Panel<'_>,
    s: &Snapshot,
    cake: &CakeView,
    scores: &[ScoreEntry],
    seconds: u32,
    closing: bool,
) {
    let own = cake.held_by(s.id);
    let holding = cake.carrier == Some(s.id);
    p.text(
        31.,
        39.,
        27.,
        &format!("{} / {}", own / HZ, cake.target_points()),
        if holding { CAKE_PINK } else { PAPER },
        true,
    );
    p.text(
        200.,
        39.,
        27.,
        &format!("{}:{:02}", seconds / 60, seconds % 60),
        if closing { ORANGE } else { PAPER },
        true,
    );
    let (line, point) = race_line(scores, cake, s.id);
    p.text(
        32.,
        72.,
        15.,
        &line,
        if point { ORANGE } else { PAPER },
        point,
    );
    // The hold meter: your share of the target, the leader's mark, and
    // while you hold the cake the second filling towards your next point.
    let track = p.rect(32., 98., 246., 7.);
    let painter = p.ui.painter();
    painter.rect_filled(track, 1., Color32::from_gray(84));
    let fraction = |ticks: u32| (ticks as f32 / cake.target.max(1) as f32).clamp(0., 1.);
    let fill = Rect::from_min_size(
        track.min,
        vec2(track.width() * fraction(own), track.height()),
    );
    painter.rect_filled(fill, 1., if holding { CAKE_PINK } else { MINT });
    if holding {
        let second = (own % HZ) as f32 / HZ as f32;
        let next = Rect::from_min_size(
            pos2(fill.right(), track.top()),
            vec2(
                track.width() / cake.target_points().max(1) as f32 * second,
                track.height(),
            ),
        );
        painter.rect_filled(next, 0., PAPER);
    }
    if let Some((_, theirs)) = rival_leader(scores, cake, s.id).filter(|(_, t)| *t > 0) {
        let x = track.left() + track.width() * fraction(theirs);
        painter.line_segment(
            [
                pos2(x, track.top() - 3. * p.scale),
                pos2(x, track.bottom() + 3. * p.scale),
            ],
            Stroke::new(2.5 * p.scale, ORANGE),
        );
    }
    p.accessible_label(
        p.rect(31., 39., 250., 70.),
        egui::Id::new("cake score"),
        &format!(
            "{} of {} cake points. {line}. {seconds} seconds left.{}",
            own / HZ,
            cake.target_points(),
            if holding { " You hold the cake." } else { "" }
        ),
    );
}

/// The carrier's world position as drawn in this frame.
fn carrier_at(s: &Snapshot, carrier: u64) -> Option<(glam::Vec3, bool)> {
    if carrier == s.id {
        return Some((s.own.pos, s.own.kit.foot_ticks == 0));
    }
    s.others
        .iter()
        .find(|r| r.id == carrier && r.hp > 0)
        .map(|r| (r.position(), r.mounted))
}

/// A line under the status panel: who has the cake, or how long a loose cake
/// waits before it resets.
pub(super) fn banner(p: &Panel<'_>, w: f32, s: &Snapshot, cake: &CakeView, scores: &[ScoreEntry]) {
    let (text, ink) = match cake.carrier {
        Some(id) if id == s.id => (
            "YOU HAVE THE CAKE  ·  +1 A SECOND  ·  LASER ONLY".to_owned(),
            CAKE_PINK,
        ),
        Some(id) => {
            let character = scores
                .iter()
                .find(|row| row.id == id)
                .map_or(0, |row| usize::from(row.rider));
            (
                format!(
                    "{} HAS THE CAKE",
                    race_name(scores, id, character).to_uppercase()
                ),
                PAPER,
            )
        }
        None if cake.on_spawn => ("THE CAKE IS WAITING".to_owned(), PAPER),
        None => (
            format!(
                "CAKE LOOSE  ·  RESETS IN {}",
                cake.reset_in.div_ceil(HZ).max(1)
            ),
            if cake.immune == Some(s.id) {
                Color32::from_gray(170)
            } else {
                PAPER
            },
        ),
    };
    let painter = p.ui.painter();
    let galley = painter.layout_no_wrap(
        text.clone(),
        FontId::new(15. * p.scale, FontFamily::Name("Display".into())),
        ink,
    );
    let centre = p.xy(w * 0.5, 22.);
    let plate = Rect::from_center_size(
        centre + vec2(0., galley.size().y * 0.5),
        galley.size() + vec2(20., 8.) * p.scale,
    );
    painter.rect_filled(plate, 2., INK.gamma_multiply(0.86));
    cake_glyph(
        painter,
        pos2(plate.left() + 2. * p.scale, plate.center().y),
        9. * p.scale,
    );
    painter.galley(plate.center() - galley.size() * 0.5, galley, ink);
    p.accessible_label(plate, egui::Id::new("cake state"), &text.to_lowercase());
}

/// A small two-tier cake with a candle, centred on `at`, `size` high.
pub(super) fn cake_glyph(painter: &egui::Painter, at: Pos2, size: f32) {
    let u = size / 10.;
    let outline = Stroke::new(1.2 * u.max(0.6), INK);
    let base = Rect::from_center_size(at + vec2(0., 2.5 * u), vec2(10. * u, 4.5 * u));
    let top = Rect::from_center_size(at + vec2(0., -1.5 * u), vec2(6.5 * u, 3.5 * u));
    for tier in [base, top] {
        painter.rect_filled(tier.expand(outline.width), 1.5 * u, INK);
        painter.rect_filled(tier, 1.5 * u, CAKE_PINK);
        painter.line_segment(
            [
                tier.left_top() + vec2(0., 1.2 * u),
                tier.right_top() + vec2(0., 1.2 * u),
            ],
            Stroke::new(1. * u, PAPER),
        );
    }
    let wick = at + vec2(0., -3.5 * u);
    painter.line_segment([wick, wick - vec2(0., 2. * u)], Stroke::new(1.3 * u, PAPER));
    painter.circle_filled(wick - vec2(0., 3. * u), 1.2 * u, ORANGE);
}

/// The cake on the minimap.
pub(super) fn map_icon(painter: &egui::Painter, at: Pos2, scale: f32) {
    cake_glyph(painter, at, 11. * scale);
}

/// The cake's marker in the world, drawn over walls and riders so the cake
/// can always be found. A pink cake on a pin, held to the screen edge when
/// the cake is off screen. Hidden while you carry it.
pub(super) fn marker(
    p: &Panel<'_>,
    screen: Rect,
    s: &Snapshot,
    cake: &CakeView,
    matrix: glam::Mat4,
    scores: &[ScoreEntry],
) {
    if cake.carrier == Some(s.id) || s.own.dead > 0 {
        return;
    }
    let (world, label) = match cake.carrier {
        Some(id) => {
            let Some((at, mounted)) = carrier_at(s, id) else {
                return;
            };
            let character = scores
                .iter()
                .find(|row| row.id == id)
                .map_or(0, |row| usize::from(row.rider));
            (
                at + glam::Vec3::Y * if mounted { 3.6 } else { 2.6 },
                race_name(scores, id, character).into_owned(),
            )
        }
        None => (cake.pos + glam::Vec3::Y * 1.6, "CAKE".to_owned()),
    };
    let point = edge_point(p, screen, matrix, world);
    let painter = p.ui.painter();
    let size = 16. * p.scale;
    let pin = [
        point + vec2(0., size * 0.95),
        point + vec2(-size * 0.42, size * 0.35),
        point + vec2(size * 0.42, size * 0.35),
    ];
    painter.add(egui::Shape::convex_polygon(
        pin.to_vec(),
        CAKE_PINK,
        Stroke::new(1.5 * p.scale, INK),
    ));
    painter.circle_filled(point, size * 0.72, INK);
    painter.circle_stroke(point, size * 0.72, Stroke::new(2. * p.scale, CAKE_PINK));
    cake_glyph(painter, point, size * 0.9);
    let distance = (world - s.own.pos).length();
    let text = format!("{label}  {distance:.0} m");
    let galley =
        painter.layout_no_wrap(text, FontId::proportional((12. * p.scale).max(10.)), PAPER);
    let plate = Rect::from_center_size(
        point - vec2(0., size * 1.35),
        galley.size() + vec2(10., 4.) * p.scale,
    );
    painter.rect_filled(plate, 2., INK.gamma_multiply(0.9));
    painter.galley(plate.center() - galley.size() * 0.5, galley, CAKE_PINK);
}

/// Where to mark `world` on screen: its projection, or the nearest point on
/// the screen's edge when it is off screen or behind the camera.
pub(super) fn edge_point(
    p: &Panel<'_>,
    screen: Rect,
    matrix: glam::Mat4,
    world: glam::Vec3,
) -> Pos2 {
    let clip = matrix * crate::scene::graphics(world).extend(1.);
    let margin = 34. * p.scale;
    let inner = screen.shrink(margin);
    let ahead = clip.w > 0.001;
    let raw = if ahead {
        screen.center() + vec2(clip.x * screen.width(), -clip.y * screen.height()) / (2. * clip.w)
    } else {
        // Behind the camera: push the projection out past the edge.
        screen.center() - vec2(clip.x, -clip.y).normalized() * screen.width()
    };
    let on_screen = ahead && inner.contains(raw);
    if on_screen {
        raw
    } else {
        let from = screen.center();
        let direction = (raw - from).normalized();
        let reach = |half: f32, d: f32| {
            if d.abs() < 1e-4 {
                f32::INFINITY
            } else {
                half / d.abs()
            }
        };
        let t =
            reach(inner.width() * 0.5, direction.x).min(reach(inner.height() * 0.5, direction.y));
        from + direction * t
    }
}

/// Recent cake events, oldest first, under the kill feed at `top`.
pub(super) fn feed(
    p: &Panel<'_>,
    right: f32,
    top: f32,
    tick: u32,
    cake: &CakeView,
    roster: &[ScoreEntry],
) -> Rect {
    let rows: Vec<_> = cake
        .events
        .iter()
        .rev()
        .take_while(|e| tick.saturating_sub(e.tick) < CAKE_FEED_TICKS)
        .take(3)
        .collect();
    if rows.is_empty() {
        return Rect::NOTHING;
    }
    let px = |size: f32, floor: f32| (size * p.scale).max(floor);
    let row_height = px(FEED_ROW, 16.);
    let pad = px(4., 3.);
    let width = px(FEED_WIDTH, 200.);
    let corner = p.xy(right, top);
    let bounds = Rect::from_min_size(
        pos2(corner.x - width, corner.y),
        vec2(width, 2. * pad + rows.len() as f32 * row_height),
    );
    let painter = p.ui.painter();
    painter.rect_filled(bounds, 2., Color32::from_rgba_unmultiplied(20, 30, 35, 224));
    let font = FontId::proportional(px(13., 11.));
    for (i, e) in rows.iter().rev().enumerate() {
        let row = Rect::from_min_size(
            bounds.min + vec2(0., pad + i as f32 * row_height),
            vec2(bounds.width(), row_height),
        );
        let age = tick.saturating_sub(e.tick);
        let fade = ((CAKE_FEED_TICKS - age.min(CAKE_FEED_TICKS)) as f32 / 60.).clamp(0.25, 1.);
        let text = cake_line(e, roster);
        cake_glyph(
            painter,
            pos2(row.left() + px(12., 10.), row.center().y),
            px(12., 10.),
        );
        let ink = if e.kind == CakeEventKind::Reset {
            Color32::from_gray(190)
        } else if e.kind.taken() {
            CAKE_PINK
        } else {
            PAPER
        };
        let galley = fitted(
            painter,
            &text,
            &font,
            ink.gamma_multiply(fade),
            row.width() - px(30., 24.),
        );
        painter.galley(
            pos2(
                row.left() + px(24., 20.),
                row.center().y - galley.size().y * 0.5,
            ),
            galley,
            PAPER,
        );
    }
    if let Some(newest) = cake.events.last() {
        p.announce(
            bounds,
            egui::Id::new("cake feed"),
            &cake_line(newest, roster),
        );
    }
    bounds
}

/// One feed line: "Copper takes the cake", "Copper drops the cake", "Cake reset".
fn cake_line(e: &peck_session::CakeEvent, roster: &[ScoreEntry]) -> String {
    let name = || feed_name(roster, e.rider, e.character);
    match e.kind {
        CakeEventKind::Take | CakeEventKind::Recover => format!("{} takes the cake", name()),
        CakeEventKind::Steal => format!("{} takes the cake  ·  steal", name()),
        CakeEventKind::Drop => format!("{} drops the cake", name()),
        CakeEventKind::Reset => "Cake reset".into(),
    }
}

/// Standings for the frame's match: cake points first in a cake match.
/// `live`: the board during the match, with the room's ping column.
#[allow(clippy::too_many_arguments)]
pub(super) fn standings(
    p: &Panel<'_>,
    left: f32,
    top: f32,
    capacity: usize,
    scores: &[ScoreEntry],
    kills: &[KillRecord],
    s: &Snapshot,
    title: &str,
    live: bool,
) -> f32 {
    let Some(cake) = &s.cake else {
        return standings_board(p, left, top, capacity, scores, kills, s.id, title, live);
    };
    let (pings, left, width) = ping_column(live, left);
    let mut ping_rows = Vec::new();
    let rider = s.id;
    let rows_sorted = ranked(scores, cake);
    let rows = rows_sorted.len().min(capacity);
    let own = rows_sorted.iter().position(|entry| entry.id == rider);
    let (head, under) = board_drop(p);
    p.ui.painter().rect_filled(
        p.rect(left, top, width, 58. + under + rows as f32 * 22.),
        2.,
        INK,
    );
    p.text(left + 16., top + 9., 24., title, MINT, true);
    p.accessible_label(
        p.rect(left + 16., top + 9., 282., 25.),
        egui::Id::new(("standings title", title)),
        title,
    );
    p.text(left + 18., top + 35. + head, 12., "POS", PAPER, false);
    p.text(left + 58., top + 35. + head, 12., "RIDER", PAPER, false);
    p.text(left + 206., top + 35. + head, 12., "CAKE", CAKE_PINK, false);
    p.text(left + 260., top + 35. + head, 12., "FRAGS", PAPER, false);
    for line in 0..rows {
        let index = if line + 1 == rows {
            own.filter(|index| *index >= rows).unwrap_or(line)
        } else {
            line
        };
        let entry = rows_sorted[index];
        let y = top + 50. + under + line as f32 * 22.;
        let ink = if entry.id == rider { MINT } else { PAPER };
        let name = race_name(scores, entry.id, usize::from(entry.rider));
        let held = cake.held_by(entry.id);
        let position = rows_sorted.partition_point(|r| cake.held_by(r.id) > held) + 1;
        let you = if entry.id == rider { ", you" } else { "" };
        let pts = points(cake, entry.id);
        p.accessible_label(
            p.rect(left + 16., y, 282., 22.),
            egui::Id::new(("standings rider", title, entry.id)),
            &format!(
                "Place {position}, {name}{you}, {pts} cake points, {}",
                frag_count(entry.frags)
            ),
        );
        p.text(left + 18., y, 15., &position.to_string(), ink, false);
        p.fit_text(
            left + 58.,
            y,
            15.,
            (&name, if entry.id == rider { "  (you)" } else { "" }),
            ink,
            false,
            NAME_WIDTH - 8.,
        );
        ping_rows.push((y, entry.id, ink));
        if cake.carrier == Some(entry.id) {
            cake_glyph(p.ui.painter(), p.xy(left + 196., y + 9.), 11. * p.scale);
        }
        p.text(
            left + 206.,
            y,
            15.,
            &pts.to_string(),
            if entry.id == rider { MINT } else { CAKE_PINK },
            true,
        );
        p.text(left + 267., y, 15., &entry.frags.to_string(), ink, false);
    }
    if pings {
        ping_cells(p, left, top + 35. + head, &ping_rows);
    }
    top + 58. + under + rows as f32 * 22.
}

fn point_count(points: u32) -> String {
    format!("{points} {}", if points == 1 { "point" } else { "points" })
}

/// The result card for the frame's match: by cake points in a cake match.
pub(super) fn result(scores: &[ScoreEntry], s: &Snapshot) -> Option<MatchResult> {
    let Some(cake) = &s.cake else {
        return match_result(scores, s.id, s.version);
    };
    let own = scores.iter().find(|row| row.id == s.id)?;
    let rows = ranked(scores, cake);
    let leader = rows.first()?;
    let top = cake.held_by(leader.id);
    let tied = rows.iter().filter(|r| cake.held_by(r.id) == top).count();
    let held = cake.held_by(s.id);
    let place = rows.partition_point(|r| cake.held_by(r.id) > held) + 1;
    let pts = held / HZ;
    let headline = if tied > 1 && held == top {
        "Draw  ·  you tied for first".to_owned()
    } else if tied > 1 {
        format!("Draw at {}", point_count(top / HZ))
    } else if leader.id == s.id {
        "You won the match".to_owned()
    } else {
        format!(
            "{} takes the cake",
            race_name(scores, leader.id, usize::from(leader.rider))
        )
    };
    let detail = if tied > 1 {
        Some(format!("{tied} riders tied on {}", point_count(top / HZ)))
    } else if leader.id == s.id {
        rows.get(1).map(|second| {
            format!(
                "Won by {}",
                point_count((top - cake.held_by(second.id)) / HZ)
            )
        })
    } else {
        Some(format!("Winning score   ·   {}", point_count(top / HZ)))
    };
    Some(MatchResult {
        headline,
        reason: if top >= cake.target {
            "Cake target reached"
        } else {
            "Time expired"
        },
        placement: format!(
            "{}   ·   {}   ·   {}",
            place_ordinal(place as u8),
            point_count(pts),
            frag_count(own.frags)
        ),
        detail,
        team: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use peck_session::{ArenaId, Game, Mode, Rules, authority::*};

    fn row(id: u64, frags: i16) -> ScoreEntry {
        ScoreEntry {
            id,
            frags,
            rider: id as u8 % 8,
            team: 0,
        }
    }
    fn frame(held: &[(u64, u32)], carrier: Option<u64>) -> Snapshot {
        let mut game = Game::new(
            Rules {
                map: ArenaId::Coop,
                bots: 2,
                seats: 4,
                mode: Mode::Cake,
                ..Rules::default()
            },
            5,
        );
        game.tick(Time::at_tick(1, HZ).unwrap()).unwrap();
        let mut s = game.broadcast_frame(1001).unwrap();
        let cake = s.cake.as_mut().unwrap();
        cake.held = held.to_vec();
        cake.carrier = carrier;
        s.id = 1;
        s
    }

    #[test]
    fn the_result_card_ranks_by_cake_points_not_frags() {
        let scores = [row(1, 12), row(2, 3), row(3, 0)];
        let s = frame(
            &[
                (1, 40 * HZ),
                (2, peck_session::cake_target_ticks(peck_session::VERSION, 4)),
                (3, 0),
            ],
            Some(2),
        );
        let card = result(&scores, &s).unwrap();
        assert!(
            card.headline.ends_with("takes the cake"),
            "{}",
            card.headline
        );
        assert_eq!(card.reason, "Cake target reached");
        assert!(card.placement.starts_with("2nd"), "{}", card.placement);
        assert!(card.placement.contains("40 points"));
        let s = frame(&[(1, 30 * HZ), (2, 30 * HZ), (3, 0)], None);
        let draw = result(&scores, &s).unwrap();
        assert_eq!(draw.headline, "Draw  ·  you tied for first");
        assert_eq!(draw.reason, "Time expired");
        let s = frame(&[(1, 50 * HZ + 7), (2, 20 * HZ)], None);
        let won = result(&scores, &s).unwrap();
        assert_eq!(won.headline, "You won the match");
        assert_eq!(won.detail.as_deref(), Some("Won by 30 points"));
    }

    #[test]
    fn the_race_line_names_the_leader_and_the_gap() {
        let scores = [row(1, 0), row(2, 5)];
        let cake = frame(&[(1, 10 * HZ), (2, 25 * HZ)], None).cake.unwrap();
        let (line, point) = race_line(&scores, &cake, 1);
        assert!(line.ends_with("leads on 25"), "{line}");
        assert!(!point);
        let cake = frame(&[(1, 85 * HZ), (2, 25 * HZ)], None).cake.unwrap();
        let (line, point) = race_line(&scores, &cake, 1);
        assert!(line.starts_with("You lead"), "{line}");
        assert!(point);
    }
}
