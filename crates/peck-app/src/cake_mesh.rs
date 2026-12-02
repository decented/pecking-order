//! King of the Cake in the arena: a two-tier frosted cake built in code, a candy-pink
//! beacon above it and a sparkle trail behind whoever carries it.
//!
//! The sponge, frosting, board and candles are sun-lit paint (kind 4) in the opaque
//! dynamic range. The flames, the beacon and the sparkles are HDR vertices for the
//! effects pass, so they bloom like the laser beams; `cap` holds them at or below
//! display white when combat flashes are reduced.
use super::{Vertex, graphics};
use glam::{Mat4, Vec3};
use peck_session::{CAKE_RESET_TICKS, CakeView, Input, Snapshot};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

/// Candy pink. No team, weapon, laser, pickup or spawn shield uses it.
pub(super) const BEACON: [f32; 3] = [1., 0.2, 0.62];
const SPARKLE: [f32; 3] = [1., 0.58, 0.86];
const GOLD: [f32; 3] = [1., 0.76, 0.34];
const FLAME: [f32; 3] = [1., 0.56, 0.16];
const FLAME_CORE: [f32; 3] = [1., 0.88, 0.58];

const SPONGE: [f32; 3] = [0.86, 0.6, 0.33];
const JAM: [f32; 3] = [0.74, 0.12, 0.24];
const FROSTING: [f32; 3] = [0.99, 0.84, 0.9];
const ROSETTE: [f32; 3] = [0.98, 0.5, 0.74];
const BOARD: [f32; 3] = [0.93, 0.75, 0.34];
const CANDLE: [[f32; 3]; 2] = [[0.98, 0.96, 0.9], [0.32, 0.62, 0.95]];
const WICK: [f32; 3] = [0.12, 0.1, 0.09];
const CHERRY: [f32; 3] = [0.82, 0.07, 0.11];

const LOWER: f32 = 0.55;
const UPPER: f32 = 0.38;
/// Top of the lower frosting, where the upper tier stands.
const LOWER_TOP: f32 = 0.355;
/// Top of the upper frosting, where the candles stand.
const UPPER_TOP: f32 = 0.64;
const CANDLE_RING: f32 = 0.24;
const CANDLE_TOP: f32 = 0.75;
const CANDLES: usize = 4;
/// The wick tips, the highest point of the paint.
pub(super) const HEIGHT: f32 = 0.765;
/// Lift above the carrier's feet: over the jockey on a mount, or over their head on foot.
const MOUNTED_LIFT: f32 = 2.34;
const ON_FOOT_LIFT: f32 = 1.64;
/// Height of the beacon column above the cake.
pub(super) const COLUMN: f32 = 32.;
const SEGMENTS: usize = 32;

/// What the cake needs from the frame being prepared.
pub(super) struct View {
    pub eye: Vec3,
    /// World units per pixel at one metre, for a minimum on-screen width.
    pub units_per_pixel: f32,
    pub clock: f32,
    /// HDR ceiling: 1.0 keeps the cake out of the bloom chain.
    pub cap: f32,
    /// The camera sits in the local rider's saddle.
    pub first_person: bool,
    pub reduce_motion: bool,
}

fn paint(p: Vec3, n: Vec3, rgb: [f32; 3]) -> Vertex {
    Vertex {
        crease: [255, 255, 255, 0],
        p: p.to_array(),
        n: n.normalize_or_zero().to_array(),
        rgb,
        kind: 4.,
    }
}

/// A surface of revolution about `centre` between two profile points (radius, height).
fn band(
    out: &mut Vec<Vertex>,
    centre: Vec3,
    (r0, y0): (f32, f32),
    (r1, y1): (f32, f32),
    segments: usize,
    rgb: [f32; 3],
) {
    let (nr, ny) = (y1 - y0, r0 - r1);
    let at = |i: usize, r: f32, y: f32| {
        let a = i as f32 * TAU / segments as f32;
        let radial = Vec3::new(a.cos(), 0., a.sin());
        (
            centre + radial * r + Vec3::Y * y,
            radial * nr + Vec3::Y * ny,
        )
    };
    for i in 0..segments {
        let [a, b, c, d] = [
            at(i, r0, y0),
            at(i + 1, r0, y0),
            at(i + 1, r1, y1),
            at(i, r1, y1),
        ];
        for (p, n) in [a, b, c, c, d, a] {
            out.push(paint(p, n, rgb));
        }
    }
}

