//! The Gallop Gallery's fairground: the painted figure of eight, its kerbs,
//! the start gantry, section boards and the flip-up targets. The course
//! itself (ramp, chicane blocks, pen walls, fence) is drawn from its hulls.
use super::{Vertex, beam, graphics, quad, tri};
use glam::Vec3;
use peck_session::gallery::{TRACK_HALF, course};
use peck_session::{GalleryView, TargetState};

const SAND: [f32; 3] = [0.84, 0.70, 0.50];
const RED: [f32; 3] = [0.80, 0.16, 0.12];
const WHITE: [f32; 3] = [0.96, 0.93, 0.86];
const BLUE: [f32; 3] = [0.14, 0.33, 0.70];
const GREEN: [f32; 3] = [0.20, 0.58, 0.30];
const GOLD: [f32; 3] = [1.00, 0.78, 0.22];
const GREY: [f32; 3] = [0.45, 0.45, 0.43];
const WOOD: [f32; 3] = [0.50, 0.34, 0.20];
const INK: [f32; 3] = [0.10, 0.12, 0.12];
const KERB: f32 = 0.8;

/// A point on the line `along` metres from the gate, and the line's
/// direction there, in game space.
pub fn on_line(along: f32) -> (Vec3, Vec3) {
    let a = along.rem_euclid(course::LAP);
    let n = course::LINE.len();
    let i = course::LINE.iter().rposition(|p| p[2] <= a).unwrap_or(0);
    let [ax, az, start] = course::LINE[i];
    let [bx, bz, _] = course::LINE[(i + 1) % n];
    let dir = Vec3::new(bx - ax, 0., bz - az);
    let t = (a - start) / dir.length().max(0.001);
    (Vec3::new(ax, 0., az) + dir * t, dir.normalize_or_zero())
}

/// Everything that stands still.
pub(super) fn dress(v: &mut Vec<Vertex>) {
    track(v);
    gantry(v);
    boards(v);
    stands(v);
}

fn track(v: &mut Vec<Vertex>) {
    let n = course::LINE.len();
    for i in 0..n {
        let [ax, az, _] = course::LINE[i];
        let [bx, bz, _] = course::LINE[(i + 1) % n];
        let [cx, cz, _] = course::LINE[(i + 2) % n];
        let a = Vec3::new(ax, 0., az);
        let b = Vec3::new(bx, 0., bz);
        let c = Vec3::new(cx, 0., cz);
        let left_a = Vec3::Y.cross(b - a).normalize_or_zero();
        let left_b = Vec3::Y.cross(c - b).normalize_or_zero();
        // The two diagonals cross; lift the second a hair so neither flickers.
        let y = 0.03 + 0.01 * (i as f32 / n as f32);
        let at = |p: Vec3, side: Vec3, off: f32| graphics(p + side * off + Vec3::Y * y);
        let strip = |v: &mut Vec<Vertex>, inner: f32, outer: f32, colour| {
            quad(
                v,
                [
                    at(a, left_a, inner),
                    at(a, left_a, outer),
                    at(b, left_b, outer),
                    at(b, left_b, inner),
                ],
                colour,
                4.,
            );
        };
        strip(v, -TRACK_HALF, TRACK_HALF, SAND);
        let kerb = if (i / 2) % 2 == 0 { RED } else { WHITE };
        strip(v, TRACK_HALF, TRACK_HALF + KERB, kerb);
        strip(v, -TRACK_HALF - KERB, -TRACK_HALF, kerb);
        if (i / 3) % 2 == 0 {
            strip(v, -0.12, 0.12, WHITE);
        }
    }
}

