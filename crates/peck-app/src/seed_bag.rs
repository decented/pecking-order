//! The Bag of Seed (rules v70) in the arena. The jockey holds a burlap sack
//! of seed. On each blast the bird's head jerks forward, a spray of grain
//! and husks bursts from its beak, and the head kicks back like a shotgun
//! and settles. Once the beak is empty the bird tips its head back, beak to
//! the sky, and the jockey tilts the sack and pours the next mouthful in,
//! gulp by gulp, until the head snaps forward ready.
//!
//! All of it is a picture of the snapshot: the mouthful ([`SeedMouth`]) and
//! the tick of the last blast. The sack is sun-lit paint built in code, like
//! the cake, and so are the grains and husks, so they read in daylight
//! without blooming.
use super::{Vertex, combat_fx::Flash, tri};
use glam::{Mat4, Quat, Vec3};
use peck_session::{Balance, Remote, SeedMouth, Snapshot, Weapon};
use std::f32::consts::{PI, TAU};
use std::sync::OnceLock;

/// The beak tip in the head joint's frame, and the way the beak points. All
/// breeds share one rig, so one pair serves them all.
const BEAK_TIP: Vec3 = Vec3::new(0., 0.507, 0.257);
const BEAK_ALONG: Vec3 = Vec3::new(0., 0.78, 0.62);

/// The full tip back to be filled, radians, at the neck base and the head.
const TIP_NECK: f32 = 0.30;
const TIP_HEAD: f32 = 0.95;
/// The refill's parts, by progress: tipping back until this ...
const TIP_END: f32 = 0.14;
/// ... gulping until this, then snapping forward ready.
const SNAP_FROM: f32 = 0.86;
/// Gulps while the seed goes down.
const GULPS: f32 = 3.;
/// Ticks a blast's recoil lasts: the jerk forward, the kick back, the settle.
const RECOIL_TICKS: f32 = 30.;
/// The jerk forward as the seed leaves, and the kick back after, radians.
const JERK: f32 = 0.32;
const KICK: f32 = 0.5;
/// Ticks the spray of a blast is drawn.
const SPRAY_TICKS: u32 = 24;

const BURLAP: [f32; 3] = [0.74, 0.57, 0.34];
const BURLAP_DARK: [f32; 3] = [0.6, 0.45, 0.26];
const TWINE: [f32; 3] = [0.88, 0.76, 0.48];
const PATCH: [f32; 3] = [0.78, 0.22, 0.14];
const GRAIN: [f32; 3] = [0.96, 0.8, 0.36];
const GRAIN_DARK: [f32; 3] = [0.78, 0.55, 0.22];
const HUSK: [f32; 3] = [0.9, 0.83, 0.64];

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0., 1.);
    t * t * (3. - 2. * t)
}

/// A small integer hash in [0, 1).
fn hash(a: u32, b: u32) -> f32 {
    let mut h = a.wrapping_mul(0x9e37_79b9) ^ b.wrapping_mul(0x85eb_ca6b);
    h ^= h >> 15;
    h = h.wrapping_mul(0xc2b2_ae35);
    h ^= h >> 13;
    (h & 0xff_ffff) as f32 / 16_777_216.
}

/// The head's tilt through a refill at `progress` (0 to 1), as a share of
/// the full tip back: 0 upright, 1 beak to the sky. It tips back quickly,
/// holds (bobbing with each gulp) and snaps forward at the end, a touch past
/// upright before it settles.
pub(super) fn refill_tilt(progress: f32) -> f32 {
    let p = progress.clamp(0., 1.);
    if p < TIP_END {
        smooth(p / TIP_END)
    } else if p < SNAP_FROM {
        1. - 0.08 * gulp(p)
    } else {
        let q = (p - SNAP_FROM) / (1. - SNAP_FROM);
        (1. - q).powi(2) - 0.18 * (PI * q).sin()
    }
}

/// A gulp going down at refill `progress`, 0 to 1, pulsing [`GULPS`] times
/// while the seed pours and still otherwise.
pub(super) fn gulp(progress: f32) -> f32 {
    if !(TIP_END..SNAP_FROM).contains(&progress) {
        return 0.;
    }
    let s = (PI * GULPS * (progress - TIP_END) / (SNAP_FROM - TIP_END)).sin();
    s * s
}