/// A flat disc facing up at `y` above `centre`.
fn disc(out: &mut Vec<Vertex>, centre: Vec3, r: f32, y: f32, segments: usize, rgb: [f32; 3]) {
    let mid = centre + Vec3::Y * y;
    for i in 0..segments {
        let at = |i: usize| {
            let a = i as f32 * TAU / segments as f32;
            mid + Vec3::new(a.cos(), 0., a.sin()) * r
        };
        for p in [mid, at(i), at(i + 1)] {
            out.push(paint(p, Vec3::Y, rgb));
        }
    }
}

/// A small integer hash in [0, 1).
fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 13;
    (h & 0xff_ffff) as f32 / 16_777_216.
}

/// Frosting drips down a tier side of radius `r`, hanging from `top`.
fn drips(out: &mut Vec<Vertex>, r: f32, top: f32, count: u32, seed: u32) {
    for i in 0..count {
        let a = (i as f32 + 0.35 * hash(seed, i)) * TAU / count as f32;
        let radial = Vec3::new(a.cos(), 0., a.sin());
        let tangent = Vec3::new(-a.sin(), 0., a.cos());
        let length = 0.04 + 0.1 * hash(seed + 1, i);
        let half = 0.024 + 0.012 * hash(seed + 2, i);
        let at = |x: f32, y: f32| radial * (r + 0.007) + tangent * x + Vec3::Y * y;
        let low = top - length;
        for p in [
            at(-half, top),
            at(half, top),
            at(half, low),
            at(half, low),
            at(-half, low),
            at(-half, top),
        ] {
            out.push(paint(p, radial, FROSTING));
        }
        // A round bead at the foot of each drip.
        for k in 0..6 {
            let arc = |k: usize| {
                let t = k as f32 * PI / 6.;
                at(half * t.cos(), low - half * 1.15 * t.sin())
            };
            for p in [at(0., low), arc(k), arc(k + 1)] {
                out.push(paint(p, radial, FROSTING));
            }
        }
    }
}

/// One sponge tier with a jam seam, a frosting cap and drips.
fn tier(out: &mut Vec<Vertex>, r: f32, base: f32, top: f32, drip_count: u32, seed: u32) {
    let seam = base + (top - base) * 0.48;
    let cap = r + 0.016;
    band(out, Vec3::ZERO, (r, base), (r, seam), SEGMENTS, SPONGE);
    band(out, Vec3::ZERO, (r, seam), (r, seam + 0.028), SEGMENTS, JAM);
    band(
        out,
        Vec3::ZERO,
        (r, seam + 0.028),
        (r, top - 0.04),
        SEGMENTS,
        SPONGE,
    );
    // The cap overhangs the sponge a little and rounds over at the rim.
    band(
        out,
        Vec3::ZERO,
        (r, top - 0.05),
        (cap, top - 0.04),
        SEGMENTS,
        FROSTING,
    );
    band(
        out,
        Vec3::ZERO,
        (cap, top - 0.04),
        (cap, top - 0.012),
        SEGMENTS,
        FROSTING,
    );
    band(
        out,
        Vec3::ZERO,
        (cap, top - 0.012),
        (cap - 0.022, top),
        SEGMENTS,
        FROSTING,
    );
    disc(out, Vec3::ZERO, cap - 0.022, top, SEGMENTS, FROSTING);
    drips(out, r, top - 0.035, drip_count, seed);
}

/// A small piped rosette: a ridged cone of frosting.
fn rosette(out: &mut Vec<Vertex>, at: Vec3, r: f32) {
    let tip = at + Vec3::Y * r * 1.3;
    for k in 0..6 {
        let rim = |k: usize| {
            let a = k as f32 * TAU / 6.;
            at + Vec3::new(a.cos(), 0., a.sin()) * r
        };
        let (a, b) = (rim(k), rim(k + 1));
        let n = (b - a).cross(tip - a);
        let n = if n.dot(a - at) < 0. { -n } else { n };
        for p in [a, b, tip] {
            out.push(paint(p, n, ROSETTE));
        }
    }
}

