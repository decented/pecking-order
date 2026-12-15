//! Non-colliding stadium dressing beyond the runners' lanes. All coordinates are in render space.
use super::{Vertex, beam, quad, tri};
use glam::Vec3;
use peck_session::ArenaId;

const COAL: [f32; 3] = [0.12, 0.20, 0.23];
const CREAM: [f32; 3] = [0.99, 0.90, 0.70];
fn glyph(c: char) -> [u8; 7] {
    match c {
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '3' => [30, 1, 1, 14, 1, 1, 30],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 16, 30, 1, 1, 30],
        '6' => [14, 16, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 1, 14],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'L' => [16, 16, 16, 16, 16, 16, 31],
        'F' => [31, 16, 16, 30, 16, 16, 16],
        'N' => [17, 25, 25, 21, 19, 19, 17],
        'D' => [30, 17, 17, 17, 17, 17, 30],
        'G' => [15, 16, 16, 19, 17, 17, 15],
        'T' => [31, 4, 4, 4, 4, 4, 4],
        'H' => [17, 17, 17, 31, 17, 17, 17],
        'E' => [31, 16, 16, 30, 16, 16, 31],
        'C' => [15, 16, 16, 16, 16, 16, 15],
        'O' => [14, 17, 17, 17, 17, 17, 14],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'I' => [31, 4, 4, 4, 4, 4, 31],
        'S' => [15, 16, 16, 14, 1, 1, 30],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        'B' => [30, 17, 17, 30, 17, 17, 30],
        'K' => [17, 18, 20, 24, 20, 18, 17],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'V' => [17, 17, 17, 17, 17, 10, 4],
        'W' => [17, 17, 17, 21, 21, 27, 17],
        'X' => [17, 17, 10, 4, 10, 17, 17],
        'Y' => [17, 17, 10, 4, 4, 4, 4],
        'J' => [7, 2, 2, 2, 2, 18, 12],
        _ => [0; 7],
    }
}
/// Block letters for other dressings: see [`lettering`].
pub(super) fn letters(
    v: &mut Vec<Vertex>,
    center: Vec3,
    advance: Vec3,
    unit: f32,
    title: &str,
    col: [f32; 3],
) {
    lettering(v, center, advance, unit, title, col);
}
fn lettering(
    v: &mut Vec<Vertex>,
    center: Vec3,
    advance: Vec3,
    unit: f32,
    title: &str,
    col: [f32; 3],
) {
    let dx = advance * unit;
    let dy = Vec3::Y * unit;
    let start = center - dx * (title.chars().count() as f32 * 3. - 0.5) + dy * 3.;
    for (i, c) in title.chars().enumerate() {
        for (j, row) in glyph(c).into_iter().enumerate() {
            for k in 0..5 {
                if row & (16 >> k) == 0 {
                    continue;
                }
                let p = start + dx * (i * 6 + k) as f32 - dy * j as f32;
                quad(v, [p, p + dx, p + dx + dy, p + dy], col, 4.);
            }
        }
    }
}
type Paint = [f32; 3];
const STEEL: Paint = [0.19, 0.27, 0.27];
const RUST: Paint = [0.63, 0.25, 0.15];
const SEA: Paint = [0.21, 0.47, 0.45];
const LINEN: Paint = [0.94, 0.84, 0.63];

fn slab(v: &mut Vec<Vertex>, lo: Vec3, hi: Vec3, color: Paint) {
    let p = |x, y, z| Vec3::new(x, y, z);
    let [a, b, c, d] = [
        p(lo.x, lo.y, lo.z),
        p(hi.x, lo.y, lo.z),
        p(hi.x, lo.y, hi.z),
        p(lo.x, lo.y, hi.z),
    ];
    let up = Vec3::Y * (hi.y - lo.y);
    for (x, y) in [(b, a), (c, b), (d, c), (a, d)] {
        quad(v, [x, y, y + up, x + up], color, 4.);
    }
    quad(v, [d + up, c + up, b + up, a + up], color, 4.);
    quad(v, [a, b, c, d], color, 4.);
}
fn drum(v: &mut Vec<Vertex>, center: Vec3, r0: f32, r1: f32, height: f32, color: Paint) {
    for j in 0..32 {
        let rim = |k: i32| {
            let a = k as f32 * std::f32::consts::TAU / 32.;
            Vec3::new(a.cos(), 0., a.sin())
        };
        let up = Vec3::Y * height;
        let (a, b) = (rim(j), rim(j + 1));
        quad(
            v,
            [
                center + b * r0,
                center + a * r0,
                center + a * r1 + up,
                center + b * r1 + up,
            ],
            color,
            4.,
        );
        tri(
            v,
            center + up,
            center + b * r1 + up,
            center + a * r1 + up,
            color,
            4.,
        );
    }
}
// A cantilever keeps the finishing clock clear of every racing line.
fn finish_clock(v: &mut Vec<Vertex>) {
    let o = Vec3::new(24., 0., -119.);
    for x in [-7.5, 7.5] {
        beam(
            v,
            o + Vec3::new(x, 13., 0.),
            o + Vec3::new(x * 0.58, 31., 0.),
            0.57,
            STEEL,
        );
        beam(
            v,
            o + Vec3::new(x, 13., 0.),
            o + Vec3::new(-x * 0.58, 28., 0.),
            0.26,
            RUST,
        );
    }
    let hub = o + Vec3::new(0., 33., 0.);
    let angle = |t: f32| Vec3::new(t.sin(), t.cos(), 0.);
    for i in 0..48 {
        let a = angle(i as f32 * std::f32::consts::TAU / 48.);
        let b = angle((i + 1) as f32 * std::f32::consts::TAU / 48.);
        quad(
            v,
            [
                hub + a * 7.4,
                hub + b * 7.4,
                hub + b * 7.4 - Vec3::Z * 1.4,
                hub + a * 7.4 - Vec3::Z * 1.4,
            ],
            STEEL,
            4.,
        );
        for (z, sign) in [(0.02, 1.), (-1.42, -1.)] {
            let front = hub + Vec3::Z * z;
            tri(v, front, front + b * 6.75, front + a * 6.75, LINEN, 4.);
            quad(
                v,
                [
                    front + a * 6.75,
                    front + b * 6.75,
                    front + b * 7.4,
                    front + a * 7.4,
                ],
                RUST,
                4.,
            );
            if i % 4 == 0 {
                beam(
                    v,
                    front + a * 5.35 + Vec3::Z * sign * 0.14,
                    front + a * 6.45 + Vec3::Z * sign * 0.14,
                    0.17,
                    COAL,
                );
            }
        }
    }
    for z in [0.30, -1.70] {
        let face = hub + Vec3::Z * z;
        beam(
            v,
            face - angle(-0.8) * 1.1,
            face + angle(-0.8) * 3.6,
            0.28,
            COAL,
        );
        beam(
            v,
            face - angle(0.98) * 1.2,
            face + angle(0.98) * 5.3,
            0.20,
            COAL,
        );
    }
}

// A deep, pierced sandstone fin; the front, soffit and far rim have different profiles.
fn gorge_window(v: &mut Vec<Vertex>) {
    let outside = [
        (-47., -3.),
        (-28., -3.),
        (4., -3.),
        (43., -3.),
        (45., 12.),
        (32., 20.),
        (28., 37.),
        (19., 43.),
        (9., 43.),
        (1., 51.),
        (-17., 54.),
        (-24., 50.),
        (-28., 37.),
        (-35., 26.),
        (-40., 17.),
    ];
    let inside = [
        (-17., 15.),
        (-11., 12.),
        (1., 12.),
        (11., 14.),
        (16., 17.),
        (17., 21.),
        (15., 25.),
        (10., 28.),
        (5., 29.),
        (-1., 31.),
        (-8., 30.),
        (-13., 28.),
        (-15., 25.),
        (-18., 22.),
        (-19., 19.),
    ];
    let point = |i: usize, band: usize| {
        let (x, y) = outside[i];
        let (u, h) = inside[i];
        let (t, z) = [
            (0., -10.),
            (0.12, -6.2),
            (0.76, 0.3),
            (1., -1.8),
            (1., -10.),
            (0.83, -15.),
            (0., -18.),
        ][band];
        let irregular = (i as f32 * 2.39).sin();
        Vec3::new(
            17. + x + (u - x) * t,
            y + (h - y) * t,
            -129. + z + irregular * 1.3 + x * 0.17,
        )
    };
    let paints = [
        [0.53, 0.30, 0.22],
        [0.69, 0.40, 0.27],
        [0.83, 0.56, 0.36],
        [0.47, 0.30, 0.26],
        [0.65, 0.38, 0.27],
        [0.69, 0.42, 0.32],
        [0.56, 0.34, 0.28],
    ];
    for i in 0..outside.len() {
        let j = (i + 1) % outside.len();
        for (k, color) in paints.into_iter().enumerate() {
            let next = (k + 1) % paints.len();
            quad(
                v,
                [point(i, k), point(j, k), point(j, next), point(i, next)],
                color,
                13.,
            );
        }
    }
}

fn baobab(v: &mut Vec<Vertex>) {
    let at = Vec3::new(-16., -2., -124.);
    let bark = [0.45, 0.36, 0.29];
    let wood = |v: &mut Vec<Vertex>, a: Vec3, b: Vec3, r0: f32, r1: f32| {
        let axis = (b - a).normalize();
        let u = axis.any_orthonormal_vector();
        let w = axis.cross(u);
        let ring = |k: i32| {
            let t = k as f32 * std::f32::consts::TAU / 12.;
            u * t.cos() + w * t.sin()
        };
        for k in 0..12 {
            let p = ring(k);
            let q = ring(k + 1);
            quad(
                v,
                [a + p * r0, a + q * r0, b + q * r1, b + p * r1],
                bark.map(|c| c * (0.97 + 0.065 * (k as f32 * 2.4).sin())),
                4.,
            );
        }
    };
    let hip = at + Vec3::new(1.2, 7., 0.);
    let fork = at + Vec3::new(-1., 19., 0.8);
    wood(v, at, hip, 6.8, 4.6);
    wood(v, hip, fork, 4.6, 3.35);
    for k in 0..9 {
        let a = k as f32 * 2.39996;
        let u = Vec3::new(a.cos(), 0., a.sin());
        let w = Vec3::new(-u.z, 0., u.x);
        wood(v, at + u * 10., hip, 1.3, 2.6);
        let elbow = fork + u * (4. + a.cos()) + Vec3::Y * (4. + 2. * a.sin());
        let end = elbow + u * (5. + 2. * a.sin()) + Vec3::Y * (3. + 2. * a.cos());
        wood(v, fork - Vec3::Y * 2., elbow, 2.5, 1.7);
        wood(v, elbow, end, 1.7, 1.12);
        for side in [-1., 1.] {
            let limb = end + w * side * 3.5 + u * 2.5 + Vec3::Y * (4. + 1.6 * (a + side).sin());
            wood(v, end, limb, 1.13, 0.48);
            canopy(v, limb, 4.4 + 0.8 * a.sin(), a + side, [0.30, 0.39, 0.20]);
        }
    }
}

fn grass_verges(v: &mut Vec<Vertex>) {
    // Clusters follow the shoulders of the dry track and leave its centre readable.
    for i in 0..680 {
        let f = i as f32;
        let z = -101. + (f * 0.618034).fract() * 202.;
        let x = 8. * (z * 0.057).sin()
            + if i % 2 == 0 { 1. } else { -1. } * (8. + 44. * (f * 0.4142135).fract().powi(2));
        let height = 0.23 + 0.42 * (f * 0.73205).fract();
        for j in 0..5 {
            let a = f * 1.7 + j as f32 * 2.40;
            let foot = Vec3::new(x + a.sin() * 0.38, 0.04, z + a.cos() * 0.43);
            let wide = Vec3::new(a.cos(), 0., a.sin()) * 0.06;
            let top = foot + Vec3::new(0.21 + a.sin() * 0.20, height, 0.09 + a.cos() * 0.21);
            tri(
                v,
                foot - wide,
                foot + wide,
                top,
                [0.60 + 0.10 * a.sin(), 0.54 + 0.08 * a.sin(), 0.27],
                25.,
            );
        }
    }
}

fn water_tower(v: &mut Vec<Vertex>) {
    let base = Vec3::new(-73., 0., -47.);
    for j in 0..6 {
        let radial = |n: i32| {
            let a = n as f32 * std::f32::consts::TAU / 6.;
            Vec3::new(a.cos(), 0., a.sin())
        };
        let leg = |n: i32, y: f32| base + radial(n) * (5.9 - y * 0.073) + Vec3::Y * y;
        beam(v, leg(j, 0.), leg(j, 24.), 0.24, STEEL);
        for h in [1., 9., 17.] {
            beam(v, leg(j, h), leg(j + 1, h + 7.), 0.085, STEEL);
            beam(v, leg(j + 1, h), leg(j, h + 7.), 0.085, STEEL);
            beam(v, leg(j, h), leg(j + 1, h), 0.14, STEEL);
        }
    }
    for (y, r0, r1, h, col) in [
        (22., 2.1, 6.1, 3., RUST),
        (25., 6.1, 6.1, 2.1, SEA),
        (27.1, 6.13, 6.13, 2.4, LINEN),
        (29.5, 6.1, 6.1, 2.2, SEA),
        (31.7, 6.45, 0.42, 2.9, RUST),
    ] {
        drum(v, base + Vec3::Y * y, r0, r1, h, col);
    }
    for y in [25.1, 27., 29.55, 31.6] {
        drum(v, base + Vec3::Y * y, 6.2, 6.2, 0.12, STEEL);
    }
    beam(v, base + Vec3::Y * 34., base + Vec3::Y * 37., 0.075, STEEL);
}
fn grandstand(v: &mut Vec<Vertex>) {
    // The bleachers rise away from the straight. A deep cantilevered roof
    // shades the seats; its exposed Warren trusses read from the other bank.
    for j in 0..9 {
        let x = 70. + j as f32 * 1.48;
        let h = 2.1 + j as f32 * 0.78;
        slab(
            v,
            Vec3::new(x, h - 0.55, -47.),
            Vec3::new(x + 1.48, h, 40.),
            // Muted risers under the roof. Bright linen across every
            // other row used to cut straight through distant silhouettes.
            if j % 3 == 0 {
                [0.40, 0.32, 0.26]
            } else {
                [0.45, 0.44, 0.37]
            },
        );
        for bay in 0..10 {
            let z = -45. + bay as f32 * 8.4;
            slab(
                v,
                Vec3::new(x + 0.45, h, z),
                Vec3::new(x + 0.76, h + 0.38, z + 6.6),
                stand_club(bay),
            );
        }
    }
    for j in 0..9 {
        let z = -47. + j as f32 * 10.85;
        beam(
            v,
            Vec3::new(83., 0., z),
            Vec3::new(83., 17., z),
            0.26,
            STEEL,
        );
        beam(
            v,
            Vec3::new(82.9, 10., z),
            Vec3::new(72., 16.2, z),
            0.19,
            STEEL,
        );
        beam(
            v,
            Vec3::new(69., 16.6, z),
            Vec3::new(86., 15.6, z),
            0.19,
            STEEL,
        );
        beam(
            v,
            Vec3::new(69., 16.6, z),
            Vec3::new(84., 13.4, z),
            0.16,
            STEEL,
        );
        for k in 0..5 {
            let x = 70. + k as f32 * 2.7;
            beam(
                v,
                Vec3::new(x, 16.5 - (x - 69.) * 0.06, z),
                Vec3::new(x + 2.7, 16.5 - (x + 2.7 - 69.) * 0.21, z),
                0.07,
                STEEL,
            );
        }
    }
    for k in 0..54 {
        let z = -49. + k as f32 * 1.7;
        let p = Vec3::new(68., 16.8, z);
        let width = Vec3::new(18., -1.12, 0.);
        quad(
            v,
            [p, p + Vec3::Z * 1.71, p + width + Vec3::Z * 1.71, p + width],
            if k % 5 == 0 {
                [0.77, 0.77, 0.63]
            } else {
                LINEN
            },
            4.,
        );
    }
    slab(
        v,
        Vec3::new(67.9, 15.98, -49.),
        Vec3::new(68.12, 16.85, 42.8),
        SEA,
    );
}
// Fans carry per-vertex animation data in the crease attribute (the shader ignores it for
// unmarked edges): x is the height above the seat, y how far the vertex lifts when the arm
// goes up, z a per-fan seed and w how strongly a raised arm waves. Kind 27 sways, bounces and
// cheers in the vertex shader, so the whole crowd costs no CPU time per frame.
// The kind also sets the lowest detail tier that draws a quad: FAN on every preset, FAN_LOW
// from Low up and FAN_FULL from Medium up.
const FAN: f32 = 27.;
const FAN_LOW: f32 = 28.;
const FAN_FULL: f32 = 30.;
const SKIN: [Paint; 6] = [
    [0.36, 0.22, 0.15],
    [0.57, 0.36, 0.24],
    [0.74, 0.54, 0.39],
    [0.89, 0.71, 0.52],
    [0.95, 0.80, 0.66],
    [0.46, 0.29, 0.20],
];
const HAIR: [Paint; 6] = [
    [0.09, 0.07, 0.06],
    [0.25, 0.15, 0.09],
    [0.45, 0.29, 0.14],
    [0.78, 0.62, 0.32],
    [0.62, 0.61, 0.58],
    [0.55, 0.20, 0.10],
];
const CLOTHES: [Paint; 14] = [
    COAL,
    SEA,
    RUST,
    LINEN,
    [0.46, 0.33, 0.29],
    [0.73, 0.51, 0.23],
    [0.85, 0.36, 0.25],
    [0.24, 0.52, 0.72],
    [0.91, 0.80, 0.34],
    [0.82, 0.82, 0.78],
    [0.50, 0.22, 0.32],
    [0.31, 0.42, 0.26],
    [0.95, 0.55, 0.20],
    [0.13, 0.30, 0.34],
];
const TROUSERS: [Paint; 4] = [
    [0.18, 0.24, 0.33],
    [0.14, 0.14, 0.15],
    [0.42, 0.36, 0.26],
    [0.28, 0.34, 0.25],
];
fn mix32(mut x: u32) -> u32 {
    x = x.wrapping_mul(0x9E37_79B1);
    x ^= x >> 15;
    x = x.wrapping_mul(0x85EB_CA77);
    x ^ (x >> 13)
}
/// One fan quad. `out` fixes the visible side so the lighting normal faces the track.
#[allow(clippy::too_many_arguments)]
fn fan_quad(
    v: &mut Vec<Vertex>,
    seat: f32,
    seed: f32,
    p: [Vec3; 4],
    arm: [f32; 4],
    wave: [f32; 4],
    col: [Paint; 4],
    out: Vec3,
    kind: f32,
) {
    let mut n = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
    let order = if n.dot(out) < 0. {
        n = -n;
        [0, 3, 2, 1]
    } else {
        [0, 1, 2, 3]
    };
    for k in [0, 1, 2, 2, 3, 0] {
        let i = order[k];
        v.push(Vertex {
            p: p[i].to_array(),
            n: n.to_array(),
            rgb: col[i],
            kind,
            crease: [
                ((p[i].y - seat) * 255.).clamp(0., 255.) as u8,
                (arm[i] * 255.) as u8,
                (seed * 255.) as u8,
                (wave[i] * 229.) as u8,
            ],
        });
    }
}
/// Blocks of supporters wear the same club colours as their bench.
/// Keep the closest rows quiet behind riders, with a looser palette
/// under the high roof. This is baked into the existing fan vertices.
fn stand_club(bay: u32) -> Paint {
    if (bay / 3).is_multiple_of(2) {
        [0.22, 0.39, 0.4]
    } else {
        [0.5, 0.29, 0.22]
    }
}

fn supporter_colours(row: u32, bay: u32, h: u32) -> (Paint, Paint) {
    let clothes = |shift: u32| CLOTHES[((h >> shift) % CLOTHES.len() as u32) as usize];
    let club = Vec3::from(stand_club(bay));
    let shade = 0.92 + (h & 15) as f32 * 0.012;
    let individual = 0.18 + 0.032 * row as f32;
    let coat = club.lerp(clothes(5).into(), individual) * shade;
    let trim = club.lerp(clothes(20).into(), individual + 0.12);
    (coat.to_array(), trim.to_array())
}

/// A seated or standing fan at the centre of a seat. `h` is a hash that picks the silhouette.
fn fan(v: &mut Vec<Vertex>, bench: Vec3, tread: f32, h: u32, section: Option<(u32, u32)>) {
    let pick = |shift: u32, n: u32| ((h >> shift) % n) as usize;
    let seed = (h & 255) as f32 / 255.;
    let standing = pick(8, 9) == 0;
    let kid = !standing && pick(12, 8) == 0;
    let scale = if kid {
        0.74
    } else {
        0.93 + pick(14, 6) as f32 * 0.027
    };
    let (coat, trim) = match section {
        Some((row, bay)) => supporter_colours(row, bay, h),
        None => (CLOTHES[pick(5, 14)], CLOTHES[pick(20, 14)]),
    };
    let skin = SKIN[pick(9, 6)];
    let hair = HAIR[pick(17, 6)];
    let hips = if standing { tread + 0.46 } else { bench.y };
    let c = Vec3::new(
        bench.x - 0.02 + if standing { 0.45 } else { 0. },
        hips,
        bench.z,
    );
    let seat_ref = if standing { tread } else { bench.y };
    let at = |x: f32, y: f32, z: f32| c + Vec3::new(x, y, z);
    let (th, bw, sw) = (0.44 * scale, 0.165 * scale, 0.20 * scale);
    let (xf, xb) = (-0.11, 0.11);
    let (hh, hw) = (0.21 * scale, 0.095 * scale);
    let flat = [0.; 4];
    let quad4 = |v: &mut Vec<Vertex>, p: [Vec3; 4], col: Paint, out: Vec3, kind: f32| {
        fan_quad(v, seat_ref, seed, p, flat, flat, [col; 4], out, kind)
    };
    // Legs and lap: a thigh across the front of the seat and a shin down to the tread.
    let trousers = TROUSERS[pick(2, 4)];
    if standing {
        quad4(
            v,
            [
                at(xf, -0.46, -bw),
                at(xf, -0.46, bw),
                at(xf, 0., bw),
                at(xf, 0., -bw),
            ],
            trousers,
            -Vec3::X,
            FAN_LOW,
        );
    } else {
        quad4(
            v,
            [
                at(xf, 0.01, -bw),
                at(xf, 0.01, bw),
                at(-0.30, 0.01, bw),
                at(-0.30, 0.01, -bw),
            ],
            trousers,
            Vec3::Y,
            FAN_LOW,
        );
        quad4(
            v,
            [
                at(-0.30, tread - hips, -bw * 0.9),
                at(-0.30, tread - hips, bw * 0.9),
                at(-0.30, 0.01, bw),
                at(-0.30, 0.01, -bw),
            ],
            trousers,
            -Vec3::X,
            FAN_LOW,
        );
    }
    // Torso: front and both flanks. The head and shoulders hide the top from the track.
    quad4(
        v,
        [
            at(xf, 0., -bw),
            at(xf, 0., bw),
            at(xf, th, sw),
            at(xf, th, -sw),
        ],
        coat,
        -Vec3::X,
        FAN,
    );
    for s in [-1., 1.] {
        quad4(
            v,
            [
                at(xf, 0., s * bw),
                at(xb, 0., s * bw),
                at(xb, th, s * sw),
                at(xf, th, s * sw),
            ],
            coat,
            Vec3::Z * s,
            FAN_FULL,
        );
    }
    // A scarf in club colours across some chests.
    if pick(24, 4) == 0 {
        quad4(
            v,
            [
                at(xf - 0.004, th * 0.62, -bw * 1.1),
                at(xf - 0.004, th * 0.62, bw * 1.1),
                at(xf - 0.004, th * 0.82, sw),
                at(xf - 0.004, th * 0.82, -sw),
            ],
            trim,
            -Vec3::X,
            FAN_FULL,
        );
    }
    // Head.
    let top = th + hh;
    let hx = 0.085 * scale / 0.93;
    quad4(
        v,
        [
            at(-hx, th, -hw),
            at(-hx, th, hw),
            at(-hx, top, hw),
            at(-hx, top, -hw),
        ],
        skin,
        -Vec3::X,
        FAN,
    );
    for s in [-1., 1.] {
        quad4(
            v,
            [
                at(-hx, th, s * hw),
                at(hx, th, s * hw),
                at(hx, top, s * hw),
                at(-hx, top, s * hw),
            ],
            if pick(4, 3) == 0 { skin } else { hair },
            Vec3::Z * s,
            FAN_FULL,
        );
    }
    let bald = pick(26, 12) == 0;
    quad4(
        v,
        [
            at(-hx, top, -hw),
            at(-hx, top, hw),
            at(hx, top, hw),
            at(hx, top, -hw),
        ],
        if bald { skin } else { hair },
        Vec3::Y,
        FAN_LOW,
    );
    // Headgear: none, cap, sun hat, beanie or a tall flat cap.
    let hat = if kid { pick(28, 2) * 2 } else { pick(28, 6) };
    let crown = |v: &mut Vec<Vertex>, lo: f32, hi: f32, half: f32, depth: f32, col: Paint| {
        quad4(
            v,
            [
                at(-depth, th + lo, -half),
                at(-depth, th + lo, half),
                at(-depth, th + hi, half),
                at(-depth, th + hi, -half),
            ],
            col,
            -Vec3::X,
            FAN_LOW,
        );
        for s in [-1., 1.] {
            quad4(
                v,
                [
                    at(-depth, th + lo, s * half),
                    at(depth, th + lo, s * half),
                    at(depth, th + hi, s * half),
                    at(-depth, th + hi, s * half),
                ],
                col,
                Vec3::Z * s,
                FAN_FULL,
            );
        }
        quad4(
            v,
            [
                at(-depth, th + hi, -half),
                at(-depth, th + hi, half),
                at(depth, th + hi, half),
                at(depth, th + hi, -half),
            ],
            col,
            Vec3::Y,
            FAN_LOW,
        );
    };
    let hatcol = [trim, COAL, LINEN, RUST, SEA, coat][pick(1, 6)];
    match hat {
        1 | 5 => {
            crown(v, hh * 0.62, hh + 0.04, hw + 0.012, hx + 0.012, hatcol);
            quad4(
                v,
                [
                    at(-hx - 0.1, th + hh * 0.66, -0.07),
                    at(-hx - 0.1, th + hh * 0.66, 0.07),
                    at(-hx, th + hh * 0.64, 0.08),
                    at(-hx, th + hh * 0.64, -0.08),
                ],
                hatcol,
                Vec3::Y,
                FAN_LOW,
            );
        }
        2 => {
            crown(v, hh * 0.82, hh + 0.09, 0.085, 0.085, hatcol);
            quad4(
                v,
                [
                    at(-0.23, th + hh * 0.82, -0.23),
                    at(-0.23, th + hh * 0.82, 0.23),
                    at(0.23, th + hh * 0.82, 0.23),
                    at(0.23, th + hh * 0.82, -0.23),
                ],
                LINEN,
                Vec3::Y,
                FAN_LOW,
            );
        }
        3 => crown(v, hh * 0.58, hh + 0.05, hw + 0.016, hx + 0.016, hatcol),
        4 => crown(v, hh * 0.8, hh + 0.15, 0.075, 0.075, hatcol),
        _ => {}
    }
    // Arms: a sleeve fading to a hand. Some fans already have an arm up, waving.
    let raise = match pick(30, 10) {
        0 => 1,
        1 => 2,
        _ => 0,
    };
    for (i, s) in [-1., 1.].into_iter().enumerate() {
        let up = raise == 2 || (raise == 1 && i == 0);
        let shoulder = at(-0.02, th * 0.9, s * (sw + 0.01));
        let hand = if up {
            at(-0.03, top + 0.2 * scale + 0.12, s * (sw + 0.09))
        } else {
            at(-0.09, th * 0.38, s * (sw + 0.02))
        };
        let (arm, wave) = if up { (0.2, 0.9) } else { (1., 0.) };
        let sleeve = if pick(3, 4) == 0 { skin } else { coat };
        fan_quad(
            v,
            seat_ref,
            seed,
            [
                shoulder - Vec3::Z * 0.034,
                shoulder + Vec3::Z * 0.034,
                hand + Vec3::Z * 0.034,
                hand - Vec3::Z * 0.034,
            ],
            [0., 0., arm, arm],
            [0., 0., wave, wave],
            [sleeve, sleeve, skin, skin],
            -Vec3::X,
            FAN_LOW,
        );
        // Half the fans with an arm up wave a club flag on a stick. It shares the hand's
        // lift and swing, so the shader waves it with the arm; it reads from across the track.
        if up && i == 0 && pick(19, 2) == 0 {
            let top = hand + Vec3::Y * 0.62;
            let mid = hand + Vec3::Y * 0.30;
            let fly = Vec3::Z * s * 0.44;
            let pole = [0.30, 0.22, 0.14];
            let (field, band) = FLAGS[pick(21, FLAGS.len() as u32)];
            let (arm, wave) = ([0.2; 4], [0.9; 4]);
            fan_quad(
                v,
                seat_ref,
                seed,
                [
                    hand - Vec3::Z * 0.012,
                    hand + Vec3::Z * 0.012,
                    top + Vec3::Z * 0.012,
                    top - Vec3::Z * 0.012,
                ],
                arm,
                wave,
                [pole; 4],
                -Vec3::X,
                FAN_LOW,
            );
            let edge = |f: f32| mid.lerp(top, f);
            for (lo, hi, col) in [(0., 0.5, band), (0.5, 1., field)] {
                fan_quad(
                    v,
                    seat_ref,
                    seed,
                    [
                        edge(lo) - Vec3::X * 0.006,
                        edge(lo) + fly - Vec3::X * 0.006 - Vec3::Y * 0.05 * (1. - lo),
                        edge(hi) + fly - Vec3::X * 0.006 - Vec3::Y * 0.05 * (1. - hi),
                        edge(hi) - Vec3::X * 0.006,
                    ],
                    arm,
                    wave,
                    [col; 4],
                    -Vec3::X,
                    FAN_LOW,
                );
            }
        }
    }
}
/// Club colours for the flags in the stands: field over band.
const FLAGS: [(Paint, Paint); 6] = [
    (RUST, LINEN),
    (SEA, LINEN),
    ([0.91, 0.80, 0.34], COAL),
    ([0.24, 0.52, 0.72], [0.95, 0.95, 0.92]),
    ([0.85, 0.36, 0.25], [0.91, 0.80, 0.34]),
    ([0.50, 0.22, 0.32], LINEN),
];
/// The crowd ordered by detail tier: the quads every preset draws, then Low's, then the
/// Medium-only quads. Returns how many trailing vertices Ultra low and Low leave out.
pub(super) fn crowd_tiers(v: &mut Vec<Vertex>) -> [usize; 2] {
    let mut fans = Vec::new();
    crowd(&mut fans);
    // A stable sort keeps each quad's six corners together and every quad that a fan adds
    // on top of another (a scarf, a hat) still after it.
    fans.sort_by_key(|x| x.kind as u32);
    let full = fans.iter().filter(|x| x.kind == FAN_FULL).count();
    let low = fans.iter().filter(|x| x.kind == FAN_LOW).count();
    v.extend(fans);
    [full + low, full]
}
/// Cover skins, sponsor boards and the life outside the nets: drawn from Medium up.
pub(super) fn trackside(v: &mut Vec<Vertex>) {
    cover_skins(v);
    sponsor_boards(v);
    outside_life(v);
    salt_flats_outskirts(v);
}
/// Fill the bleachers with fans, leaving gaps. Returns the number of figures.
pub(super) fn crowd(v: &mut Vec<Vertex>) -> usize {
    let mut figures = 0;
    for j in 0..9u32 {
        let x = 70. + j as f32 * 1.48;
        let h = 2.1 + j as f32 * 0.78;
        for bay in 0..10u32 {
            let z = -45. + bay as f32 * 8.4;
            for seat in 0..12u32 {
                let hash = mix32(j * 977 + bay * 131 + seat * 17 + 5);
                // The upper rows are thinner, as in a real match-day stand.
                if (hash >> 3) % 100 < 7 + j * 2 {
                    continue;
                }
                let bench = Vec3::new(x + 0.62, h + 0.38, z + 0.275 + seat as f32 * 0.55);
                fan(v, bench, h, mix32(hash ^ 0xA5A5_1234), Some((j, bay)));
                figures += 1;
            }
        }
    }
    figures
}
// ---- Trackside dressing -------------------------------------------------------------------
// Everything below either skins an existing collision hull (panels at most 4 cm proud of the
// surface), or stands outside the nets and walls. The unit test at the foot of the file checks
// each triangle against the course.json hulls.

