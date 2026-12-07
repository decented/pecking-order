//! The practice courses' dressing. The Gallop Gallery's fairground: the
//! painted figure of eight, its kerbs, the start gantry, section boards and
//! the flip-up targets. The Gorge Run's trail, arches and boards, and its
//! rockfalls as they come down, shake off weak eggs and break apart. Each
//! course itself (walls, ramps, rocks, logs, fence) is drawn from its hulls.
use super::{Vertex, beam, graphics, quad, tri};
use glam::Vec3;
use peck_session::gallery::{
    Boulder, BoulderState, FALL_TICKS, FUSE_HITS, GALLERY, Gate, GateState, Layout, SHOT_AFTER,
    TRACK_HALF, Target, TargetKind, layout,
};
use peck_session::{ArenaId, GalleryView, TargetState};

const SAND: [f32; 3] = [0.84, 0.70, 0.50];
const DUST: [f32; 3] = [0.74, 0.55, 0.39];
const RED: [f32; 3] = [0.80, 0.16, 0.12];
const WHITE: [f32; 3] = [0.96, 0.93, 0.86];
const BLUE: [f32; 3] = [0.14, 0.33, 0.70];
const GREEN: [f32; 3] = [0.20, 0.58, 0.30];
const GOLD: [f32; 3] = [1.00, 0.78, 0.22];
const GREY: [f32; 3] = [0.45, 0.45, 0.43];
const WOOD: [f32; 3] = [0.50, 0.34, 0.20];
const INK: [f32; 3] = [0.10, 0.12, 0.12];
const STONE: [f32; 3] = [0.66, 0.42, 0.30];
const KERB: f32 = 0.8;
/// From the Gorge Run's line to the foot of its walls, roughly.
const GORGE_WALL: f32 = 10.6;

/// Everything that stands still on a course map.
pub(super) fn dress(v: &mut Vec<Vertex>, map: ArenaId) {
    match map {
        ArenaId::Gallery => {
            track(v);
            gantry(v, &GALLERY, 0., TRACK_HALF + KERB + 0.6, true);
            boards(v, &GALLERY, TRACK_HALF + KERB + 2.5);
            stands(v, &GALLERY, TRACK_HALF + KERB + 0.6);
        }
        ArenaId::GorgeRun | ArenaId::Narrows => {
            let l = layout(map);
            trail(v, l);
            gantry(v, l, 0., 9.4, false);
            gantry(v, l, l.length, GORGE_WALL, true);
            boards(v, l, GORGE_WALL - 2.2);
            stands(v, l, GORGE_WALL + 0.4);
            mud(v, l);
            for gate in l.gates {
                arch(v, gate);
            }
        }
        _ => {}
    }
}