fn sphere(out: &mut Vec<Vertex>, centre: Vec3, r: f32, rgb: [f32; 3]) {
    let (rings, sides) = (6, 8);
    let at = |i: usize, j: usize| {
        let polar = i as f32 * PI / rings as f32;
        let a = j as f32 * TAU / sides as f32;
        Vec3::new(polar.sin() * a.cos(), polar.cos(), polar.sin() * a.sin())
    };
    for i in 0..rings {
        for j in 0..sides {
            let [a, b, c, d] = [at(i, j), at(i, j + 1), at(i + 1, j + 1), at(i + 1, j)];
            for n in [a, b, c, c, d, a] {
                out.push(paint(centre + n * r, n, rgb));
            }
        }
    }
}

/// The candle positions on the upper tier, in cake space.
fn candles() -> impl Iterator<Item = Vec3> {
    (0..CANDLES).map(|i| {
        let a = (i as f32 + 0.5) * TAU / CANDLES as f32;
        Vec3::new(a.cos() * CANDLE_RING, 0., a.sin() * CANDLE_RING)
    })
}

/// The cake in its own space: base centre at the origin, +Y up, about 1.1 m across.
pub(super) fn mesh() -> &'static [Vertex] {
    static MESH: OnceLock<Vec<Vertex>> = OnceLock::new();
    MESH.get_or_init(|| {
        let mut out = Vec::with_capacity(6000);
        // A gold cake board.
        band(
            &mut out,
            Vec3::ZERO,
            (0.64, 0.),
            (0.64, 0.025),
            SEGMENTS,
            BOARD,
        );
        disc(&mut out, Vec3::ZERO, 0.64, 0.025, SEGMENTS, BOARD);
        tier(&mut out, LOWER, 0.025, LOWER_TOP, 22, 11);
        tier(&mut out, UPPER, LOWER_TOP, UPPER_TOP, 16, 29);
        for k in 0..18 {
            let a = k as f32 * TAU / 18.;
            rosette(
                &mut out,
                Vec3::new(a.cos(), 0., a.sin()) * 0.47 + Vec3::Y * LOWER_TOP,
                0.034,
            );
        }
        for (i, at) in candles().enumerate() {
            let stripe = (CANDLE_TOP - UPPER_TOP) / 3.;
            for k in 0..3 {
                let y = UPPER_TOP + stripe * k as f32;
                let rgb = CANDLE[(i + k) % 2];
                band(&mut out, at, (0.022, y), (0.022, y + stripe), 8, rgb);
            }
            disc(&mut out, at, 0.022, CANDLE_TOP, 8, CANDLE[0]);
            band(&mut out, at, (0.004, CANDLE_TOP), (0.003, HEIGHT), 4, WICK);
        }
        sphere(&mut out, Vec3::Y * (UPPER_TOP + 0.04), 0.045, CHERRY);
        out
    })
}

/// A camera-facing sprite in the round-flash mode of the effects shader.
fn sprite(
    out: &mut Vec<Vertex>,
    eye: Vec3,
    centre: Vec3,
    (rx, ry): (f32, f32),
    rgb: [f32; 3],
    strength: f32,
) {
    let dir = (eye - centre).normalize_or_zero();
    let right = Vec3::Y.cross(dir).try_normalize().unwrap_or(Vec3::X);
    let up = dir.cross(right);
    let v = |x: f32, y: f32| Vertex {
        crease: [255, 255, 255, 0],
        p: (centre + right * x * rx + up * y * ry).to_array(),
        n: [strength, 1., y],
        rgb,
        kind: x,
    };
    let [a, b, c, d] = [v(-1., -1.), v(1., -1.), v(1., 1.), v(-1., 1.)];
    out.extend([a, b, c, a, c, d]);
}

/// A camera-facing strip from `a` to `b`. `mode` 0 is an energy ribbon with a hot
/// core, 4 a soft halo without one. `power` fades the coverage from `a` to `b`.
#[allow(clippy::too_many_arguments)]
fn ribbon(
    out: &mut Vec<Vertex>,
    view: &View,
    (a, b): (Vec3, Vec3),
    width: f32,
    pixels: f32,
    rgb: [f32; 3],
    (from, to): (f32, f32),
    mode: f32,
) {
    let axis = b - a;
    let side = axis
        .cross(view.eye - a)
        .try_normalize()
        .unwrap_or_else(|| axis.normalize_or_zero().any_orthonormal_vector());
    let point = |p: Vec3, u: f32, power: f32| Vertex {
        crease: [255, 255, 255, 0],
        p: (p + side * u * (width + p.distance(view.eye) * view.units_per_pixel * pixels))
            .to_array(),
        n: [power, mode, 0.],
        rgb,
        kind: u,
    };
    let [p, q, r, s] = [
        point(a, -1., from),
        point(a, 1., from),
        point(b, 1., to),
        point(b, -1., to),
    ];
    out.extend([p, q, r, p, r, s]);
}