/// A rectangular patch of a hull face. `e1` runs right, `e2` up (or along the long edge of a
/// top face) and `n` points out of the surface, so panels wind counter-clockwise from outside.
#[derive(Clone, Copy)]
struct Face {
    o: Vec3,
    e1: Vec3,
    e2: Vec3,
    n: Vec3,
    w: f32,
    h: f32,
}
impl Face {
    fn at(&self, u: f32, v: f32, off: f32) -> Vec3 {
        self.o + self.e1 * u + self.e2 * v + self.n * off
    }
    fn rect(
        &self,
        v: &mut Vec<Vertex>,
        u0: f32,
        v0: f32,
        u1: f32,
        v1: f32,
        off: f32,
        col: Paint,
        kind: f32,
    ) {
        quad(
            v,
            [
                self.at(u0, v0, off),
                self.at(u1, v0, off),
                self.at(u1, v1, off),
                self.at(u0, v1, off),
            ],
            col,
            kind,
        );
    }
}
/// The outward faces of a hull, in render space (the arena's z axis is mirrored on screen).
fn hull_faces(planes: &[[f32; 4]], vertices: &[Vec3]) -> Vec<Face> {
    let flip = |p: Vec3| Vec3::new(p.x, p.y, -p.z);
    let mut faces = Vec::new();
    for pl in planes {
        let n = flip(Vec3::new(pl[0], pl[1], pl[2])).normalize_or_zero();
        if n.y < -0.5 {
            continue;
        }
        let ring: Vec<Vec3> = vertices
            .iter()
            .map(|p| flip(*p))
            .filter(|p| (n.dot(*p) - pl[3]).abs() < 0.02)
            .collect();
        if ring.len() < 4 {
            continue;
        }
        let (e1, e2) = if n.y > 0.5 {
            // The longer of the two edges leaving the first corner (never the diagonal).
            let mut near: Vec<Vec3> = ring[1..].iter().map(|p| *p - ring[0]).collect();
            near.sort_by(|a, b| a.length_squared().total_cmp(&b.length_squared()));
            let long = if near[0].length_squared() >= near[1].length_squared() {
                near[0]
            } else {
                near[1]
            };
            let e1 = (long - n * long.dot(n)).normalize_or_zero();
            (e1, n.cross(e1))
        } else {
            (Vec3::Y.cross(n).normalize_or_zero(), Vec3::Y)
        };
        let span = |axis: Vec3| {
            ring.iter().fold((f32::MAX, f32::MIN), |(lo, hi), p| {
                (lo.min(p.dot(axis)), hi.max(p.dot(axis)))
            })
        };
        let ((a0, a1), (b0, b1)) = (span(e1), span(e2));
        let o = ring[0] + e1 * (a0 - ring[0].dot(e1)) + e2 * (b0 - ring[0].dot(e2));
        faces.push(Face {
            o,
            e1,
            e2,
            n,
            w: a1 - a0,
            h: b1 - b0,
        });
    }
    faces
}
const STRAW: [Paint; 4] = [
    [0.86, 0.72, 0.38],
    [0.80, 0.65, 0.32],
    [0.90, 0.78, 0.45],
    [0.74, 0.60, 0.30],
];
const TWINE: Paint = [0.22, 0.15, 0.10];
const PLY: [Paint; 4] = [
    [0.78, 0.58, 0.36],
    [0.72, 0.52, 0.31],
    [0.83, 0.65, 0.42],
    [0.68, 0.49, 0.30],
];
const BRANDS: [&str; 8] = [
    "PECK",
    "GRAIN",
    "SALT",
    "FEED CO",
    "NEST",
    "ROOST",
    "OATS",
    "HEN HOUSE",
];
/// Pixel lettering with horizontal runs merged, centred on (u, v) of a face.
fn stencil(
    v: &mut Vec<Vertex>,
    f: &Face,
    u: f32,
    vv: f32,
    unit: f32,
    text: &str,
    col: Paint,
    off: f32,
) {
    let glyphs: Vec<[u8; 7]> = text.chars().map(glyph).collect();
    let columns = glyphs.len() * 6 - 1;
    let u0 = u - columns as f32 * unit * 0.5;
    for row in 0..7 {
        let top = vv + 3.5 * unit - row as f32 * unit;
        let mut run: Option<usize> = None;
        for x in 0..=columns {
            let lit = x < columns && {
                let (i, k) = (x / 6, x % 6);
                k < 5 && glyphs[i][row] & (16 >> k) != 0
            };
            match (lit, run) {
                (true, None) => run = Some(x),
                (false, Some(s)) => {
                    f.rect(
                        v,
                        u0 + s as f32 * unit,
                        top - unit,
                        u0 + x as f32 * unit,
                        top,
                        off,
                        col,
                        4.,
                    );
                    run = None;
                }
                _ => {}
            }
        }
    }
}
fn hay_stack(v: &mut Vec<Vertex>, f: &Face, salt: u32) {
    if f.n.y > 0.5 {
        // A weighted tarpaulin over the top.
        f.rect(
            v,
            0.03,
            0.03,
            f.w - 0.03,
            f.h - 0.03,
            0.03,
            [0.17, 0.33, 0.36],
            4.,
        );
        for k in 1..4 {
            let at = f.w * k as f32 / 4.;
            f.rect(
                v,
                at - 0.05,
                0.03,
                at + 0.05,
                f.h - 0.03,
                0.038,
                [0.82, 0.76, 0.58],
                4.,
            );
        }
        return;
    }
    let rows = (f.h / 0.92).round().max(1.);
    let bh = f.h / rows;
    for r in 0..rows as u32 {
        let shift = if r % 2 == 0 { 0. } else { 0.7 };
        let (v0, v1) = (r as f32 * bh + 0.015, (r + 1) as f32 * bh - 0.015);
        let mut k = 0;
        loop {
            let start = k as f32 * 1.4 - shift;
            if start >= f.w {
                break;
            }
            let (a, b) = (
                (start + 0.015).max(0.015),
                (start + 1.4 - 0.015).min(f.w - 0.015),
            );
            if b - a > 0.2 {
                let col = STRAW[mix32(salt.wrapping_add(r * 31 + k * 7)) as usize % 4];
                f.rect(v, a, v0, b, v1, 0.026, col, 19.);
                for tie in [0.28, 0.72] {
                    let t = start + 1.4 * tie;
                    if t > a + 0.03 && t < b - 0.03 {
                        f.rect(
                            v,
                            t - 0.025,
                            v0 - 0.005,
                            t + 0.025,
                            v1 + 0.005,
                            0.034,
                            TWINE,
                            4.,
                        );
                    }
                }
            }
            k += 1;
        }
    }
}
fn crate_stack(v: &mut Vec<Vertex>, f: &Face, salt: u32) {
    if f.n.y > 0.5 {
        f.rect(
            v,
            0.03,
            0.03,
            f.w - 0.03,
            f.h - 0.03,
            0.03,
            PLY[(salt % 4) as usize],
            4.,
        );
        for e in [0.0, f.w - 0.3] {
            f.rect(
                v,
                e + 0.03,
                0.03,
                e + 0.3,
                f.h - 0.03,
                0.037,
                [0.30, 0.22, 0.15],
                4.,
            );
        }
        return;
    }
    let rows = (f.h / 2.4).round().max(1.);
    let ch = f.h / rows;
    let brand = BRANDS[(salt as usize) % BRANDS.len()];
    let dark = [0.27, 0.19, 0.13];
    let steel = [0.20, 0.25, 0.26];
    for r in 0..rows as u32 {
        let y0 = r as f32 * ch;
        let planks = (f.w / 0.62).round().max(2.);
        let pw = f.w / planks;
        for k in 0..planks as u32 {
            let col = PLY[mix32(salt.wrapping_mul(13).wrapping_add(r * 5 + k)) as usize % 4];
            f.rect(
                v,
                k as f32 * pw + 0.012,
                y0 + 0.02,
                (k + 1) as f32 * pw - 0.012,
                y0 + ch - 0.02,
                0.024,
                col,
                4.,
            );
        }
        // Frame battens, a diagonal brace and steel corner plates.
        f.rect(v, 0.02, y0 + 0.02, f.w - 0.02, y0 + 0.16, 0.032, dark, 4.);
        f.rect(
            v,
            0.02,
            y0 + ch - 0.16,
            f.w - 0.02,
            y0 + ch - 0.02,
            0.032,
            dark,
            4.,
        );
        for e in [0.02, f.w - 0.16] {
            f.rect(v, e, y0 + 0.02, e + 0.14, y0 + ch - 0.02, 0.032, dark, 4.);
        }
        let (a, b, c, d) = (
            f.at(0.16, y0 + 0.16, 0.036),
            f.at(0.16 + 0.2, y0 + 0.16, 0.036),
            f.at(f.w - 0.16, y0 + ch - 0.16, 0.036),
            f.at(f.w - 0.16 - 0.2, y0 + ch - 0.16, 0.036),
        );
        quad(v, [a, b, c, d], dark, 4.);
        for (cu, cv) in [
            (0.0, 0.0),
            (f.w - 0.26, 0.0),
            (0.0, ch - 0.26),
            (f.w - 0.26, ch - 0.26),
        ] {
            f.rect(
                v,
                cu + 0.02,
                y0 + cv + 0.02,
                cu + 0.26,
                y0 + cv + 0.26,
                0.04,
                steel,
                4.,
            );
        }
        if r == rows as u32 / 2 {
            let unit = ((f.w - 1.2) / (brand.len() as f32 * 6. - 1.)).min(0.1);
            f.rect(
                v,
                f.w * 0.5 - brand.len() as f32 * 3. * unit - 0.12,
                y0 + ch * 0.5 - 4.2 * unit,
                f.w * 0.5 + brand.len() as f32 * 3. * unit + 0.12,
                y0 + ch * 0.5 + 4.2 * unit,
                0.034,
                [0.90, 0.82, 0.62],
                4.,
            );
            stencil(
                v,
                f,
                f.w * 0.5,
                y0 + ch * 0.5,
                unit,
                brand,
                [0.62, 0.22, 0.14],
                0.04,
            );
        }
    }
}
fn timing_hut(v: &mut Vec<Vertex>, f: &Face, salt: u32) {
    let walls = [[0.94, 0.84, 0.63], [0.30, 0.52, 0.52], [0.86, 0.78, 0.60]][(salt % 3) as usize];
    if f.n.y > 0.5 {
        f.rect(
            v,
            0.03,
            0.03,
            f.w - 0.03,
            f.h - 0.03,
            0.03,
            [0.27, 0.28, 0.27],
            4.,
        );
        f.rect(
            v,
            0.1,
            f.h * 0.5 - 0.03,
            f.w - 0.1,
            f.h * 0.5 + 0.03,
            0.036,
            [0.9, 0.87, 0.75],
            4.,
        );
        return;
    }
    f.rect(v, 0.015, 0.015, f.w - 0.015, f.h - 0.015, 0.02, walls, 4.);
    // Cladding lines, a painted skirt and a roof lip.
    for k in 1..(f.h / 0.3) as u32 {
        f.rect(
            v,
            0.015,
            k as f32 * 0.3 - 0.008,
            f.w - 0.015,
            k as f32 * 0.3 + 0.008,
            0.026,
            [walls[0] * 0.82, walls[1] * 0.82, walls[2] * 0.82],
            4.,
        );
    }
    f.rect(
        v,
        0.015,
        0.015,
        f.w - 0.015,
        0.34,
        0.03,
        [0.63, 0.25, 0.15],
        4.,
    );
    f.rect(
        v,
        0.015,
        0.34,
        f.w - 0.015,
        0.40,
        0.03,
        [0.94, 0.84, 0.63],
        4.,
    );
    f.rect(
        v,
        0.015,
        f.h - 0.16,
        f.w - 0.015,
        f.h - 0.015,
        0.034,
        [0.19, 0.27, 0.27],
        4.,
    );
    let glass = [0.35, 0.50, 0.56];
    if f.w > 4. {
        // Long wall: a run of tinted windows under a sign.
        let n = 3;
        let pitch = (f.w - 0.8) / n as f32;
        for k in 0..n {
            let u = 0.4 + k as f32 * pitch;
            f.rect(
                v,
                u + 0.1,
                f.h * 0.38,
                u + pitch - 0.1,
                f.h * 0.68,
                0.03,
                [0.94, 0.9, 0.78],
                4.,
            );
            f.rect(
                v,
                u + 0.18,
                f.h * 0.38 + 0.08,
                u + pitch - 0.18,
                f.h * 0.68 - 0.08,
                0.036,
                glass,
                4.,
            );
            f.rect(
                v,
                u + pitch * 0.5 - 0.02,
                f.h * 0.38 + 0.08,
                u + pitch * 0.5 + 0.02,
                f.h * 0.68 - 0.08,
                0.04,
                [0.94, 0.9, 0.78],
                4.,
            );
        }
        f.rect(
            v,
            f.w * 0.5 - 1.2,
            f.h - 0.58,
            f.w * 0.5 + 1.2,
            f.h - 0.22,
            0.034,
            [0.12, 0.2, 0.23],
            4.,
        );
        stencil(
            v,
            f,
            f.w * 0.5,
            f.h - 0.4,
            0.045,
            "TIMING",
            [0.99, 0.9, 0.7],
            0.04,
        );
    } else {
        // Narrow wall: a door with a viewing pane.
        let c = f.w * 0.5;
        let d = (f.w * 0.38).min(0.5);
        f.rect(
            v,
            c - d,
            0.4,
            c + d,
            f.h - 0.55,
            0.03,
            [0.63, 0.25, 0.15],
            4.,
        );
        f.rect(
            v,
            c - d * 0.64,
            f.h * 0.5,
            c + d * 0.64,
            f.h - 0.75,
            0.036,
            glass,
            4.,
        );
        f.rect(
            v,
            c + d * 0.68,
            f.h * 0.38,
            c + d * 0.84,
            f.h * 0.38 + 0.2,
            0.038,
            [0.85, 0.82, 0.7],
            4.,
        );
    }
}
/// A wall of painted tyres: white and oxide rows on the long faces, black rubber at the ends.
fn tyre_wall(v: &mut Vec<Vertex>, f: &Face, salt: u32) {
    let rubber = [0.10, 0.10, 0.10];
    f.rect(v, 0.015, 0.015, f.w - 0.015, f.h - 0.015, 0.02, rubber, 4.);
    if f.n.y > 0.5 || f.w < 2. {
        return;
    }
    let rows = (f.h / 0.74).round().max(1.);
    let cols = (f.w / 0.74).round().max(1.);
    let (rh, cw) = (f.h / rows, f.w / cols);
    let r = rh.min(cw) * 0.5 - 0.02;
    for row in 0..rows as u32 {
        for col in 0..cols as u32 {
            let paint = if (row + salt) % 2 == 0 {
                [0.93, 0.88, 0.76]
            } else {
                [0.63, 0.25, 0.15]
            };
            let c = (
                (col as f32 + 0.5 + if row % 2 == 0 { 0. } else { 0.25 }) * cw,
                (row as f32 + 0.5) * rh,
            );
            if c.0 + r > f.w {
                continue;
            }
            let ring = |k: u32, radius: f32, off: f32| {
                let a = k as f32 * std::f32::consts::TAU / 8. + 0.3927;
                f.at(c.0 + a.cos() * radius, c.1 + a.sin() * radius, off)
            };
            for k in 0..8 {
                tri(
                    v,
                    f.at(c.0, c.1, 0.03),
                    ring(k, r, 0.03),
                    ring(k + 1, r, 0.03),
                    paint,
                    4.,
                );
                tri(
                    v,
                    f.at(c.0, c.1, 0.036),
                    ring(k, r * 0.42, 0.036),
                    ring(k + 1, r * 0.42, 0.036),
                    rubber,
                    4.,
                );
            }
        }
    }
}
/// Skin the cover hulls: stacks of hay bales, cargo-crate stacks, tyre walls and timing huts.
pub(super) fn cover_skins(v: &mut Vec<Vertex>) {
    let mut short = 0;
    let mut pylon = 0;
    for h in peck_session::ArenaId::Coop.hulls() {
        let screen = h.name.starts_with("COOP_Screen") || h.name.starts_with("COOP_BendScreen");
        if !screen && !h.name.starts_with("COL_Pylon") {
            continue;
        }
        let salt = mix32(
            h.name
                .bytes()
                .fold(7u32, |a, b| a.wrapping_mul(31) ^ u32::from(b)),
        );
        let kind = if screen && h.max.y - h.min.y > 5. {
            1
        } else if screen {
            short += 1;
            [0, 2][short % 2]
        } else {
            pylon += 1;
            [1, 0, 3, 1][(pylon - 1) % 4]
        };
        for f in hull_faces(h.planes, h.vertices) {
            match kind {
                0 => hay_stack(v, &f, salt),
                1 => crate_stack(v, &f, salt),
                2 => tyre_wall(v, &f, salt),
                _ => timing_hut(v, &f, salt),
            }
        }
    }
}
const BOARD: [Paint; 5] = [RUST, SEA, COAL, [0.78, 0.60, 0.22], [0.30, 0.45, 0.30]];
const SPONSORS: [&str; 10] = [
    "SALT FLATS",
    "PECK",
    "GRAIN CO",
    "HEN HOUSE",
    "ROOST",
    "FEED",
    "NEST BANK",
    "COOP",
    "OATS",
    "BRAN",
];
/// Sponsor boards along the inner face of the walls, clear of the spring decks.
pub(super) fn sponsor_boards(v: &mut Vec<Vertex>) {
    use peck_session::coop_return::DECKS;
    let clear = |x: f32, z: f32| {
        DECKS.iter().all(|d| {
            let c = super::graphics(*d);
            (c.x - x).abs() > 8. || (c.z - z).abs() > 8.
        })
    };
    let mut n = 0u32;
    for side in [-1., 1.] {
        // Side walls: the inner face sits at |x| = 67.62 and runs along z.
        let side_n = Vec3::X * -side;
        let side_face = Face {
            o: Vec3::new(67.62 * side, 0.12, -109. * side),
            e1: Vec3::Y.cross(side_n),
            e2: Vec3::Y,
            n: side_n,
            w: 218.,
            h: 1.0,
        };
        let end_n = Vec3::Z * -side;
        let end_face = Face {
            o: Vec3::new(68. * side, 0.12, 108.62 * side),
            e1: Vec3::Y.cross(end_n),
            e2: Vec3::Y,
            n: end_n,
            w: 136.,
            h: 1.0,
        };
        for (f, ok) in [(side_face, 0), (end_face, 1)] {
            let count = (f.w / 6.5) as u32;
            for i in 0..count {
                let u = 0.9 + i as f32 * 6.5;
                let mid = f.at(u + 2.9, 0.5, 0.);
                if u + 5.8 > f.w || !clear(mid.x, mid.z) {
                    continue;
                }
                n += 1;
                let col = BOARD[mix32(n * 7 + ok) as usize % 5];
                let ink = if col == COAL || col == SEA || col == RUST {
                    CREAM
                } else {
                    COAL
                };
                f.rect(v, u, 0., u + 5.8, 1., 0.028, col, 4.);
                f.rect(v, u, 0., u + 5.8, 0.07, 0.034, ink, 4.);
                f.rect(v, u, 0.93, u + 5.8, 1., 0.034, ink, 4.);
                let word = SPONSORS[mix32(n * 13 + 3) as usize % SPONSORS.len()];
                let unit = (5.2 / (word.len() as f32 * 6.)).min(0.085);
                if n % 2 == 0 {
                    stencil(v, &f, u + 2.9, 0.5, unit, word, ink, 0.036);
                } else {
                    f.rect(v, u + 0.4, 0.3, u + 5.4, 0.7, 0.034, ink, 4.);
                    f.rect(v, u + 0.6, 0.38, u + 5.2, 0.62, 0.038, col, 4.);
                }
            }
        }
    }
}
/// A pennant or cloth triangle for the flutter shader: `w` is the distance from the support.
fn cloth(v: &mut Vec<Vertex>, p: [Vec3; 3], w: [f32; 3], col: Paint) {
    let n = v.len();
    tri(v, p[0], p[1], p[2], col, 29.);
    for (i, w) in w.into_iter().enumerate() {
        v[n + i].crease = [(w * 255.) as u8, 0, 0, 0];
    }
}
/// A string of pennants from `a` to `b`, sagging by `sag` in the middle.
pub(super) fn bunting(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, sag: f32, seed: u32) {
    let along = (b - a).normalize_or_zero();
    let across = along.cross(Vec3::Y).normalize_or_zero();
    let point = |t: f32| a + (b - a) * t - Vec3::Y * sag * 4. * t * (1. - t);
    let steps = 10;
    for k in 0..steps {
        let (p, q) = (
            point(k as f32 / steps as f32),
            point((k + 1) as f32 / steps as f32),
        );
        quad(
            v,
            [
                p - across * 0.012,
                p + across * 0.012,
                q + across * 0.012,
                q - across * 0.012,
            ],
            COAL,
            4.,
        );
    }
    let flags = ((b - a).length() / 0.62) as u32;
    let colours = [RUST, LINEN, SEA, [0.91, 0.72, 0.28]];
    for i in 0..flags {
        let t = (i as f32 + 0.5) / flags as f32;
        let at = point(t);
        let tip = at - Vec3::Y * 0.46 + across * 0.04;
        cloth(
            v,
            [at - along * 0.15, at + along * 0.15, tip],
            [0., 0., 1.],
            colours[mix32(seed + i) as usize % 4],
        );
    }
}
/// A flagpole with a striped flag streaming along `wind`.
pub(super) fn flagpole(v: &mut Vec<Vertex>, foot: Vec3, height: f32, wind: Vec3, seed: u32) {
    beam(v, foot, foot + Vec3::Y * height, 0.07, STEEL);
    let top = foot + Vec3::Y * (height - 0.2);
    let bands = [RUST, LINEN, SEA];
    let (len, drop) = (2.8, 0.55);
    let strips = 6;
    for (b, col) in bands.into_iter().enumerate() {
        let col = if seed % 2 == 1 { bands[2 - b] } else { col };
        let (y0, y1) = (-(b as f32) * drop, -((b + 1) as f32) * drop);
        for s in 0..strips {
            let (u0, u1) = (s as f32 / strips as f32, (s + 1) as f32 / strips as f32);
            let at = |u: f32, y: f32| top + wind * (0.08 + len * u) + Vec3::Y * y;
            cloth(v, [at(u0, y0), at(u1, y0), at(u1, y1)], [u0, u1, u1], col);
            cloth(v, [at(u0, y0), at(u1, y1), at(u0, y1)], [u0, u1, u0], col);
        }
    }
}
fn wheel(v: &mut Vec<Vertex>, c: Vec3, r: f32, width: f32) {
    for k in 0..10 {
        let ring = |j: i32, z: f32| {
            let a = j as f32 * std::f32::consts::TAU / 10.;
            c + Vec3::new(a.cos() * r, a.sin() * r, z)
        };
        let (a, b) = (k, k + 1);
        quad(
            v,
            [
                ring(a, -width),
                ring(b, -width),
                ring(b, width),
                ring(a, width),
            ],
            [0.11, 0.11, 0.11],
            4.,
        );
        for (z, out) in [(-width, -1.), (width, 1.)] {
            let hub = c + Vec3::Z * z;
            let (p, q) = (ring(a, z), ring(b, z));
            let shrink = |x: Vec3| hub + (x - hub) * 0.5;
            if out > 0. {
                tri(v, hub, shrink(p), shrink(q), [0.62, 0.62, 0.58], 4.);
            } else {
                tri(v, hub, shrink(q), shrink(p), [0.62, 0.62, 0.58], 4.);
            }
            quad(v, [shrink(p), p, q, shrink(q)], [0.17, 0.17, 0.17], 4.);
        }
    }
}
/// A parked lorry, trailer or van with its length along z and its faces toward and away from the pitch.
#[allow(clippy::too_many_arguments)]
fn vehicle(
    v: &mut Vec<Vertex>,
    base: Vec3,
    len: f32,
    height: f32,
    body: Paint,
    accent: Paint,
    label: &str,
    cab: bool,
    slats: bool,
) {
    let half = 1.3;
    let lo = base + Vec3::new(-half, 0.75, 0.);
    let hi = base + Vec3::new(half, 0.75 + height, len);
    slab(v, lo, hi, body);
    slab(
        v,
        base + Vec3::new(-half - 0.02, 0.62, 0.),
        base + Vec3::new(half + 0.02, 0.9, len),
        accent,
    );
    for s in [-1., 1.] {
        let f = Face {
            o: Vec3::new(
                base.x + s * (half + 0.03),
                lo.y + 0.25,
                if s < 0. { base.z } else { base.z + len },
            ),
            e1: if s < 0. { Vec3::Z } else { -Vec3::Z },
            e2: Vec3::Y,
            n: Vec3::X * s,
            w: len,
            h: height - 0.25,
        };
        f.rect(v, 0.3, f.h - 0.25, f.w - 0.3, f.h - 0.12, 0.02, accent, 4.);
        if slats {
            let bars = (len / 0.34) as u32;
            for k in 1..bars {
                f.rect(
                    v,
                    k as f32 * 0.34 - 0.025,
                    0.2,
                    k as f32 * 0.34 + 0.025,
                    f.h - 0.3,
                    0.02,
                    [0.20, 0.22, 0.2],
                    4.,
                );
            }
        } else {
            let unit = ((len - 1.2) / (label.len() as f32 * 6.)).min(0.12);
            stencil(v, &f, len * 0.5, f.h * 0.5, unit, label, accent, 0.02);
        }
    }
    if cab {
        let cl = base + Vec3::new(-half, 0.6, len + 0.05);
        let ch = base + Vec3::new(half, 2.6, len + 2.1);
        slab(v, cl, ch, accent);
        quad(
            v,
            [
                Vec3::new(base.x - half + 0.15, base.y + 1.6, ch.z + 0.02),
                Vec3::new(base.x + half - 0.15, base.y + 1.6, ch.z + 0.02),
                Vec3::new(base.x + half - 0.15, base.y + 2.45, ch.z + 0.02),
                Vec3::new(base.x - half + 0.15, base.y + 2.45, ch.z + 0.02),
            ],
            [0.30, 0.45, 0.50],
            4.,
        );
    }
    let axles = if cab {
        [0.9, len - 0.8, len + 1.5]
    } else {
        [1.0, 2.0, len - 0.9]
    };
    for z in axles {
        for s in [-1., 1.] {
            wheel(v, base + Vec3::new(s * (half - 0.05), 0.5, z), 0.5, 0.17);
        }
    }
}
/// Broadcast trucks, transporters and vans parked behind the grandstand.
pub(super) fn paddock_yard(v: &mut Vec<Vertex>, ground: f32) {
    let at = |x: f32, z: f32| Vec3::new(x, ground, z);
    vehicle(
        v,
        at(96., -36.),
        9.5,
        2.9,
        [0.92, 0.9, 0.82],
        SEA,
        "PECK TV",
        true,
        false,
    );
    vehicle(
        v,
        at(96., -20.),
        7.5,
        2.7,
        [0.86, 0.80, 0.66],
        RUST,
        "ROOST",
        false,
        true,
    );
    vehicle(
        v,
        at(96., -10.),
        7.5,
        2.7,
        [0.80, 0.84, 0.82],
        SEA,
        "ROOST",
        false,
        true,
    );
    vehicle(v, at(96., 3.), 4.4, 1.9, LINEN, RUST, "FEED", true, false);
    vehicle(
        v,
        at(96., 14.),
        4.4,
        1.9,
        [0.30, 0.52, 0.52],
        LINEN,
        "SALT",
        true,
        false,
    );
    vehicle(
        v,
        at(101.5, -30.),
        8.5,
        3.0,
        [0.94, 0.86, 0.66],
        COAL,
        "GRAIN CO",
        true,
        false,
    );
    vehicle(
        v,
        at(101.5, -14.),
        7.,
        2.7,
        [0.74, 0.78, 0.76],
        RUST,
        "NEST",
        false,
        true,
    );
    vehicle(
        v,
        at(101.5, 0.),
        4.4,
        1.9,
        [0.62, 0.25, 0.15],
        LINEN,
        "HENS",
        true,
        false,
    );
    // A satellite dish on the broadcast truck.
    drum(
        v,
        at(96., -33.) + Vec3::new(0., 3.9, 2.),
        0.,
        1.1,
        0.35,
        [0.88, 0.88, 0.84],
    );
}
/// A lattice camera tower with a glazed commentary box.
pub(super) fn tv_tower(v: &mut Vec<Vertex>, foot: Vec3) {
    let top = 15.;
    let leg = |sx: f32, sz: f32, y: f32| {
        foot + Vec3::new(sx * (1.7 - y * 0.04), y, sz * (1.7 - y * 0.04))
    };
    for (sx, sz) in [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)] {
        beam(v, leg(sx, sz, 0.), leg(sx, sz, top), 0.1, STEEL);
    }
    for y in [3.5, 7., 10.5, 14.] {
        for k in 0..4 {
            let (a, b) = [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.), (-1., -1.)]
                .windows(2)
                .map(|w| (w[0], w[1]))
                .nth(k)
                .unwrap();
            beam(v, leg(a.0, a.1, y), leg(b.0, b.1, y), 0.05, STEEL);
            beam(v, leg(a.0, a.1, y - 3.5), leg(b.0, b.1, y), 0.04, STEEL);
        }
    }
    let deck = foot + Vec3::Y * top;
    slab(
        v,
        deck + Vec3::new(-2.4, 0., -2.4),
        deck + Vec3::new(2.4, 0.25, 2.4),
        COAL,
    );
    slab(
        v,
        deck + Vec3::new(-2.0, 0.25, -2.0),
        deck + Vec3::new(2.0, 2.5, 2.0),
        LINEN,
    );
    slab(
        v,
        deck + Vec3::new(-2.2, 2.5, -2.2),
        deck + Vec3::new(2.2, 2.75, 2.2),
        RUST,
    );
    for dz in [-2.02, 2.02] {
        let c = deck + Vec3::new(0., 1.45, dz);
        let at = |x: f32, y: f32| c + Vec3::new(x, y, 0.);
        quad(
            v,
            [at(-1.7, -0.6), at(1.7, -0.6), at(1.7, 0.65), at(-1.7, 0.65)],
            [0.30, 0.45, 0.50],
            4.,
        );
    }
    for dx in [-1.2, 1.2] {
        slab(
            v,
            deck + Vec3::new(dx - 0.4, 2.75, -0.5),
            deck + Vec3::new(dx + 0.4, 3.2, 0.5),
            COAL,
        );
    }
    beam(
        v,
        deck + Vec3::new(0., 2.75, 1.4),
        deck + Vec3::new(0., 4.6, 1.4),
        0.06,
        STEEL,
    );
}
/// A floodlight tower at the end of the pitch with two banks of lamps facing `toward`.
pub(super) fn light_tower(v: &mut Vec<Vertex>, foot: Vec3, toward: Vec3) {
    beam(v, foot, foot + Vec3::Y * 22., 0.28, STEEL);
    let across = Vec3::Y.cross(toward).normalize_or_zero();
    for y in [21.4, 22.6] {
        let c = foot + Vec3::Y * y + toward * 0.9;
        for k in -2i32..=2 {
            let lamp = c + across * (k as f32 * 0.9);
            slab(
                v,
                lamp - Vec3::new(0.4, 0.32, 0.4) + toward * 0.0,
                lamp + Vec3::new(0.4, 0.32, 0.4),
                COAL,
            );
            let face = lamp + toward * 0.43;
            let (a, b) = (across * 0.36, Vec3::Y * 0.27);
            quad(
                v,
                [face - a - b, face + a - b, face + a + b, face - a + b],
                [0.99, 0.95, 0.78],
                4.,
            );
        }
    }
    beam(
        v,
        foot + Vec3::Y * 20.6,
        foot + Vec3::Y * 22.2 + toward * 0.9,
        0.12,
        STEEL,
    );
}
/// Bunting, flags, towers and the vehicle yard: everything beyond the nets.
pub(super) fn outside_life(v: &mut Vec<Vertex>) {
    // Bunting along the grandstand's front lip, between the roof columns.
    for j in 0..9 {
        let z = -47. + j as f32 * 10.85;
        bunting(
            v,
            Vec3::new(69.1, 15.7, z),
            Vec3::new(69.1, 15.7, z + 10.85),
            0.55,
            j * 31 + 5,
        );
    }
    for j in 0..6 {
        let x = -52. + j as f32 * 20.8;
        bunting(
            v,
            Vec3::new(x, 4.6, -111.5),
            Vec3::new(x + 20.8, 4.6, -111.5),
            0.8,
            90 + j * 17,
        );
        bunting(
            v,
            Vec3::new(x, 4.6, 111.5),
            Vec3::new(x + 20.8, 4.6, 111.5),
            0.8,
            190 + j * 17,
        );
    }
    // Flag poles behind the west bank, round both ends and at the ends of the east bank.
    for (n, z) in [-95., -75., -30., 0., 20., 45., 70., 95.]
        .into_iter()
        .enumerate()
    {
        flagpole(v, Vec3::new(-71.5, -0.2, z), 11., -Vec3::X, n as u32);
    }
    for (n, z) in [-95., -75., -58., 52., 70., 95.].into_iter().enumerate() {
        flagpole(v, Vec3::new(71.5, -0.2, z), 11., Vec3::X, n as u32 + 1);
    }
    for (n, x) in [-50., -25., 0., 25., 50.].into_iter().enumerate() {
        flagpole(v, Vec3::new(x, -0.2, 113.), 10., Vec3::Z, n as u32);
        flagpole(v, Vec3::new(x, -0.2, -113.), 10., -Vec3::Z, n as u32 + 1);
    }
    tv_tower(v, Vec3::new(-26., -0.2, -117.));
    tv_tower(v, Vec3::new(40., -0.2, 118.));
    for x in [-44., 44.] {
        light_tower(v, Vec3::new(x, -0.2, 121.), -Vec3::Z);
        light_tower(v, Vec3::new(x, -0.2, -126.), Vec3::Z);
    }
    paddock_yard(v, -3.15);
}
fn timing_house(v: &mut Vec<Vertex>) {
    let c = Vec3::new(24., 0., -119.);
    slab(
        v,
        c + Vec3::new(-10., 0., -3.),
        c + Vec3::new(10., 8., 3.),
        LINEN,
    );
    slab(
        v,
        c + Vec3::new(-12., 8., -4.),
        c + Vec3::new(12., 8.6, 5.),
        RUST,
    );
    slab(
        v,
        c + Vec3::new(-9.7, 8.6, -2.8),
        c + Vec3::new(9.7, 13.4, 3.2),
        STEEL,
    );
    for i in 0..9 {
        let x = -9.1 + i as f32 * 2.08;
        slab(
            v,
            c + Vec3::new(x, 9.1, 3.21),
            c + Vec3::new(x + 1.82, 12.95, 3.27),
            [0.32, 0.51, 0.52],
        );
    }
    slab(
        v,
        c + Vec3::new(-11., 13.3, -3.8),
        c + Vec3::new(11., 14., 4.5),
        LINEN,
    );
    lettering(
        v,
        c + Vec3::new(0., 5.1, 3.12),
        Vec3::X,
        0.265,
        "SALT FLATS",
        COAL,
    );
    for x in [-7.8, 7.8] {
        beam(
            v,
            c + Vec3::new(x, 14., 0.),
            c + Vec3::new(x, 21., 0.),
            0.095,
            STEEL,
        );
    }
}
fn ridge(v: &mut Vec<Vertex>, distance: f32, tier: usize) {
    // Continuous erosion channels cut into the talus, the bench and the upper cliff.
    // The two escarpments have independent notches and elevations around the circuit.
    let count = 512;
    let point = |i: usize, band: usize| {
        let angle = (i % count) as f32 * std::f32::consts::TAU / count as f32;
        let a = angle + tier as f32 * 1.71;
        let erosion = (a * 23. + 1.7 * (7. * a).sin()).sin().abs();
        let fissure = (a * 65. + 3. * (a * 9.).sin()).sin().abs().powf(5.);
        let mass =
            (0.46 + 0.62 * (a * 5. + 0.91 * (a * 2.).sin()).cos() + 0.27 * (a * 13. + 0.31).sin())
                .clamp(0., 1.);
        let bench = (mass * 3.6).min(1.);
        let crown = 4. + bench * (8. + 17. * mass + 2.9 * (a * 4.).sin()) - 2.7 * fissure * mass;
        let top = crown * (1. + tier as f32 * 0.39);
        let radius = distance
            + 9. * (a * 7.).sin()
            + 4. * (a * 18.).cos()
            + [0., 10., 15., 17., 19., 20.8, 23., 31.][band]
            + (3.8 * erosion + 1.6 * fissure) * [0.4, 1., 0.85, 0.66, 0.61, 0.56, 0.46, 0.20][band];
        let h = -4. + (top + 4.) * [0., 0.19, 0.34, 0.43, 0.53, 0.91, 1., 0.95][band];
        Vec3::new(angle.cos() * radius, h, angle.sin() * radius)
    };
    let colors = [
        [0.66, 0.48, 0.37],
        [0.65, 0.44, 0.31],
        [0.70, 0.51, 0.39],
        [0.57, 0.37, 0.32],
        [0.68, 0.43, 0.32],
        [0.80, 0.57, 0.41],
        [0.75, 0.57, 0.44],
    ];
    for i in 0..count {
        for (band, color) in colors.into_iter().enumerate() {
            quad(
                v,
                [
                    point(i, band),
                    point(i + 1, band),
                    point(i + 1, band + 1),
                    point(i, band + 1),
                ],
                color,
                9.,
            );
        }
    }
}
fn pit_lane(v: &mut Vec<Vertex>, map: ArenaId) {
    // Face lettering and the belt of lamps into both travel directions.
    for end in [-1., 1.] {
        let z = 32.42 + end * 0.53;
        let c = Vec3::new(0., 6.59, z);
        slab(
            v,
            c - Vec3::new(9.17, 0.64, 0.025),
            c + Vec3::new(9.17, 0.64, 0.025),
            LINEN,
        );
        lettering(
            v,
            c + Vec3::Z * end * 0.045,
            Vec3::X * end,
            0.14,
            if map == ArenaId::CoopXl {
                "THE COOP XL"
            } else {
                "SALT FLATS"
            },
            COAL,
        );
        for side in [-1., 1.] {
            slab(
                v,
                c + Vec3::new(side * 6.12 - 0.84, -0.6, -0.035),
                c + Vec3::new(side * 6.12 + 0.84, 0.61, 0.035),
                RUST,
            );
            let check = c + Vec3::new(side * 7.85, 0., 0.06 * end);
            for j in 0..3 {
                for k in 0..4 {
                    if (j + k) % 2 == 0 {
                        let a =
                            check + Vec3::new((k as f32 - 2.) * 0.30, (j as f32 - 1.5) * 0.3, 0.);
                        quad(
                            v,
                            [
                                a,
                                a + Vec3::X * 0.30,
                                a + Vec3::X * 0.30 + Vec3::Y * 0.30,
                                a + Vec3::Y * 0.30,
                            ],
                            COAL,
                            4.,
                        );
                    }
                }
            }
        }
    }
    for side in [-1., 1.] {
        let x = side * 8.7;
        for j in 0..5 {
            let y = 1.1 + j as f32 * 0.95;
            beam(
                v,
                Vec3::new(x - 0.34, y, 32.85),
                Vec3::new(x + 0.34, y + 0.82, 32.85),
                0.055,
                LINEN,
            );
        }
        let p = Vec3::new(side * 9., 3.48, -side * 18.);
        for end in [-1., 1.] {
            let front = p + Vec3::Z * 4.86 * end;
            slab(
                v,
                front - Vec3::new(4.86, 0.27, 0.075),
                front + Vec3::new(4.86, 0.22, 0.075),
                LINEN,
            );
            lettering(
                v,
                front + Vec3::new(0., -0.02, end * 0.09),
                Vec3::X * end,
                0.058,
                if side > 0. { "PIT 02" } else { "PIT 01" },
                COAL,
            );
        }
    }
    for (x, z) in [(-12., 18.), (11., -18.), (-10., -20.), (12., 20.)] {
        for side in [-1., 1.] {
            let c = Vec3::new(x, 1.37, z + 3.02 * side);
            slab(
                v,
                c - Vec3::new(1.39, 0.93, 0.015),
                c + Vec3::new(1.39, 0.93, 0.015),
                STEEL,
            );
            for j in 0..10 {
                let y = j as f32 * 0.162 - 0.81;
                let a = c + Vec3::new(-1.35, y, 0.023 * side);
                beam(v, a, a + Vec3::X * 2.70, 0.024, [0.45, 0.50, 0.44]);
            }
        }
    }
    for end in [-1., 1.] {
        let z = end * 3.04;
        let c = Vec3::new(0., 3.35, z);
        slab(
            v,
            c - Vec3::new(7., 0.29, 0.025),
            c + Vec3::new(7., 0.29, 0.025),
            RUST,
        );
        for k in 0..7 {
            let x = -7. + 2. * k as f32;
            beam(
                v,
                Vec3::new(x, 3.10, z + end * 0.04),
                Vec3::new(x + 1., 3.61, z + end * 0.04),
                0.053,
                LINEN,
            );
            beam(
                v,
                Vec3::new(x + 1., 3.61, z + end * 0.04),
                Vec3::new(x + 2., 3.10, z + end * 0.04),
                0.053,
                LINEN,
            );
        }
    }
}
/// Paint on each bank face behind the spring. The turns have a seam at the middle.
fn spring_wall_mark(v: &mut Vec<Vertex>, deck: Vec3, inward: Vec3, amber: Paint) {
    let across = inward.cross(Vec3::Y);
    let surface = |x| {
        let start = deck + across * x + Vec3::Y * 2.;
        let ray = inward * 8.;
        let (t, _) = peck_session::ArenaId::Coop.trace(start, ray, 0., 0.)?;
        Some((start + ray * t).with_y(0.))
    };
    let Some(mid) = surface(0.) else { return };
    for side in [-1., 1.] {
        let Some(end) = surface(side * 4.) else {
            continue;
        };
        let band = |v: &mut Vec<Vertex>, x: [f32; 2], low: [f32; 2], high: [f32; 2], depth, ink| {
            let point = |i: usize, y| {
                super::graphics(mid.lerp(end, x[i] / 4.) + Vec3::Y * y - inward * depth)
            };
            let mut face = [
                point(0, low[0]),
                point(0, high[0]),
                point(1, high[1]),
                point(1, low[1]),
            ];
            if side < 0. {
                face.reverse();
            }
            quad(v, face, ink, 4.);
        };
        band(v, [0., 4.], [0.45; 2], [4.25; 2], 0.018, COAL);
        band(v, [0., 4.], [4.06; 2], [4.25; 2], 0.035, amber);
        for base in [1.95, 3.1] {
            band(
                v,
                [0., 2.],
                [base, base - 1.0],
                [base + 0.47, base - 0.53],
                0.035,
                CREAM,
            );
        }
        band(v, [2.65, 3.65], [0.7, 0.7], [2.75, 1.6], 0.035, amber);
    }
}
/// A two-sided spring board faces traffic on the apron. The post and both
/// ends of the board sit beyond the safety rail, clear of the launch path.
fn spring_board(v: &mut Vec<Vertex>, deck: Vec3) {
    use peck_session::{arena, coop_return::inward};
    let outward = -inward(deck);
    let rail = if deck.x == 0. {
        arena::HALF_LENGTH - deck.z.abs()
    } else {
        (arena::HALF_WIDTH - deck.x.abs()) / outward.x.abs()
    };
    let post = super::graphics(deck + outward * (rail + 1.8));
    let across = super::graphics(outward);
    let normal = across.cross(Vec3::Y);
    // Raise the symbol above the spring's world marker on the long straights.
    let lower = post + Vec3::Y * 4.30;
    let upper = lower + Vec3::Y * 2.37;
    beam(v, post, lower + Vec3::Y * 0.2, 0.11, STEEL);
    let corners = [
        lower - across * 1.18,
        lower + across * 1.18,
        upper + across * 1.18,
        upper - across * 1.18,
    ];
    let lip = normal * 0.13;
    for (a, b) in corners.into_iter().zip(corners.into_iter().cycle().skip(1)) {
        quad(v, [a - lip, b - lip, b + lip, a + lip], STEEL, 4.);
    }
    for face in [-1., 1.] {
        let stripe = |v: &mut Vec<Vertex>, x: [f32; 2], low: [f32; 2], high: [f32; 2], z, color| {
            let point =
                |i: usize, h| lower + across * (face * x[i]) + Vec3::Y * h + normal * (face * z);
            quad(
                v,
                [
                    point(0, low[0]),
                    point(1, low[1]),
                    point(1, high[1]),
                    point(0, high[0]),
                ],
                color,
                4.,
            );
        };
        stripe(v, [-1.18, 1.18], [0.; 2], [2.37; 2], 0.13, COAL);
        stripe(v, [-1.08, 1.08], [0.1; 2], [2.27; 2], 0.14, CREAM);
        stripe(
            v,
            [-1.08, 1.08],
            [0.1; 2],
            [0.37; 2],
            0.15,
            [1., 0.51, 0.13],
        );
        for base in [0.51, 1.20] {
            stripe(
                v,
                [-0.79, 0.],
                [base, base + 0.46],
                [base + 0.34, base + 0.80],
                0.15,
                COAL,
            );
            stripe(
                v,
                [0., 0.79],
                [base + 0.46, base],
                [base + 0.80, base + 0.34],
                0.15,
                COAL,
            );
        }
    }
}