/// How far the sack is tipped to pour at refill `progress`: 0 held, 1 mouth
/// out toward the beak.
pub(super) fn pour_tilt(progress: f32) -> f32 {
    smooth((progress - 0.05) / 0.11) * (1. - smooth((progress - 0.8) / 0.1))
}

/// Whether grain is falling from the sack at refill `progress`.
fn pouring(progress: f32) -> bool {
    (0.15..0.8).contains(&progress)
}

/// The head's swing `age` ticks after a blast, radians: + jerks forward, -
/// kicks back. Forward to a peak at tick 3 as the seed leaves the beak, back
/// to the furthest at tick 8, then a damped wobble gone by [`RECOIL_TICKS`].
pub(super) fn recoil(age: f32) -> f32 {
    if !(0. ..RECOIL_TICKS).contains(&age) {
        0.
    } else if age < 3. {
        JERK * smooth(age / 3.)
    } else if age < 8. {
        JERK - (JERK + KICK) * smooth((age - 3.) / 5.)
    } else {
        let t = age - 8.;
        let fade = 1. - t / (RECOIL_TICKS - 8.);
        -KICK * (-t / 5.).exp() * (t * 0.35).cos() * fade
    }
}

/// Where a rider's Bag of Seed stands this frame: the mouthful, if the bag
/// is in hand, and the ticks since the last blast of seed, while it shows.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Bag {
    pub mouth: Option<SeedMouth>,
    pub since: Option<u32>,
}
impl Bag {
    /// Rider `r` in `s`. The own rider's mouthful is read from the kit; a
    /// rival's travels in the charge byte.
    pub(super) fn of(s: &Snapshot, r: &Remote) -> Self {
        if !Balance::at(s.version).seed_brawl() {
            return Self::default();
        }
        let mouth = if r.id == s.id {
            SeedMouth::held(&s.own, s.tick, s.version)
        } else {
            r.seed_mouth(s.version, s.tick)
        };
        Self {
            mouth,
            since: since(r.weapon, r.last_shot, s.tick),
        }
    }
    /// The own rider in `s`.
    pub(super) fn own(s: &Snapshot) -> Self {
        if !Balance::at(s.version).seed_brawl() {
            return Self::default();
        }
        Self {
            mouth: SeedMouth::held(&s.own, s.tick, s.version),
            since: since(s.own.kit.last_weapon, s.own.shot, s.tick),
        }
    }
    /// The refill done, while refilling.
    fn refill(self) -> Option<f32> {
        self.mouth
            .filter(|m| m.refill > 0)
            .map(SeedMouth::refill_progress)
    }
    /// How far the sack is tipped to pour.
    pub(super) fn pour(self) -> f32 {
        self.refill().map_or(0., pour_tilt)
    }
    /// The blast's shake of the sack, 1 at the blast and gone in a third of
    /// a second.
    pub(super) fn shake(self) -> f32 {
        self.since
            .map_or(0., |a| (1. - a as f32 / 20.).max(0.).powi(2))
    }
}

fn since(weapon: Weapon, shot: u32, now: u32) -> Option<u32> {
    (weapon == Weapon::Seed && shot > 0)
        .then(|| now.wrapping_sub(shot))
        .filter(|&age| age < SPRAY_TICKS.max(RECOIL_TICKS as u32))
}

/// The neck and head turns for the Bag of Seed, radians about their own x
/// axes (+ tips forward and down, - tips back).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Turn {
    pub neck: f32,
    pub head: f32,
}
impl Turn {
    /// The turns for `bag`, softer by `amount` (1 in full, less under
    /// reduced motion or seen from the saddle).
    pub(super) fn of(bag: Bag, amount: f32) -> Self {
        let refill = bag.refill();
        let tilt = refill.map_or(0., refill_tilt);
        let gulp = refill.map_or(0., gulp);
        let kick = bag.since.map_or(0., |age| recoil(age as f32));
        Self {
            neck: amount * (-TIP_NECK * tilt + 0.35 * kick + 0.12 * gulp),
            head: amount * (-TIP_HEAD * tilt + 0.65 * kick),
        }
    }
    /// Add the turns to a bird's pose with neck base `neck` and head `head`.
    pub(super) fn apply(self, pose: &mut character_render::Pose, neck: usize, head: usize) {
        if self == Self::default() {
            return;
        }
        pose.rotate(neck, Quat::from_rotation_x(self.neck));
        pose.rotate(head, Quat::from_rotation_x(self.head));
    }
}