fn glow(rgb: [f32; 3], level: f32, cap: f32) -> [f32; 3] {
    rgb.map(|c| c * level.min(cap))
}

/// Candle flames on the cake placed by `model`, flickering with `clock`.
pub(super) fn flames(out: &mut Vec<Vertex>, model: Mat4, view: &View) {
    for (i, at) in candles().enumerate() {
        let wick = model.transform_point3(at + Vec3::Y * HEIGHT);
        let phase = i as f32 * 2.1;
        let flicker =
            1. + 0.13 * (view.clock * 17. + phase).sin() + 0.06 * (view.clock * 31. + phase).sin();
        let floor = wick.distance(view.eye) * view.units_per_pixel * 1.2;
        sprite(
            out,
            view.eye,
            wick + Vec3::Y * 0.03 * flicker,
            (0.032 + floor, 0.058 * flicker + floor),
            glow(FLAME, 2.8 * flicker, view.cap),
            0.95,
        );
        sprite(
            out,
            view.eye,
            wick + Vec3::Y * 0.02,
            (0.014 + floor * 0.5, 0.026 * flicker + floor * 0.5),
            glow(FLAME_CORE, 3.6, view.cap),
            1.,
        );
    }
}

/// The beacon: a soft pink column with rings of light rising up it and a slow helix
/// of sparkles winding round it. `pulse` brightens and quickens it.
fn beacon(out: &mut Vec<Vertex>, base: Vec3, view: &View, (level, rate): (f32, f32)) {
    let t = view.clock;
    let beat = 1. + 0.18 * (t * rate).sin();
    // The halo mode lifts its centre by up to 1.35, so its colour is capped lower.
    let column = glow(BEACON, 2.1 * level * beat, view.cap / 1.35);
    let top = base + Vec3::Y * COLUMN;
    let knee = base + Vec3::Y * 4.;
    ribbon(out, view, (base, knee), 0.22, 3., column, (0.35, 0.9), 4.);
    ribbon(out, view, (knee, top), 0.22, 3., column, (0.9, 0.), 4.);
    // Stacked rings climb the column and narrow as they go.
    let ring = glow(BEACON, 2.4 * level * beat, view.cap);
    for j in 0..4 {
        let u = (t * 0.2 + j as f32 / 4.).fract();
        let centre = base + Vec3::Y * (0.4 + u * (COLUMN * 0.7));
        // Rings keep about 14 px of radius, so the column stays hooped across the arena.
        let radius = (1.05 - 0.45 * u).max(centre.distance(view.eye) * view.units_per_pixel * 14.);
        let power = (PI * u).sin().powf(0.7) * 0.9;
        for k in 0..20 {
            let at = |k: usize| {
                let a = k as f32 * TAU / 20. + u * 2.;
                centre + Vec3::new(a.cos(), 0., a.sin()) * radius
            };
            ribbon(
                out,
                view,
                (at(k), at(k + 1)),
                0.035,
                1.6,
                ring,
                (power, power),
                0.,
            );
        }
    }
    // Two strands of sparkles wind slowly up round the column.
    let rise = (t * 0.45).fract();
    for strand in 0..2 {
        for k in 0..14 {
            let h = (k as f32 + rise) * 1.25;
            let a = t * 1.3 + h * 0.62 + strand as f32 * PI;
            let at = base + Vec3::new(a.cos() * 0.62, h, a.sin() * 0.62);
            let fade = (1. - h / 18.5).clamp(0., 1.) * (h / 1.2).min(1.);
            let twinkle = 0.75 + 0.25 * (t * 9. + k as f32 * 1.7).sin();
            let size = 0.07 + at.distance(view.eye) * view.units_per_pixel * 1.6;
            sprite(
                out,
                view.eye,
                at,
                (size, size),
                glow(SPARKLE, 2.4 * level * twinkle, view.cap),
                fade,
            );
        }
    }
}