/// Painted approach arrows follow the curve of the service lane on both sides of a bed.
fn spring_approach(v: &mut Vec<Vertex>, deck: Vec3) {
    use peck_session::coop_return::inward;
    let tangent = inward(deck).cross(Vec3::Y);
    let spine = |p: Vec3| Vec3::Z * p.z.clamp(-43., 43.);
    let radius = deck.distance(spine(deck));
    for direction in [-1., 1.] {
        for distance in [5.2, 9., 14., 20.] {
            let ahead = deck + tangent * (direction * distance);
            let center = spine(ahead) + (ahead - spine(ahead)).normalize() * radius;
            let toward = super::graphics(inward(center).cross(Vec3::Y) * -direction);
            let width = Vec3::Y.cross(toward);
            let center = super::graphics(center);
            // Dark underpaint keeps the amber visible on sunlit sand and in the bank's shadow.
            for (extent, base, thickness, y, paint) in [
                (0.86, 0., 0.69, 0.015, COAL),
                (0.73, -0.08, 0.44, 0.021, [1., 0.57, 0.16]),
            ] {
                for wing in [-1., 1.] {
                    let tip = center + Vec3::Y * y + toward * (0.56 + base);
                    let edge = tip + width * (extent * wing) - toward * extent;
                    let mut face = [
                        edge,
                        tip,
                        tip - toward * thickness,
                        edge - toward * thickness,
                    ];
                    if wing > 0. {
                        face.reverse();
                    }
                    quad(v, face, paint, 4.);
                }
            }
        }
    }
}