/// The beak tip and the way it points, in world space, for a bird drawn with
/// `model` whose head joint stands at `head` in model space.
pub(super) fn beak(model: Mat4, head: Mat4) -> (Vec3, Vec3) {
    let m = model * head;
    (
        m.transform_point3(BEAK_TIP),
        m.transform_vector3(BEAK_ALONG).normalize_or_zero(),
    )
}

/// Paint lit by the sun, with its normal from the winding.
fn paint(out: &mut Vec<Vertex>, [a, b, c]: [Vec3; 3], rgb: [f32; 3]) {
    tri(out, a, b, c, rgb, 4.);
}

/// A lumpy surface of revolution about +Y through the profile points
/// (radius, height), its rows coloured by `colour(row, column)`, faces out.
fn lathe(
    out: &mut Vec<Vertex>,
    profile: &[(f32, f32)],
    sides: u32,
    lump: f32,
    colour: impl Fn(usize, u32) -> [f32; 3],
) {
    let at = |row: usize, side: u32| {
        let (r, y) = profile[row];
        let a = (side % sides) as f32 * TAU / sides as f32;
        let r = r * (1. + lump * (hash(row as u32 * 31 + 7, side % sides) - 0.5));
        Vec3::new(a.cos() * r, y, a.sin() * r)
    };
    for row in 0..profile.len() - 1 {
        for side in 0..sides {
            let [a, b, c, d] = [
                at(row, side),
                at(row, side + 1),
                at(row + 1, side + 1),
                at(row + 1, side),
            ];
            let rgb = colour(row, side);
            paint(out, [a, d, c], rgb);
            paint(out, [c, b, a], rgb);
        }
    }
}

/// A flat cap facing up at height `y`, a fan about the axis.
fn cap(out: &mut Vec<Vertex>, r: f32, y: f32, sides: u32, rgb: [f32; 3]) {
    let mid = Vec3::Y * y;
    for side in 0..sides {
        let at = |k: u32| {
            let a = k as f32 * TAU / sides as f32;
            mid + Vec3::new(a.cos() * r, 0., a.sin() * r)
        };
        paint(out, [mid, at(side + 1), at(side)], rgb);
    }
}

/// One grain or seed: a tiny tetrahedron of `size` turned by `spin`.
fn grain(out: &mut Vec<Vertex>, centre: Vec3, size: f32, spin: f32, rgb: [f32; 3]) {
    let turn = Quat::from_euler(glam::EulerRot::YXZ, spin * TAU, spin * 5.1, spin * 3.3);
    let [a, b, c, d] = [
        Vec3::new(1., 1., 1.),
        Vec3::new(1., -1., -1.),
        Vec3::new(-1., 1., -1.),
        Vec3::new(-1., -1., 1.),
    ]
    .map(|v| centre + turn * v * size);
    for face in [[a, b, c], [a, d, b], [a, c, d], [b, d, c]] {
        paint(out, face, rgb);
    }
}