fn track(v: &mut Vec<Vertex>) {
    let line = GALLERY.line;
    let n = line.len();
    for i in 0..n {
        let [ax, _, az, _] = line[i];
        let [bx, _, bz, _] = line[(i + 1) % n];
        let [cx, _, cz, _] = line[(i + 2) % n];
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

/// The Gorge Run's trail: a worn band of dust down the middle of the
/// canyon, over the mesa and down the drop.
fn trail(v: &mut Vec<Vertex>, l: &Layout) {
    let line = l.line;
    for i in 0..line.len() - 2 {
        let p = |k: usize| Vec3::new(line[k][0], line[k][1], line[k][2]);
        let (a, b, c) = (p(i), p(i + 1), p(i + 2));
        let left_a = Vec3::Y.cross(b - a).normalize_or_zero();
        let left_b = Vec3::Y.cross(c - b).normalize_or_zero();
        let wobble = |k: usize| 0.6 * (k as f32 * 0.37).sin();
        let at = |q: Vec3, side: Vec3, off: f32| graphics(q + side * off + Vec3::Y * 0.03);
        quad(
            v,
            [
                at(a, left_a, -3.6 + wobble(i)),
                at(a, left_a, 3.6 + wobble(i)),
                at(b, left_b, 3.6 + wobble(i + 1)),
                at(b, left_b, -3.6 + wobble(i + 1)),
            ],
            DUST,
            4.,
        );
    }
}

const MUD: [f32; 3] = [0.30, 0.22, 0.16];
const WET: [f32; 3] = [0.22, 0.17, 0.13];

/// The slow ground: a dark wet flat across the canyon floor, with puddles.
fn mud(v: &mut Vec<Vertex>, l: &Layout) {
    for m in l.mud {
        let mut along = m[0];
        let mut k = 0;
        while along < m[1] {
            let next = (along + 2.).min(m[1]);
            let (a, da) = l.on_line(along);
            let (b, db) = l.on_line(next);
            let (sa, sb) = (Vec3::Y.cross(da), Vec3::Y.cross(db));
            let w = |q: f32| GORGE_WALL + 1. + 0.6 * (q * 0.7).sin();
            let at = |p: Vec3, side: Vec3, off: f32| graphics(p + side * off + Vec3::Y * 0.05);
            quad(
                v,
                [
                    at(a, sa, -w(along)),
                    at(a, sa, w(along + 3.)),
                    at(b, sb, w(next + 3.)),
                    at(b, sb, -w(next)),
                ],
                MUD,
                4.,
            );
            // A puddle every few metres, wandering across.
            if k % 2 == 0 {
                let off = 6. * ((k as f32) * 1.9).sin();
                let centre = a + sa * off + Vec3::Y * 0.07;
                disc(
                    v,
                    graphics(centre),
                    graphics(sa) - graphics(Vec3::ZERO),
                    graphics(da) - graphics(Vec3::ZERO),
                    1.1 + 0.5 * ((k as f32) * 0.8).cos(),
                    WET,
                    true,
                );
            }
            along = next;
            k += 1;
        }
    }
}

/// A speed gate: an arch of timber with a board giving the speed it asks.
fn arch(v: &mut Vec<Vertex>, gate: &Gate) {
    let side = Vec3::Y.cross(gate.dir);
    let span = gate.half - 0.4;
    for s in [-1., 1.] {
        let foot = gate.at + side * span * s;
        beam(
            v,
            graphics(foot),
            graphics(foot + Vec3::Y * 5.2),
            0.18,
            BLUE,
        );
    }
    let left = gate.at - side * span + Vec3::Y * 5.0;
    let right = gate.at + side * span + Vec3::Y * 5.0;
    beam(v, graphics(left), graphics(right), 0.16, BLUE);
    // The board on the crossbar, facing the rider coming.
    let centre = gate.at + Vec3::Y * 4.3;
    let (w, h) = (1.9, 0.55);
    let face = -gate.dir * 0.08;
    let corners = [
        graphics(centre - side * w - Vec3::Y * h + face),
        graphics(centre + side * w - Vec3::Y * h + face),
        graphics(centre + side * w + Vec3::Y * h + face),
        graphics(centre - side * w + Vec3::Y * h + face),
    ];
    quad(v, corners, BLUE, 4.);
    quad(
        v,
        [corners[3], corners[2], corners[1], corners[0]],
        GOLD,
        4.,
    );
    let title = format!("{:.0} MS", gate.speed);
    let unit = 0.13;
    super::stadium::letters(
        v,
        graphics(centre + face * 2. + Vec3::Y * (unit * 3.5)),
        graphics(side) - graphics(Vec3::ZERO),
        unit,
        &title,
        INK,
    );
}

/// Each gate's lamp: dark until it is ridden, then green made or red slow.
fn gate_lamps(view: &GalleryView, out: &mut Vec<Vertex>) {
    for (gate, state) in view.layout().gates.iter().zip(&view.gates) {
        let colour = match state {
            GateState::Waiting => INK,
            GateState::Made { .. } => GREEN,
            GateState::Slow { .. } => RED,
        };
        let side = Vec3::Y.cross(gate.dir);
        for s in [-1., 1.] {
            let lamp = gate.at + side * (gate.half - 0.4) * s + Vec3::Y * 5.55;
            for facing in [-gate.dir, gate.dir] {
                disc(
                    out,
                    graphics(lamp + facing * 0.2),
                    graphics(side) - graphics(Vec3::ZERO),
                    graphics(Vec3::Y) - graphics(Vec3::ZERO),
                    0.32,
                    colour,
                    facing == -gate.dir,
                );
            }
        }
    }
}

/// A gantry across the line `along` metres from the gate, posts `span`
/// either side: chequered at a finish, plain timber with bunting at a start.
fn gantry(v: &mut Vec<Vertex>, l: &Layout, along: f32, span: f32, chequered: bool) {
    let (gate, dir) = l.on_line(along);
    let side = Vec3::Y.cross(dir);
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
    // A board both ways: chequered, or striped red and white.
    let squares = 16;
    for k in 0..squares {
        for row in 0..2 {
            let t0 = k as f32 / squares as f32;
            let t1 = (k + 1) as f32 / squares as f32;
            let y0 = 5.75 + row as f32 * 0.45;
            let colour = match (chequered, (k + row) % 2 == 0) {
                (true, true) => INK,
                (true, false) | (false, false) => WHITE,
                (false, true) => RED,
            };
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

/// A numbered board before each section, `offset` metres beside the line.
fn boards(v: &mut Vec<Vertex>, l: &Layout, offset: f32) {
    let mut seen = 0;
    for t in l.targets {
        if t.section == seen {
            continue;
        }
        seen = t.section;
        let (p, dir) = l.on_line(t.pop - 6.);
        let side = Vec3::Y.cross(dir);
        let foot = p + side * offset;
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
        let name = l.sections[usize::from(t.section - 1)].to_uppercase();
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

/// The nearest point on a course's line to `p` (on the floor), the line's
/// direction there, and the flat distance.
fn nearest(l: &Layout, p: Vec3) -> (Vec3, Vec3, f32) {
    let n = l.line.len();
    let ends = if l.closed() { n } else { n - 1 };
    let mut best = (Vec3::ZERO, Vec3::Z, f32::MAX);
    for i in 0..ends {
        let [ax, ay, az, _] = l.line[i];
        let [bx, by, bz, _] = l.line[(i + 1) % n];
        let a = Vec3::new(ax, ay, az);
        let d = Vec3::new(bx, by, bz) - a;
        let flat = d.with_y(0.);
        let t = ((p - a).with_y(0.).dot(flat) / flat.length_squared()).clamp(0., 1.);
        let q = a + d * t;
        let distance = q.with_y(0.).distance(p.with_y(0.));
        if distance < best.2 {
            best = (q, flat.normalize_or_zero(), distance);
        }
    }
    best
}

/// What holds up the raised targets. Beside the line, a pole. Over it, a
/// gantry `span` either side, so nothing stands in the riders' way. On a
/// canyon wall, a ledge.
fn stands(v: &mut Vec<Vertex>, l: &Layout, span: f32) {
    let gorge = l.map != ArenaId::Gallery;
    for t in l.targets {
        let (on, dir, distance) = nearest(l, t.at);
        if t.at.y - on.y <= 0.3 || t.speed != 0. {
            continue;
        }
        let side = perpendicular(dir);
        let out = side * side.dot(t.at - on).signum();
        if gorge && distance > GORGE_WALL - 2. {
            // A timber ledge out of the rock, braced from below.
            let foot = t.at.with_y(t.at.y);
            let wall = on.with_y(t.at.y) + out * (GORGE_WALL + 2.2);
            for s in [-0.7, 0.7] {
                let along = dir * s;
                beam(v, graphics(foot + along), graphics(wall + along), 0.1, WOOD);
                beam(
                    v,
                    graphics(foot + along - out * 0.2),
                    graphics(wall + along - Vec3::Y * 2.2),
                    0.06,
                    WOOD,
                );
            }
            continue;
        }
        if distance > span {
            let foot = t.at.with_y(on.y);
            beam(v, graphics(foot), graphics(t.at), 0.06, WOOD);
            continue;
        }
        let top = Vec3::Y * (t.at.y - on.y);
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
        let under = on + side * side.dot((t.at - on).with_y(0.)) + top;
        beam(v, graphics(under), graphics(t.at), 0.03, INK);
    }
}

/// The targets as they stand now: lying flat until they pop, swinging up,
/// and falling back hit (gold) or missed (grey).
pub(super) fn targets(view: &GalleryView, out: &mut Vec<Vertex>, eye: Vec3) {
    let tick = view.tick;
    for (index, (t, state)) in view.layout().targets.iter().zip(&view.targets).enumerate() {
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
        if t.kind != TargetKind::Board {
            let age = match *state {
                TargetState::Up { since, .. } => tick.saturating_sub(since),
                _ => 0,
            };
            // The gorges' baddies are drawn as characters.
            let character = matches!(
                t.kind,
                TargetKind::Coyote | TargetKind::Fed | TargetKind::Miner
            ) && super::gorge_npcs::drawn(view.map);
            if !character {
                cut_out(out, t, base, age, up, face, eye);
            }
            if matches!(state, TargetState::Up { .. })
                && let Some(lane) = view.key(index)
            {
                pennant(out, base, lane, eye, tick);
            }
            if matches!(state, TargetState::Up { .. }) {
                if t.kind == TargetKind::Fuse {
                    fuse_spark(out, base, view.burns.get(index).copied().unwrap_or(0), tick);
                }
                if t.shoots && (SHOT_AFTER.saturating_sub(18)..SHOT_AFTER).contains(&age) {
                    // The flash before he fires.
                    // At the muzzle: a character holds his pistol out in front.
                    let (height, reach) = if character { (1.45, 0.8) } else { (1.5, 0.3) };
                    let flash = graphics(base + Vec3::Y * height);
                    let toward = (eye - flash).normalize_or_zero();
                    let right = Vec3::Y.cross(toward).normalize_or_zero();
                    let blink = if (age / 3) % 2 == 0 { GOLD } else { WHITE };
                    disc(
                        out,
                        flash + toward * reach,
                        right,
                        Vec3::Y,
                        0.3,
                        blink,
                        true,
                    );
                }
            }
            continue;
        }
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
    rockfalls(view, out, eye);
    gate_lamps(view, out);
    shots(view, out, tick);
    storm(view, out, tick);
}

const FLARE: [f32; 3] = [1.00, 0.42, 0.12];

/// Each rider's colour on a shared course, and its name on the HUD.
const LANES: [[f32; 3]; 4] = [
    [0.96, 0.52, 0.16],
    [0.20, 0.74, 0.70],
    [0.62, 0.38, 0.86],
    [0.96, 0.84, 0.22],
];

/// A keyed target's pennant: a pole and a flag in its rider's colour.
fn pennant(out: &mut Vec<Vertex>, base: Vec3, lane: usize, eye: Vec3, tick: u32) {
    let foot = base + Vec3::Y * 1.9;
    let top = foot + Vec3::Y * 0.9;
    beam(out, graphics(foot), graphics(top), 0.025, INK);
    let toward = (eye - top).with_y(0.).normalize_or_zero();
    let side = Vec3::Y.cross(toward).normalize_or_zero();
    let wave = ((tick as f32) * 0.2).sin() * 0.06;
    let colour = LANES[lane % LANES.len()];
    tri(
        out,
        graphics(top),
        graphics(top - Vec3::Y * 0.42),
        graphics(top + side * 0.6 - Vec3::Y * (0.21 + wave)),
        colour,
        4.,
    );
    tri(
        out,
        graphics(top),
        graphics(top + side * 0.6 - Vec3::Y * (0.21 + wave)),
        graphics(top - Vec3::Y * 0.42),
        colour,
        4.,
    );
}

/// Feds' shots: a glowing ball and a short trail.
fn shots(view: &GalleryView, out: &mut Vec<Vertex>, tick: u32) {
    for (k, shot) in view.shots.iter().enumerate() {
        rock(out, shot.pos, 0.22, k + tick as usize, FLARE);
        let back = shot.vel.normalize_or_zero();
        for i in 1..4 {
            rock(
                out,
                shot.pos - back * (0.5 * i as f32),
                0.16 - 0.03 * i as f32,
                k + i,
                GOLD,
            );
        }
    }
}

/// The dust storm: a rolling wall of dust across the canyon where it is.
fn storm(view: &GalleryView, out: &mut Vec<Vertex>, tick: u32) {
    let l = view.layout();
    let (Some(at), Some(c)) = (view.chase_at, l.chase) else {
        return;
    };
    if at >= c.to {
        return;
    }
    let roll = tick as f32 * 0.05;
    for row in 0..3 {
        let (p, dir) = l.on_line(at - row as f32 * 5.);
        let across = Vec3::Y.cross(dir);
        for k in 0..9 {
            let off = (k as f32 - 4.) * 2.8;
            for layer in 0..4 {
                let seed = row * 97 + k * 13 + layer;
                let wobble = ((seed as f32) * 1.7 + roll).sin();
                let centre = p
                    + across * (off + wobble * 0.8)
                    + Vec3::Y * (1.5 + layer as f32 * 3.2 + wobble)
                    + dir * (wobble * 1.2);
                let shade = 0.85 + 0.15 * ((seed as f32) * 0.9).sin();
                let colour = DUST.map(|c| c * shade);
                rock(out, centre, 2.4 + 0.6 * wobble.abs(), seed, colour);
            }
        }
    }
}

/// A fuse burning toward a crate: a spark that runs down the fuse as the
/// beam is held on it.
fn fuse_spark(out: &mut Vec<Vertex>, base: Vec3, burn: u8, tick: u32) {
    let t = f32::from(burn) / f32::from(FUSE_HITS);
    let top = base + Vec3::Y * 1.6;
    let foot = base + Vec3::Y * 0.75;
    let spark = top + (foot - top) * t;
    let size = if burn > 0 {
        0.14 + 0.06 * ((tick as f32) * 0.9).sin().abs()
    } else {
        0.08
    };
    rock(
        out,
        spark,
        size,
        tick as usize,
        if burn > 0 { GOLD } else { INK },
    );
    beam(out, graphics(spark), graphics(foot), 0.02, INK);
}

/// A painted plywood shape: convex pieces in metres, x right and y up
/// from the foot, each with its paint.
type Shape = &'static [(&'static [[f32; 2]], [f32; 3])];

const SUIT: [f32; 3] = [0.15, 0.17, 0.22];
const TROUSERS: [f32; 3] = [0.11, 0.12, 0.15];
const SKIN: [f32; 3] = [0.86, 0.68, 0.54];
const SHADES: [f32; 3] = [0.05, 0.05, 0.06];
const TIE: [f32; 3] = [0.72, 0.13, 0.12];
const FUR: [f32; 3] = [0.50, 0.42, 0.36];
const BELLY: [f32; 3] = [0.95, 0.92, 0.86];
const SNOUT: [f32; 3] = [0.20, 0.15, 0.12];
const OVERALLS: [f32; 3] = [0.20, 0.42, 0.78];
const DYNAMITE: [f32; 3] = [0.78, 0.12, 0.10];

/// A crate of dynamite: planks, three red sticks on top and a fuse post.
const FUSE: Shape = &[
    (
        &[[-0.55, 0.], [0.55, 0.], [0.55, 0.75], [-0.55, 0.75]],
        WOOD,
    ),
    (
        &[[-0.55, 0.30], [0.55, 0.30], [0.55, 0.36], [-0.55, 0.36]],
        INK,
    ),
    (
        &[[-0.40, 0.75], [-0.26, 0.75], [-0.26, 1.15], [-0.40, 1.15]],
        DYNAMITE,
    ),
    (
        &[[-0.07, 0.75], [0.07, 0.75], [0.07, 1.20], [-0.07, 1.20]],
        DYNAMITE,
    ),
    (
        &[[0.26, 0.75], [0.40, 0.75], [0.40, 1.15], [0.26, 1.15]],
        DYNAMITE,
    ),
    (
        &[[-0.03, 1.20], [0.03, 1.20], [0.03, 1.60], [-0.03, 1.60]],
        INK,
    ),
];
const CHECK: [f32; 3] = [0.88, 0.30, 0.20];
const BEARD: [f32; 3] = [0.85, 0.84, 0.80];
const HAT: [f32; 3] = [0.55, 0.38, 0.20];

/// A prospector: blue overalls, a red shirt, a white beard, a wide hat and
/// a pick over his shoulder. Don't shoot him.
const MINER: Shape = &[
    (
        &[[-0.24, 0.], [-0.04, 0.], [-0.06, 0.90], [-0.25, 0.90]],
        OVERALLS,
    ),
    (
        &[[0.04, 0.], [0.24, 0.], [0.25, 0.90], [0.06, 0.90]],
        OVERALLS,
    ),
    (
        &[[-0.32, 0.86], [0.32, 0.86], [0.30, 1.50], [-0.30, 1.50]],
        CHECK,
    ),
    (
        &[[-0.22, 0.86], [0.22, 0.86], [0.20, 1.30], [-0.20, 1.30]],
        OVERALLS,
    ),
    (
        &[[-0.42, 0.95], [-0.31, 0.93], [-0.30, 1.48], [-0.41, 1.42]],
        CHECK,
    ),
    (
        &[[0.31, 0.93], [0.42, 0.95], [0.48, 1.62], [0.38, 1.62]],
        CHECK,
    ),
    (
        &[
            [-0.13, 1.52],
            [0.13, 1.52],
            [0.15, 1.64],
            [0.14, 1.78],
            [-0.14, 1.78],
            [-0.15, 1.64],
        ],
        SKIN,
    ),
    (
        &[
            [-0.15, 1.62],
            [0.15, 1.62],
            [0.10, 1.40],
            [0., 1.32],
            [-0.10, 1.40],
        ],
        BEARD,
    ),
    (
        &[[-0.36, 1.76], [0.36, 1.76], [0.36, 1.81], [-0.36, 1.81]],
        HAT,
    ),
    (
        &[[-0.17, 1.81], [0.17, 1.81], [0.14, 1.98], [-0.14, 1.98]],
        HAT,
    ),
    (
        &[[0.40, 1.50], [0.47, 1.50], [0.47, 2.10], [0.40, 2.10]],
        WOOD,
    ),
    (
        &[[0.15, 2.02], [0.70, 2.12], [0.72, 2.04], [0.17, 1.96]],
        GREY,
    ),
];

/// A fed: suit, tie, shades and hat, 1.95 m to the crown.
const FED: Shape = &[
    (
        &[[-0.24, 0.], [-0.04, 0.], [-0.06, 0.92], [-0.25, 0.92]],
        TROUSERS,
    ),
    (
        &[[0.04, 0.], [0.24, 0.], [0.25, 0.92], [0.06, 0.92]],
        TROUSERS,
    ),
    (
        &[[-0.31, 0.88], [0.31, 0.88], [0.28, 1.52], [-0.28, 1.52]],
        SUIT,
    ),
    (
        &[[-0.40, 0.96], [-0.29, 0.94], [-0.28, 1.50], [-0.39, 1.44]],
        SUIT,
    ),
    (
        &[[0.29, 0.94], [0.40, 0.96], [0.39, 1.44], [0.28, 1.50]],
        SUIT,
    ),
    (
        &[[-0.40, 0.86], [-0.30, 0.86], [-0.29, 0.96], [-0.40, 0.96]],
        SKIN,
    ),
    (
        &[[0.30, 0.86], [0.40, 0.86], [0.40, 0.96], [0.29, 0.96]],
        SKIN,
    ),
    (&[[-0.09, 1.52], [0., 1.22], [0.09, 1.52]], WHITE),
    (&[[-0.03, 1.48], [0., 1.18], [0.03, 1.48]], TIE),
    (
        &[[-0.06, 1.50], [0.06, 1.50], [0.06, 1.56], [-0.06, 1.56]],
        SKIN,
    ),
    (
        &[
            [-0.13, 1.56],
            [0.13, 1.56],
            [0.15, 1.66],
            [0.14, 1.80],
            [-0.14, 1.80],
            [-0.15, 1.66],
        ],
        SKIN,
    ),
    (
        &[[-0.14, 1.68], [0.14, 1.68], [0.14, 1.73], [-0.14, 1.73]],
        SHADES,
    ),
    (
        &[[-0.24, 1.79], [0.24, 1.79], [0.24, 1.83], [-0.24, 1.83]],
        SUIT,
    ),
    (
        &[[-0.14, 1.83], [0.14, 1.83], [0.12, 1.95], [-0.12, 1.95]],
        SUIT,
    ),
];
/// A coyote side on, nose to +x: 1.45 m long, 0.9 m to the ears.
const COYOTE: Shape = &[
    (
        &[[-0.50, 0.58], [-0.46, 0.47], [-0.80, 0.30], [-0.80, 0.44]],
        FUR,
    ),
    (
        &[[-0.46, 0.36], [0.34, 0.38], [0.33, 0.63], [-0.44, 0.61]],
        FUR,
    ),
    (
        &[[-0.38, 0.36], [0.26, 0.38], [0.20, 0.45], [-0.34, 0.45]],
        BELLY,
    ),
    (
        &[[-0.42, 0.], [-0.35, 0.], [-0.32, 0.42], [-0.42, 0.42]],
        FUR,
    ),
    (
        &[[-0.27, 0.], [-0.20, 0.], [-0.19, 0.42], [-0.28, 0.42]],
        FUR,
    ),
    (&[[0.14, 0.], [0.21, 0.], [0.22, 0.42], [0.13, 0.42]], FUR),
    (&[[0.25, 0.], [0.32, 0.], [0.33, 0.42], [0.24, 0.42]], FUR),
    (
        &[
            [0.28, 0.54],
            [0.44, 0.50],
            [0.70, 0.58],
            [0.66, 0.67],
            [0.47, 0.76],
            [0.30, 0.70],
        ],
        FUR,
    ),
    (&[[0.38, 0.73], [0.48, 0.74], [0.45, 0.90]], FUR),
    (&[[0.65, 0.58], [0.72, 0.60], [0.68, 0.66]], SNOUT),
    (
        &[[0.50, 0.66], [0.54, 0.66], [0.54, 0.69], [0.50, 0.69]],
        SHADES,
    ),
];

/// A cut-out baddie at `base`, swinging up as `up` goes from 0 to 1, facing
/// the eye. A coyote faces the way it runs. A hit one folds down gilded, a
/// missed one grey.
fn cut_out(
    out: &mut Vec<Vertex>,
    t: &Target,
    base: Vec3,
    age: u32,
    up: f32,
    face: Option<[f32; 3]>,
    eye: Vec3,
) {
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
    let shape = match t.kind {
        TargetKind::Coyote => COYOTE,
        TargetKind::Miner => MINER,
        TargetKind::Fuse => FUSE,
        _ => FED,
    };
    // Which way the coyote runs, as seen.
    let run = graphics(t.place(age + 1)) - graphics(t.place(age));
    let mirror = if t.kind == TargetKind::Coyote && run.dot(right) < 0. {
        -1.
    } else {
        1.
    };
    let paint = |c: [f32; 3]| match face {
        Some(tint) => {
            let k = if tint == GOLD { 0.6 } else { 0.7 };
            [0, 1, 2].map(|i| c[i] * (1. - k) + tint[i] * k)
        }
        None => c,
    };
    // Coyotes are cut a size up, to read against the sand at range.
    let size = if t.kind == TargetKind::Coyote {
        1.35
    } else {
        1.
    };
    let at = |p: [f32; 2], lift: f32| {
        hinge + right * (p[0] * mirror * size) + rise * (p[1] * size) + normal * lift
    };
    for (k, (piece, colour)) in shape.iter().enumerate() {
        let lift = 0.004 + 0.002 * k as f32;
        let mut corners: Vec<Vec3> = piece.iter().map(|p| at(*p, lift)).collect();
        if mirror < 0. {
            corners.reverse();
        }
        for i in 1..corners.len() - 1 {
            tri(
                out,
                corners[0],
                corners[i],
                corners[i + 1],
                paint(*colour),
                4.,
            );
        }
        // The plywood back.
        let mut back: Vec<Vec3> = piece.iter().map(|p| at(*p, -0.004)).collect();
        if mirror > 0. {
            back.reverse();
        }
        for i in 1..back.len() - 1 {
            tri(out, back[0], back[i], back[i + 1], WOOD, 4.);
        }
    }
    // A range ring to aim at: on the chest, or the flank. A prospector has
    // none.
    let ring = match t.kind {
        TargetKind::Coyote => [-0.06, 0.50],
        TargetKind::Miner => {
            beam(out, hinge - right * 0.35, hinge + right * 0.35, 0.04, INK);
            return;
        }
        TargetKind::Fuse => [0., 0.52],
        _ => [0., 1.22],
    };
    let centre = at(ring, 0.004 + 0.002 * shape.len() as f32);
    for (k, (colour, radius)) in [(WHITE, 0.13), (RED, 0.10), (WHITE, 0.06), (RED, 0.03)]
        .into_iter()
        .enumerate()
    {
        disc(
            out,
            centre + normal * (0.002 * k as f32),
            right,
            rise,
            radius,
            paint(colour),
            true,
        );
    }
    // The stand's foot.
    beam(out, hinge - right * 0.35, hinge + right * 0.35, 0.04, INK);
}

/// Each rock of a rockfall, game space, and its radius: a big boulder in
/// the middle, and two rows of overlapping rocks sunk into the floor from
/// wall to wall.
fn pile(b: &Boulder) -> Vec<(Vec3, f32)> {
    let across = Vec3::new(b.dir.z, 0., -b.dir.x);
    let mut rocks = vec![(b.at + Vec3::Y * 2.4 + b.dir * 0.8, 3.5)];
    for row in 0..2 {
        let count = 9 - row;
        for k in 0..count {
            let f = (k as f32 + 0.5 + 0.5 * row as f32) / 9. * 2. - 1.;
            let seed = (k * 7 + row * 29) as f32;
            let r = 2.0 + 0.7 * (seed * 1.3).sin().abs() - 0.3 * row as f32;
            let back = b.dir * (row as f32 * 1.9 - 0.9 + 0.4 * (seed * 0.7).cos());
            let lift = r * (0.45 + 0.25 * (seed * 2.1).sin().abs()) + row as f32 * 0.8;
            rocks.push((b.at + across * (f * b.half) + back + Vec3::Y * lift, r));
        }
    }
    rocks
}

/// The rockfalls: coming down, standing with a gold ring to aim at,
/// shaking off a weak egg, and bursting into rubble when an egg is strong
/// enough.
fn rockfalls(view: &GalleryView, out: &mut Vec<Vertex>, eye: Vec3) {
    let tick = view.tick;
    for (index, (b, state)) in view
        .layout()
        .boulders
        .iter()
        .zip(&view.boulders)
        .enumerate()
    {
        let across = Vec3::new(b.dir.z, 0., -b.dir.x);
        match *state {
            BoulderState::Waiting => {}
            BoulderState::Down { since, weak_at, .. } => {
                let age = tick.saturating_sub(since) as f32;
                let falling = 1. - (age / FALL_TICKS as f32).min(1.);
                let drop = Vec3::Y * 34. * falling * falling;
                let shake_age = tick.saturating_sub(weak_at);
                let shaking = weak_at != 0 && shake_age < 24;
                let shake = if shaking {
                    across * ((shake_age as f32 * 2.1).sin() * 0.25)
                } else {
                    Vec3::ZERO
                };
                let colour = if shaking && shake_age < 8 {
                    [0.95, 0.86, 0.74]
                } else {
                    STONE
                };
                for (k, (centre, r)) in pile(b).into_iter().enumerate() {
                    rock(out, centre + drop + shake, r, index * 31 + k, colour);
                }
                if falling <= 0. {
                    // A gold ring on the big rock's face: full gallop, aim here.
                    let pulse = 0.5 + 0.5 * (tick as f32 * 0.15).sin();
                    let centre = b.at + Vec3::Y * 2.9 - b.dir * 3.0 + shake;
                    let g = graphics(centre);
                    let mut toward = (eye - g).with_y(0.);
                    if toward.length_squared() < 0.01 {
                        toward = Vec3::Z;
                    }
                    let toward = toward.normalize();
                    let right = Vec3::Y.cross(toward);
                    let ring = [GOLD[0], GOLD[1] * (0.8 + 0.2 * pulse), GOLD[2] * pulse];
                    for (k, (colour, radius)) in
                        [(ring, 1.2), (STONE, 0.95), (ring, 0.55), (STONE, 0.3)]
                            .into_iter()
                            .enumerate()
                    {
                        disc(
                            out,
                            g + toward * (0.01 * k as f32),
                            right,
                            Vec3::Y,
                            radius,
                            colour,
                            true,
                        );
                    }
                }
            }
            BoulderState::Blocked { .. } => {
                for (k, (centre, r)) in pile(b).into_iter().enumerate() {
                    rock(out, centre, r, index * 31 + k, STONE);
                }
            }
            BoulderState::Smashed { at, .. } => {
                // Every rock bursts into pieces that fly, fall and lie as rubble.
                let age = tick.saturating_sub(at) as f32 / 60.;
                for (k, (centre, r)) in pile(b).into_iter().enumerate() {
                    for piece in 0..5 {
                        let seed = (index * 131 + k * 17 + piece * 7) as f32;
                        let heading = seed * 2.399;
                        let spread = Vec3::new(heading.cos(), 0., heading.sin());
                        let speed = 5. + 6. * (seed * 0.61).sin().abs();
                        let up = 6. + 6. * (seed * 1.37).cos().abs();
                        let start = centre + spread * r * 0.5;
                        // Land when it comes back to the floor; stay there.
                        let land = (up + (up * up + 46. * (start.y - b.at.y)).sqrt()) / 23.;
                        let t = age.min(land);
                        let p = start + spread * speed * t + Vec3::Y * (up * t - 11.5 * t * t);
                        let size = r * (0.22 + 0.12 * (seed * 0.9).sin().abs());
                        let p = p.with_y(p.y.max(b.at.y + size * 0.6));
                        rock(out, p, size, index * 31 + k * 5 + piece, STONE);
                    }
                }
            }
        }
    }
}

/// A rough low-poly rock: an icosahedron with its corners pushed about.
fn rock(out: &mut Vec<Vertex>, centre: Vec3, radius: f32, seed: usize, colour: [f32; 3]) {
    let t = (1. + 5f32.sqrt()) / 2.;
    let corners = [
        [-1., t, 0.],
        [1., t, 0.],
        [-1., -t, 0.],
        [1., -t, 0.],
        [0., -1., t],
        [0., 1., t],
        [0., -1., -t],
        [0., 1., -t],
        [t, 0., -1.],
        [t, 0., 1.],
        [-t, 0., -1.],
        [-t, 0., 1.],
    ];
    const FACES: [[usize; 3]; 20] = [
        [0, 11, 5],
        [0, 5, 1],
        [0, 1, 7],
        [0, 7, 10],
        [0, 10, 11],
        [1, 5, 9],
        [5, 11, 4],
        [11, 10, 2],
        [10, 7, 6],
        [7, 1, 8],
        [3, 9, 4],
        [3, 4, 2],
        [3, 2, 6],
        [3, 6, 8],
        [3, 8, 9],
        [4, 9, 5],
        [2, 4, 11],
        [6, 2, 10],
        [8, 6, 7],
        [9, 8, 1],
    ];
    let c = graphics(centre);
    let points: Vec<Vec3> = corners
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let h = |k: usize| ((seed * 131 + i * 17 + k * 7) as f32 * 1.713).sin().abs();
            let jitter = 0.62 + 0.5 * h(0);
            // Squat and lopsided, as fallen rock lies.
            let v = Vec3::from_array(*p).normalize() * radius * jitter;
            let lean = 0.25 * (h(1) - 0.5);
            c + Vec3::new(
                v.x * (1. + lean),
                v.y * (0.7 + 0.2 * h(2)),
                v.z * (1. - lean),
            )
        })
        .collect();
    for [a, b, d] in FACES {
        let (pa, mut pb, mut pd) = (points[a], points[b], points[d]);
        // Face outward, whichever way the corners came.
        if (pb - pa).cross(pd - pa).dot(pa - c) < 0. {
            std::mem::swap(&mut pb, &mut pd);
        }
        // Each facet a shade of its own, lighter facing up, like weathered rock.
        let facing = (pb - pa).cross(pd - pa).normalize_or_zero().y;
        let shade = 0.86 + 0.14 * facing + 0.06 * ((seed + a * 3 + b) as f32 * 2.3).sin();
        tri(out, pa, pb, pd, colour.map(|c| (c * shade).min(1.)), 4.);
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