fn spring_bed(v: &mut Vec<Vertex>, map: ArenaId, deck: Vec3, depth: f32) {
    use peck_session::coop_return::{HALF_DEPTH, HALF_WIDTH, inward_on};
    let amber = [1., 0.51, 0.13];
    let center = super::graphics(deck);
    let forward = super::graphics(inward_on(map, deck));
    let right = Vec3::Y.cross(forward);
    let point = |x, y, z| center + right * x + Vec3::Y * y + forward * z;
    // A painted steel frame surrounds a slotted spring bed. The twin
    // chevrons point toward the track from either direction of approach.
    let tile = |v: &mut Vec<Vertex>, w: f32, d: f32, y: f32, color: Paint| {
        quad(
            v,
            [
                point(-w, y, -d),
                point(-w, y, d),
                point(w, y, d),
                point(w, y, -d),
            ],
            color,
            4.,
        )
    };
    if depth < HALF_DEPTH {
        // Painted dashes run parallel to the rail on the two narrow end aprons.
        for sign in [-1., 1.] {
            for i in -3..=3 {
                let x = i as f32 * 0.88;
                let z = sign * (depth + 0.32);
                quad(
                    v,
                    [
                        point(x - 0.26, 0.028, z - 0.045),
                        point(x - 0.26, 0.028, z + 0.045),
                        point(x + 0.26, 0.028, z + 0.045),
                        point(x + 0.26, 0.028, z - 0.045),
                    ],
                    CREAM,
                    4.,
                );
            }
        }
    }
    // Scale the slats and arrows to the live surface.
    let point = |x, y, z| point(x, y, z * depth / HALF_DEPTH);
    tile(v, HALF_WIDTH, depth, 0.045, amber);
    tile(v, HALF_WIDTH - 0.15, depth - 0.15, 0.05, COAL);
    for j in -5..=5 {
        let x = j as f32 * 0.42;
        quad(
            v,
            [
                point(x - 0.06, 0.06, -1.03),
                point(x - 0.06, 0.06, 1.03),
                point(x + 0.06, 0.06, 1.03),
                point(x + 0.06, 0.06, -1.03),
            ],
            STEEL,
            4.,
        );
    }
    for base in [-0.60, 0.11] {
        for sign in [-1., 1.] {
            let outer = sign * 1.62;
            let mut chevron = [
                point(outer, 0.071, base - 0.31),
                point(outer, 0.071, base + 0.01),
                point(0., 0.071, base + 0.72),
                point(0., 0.071, base + 0.40),
            ];
            if sign > 0. {
                chevron.reverse();
            }
            quad(v, chevron, CREAM, 4.);
        }
    }
}
pub(super) fn spring_overlay(v: &mut Vec<Vertex>, map: ArenaId, legacy: bool) {
    use peck_session::coop_return::{HALF_DEPTH, decks_on, half_depth};
    for deck in decks_on(map)
        .into_iter()
        .filter(|&deck| map == ArenaId::CoopXl || half_depth(deck) < HALF_DEPTH)
    {
        spring_bed(
            v,
            map,
            deck,
            if legacy { HALF_DEPTH } else { half_depth(deck) },
        );
    }
}

/// The two pit shortcuts have different widths. Follow the top edge at each
/// end of the compiled ramp so the painted arrows climb flush with the deck.
pub(super) fn pit_spurs(v: &mut Vec<Vertex>) {
    for hull in ArenaId::CoopXl
        .hulls()
        .iter()
        .filter(|h| h.name.starts_with("RAMP_PitSpur_"))
    {
        let edge = |z| {
            let y = hull
                .vertices
                .iter()
                .filter(|p| p.z == z)
                .map(|p| p.y)
                .fold(f32::MIN, f32::max);
            super::graphics(Vec3::new((hull.min.x + hull.max.x) * 0.5, y, z))
        };
        let (a, b) = (edge(hull.min.z), edge(hull.max.z));
        let (base, top) = if a.y < b.y { (a, b) } else { (b, a) };
        let across = Vec3::X * ((hull.max.x - hull.min.x) * 0.30);
        let point = |x: f32, t: f32| base.lerp(top, t) + across * x + Vec3::Y * 0.018;
        for t in [0.24, 0.49, 0.74] {
            for side in [-1., 1.] {
                let mut wing = [
                    point(0., t),
                    point(side, t - 0.09),
                    point(side, t - 0.04),
                    point(0., t + 0.05),
                ];
                if (wing[1] - wing[0]).cross(wing[2] - wing[0]).y < 0. {
                    wing.reverse();
                }
                quad(v, wing, CREAM, 4.);
            }
        }
    }
}

/// The stands, wall skins and approach paint share the original oval's coordinates.
/// Apply the inverse transpose to normals, leaving stencil UVs and fan data intact.
pub(super) fn fit_coop(vertices: &mut [Vertex], map: ArenaId) {
    if map != ArenaId::CoopXl {
        return;
    }
    let inverse = map.scale_xz(Vec3::ONE).recip();
    for vertex in vertices {
        vertex.p = map.scale_xz(Vec3::from_array(vertex.p)).to_array();
        vertex.n = (Vec3::from_array(vertex.n) * inverse)
            .normalize_or_zero()
            .to_array();
    }
}

pub(super) fn dress(v: &mut Vec<Vertex>, map: ArenaId) {
    use peck_session::coop_return::{DECKS, HALF_DEPTH, half_depth, inward};
    pit_lane(v, map);
    for deck in DECKS {
        spring_wall_mark(v, deck, inward(deck), [1., 0.51, 0.13]);
        spring_approach(v, deck);
        spring_board(v, deck);
        // XL beds are drawn at world size with the end springs after scaling.
        if map == ArenaId::Coop && half_depth(deck) == HALF_DEPTH {
            spring_bed(v, map, deck, HALF_DEPTH);
        }
    }
    quad(
        v,
        [
            Vec3::new(-430., -3.15, -430.),
            Vec3::new(-430., -3.15, 430.),
            Vec3::new(430., -3.15, 430.),
            Vec3::new(430., -3.15, -430.),
        ],
        [0.86, 0.73, 0.53],
        10.,
    );
    water_tower(v);
    grandstand(v);
    timing_house(v);
    finish_clock(v);
    for side in [-1., 1.] {
        // Floodlight heads hang on a triangular bracket, with individual reflectors.
        for z in [-86., -19., 58.] {
            let foot = Vec3::new(72. * side, 0., z);
            beam(v, foot, foot + Vec3::Y * 19., 0.22, STEEL);
            beam(
                v,
                foot + Vec3::Y * 16.7,
                foot + Vec3::new(-1.8 * side, 19.3, 0.),
                0.13,
                STEEL,
            );
            let lamp = foot + Vec3::new(-1.8 * side, 19.3, 0.);
            slab(
                v,
                lamp - Vec3::new(0.46, 0.26, 2.3),
                lamp + Vec3::new(0.46, 0.26, 2.3),
                COAL,
            );
            for i in -2..=2 {
                let bulb = lamp + Vec3::Z * i as f32 * 0.88;
                slab(
                    v,
                    bulb - Vec3::new(0.48, 0.31, 0.33),
                    bulb + Vec3::new(0.48, 0.04, 0.33),
                    LINEN,
                );
            }
        }
        let pit = Vec3::new(side * 13., 4.25, -side * 59.);
        for end in [-1., 1.] {
            let face = pit + Vec3::Z * end * 4.05;
            slab(
                v,
                face - Vec3::new(8., 0.64, 0.12),
                face + Vec3::new(8., 0.14, 0.12),
                SEA,
            );
            lettering(
                v,
                face + Vec3::new(0., -0.2, end * 0.16),
                Vec3::X * end,
                0.087,
                if side > 0. { "SOUTH PIT" } else { "NORTH PIT" },
                CREAM,
            );
        }
        for j in 0..10 {
            let x = -38. + j as f32 * 8.4;
            let z = side * 109.43;
            slab(
                v,
                Vec3::new(x, 1.25, z - 0.18),
                Vec3::new(x + 7.9, 2.45, z + 0.18),
                if j % 3 == 0 { RUST } else { SEA },
            );
        }
    }
    ridge(v, 178., 0);
    ridge(v, 240., 1);
    // Distant sky shells are unlit; the color varies with elevation in the shader.
    sky(v, 8.);
}
pub(super) fn sky(v: &mut Vec<Vertex>, kind: f32) {
    for i in 0..96 {
        let ring = |j: i32, h: f32| {
            let a = j as f32 * std::f32::consts::TAU / 96.;
            Vec3::new(a.cos() * 435., h, a.sin() * 435.)
        };
        quad(
            v,
            [
                ring(i, -55.),
                ring(i + 1, -55.),
                ring(i + 1, 440.),
                ring(i, 440.),
            ],
            [1.; 3],
            kind,
        );
        tri(
            v,
            ring(i, 440.),
            ring(i + 1, 440.),
            Vec3::Y * 450.,
            [1.; 3],
            kind,
        );
    }
}

/// Scrutineering bay with an inspection turntable, painted wall and rolling tool chest.
pub(super) fn paddock(v: &mut Vec<Vertex>) {
    let origin = Vec3::new(0., 3.72, 0.);
    let front = Vec3::new(0.73, 0., 0.684).normalize();
    let right = Vec3::new(front.z, 0., -front.x);
    let p = |x: f32, y: f32, z: f32| origin + right * x + Vec3::Y * y + front * z;
    let panel = |v: &mut Vec<Vertex>, x: f32, y: f32, w: f32, h: f32, z: f32, col: Paint| {
        quad(
            v,
            [
                p(x, y, z),
                p(x + w, y, z),
                p(x + w, y + h, z),
                p(x, y + h, z),
            ],
            col,
            23.,
        );
    };
    quad(
        v,
        [
            p(-24., -0.16, 12.),
            p(24., -0.16, 12.),
            p(24., -0.16, -5.),
            p(-24., -0.16, -5.),
        ],
        [0.35, 0.35, 0.30],
        23.,
    );
    panel(v, -24., -0.2, 48., 18., -4.3, [0.21, 0.32, 0.32]);
    panel(v, -24., 1.15, 48., 0.095, -4.22, [0.75, 0.54, 0.34]);
    panel(v, -24., 1.28, 48., 3.3, -4.27, [0.60, 0.62, 0.55]);
    for n in -16..16 {
        let x = n as f32 * 0.62;
        panel(v, x, 1.28, 0.022, 3.3, -4.25, [0.47, 0.52, 0.48]);
    }
    for n in -5..6 {
        let x = n as f32 * 1.83;
        panel(v, x, 4.62, 1.75, 1.08, -4.23, [0.79, 0.81, 0.69]);
        panel(v, x + 0.85, 4.62, 0.04, 1.08, -4.20, STEEL);
        panel(v, x, 5.11, 1.75, 0.04, -4.18, STEEL);
    }
    // Low steel turntable, with a ring of flush brass index markers.
    drum(
        v,
        origin - Vec3::Y * 0.14,
        2.02,
        2.02,
        0.13,
        [0.33, 0.37, 0.36],
    );
    for k in 0..96 {
        let arc = |j: i32, r: f32| {
            let a = j as f32 * std::f32::consts::TAU / 96.;
            origin + Vec3::new(r * a.cos(), -0.008, r * a.sin())
        };
        quad(
            v,
            [
                arc(k, 1.89),
                arc(k, 1.92),
                arc(k + 1, 1.92),
                arc(k + 1, 1.89),
            ],
            if k % 8 == 0 { LINEN } else { COAL },
            4.,
        );
    }
    // A mechanic's cabinet sits to the far right of the bird.
    let x = 2.65;
    panel(v, x, 0.08, 1.3, 0.99, -2.77, [0.51, 0.20, 0.13]);
    panel(v, x - 0.04, 1.07, 1.38, 0.07, -2.70, COAL);
    for i in 0..5 {
        let y = 0.17 + i as f32 * 0.17;
        panel(v, x + 0.045, y, 1.20, 0.025, -2.72, [0.26, 0.15, 0.13]);
        panel(
            v,
            x + 0.34,
            y + 0.10,
            0.63,
            0.024,
            -2.70,
            [0.75, 0.72, 0.60],
        );
    }
    for wheel in [x + 0.11, x + 1.09] {
        panel(v, wheel, -0.12, 0.11, 0.20, -2.78, COAL);
    }
    panel(v, 1.95, 2.75, 1.97, 0.84, -4.19, [0.18, 0.30, 0.30]);
    lettering(v, p(2.93, 3.15, -4.15), right, 0.063, "PIT", LINEN);
}