/// The sack in its own space, metres: gripped at the gathered neck at the
/// origin, the open mouth up +Y with seed showing, the body hanging below.
/// Low-poly burlap in a woven check, a twine tie and a red patch.
pub(super) fn mesh() -> &'static [Vertex] {
    static MESH: OnceLock<Vec<Vertex>> = OnceLock::new();
    MESH.get_or_init(|| {
        let mut out = Vec::with_capacity(900);
        const SIDES: u32 = 9;
        let body = [
            (0.02, -0.33),
            (0.1, -0.322),
            (0.155, -0.28),
            (0.172, -0.2),
            (0.162, -0.12),
            (0.12, -0.055),
            (0.062, -0.018),
            (0.04, -0.004),
        ];
        lathe(&mut out, &body, SIDES, 0.16, |row, side| {
            if (2..4).contains(&row) && (2..4).contains(&side) {
                PATCH
            } else if (row as u32 + side).is_multiple_of(2) {
                BURLAP
            } else {
                BURLAP_DARK
            }
        });
        cap(&mut out, 0.0, -0.33, SIDES, BURLAP_DARK);
        // The twine tie round the neck.
        let tie = [(0.045, -0.006), (0.05, 0.008), (0.045, 0.022)];
        lathe(&mut out, &tie, SIDES, 0.06, |_, _| TWINE);
        // The frilled open mouth, outside and in.
        let frill = [(0.04, 0.022), (0.07, 0.06), (0.088, 0.078)];
        lathe(&mut out, &frill, SIDES, 0.3, |_, side| {
            if side % 2 == 0 { BURLAP } else { BURLAP_DARK }
        });
        let inside: Vec<_> = frill.iter().rev().map(|&(r, y)| (r * 0.94, y)).collect();
        lathe(&mut out, &inside, SIDES, 0.3, |_, _| BURLAP_DARK);
        // Seed heaped in the mouth.
        cap(&mut out, 0.062, 0.05, SIDES, GRAIN_DARK);
        for k in 0..9 {
            let a = k as f32 * 2.4;
            let r = 0.045 * hash(k, 3).sqrt();
            grain(
                &mut out,
                Vec3::new(a.cos() * r, 0.056 + 0.008 * hash(k, 9), a.sin() * r),
                0.009,
                hash(k, 5),
                GRAIN,
            );
        }
        out
    })
}

/// Where the sack sits: gripped at its neck in `hand` by a rider facing
/// `forward`, `size` times its built size, tipped by `pour` (0 held up in
/// front, 1 mouth down ahead of the hand) and jolted by a blast's `shake`.
pub(super) fn sack_model(hand: Vec3, forward: Vec3, size: f32, pour: f32, shake: f32) -> Mat4 {
    let ahead = forward.with_y(0.).try_normalize().unwrap_or(Vec3::Z);
    let right = Vec3::Y.cross(ahead).normalize();
    let basis = Mat4::from_cols(
        right.extend(0.),
        Vec3::Y.extend(0.),
        ahead.extend(0.),
        hand.extend(1.),
    );
    // Held up, mouth leaning out a little; pouring swings the mouth out
    // toward the beak to shake the seed up into it.
    let tip = 0.25 + 1.05 * smooth(pour) + 0.3 * shake;
    basis * Mat4::from_rotation_x(tip) * Mat4::from_scale(Vec3::splat(size))
}

/// The open mouth of a sack placed by `model`, for the pour.
pub(super) fn sack_mouth(model: Mat4) -> Vec3 {
    model.transform_point3(Vec3::Y * 0.075)
}

/// The sack placed by `model`.
pub(super) fn sack(out: &mut Vec<Vertex>, model: Mat4) {
    let normal = Mat4::from_quat(model.to_scale_rotation_translation().1);
    out.extend(mesh().iter().map(|v| Vertex {
        p: model.transform_point3(Vec3::from_array(v.p)).to_array(),
        n: normal.transform_vector3(Vec3::from_array(v.n)).to_array(),
        ..*v
    }));
}

/// The stream of seed shaken from the sack's mouth `from` into the beak at
/// `to` while the refill is at `progress`, flowing with `clock` seconds: it
/// arcs up out of the sack and drops into the open beak from above. Each
/// grain is `size` metres, smaller under the own camera.
pub(super) fn pour(
    out: &mut Vec<Vertex>,
    (from, to): (Vec3, Vec3),
    size: f32,
    progress: f32,
    clock: f32,
) {
    if !pouring(progress) {
        return;
    }
    // Thin as it starts and stops, a steady stream between.
    let flow = smooth((progress - 0.15) / 0.06) * (1. - smooth((progress - 0.74) / 0.06));
    let count = (16. * flow).ceil() as u32;
    // The arc tops out a little over the beak, late, and drops in.
    let rise = 0.1 + 0.3 * (to.y - from.y).max(0.);
    for k in 0..count {
        let t = (clock * 2.6 + k as f32 / 16.).fract();
        let wobble = (hash(k, 11) - 0.5) * 0.06 * (PI * t).sin();
        let side = Vec3::new(wobble, 0., (hash(k, 13) - 0.5) * 0.06 * (PI * t).sin());
        let p = from.lerp(to, t) + Vec3::Y * (rise * (PI * t.powf(1.4)).sin()) + side;
        grain(out, p, size, hash(k, 17) + clock, GRAIN);
    }
}