/// Sparkles and crumbs shaken loose behind the carrier, derived from the clock alone.
fn trail(out: &mut Vec<Vertex>, from: Vec3, velocity: Vec3, id: u64, view: &View) {
    const COUNT: u32 = 12;
    const LIFE: f32 = 0.65;
    let behind = (-velocity.with_y(0.)).normalize_or_zero();
    for i in 0..COUNT {
        let phase = view.clock / LIFE + i as f32 / COUNT as f32;
        let cycle = phase.floor() as u32;
        let age = phase.fract() * LIFE;
        let seed = cycle.wrapping_mul(31) ^ id as u32;
        let drift = Vec3::new(
            hash(seed, i * 3) - 0.5,
            hash(seed, i * 3 + 1) * 0.8,
            hash(seed, i * 3 + 2) - 0.5,
        );
        // Where the cake was when the sparkle came loose, then its own little fall.
        let at = from - velocity * age + behind * 0.3 + drift * (0.25 + 1.4 * age)
            - Vec3::Y * (2.4 * age * age);
        let fade = 1. - age / LIFE;
        let size = 0.05 + 0.025 * hash(seed, i + 77) + at.distance(view.eye) * view.units_per_pixel;
        let rgb = if i % 3 == 0 { GOLD } else { SPARKLE };
        sprite(
            out,
            view.eye,
            at,
            (size, size),
            glow(rgb, 2.6 * fade, view.cap),
            fade,
        );
    }
}

/// A soft round contact shadow under a cake on the floor.
fn shadow(out: &mut Vec<Vertex>, at: Vec3) {
    let v = |u: f32, w: f32| Vertex {
        crease: [255, 255, 255, 0],
        p: (at + Vec3::new(u, 0., w) * 0.82 + Vec3::Y * 0.02).to_array(),
        n: [0.5, -1., w],
        rgb: [0.075, 0.091, 0.092],
        kind: u,
    };
    let [a, b, c, d] = [v(-1., -1.), v(1., -1.), v(1., 1.), v(-1., 1.)];
    out.extend([a, b, c, a, c, d]);
}

struct Carrier {
    /// Feet, in graphics space.
    pos: Vec3,
    yaw: i16,
    mounted: bool,
    velocity: Vec3,
    /// The local rider, seen from their own saddle.
    own_view: bool,
}

fn carrier(s: &Snapshot, cake: &CakeView, id: u64, first_person: bool) -> Carrier {
    let own = || Carrier {
        pos: graphics(s.own.pos),
        yaw: s.own.yaw,
        mounted: s.own.kit.foot_ticks == 0,
        velocity: graphics(s.own.vel),
        own_view: first_person,
    };
    if id == s.id && first_person {
        return own();
    }
    if let Some(r) = s.others.iter().find(|r| r.id == id) {
        let forward = graphics(
            Input {
                yaw: r.yaw,
                ..Default::default()
            }
            .direction(),
        );
        return Carrier {
            pos: graphics(r.position()),
            yaw: r.yaw,
            mounted: r.mounted,
            velocity: forward * f32::from(r.speed) / 7.,
            own_view: false,
        };
    }
    if id == s.id {
        return own();
    }
    // Out of view of this frame: the cake itself follows the carrier's feet.
    Carrier {
        pos: graphics(cake.pos),
        yaw: 0,
        mounted: true,
        velocity: Vec3::ZERO,
        own_view: false,
    }
}