pub(super) fn canopy(v: &mut Vec<Vertex>, at: Vec3, r: f32, seed: f32, color: Paint) {
    let tip = at + Vec3::Y * r * 0.31;
    let bottom = at - Vec3::Y * r * 0.22;
    for i in 0..14 {
        let ring = |j: i32, k: f32, h: f32| {
            let a = (j % 14) as f32 * std::f32::consts::TAU / 14.;
            let shape = 1. + 0.12 * (a * 3. + seed).sin() + 0.05 * (a * 6. + seed).cos();
            at + Vec3::new(
                a.cos() * shape * k,
                h + 0.04 * (a * 4. + seed).cos(),
                a.sin() * shape * k * 0.85,
            ) * r
        };
        tri(
            v,
            bottom,
            ring(i, 1., 0.),
            ring(i + 1, 1., 0.),
            color.map(|c| c * 0.73),
            4.,
        );
        quad(
            v,
            [
                ring(i, 1., 0.),
                ring(i, 0.72, 0.23),
                ring(i + 1, 0.72, 0.23),
                ring(i + 1, 1., 0.),
            ],
            color,
            4.,
        );
        tri(
            v,
            ring(i, 0.72, 0.23),
            tip,
            ring(i + 1, 0.72, 0.23),
            color.map(|c| c * 1.10),
            4.,
        );
    }
}
fn thorn_tree(v: &mut Vec<Vertex>, at: Vec3, seed: f32, size: f32) {
    let bark = [0.33, 0.29, 0.21];
    let base = at + Vec3::Y * 3.35 * size;
    beam(v, at, base, 0.36 * size, bark);
    for j in 0..5 {
        let a = seed + j as f32 * 2.40;
        let out = Vec3::new(a.cos(), 0., a.sin()) * size;
        let fork = base + out * 1.45 + Vec3::Y * (1.75 * size);
        let crown = fork + out * (1.65 + 0.2 * a.sin()) + Vec3::Y * ((1.5 + 0.7 * a.cos()) * size);
        beam(v, base - Vec3::Y * size, fork, 0.23 * size, bark);
        beam(v, fork, crown, 0.13 * size, bark);
        let green = [0.28 + 0.04 * a.sin(), 0.36 + 0.04 * a.sin(), 0.17];
        canopy(v, crown, 2.65 * size, a, green);
        let branch = fork + Vec3::new(-out.z, 1.7 * size, out.x) * 1.1;
        beam(v, fork, branch, 0.09 * size, bark);
        canopy(v, branch, 1.65 * size, a + 2., green);
    }
}
fn thornwatch_routes(v: &mut Vec<Vertex>) {
    const EDGE: Paint = [0.99, 0.63, 0.24];
    let map = peck_session::ArenaId::Thornwatch;
    let mark = |v: &mut Vec<Vertex>, mut face: [Vec3; 4], outward: Vec3, ink| {
        let mut normal = (face[1] - face[0]).cross(face[2] - face[0]).normalize();
        if normal.dot(outward) < 0. {
            face.reverse();
            normal = -normal;
        }
        // The hangar roof and aqueduct cross near the north ramp. Skip sections
        // of paint that would be inside another surface at the crossing.
        let center = face.into_iter().sum::<Vec3>() * 0.25;
        if face.into_iter().chain([center]).any(|point| {
            let point = super::graphics(point);
            let normal = super::graphics(normal);
            !map.trace(point + normal * 0.15, -normal * 0.25, 0., 0.)
                .is_some_and(|(fraction, direction)| {
                    (0.60..0.75).contains(&fraction) && direction.dot(normal) > 0.97
                })
        }) {
            return;
        }
        quad(v, face, ink, 4.);
    };
    for hull in map.hulls() {
        let span = hull.name.starts_with("Aqueduct_top");
        let ramp = hull.name.starts_with("Aqueduct_approach");
        let bridge = hull.name.starts_with("Signal_walk");
        let roof = hull.name == "Outpost_signal_roof";
        if !(span || ramp || bridge || roof) {
            continue;
        }
        let &[nx, ny, nz, height] = hull.planes.iter().find(|plane| plane[1] > 0.8).unwrap();
        let surface = |at: Vec3| at.with_y((height - nx * at.x - nz * at.z) / ny);
        let point = |at| super::graphics(surface(at) + Vec3::Y * 0.022);
        let axes: &[Vec3] = if roof {
            &[Vec3::X, Vec3::Z]
        } else if bridge {
            &[Vec3::X]
        } else {
            &[Vec3::Z]
        };
        for &along in axes {
            let across = if along == Vec3::X { Vec3::Z } else { Vec3::X };
            let corner = if roof { 0.30 } else { 0. };
            let start = hull.min.dot(along) + corner;
            let end = hull.max.dot(along) - corner;
            for (edge, side) in [(hull.min.dot(across), -1.), (hull.max.dot(across), 1.)] {
                // Keep the line open at the junction with the relay walks.
                let opening = (span && side != edge.signum()) || (roof && along == Vec3::Z);
                let full = [(start, end)];
                let split = [(start, -2.2), (2.2, end)];
                let runs: &[(f32, f32)] = if opening { &split } else { &full };
                for &(from, to) in runs {
                    for i in 0..((to - from) / 3.2).ceil() as usize {
                        let a = from + 0.22 + i as f32 * 3.2;
                        let b = (a + 1.85).min(to - 0.22);
                        if b - a < 0.48 {
                            continue;
                        }
                        let stripe = |p, inset| point(along * p + across * (edge - side * inset));
                        mark(
                            v,
                            [
                                stripe(a, 0.19),
                                stripe(b, 0.19),
                                stripe(b, 0.43),
                                stripe(a, 0.43),
                            ],
                            Vec3::Y,
                            if ramp { CREAM } else { EDGE },
                        );
                        if span || bridge {
                            // Continue over the lip so the upper route reads from the yard.
                            let lip = |p, down| {
                                let at = surface(along * p + across * (edge + side * 0.018));
                                super::graphics(at - Vec3::Y * down)
                            };
                            mark(
                                v,
                                [lip(a, 0.06), lip(b, 0.06), lip(b, 0.23), lip(a, 0.23)],
                                super::graphics(across * side),
                                EDGE,
                            );
                        }
                    }
                }
            }
        }
        if bridge {
            let inward = -Vec3::X * (hull.min.x + hull.max.x).signum();
            let center = (hull.min + hull.max).with_y(0.) * 0.5;
            for advance in [-2.4, 2.4] {
                let tip = center + inward * (advance + 0.56);
                for wing in [-1., 1.] {
                    let tail = tip - inward * 1.28 + Vec3::Z * wing * 0.90;
                    mark(
                        v,
                        [tail, tip, tip - inward * 0.39, tail - inward * 0.39].map(point),
                        Vec3::Y,
                        CREAM,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
#[test]
fn thornwatch_route_paint_stays_on_the_collision_surfaces() {
    use peck_session::ArenaId;
    let mut vertices = Vec::new();
    thornwatch_routes(&mut vertices);
    assert!(vertices.len() > 500);
    for side in [-1., 1.] {
        for (lo, hi) in [(0.5, 5.8), (6.0, 8.1), (8.2, 8.4)] {
            assert!(vertices.iter().any(|v| {
                v.p[0].signum() == side && (lo..hi).contains(&v.p[1]) && v.n[1] > 0.8
            }));
        }
    }
    for triangle in vertices.chunks_exact(3) {
        for vertex in triangle {
            let position = super::graphics(Vec3::from_array(vertex.p));
            let normal = super::graphics(Vec3::from_array(vertex.n));
            let (fraction, hit_normal) = ArenaId::Thornwatch
                .trace(position + normal * 0.15, -normal * 0.25, 0., 0.)
                .unwrap_or_else(|| panic!("floating route paint at {position}"));
            assert!((0.60..0.75).contains(&fraction), "{position} at {fraction}");
            assert!(
                normal.dot(hit_normal) > 0.97,
                "{position} faces away from its hull"
            );
        }
    }
}

pub(super) fn landscape(v: &mut Vec<Vertex>, map: peck_session::ArenaId) {
    if peck_session::gallery::is_course(map) {
        // The course's own dressing: every detail level needs it.
        super::fairground::dress(v, map);
        super::gorge_props::dress(v, map);
    }
    if matches!(
        map,
        peck_session::ArenaId::GorgeRun | peck_session::ArenaId::Narrows
    ) {
        // A canyon in open desert: sky, a floor far below the rim and
        // buttes standing off either side of the course.
        quad(
            v,
            [
                Vec3::new(-432., -2., -432.),
                Vec3::new(-432., -2., 432.),
                Vec3::new(432., -2., 432.),
                Vec3::new(432., -2., -432.),
            ],
            [0.81, 0.63, 0.46],
            10.,
        );
        sky(v, 24.);
        for (i, [x, z, r, h]) in peck_session::gallery::buttes(map).iter().enumerate() {
            butte(
                v,
                super::graphics(Vec3::new(*x, -2.5, *z)),
                *r,
                *h,
                i as f32 * 2.399963,
            );
        }
        return;
    }
    if map == peck_session::ArenaId::Clover {
        super::clover::landscape(v);
        return;
    }
    if map == peck_session::ArenaId::Serpent {
        super::serpent::landscape(v);
        return;
    }
    if map == peck_session::ArenaId::Quarry {
        super::quarry::landscape(v);
        return;
    }
    if map == peck_session::ArenaId::Polder {
        super::polder::landscape(v);
        return;
    }
    if map == peck_session::ArenaId::Cinder {
        super::cinder::landscape(v);
        return;
    }
    match map {
        peck_session::ArenaId::CoopOval => return super::coop_oval::landscape(v),
        peck_session::ArenaId::Glacier => return super::glacier::landscape(v),
        peck_session::ArenaId::Flyover => return super::flyover::landscape(v),
        peck_session::ArenaId::Mesa => return super::mesa::landscape(v),
        _ => {}
    }
    let savanna = map == peck_session::ArenaId::Thornwatch;
    quad(
        v,
        [
            Vec3::new(-432., -2., -432.),
            Vec3::new(-432., -2., 432.),
            Vec3::new(432., -2., 432.),
            Vec3::new(432., -2., -432.),
        ],
        if savanna {
            [0.68, 0.65, 0.39]
        } else {
            [0.81, 0.63, 0.46]
        },
        if savanna { 22. } else { 10. },
    );
    if savanna {
        thornwatch_routes(v);
        baobab(v);
        grass_verges(v);
        for (i, h) in map
            .hulls()
            .iter()
            .filter(|h| h.name.starts_with("Tree_trunk"))
            .enumerate()
        {
            let center = (h.min + h.max) * 0.5;
            thorn_tree(v, Vec3::new(center.x, 0., -center.z), i as f32 * 1.71, 1.);
        }
        for i in 0..54 {
            let a = i as f32 * 2.399963;
            let pos = Vec3::new(
                a.cos() * (77. + (i % 7) as f32 * 7.),
                -1.9,
                a.sin() * (119. + (i % 9) as f32 * 7.),
            );
            thorn_tree(v, pos, a, 0.64 + (i % 7) as f32 * 0.10);
        }
        // The relay has a lattice mast, a counterweight and a sun-bleached pump rotor.
        let foot = Vec3::new(9.8, 0., 1.9);
        for i in 0..4 {
            let leg = |j: i32, y: f32| {
                let a = j as f32 * std::f32::consts::FRAC_PI_2 + 0.78;
                foot + Vec3::new(
                    a.cos() * (1.70 - y * 0.075),
                    y,
                    a.sin() * (1.70 - y * 0.075),
                )
            };
            beam(v, leg(i, 0.), leg(i, 17.), 0.13, STEEL);
            for level in 0..4 {
                let y = level as f32 * 4.;
                beam(v, leg(i, y), leg(i + 1, y + 4.), 0.07, STEEL);
            }
        }
        let axle = foot + Vec3::Y * 17.2;
        let hub = axle + Vec3::Z * 0.55;
        beam(v, axle - Vec3::Z * 0.15, hub, 0.18, COAL);
        for k in 0..12 {
            let a = k as f32 * std::f32::consts::TAU / 12.;
            let spoke = Vec3::new(a.cos(), a.sin(), 0.);
            let chord = Vec3::new(-spoke.y, spoke.x, 0.);
            quad(
                v,
                [
                    hub + spoke * 0.10 - chord * 0.04,
                    hub + spoke * 2.10 - chord * 0.04,
                    hub + spoke * 2.10 + chord * 0.04,
                    hub + spoke * 0.10 + chord * 0.04,
                ],
                STEEL,
                26.,
            );
            quad(
                v,
                [
                    hub + spoke * 0.94,
                    hub + spoke * 2.4,
                    hub + spoke * 2.53 + chord * 0.63 - Vec3::Z * 0.21,
                    hub + spoke * 1.12 + chord * 0.27 - Vec3::Z * 0.12,
                ],
                if k % 3 == 0 { RUST } else { LINEN },
                26.,
            );
        }
        ridge(v, 270., 1);
        sky(v, 21.);
    } else {
        gorge_window(v);
        ridge(v, 144., 0);
        ridge(v, 219., 1);
        sky(v, 24.);
        for i in 0..36 {
            let a = i as f32 * 2.399963;
            let p = Vec3::new(
                a.cos() * (80. + (i % 7) as f32 * 4.),
                -2.5,
                a.sin() * (122. + (i % 5) as f32 * 4.),
            );
            butte(v, p, 3. + (i % 7) as f32, 5. + (i % 9) as f32 * 2., a);
        }
    }
}

/// A desert butte at `p` (graphics space): broad talus giving way to a
/// narrowing column with a broken cap, `r` wide and `h` tall.
fn butte(v: &mut Vec<Vertex>, p: Vec3, r: f32, h: f32, a: f32) {
    // Broad talus gives way to a narrowing column with a broken cap.
    let rings = [
        (-0.1, 1.43),
        (0.20, 1.01),
        (0.42, 0.72),
        (0.79, 0.59),
        (0.87, 0.67),
        (1., 0.58),
    ];
    let rock = |j: usize, k: i32| {
        let theta = (k % 11) as f32 * std::f32::consts::TAU / 11.;
        let radial =
            r * rings[j].1 * (1. + 0.19 * (theta * 3. + a).sin() + 0.09 * (theta * 5. - a).cos());
        p + Vec3::new(
            theta.cos() * radial + rings[j].0 * r * 0.31,
            h * rings[j].0 + (theta * 2. + a).sin() * rings[j].0 * 1.4,
            theta.sin() * radial * 0.84,
        )
    };
    for k in 0..11 {
        for j in 0..rings.len() - 1 {
            let col = if j == 3 {
                [0.50, 0.34, 0.27]
            } else {
                [0.70, 0.46, 0.32]
            };
            quad(
                v,
                [
                    rock(j, k + 1),
                    rock(j, k),
                    rock(j + 1, k),
                    rock(j + 1, k + 1),
                ],
                col,
                13.,
            );
        }
        tri(
            v,
            p + Vec3::new(r * 0.31, h, 0.),
            rock(5, k + 1),
            rock(5, k),
            [0.77, 0.57, 0.40],
            13.,
        );
    }
}

// ---------------------------------------------------------------------------------------------
// Wild-country dressing for Red Gorge and Thornwatch. Everything here either skins an existing
// hull face (at most 5 cm proud), lies flush on the floor, or stands outside the nets. Overhead
// pennant lines and ankle-high grass tufts are the two named exceptions; the dressing tests at
// the foot of the file check every triangle against the course.json hulls.
// ---------------------------------------------------------------------------------------------
type Hull = peck_session::arena::Hull;
/// Overlay skins on sandstone: layers and lighting come from vertex colour.
const ROCK_SKIN: f32 = 13.5;
/// Flush ground detail with grain and no pattern of its own.
const GROUND: f32 = 20.;
/// Animated dry grass.
const TUFT: f32 = 25.;
/// Pennant lines stay above this height (m), clear of every ledge a rider can reach.
#[cfg(test)]
const OVERHEAD: f32 = 19.5;

fn rnd(seed: u32) -> f32 {
    mix32(seed) as f32 / 4_294_967_296.
}
fn rnd3(a: u32, b: u32, c: u32) -> f32 {
    rnd(mix32(a ^ 0x9E37_79B9)
        .wrapping_add(b.wrapping_mul(0x85EB_CA6B))
        .wrapping_add(c.wrapping_mul(0xC2B2_AE35)))
}
fn name_salt(name: &str) -> u32 {
    mix32(
        name.bytes()
            .fold(7u32, |a, b| a.wrapping_mul(31) ^ u32::from(b)),
    )
}
fn lerp(a: f32, b: f32, t: f32) -> f32 {
    a + (b - a) * t
}
fn shade(c: Paint, k: f32) -> Paint {
    c.map(|x| (x * k).min(1.))
}
fn times(a: Paint, b: Paint) -> Paint {
    [a[0] * b[0], a[1] * b[1], a[2] * b[2]].map(|x| x.min(1.))
}
fn mixc(a: Paint, b: Paint, t: f32) -> Paint {
    [
        lerp(a[0], b[0], t),
        lerp(a[1], b[1], t),
        lerp(a[2], b[2], t),
    ]
}
/// One triangle with a colour per corner, wound so that its normal faces `toward`.
fn gtri(v: &mut Vec<Vertex>, p: [Vec3; 3], c: [Paint; 3], kind: f32, toward: Vec3) {
    let cross = (p[1] - p[0]).cross(p[2] - p[0]);
    if cross.length_squared() < 1e-10 {
        return;
    }
    let flip = cross.dot(toward) < 0.;
    let (p, c) = if flip {
        ([p[0], p[2], p[1]], [c[0], c[2], c[1]])
    } else {
        (p, c)
    };
    let n = (if flip { -cross } else { cross }).normalize().to_array();
    for k in 0..3 {
        v.push(Vertex {
            p: p[k].to_array(),
            n,
            rgb: c[k],
            kind,
            crease: [255, 255, 255, 0],
        });
    }
}
/// Triangle fan over a convex ring, with its own colour at the centre and at each ring point.
fn gfan(
    v: &mut Vec<Vertex>,
    centre: (Vec3, Paint),
    ring: &[(Vec3, Paint)],
    kind: f32,
    toward: Vec3,
) {
    for i in 0..ring.len() {
        let (a, b) = (ring[i], ring[(i + 1) % ring.len()]);
        gtri(v, [centre.0, a.0, b.0], [centre.1, a.1, b.1], kind, toward);
    }
}
/// Fan a convex polygon from its first corner, a colour at every corner.
fn gpoly(v: &mut Vec<Vertex>, pts: &[Vec3], cols: &[Paint], kind: f32, toward: Vec3) {
    for i in 1..pts.len().saturating_sub(1) {
        gtri(
            v,
            [pts[0], pts[i], pts[i + 1]],
            [cols[0], cols[i], cols[i + 1]],
            kind,
            toward,
        );
    }
}
/// Keep the part of a convex polygon where `f >= 0` (f is linear).
fn clip(poly: &[Vec3], f: &dyn Fn(Vec3) -> f32) -> Vec<Vec3> {
    let mut out = Vec::with_capacity(poly.len() + 2);
    for i in 0..poly.len() {
        let (a, b) = (poly[i], poly[(i + 1) % poly.len()]);
        let (fa, fb) = (f(a), f(b));
        if fa >= 0. {
            out.push(a);
        }
        if (fa >= 0.) != (fb >= 0.) {
            out.push(a + (b - a) * (fa / (fa - fb)));
        }
    }
    out
}
fn centroid(p: &[Vec3]) -> Vec3 {
    p.iter().copied().sum::<Vec3>() / p.len().max(1) as f32
}
fn area(p: &[Vec3]) -> f32 {
    (1..p.len().saturating_sub(1))
        .map(|i| (p[i] - p[0]).cross(p[i + 1] - p[0]).length() * 0.5)
        .sum()
}

/// Move the sides of a convex polygon inward by `d`, mitring the corners.
fn inset(pts: &[Vec3], n: Vec3, d: f32) -> Vec<Vec3> {
    let m = pts.len();
    (0..m)
        .map(|i| {
            let (a, b, c) = (pts[(i + m - 1) % m], pts[i], pts[(i + 1) % m]);
            let (i0, i1) = (
                n.cross((b - a).normalize_or_zero()),
                n.cross((c - b).normalize_or_zero()),
            );
            b + (i0 + i1) * d / (1. + i0.dot(i1)).max(0.2)
        })
        .collect()
}
/// A convex face of a hull in render space, counter-clockwise seen from outside.
struct Poly {
    n: Vec3,
    pts: Vec<Vec3>,
}
fn hull_polys(h: &Hull) -> Vec<Poly> {
    let flip = |p: Vec3| Vec3::new(p.x, p.y, -p.z);
    let mut out = Vec::new();
    for pl in h.planes {
        let n = flip(Vec3::new(pl[0], pl[1], pl[2])).normalize_or_zero();
        let mut ring: Vec<Vec3> = Vec::new();
        for p in h.vertices {
            let p = flip(*p);
            if (n.dot(p) - pl[3]).abs() < 0.02 && ring.iter().all(|q| q.distance_squared(p) > 1e-4)
            {
                ring.push(p);
            }
        }
        if ring.len() < 3 {
            continue;
        }
        let c = centroid(&ring);
        let a = n.any_orthonormal_vector();
        let b = n.cross(a);
        let angle = |r: &Vec3| (*r - c).dot(b).atan2((*r - c).dot(a));
        ring.sort_by(|p, q| angle(p).total_cmp(&angle(q)));
        out.push(Poly { n, pts: ring });
    }
    out
}
/// Is a render-space point within `margin` of the inside of a hull?
fn inside(h: &Hull, p: Vec3, margin: f32) -> bool {
    let q = Vec3::new(p.x, p.y, -p.z);
    q.cmpge(h.min - margin).all()
        && q.cmple(h.max + margin).all()
        && h.planes
            .iter()
            .all(|pl| pl[0] * q.x + pl[1] * q.y + pl[2] * q.z - pl[3] <= margin)
}
/// Is the point inside (or within `margin` of) any piece of scenery, ignoring the floor and nets?
fn blocked(hulls: &[Hull], p: Vec3, margin: f32, skip: Option<usize>) -> bool {
    hulls
        .iter()
        .enumerate()
        .any(|(i, h)| Some(i) != skip && !h.name.starts_with("COL_") && inside(h, p, margin))
}

// ---- Sandstone strata --------------------------------------------------------------------------
struct Rock {
    base: Paint,
    tints: [Paint; 8],
}
const SANDSTONE: Rock = Rock {
    base: [0.73, 0.46, 0.31],
    tints: [
        [1., 1., 1.],
        [1.08, 0.90, 0.80],
        [0.90, 0.84, 0.80],
        [1.12, 1.04, 0.88],
        [0.80, 0.68, 0.68],
        [1.04, 0.82, 0.68],
        [0.95, 0.90, 0.76],
        [1.16, 0.92, 0.76],
    ],
};
const SHALE: Rock = Rock {
    base: [0.55, 0.37, 0.32],
    tints: [
        [1., 1., 1.],
        [0.92, 0.88, 0.90],
        [1.10, 0.96, 0.86],
        [0.84, 0.80, 0.86],
        [1.14, 1.02, 0.90],
        [0.78, 0.72, 0.76],
        [1.04, 0.90, 0.80],
        [0.96, 0.92, 0.88],
    ],
};
const GRANITE: Rock = Rock {
    base: [0.62, 0.56, 0.47],
    tints: [
        [1., 1., 1.],
        [1.10, 1.02, 0.92],
        [0.88, 0.90, 0.92],
        [0.96, 1.00, 0.84],
        [1.12, 0.98, 0.84],
        [0.80, 0.78, 0.78],
        [1.04, 1.04, 1.00],
        [0.92, 0.86, 0.80],
    ],
};
const LAYER: f32 = 0.62;
/// Height of a point above the dipping bedding plane; the shader uses the same dip.
fn lvl(p: Vec3) -> f32 {
    p.y - 0.034 * p.x - 0.021 * p.z
}
fn layer_edge(k: i32) -> f32 {
    k as f32 * LAYER + 0.22 * (rnd(k as u32 ^ 0x51ED) - 0.5)
}
/// Skin one sloped or vertical hull face in strata: every layer is a ledge with its own tint,
/// relief (1 to 4.6 cm) and chunking. Rock never stands more than 5 cm from the hull.
fn rock_face(v: &mut Vec<Vertex>, poly: &Poly, rock: &Rock, salt: u32) {
    let n = poly.n;
    let (lo, hi) = poly.pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| {
        (a.min(lvl(*p)), b.max(lvl(*p)))
    });
    let along = Vec3::Y.cross(n).normalize_or_zero();
    let (u0, u1) = poly.pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| {
        (a.min(p.dot(along)), b.max(p.dot(along)))
    });
    for k in (lo / LAYER).floor() as i32 - 1..=(hi / LAYER).ceil() as i32 + 1 {
        let (y0, y1) = (layer_edge(k), layer_edge(k + 1));
        if y1 <= lo + 0.02 || y0 >= hi - 0.02 {
            continue;
        }
        let body = clip(&clip(&poly.pts, &|p| lvl(p) - y0), &|p| y1 - lvl(p));
        if body.len() < 3 {
            continue;
        }
        let kk = k as u32;
        let hard = rnd(kk ^ 0xA5A5);
        let layer = shade(
            times(rock.base, rock.tints[mix32(kk ^ 0x77) as usize % 8]),
            0.94 + 0.12 * rnd(kk ^ 0x1234),
        );
        let reach = 0.02 + 0.026 * hard;
        let thick = y1 - y0;
        let (bl, bt) = if thick > 0.34 {
            (0.05, 0.07)
        } else {
            (0.01, 0.01)
        };
        let cuts = [y0, y0 + bl, y1 - bt, y1];
        for s in 0..3 {
            let (a, b) = (cuts[s], cuts[s + 1]);
            let strip = clip(&clip(&body, &|p| lvl(p) - a), &|p| b - lvl(p));
            if strip.len() < 3 {
                continue;
            }
            // The main strip breaks into chunks along the face, each with its own relief.
            let mut bounds = vec![f32::MIN];
            if s == 1 && u1 - u0 > 2.2 {
                let mut x = u0 + 0.8 + 1.4 * rnd3(salt, kk, 1);
                while x < u1 - 0.5 {
                    bounds.push(x);
                    x += 1.1 + 1.3 * rnd3(salt, kk, bounds.len() as u32 + 1);
                }
            }
            bounds.push(f32::MAX);
            for (j, w) in bounds.windows(2).enumerate() {
                let (c0, c1) = (w[0], w[1]);
                let piece = if bounds.len() > 2 {
                    clip(&clip(&strip, &|p| p.dot(along) - c0), &|p| {
                        c1 - p.dot(along)
                    })
                } else {
                    strip.clone()
                };
                if piece.len() < 3 {
                    continue;
                }
                let m = if s == 1 {
                    0.45 + 0.55 * rnd3(salt, kk, 100 + j as u32)
                } else {
                    1.
                };
                let jitter = 0.96 + 0.08 * rnd3(salt, kk, 200 + j as u32);
                let reach = reach * m;
                let profile = |l: f32| {
                    (if l < y0 + bl {
                        lerp(0.016, reach, (l - y0) / bl)
                    } else if l > y1 - bt {
                        lerp(reach, 0.016, (l - (y1 - bt)) / bt)
                    } else {
                        reach
                    })
                    .clamp(0.014, 0.046)
                };
                let pts: Vec<Vec3> = piece.iter().map(|p| *p + n * profile(lvl(*p))).collect();
                let cols: Vec<Paint> = piece
                    .iter()
                    .map(|p| {
                        let t = ((lvl(*p) - y0) / thick).clamp(0., 1.);
                        shade(
                            layer,
                            jitter
                                * (0.80 + 0.26 * t.powf(0.6))
                                * (0.72 + 0.28 * (p.y / 1.3).clamp(0., 1.)),
                        )
                    })
                    .collect();
                gpoly(v, &pts, &cols, ROCK_SKIN, n);
            }
        }
    }
    chips(v, poly, salt);
}
/// Fresh-fracture scars where the upper edge of a face has spalled away.
fn chips(v: &mut Vec<Vertex>, poly: &Poly, salt: u32) {
    let n = poly.n;
    let c = centroid(&poly.pts);
    let ys = poly.pts.iter().map(|p| p.y);
    let height = ys.clone().fold(f32::MIN, f32::max) - ys.fold(f32::MAX, f32::min);
    let down = (-Vec3::Y + n * n.y).normalize_or_zero();
    for i in 0..poly.pts.len() {
        let (a, b) = (poly.pts[i], poly.pts[(i + 1) % poly.pts.len()]);
        let d = b - a;
        let len = d.length();
        if len < 0.7 || d.y.abs() > 0.35 * len || (a.y + b.y) * 0.5 < c.y + 0.05 {
            continue;
        }
        let count = (len / 1.5) as u32 + 1;
        for j in 0..count {
            let key = i as u32 * 31 + j;
            let t0 = (j as f32 + 0.1 + 0.5 * rnd3(salt, key, 7)) / count as f32;
            let w = (0.3 + 0.5 * rnd3(salt, key, 8)) / len;
            if t0 + w > 1. {
                continue;
            }
            // A ragged, shadowed spall scar: wider than deep and skewed along the edge.
            let depth = (0.10 + 0.22 * rnd3(salt, key, 9)).min(height * 0.4);
            let (pa, pb) = (a + d * t0, a + d * (t0 + w));
            let skew = d / len * (rnd3(salt, key, 10) - 0.5) * 0.4;
            let tip = (pa + pb) * 0.5 + down * depth + skew;
            let q0 = pa + down * depth * 0.35 + skew * 0.3;
            let q1 = pb + down * depth * (0.3 + 0.4 * rnd3(salt, key, 11));
            let lift = n * 0.048;
            let (rim, mid, deep) = ([0.50, 0.33, 0.26], [0.45, 0.29, 0.23], [0.36, 0.23, 0.19]);
            gpoly(
                v,
                &[pa + lift, pb + lift, q1 + lift, tip + lift, q0 + lift],
                &[rim, rim, mid, deep, mid],
                GROUND,
                n,
            );
        }
    }
}
/// Smooth value noise in 0..1 over the ground plane, `cell` metres across.
fn ground_noise(p: Vec3, cell: f32, salt: u32) -> f32 {
    let (x, z) = (p.x / cell, p.z / cell);
    let (ix, iz) = (x.floor(), z.floor());
    let (fx, fz) = (x - ix, z - iz);
    let (sx, sz) = (fx * fx * (3. - 2. * fx), fz * fz * (3. - 2. * fz));
    let at = |dx: f32, dz: f32| rnd3(((ix + dx) as i32) as u32, ((iz + dz) as i32) as u32, salt);
    lerp(
        lerp(at(0., 0.), at(1., 0.), sx),
        lerp(at(0., 1.), at(1., 1.), sx),
        sz,
    )
}
/// Cover a face with a grid of cells `cell` metres across, `lift` proud of it, each corner
/// coloured by `tint`, inset 6 cm from the edges.
fn tinted_cells(
    v: &mut Vec<Vertex>,
    poly: &Poly,
    cell: f32,
    lift: f32,
    tint: &dyn Fn(Vec3) -> Paint,
) {
    let n = poly.n;
    let rim = inset(&poly.pts, n, 0.06);
    let u = n.cross(Vec3::Z).normalize_or(Vec3::X);
    let w = n.cross(u);
    let (u0, u1, w0, w1) = rim.iter().fold(
        (f32::MAX, f32::MIN, f32::MAX, f32::MIN),
        |(a, b, c, d), p| {
            (
                a.min(p.dot(u)),
                b.max(p.dot(u)),
                c.min(p.dot(w)),
                d.max(p.dot(w)),
            )
        },
    );
    let mut a = u0;
    while a < u1 {
        let strip = clip(&clip(&rim, &|p| p.dot(u) - a), &|p| a + cell - p.dot(u));
        let mut b = w0;
        while b < w1 && strip.len() >= 3 {
            let piece = clip(&clip(&strip, &|p| p.dot(w) - b), &|p| b + cell - p.dot(w));
            if piece.len() >= 3 {
                let pts: Vec<Vec3> = piece.iter().map(|p| *p + n * lift).collect();
                let cols: Vec<Paint> = piece.iter().map(|p| tint(*p)).collect();
                gpoly(v, &pts, &cols, GROUND, n);
            }
            b += cell;
        }
        a += cell;
    }
}
/// Rammed earth on a ridden ramp: faint courses and rain streaks in colour only, flush to
/// 1.5 cm, so the riding surface reads as clean as before.
fn earth_face(v: &mut Vec<Vertex>, poly: &Poly) {
    let base = [0.80, 0.64, 0.45];
    let along = Vec3::Y.cross(poly.n).normalize_or(Vec3::X);
    tinted_cells(v, poly, 1.1, 0.015, &|p| {
        let course = (p.y * 2.6 + 0.6 * ground_noise(p, 3., 31)).fract();
        let band = if course < 0.12 { 0.9 } else { 1.0 };
        let streak = ground_noise(Vec3::new(p.dot(along), 0., p.y * 0.15), 0.9, 32);
        let patch = ground_noise(p, 5., 33);
        shade(
            mixc(base, [0.70, 0.50, 0.36], 0.5 * patch),
            band * (0.9 + 0.14 * streak),
        )
    });
}
/// Weathered slickrock over a top face: a grid of cells tinted by two octaves of noise into
/// pale dust, bare rock and dark varnish, with drifted sand in the low patches and loose
/// stones lying flat. Everything stays within 4.5 cm of the face.
fn slickrock_cap(v: &mut Vec<Vertex>, poly: &Poly, shale: bool, salt: u32) {
    let n = poly.n;
    let (dust, bare, varnish) = if shale {
        ([0.90, 0.76, 0.58], [0.78, 0.60, 0.46], [0.58, 0.42, 0.34])
    } else {
        ([0.94, 0.79, 0.58], [0.83, 0.57, 0.40], [0.55, 0.32, 0.23])
    };
    let tint = |p: Vec3| -> (Paint, f32) {
        let broad = ground_noise(p, 6.5, 11);
        let fine = ground_noise(p, 1.7, 12);
        let t = 0.6 * broad + 0.4 * fine;
        let c = if t < 0.45 {
            mixc(dust, bare, (t / 0.45).powf(2.))
        } else if t > 0.6 {
            mixc(bare, varnish, ((t - 0.6) / 0.25).min(1.))
        } else {
            bare
        };
        (shade(c, 0.95 + 0.1 * fine), t)
    };
    tinted_cells(v, poly, 1.3, 0.024, &|p| tint(p).0);
    // Loose stones and sand-blown plates, kept off the edges.
    let inner = inset(&poly.pts, n, 0.6);
    let inside = |p: Vec3| {
        (0..inner.len()).all(|i| {
            let (a, b) = (inner[i], inner[(i + 1) % inner.len()]);
            (b - a).cross(p - a).dot(n) >= 0.
        })
    };
    let count = (area(&poly.pts) * 0.35) as u32;
    for k in 0..count.min(400) {
        let p = poly.pts[0].lerp(
            poly.pts[1 + (mix32(salt ^ k) as usize % (poly.pts.len() - 1))],
            rnd3(salt, k, 21),
        );
        let p = p.lerp(centroid(&poly.pts), rnd3(salt, k, 22));
        if !inside(p) {
            continue;
        }
        let (c, t) = tint(p);
        let r = 0.06 + 0.22 * rnd3(salt, k, 23).powi(3);
        if t < 0.38 && k % 3 == 0 {
            // A ripple of drifted sand in a hollow.
            plate(v, p + n * 0.004, r * 1.8, salt ^ k, shade(dust, 1.03));
        } else {
            pebble(v, p, r.min(0.12), salt ^ k, shade(c, 0.8));
        }
    }
}
/// A dusted cap over a top face, or a shadowed soffit under an arch.
fn cap_face(v: &mut Vec<Vertex>, poly: &Poly, soffit: bool, salt: u32) {
    let c = centroid(&poly.pts);
    let n = poly.n;
    let (rim, mid) = if soffit {
        ([0.46, 0.30, 0.26], [0.56, 0.37, 0.30])
    } else {
        ([0.76, 0.58, 0.42], [0.86, 0.69, 0.51])
    };
    let ring: Vec<(Vec3, Paint)> = poly
        .pts
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let r = rnd3(salt, i as u32, 3);
            (
                c + (*p - c) * 0.94 + n * (0.02 + 0.008 * r),
                shade(rim, 0.92 + 0.14 * r),
            )
        })
        .collect();
    gfan(v, (c + n * 0.038, mid), &ring, GROUND, n);
}
/// A low faceted plate of fallen rock lying flush on the floor.
fn plate(v: &mut Vec<Vertex>, at: Vec3, r: f32, seed: u32, col: Paint) {
    let sides = 5;
    let spin = rnd(seed) * 6.28;
    let ring: Vec<(Vec3, Paint)> = (0..sides)
        .map(|k| {
            let a = spin
                + (k as f32 + 0.35 * (rnd3(seed, k, 1) - 0.5)) * std::f32::consts::TAU
                    / sides as f32;
            let rr = r * (0.7 + 0.4 * rnd3(seed, k, 2));
            (
                at + Vec3::new(a.cos() * rr, 0.020 + 0.008 * rnd3(seed, k, 3), a.sin() * rr),
                shade(col, 0.70 + 0.14 * rnd3(seed, k, 4)),
            )
        })
        .collect();
    gfan(
        v,
        (
            at + Vec3::Y * (0.030 + 0.016 * rnd3(seed, 9, 5)),
            shade(col, 1.04 + 0.1 * rnd3(seed, 8, 6)),
        ),
        &ring,
        GROUND,
        Vec3::Y,
    );
}
/// A small round stone (three facets) on the floor.
fn pebble(v: &mut Vec<Vertex>, at: Vec3, r: f32, seed: u32, col: Paint) {
    let spin = rnd(seed) * 6.28;
    let ring: Vec<(Vec3, Paint)> = (0..3)
        .map(|k| {
            let a = spin + k as f32 * 2.094;
            let rr = r * (0.8 + 0.4 * rnd3(seed, k, 1));
            (
                at + Vec3::new(a.cos() * rr, 0.018, a.sin() * rr),
                shade(col, 0.74 + 0.1 * rnd3(seed, k, 2)),
            )
        })
        .collect();
    gfan(
        v,
        (
            at + Vec3::Y * (0.022 + r * 0.32).min(0.045),
            shade(col, 1.08),
        ),
        &ring,
        GROUND,
        Vec3::Y,
    );
}
/// A flat curled plate of cracked mud.
fn mud_plate(v: &mut Vec<Vertex>, at: Vec3, r: f32, seed: u32) {
    let spin = rnd(seed) * 6.28;
    let ring: Vec<(Vec3, Paint)> = (0..6)
        .map(|k| {
            let a = spin + (k as f32 + 0.3 * (rnd3(seed, k, 1) - 0.5)) * std::f32::consts::TAU / 6.;
            let rr = r * (0.82 + 0.3 * rnd3(seed, k, 2));
            (
                at + Vec3::new(a.cos() * rr, 0.027 + 0.014 * rnd3(seed, k, 3), a.sin() * rr),
                shade([0.66, 0.49, 0.36], 0.92 + 0.16 * rnd3(seed, k, 4)),
            )
        })
        .collect();
    let tone = 0.95 + 0.12 * rnd3(seed, 7, 7);
    gfan(
        v,
        (at + Vec3::Y * 0.020, shade([0.86, 0.68, 0.50], tone)),
        &ring,
        GROUND,
        Vec3::Y,
    );
}
/// A sun-bleached stick or reed lying on the floor.
fn stick(v: &mut Vec<Vertex>, at: Vec3, dir: Vec3, len: f32, width: f32, col: Paint) {
    let side = Vec3::Y.cross(dir).normalize_or_zero() * width;
    let (a, b) = (at - dir * len * 0.5, at + dir * len * 0.5);
    let y = Vec3::Y * 0.024;
    gtri(
        v,
        [a - side + y, b - side + y, b + side + y],
        [shade(col, 0.8), col, col],
        GROUND,
        Vec3::Y,
    );
    gtri(
        v,
        [a - side + y, b + side + y, a + side + y],
        [shade(col, 0.8), col, shade(col, 0.9)],
        GROUND,
        Vec3::Y,
    );
}
/// A drift log: a half-round prism no more than 4 cm tall.
fn drift_log(v: &mut Vec<Vertex>, at: Vec3, dir: Vec3, len: f32, r: f32, col: Paint) {
    let side = Vec3::Y.cross(dir).normalize_or_zero();
    let (a, b) = (at - dir * len * 0.5, at + dir * len * 0.5);
    let ring = |k: usize| {
        let t = k as f32 * std::f32::consts::PI / 5.;
        side * (t.cos() * r) + Vec3::Y * (0.005 + t.sin() * r.min(0.04))
    };
    for k in 0..5 {
        let c = shade(
            col,
            0.78 + 0.11 * k.min(5 - k) as f32 * 0.5 + 0.1 * (k == 2) as u8 as f32,
        );
        gtri(
            v,
            [a + ring(k), b + ring(k), b + ring(k + 1)],
            [c; 3],
            GROUND,
            Vec3::Y + ring(k) * 4.,
        );
        gtri(
            v,
            [a + ring(k), b + ring(k + 1), a + ring(k + 1)],
            [c; 3],
            GROUND,
            Vec3::Y + ring(k) * 4.,
        );
    }
    for (end, out) in [(a, -dir), (b, dir)] {
        for k in 0..5 {
            gtri(
                v,
                [end + Vec3::Y * 0.005, end + ring(k), end + ring(k + 1)],
                [shade(col, 0.55); 3],
                GROUND,
                out,
            );
        }
    }
}
/// A clump of dry grass blades, animated by the wind.
fn tuft(v: &mut Vec<Vertex>, at: Vec3, seed: u32, height: f32, straw: Paint) {
    for j in 0..5 {
        let a = seed as f32 * 0.37 + j as f32 * 2.40;
        let foot = at + Vec3::new(a.sin() * 0.26, 0.04, a.cos() * 0.30);
        let wide = Vec3::new(a.cos(), 0., a.sin()) * 0.045;
        let lean = Vec3::new(
            0.14 + a.sin() * 0.14,
            height * (0.7 + 0.5 * rnd3(seed, j, 1)),
            0.06 + a.cos() * 0.14,
        );
        tri(
            v,
            foot - wide,
            foot + wide,
            foot + lean,
            shade(straw, 0.9 + 0.2 * rnd3(seed, j, 2)),
            TUFT,
        );
    }
}

/// Does a hull get strata? Rideable banks keep their survey paint, so they are left alone.
fn rock_for(h: &Hull, map: peck_session::ArenaId) -> Option<&'static Rock> {
    let n = h.name.to_ascii_lowercase();
    if ["surf", "shelf", "climb", "ramp"]
        .iter()
        .any(|w| n.contains(w))
    {
        return None;
    }
    if map == peck_session::ArenaId::Thornwatch {
        return h.name.starts_with("Kopje").then_some(&GRANITE);
    }
    match h.kind {
        "sandstone" if !h.name.starts_with("COL_") => Some(&SANDSTONE),
        "shale" => Some(&SHALE),
        _ => None,
    }
}
/// The faces of a hull that show: below-floor parts trimmed, buried and tiny faces dropped.
fn exposed(hulls: &[Hull], i: usize) -> Vec<Poly> {
    hull_polys(&hulls[i])
        .into_iter()
        .filter_map(|poly| {
            let poly = Poly {
                n: poly.n,
                pts: clip(&poly.pts, &|p| p.y + 0.01),
            };
            if poly.pts.len() < 3 || area(&poly.pts) < 0.6 {
                return None;
            }
            let c = centroid(&poly.pts);
            (!blocked(hulls, c + poly.n * 0.1, 0., Some(i))).then_some(poly)
        })
        .collect()
}
/// Skin one rock hull: strata ledges on every visible face, dusted caps, shadowed soffits,
/// chipped edges and scree plates flush on the floor at the base.
fn skin_hull(v: &mut Vec<Vertex>, hulls: &[Hull], i: usize, rock: &Rock) {
    let salt = name_salt(hulls[i].name);
    for (f, poly) in exposed(hulls, i).iter().enumerate() {
        let key = salt ^ mix32(f as u32);
        if poly.n.y > 0.8 && matches!(hulls[i].kind, "sandstone" | "shale") {
            slickrock_cap(v, poly, hulls[i].kind == "shale", key);
        } else if poly.n.y > 0.8 {
            cap_face(v, poly, false, key);
        } else if poly.n.y < -0.5 {
            cap_face(v, poly, true, key);
        } else {
            rock_face(v, poly, rock, key);
            scree(v, hulls, poly, key, rock.base);
        }
    }
}
fn rock_skins(v: &mut Vec<Vertex>, map: peck_session::ArenaId) {
    let hulls = map.hulls();
    for i in 0..hulls.len() {
        if let Some(rock) = rock_for(&hulls[i], map) {
            skin_hull(v, hulls, i, rock);
        } else if map == peck_session::ArenaId::RedGorge
            && (hulls[i].name.contains("surf") || hulls[i].name.contains("shelf"))
        {
            // Surf ramps and shelves keep their riding faces clean; only the flat tops weather.
            let salt = name_salt(hulls[i].name);
            for (f, poly) in exposed(hulls, i).iter().enumerate() {
                if poly.n.y > 0.95 {
                    let shale = hulls[i].kind == "shale";
                    slickrock_cap(v, poly, shale, salt ^ mix32(f as u32));
                }
            }
        }
    }
}
/// Fallen rock beside the foot of a face: low plates, flush on the floor.
fn scree(v: &mut Vec<Vertex>, hulls: &[Hull], poly: &Poly, salt: u32, col: Paint) {
    let out = Vec3::new(poly.n.x, 0., poly.n.z).normalize_or_zero();
    if out == Vec3::ZERO {
        return;
    }
    for i in 0..poly.pts.len() {
        let (a, b) = (poly.pts[i], poly.pts[(i + 1) % poly.pts.len()]);
        let len = (b - a).length();
        if len < 0.8 || a.y > 0.15 || b.y > 0.15 {
            continue;
        }
        let count = (len * 0.8) as u32;
        for j in 0..count {
            let key = salt ^ mix32(i as u32 * 97 + j);
            let at = a.lerp(b, rnd3(key, 1, 1)) + out * (0.18 + 1.0 * rnd3(key, 2, 2).powi(2));
            let at = Vec3::new(at.x, 0., at.z);
            if blocked(hulls, at, 0.12, None) {
                continue;
            }
            let r = 0.10 + 0.30 * rnd3(key, 3, 3).powi(2);
            plate(
                v,
                at,
                r,
                key,
                mixc(col, [0.80, 0.60, 0.42], 0.5 * rnd3(key, 4, 4)),
            );
        }
    }
}

// ---- Red Gorge: the dry wash ---------------------------------------------------------------------
/// The wash follows this line (the course shader paints the same bend).
fn bed(z: f32) -> f32 {
    9. * (z * 0.052).sin()
}
const STONES: [Paint; 5] = [
    [0.58, 0.52, 0.44],
    [0.68, 0.57, 0.45],
    [0.50, 0.45, 0.41],
    [0.75, 0.64, 0.50],
    [0.62, 0.46, 0.36],
];
const DRIFTWOOD: [Paint; 3] = [[0.66, 0.56, 0.43], [0.52, 0.42, 0.32], [0.74, 0.66, 0.52]];
const DRY: [Paint; 3] = [[0.78, 0.66, 0.36], [0.70, 0.60, 0.33], [0.84, 0.74, 0.46]];
/// Cracked mud plates, pebbles, flood-debris lines and tufts of dry grass on the wash floor.
fn gorge_floor(v: &mut Vec<Vertex>) {
    let hulls = peck_session::ArenaId::RedGorge.hulls();
    let ok = |p: Vec3, margin: f32| {
        p.x.abs() < 66.5 && p.z.abs() < 107.5 && !blocked(hulls, p, margin, None)
    };
    for i in 0..44u32 {
        let c = Vec3::new(
            lerp(-62., 62., rnd3(i, 1, 11)),
            0.,
            lerp(-102., 102., rnd3(i, 2, 11)),
        );
        if (c.x - bed(c.z)).abs() < 8. || !ok(c, 2.8) {
            continue;
        }
        let radius = 1.8 + 1.6 * rnd3(i, 3, 11);
        let s = 0.95;
        let reach = (radius / s) as i32 + 1;
        for gz in -reach..=reach {
            for gx in -reach..=reach {
                let key = i * 7919 + (gz + 40) as u32 * 131 + (gx + 40) as u32;
                let p = c + Vec3::new(
                    (gx as f32 + 0.5 * (gz & 1) as f32 + 0.35 * (rnd3(key, 1, 12) - 0.5)) * s,
                    0.,
                    (gz as f32 * 0.87 + 0.35 * (rnd3(key, 2, 12) - 0.5)) * s,
                );
                if p.distance(c) > radius * (0.75 + 0.25 * rnd3(key, 3, 12)) || !ok(p, 0.5) {
                    continue;
                }
                mud_plate(v, p, s * 0.5 * (0.82 + 0.18 * rnd3(key, 4, 12)), key);
            }
        }
    }
    for i in 0..900u32 {
        let z = lerp(-104., 104., rnd3(i, 1, 21));
        let x = if rnd3(i, 2, 21) < 0.65 {
            bed(z) + (rnd3(i, 3, 21) - 0.5) * 15.
        } else {
            lerp(-64., 64., rnd3(i, 4, 21))
        };
        let at = Vec3::new(x, 0., z);
        if ok(at, 0.25) {
            let r = 0.025 + 0.07 * rnd3(i, 5, 21).powi(2);
            pebble(v, at, r, i, STONES[(mix32(i) % 5) as usize]);
        }
    }
    // Where a flood once stopped it left a ragged line of sticks, reeds, stones and logs.
    for i in 0..9u32 {
        let z0 = lerp(-92., 92., rnd3(i, 1, 31));
        let bow = rnd3(i, 2, 31) * 4. - 2.;
        let span = 13. + 8. * rnd3(i, 3, 31);
        let (mut s, mut k) = (-span, 0u32);
        while s < span {
            let t = s / span;
            let at = Vec3::new(
                bed(z0) + s,
                0.,
                z0 + bow * (1. - t * t) + (rnd3(i, k, 32) - 0.5) * 0.8,
            );
            let flow = Vec3::new(1., 0., -2. * bow * t / span).normalize();
            let turn = (rnd3(i, k, 35) - 0.5) * 1.4;
            let dir = Vec3::new(
                flow.x * turn.cos() - flow.z * turn.sin(),
                0.,
                flow.x * turn.sin() + flow.z * turn.cos(),
            );
            if ok(at, 0.3) {
                let roll = rnd3(i, k, 33);
                if roll < 0.55 {
                    let col = DRIFTWOOD[(mix32(i + k) % 3) as usize];
                    stick(
                        v,
                        at,
                        dir,
                        0.35 + 0.9 * rnd3(i, k, 36),
                        0.018 + 0.012 * rnd3(i, k, 37),
                        col,
                    );
                } else if roll < 0.8 {
                    pebble(
                        v,
                        at,
                        0.03 + 0.04 * rnd3(i, k, 38),
                        i * 977 + k,
                        STONES[(k % 5) as usize],
                    );
                } else {
                    stick(
                        v,
                        at,
                        dir,
                        0.25 + 0.4 * rnd3(i, k, 39),
                        0.012,
                        DRY[(k % 3) as usize],
                    );
                }
            }
            s += 0.22 + 0.2 * rnd3(i, k, 34);
            k += 1;
        }
        for j in 0..3u32 {
            let t = (rnd3(i, j, 40) - 0.5) * 1.6;
            let at = Vec3::new(bed(z0) + t * span, 0., z0 + bow * (1. - t * t));
            let dir = Vec3::new(1., 0., (rnd3(i, j, 41) - 0.5) * 1.2).normalize();
            if ok(at, 0.8) {
                drift_log(
                    v,
                    at,
                    dir,
                    1. + 1.8 * rnd3(i, j, 42),
                    0.045,
                    DRIFTWOOD[(j % 3) as usize],
                );
            }
        }
    }
    for i in 0..260u32 {
        let z = lerp(-104., 104., rnd3(i, 1, 51));
        let off = 4.5 + 26. * rnd3(i, 2, 51).powi(2);
        let at = Vec3::new(bed(z) + if i % 2 == 0 { off } else { -off }, 0., z);
        if ok(at, 0.5) {
            tuft(v, at, i, 0.2 + 0.2 * rnd3(i, 3, 51), DRY[(i % 3) as usize]);
        }
    }
    // Dry grass also gathers at the foot of the rock.
    for (i, h) in hulls.iter().enumerate() {
        if h.name.starts_with("COL_") || h.min.y > 0.4 {
            continue;
        }
        let c = (h.min + h.max) * 0.5;
        let reach = (h.max.x - h.min.x).max(h.max.z - h.min.z) * 0.5;
        let a = rnd3(i as u32, 1, 61) * 6.28;
        let at = Vec3::new(c.x, 0., -c.z)
            + Vec3::new(a.cos(), 0., a.sin()) * (reach + 0.5 + 1.5 * rnd3(i as u32, 2, 61));
        if ok(at, 0.4) {
            tuft(
                v,
                at,
                1000 + i as u32,
                0.2 + 0.18 * rnd3(i as u32, 3, 61),
                DRY[i % 3],
            );
        }
    }
}

// ---- Props beyond the nets --------------------------------------------------------------------
fn qo(v: &mut Vec<Vertex>, p: [Vec3; 4], col: Paint, kind: f32, out: Vec3) {
    gtri(v, [p[0], p[1], p[2]], [col; 3], kind, out);
    gtri(v, [p[0], p[2], p[3]], [col; 3], kind, out);
}
/// An oriented box. `yaw` turns the local z axis (its front) away from +z.
fn obox(v: &mut Vec<Vertex>, at: Vec3, yaw: f32, half: Vec3, col: Paint, kind: f32) {
    let axes = [
        Vec3::new(yaw.cos(), 0., yaw.sin()),
        Vec3::Y,
        Vec3::new(-yaw.sin(), 0., yaw.cos()),
    ];
    let hs = [half.x, half.y, half.z];
    for a in 0..3 {
        for s in [-1., 1.] {
            let (b, c) = ((a + 1) % 3, (a + 2) % 3);
            let corner = |u: f32, w: f32| {
                at + axes[a] * (s * hs[a]) + axes[b] * (u * hs[b]) + axes[c] * (w * hs[c])
            };
            qo(
                v,
                [
                    corner(-1., -1.),
                    corner(1., -1.),
                    corner(1., 1.),
                    corner(-1., 1.),
                ],
                col,
                kind,
                axes[a] * s,
            );
        }
    }
}
/// A pitched roof over a rectangle: ridge along the local z axis.
fn gable(
    v: &mut Vec<Vertex>,
    at: Vec3,
    yaw: f32,
    hw: f32,
    hd: f32,
    rise: f32,
    roof: Paint,
    wall: Paint,
) {
    let r = Vec3::new(yaw.cos(), 0., yaw.sin());
    let f = Vec3::new(-yaw.sin(), 0., yaw.cos());
    let p = |x: f32, y: f32, z: f32| at + r * x + Vec3::Y * y + f * z;
    for s in [-1., 1.] {
        let out = (r * s * rise + Vec3::Y * hw).normalize();
        qo(
            v,
            [
                p(s * hw, 0., -hd),
                p(s * hw, 0., hd),
                p(0., rise, hd),
                p(0., rise, -hd),
            ],
            roof,
            16.,
            out,
        );
    }
    for z in [-hd, hd] {
        gtri(
            v,
            [p(-hw, 0., z), p(hw, 0., z), p(0., rise, z)],
            [wall; 3],
            15.,
            f * z.signum(),
        );
    }
}
fn yaw_facing(face: Vec3) -> f32 {
    (-face.x).atan2(face.z)
}
/// A lettered board on two posts, facing `face`.
fn sign_board(
    v: &mut Vec<Vertex>,
    foot: Vec3,
    face: Vec3,
    text: &str,
    unit: f32,
    board: Paint,
    ink: Paint,
    height: f32,
) {
    let yaw = yaw_facing(face);
    let width = text.chars().count() as f32 * 6. * unit * 0.5 + 0.35;
    let side = Vec3::Y.cross(face).normalize_or_zero();
    for s in [-1., 1.] {
        beam(
            v,
            foot + side * s * (width - 0.3),
            foot + side * s * (width - 0.3) + Vec3::Y * (height + 0.4),
            0.09,
            [0.36, 0.26, 0.17],
        );
    }
    let centre = foot + Vec3::Y * height;
    obox(
        v,
        centre,
        yaw,
        Vec3::new(width, unit * 5.2, 0.04),
        board,
        4.,
    );
    lettering(v, centre + face * 0.06, side, unit, text, ink);
}
fn ranger_hut(v: &mut Vec<Vertex>, at: Vec3, face: Vec3) {
    let yaw = yaw_facing(face);
    let (r, f) = (Vec3::new(yaw.cos(), 0., yaw.sin()), face);
    let timber = [0.54, 0.37, 0.24];
    let (hw, hd, hh) = (2.4, 1.9, 1.25);
    obox(
        v,
        at + Vec3::Y * hh,
        yaw,
        Vec3::new(hw, hh, hd),
        timber,
        15.,
    );
    obox(
        v,
        at + Vec3::Y * 0.12,
        yaw,
        Vec3::new(hw + 0.15, 0.12, hd + 0.15),
        [0.45, 0.40, 0.36],
        4.,
    );
    gable(
        v,
        at + Vec3::Y * (2. * hh),
        yaw,
        hw + 0.35,
        hd + 0.4,
        1.1,
        [0.60, 0.30, 0.18],
        timber,
    );
    obox(
        v,
        at + r * 1.3 - f * 0.6 + Vec3::Y * 3.1,
        yaw,
        Vec3::splat(0.28).with_y(0.7),
        [0.50, 0.42, 0.37],
        4.,
    );
    // door, window and porch on the front
    obox(
        v,
        at + f * (hd + 0.03) - r * 0.7 + Vec3::Y * 0.95,
        yaw,
        Vec3::new(0.5, 0.95, 0.035),
        [0.30, 0.42, 0.40],
        4.,
    );
    obox(
        v,
        at + f * (hd + 0.03) + r * 1.1 + Vec3::Y * 1.5,
        yaw,
        Vec3::new(0.5, 0.4, 0.035),
        [0.62, 0.78, 0.80],
        4.,
    );
    obox(
        v,
        at + f * (hd + 0.05) + r * 1.1 + Vec3::Y * 1.5,
        yaw,
        Vec3::new(0.56, 0.05, 0.03),
        [0.88, 0.80, 0.62],
        4.,
    );
    for s in [-1., 1.] {
        beam(
            v,
            at + f * (hd + 1.5) + r * s * 2.1,
            at + f * (hd + 1.5) + r * s * 2.1 + Vec3::Y * 2.3,
            0.07,
            [0.36, 0.26, 0.17],
        );
    }
    qo(
        v,
        [
            at + f * (hd + 1.6) - r * 2.3 + Vec3::Y * 2.2,
            at + f * (hd + 1.6) + r * 2.3 + Vec3::Y * 2.2,
            at + f * (hd - 0.1) + r * 2.3 + Vec3::Y * 2.75,
            at + f * (hd - 0.1) - r * 2.3 + Vec3::Y * 2.75,
        ],
        [0.60, 0.30, 0.18],
        16.,
        Vec3::Y,
    );
    drum(
        v,
        at + f * (hd + 0.8) + r * 1.8,
        0.42,
        0.40,
        0.95,
        [0.32, 0.30, 0.28],
    );
    obox(
        v,
        at + f * (hd + 0.7) - r * 0.2 + Vec3::Y * 0.3,
        yaw,
        Vec3::new(0.7, 0.3, 0.25),
        timber,
        15.,
    );
    lettering(
        v,
        at + f * (hd + 0.07) + Vec3::Y * 2.25,
        Vec3::Y.cross(f),
        0.07,
        "RANGER",
        CREAM,
    );
}
fn water_tank(v: &mut Vec<Vertex>, at: Vec3) {
    for (x, z) in [(-1.1, -1.1), (1.1, -1.1), (1.1, 1.1), (-1.1, 1.1)] {
        beam(
            v,
            at + Vec3::new(x, 0., z),
            at + Vec3::new(x * 0.9, 4.2, z * 0.9),
            0.14,
            [0.36, 0.26, 0.17],
        );
    }
    for y in [1.4, 2.8] {
        for k in 0..4 {
            let (a, b) = (
                [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)][k],
                [(-1., -1.), (1., -1.), (1., 1.), (-1., 1.)][(k + 1) % 4],
            );
            beam(
                v,
                at + Vec3::new(a.0, y, a.1) * 1.05,
                at + Vec3::new(b.0, y + 0.5, b.1) * 1.05,
                0.05,
                [0.30, 0.22, 0.15],
            );
        }
    }
    drum(v, at + Vec3::Y * 4.2, 1.5, 1.5, 2.1, [0.52, 0.34, 0.24]);
    for k in 0..12 {
        let a = k as f32 * std::f32::consts::TAU / 12.;
        let b = (k + 1) as f32 * std::f32::consts::TAU / 12.;
        let rim = |t: f32| at + Vec3::new(t.cos() * 1.65, 6.3, t.sin() * 1.65);
        tri(
            v,
            at + Vec3::Y * 7.1,
            rim(b),
            rim(a),
            [0.58, 0.28, 0.17],
            16.,
        );
    }
    for y in [4.9, 5.7] {
        drum(v, at + Vec3::Y * y, 1.52, 1.52, 0.07, [0.20, 0.17, 0.15]);
    }
}
fn ore_cart(v: &mut Vec<Vertex>, at: Vec3) {
    for z in [-0.6, 0.6] {
        obox(
            v,
            at + Vec3::new(0., 0.06, z),
            0.,
            Vec3::new(6., 0.06, 0.05),
            [0.28, 0.24, 0.22],
            4.,
        );
    }
    for k in 0..12 {
        obox(
            v,
            at + Vec3::new(-5.6 + k as f32 * 1.0, 0.02, 0.),
            0.,
            Vec3::new(0.12, 0.03, 0.85),
            [0.40, 0.29, 0.19],
            15.,
        );
    }
    let body = at + Vec3::new(1.2, 0.95, 0.);
    obox(
        v,
        body,
        0.,
        Vec3::new(1.4, 0.55, 0.85),
        [0.46, 0.27, 0.18],
        4.,
    );
    obox(
        v,
        body + Vec3::Y * 0.6,
        0.,
        Vec3::new(1.5, 0.05, 0.92),
        [0.26, 0.22, 0.20],
        4.,
    );
    for (x, z) in [(-0.7, -0.6), (-0.7, 0.6), (0.7, -0.6), (0.7, 0.6)] {
        wheel(v, at + Vec3::new(1.2 + x, 0.34, z * 1.1), 0.32, 0.04);
    }
    // a heap of ore above the rim
    for k in 0..7 {
        let a = k as f32 * 0.9;
        boulder(
            v,
            body + Vec3::new(a.cos() * 0.7, 0.55, a.sin() * 0.4),
            0.38 + 0.1 * (k % 3) as f32,
            400 + k,
            [0.34, 0.30, 0.28],
        );
    }
}
/// A lumpy low-poly rock resting on the ground at `at`.
fn boulder(v: &mut Vec<Vertex>, at: Vec3, r: f32, seed: u32, col: Paint) {
    let rings = [(0., 1.0), (0.55, 0.9), (0.95, 0.5)];
    let n = 7;
    let pt = |j: usize, k: u32| {
        let a = (k % n) as f32 * std::f32::consts::TAU / n as f32 + seed as f32;
        let jag = 0.78 + 0.45 * rnd3(seed, k % n, j as u32);
        at + Vec3::new(
            a.cos() * rings[j].1 * jag,
            rings[j].0 * (0.85 + 0.3 * rnd3(seed, k % n, 9)),
            a.sin() * rings[j].1 * jag * 0.9,
        ) * r
            + Vec3::Y * 0.
    };
    let top = at + Vec3::Y * r * 1.1;
    for k in 0..n {
        let tone = 0.82 + 0.3 * rnd3(seed, k, 5);
        for j in 0..2 {
            let q = [pt(j, k), pt(j, k + 1), pt(j + 1, k + 1), pt(j + 1, k)];
            qo(
                v,
                q,
                shade(col, tone * (0.85 + 0.2 * j as f32)),
                4.,
                q.iter().copied().sum::<Vec3>() * 0.25 - at,
            );
        }
        gtri(
            v,
            [pt(2, k), pt(2, k + 1), top],
            [shade(col, tone * 1.18); 3],
            4.,
            Vec3::Y,
        );
    }
}
fn dead_tree(v: &mut Vec<Vertex>, at: Vec3, seed: u32, size: f32) {
    let bone = [0.62, 0.55, 0.46];
    let dark = [0.42, 0.35, 0.29];
    let lean = Vec3::new(rnd3(seed, 1, 1) - 0.5, 0., rnd3(seed, 2, 1) - 0.5) * 0.9 * size;
    let top = at + Vec3::Y * (4.2 + 2. * rnd3(seed, 3, 1)) * size + lean * 3.;
    beam(v, at, at + Vec3::Y * 1.2 * size, 0.34 * size, dark);
    beam(v, at + Vec3::Y * size, top, 0.22 * size, bone);
    for j in 0..6u32 {
        let t = 0.35 + 0.6 * rnd3(seed, j, 2);
        let from = (at + Vec3::Y * size).lerp(top, t);
        let a = rnd3(seed, j, 3) * 6.28;
        let dir = Vec3::new(a.cos() * 0.9, 0.5 + 0.5 * rnd3(seed, j, 4), a.sin() * 0.9).normalize();
        let len = (1.6 + 2. * rnd3(seed, j, 5)) * size * (1.2 - 0.5 * t);
        let tip = from + dir * len;
        beam(v, from, tip, 0.09 * size, bone);
        for m in 0..2u32 {
            let mid = from.lerp(tip, 0.45 + 0.3 * m as f32);
            let d2 = (dir + Vec3::new(rnd3(seed, j, 6 + m) - 0.5, 0.3, rnd3(seed, j, 8 + m) - 0.5))
                .normalize();
            beam(v, mid, mid + d2 * len * 0.5, 0.045 * size, bone);
        }
    }
}
fn scrub(v: &mut Vec<Vertex>, at: Vec3, seed: u32, r: f32) {
    let col = [0.52 + 0.08 * rnd(seed), 0.50 + 0.06 * rnd(seed ^ 1), 0.33];
    canopy(v, at + Vec3::Y * r * 0.2, r, seed as f32, col);
}
/// A string of prayer flags strung from `a` to `b`, sagging by `sag`.
fn prayer_line(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, sag: f32, seed: u32) {
    let along = (b - a).normalize_or_zero();
    let across = along.cross(Vec3::Y).normalize_or_zero();
    let point = |t: f32| a + (b - a) * t - Vec3::Y * sag * 4. * t * (1. - t);
    let steps = 24;
    for k in 0..steps {
        let (p, q) = (
            point(k as f32 / steps as f32),
            point((k + 1) as f32 / steps as f32),
        );
        quad(
            v,
            [
                p - across * 0.04,
                p + across * 0.04,
                q + across * 0.04,
                q - across * 0.04,
            ],
            COAL,
            4.,
        );
    }
    let colours = [
        [0.17, 0.36, 0.62],
        LINEN,
        [0.74, 0.22, 0.17],
        [0.24, 0.50, 0.30],
        [0.93, 0.74, 0.22],
    ];
    let flags = ((b - a).length() / 0.95) as u32;
    for i in 0..flags {
        let t = (i as f32 + 0.5) / flags as f32;
        let (p, q) = (point(t) - along * 0.34, point(t) + along * 0.34);
        let col = colours[(i + seed) as usize % 5];
        cloth(v, [p, q, q - Vec3::Y * 0.8], [0., 0., 1.], col);
        cloth(
            v,
            [p, q - Vec3::Y * 0.8, p - Vec3::Y * 0.8],
            [0., 1., 1.],
            col,
        );
    }
}
fn pole(v: &mut Vec<Vertex>, foot: Vec3, top: f32) {
    beam(v, foot, foot + Vec3::Y * top, 0.2, [0.40, 0.30, 0.21]);
}
fn hoodoo(i: u32) -> (Vec3, f32) {
    let a = i as f32 * 2.399963;
    (
        Vec3::new(
            a.cos() * (80. + (i % 7) as f32 * 4.),
            -2.5,
            a.sin() * (122. + (i % 5) as f32 * 4.),
        ),
        (3. + (i % 7) as f32) * 1.8,
    )
}
fn clear_of_hoodoos(p: Vec3, r: f32) -> bool {
    (0..36).all(|i| {
        let (c, rr) = hoodoo(i);
        (c.x - p.x).hypot(c.z - p.z) > rr + r
    })
}
/// The first of a few candidate spots that stands clear of the hoodoo ring
/// and the rodeo bleachers.
fn pick(spots: &[(f32, f32)], r: f32) -> Vec3 {
    spots
        .iter()
        .map(|&(x, z)| Vec3::new(x, -2., z))
        .find(|p| clear_of_hoodoos(*p, r) && clear_of_stands(*p, r * 0.6))
        .unwrap_or(Vec3::new(spots[0].0, -2., spots[0].1))
}
/// Ranger hut, water tank, ore cart, signs, dead trees, boulders and scrub beyond the nets.
fn gorge_outside(v: &mut Vec<Vertex>) {
    let hut = pick(&[(-78., 24.), (-79., -6.), (-78., 56.), (-79., -40.)], 6.);
    ranger_hut(v, hut, Vec3::X);
    water_tank(v, pick(&[(-79., -26.), (-78., 82.), (-80., -52.)], 5.));
    ore_cart(v, pick(&[(82., -34.), (82., 12.), (83., 60.)], 8.));
    let side = |x: f32| if x < 0. { Vec3::X } else { -Vec3::X };
    for (x, z, text, unit, height) in [
        (-74., -64., "RED GORGE", 0.12, 6.4),
        (74., 20., "HIGH WATER", 0.1, 5.8),
        (-74., 52., "MIND THE WASH", 0.07, 4.2),
        (74., -58., "DANGER", 0.1, 5.2),
        (-74., 86., "TRAIL", 0.09, 4.4),
        (74., 76., "OLD MINE", 0.09, 4.6),
    ] {
        sign_board(
            v,
            Vec3::new(x, -2., z),
            side(x),
            text,
            unit,
            [0.46, 0.27, 0.19],
            CREAM,
            height,
        );
    }
    // Saguaros, prickly pear, scrub and rock piles from the gorge set, out past the nets.
    {
        use super::gorge_props::Prop;
        const KINDS: [(Prop, f32, f32); 8] = [
            (Prop::SaguaroA, 1.7, 2.5),
            (Prop::SaguaroB, 1.7, 2.5),
            (Prop::SaguaroA, 1.4, 2.0),
            (Prop::PricklyPear, 1.8, 2.6),
            (Prop::Scrub, 2.0, 3.0),
            (Prop::RocksB, 2.0, 3.4),
            (Prop::RocksA, 1.6, 2.6),
            (Prop::DeadTree, 1.5, 2.1),
        ];
        let mut spots = Vec::new();
        for i in 0..140u32 {
            let side = if i % 2 == 0 { 1. } else { -1. };
            let (x, z) = if i % 5 == 4 {
                // Beyond the ends.
                (
                    lerp(-70., 70., rnd3(i, 1, 91)),
                    side * (114. + 14. * rnd3(i, 2, 91)),
                )
            } else {
                (
                    side * (71. + 34. * rnd3(i, 1, 91)),
                    lerp(-120., 120., rnd3(i, 2, 91)),
                )
            };
            let p = Vec3::new(x, -2., z);
            let (prop, lo, hi) = KINDS[mix32(i ^ 0x5A5A) as usize % KINDS.len()];
            if clear_of_hoodoos(p, 2.5)
                && clear_of_stands(p, 2.5)
                && (p - hut).length() > 9.
                && spots
                    .iter()
                    .all(|s: &(Prop, Vec3, f32, f32)| (s.1 - p).length() > 5.)
            {
                spots.push((prop, p, rnd3(i, 3, 91) * 6.28, lerp(lo, hi, rnd3(i, 4, 91))));
            }
        }
        super::gorge_props::scatter(v, &spots);
    }
    // Landmark formations between the hoodoo ring and the cliffs (which start ~135 m out).
    {
        use super::gorge_props::Landmark;
        super::gorge_props::landmarks(
            v,
            &[
                (Landmark::Arch, Vec3::new(-122., -3., 8.), 1.57, 0.75),
                (Landmark::Fin, Vec3::new(122., -3., -20.), 1.57, 0.55),
                (Landmark::Spires, Vec3::new(104., -3., 78.), 2.2, 0.8),
                (Landmark::BalancedRock, Vec3::new(108., -3., -84.), 0.9, 0.8),
                (Landmark::Fin, Vec3::new(-104., -3., -86.), 2.4, 0.5),
                (Landmark::Spires, Vec3::new(-100., -3., 88.), 4.0, 0.7),
            ],
        );
    }
    for i in 0..16u32 {
        let z = lerp(-112., 112., rnd3(i, 1, 71));
        let x = (73. + 22. * rnd3(i, 2, 71)) * if i % 2 == 0 { 1. } else { -1. };
        let p = Vec3::new(x, -2., z);
        if clear_of_hoodoos(p, 2.) && clear_of_stands(p, 2.) && (p - hut).length() > 8. {
            dead_tree(v, p, i, 0.8 + 0.5 * rnd3(i, 3, 71));
        }
    }
    for i in 0..26u32 {
        let (x, z) = if i % 2 == 0 {
            (
                (72. + 20. * rnd3(i, 1, 81)) * if i % 4 == 0 { 1. } else { -1. },
                lerp(-115., 115., rnd3(i, 2, 81)),
            )
        } else {
            (
                lerp(-80., 80., rnd3(i, 1, 82)),
                (111. + 18. * rnd3(i, 2, 82)) * if i % 4 == 1 { 1. } else { -1. },
            )
        };
        let p = Vec3::new(x, -2., z);
        if clear_of_hoodoos(p, 1.5) && clear_of_stands(p, 2.5) {
            let r = 0.6 + 1.2 * rnd3(i, 3, 81);
            boulder(
                v,
                p,
                r,
                i,
                mixc([0.66, 0.43, 0.30], [0.55, 0.40, 0.33], rnd3(i, 4, 81)),
            );
            if r > 1. {
                boulder(
                    v,
                    p + Vec3::new(r * 1.1, 0., r * 0.3),
                    r * 0.5,
                    i + 50,
                    [0.70, 0.46, 0.32],
                );
            }
        }
    }
    for i in 0..30u32 {
        let z = lerp(-112., 112., rnd3(i, 1, 91));
        let x = (72. + 16. * rnd3(i, 2, 91)) * if i % 2 == 0 { 1. } else { -1. };
        let p = Vec3::new(x, -2., z);
        if clear_of_hoodoos(p, 1.2) && clear_of_stands(p, 1.) {
            scrub(v, p, i, 0.7 + 0.6 * rnd3(i, 3, 91));
        }
    }
    rodeo_bleachers(v);
    // Pennants along the nets (a pole that would stand in a hoodoo is left out, and its lines).
    for sx in [-1., 1.] {
        let x = 71.5 * sx;
        let free = |z: f32| clear_of_hoodoos(Vec3::new(x, -2., z), 1.);
        for k in 0..9 {
            let z = -100. + k as f32 * 25.;
            if !free(z) {
                continue;
            }
            pole(v, Vec3::new(x, -2., z), 6.2);
            if k < 8 && free(z + 25.) {
                let (a, b) = (Vec3::new(x, 4.1, z), Vec3::new(x, 4.1, z + 25.));
                bunting(v, a, b, 1.1, (z as i32 + 500) as u32);
            }
        }
    }
}
const TIMBER: [Paint; 3] = [[0.56, 0.41, 0.28], [0.47, 0.34, 0.24], [0.63, 0.48, 0.33]];
const TIN: [Paint; 2] = [[0.66, 0.33, 0.24], [0.78, 0.66, 0.50]];
/// Rows in a rodeo bleacher, the step between them and the rise per row.
const RODEO_ROWS: u32 = 6;
const RODEO_STEP: f32 = 1.35;
const RODEO_RISE: f32 = 0.62;
/// Where the rodeo bleachers stand: the side (+1 east, -1 west) and the
/// centre of each along z, in the stretches of rim the hoodoos leave free.
/// Each is 14 m long, 1.5 m clear of the nets.
const RODEO_STANDS: [(f32, f32); 4] = [(1., -18.), (1., 98.), (-1., -10.), (-1., 96.)];
const RODEO_HALF: f32 = 7.;
/// Plain timber bleachers outside the nets, packed with locals who came out
/// to watch: the gorge's answer to the Coop's grandstand. The fans are the
/// Coop's, so they rock and roar on a knock-off the same way. Returns the
/// number of figures.
fn rodeo_bleachers(v: &mut Vec<Vertex>) -> usize {
    let mut figures = 0;
    for (n, &(side, zc)) in RODEO_STANDS.iter().enumerate() {
        // Build every stand on the east side, facing -x, and mirror the west ones.
        let mut part = Vec::new();
        let (z0, z1) = (zc - RODEO_HALF, zc + RODEO_HALF);
        let x0 = 73.;
        let ground = -2.;
        for j in 0..RODEO_ROWS {
            let x = x0 + j as f32 * RODEO_STEP;
            let h = ground + 0.45 + j as f32 * RODEO_RISE;
            // The tread and the bench plank, then a footboard closing the riser.
            slab(
                &mut part,
                Vec3::new(x, h - 0.12, z0),
                Vec3::new(x + RODEO_STEP, h, z1),
                TIMBER[(j % 2) as usize],
            );
            slab(
                &mut part,
                Vec3::new(x + 0.42, h, z0 + 0.2),
                Vec3::new(x + 0.74, h + 0.36, z1 - 0.2),
                TIMBER[2],
            );
            for k in 0..=7 {
                let z = z0 + k as f32 * (z1 - z0) / 7.;
                beam(
                    &mut part,
                    Vec3::new(x + RODEO_STEP * 0.5, ground, z),
                    Vec3::new(x + RODEO_STEP * 0.5, h - 0.12, z),
                    0.09,
                    TIMBER[1],
                );
            }
            for seat in 0..24u32 {
                let hash = mix32(n as u32 * 7717 + j * 977 + seat * 17 + 11);
                // A country crowd: thinner at the back and with gaps between families.
                if (hash >> 3) % 100 < 22 + j * 6 {
                    continue;
                }
                let bench = Vec3::new(x + 0.62, h + 0.36, z0 + 0.4 + seat as f32 * 0.55);
                fan(&mut part, bench, h, mix32(hash ^ 0x5EED_0042), None);
                figures += 1;
            }
        }
        // A tin roof on posts, high at the back, to shade the top rows.
        let back = x0 + RODEO_ROWS as f32 * RODEO_STEP;
        let (front_h, back_h) = (ground + 5.4, ground + 6.6);
        for k in 0..=3 {
            let z = z0 + k as f32 * (z1 - z0) / 3.;
            beam(
                &mut part,
                Vec3::new(back, ground, z),
                Vec3::new(back, back_h, z),
                0.13,
                TIMBER[1],
            );
            beam(
                &mut part,
                Vec3::new(x0 + 2.2, ground, z),
                Vec3::new(x0 + 2.2, front_h, z),
                0.11,
                TIMBER[1],
            );
        }
        for k in 0..7 {
            let (za, zb) = (z0 - 0.5 + k as f32 * 2.15, z0 - 0.5 + (k + 1) as f32 * 2.15);
            let col = TIN[(mix32(n as u32 * 31 + k) % 5 == 0) as usize];
            qo(
                &mut part,
                [
                    Vec3::new(x0 + 1.6, front_h, za),
                    Vec3::new(back + 0.4, back_h, za),
                    Vec3::new(back + 0.4, back_h, zb),
                    Vec3::new(x0 + 1.6, front_h, zb),
                ],
                col,
                GROUND,
                Vec3::Y,
            );
        }
        // Bunting along the roof's front edge.
        bunting(
            &mut part,
            Vec3::new(x0 + 1.6, front_h - 0.05, z0),
            Vec3::new(x0 + 1.6, front_h - 0.05, z1),
            0.5,
            n as u32 * 13 + 7,
        );
        if side < 0. {
            mirror_x(&mut part);
        }
        v.extend(part);
    }
    figures
}
/// The middle of each rodeo bleacher's seating, in world coordinates (the
/// stadium is built in graphics coordinates, where z runs the other way).
pub(crate) fn rodeo_stand_centres() -> [Vec3; RODEO_STANDS.len()] {
    RODEO_STANDS.map(|(side, zc)| {
        Vec3::new(
            side * (73. + RODEO_ROWS as f32 * RODEO_STEP * 0.5),
            -2. + RODEO_ROWS as f32 * RODEO_RISE * 0.5 + 1.,
            -zc,
        )
    })
}
/// Whether `p` stands at least `r` clear of every rodeo bleacher.
fn clear_of_stands(p: Vec3, r: f32) -> bool {
    RODEO_STANDS.iter().all(|&(side, zc)| {
        let x = p.x * side;
        let inside_x = x > 72. - r && x < 73. + RODEO_ROWS as f32 * RODEO_STEP + 1. + r;
        let inside_z = (p.z - zc).abs() < RODEO_HALF + 1. + r;
        !(inside_x && inside_z)
    })
}
/// Mirror a built part across x = 0, keeping its triangles facing outward.
fn mirror_x(part: &mut [Vertex]) {
    for x in part.iter_mut() {
        x.p[0] = -x.p[0];
        x.n[0] = -x.n[0];
    }
    for t in part.chunks_exact_mut(3) {
        t.swap(1, 2);
    }
}
/// Prayer flags across the gorge, at least `OVERHEAD` above the floor along their whole length.
fn gorge_flags(v: &mut Vec<Vertex>) {
    for (z, seed) in [(-48., 1), (36., 3)] {
        for sx in [-1., 1.] {
            pole(v, Vec3::new(75.5 * sx, -2., z), 28.);
        }
        prayer_line(
            v,
            Vec3::new(-75.5, 25.8, z),
            Vec3::new(75.5, 25.8, z),
            4.6,
            seed,
        );
    }
}