/// The spray of a blast `age` ticks ago from the beak tip `beak` fired along
/// `aim`: grain shooting out through the pellet cone, husks fluttering down
/// and a puff of chaff at the beak. `seed` varies it from blast to blast.
pub(super) fn spray(
    out: &mut Vec<Vertex>,
    flashes: &mut Vec<Flash>,
    beak: Vec3,
    aim: Vec3,
    age: u32,
    seed: u32,
) {
    if age >= SPRAY_TICKS {
        return;
    }
    let aim = aim.normalize_or_zero();
    let side = aim.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
    let up = side.cross(aim);
    let t = age as f32 / 60.;
    let cone = |k: u32, width: f32| {
        let a = hash(seed, k) * TAU;
        let r = width * hash(seed ^ 0x55, k).sqrt();
        (aim + (side * a.cos() + up * a.sin()) * r).normalize_or_zero()
    };
    // Grain: fast and gone in a fifth of a second.
    if age < 12 {
        for k in 0..18 {
            let dir = cone(k, 0.2);
            let speed = 16. + 14. * hash(seed, k + 40);
            let p = beak + dir * speed * t - Vec3::Y * 4.9 * t * t;
            let size = 0.016 * (1. - age as f32 / 14.);
            let rgb = if k % 3 == 0 { GRAIN_DARK } else { GRAIN };
            grain(out, p, size, hash(k, seed), rgb);
        }
    }
    // Husks: slow, wide, tumbling down.
    for k in 0..10 {
        let dir = (cone(k + 100, 0.9) + up * 0.3).normalize_or_zero();
        let speed = 3. + 3. * hash(seed, k + 140);
        let drift = (1. - (-t * 5.).exp()) / 5.;
        let p = beak + dir * speed * drift - Vec3::Y * 0.9 * t;
        let size = 0.022 * (1. - age as f32 / SPRAY_TICKS as f32);
        let flutter = hash(k, seed) * TAU + t * 18.;
        let (s, c) = flutter.sin_cos();
        let u = (side * c + up * s) * size;
        let v = aim.cross(u).normalize_or_zero() * size * 0.6;
        paint(out, [p - u, p + v, p + u], HUSK);
        paint(out, [p + u, p + v, p - u], HUSK);
    }
    // A puff of chaff at the beak.
    if age < 8 {
        let fade = 1. - age as f32 / 8.;
        flashes.push(Flash::flare(
            beak + aim * (0.08 + 0.6 * t * 10.),
            [1., 0.88, 0.6],
            1.1,
            0.12 + 0.05 * age as f32,
            0.6 * fade,
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_head_tips_back_holds_gulping_and_snaps_forward_through_a_refill() {
        assert_eq!(refill_tilt(0.), 0.);
        assert!((refill_tilt(TIP_END) - 1.).abs() < 1e-6);
        // Steadily back through the tip.
        let tip: Vec<f32> = (0..=10)
            .map(|k| refill_tilt(TIP_END * k as f32 / 10.))
            .collect();
        assert!(tip.windows(2).all(|w| w[1] >= w[0]), "{tip:?}");
        // Held back while pouring, bobbing a little with each gulp.
        for k in 0..=40 {
            let p = TIP_END + (SNAP_FROM - TIP_END) * k as f32 / 40.;
            assert!((0.9..=1.).contains(&refill_tilt(p)), "{p}");
        }
        let gulps = (0..400)
            .map(|k| gulp(k as f32 / 400.))
            .collect::<Vec<_>>()
            .windows(3)
            .filter(|w| w[1] > w[0] && w[1] >= w[2] && w[1] > 0.9)
            .count();
        assert_eq!(gulps, GULPS as usize);
        // Snapped forward, a touch past upright, and ready at the end.
        let past = (0..20)
            .map(|k| refill_tilt(SNAP_FROM + (1. - SNAP_FROM) * k as f32 / 20.))
            .fold(f32::MAX, f32::min);
        assert!((-0.2..0.).contains(&past), "{past}");
        assert!(refill_tilt(1.).abs() < 1e-6);
        // No jumps anywhere: a frame apart, the tilt moves a little.
        for k in 0..90 {
            let (a, b) = (k as f32 / 90., (k + 1) as f32 / 90.);
            assert!((refill_tilt(b) - refill_tilt(a)).abs() < 0.25, "{a}");
        }
    }

    #[test]
    fn a_blast_jerks_the_head_forward_then_kicks_it_back_and_settles() {
        assert_eq!(recoil(0.), 0.);
        assert!(
            (recoil(3.) - JERK).abs() < 1e-6,
            "forward as the seed leaves"
        );
        assert!((recoil(8.) + KICK).abs() < 1e-6, "kicked back");
        let curve: Vec<f32> = (0..40).map(|k| recoil(k as f32)).collect();
        let peak = curve.iter().copied().fold(f32::MIN, f32::max);
        let back = curve.iter().copied().fold(f32::MAX, f32::min);
        assert!((peak - JERK).abs() < 1e-6 && (back + KICK).abs() < 1e-6);
        // Each tick moves the head a little: no snapping between frames.
        assert!(
            curve.windows(2).all(|w| (w[1] - w[0]).abs() < 0.25),
            "{curve:?}"
        );
        // Settled well within the 0.3 s before the next blast of the mouthful.
        assert!(curve[18..].iter().all(|a| a.abs() < 0.12), "{curve:?}");
        assert!(curve[30..].iter().all(|&a| a == 0.));
        assert_eq!(recoil(-1.), 0.);
    }

    #[test]
    fn the_turns_follow_the_mouthful_and_the_last_blast() {
        let full = SeedMouth {
            blasts: 4,
            mouthfuls: 2,
            refill: 0,
        };
        let still = Bag {
            mouth: Some(full),
            since: None,
        };
        assert_eq!(Turn::of(still, 1.), Turn::default());
        let kicked = Turn::of(
            Bag {
                since: Some(8),
                ..still
            },
            1.,
        );
        assert!(kicked.head < -0.3 && kicked.neck < 0., "{kicked:?}");
        let refilling = Bag {
            mouth: Some(SeedMouth {
                blasts: 0,
                mouthfuls: 1,
                refill: peck_session::SEED_RELOAD_TICKS / 2,
            }),
            since: None,
        };
        let tipped = Turn::of(refilling, 1.);
        assert!(tipped.head < -0.8 && tipped.neck < -0.15, "{tipped:?}");
        assert!(refilling.pour() > 0.99);
        assert_eq!(still.pour(), 0.);
        let gentle = Turn::of(refilling, 0.35);
        assert!((gentle.head - 0.35 * tipped.head).abs() < 1e-6);
    }

    #[test]
    fn the_sack_is_a_small_closed_low_poly_prop() {
        let mesh = mesh();
        assert_eq!(mesh.len() % 3, 0);
        assert!(mesh.len() < 1200, "{}", mesh.len());
        let (low, high) = mesh.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), v| {
                let p = Vec3::from_array(v.p);
                (lo.min(p), hi.max(p))
            },
        );
        assert!(low.y > -0.36 && high.y < 0.1, "{low} {high}");
        assert!(high.x < 0.25 && low.z > -0.25, "{low} {high}");
        // Tipped to pour, the mouth leans out ahead of the hand.
        let held = sack_model(Vec3::ZERO, Vec3::Z, 1., 0., 0.);
        let tipped = sack_model(Vec3::ZERO, Vec3::Z, 1., 1., 0.);
        assert!(sack_mouth(held).y > 0.05);
        let mouth = sack_mouth(tipped);
        assert!(mouth.z > sack_mouth(held).z + 0.03, "{mouth}");
    }

    #[test]
    fn the_beak_tip_is_ahead_of_the_head_and_points_forward_at_rest() {
        // The shared rig's head joint at rest, in model space.
        let head = Mat4::from_cols(
            Vec3::X.extend(0.),
            Vec3::new(0., 0.53, 0.85).extend(0.),
            Vec3::new(0., -0.85, 0.53).extend(0.),
            Vec3::new(0., 2.78, 0.83).extend(1.),
        );
        let (tip, along) = beak(Mat4::IDENTITY, head);
        assert!(tip.abs_diff_eq(Vec3::new(0., 2.83, 1.395), 0.01), "{tip}");
        assert!(along.z > 0.95, "{along}");
    }
}