/// Draw the cake in frame `s`: paint into `paint_out`, its contact shadow into `shadows`
/// and every emissive part into `light`, which belongs after the combat flashes.
pub(super) fn draw(
    s: &Snapshot,
    view: &View,
    paint_out: &mut Vec<Vertex>,
    shadows: &mut Vec<Vertex>,
    light: &mut Vec<Vertex>,
) {
    let Some(cake) = &s.cake else { return };
    let t = view.clock;
    let model = if let Some(id) = cake.carrier {
        let c = carrier(s, cake, id, view.first_person);
        // Seen from the carrier's own saddle the cake, its column and the sparkles would
        // crowd the view; the HUD says who holds it, as the own body is left out.
        if c.own_view {
            return;
        }
        let lift = if c.mounted {
            MOUNTED_LIFT
        } else {
            ON_FOOT_LIFT
        };
        let bob = if view.reduce_motion {
            0.
        } else {
            0.035 * (t * 6.).sin()
        };
        let yaw = f32::from(c.yaw) * PI / 32768.;
        let model = Mat4::from_translation(c.pos + Vec3::Y * (lift + bob))
            * Mat4::from_rotation_y(PI - yaw);
        trail(
            light,
            model.transform_point3(Vec3::Y * 0.3),
            c.velocity,
            id,
            view,
        );
        model
    } else {
        let at = graphics(cake.pos);
        shadow(shadows, at);
        Mat4::from_translation(at) * Mat4::from_rotation_y(t * 0.5)
    };
    let normal = Mat4::from_quat(model.to_scale_rotation_translation().1);
    paint_out.extend(mesh().iter().map(|v| Vertex {
        p: model.transform_point3(Vec3::from_array(v.p)).to_array(),
        n: normal.transform_vector3(Vec3::from_array(v.n)).to_array(),
        ..*v
    }));
    flames(light, model, view);
    // A loose cake quickens as it nears its reset.
    let urgency = if cake.carrier.is_none() && !cake.on_spawn {
        1. - cake.reset_in as f32 / CAKE_RESET_TICKS as f32
    } else {
        0.
    };
    beacon(
        light,
        model.transform_point3(Vec3::Y * (HEIGHT + 0.08)),
        view,
        (1. + 0.25 * urgency, 2. + 10. * urgency),
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(cap: f32) -> View {
        View {
            eye: Vec3::new(4., 2., 5.),
            units_per_pixel: 0.0015,
            clock: 3.7,
            cap,
            first_person: false,
            reduce_motion: false,
        }
    }

    #[test]
    fn the_cake_is_a_bounded_two_tier_mesh() {
        let mesh = mesh();
        assert!(mesh.len() > 1000 && mesh.len() % 3 == 0, "{}", mesh.len());
        let (mut low, mut high) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
        for v in mesh {
            let p = Vec3::from_array(v.p);
            assert!(p.is_finite() && Vec3::from_array(v.n).is_finite());
            assert!(
                v.rgb.iter().all(|c| (0. ..=1.).contains(c)),
                "paint is not emissive"
            );
            assert_eq!(v.kind, 4.);
            low = low.min(p);
            high = high.max(p);
        }
        assert!(low.y >= 0. && (0.7..0.85).contains(&high.y), "{low} {high}");
        assert!(high.x < 0.7 && low.x > -0.7 && high.z < 0.7 && low.z > -0.7);
        // The upper tier is narrower than the lower one.
        let wide = |y0: f32, y1: f32| {
            mesh.iter()
                .filter(|v| (y0..y1).contains(&v.p[1]))
                .map(|v| v.p[0].hypot(v.p[2]))
                .fold(0., f32::max)
        };
        assert!(wide(0.05, 0.25) > 0.54 && wide(0.4, 0.58) < 0.42);
    }

    #[test]
    fn flames_and_beacon_bloom_unless_flashes_are_reduced() {
        let mut light = Vec::new();
        flames(&mut light, Mat4::IDENTITY, &view(f32::INFINITY));
        assert_eq!(light.len(), CANDLES * 12);
        assert!(light.iter().all(|v| v.n[1] == 1.));
        let peak = |vs: &[Vertex]| vs.iter().flat_map(|v| v.rgb).fold(0., f32::max);
        assert!(peak(&light) > 1.5);
        assert!(
            light
                .iter()
                .all(|v| v.p.iter().chain(&v.rgb).all(|x| x.is_finite()))
        );
        let mut column = Vec::new();
        beacon(&mut column, Vec3::Y, &view(f32::INFINITY), (1., 2.));
        assert!(peak(&column) > 1.5);
        assert!(column.iter().any(|v| v.p[1] > COLUMN * 0.9));
        let mut calm = Vec::new();
        flames(&mut calm, Mat4::IDENTITY, &view(1.));
        beacon(&mut calm, Vec3::Y, &view(1.), (1.25, 12.));
        // The halo mode lifts its centre to 1.35 times the colour.
        assert!(calm.iter().all(|v| {
            let lift = if v.n[1] == 4. { 1.35 } else { 1. };
            v.rgb.iter().all(|c| c * lift <= 1.0001)
        }));
    }
}