// ---- Thornwatch ---------------------------------------------------------------------------------
/// Coursed stone blocks over a masonry wall, on the same grid the shader draws its mortar on.
fn stone_skin(v: &mut Vec<Vertex>, poly: &Poly, salt: u32) {
    let n = poly.n;
    let along_z = n.x.abs() > 0.5;
    let s_of = |p: Vec3| if along_z { p.z } else { p.x };
    let (lo, hi) = poly
        .pts
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.y), b.max(p.y)));
    for r in (lo / 0.65).floor() as i32..(hi / 0.65).ceil() as i32 {
        let (y0, y1) = (r as f32 * 0.65, (r + 1) as f32 * 0.65);
        let strip = clip(&clip(&poly.pts, &|p| p.y - y0), &|p| y1 - p.y);
        if strip.len() < 3 {
            continue;
        }
        let (s0, s1) = strip.iter().fold((f32::MAX, f32::MIN), |(a, b), p| {
            (a.min(s_of(*p)), b.max(s_of(*p)))
        });
        let shift = 0.63 * r as f32;
        for m in ((s0 + shift) / 1.24).floor() as i32..=((s1 + shift) / 1.24).floor() as i32 {
            let (a, b) = (m as f32 * 1.24 - shift, (m + 1) as f32 * 1.24 - shift);
            let block = clip(&clip(&strip, &|p| s_of(p) - a), &|p| b - s_of(p));
            if block.len() < 3 || area(&block) < 0.03 {
                continue;
            }
            let key = salt ^ mix32((r * 131 + m) as u32);
            let reach = 0.02 + 0.026 * rnd3(key, 1, 1);
            let base = mixc(
                [0.72, 0.64, 0.49],
                [0.60, 0.50, 0.38],
                rnd3(key, 3, 3).powi(2),
            );
            let tone = 0.88 + 0.24 * rnd3(key, 2, 2);
            let c = centroid(&block);
            let ring: Vec<(Vec3, Paint)> = block
                .iter()
                .map(|p| (c + (*p - c) * 0.985 + n * 0.016, shade(base, tone * 0.88)))
                .collect();
            gfan(v, (c + n * reach, shade(base, tone * 1.06)), &ring, 17., n);
        }
    }
}
/// A pale coping stone course along the edge of a top face.
fn coping(v: &mut Vec<Vertex>, poly: &Poly, salt: u32) {
    let n = poly.n;
    let inner = inset(&poly.pts, n, 0.14);
    for i in 0..poly.pts.len() {
        let j = (i + 1) % poly.pts.len();
        let tone = 0.92 + 0.16 * rnd3(salt, i as u32, 1);
        let (outer, inside) = (
            shade([0.82, 0.76, 0.60], tone),
            shade([0.72, 0.66, 0.52], tone),
        );
        let lift = n * 0.028;
        gpoly(
            v,
            &[
                poly.pts[i] + lift,
                poly.pts[j] + lift,
                inner[j] + lift,
                inner[i] + lift,
            ],
            &[outer, outer, inside, inside],
            GROUND,
            n,
        );
    }
}
/// Horizontal boards (about 22 cm wide, with butt joints) over a timber or walkway face.
fn plank_skin(v: &mut Vec<Vertex>, poly: &Poly, base: Paint, salt: u32) {
    let n = poly.n;
    let m = poly.pts.len();
    let (mut u, mut best) = (Vec3::X, 0.);
    for i in 0..m {
        let d = poly.pts[(i + 1) % m] - poly.pts[i];
        if d.length() > best {
            best = d.length();
            u = d / best;
        }
    }
    let w = n.cross(u).normalize_or_zero();
    let span = |axis: Vec3, pts: &[Vec3]| {
        pts.iter().fold((f32::MAX, f32::MIN), |(a, b), p| {
            (a.min(p.dot(axis)), b.max(p.dot(axis)))
        })
    };
    let (w0, w1) = span(w, &poly.pts);
    for r in (w0 / 0.22).floor() as i32..(w1 / 0.22).ceil() as i32 {
        let (a, b) = (r as f32 * 0.22, (r + 1) as f32 * 0.22);
        let strip = clip(&clip(&poly.pts, &|p| p.dot(w) - a), &|p| b - p.dot(w));
        if strip.len() < 3 {
            continue;
        }
        let (u0, u1) = span(u, &strip);
        let mut x = u0 - rnd3(salt, r as u32, 1) * 1.2;
        let mut k = 0;
        while x < u1 {
            let next = x + 1.0 + 1.4 * rnd3(salt, r as u32, 2 + k);
            let cell = clip(&clip(&strip, &|p| p.dot(u) - x), &|p| next - p.dot(u));
            k += 1;
            x = next;
            if cell.len() < 3 || area(&cell) < 0.01 {
                continue;
            }
            let key = salt ^ mix32((r * 57) as u32 + k);
            let tone = 0.8 + 0.35 * rnd3(key, 3, 3);
            let c = centroid(&cell);
            let lift = n * (0.016 + 0.014 * rnd3(key, 4, 4));
            let pts: Vec<Vec3> = cell.iter().map(|p| c + (*p - c) * 0.99 + lift).collect();
            let cols: Vec<Paint> = cell
                .iter()
                .map(|p| {
                    shade(
                        base,
                        tone * (0.86 + 0.16 * ((p.dot(w) - a) / 0.22).clamp(0., 1.)),
                    )
                })
                .collect();
            gpoly(v, &pts, &cols, 15., n);
        }
    }
}
/// Board skins on the timber and walkway hulls: the sides of the Thornwatch relay walks and
/// the roofs of the Red Gorge workings. Rideable tops carry route paint, so they stay bare.
fn plank_hulls(v: &mut Vec<Vertex>, map: peck_session::ArenaId) {
    let hulls = map.hulls();
    for (i, h) in hulls.iter().enumerate() {
        if !matches!(h.kind, "timber" | "walkway") || h.name.starts_with("Tree_trunk") {
            continue;
        }
        let base = if h.kind == "walkway" {
            [0.30, 0.50, 0.47]
        } else {
            [0.58, 0.40, 0.25]
        };
        let salt = name_salt(h.name);
        for (f, poly) in exposed(hulls, i).iter().enumerate() {
            let rideable_top = poly.n.y > 0.8 && map == peck_session::ArenaId::Thornwatch;
            // Signal_walk sides carry the route's lip stripe: leave them bare.
            let painted_side = h.name.starts_with("Signal_walk") && poly.n.y.abs() < 0.5;
            if poly.n.y < -0.5 || rideable_top || painted_side {
                continue;
            }
            plank_skin(v, poly, base, salt ^ mix32(f as u32));
        }
    }
}
/// Corrugated sheets with lap seams, rust and patched galvanising on a roof.
fn tin_sheets(v: &mut Vec<Vertex>, poly: &Poly, salt: u32) {
    let n = poly.n;
    let (s0, s1) = poly
        .pts
        .iter()
        .fold((f32::MAX, f32::MIN), |(a, b), p| (a.min(p.x), b.max(p.x)));
    for m in (s0 / 0.92).floor() as i32..=(s1 / 0.92).floor() as i32 {
        let (a, b) = (m as f32 * 0.92, (m + 1) as f32 * 0.92);
        let sheet = clip(&clip(&poly.pts, &|p| p.x - a), &|p| b - p.x);
        if sheet.len() < 3 || area(&sheet) < 0.05 {
            continue;
        }
        let key = salt ^ mix32(m as u32);
        let pale = rnd3(key, 1, 1) > 0.82;
        let base = if pale {
            [0.66, 0.63, 0.56]
        } else {
            [0.59, 0.29, 0.17]
        };
        let tone = 0.82 + 0.4 * rnd3(key, 2, 2);
        let c = centroid(&sheet);
        let lift = n * (0.018 + 0.012 * rnd3(key, 3, 3));
        let ring: Vec<(Vec3, Paint)> = sheet
            .iter()
            .map(|p| {
                (
                    c + (*p - c) * 0.993 + lift,
                    shade(base, tone * (0.9 + 0.1 * rnd3(key, 4, 4))),
                )
            })
            .collect();
        gfan(v, (c + lift, shade(base, tone * 1.05)), &ring, 16., n);
        let seam = clip(&clip(&poly.pts, &|p| p.x - (b - 0.04)), &|p| b - p.x);
        let seam_cols = vec![shade(base, 0.55); seam.len()];
        let raised: Vec<Vec3> = seam.iter().map(|p| *p + n * 0.032).collect();
        gpoly(v, &raised, &seam_cols, GROUND, n);
    }
}
/// Masonry, tin roofs and kopjes of Thornwatch: blocks, coping, sheets and granite strata.
fn savanna_skins(v: &mut Vec<Vertex>) {
    let map = peck_session::ArenaId::Thornwatch;
    rock_skins(v, map);
    let hulls = map.hulls();
    for (i, h) in hulls.iter().enumerate() {
        if h.kind == "dune" && h.name.starts_with("Outpost_surf") {
            // The aqueduct approaches carry the route paint, a gameplay cue: they stay bare.
            for poly in exposed(hulls, i) {
                if poly.n.y > -0.5 {
                    earth_face(v, &poly);
                }
            }
            continue;
        }
        let masonry = h.kind == "masonry" && !h.name.starts_with("Kopje");
        let tin = h.kind == "tin";
        if h.name.starts_with("COL_") || !(masonry || tin) {
            continue;
        }
        let salt = name_salt(h.name);
        for (f, poly) in exposed(hulls, i).iter().enumerate() {
            let key = salt ^ mix32(f as u32);
            if poly.n.y > 0.8 {
                if tin {
                    tin_sheets(v, poly, key);
                } else {
                    coping(v, poly, key);
                }
            } else if masonry && poly.n.y.abs() < 0.5 && !h.name.starts_with("Aqueduct_top") {
                // The span's sides carry the route's lip stripe, a gameplay cue: they stay bare.
                stone_skin(v, poly, key);
                scree(v, hulls, poly, key, [0.66, 0.58, 0.44]);
            }
        }
    }
}
fn thorn(i: u32) -> (Vec3, f32) {
    let a = i as f32 * 2.399963;
    (
        Vec3::new(
            a.cos() * (77. + (i % 7) as f32 * 7.),
            -1.9,
            a.sin() * (119. + (i % 9) as f32 * 7.),
        ),
        (0.64 + (i % 7) as f32 * 0.10) * 6.,
    )
}
fn clear_of_thorns(p: Vec3, r: f32) -> bool {
    (0..54).all(|i| {
        let (c, rr) = thorn(i);
        (c.x - p.x).hypot(c.z - p.z) > rr + r
    }) && (p.x + 16.).hypot(p.z + 124.) > 20. + r
}
/// Scattered stones and a few extra clumps of dry grass on the savanna floor.
fn savanna_floor(v: &mut Vec<Vertex>) {
    let hulls = peck_session::ArenaId::Thornwatch.hulls();
    let ok = |p: Vec3, margin: f32| {
        p.x.abs() < 66.5 && p.z.abs() < 107.5 && !blocked(hulls, p, margin, None)
    };
    for i in 0..520u32 {
        let at = Vec3::new(
            lerp(-65., 65., rnd3(i, 1, 21)),
            0.,
            lerp(-106., 106., rnd3(i, 2, 21)),
        );
        if ok(at, 0.25) {
            pebble(
                v,
                at,
                0.03 + 0.08 * rnd3(i, 3, 21).powi(2),
                i,
                STONES[(mix32(i) % 5) as usize],
            );
        }
    }
    for i in 0..150u32 {
        let at = Vec3::new(
            lerp(-64., 64., rnd3(i, 1, 31)),
            0.,
            lerp(-105., 105., rnd3(i, 2, 31)),
        );
        if ok(at, 0.6) {
            tuft(
                v,
                at,
                2000 + i,
                0.2 + 0.22 * rnd3(i, 3, 31),
                [0.80, 0.70, 0.42],
            );
        }
    }
}
fn termite_mound(v: &mut Vec<Vertex>, at: Vec3, r: f32, seed: u32) {
    let rings = [(0., 1.0), (0.28, 0.72), (0.62, 0.48), (1.0, 0.18)];
    let n = 9;
    let pt = |j: usize, k: u32| {
        let a = (k % n) as f32 * std::f32::consts::TAU / n as f32;
        let jag = 0.85 + 0.3 * rnd3(seed, k % n, j as u32);
        at + Vec3::new(
            a.cos() * rings[j].1 * jag * r,
            rings[j].0 * r * 2.4,
            a.sin() * rings[j].1 * jag * r,
        )
    };
    for k in 0..n {
        for j in 0..3 {
            let q = [pt(j, k), pt(j, k + 1), pt(j + 1, k + 1), pt(j + 1, k)];
            let t = 0.86 + 0.24 * rnd3(seed, k, 20 + j as u32);
            qo(
                v,
                q,
                shade([0.66, 0.46, 0.33], t),
                4.,
                q.iter().copied().sum::<Vec3>() * 0.25 - at - Vec3::Y * r,
            );
        }
    }
}
fn savanna_outside(v: &mut Vec<Vertex>) {
    for i in 0..8u32 {
        let z = lerp(-100., 100., rnd3(i, 1, 41));
        let x = (73. + 6. * rnd3(i, 2, 41)) * if i % 2 == 0 { 1. } else { -1. };
        let p = Vec3::new(x, -2., z);
        if clear_of_thorns(p, 2.) {
            termite_mound(v, p, 0.9 + 0.9 * rnd3(i, 3, 41), i);
        }
    }
    for i in 0..14u32 {
        let z = lerp(-112., 112., rnd3(i, 1, 51));
        let x = (71.5 + 20. * rnd3(i, 2, 51)) * if i % 2 == 0 { 1. } else { -1. };
        let p = Vec3::new(x, -2., z);
        if clear_of_thorns(p, 1.5) {
            let r = 0.7 + 1.3 * rnd3(i, 3, 51);
            boulder(
                v,
                p,
                r,
                300 + i,
                mixc([0.62, 0.57, 0.48], [0.52, 0.47, 0.40], rnd3(i, 4, 51)),
            );
        }
    }
    // A thorn-branch boma fence, and lettered boards facing the arena.
    for (sx, z0) in [(1., -34.), (-1., 24.)] {
        let x = 72.5 * sx;
        for k in 0..9 {
            let z = z0 + k as f32 * 2.6;
            beam(
                v,
                Vec3::new(x, -2., z),
                Vec3::new(x, -0.3 + 0.15 * rnd3(k, 1, 61), z),
                0.09,
                [0.40, 0.31, 0.22],
            );
            if k < 8 {
                for h in [-1.2, -0.6] {
                    beam(
                        v,
                        Vec3::new(x, h, z),
                        Vec3::new(x + 0.1, h + 0.1, z + 2.6),
                        0.04,
                        [0.50, 0.42, 0.30],
                    );
                }
                canopy(
                    v,
                    Vec3::new(x, -1.1, z + 1.3),
                    1.0 + 0.3 * rnd3(k, 2, 61),
                    k as f32,
                    [0.36, 0.38, 0.22],
                );
            }
        }
    }
    for (x, z, text, unit, height) in [
        (-74., -30., "THORNWATCH", 0.12, 6.4),
        (74., 40., "RELAY", 0.12, 5.6),
        (-74., 70., "KEEP CLEAR", 0.08, 4.4),
    ] {
        sign_board(
            v,
            Vec3::new(x, -2., z),
            if x < 0. { Vec3::X } else { -Vec3::X },
            text,
            unit,
            [0.30, 0.38, 0.30],
            CREAM,
            height,
        );
    }
    for i in 0..22u32 {
        let z = lerp(-112., 112., rnd3(i, 1, 71));
        let x = (72. + 16. * rnd3(i, 2, 71)) * if i % 2 == 0 { 1. } else { -1. };
        let p = Vec3::new(x, -2., z);
        if clear_of_thorns(p, 1.2) {
            scrub(v, p, 100 + i, 0.6 + 0.5 * rnd3(i, 3, 71));
        }
    }
}