/// The start and finish gantry over the gate, chequered, with a bell.
fn gantry(v: &mut Vec<Vertex>) {
    let (gate, dir) = on_line(0.);
    let side = Vec3::Y.cross(dir);
    let span = TRACK_HALF + KERB + 0.6;
    for s in [-1., 1.] {
        let foot = gate + side * span * s;
        beam(
            v,
            graphics(foot),
            graphics(foot + Vec3::Y * 6.4),
            0.16,
            WOOD,
        );
    }
    let left = gate - side * span + Vec3::Y * 5.6;
    let right = gate + side * span + Vec3::Y * 5.6;
    beam(v, graphics(left), graphics(right), 0.14, WOOD);
    // A chequered board both ways.
    let squares = 16;
    for k in 0..squares {
        for row in 0..2 {
            let t0 = k as f32 / squares as f32;
            let t1 = (k + 1) as f32 / squares as f32;
            let y0 = 5.75 + row as f32 * 0.45;
            let colour = if (k + row) % 2 == 0 { INK } else { WHITE };
            let p = |t: f32, y: f32| gate - side * span + side * (2. * span * t) + Vec3::Y * y;
            for face in [-0.03, 0.03] {
                let o = dir * face;
                let corners = [
                    graphics(p(t0, y0) + o),
                    graphics(p(t1, y0) + o),
                    graphics(p(t1, y0 + 0.45) + o),
                    graphics(p(t0, y0 + 0.45) + o),
                ];
                if face < 0. {
                    quad(v, corners, colour, 4.);
                } else {
                    quad(
                        v,
                        [corners[3], corners[2], corners[1], corners[0]],
                        colour,
                        4.,
                    );
                }
            }
        }
    }
    // Bunting from the posts to the crossbar.
    for s in [-1., 1.] {
        let top = gate + side * span * s + Vec3::Y * 6.4;
        let low = gate + side * (span + 6.) * s + Vec3::Y * 0.2;
        for k in 0..8 {
            let t = k as f32 / 8.;
            let p = top + (low - top) * t;
            let colour = [RED, WHITE, BLUE, GOLD][k % 4];
            let along = (low - top).normalize() * 0.35;
            flag(v, p, p + along, colour);
        }
    }
}

/// A pennant hanging below the string from `a` to `b`, seen from both sides.
fn flag(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, colour: [f32; 3]) {
    let tip = (a + b) * 0.5 - Vec3::Y * 0.45;
    let [a, b, tip] = [graphics(a), graphics(b), graphics(tip)];
    tri(v, a, b, tip, colour, 4.);
    tri(v, b, a, tip, colour, 4.);
}

/// A numbered board before each section, beside the line.
fn boards(v: &mut Vec<Vertex>) {
    let mut seen = 0;
    for t in course::TARGETS {
        if t.section == seen {
            continue;
        }
        seen = t.section;
        let (p, dir) = on_line(t.pop - 6.);
        let side = Vec3::Y.cross(dir);
        let foot = p + side * (TRACK_HALF + KERB + 2.5);
        for s in [-1.3, 1.3] {
            let post = foot + perpendicular(dir) * s;
            beam(
                v,
                graphics(post),
                graphics(post + Vec3::Y * 3.4),
                0.07,
                WOOD,
            );
        }
        // The board faces riders coming down the line.
        let across = perpendicular(dir);
        let centre = foot + Vec3::Y * 2.7;
        let w = 1.6;
        let h = 0.75;
        let face = -dir * 0.06;
        let corners = [
            graphics(centre - across * w - Vec3::Y * h + face),
            graphics(centre + across * w - Vec3::Y * h + face),
            graphics(centre + across * w + Vec3::Y * h + face),
            graphics(centre - across * w + Vec3::Y * h + face),
        ];
        quad(v, corners, WHITE, 4.);
        quad(v, [corners[3], corners[2], corners[1], corners[0]], RED, 4.);
        let name = course::SECTIONS[usize::from(t.section - 1)].to_uppercase();
        let name: String = name
            .chars()
            .filter(|c| c.is_ascii_alphanumeric() || *c == ' ')
            .collect();
        let title = format!("{} {}", t.section, name);
        let unit = (2. * w / (title.chars().count() as f32 * 6.)).min(0.11);
        super::stadium::letters(
            v,
            graphics(centre + face * 2. + Vec3::Y * (unit * 3.5)),
            graphics(across) - graphics(Vec3::ZERO),
            unit,
            &title,
            INK,
        );
    }
}

fn perpendicular(dir: Vec3) -> Vec3 {
    Vec3::Y.cross(dir).normalize_or_zero()
}

/// The nearest point on the line to `p`, and the line's direction there.
fn nearest(p: Vec3) -> (Vec3, Vec3, f32) {
    let n = course::LINE.len();
    let mut best = (Vec3::ZERO, Vec3::Z, f32::MAX);
    for i in 0..n {
        let [ax, az, _] = course::LINE[i];
        let [bx, bz, _] = course::LINE[(i + 1) % n];
        let a = Vec3::new(ax, 0., az);
        let d = Vec3::new(bx, 0., bz) - a;
        let t = ((p.with_y(0.) - a).dot(d) / d.length_squared()).clamp(0., 1.);
        let q = a + d * t;
        let distance = q.distance(p.with_y(0.));
        if distance < best.2 {
            best = (q, d.normalize_or_zero(), distance);
        }
    }
    best
}

