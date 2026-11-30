//! Non-colliding stadium dressing beyond the runners' lanes. All coordinates are in render space.
use super::{Vertex, beam, quad, tri};
use glam::Vec3;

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
        _ => [0; 7],
    }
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
                4.,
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
            if j % 3 == 0 { RUST } else { LINEN },
        );
        for bay in 0..10 {
            let z = -45. + bay as f32 * 8.4;
            slab(
                v,
                Vec3::new(x + 0.45, h, z),
                Vec3::new(x + 0.76, h + 0.38, z + 6.6),
                if (bay / 3) % 2 == 0 { SEA } else { RUST },
            );
            for seat in 0..7 {
                let seed = (j * 73 + bay * 43 + seat * 17) % 97;
                if seed % 6 < 2 {
                    continue;
                }
                let pos = Vec3::new(x + 0.57, h + 0.38, z + 0.38 + seat as f32 * 0.91);
                let height = 0.70 + (seed % 7) as f32 * 0.038;
                let jacket = [
                    COAL,
                    SEA,
                    RUST,
                    LINEN,
                    [0.46, 0.33, 0.29],
                    [0.73, 0.51, 0.23],
                ][seed as usize % 6];
                let skin =
                    [[0.57, 0.36, 0.24], [0.74, 0.54, 0.39], [0.89, 0.71, 0.52]][seed as usize % 3];
                let at = |dx, dy, dz| pos + Vec3::new(dx, dy, dz);
                quad(
                    v,
                    [
                        at(-0.09, 0., -0.17),
                        at(-0.09, 0., 0.17),
                        at(0., height * 0.76, 0.22),
                        at(0., height * 0.76, -0.22),
                    ],
                    jacket,
                    4.,
                );
                let head = at(-0.01, height * 0.74, 0.);
                let vertical = Vec3::Y * (height * 0.27);
                quad(
                    v,
                    [
                        head - Vec3::Z * 0.10,
                        head + Vec3::Z * 0.10,
                        head + vertical + Vec3::Z * 0.09,
                        head + vertical - Vec3::Z * 0.09,
                    ],
                    skin,
                    4.,
                );
                if seed % 3 == 0 {
                    quad(
                        v,
                        [
                            head + vertical - Vec3::Z * 0.16,
                            head + vertical + Vec3::Z * 0.16,
                            head + vertical + Vec3::Y * 0.085 + Vec3::Z * 0.10,
                            head + vertical + Vec3::Y * 0.085 - Vec3::Z * 0.10,
                        ],
                        COAL,
                        4.,
                    );
                }
            }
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
fn pit_lane(v: &mut Vec<Vertex>) {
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
            "SALT FLATS",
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
pub(super) fn dress(v: &mut Vec<Vertex>) {
    pit_lane(v);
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
fn sky(v: &mut Vec<Vertex>, kind: f32) {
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

fn canopy(v: &mut Vec<Vertex>, at: Vec3, r: f32, seed: f32, color: Paint) {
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
pub(super) fn landscape(v: &mut Vec<Vertex>, map: peck_session::ArenaId) {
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
        let hub = foot + Vec3::Y * 17.2;
        for k in 0..12 {
            let a = k as f32 * std::f32::consts::TAU / 12.;
            let u = Vec3::new(a.cos(), a.sin(), 0.);
            let t = Vec3::new(-u.y, u.x, 0.);
            quad(
                v,
                [
                    hub + u * 0.4,
                    hub + u * 2.4,
                    hub + u * 2.53 + t * 0.63,
                    hub + u * 0.62 + t * 0.18,
                ],
                if k % 3 == 0 { RUST } else { LINEN },
                4.,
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
            let r = 3. + (i % 7) as f32;
            let h = 5. + (i % 9) as f32 * 2.;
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
                let radial = r
                    * rings[j].1
                    * (1. + 0.19 * (theta * 3. + a).sin() + 0.09 * (theta * 5. - a).cos());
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
    }
}