/// Everything that Low and Ultra low leave out: skins, floor detail and props.
pub(super) fn dressing(v: &mut Vec<Vertex>, map: peck_session::ArenaId) {
    use peck_session::ArenaId;
    match map {
        ArenaId::RedGorge => {
            rock_skins(v, map);
            plank_hulls(v, map);
            gorge_floor(v);
            gorge_outside(v);
            gorge_flags(v);
        }
        ArenaId::Thornwatch => {
            savanna_skins(v);
            plank_hulls(v, map);
            savanna_floor(v);
            savanna_outside(v);
        }
        // Every detail level draws the courses: see `landscape`.
        ArenaId::Gallery | ArenaId::GorgeRun | ArenaId::Narrows => {}
        // The Coop's tail is `trackside`, which brings its own outskirts.
        ArenaId::Coop | ArenaId::CoopXl => {}
        ArenaId::Clover => super::clover::dress(v),
        ArenaId::Serpent => super::serpent::dress(v),
        ArenaId::Quarry => super::quarry::dress(v),
        ArenaId::Polder => super::polder::dress(v),
        ArenaId::Cinder => super::cinder::dress(v),
        ArenaId::CoopOval => super::coop_oval::dress(v),
        ArenaId::Glacier => super::glacier::dress(v),
        ArenaId::Flyover => super::flyover::dress(v),
        ArenaId::Mesa => super::mesa::dress(v),
    }
}