/// Poles under the raised targets beside the track; those over it hang
/// from a gantry across it, so nothing stands in the riders' way.
fn stands(v: &mut Vec<Vertex>) {
    for t in course::TARGETS {
        if t.at.y <= 0.3 || t.speed != 0. {
            continue;
        }
        let (on, dir, distance) = nearest(t.at);
        if distance > TRACK_HALF + KERB + 1. {
            let foot = Vec3::new(t.at.x, 0., t.at.z);
            beam(v, graphics(foot), graphics(t.at), 0.06, WOOD);
            continue;
        }
        let side = perpendicular(dir);
        let span = TRACK_HALF + KERB + 0.6;
        let top = Vec3::Y * t.at.y;
        let ends = [on - side * span, on + side * span];
        for end in ends {
            beam(v, graphics(end), graphics(end + top), 0.1, WOOD);
        }
        beam(
            v,
            graphics(ends[0] + top),
            graphics(ends[1] + top),
            0.08,
            WOOD,
        );
        // A hanger from the bar to the board's hinge.
        let under = on + side * side.dot(t.at.with_y(0.) - on) + top;
        beam(v, graphics(under), graphics(t.at), 0.03, INK);
    }
}

/// The targets as they stand now: lying flat until they pop, swinging up,
/// and falling back hit (gold) or missed (grey).
pub(super) fn targets(view: &GalleryView, out: &mut Vec<Vertex>, eye: Vec3) {
    let tick = view.tick;
    for (t, state) in course::TARGETS.iter().zip(&view.targets) {
        let (base, up, face) = match *state {
            TargetState::Waiting => (t.at, 0., None),
            TargetState::Up { since, .. } => {
                let age = tick.saturating_sub(since);
                (t.place(age), (age as f32 / 9.).min(1.), None)
            }
            TargetState::Hit { at, .. } => {
                let age = tick.saturating_sub(at) as f32;
                (t.at, 1. - (age / 14.).min(1.), Some(GOLD))
            }
            TargetState::Missed { at } => {
                let age = tick.saturating_sub(at) as f32;
                (t.at, 1. - (age / 14.).min(1.), Some(GREY))
            }
        };
        let hinge = graphics(base);
        let mut toward = (eye - hinge).with_y(0.);
        if toward.length_squared() < 0.01 {
            toward = Vec3::Z;
        }
        let toward = toward.normalize();
        let right = Vec3::Y.cross(toward);
        let angle = up * std::f32::consts::FRAC_PI_2;
        let rise = Vec3::Y * angle.sin() - toward * angle.cos();
        let normal = right.cross(rise).normalize_or_zero();
        let centre = hinge + rise * 0.55;
        let rings: &[([f32; 3], f32)] = match face {
            Some(colour) => &[(colour, 0.55)],
            None if t.egg => &[(BLUE, 0.55), (WHITE, 0.40), (BLUE, 0.25), (WHITE, 0.10)],
            None if t.speed > 0. => &[(GREEN, 0.55), (WHITE, 0.40), (GREEN, 0.25), (WHITE, 0.10)],
            None => &[(RED, 0.55), (WHITE, 0.40), (RED, 0.25), (WHITE, 0.10)],
        };
        let rings: Vec<_> = rings.to_vec();
        for (k, (colour, radius)) in rings.iter().enumerate() {
            disc(
                out,
                centre + normal * (0.004 * k as f32 + 0.002),
                right,
                rise,
                *radius,
                *colour,
                true,
            );
        }
        disc(out, centre - normal * 0.002, right, rise, 0.55, WOOD, false);
        // The hinge bar the board swings on.
        beam(out, hinge - right * 0.3, hinge + right * 0.3, 0.035, INK);
    }
}

fn disc(
    out: &mut Vec<Vertex>,
    centre: Vec3,
    right: Vec3,
    up: Vec3,
    radius: f32,
    colour: [f32; 3],
    front: bool,
) {
    let n = 18;
    for i in 0..n {
        let a0 = i as f32 / n as f32 * std::f32::consts::TAU;
        let a1 = (i + 1) as f32 / n as f32 * std::f32::consts::TAU;
        let p0 = centre + (right * a0.cos() + up * a0.sin()) * radius;
        let p1 = centre + (right * a1.cos() + up * a1.sin()) * radius;
        if front {
            tri(out, centre, p0, p1, colour, 4.);
        } else {
            tri(out, centre, p1, p0, colour, 4.);
        }
    }
}