/// The salt flats round the Coop: saguaros, scrub, rock piles and dead trees
/// well out past the outer oval, the towers and the paddock, so the desert
/// beyond the stands isn't bare sand.
fn salt_flats_outskirts(v: &mut Vec<Vertex>) {
    use super::gorge_props::Prop;
    const KINDS: [(Prop, f32, f32); 8] = [
        (Prop::SaguaroA, 2.2, 3.4),
        (Prop::SaguaroB, 2.2, 3.4),
        (Prop::SaguaroA, 1.8, 2.6),
        (Prop::Scrub, 2.6, 3.8),
        (Prop::RocksB, 3.0, 5.0),
        (Prop::RocksA, 2.4, 3.6),
        (Prop::DeadTree, 2.0, 2.8),
        (Prop::PricklyPear, 2.4, 3.2),
    ];
    let mut spots: Vec<(Prop, Vec3, f32, f32)> = Vec::new();
    for i in 0..220u32 {
        let a = rnd3(i, 1, 131) * std::f32::consts::TAU;
        // An ellipse round the stadium: 175 m across the sides, 230 m past the ends.
        let r = 1. + 0.65 * rnd3(i, 2, 131);
        let p = Vec3::new(a.cos() * 175. * r, -0.2, a.sin() * 230. * r);
        if p.length() > 400. || spots.iter().any(|s| (s.1 - p).length() < 9.) {
            continue;
        }
        let (prop, lo, hi) = KINDS[mix32(i ^ 0x3C3C) as usize % KINDS.len()];
        spots.push((
            prop,
            p,
            rnd3(i, 3, 131) * 6.28,
            lerp(lo, hi, rnd3(i, 4, 131)),
        ));
    }
    super::gorge_props::scatter(v, &spots);
}

#[cfg(test)]
mod spring_tests {
    use super::*;
    use peck_session::{ArenaId, arena, coop_return::DECKS};

    #[test]
    fn spring_boards_clear_the_rail_and_course_arrows_stay_on_the_apron_floor() {
        for deck in DECKS {
            let mut vertices = Vec::new();
            spring_board(&mut vertices, deck);
            for v in &vertices {
                let at = Vec3::from_array(v.p);
                assert!(
                    at.x.abs() > arena::HALF_WIDTH + 0.12 || at.z.abs() > arena::HALF_LENGTH + 0.12
                );
            }
            vertices.clear();
            spring_approach(&mut vertices, deck);
            for v in &vertices {
                let at = super::super::graphics(Vec3::from_array(v.p));
                let (t, normal) = ArenaId::Coop
                    .trace(at + Vec3::Y, -Vec3::Y * 2., 0., 0.)
                    .unwrap();
                assert!((1. + at.y - 2. * t).abs() < 0.02 && normal.y > 0.99);
                assert!(v.n[1] > 0.99);
            }
        }
    }
}

#[cfg(test)]
mod dressing_tests {
    use super::*;
    use peck_session::ArenaId;

    /// Panels may stand this far (m) proud of a collision hull.
    const TOLERANCE: f32 = 0.05;

    /// The playable box comes straight from the course.json hulls: the walls and nets bound x
    /// and z, the net tops bound y and the foundation slab bounds it below.
    fn playable(arena: ArenaId) -> (f32, f32, f32, f32) {
        let hulls = arena.hulls();
        if !matches!(arena, ArenaId::Coop | ArenaId::CoopXl) {
            // Red Gorge and Thornwatch: the edge nets bound x and z, the floor slab bounds y.
            let reach = |prefix: &str, f: fn(&peck_session::arena::Hull) -> f32| {
                hulls
                    .iter()
                    .filter(|h| h.name.starts_with(prefix))
                    .map(f)
                    .fold(f32::MIN, f32::max)
            };
            let floor = hulls
                .iter()
                .filter(|h| h.name == "COL_Foundation")
                .map(|h| h.min.y)
                .fold(f32::MAX, f32::min);
            return (
                reach("COL_EdgeX", |h| h.max.x),
                reach("COL_EdgeZ", |h| h.max.z),
                reach("COL_Edge", |h| h.max.y),
                floor,
            );
        }
        let reach = |prefix: &str, f: fn(&peck_session::arena::Hull) -> f32| {
            hulls
                .iter()
                .filter(|h| h.name.starts_with(prefix))
                .map(f)
                .fold(f32::MIN, f32::max)
        };
        let x = reach("COL_SideWall", |h| h.max.x).max(reach("COL_EndWall", |h| h.max.x));
        let z = reach("COL_EndWall", |h| h.max.z);
        let top = reach("COL_SideNet", |h| h.max.y).max(reach("COL_EndNet", |h| h.max.y));
        let floor = hulls
            .iter()
            .filter(|h| h.name == "COL_Foundation")
            .map(|h| h.min.y)
            .fold(f32::MAX, f32::min);
        (x, z, top, floor)
    }
    /// A triangle is acceptable when it lies wholly beyond one face of the playable box, or
    /// wholly within `TOLERANCE` of a single convex hull (a skin on that hull).
    fn acceptable(tri: &[Vertex]) -> Result<(), String> {
        acceptable_on(ArenaId::Coop, tri)
    }
    fn acceptable_on(arena: ArenaId, tri: &[Vertex]) -> Result<(), String> {
        let (px, pz, top, floor) = playable(arena);
        // Render space mirrors z against the collision export.
        let p: Vec<Vec3> = tri
            .iter()
            .map(|v| Vec3::new(v.p[0], v.p[1], -v.p[2]))
            .collect();
        let beyond = |f: &dyn Fn(Vec3) -> bool| p.iter().all(|q| f(*q));
        if beyond(&|q| q.x > px)
            || beyond(&|q| q.x < -px)
            || beyond(&|q| q.z > pz)
            || beyond(&|q| q.z < -pz)
            || beyond(&|q| q.y > top)
            || beyond(&|q| q.y < floor)
        {
            return Ok(());
        }
        let skins = |h: &peck_session::arena::Hull| {
            p.iter().all(|q| {
                h.planes
                    .iter()
                    .all(|pl| pl[0] * q.x + pl[1] * q.y + pl[2] * q.z - pl[3] <= TOLERANCE)
            })
        };
        if arena.hulls().iter().any(skins) {
            Ok(())
        } else {
            Err(format!("{:?} is in open playable space", p))
        }
    }
    fn check(name: &str, v: &[Vertex]) {
        check_on(ArenaId::Coop, name, v);
    }
    /// Every triangle must skin one hull (at most 5 cm proud), lie flush on the floor or stand
    /// beyond the nets. Grass tufts are the one named exception: ankle-high blades rooted on the
    /// floor or a hull. Overhead pennant lines have their own check.
    fn check_on(arena: ArenaId, name: &str, v: &[Vertex]) {
        assert_eq!(v.len() % 3, 0, "{name} emits whole triangles");
        let (px, pz, _, _) = playable(arena);
        for (i, t) in v.chunks(3).enumerate() {
            assert!(
                t.iter().all(|x| x.p.iter().all(|c| c.is_finite())),
                "{name} #{i}"
            );
            if t[0].kind == TUFT {
                let (lo, hi) = t.iter().fold((f32::MAX, f32::MIN), |(a, b), x| {
                    (a.min(x.p[1]), b.max(x.p[1]))
                });
                assert!(
                    lo <= 0.05 && hi <= 0.6,
                    "{name} tuft {i} is not a ground-hugging clump"
                );
                assert!(
                    t.iter().all(|x| x.p[0].abs() < px && x.p[2].abs() < pz),
                    "{name} tuft {i} is outside the floor"
                );
                continue;
            }
            if let Err(e) = acceptable_on(arena, t) {
                panic!("{name} triangle {i}: {e}");
            }
        }
    }
    #[test]
    fn xl_shortcut_paint_sits_on_both_ramps() {
        let mut v = Vec::new();
        pit_spurs(&mut v);
        for side in [-1., 1.] {
            assert!(v.iter().any(|p| p.p[2] * side > 0.));
        }
        assert!(v.iter().all(|p| p.n[1] > 0.9));
        check_on(ArenaId::CoopXl, "pit spurs", &v);
    }

    #[test]
    fn the_checker_rejects_geometry_in_the_open_and_accepts_a_skin() {
        let mut v = Vec::new();
        quad(
            &mut v,
            [
                Vec3::new(0., 2., 0.),
                Vec3::new(1., 2., 0.),
                Vec3::new(1., 3., 0.),
                Vec3::new(0., 3., 0.),
            ],
            [1.; 3],
            4.,
        );
        assert!(v.chunks(3).all(|t| acceptable(t).is_err()));
        // The inner face of a side wall, 3 cm proud, is a skin; 30 cm proud is not.
        for (off, ok) in [(0.03, true), (0.30, false)] {
            let mut v = Vec::new();
            let x = 67.62 - off;
            quad(
                &mut v,
                [
                    Vec3::new(x, 0.2, 5.),
                    Vec3::new(x, 0.2, 9.),
                    Vec3::new(x, 1., 9.),
                    Vec3::new(x, 1., 5.),
                ],
                [1.; 3],
                4.,
            );
            assert_eq!(
                v.chunks(3).all(|t| acceptable(t).is_ok()),
                ok,
                "offset {off}"
            );
        }
    }
    #[test]
    fn the_front_rows_read_as_club_sections_without_repeating_one_colour() {
        for bay in [0, 3] {
            let club = Vec3::from(stand_club(bay));
            let variation = |row| {
                (0..128)
                    .map(|seat| {
                        let (coat, trim) = supporter_colours(row, bay, mix32(seat));
                        assert!(
                            coat.into_iter()
                                .chain(trim)
                                .all(|c| (0.0..=1.0).contains(&c))
                        );
                        Vec3::from(coat).distance(club)
                    })
                    .sum::<f32>()
                    / 128.
            };
            let front = variation(0);
            assert!(front > 0.03 && front < variation(8) * 0.67);
        }
        assert_ne!(stand_club(0), stand_club(3));
    }

    #[test]
    fn the_crowd_has_at_least_800_fans_outside_the_playable_volume() {
        let mut v = Vec::new();
        let fans = crowd(&mut v);
        eprintln!("crowd figures: {fans}");
        assert!(fans >= 800, "only {fans} fans");
        // Fans share a handful of vertex counts, but every one has torso, head and arms.
        assert!(v.len() > fans * 30, "{} vertices for {fans} fans", v.len());
        assert!(v.iter().all(|x| [FAN, FAN_LOW, FAN_FULL].contains(&x.kind)));
        // Every preset keeps a torso and a face on each fan; Low adds limbs, hats and tops.
        let count = |kind| v.iter().filter(|x| x.kind == kind).count();
        assert_eq!(count(FAN), fans * 12);
        assert!(count(FAN_LOW) >= fans * 18 && count(FAN_FULL) >= fans * 24);
        check("crowd", &v);
        let mut sorted = Vec::new();
        let [ultra, low] = crowd_tiers(&mut sorted);
        let n = sorted.len();
        assert_eq!(n, v.len());
        assert!(sorted[..n - ultra].iter().all(|x| x.kind == FAN));
        assert!(sorted[n - ultra..n - low].iter().all(|x| x.kind == FAN_LOW));
        assert!(sorted[n - low..].iter().all(|x| x.kind == FAN_FULL));
    }
    #[test]
    fn trackside_skins_and_outside_life_never_enter_open_space() {
        for (name, build) in [
            ("cover skins", cover_skins as fn(&mut Vec<Vertex>)),
            ("sponsor boards", sponsor_boards),
            ("outside life", outside_life),
        ] {
            let mut v = Vec::new();
            build(&mut v);
            assert!(!v.is_empty(), "{name} draws nothing");
            check(name, &v);
        }
    }
    #[test]
    fn report_the_dressing_vertex_budget() {
        let mut parts = Vec::new();
        for (name, build) in [
            (
                "crowd",
                (|v: &mut Vec<Vertex>| {
                    crowd(v);
                }) as fn(&mut Vec<Vertex>),
            ),
            ("cover skins", cover_skins),
            ("sponsor boards", sponsor_boards),
            ("outside life", outside_life),
        ] {
            let mut v = Vec::new();
            build(&mut v);
            parts.push((name, v.len()));
        }
        let mut all = Vec::new();
        dress(&mut all, ArenaId::Coop);
        crowd_tiers(&mut all);
        trackside(&mut all);
        let new: usize = parts.iter().map(|p| p.1).sum();
        eprintln!("dressing vertices: {parts:?}; dress() total {}", all.len());
        assert!(new < all.len());
    }

    type Builder = fn(&mut Vec<Vertex>);
    #[test]
    fn red_gorge_dressing_never_enters_open_space() {
        for (name, build) in [
            (
                "rock skins",
                (|v: &mut Vec<Vertex>| rock_skins(v, ArenaId::RedGorge)) as Builder,
            ),
            (
                "planks",
                (|v: &mut Vec<Vertex>| plank_hulls(v, ArenaId::RedGorge)) as Builder,
            ),
            ("wash floor", gorge_floor),
            ("outside props", gorge_outside),
        ] {
            let mut v = Vec::new();
            build(&mut v);
            assert!(!v.is_empty(), "{name} draws nothing");
            check_on(ArenaId::RedGorge, name, &v);
        }
    }
    #[test]
    fn thornwatch_dressing_never_enters_open_space() {
        for (name, build) in [
            ("skins", savanna_skins as Builder),
            (
                "planks",
                (|v: &mut Vec<Vertex>| plank_hulls(v, ArenaId::Thornwatch)) as Builder,
            ),
            ("floor", savanna_floor),
            ("outside props", savanna_outside),
        ] {
            let mut v = Vec::new();
            build(&mut v);
            assert!(!v.is_empty(), "{name} draws nothing");
            check_on(ArenaId::Thornwatch, name, &v);
        }
    }
    #[test]
    fn prayer_flags_stay_high_above_every_ledge() {
        let mut v = Vec::new();
        gorge_flags(&mut v);
        assert!(!v.is_empty());
        let (px, _, _, _) = playable(ArenaId::RedGorge);
        let top = ArenaId::RedGorge
            .hulls()
            .iter()
            .filter(|h| !h.name.starts_with("COL_"))
            .map(|h| h.max.y)
            .fold(f32::MIN, f32::max);
        assert!(OVERHEAD >= top + 4., "ledges reach {top} m");
        for (i, t) in v.chunks(3).enumerate() {
            let high = t.iter().all(|x| x.p[1] >= OVERHEAD);
            let outside = t.iter().all(|x| x.p[0].abs() > px);
            assert!(high || outside, "flag triangle {i} hangs in the ride space");
        }
    }
    #[test]
    fn skins_leave_the_thornwatch_route_paint_uncovered() {
        let mut paint = Vec::new();
        thornwatch_routes(&mut paint);
        let mut skins = Vec::new();
        savanna_skins(&mut skins);
        plank_hulls(&mut skins, ArenaId::Thornwatch);
        let at = |x: &Vertex| Vec3::from_array(x.p);
        for (i, p) in paint.chunks(3).enumerate() {
            let centre = p.iter().map(at).sum::<Vec3>() / 3.;
            let normal = Vec3::from_array(p[0].n);
            for s in skins.chunks(3) {
                let n = Vec3::from_array(s[0].n);
                if n.dot(normal) < 0.8 {
                    continue;
                }
                let (a, b, c) = (at(&s[0]), at(&s[1]), at(&s[2]));
                let off = (centre - a).dot(n);
                // Is the paint's centre inside this skin triangle's outline, within its relief?
                let side = |p: Vec3, q: Vec3| (q - p).cross(centre - p).dot(n);
                let inside = side(a, b) >= 0. && side(b, c) >= 0. && side(c, a) >= 0.;
                assert!(
                    !(inside && off.abs() < 0.05),
                    "paint triangle {i} sits under a skin"
                );
            }
        }
    }
    #[test]
    fn the_rodeo_bleachers_stand_clear_of_the_rocks_and_props() {
        let mut v = Vec::new();
        let figures = rodeo_bleachers(&mut v);
        assert!(figures > 250, "{figures} fans");
        for &(side, zc) in &RODEO_STANDS {
            for k in 0..=8 {
                for j in 0..=4 {
                    let p = Vec3::new(
                        side * (72. + j as f32 * 2.3),
                        -2.,
                        zc - RODEO_HALF + k as f32 * RODEO_HALF / 4.,
                    );
                    assert!(
                        clear_of_hoodoos(p, 1.),
                        "stand at z {zc} meets a hoodoo at {p}"
                    );
                }
            }
            // Clear of the signs, the hut, the tank and the ore cart.
            for (x, z) in [
                (-74., -64.),
                (74., 20.),
                (-74., 52.),
                (74., -58.),
                (-74., 86.),
                (74., 76.),
            ] {
                assert!(clear_of_stands(Vec3::new(x, -2., z), 1.5), "a sign at {z}");
            }
        }
        let hut = pick(&[(-78., 24.), (-79., -6.), (-78., 56.), (-79., -40.)], 6.);
        let tank = pick(&[(-79., -26.), (-78., 82.), (-80., -52.)], 5.);
        let cart = pick(&[(82., -34.), (82., 12.), (83., 60.)], 8.);
        for (name, p, r) in [("hut", hut, 3.6), ("tank", tank, 3.), ("cart", cart, 3.)] {
            assert!(clear_of_stands(p, r), "the {name} at {p} is inside a stand");
        }
        // Mirrored stands keep the crowd facing the track.
        let facing: Vec<_> = v.iter().filter(|x| x.kind == FAN_LOW).collect();
        assert!(facing.iter().any(|x| x.p[0] < 0.) && facing.iter().any(|x| x.p[0] > 0.));
    }

    #[test]
    fn dressing_clears_the_hoodoo_and_thorn_rings() {
        let mut v = Vec::new();
        gorge_outside(&mut v);
        for x in &v {
            let p = Vec3::from_array(x.p);
            if p.y > 0.5 {
                continue;
            }
            for i in 0..36 {
                let (c, r) = hoodoo(i);
                assert!(
                    (c.x - p.x).hypot(c.z - p.z) > r * 0.5,
                    "a prop at {p:?} is buried in hoodoo {i}"
                );
            }
        }
    }
    #[test]
    fn every_exposed_rock_hull_with_a_tall_face_carries_a_skin() {
        for map in [ArenaId::RedGorge, ArenaId::Thornwatch] {
            let hulls = map.hulls();
            let mut skinned = 0;
            for (i, h) in hulls.iter().enumerate() {
                let Some(rock) = rock_for(h, map) else {
                    continue;
                };
                let tall = exposed(hulls, i)
                    .iter()
                    .any(|p| p.n.y.abs() < 0.5 && area(&p.pts) > 2.);
                if !tall {
                    continue;
                }
                let mut v = Vec::new();
                skin_hull(&mut v, hulls, i, rock);
                assert!(
                    v.len() >= 100,
                    "{} has only {} skin vertices",
                    h.name,
                    v.len()
                );
                skinned += 1;
            }
            assert!(skinned > 20, "{map:?} skins only {skinned} hulls");
        }
    }
    #[test]
    fn report_the_wild_country_vertex_budget() {
        for map in [ArenaId::RedGorge, ArenaId::Thornwatch] {
            let mut parts = Vec::new();
            let builders: [(&str, Builder); 3] = if map == ArenaId::RedGorge {
                [
                    ("rock skins", |v| rock_skins(v, ArenaId::RedGorge)),
                    ("floor", gorge_floor),
                    ("outside", |v| {
                        gorge_outside(v);
                        gorge_flags(v)
                    }),
                ]
            } else {
                [
                    ("skins", savanna_skins),
                    ("floor", savanna_floor),
                    ("outside", savanna_outside),
                ]
            };
            for (name, build) in builders {
                let mut v = Vec::new();
                build(&mut v);
                parts.push((name, v.len()));
            }
            let mut base = Vec::new();
            landscape(&mut base, map);
            let mut all = Vec::new();
            dressing(&mut all, map);
            let arena = super::super::arena_vertices(map).unwrap().len();
            eprintln!(
                "{map:?}: arena mesh {arena} + landscape {} = {} before; dressing() adds {} ({parts:?})",
                base.len(),
                arena + base.len(),
                all.len()
            );
        }
    }
}

/// Free-camera captures of the wild-country dressing at Medium, for visual review.
/// `PECK_CAPTURE_DIR=/some/dir cargo test --release -p pecking-order capture_wild_country -- --ignored`
#[cfg(test)]
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_wild_country() -> Result<(), Box<dyn std::error::Error>> {
    use crate::{
        scene::{Camera, DEPTH, Scene},
        ui::{GraphicsPreset, Settings},
    };
    use peck_session::*;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let (w, h) = (1280u32, 720u32);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let texture = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
                depth_or_array_layers: 1,
            },
            format,
            usage,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            view_formats: &[],
        })
    };
    let target = texture(
        fmt,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth =
        texture(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
    let color = target.create_view(&Default::default());
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(w * h * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut scene = Scene::new(&device, &queue, fmt, 256)?;
    let game = Game::new(
        Rules {
            bots: 1,
            ..Default::default()
        },
        42,
    );
    let mut settings = Settings::default();
    GraphicsPreset::Medium.apply(&mut settings);
    // (name, arena, rider position, aim direction)
    let views = [
        (
            "gorge-west",
            ArenaId::RedGorge,
            Vec3::new(-60., 0., 24.),
            Vec3::new(-1., 0.10, 0.),
        ),
        (
            "gorge-rodeo-east",
            ArenaId::RedGorge,
            Vec3::new(52., 0., -92.),
            Vec3::new(1., 0.08, -0.25),
        ),
        (
            "gorge-rodeo-west",
            ArenaId::RedGorge,
            Vec3::new(-52., 0., -92.),
            Vec3::new(-1., 0.08, -0.25),
        ),
        (
            "gorge-east",
            ArenaId::RedGorge,
            Vec3::new(60., 0., -34.),
            Vec3::new(1., 0.10, 0.),
        ),
        (
            "gorge-sky",
            ArenaId::RedGorge,
            Vec3::new(0., 0., -20.),
            Vec3::new(0.2, 0.55, 0.8),
        ),
        (
            "gorge-north",
            ArenaId::RedGorge,
            Vec3::new(10., 0., 92.),
            Vec3::new(0., 0.12, 1.),
        ),
        (
            "gorge-far",
            ArenaId::RedGorge,
            Vec3::new(0., 0., -104.),
            Vec3::new(0., 0.05, 1.),
        ),
        (
            "gorge-floor",
            ArenaId::RedGorge,
            Vec3::new(-30., 0., -10.),
            Vec3::new(0.7, -0.12, 0.7),
        ),
        (
            "thorn-west",
            ArenaId::Thornwatch,
            Vec3::new(-60., 0., 30.),
            Vec3::new(-1., 0.10, 0.),
        ),
        (
            "thorn-east",
            ArenaId::Thornwatch,
            Vec3::new(60., 0., -30.),
            Vec3::new(1., 0.10, 0.),
        ),
        (
            "thorn-kopje",
            ArenaId::Thornwatch,
            Vec3::new(-20., 0., -70.),
            Vec3::new(-0.6, 0.05, -0.8),
        ),
    ];
    for (name, map, pos, aim) in views {
        let mut snap = game.snapshot(1001).unwrap();
        snap.others.clear();
        snap.arena.map = map;
        snap.own = Rider::spawn_for(map, 1, 0);
        snap.own.pos = pos - Vec3::Y * 0.1;
        snap.own.vel = Vec3::ZERO;
        snap.tick = 120;
        snap.own.yaw = (aim.x.atan2(aim.z) * 10430.378) as i16;
        snap.own.pitch = (aim.y.atan2(aim.x.hypot(aim.z)) * 20860.75) as i16;
        scene.clear_motion_history();
        scene.prepare(
            &queue,
            Some(&snap),
            (w, h),
            2.,
            Camera::Rider(None),
            &settings,
        );
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: &color,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(crate::scene::DEPTH_CLEAR),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            scene.draw(&mut pass);
        }
        enc.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(w * 4),
                    rows_per_image: Some(h),
                },
            },
            target.size(),
        );
        queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
            let _ = tx.send(r);
        });
        device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let img = image::RgbaImage::from_raw(w, h, staging.slice(..).get_mapped_range().to_vec())
            .unwrap();
        img.save(dir.join(format!("{name}.png")))?;
        staging.unmap();
    }
    Ok(())
}
