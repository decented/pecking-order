#[cfg(test)]
#[path = "cake_capture.rs"]
mod cake_capture;
#[path = "cake_mesh.rs"]
mod cake_mesh;
#[path = "combat_fx.rs"]
pub(crate) mod combat_fx;
pub(crate) use combat_fx::MYSTERY as MYSTERY_CRATE;
#[cfg(test)]
#[path = "goose_capture.rs"]
mod goose_capture;
#[path = "impact.rs"]
mod impact;
#[cfg(test)]
#[path = "jockey_capture.rs"]
mod jockey_capture;
#[path = "lean.rs"]
pub(crate) mod lean;
#[cfg(test)]
#[path = "lean_capture.rs"]
mod lean_capture;
#[path = "marshal_board.rs"]
mod marshal_board;
#[path = "menu_idle.rs"]
mod menu_idle;
#[path = "ragdoll.rs"]
pub(crate) mod ragdoll;
#[cfg(test)]
#[path = "ragdoll_capture.rs"]
mod ragdoll_capture;
#[path = "saddle_pose.rs"]
mod saddle_pose;
#[path = "seed_bag.rs"]
mod seed_bag;
#[cfg(test)]
#[path = "seed_capture.rs"]
mod seed_capture;
#[path = "training_gate.rs"]
mod training_gate;
use bytemuck::{Pod, Zeroable};
use character_render::{CharDraw, CharView, CharacterAsset, CharacterRenderer};
use combat_fx::Shot;
use glam::{Mat4, Vec3};
use peck_session::ArenaId;
use peck_session::{GATES, Input, Snapshot, Weapon, unpack};
use wgpu::util::DeviceExt;
pub const ARENA: &[u8] = include_bytes!("../../../assets/runtime/course.glb");
pub const BIRD: &[u8] = include_bytes!("../../../assets/runtime/copper-kite.glb");
pub const BIRDS: [(&str, &[u8]); 3] = [
    ("copper-kite", BIRD),
    (
        "salt-heron",
        include_bytes!("../../../assets/runtime/salt-heron.glb"),
    ),
    (
        "cinder-runner",
        include_bytes!("../../../assets/runtime/cinder-runner.glb"),
    ),
];
pub(crate) const LODS: [(&str, &[u8]); 3] = [
    (
        "copper-kite-lod",
        include_bytes!("../../../assets/runtime/copper-kite-lod.glb"),
    ),
    (
        "salt-heron-lod",
        include_bytes!("../../../assets/runtime/salt-heron-lod.glb"),
    ),
    (
        "cinder-runner-lod",
        include_bytes!("../../../assets/runtime/cinder-runner-lod.glb"),
    ),
];
fn mount_index(livery: u64, pos: Vec3, eye: Vec3, detail: u8) -> usize {
    peck_session::Appearance::unpack(livery).breed
        + if pos.distance_squared(eye) > (15. + f32::from(detail) * 12.).powi(2) {
            3
        } else {
            0
        }
}
struct MountPose {
    crown: crate::rival_marker::Crown,
    model: Mat4,
    palette: Vec<Mat4>,
    saddle: Mat4,
    bridle: Mat4,
    pupils: [Vec3; 2],
    /// The beak tip and the way it points, in world space.
    beak: (Vec3, Vec3),
}

fn mounted_arena_pose(s: &Snapshot, rider: &peck_session::Remote) -> bool {
    s.version >= peck_session::ARENA_CONTROL_VERSION
        && s.twists.breakaway()
        && rider.mounted
        && rider.hp > 0
}

fn mounted_yaw(s: &Snapshot, rider: &peck_session::Remote) -> i16 {
    if s.twists.breakaway() {
        rider.heading
    } else {
        rider.yaw
    }
}

fn chase_rider(s: &Snapshot, aim: Option<Input>) -> Option<peck_session::Remote> {
    own_rider(s, aim).filter(|rider| mounted_arena_pose(s, rider))
}

/// The frame's own rider as rivals see them, unless the frame already lists
/// them among the others.
fn own_rider(s: &Snapshot, aim: Option<Input>) -> Option<peck_session::Remote> {
    if s.others.iter().any(|r| r.id == s.id) {
        return None;
    }
    // Split and network chase views can receive the subject in `own` alone.
    let mut rider = peck_session::Remote::from_rider(s.id, s.own, s.tick);
    if let Some(aim) = aim {
        rider.yaw = aim.yaw;
        rider.pitch = aim.pitch;
    }
    if s.couched {
        rider.motion = rider.motion.with_couch();
    }
    if s.honked {
        rider.motion = rider.motion.with_honk();
    }
    if !s.practice && peck_session::shield_left(&s.own, s.tick, s.version) > 0 {
        rider.motion = rider.motion.with_shield();
    }
    Some(rider)
}

// All mount assets are fitted to one unit tall. Leave clearance above the crest
// and use the eye joint to frame shorter-necked breeds without moving the aim ray.
const SADDLE_DROP: f32 = 1.065;
const SADDLE_FOV: f32 = 78.;

/// The roll (radians) and hop (metres) of a bird `age` ticks after its rider
/// was knocked off, both gone by [`peck_session::BIRD_FLEE_TICKS`].
fn stagger(age: u8) -> (f32, f32) {
    let through = (f32::from(age) / f32::from(peck_session::BIRD_FLEE_TICKS)).min(1.);
    let roll = 0.85 * (through * std::f32::consts::PI * 3.).sin() * (1. - through);
    let hop = 0.55 * (through * 2. * std::f32::consts::PI).sin().max(0.) * (1. - through);
    (roll, hop)
}

#[test]
fn a_thrown_bird_reels_and_ends_up_square_on_the_ground() {
    let end = peck_session::BIRD_FLEE_TICKS;
    assert!(stagger(0).0.abs() < 1e-6 && stagger(end).0.abs() < 1e-5);
    assert_eq!(stagger(end).1, 0.);
    let (mut most, mut high) = (0_f32, 0_f32);
    for age in 0..=end {
        let (roll, hop) = stagger(age);
        most = most.max(roll.abs());
        high = high.max(hop);
    }
    assert!(most > 0.4 && most < 0.85 && high > 0.25, "{most} {high}");
}

/// Where each arcing Zap (v68) has hold of a rider this tick, game space:
/// from v71 every rider down its chain, or its own shooter.
fn zapped_points(s: &Snapshot) -> Vec<Vec3> {
    if s.version < peck_session::WEAPONS_VERSION {
        return Vec::new();
    }
    if peck_session::Balance::at(s.version).zap_heats() {
        return combat_fx::zap_cannon::chains(s, s.arena.map)
            .into_iter()
            .flatten()
            .map(|at| at - Vec3::Y * 1.3)
            .collect();
    }
    let me = peck_session::Remote::from_rider(s.id, s.own, s.tick);
    let riders: Vec<_> = s
        .others
        .iter()
        .filter(|r| r.id != s.id)
        .chain([&me])
        .collect();
    riders
        .iter()
        .filter(|r| {
            r.weapon == peck_session::Weapon::Zap
                && r.last_shot != 0
                && s.tick.saturating_sub(r.last_shot) < 8
        })
        .filter_map(|r| {
            // An arc with nobody in reach ends in thin air.
            let end = peck_session::unpack(r.end);
            riders
                .iter()
                .any(|v| v.id != r.id && v.hp > 0 && v.position().distance(end) < 2.2)
                .then_some(end)
        })
        .collect()
}

struct SaddleView {
    reach: f32,
    scale: f32,
}
impl SaddleView {
    fn new(eyes: Vec3) -> Self {
        let half_angle = (SADDLE_FOV.to_radians() * 0.5).tan();
        // The resting eyes sit at most 70 percent of the way down the reference view.
        let reach = ((SADDLE_DROP - eyes.y) / (0.4 * half_angle) - eyes.z).max(0.23);
        Self {
            reach,
            // Keep the eye joint at its original depth against nearby scenery.
            scale: (eyes.z + 0.23) / (eyes.z + reach),
        }
    }

    fn model(&self, camera: Mat4, fov: f32, travel: f32, lift: f32, swing: f32) -> Mat4 {
        let lens = ((fov.to_radians() * 0.5).tan() / (SADDLE_FOV.to_radians() * 0.5).tan()).min(1.);
        // The fitted saddle model compresses lateral neck travel. Lean into the
        // stroke about the rider's eye while the camera itself stays level.
        camera
            * Mat4::from_rotation_y(-0.30 * swing)
            * Mat4::from_scale(Vec3::new(lens, lens, 1.) * self.scale)
            * Mat4::from_translation(Vec3::new(0., lift - SADDLE_DROP, self.reach + travel))
    }
}

struct Mount {
    bounds: crate::equipment::SkinBounds,
    head_bounds: [crate::rival_marker::CrownMesh; 3],
    shadow: rider_shadow::Rig,
    clips: crate::gait::MountClips,
    body_masks: crate::assets::BodyMasks,
    kit_masks: [[u64; 3]; 3],
    toes: [usize; 2],
    pupils: [usize; 2],
    eye_node: usize,
    neck_base: usize,
    head: usize,
    eye_rest_inverse: Mat4,
    saddle_view: SaddleView,
    asset: CharacterAsset,
    /// The body (everything but the kit), loaded on its own so every bird of
    /// this breed shares one instanced run whatever kit it wears.
    handle: usize,
    /// Each kit piece loaded on its own, by slot and choice, where it exists.
    kit_handles: [[Option<usize>; 3]; 3],
    saddle: usize,
    saddle_basis_inverse: Mat4,
    bit: Vec3,
}
impl Mount {
    fn kit_mask(&self, livery: u64) -> u64 {
        let a = peck_session::Appearance::unpack(livery);
        self.kit_masks[0][a.headwear] | self.kit_masks[1][a.eyewear] | self.kit_masks[2][a.neckwear]
    }
    /// The kit pieces a body draw with part mask `parts` wears, as draws of
    /// their own sharing its pose. Retain the selected leather on the body.
    fn kit_draws<'a>(&self, body: &mut CharDraw<'a>) -> Vec<CharDraw<'a>> {
        let mut out = Vec::new();
        for (slot, masks) in self.kit_masks.iter().enumerate() {
            for (choice, &mask) in masks.iter().enumerate() {
                if let Some(asset) = self.kit_handles[slot][choice]
                    && mask != 0
                    && body.parts & mask != 0
                {
                    out.push(CharDraw {
                        asset,
                        model: body.model,
                        tints: body.tints,
                        palette: body.palette,
                        outline: body.outline,
                        parts: character_render::ALL_PARTS,
                    });
                }
            }
        }
        body.parts &= self.body_masks.world | self.body_masks.saddle;
        out
    }
}
/// How far (degrees) a kill's punch narrows the saddle view, and how far (m)
/// it pushes the eye forward, at full strength.
const KILL_ZOOM: f32 = 7.;
const KILL_PUSH: f32 = 0.09;
/// A kill's punch in ticks: in over two, held four (the hit-stop, about 70 ms),
/// then out over eighteen.
const PUNCH_IN: u32 = 2;
const PUNCH_HOLD: u32 = 4;
const PUNCH_OUT: u32 = 18;

/// How strongly a kill of this rider's own punches the view in now, 0 to
/// about 1.25: harder at a gallop and the redline, softer below a trot. Its
/// own beat, not scaled by Shake; `moving` is false under Reduce motion,
/// which keeps the camera still.
fn kill_punch(s: &Snapshot, moving: bool) -> f32 {
    let frag = s.last_frag.tick;
    if !moving || frag == 0 || frag < s.last_unseat || s.tick < frag {
        return 0.;
    }
    let age = s.tick - frag;
    let shape = if age < PUNCH_IN {
        (age + 1) as f32 / (PUNCH_IN + 1) as f32
    } else if age < PUNCH_IN + PUNCH_HOLD {
        1.
    } else if age < PUNCH_IN + PUNCH_HOLD + PUNCH_OUT {
        let t = (age - PUNCH_IN - PUNCH_HOLD) as f32 / PUNCH_OUT as f32;
        (1. - t) * (1. - t)
    } else {
        return 0.;
    };
    let band = match peck_session::SpeedBand::of(s.own.speed()) {
        peck_session::SpeedBand::Walk => 0.55,
        peck_session::SpeedBand::Trot => 0.8,
        peck_session::SpeedBand::Gallop => 1.,
        peck_session::SpeedBand::Redline => 1.25,
    };
    shape * band
}

/// A kill's hit-stop on the victim: the fallen body holds the moment of
/// the hit this many ticks (about 67 ms) before it flies, whatever Shake
/// and Reduce motion say.
pub(crate) const VICTIM_HOLD: u8 = 4;

/// The ragdoll frame a body `age` ticks after its death shows: frozen at
/// the hit for [`VICTIM_HOLD`] ticks, then the fall, that much later.
pub(crate) fn held_age(age: u8) -> u8 {
    age.saturating_sub(VICTIM_HOLD)
}
pub const CREST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/crest.png"));
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
/// Reversed depth: the near plane is 1 and the far plane 0. With a float
/// depth buffer that spreads precision evenly over the whole 950 m view, so
/// distant surfaces laid close together (roofs and their trim) stop fighting.
/// Every pass that draws the scene clears depth to this and tests with
/// `DEPTH_TEST`.
pub const DEPTH_CLEAR: f32 = 0.;
pub const DEPTH_TEST: wgpu::CompareFunction = wgpu::CompareFunction::GreaterEqual;
/// The scene's lens, with reversed depth.
pub fn projection(fov_degrees: f32, aspect: f32) -> Mat4 {
    Mat4::perspective_rh(fov_degrees.to_radians(), aspect, 950., 0.055)
}
pub fn graphics(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.y, -p.z)
}
/// Place the course posts and their HUD marker on the same arena surface.
pub fn course_surface(map: ArenaId, point: Vec3) -> Vec3 {
    let y = map
        .trace(point.with_y(25.), Vec3::NEG_Y * 28., 0., 0.)
        .map_or(point.y, |(t, _)| 25. - t * 28.);
    point.with_y(y)
}
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct Vertex {
    p: [f32; 3],
    n: [f32; 3],
    rgb: [f32; 3],
    kind: f32,
    crease: [u8; 4],
}
fn tri(out: &mut Vec<Vertex>, a: Vec3, b: Vec3, c: Vec3, rgb: [f32; 3], kind: f32) {
    let n = (b - a).cross(c - a).normalize_or_zero().to_array();
    for p in [a, b, c] {
        out.push(Vertex {
            crease: [255, 255, 255, 0],
            p: p.to_array(),
            n,
            rgb,
            kind,
        });
    }
}
fn quad(v: &mut Vec<Vertex>, p: [Vec3; 4], col: [f32; 3], k: f32) {
    tri(v, p[0], p[1], p[2], col, k);
    tri(v, p[2], p[3], p[0], col, k);
}
fn beam(v: &mut Vec<Vertex>, a: Vec3, b: Vec3, width: f32, color: [f32; 3]) {
    let axis = (b - a).normalize_or_zero();
    let u = axis.any_orthonormal_vector() * width;
    let w = axis.cross(u);
    for (x, y) in [(u, w), (w, -u), (-u, -w), (-w, u)] {
        quad(v, [a + x, a + y, b + y, b + x], color, 4.);
    }
}
// Sockets on glove-right.glb. The other glove mirrors them across X.
const THUMB_GRIP: Vec3 = Vec3::new(-0.034, -0.006, -0.025);
const CUFF: Vec3 = Vec3::new(0.105, -0.112, 0.255);
const CUFF_AXIS: Vec3 = Vec3::new(0.38, -0.53, 0.75);
const REIN_SEGMENTS: usize = 8;
// Inside course.wgsl's plain vertex-colour range. Only the Materials branch
// distinguishes the leather from the rest of the riding gear.
const REIN_LEATHER: f32 = 4.25;
const OCTAGON: [(f32, f32); 8] = {
    use std::f32::consts::FRAC_1_SQRT_2 as D;
    [
        (1., 0.),
        (D, D),
        (0., 1.),
        (-D, D),
        (-1., 0.),
        (-D, -D),
        (0., -1.),
        (D, -D),
    ]
};

fn glove_frame(grip: Vec3, forward: Vec3, roll: f32, mirror: f32) -> Mat4 {
    let side = forward.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
    let up = side.cross(forward);
    let wrist = Mat4::from_cols(
        side.extend(0.),
        up.extend(0.),
        (-forward).extend(0.),
        grip.extend(1.),
    ) * Mat4::from_rotation_z(roll);
    wrist * Mat4::from_translation(-THUMB_GRIP * Vec3::new(mirror, 1., 1.))
}

fn riding_sleeve(v: &mut Vec<Vertex>, glove: Mat4, shoulder: Vec3, mirror: f32) {
    let hand = Vec3::new(mirror, 1., 1.);
    let cuff = glove.transform_point3(CUFF * hand);
    let wrist = glove.transform_vector3(CUFF_AXIS * hand).normalize();
    let arm = (shoulder - cuff).normalize_or_zero();
    let side = glove.x_axis.truncate();
    let ring = |centre: Vec3, axis: Vec3, radius: f32| {
        let u = axis
            .cross(side)
            .try_normalize()
            .unwrap_or_else(|| axis.any_orthonormal_vector());
        let w = axis.cross(u);
        OCTAGON.map(|(cos, sin)| {
            let normal = u * cos + w * sin;
            Vertex {
                p: (centre + normal * radius).to_array(),
                n: normal.to_array(),
                rgb: [0.21, 0.26, 0.24],
                kind: 4.,
                crease: [255, 255, 255, 0],
            }
        })
    };
    let rings = [
        ring(cuff - wrist * 0.012, wrist, 0.027),
        ring(cuff + wrist * 0.006, wrist, 0.032),
        ring(cuff + wrist * 0.016, wrist, 0.031),
        ring(cuff.lerp(shoulder, 0.38) + wrist * 0.015, arm, 0.039),
        ring(shoulder, arm, 0.047),
    ];
    for (section, pair) in rings.windows(2).enumerate() {
        let seam = section == 1;
        for i in 0..8 {
            let j = (i + 1) % 8;
            let [a, b, c, d] = [pair[0][i], pair[0][j], pair[1][j], pair[1][i]];
            for mut vertex in [a, b, c, c, d, a] {
                if seam {
                    vertex.rgb = [0.10, 0.13, 0.12];
                }
                v.push(vertex);
            }
        }
    }
}

/// Brass ring beside the lower cheek strap, in the mount's animated head frame.
fn bridle_ring(v: &mut Vec<Vertex>, bridle: Mat4, sign: f32) -> Vec3 {
    let centre = bridle.transform_point3(Vec3::new(0.191 * sign, 2.805, 0.88));
    let along = bridle.transform_vector3(Vec3::new(0.028 * sign, 0., -0.038));
    let upright = bridle.transform_vector3(Vec3::Y * (0.043 * sign));
    let points = OCTAGON.map(|(cos, sin)| along * cos + upright * sin);
    for i in 0..points.len() {
        let a = points[i];
        let b = points[(i + 1) % points.len()];
        quad(
            v,
            [centre + a * 0.59, centre + b * 0.59, centre + b, centre + a],
            [0.54, 0.35, 0.15],
            4.,
        );
    }
    centre + along * 0.80
}

fn curved_rein(
    v: &mut Vec<Vertex>,
    grip: Vec3,
    bit: Vec3,
    up: Vec3,
    color: [f32; 3],
    materials: bool,
) {
    let pull = bit - grip;
    let Some(axis) = pull.try_normalize() else {
        return;
    };
    let cross = axis.cross(up);
    let across = cross
        .try_normalize()
        .unwrap_or_else(|| axis.any_orthonormal_vector());
    let sag = up * (pull.cross(up).length() * 0.16).min(0.045);
    let ring = |t: f32| {
        let centre = grip.lerp(bit, t) - sag * (4. * t * (1. - t));
        let tangent = (pull - sag * (4. - 8. * t)).normalize();
        let face = across.cross(tangent) * 0.0024;
        let edge = across * (0.008 - 0.003 * t);
        [
            centre - edge + face,
            centre + edge + face,
            centre + edge - face,
            centre - edge - face,
        ]
    };
    let dark = color.map(|c| c * 0.61);
    let kind = if materials { REIN_LEATHER } else { 4. };
    let mut prev = ring(0.);
    for segment in 1..=REIN_SEGMENTS {
        let next = ring(segment as f32 / REIN_SEGMENTS as f32);
        for i in 0..4 {
            let j = (i + 1) % 4;
            quad(
                v,
                [prev[i], prev[j], next[j], next[i]],
                if i == 0 { color } else { dark },
                kind,
            );
            if materials {
                // Alternate 0 and 1 around the strap so each face spans its width.
                // The same two corners stay at zero through every bend. Leave ink off.
                let face = v.last_chunk_mut::<6>().unwrap();
                let zero = if i % 2 == 0 { [0, 4, 5] } else { [1, 2, 3] };
                for index in zero {
                    face[index].crease[0] = 0;
                }
            }
        }
        prev = next;
    }
}
fn track_texture(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    bytes: &[u8],
    limit: u32,
    label: &str,
) -> Result<wgpu::TextureView, String> {
    let tile = image::load_from_memory(bytes)
        .map_err(|e| e.to_string())?
        .to_rgba8();
    let width = tile.width().min(limit.clamp(128, 512));
    let height = (tile.height() * width / tile.width()).max(1);
    let levels = width.max(height).ilog2() + 1;
    let texels: Vec<_> = (0..levels)
        .flat_map(|level| {
            image::imageops::resize(
                &tile,
                (width >> level).max(1),
                (height >> level).max(1),
                image::imageops::FilterType::Triangle,
            )
            .into_raw()
        })
        .collect();
    Ok(device
        .create_texture_with_data(
            queue,
            &wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width,
                    height,
                    depth_or_array_layers: 1,
                },
                mip_level_count: levels,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: wgpu::TextureFormat::Rgba8Unorm,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            },
            wgpu::util::TextureDataOrder::LayerMajor,
            &texels,
        )
        .create_view(&Default::default()))
}

// GPU buffers are indexed by the wire discriminant, not match rotation order.
fn render_maps() -> impl Iterator<Item = ArenaId> {
    ArenaId::ORIGINAL.into_iter().chain([
        ArenaId::Gallery,
        ArenaId::GorgeRun,
        ArenaId::Narrows,
        ArenaId::CoopXl,
        ArenaId::Clover,
        ArenaId::Serpent,
        ArenaId::Quarry,
        ArenaId::Polder,
        ArenaId::Cinder,
        ArenaId::CoopOval,
        ArenaId::Glacier,
        ArenaId::Flyover,
        ArenaId::Mesa,
    ])
}

#[test]
fn render_buffers_follow_arena_discriminants() {
    let maps: Vec<_> = render_maps().collect();
    for map in
        ArenaId::ALL
            .into_iter()
            .chain([ArenaId::Gallery, ArenaId::GorgeRun, ArenaId::Narrows])
    {
        assert_eq!(maps[map as usize], map);
    }
}

pub fn check_arena() -> Result<(), String> {
    render_maps().try_for_each(|id| arena_vertices(id).map(|_| ()))
}
/// How a patch of different ground looks: its own colour, and its edge.
fn patch_paint(kind: &str) -> [f32; 3] {
    match kind {
        "ice" => [0.62, 0.84, 0.97],
        "oil" => [0.05, 0.05, 0.07],
        "mud" => [0.31, 0.23, 0.15],
        "puddle" => [0.30, 0.38, 0.45],
        "wet_slate" => [0.25, 0.30, 0.37],
        "gravel" | "scree" => [0.56, 0.56, 0.55],
        "ash" => [0.44, 0.42, 0.43],
        "sawdust" => [0.88, 0.76, 0.54],
        "powder" => [0.98, 0.99, 1.0],
        "sand" => [0.86, 0.67, 0.43],
        "salt_pan" | "clay_pan" => [0.95, 0.93, 0.87],
        _ => [0.5, 0.5, 0.5],
    }
}

/// A patch of different ground drawn flat just above the ground it lies on,
/// filled and edged.
fn ground_patch(v: &mut Vec<Vertex>, patch: &peck_session::surface::Patch) {
    let y = patch.low + 0.5 + 0.035;
    let paint = patch_paint(patch.kind);
    let at = |(x, z): (f32, f32), lift: f32| graphics(Vec3::new(x, y + lift, z));
    for [a, b, c] in ear_clip(patch.corners) {
        let (a, b, c) = (
            at(patch.corners[a], 0.),
            at(patch.corners[b], 0.),
            at(patch.corners[c], 0.),
        );
        if (b - a).cross(c - a).y >= 0. {
            tri(v, a, b, c, paint, 20.);
        } else {
            tri(v, a, c, b, paint, 20.);
        }
    }
    // The edge: a darker band astride every side.
    let edge = paint.map(|c| c * 0.45);
    let n = patch.corners.len();
    for k in 0..n {
        let (p, q) = (patch.corners[k], patch.corners[(k + 1) % n]);
        let run = Vec3::new(q.0 - p.0, 0., q.1 - p.1);
        let across = Vec3::new(-run.z, 0., run.x).normalize_or_zero() * 0.22;
        let (a, b) = (at(p, 0.01), at(q, 0.01));
        let w = graphics(across) - graphics(Vec3::ZERO);
        let corners = [a - w, b - w, b + w, a + w];
        if (corners[1] - corners[0]).cross(corners[2] - corners[0]).y >= 0. {
            quad(v, corners, edge, 20.);
        } else {
            quad(
                v,
                [corners[3], corners[2], corners[1], corners[0]],
                edge,
                20.,
            );
        }
    }
}

/// Triangles covering a simple polygon given in order, convex or not.
fn ear_clip(points: &[(f32, f32)]) -> Vec<[usize; 3]> {
    let area: f32 = (0..points.len())
        .map(|k| {
            let (p, q) = (points[k], points[(k + 1) % points.len()]);
            p.0 * q.1 - q.0 * p.1
        })
        .sum();
    let mut left: Vec<usize> = (0..points.len()).collect();
    if area < 0. {
        left.reverse();
    }
    let cross = |o: (f32, f32), a: (f32, f32), b: (f32, f32)| {
        (a.0 - o.0) * (b.1 - o.1) - (a.1 - o.1) * (b.0 - o.0)
    };
    let mut out = Vec::new();
    let mut guard = 0;
    while left.len() > 3 && guard < 10_000 {
        guard += 1;
        let n = left.len();
        let mut clipped = false;
        for k in 0..n {
            let (i, j, l) = (left[(k + n - 1) % n], left[k], left[(k + 1) % n]);
            let (a, b, c) = (points[i], points[j], points[l]);
            if cross(a, b, c) <= 1e-6 {
                continue;
            }
            let inside = left.iter().any(|&m| {
                m != i
                    && m != j
                    && m != l
                    && cross(a, b, points[m]) >= 0.
                    && cross(b, c, points[m]) >= 0.
                    && cross(c, a, points[m]) >= 0.
            });
            if !inside {
                out.push([i, j, l]);
                left.remove(k);
                clipped = true;
                break;
            }
        }
        if !clipped {
            break;
        }
    }
    if left.len() == 3 {
        out.push([left[0], left[1], left[2]]);
    }
    out
}

/// One arena piece: its collision hull, material, render-space corners and triangles.
type Piece = (
    &'static peck_session::arena::Hull,
    Option<String>,
    Vec<Vec3>,
    Vec<u32>,
);
/// Generated layouts use the compiled triangles, including XL's two extra pit ramps.
fn hull_pieces(map: ArenaId) -> Vec<Piece> {
    map.hulls()
        .iter()
        .map(|hull| {
            (
                hull,
                Some(hull.kind.to_owned()),
                hull.vertices.iter().map(|p| graphics(*p)).collect(),
                hull.triangles
                    .iter()
                    .flat_map(|t| t.map(|i| i as u32))
                    .collect(),
            )
        })
        .collect()
}
fn model_pieces(map: ArenaId) -> Result<Vec<Piece>, String> {
    let doc = crate::assets::document(match map {
        ArenaId::Coop => ARENA,
        ArenaId::RedGorge => include_bytes!("../../../assets/runtime/red-gorge.glb"),
        ArenaId::Thornwatch => include_bytes!("../../../assets/runtime/thornwatch.glb"),
        ArenaId::CoopXl
        | ArenaId::Gallery
        | ArenaId::GorgeRun
        | ArenaId::Narrows
        | ArenaId::Clover
        | ArenaId::Serpent
        | ArenaId::Quarry
        | ArenaId::Polder
        | ArenaId::Cinder
        | ArenaId::CoopOval
        | ArenaId::Glacier
        | ArenaId::Flyover
        | ArenaId::Mesa => {
            return Ok(hull_pieces(map));
        }
    })?;
    let blob = doc.blob.as_deref().ok_or("Empty arena GLB")?;
    let mut pieces = Vec::new();
    for node in doc.nodes() {
        let Some(mesh) = node.mesh() else { continue };
        let hull = map
            .hulls()
            .iter()
            .find(|h| Some(h.name) == node.name())
            .ok_or("Arena piece is missing from collision export")?;
        if Mat4::from_cols_array_2d(&node.transform().matrix()) != Mat4::IDENTITY {
            return Err("Bake static arena transforms before export".into());
        }
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|b| (b.index() == 0).then_some(blob));
            let positions: Vec<_> = reader
                .read_positions()
                .ok_or("Missing positions")?
                .map(|p| graphics(Vec3::from_array(p)))
                .collect();
            if hull.vertices.iter().any(|p| {
                !positions
                    .iter()
                    .any(|v| v.distance_squared(graphics(*p)) < 0.000001)
            }) {
                return Err(format!(
                    "Visual and collision vertices differ for {}",
                    hull.name
                ));
            }
            let indices: Vec<_> = reader
                .read_indices()
                .ok_or("Missing arena indices")?
                .into_u32()
                .collect();
            pieces.push((
                hull,
                primitive.material().name().map(str::to_owned),
                positions,
                indices,
            ));
        }
    }
    Ok(pieces)
}
fn arena_vertices(map: ArenaId) -> Result<Vec<Vertex>, String> {
    let mut v = Vec::new();
    for (hull, material, positions, indices) in model_pieces(map)? {
        {
            let (kind, color) = match material.as_deref() {
                Some("canyon_floor") => (11., [0.78, 0.57, 0.41]),
                Some("savanna_floor") => (12., [0.69, 0.64, 0.39]),
                Some("sandstone") => (13., [0.73, 0.46, 0.31]),
                Some("shale") => (13., [0.51, 0.34, 0.30]),
                Some("dune") => (14., [0.77, 0.59, 0.41]),
                Some("timber" | "crash") => (15., [0.56, 0.38, 0.22]),
                Some("tin") => (16., [0.59, 0.29, 0.17]),
                Some("masonry") => (17., [0.70, 0.62, 0.47]),
                Some("walkway") => (18., [0.27, 0.45, 0.43]),
                Some("oval") => (6., [0.58, 0.28, 0.16]),
                Some("enamel") => (7., [0.11, 0.39, 0.37]),
                Some("net") => (5., [0.30, 0.38, 0.39]),
                Some("floor") => (0., [0.39, 0.48, 0.47]),
                Some("rail") => (1., [0.32, 0.40, 0.45]),
                Some("bank") => (2., [0.82, 0.60, 0.37]),
                Some("cover") => (3., [0.24, 0.56, 0.57]),
                Some("launch" | "deck") => (3., [0.61, 0.65, 0.60]),
                // Clover Downs: mown turf, its banks and hills, and hay.
                Some("turf") => (20.25, [0.37, 0.57, 0.26]),
                Some("turf_bank") => (20.25, [0.43, 0.63, 0.29]),
                Some("turf_mound") => (20.25, [0.33, 0.52, 0.25]),
                Some("turf_line") => (20.25, [0.52, 0.70, 0.31]),
                Some("flowers") => (20., [0.27, 0.40, 0.20]),
                Some("hay") => (19., [0.84, 0.69, 0.37]),
                // Mirage Serpent: salt, its bankings and pillars.
                Some("salt") => (20., [0.92, 0.87, 0.79]),
                Some("salt_bank") => (20., [0.86, 0.79, 0.69]),
                Some("salt_line") => (20., [0.95, 0.76, 0.56]),
                Some("salt_rock") => (13., [0.83, 0.74, 0.66]),
                // Quarry Run: cut slate, granite and painted steel.
                Some("slate") => (20., [0.43, 0.48, 0.54]),
                Some("slate_mid") => (20., [0.47, 0.52, 0.58]),
                Some("slate_top") => (20., [0.52, 0.57, 0.62]),
                Some("slate_face") => (20., [0.36, 0.41, 0.48]),
                Some("granite") => (13., [0.55, 0.57, 0.60]),
                Some("steel") => (16., [0.88, 0.69, 0.13]),
                // Polder Mill: pasture, the dike and its bankings, stone and brick.
                Some("polder") => (20.25, [0.36, 0.57, 0.27]),
                Some("dike") => (20.25, [0.47, 0.63, 0.30]),
                Some("dike_bank") => (20.25, [0.40, 0.60, 0.28]),
                Some("dike_line") => (20.25, [0.56, 0.71, 0.33]),
                Some("island") => (20.25, [0.43, 0.61, 0.31]),
                Some("mill_stone") => (17., [0.80, 0.76, 0.67]),
                Some("brick") => (17., [0.67, 0.36, 0.28]),
                // Cinder Cone: cinder, the road and its banking, cooled rock.
                Some("cinder") => (20., [0.25, 0.23, 0.24]),
                Some("cinder_road") => (20., [0.31, 0.28, 0.28]),
                Some("cinder_bank") => (20., [0.27, 0.24, 0.25]),
                Some("cinder_line") => (20., [0.42, 0.27, 0.21]),
                Some("basalt") => (13., [0.20, 0.18, 0.20]),
                Some("ash") => (20., [0.46, 0.44, 0.45]),
                // Polder's mud and Quarry's gravel (v69 surfaces).
                Some("mud") => (20., [0.29, 0.22, 0.15]),
                Some("puddle") => (20., [0.36, 0.42, 0.47]),
                Some("gravel") => (20., [0.55, 0.55, 0.54]),
                Some("wet_slate") => (20., [0.28, 0.32, 0.38]),
                // The Coop, rebuilt: plywood, tin, dirt, sawdust and straw.
                Some("boards") => (15., [0.80, 0.63, 0.42]),
                Some("boards_bank") => (15., [0.76, 0.58, 0.38]),
                Some("boards_line") => (15., [0.86, 0.42, 0.22]),
                Some("boards_wall") => (15., [0.70, 0.52, 0.34]),
                Some("tin_roof") => (16., [0.62, 0.30, 0.18]),
                Some("dirt") => (20., [0.62, 0.47, 0.32]),
                Some("sawdust") => (20., [0.86, 0.74, 0.52]),
                Some("straw") => (19., [0.84, 0.69, 0.37]),
                // Glacier Pipe: packed snow, its walls and decks, ice and powder.
                Some("snow") => (20., [0.86, 0.90, 0.95]),
                Some("snow_bank") => (20., [0.82, 0.87, 0.94]),
                Some("snow_line") => (20., [0.95, 0.62, 0.48]),
                Some("snow_wall") => (20., [0.78, 0.84, 0.93]),
                Some("snow_deck") => (20., [0.90, 0.93, 0.97]),
                Some("ice") => (20., [0.56, 0.80, 0.94]),
                Some("powder") => (20., [0.97, 0.98, 1.0]),
                // Midnight Flyover: tarmac, concrete, oil.
                Some("tarmac") => (20., [0.19, 0.20, 0.22]),
                Some("tarmac_bank") => (20., [0.22, 0.23, 0.26]),
                Some("tarmac_line") => (20., [0.86, 0.70, 0.18]),
                Some("concrete") => (17., [0.55, 0.55, 0.53]),
                Some("oil") => (20., [0.06, 0.06, 0.08]),
                // Red Mesa: sandstone, salt pan and sand.
                Some("mesa_rock") => (13., [0.73, 0.42, 0.27]),
                Some("mesa_top") => (20., [0.70, 0.45, 0.30]),
                Some("mesa_line") => (20., [0.86, 0.55, 0.32]),
                Some("salt_pan") => (20., [0.94, 0.92, 0.86]),
                Some("sand") => (20., [0.85, 0.66, 0.42]),
                name => return Err(format!("Unmapped arena material {name:?}")),
            };
            if indices.len() % 3 != 0 || indices.iter().any(|&i| i as usize >= positions.len()) {
                return Err("Invalid triangle indices".into());
            }
            let surf_bank = hull.name.to_ascii_lowercase().contains("surf");
            // The Gorge Run's walls are runs of blocks: inked seams between
            // them would read as masonry, not rock.
            let ink = !matches!(
                hull.kind,
                "floor"
                    | "net"
                    | "oval"
                    | "canyon_floor"
                    | "savanna_floor"
                    | "turf"
                    | "turf_bank"
                    | "turf_line"
                    | "salt"
                    | "salt_bank"
                    | "salt_line"
                    | "slate"
                    | "slate_mid"
                    | "slate_top"
                    | "slate_face"
                    | "polder"
                    | "dike"
                    | "dike_bank"
                    | "dike_line"
                    | "island"
                    | "cinder"
                    | "cinder_road"
                    | "cinder_bank"
                    | "cinder_line"
                    | "ash"
                    | "mud"
                    | "puddle"
                    | "gravel"
                    | "wet_slate"
                    | "dirt"
                    | "sawdust"
                    | "snow"
                    | "snow_bank"
                    | "snow_line"
                    | "snow_wall"
                    | "snow_deck"
                    | "ice"
                    | "powder"
                    | "tarmac"
                    | "tarmac_bank"
                    | "tarmac_line"
                    | "oil"
                    | "mesa_top"
                    | "mesa_line"
                    | "salt_pan"
                    | "sand"
            ) && !hull.name.starts_with("COL_Wall")
                && !hull.name.starts_with("COL_Alcove");
            for t in indices.chunks_exact(3) {
                let [a, b, c] = [
                    positions[t[0] as usize],
                    positions[t[2] as usize],
                    positions[t[1] as usize],
                ];
                let normal = (b - a).cross(c - a).normalize_or_zero();
                let rideable = surf_bank && (0.49..0.65).contains(&normal.y);
                tri(
                    &mut v,
                    a,
                    b,
                    c,
                    color,
                    if rideable { kind + 32. } else { kind },
                );
                if ink {
                    let triangle = v.last_chunk_mut::<3>().unwrap();
                    let corners = [a, b, c];
                    for opposite in 0..3 {
                        let start = graphics(corners[(opposite + 1) % 3]);
                        let end = graphics(corners[(opposite + 2) % 3]);
                        // A real lip belongs to a second, differently angled hull face.
                        // An interior triangle diagonal belongs only to the current face.
                        if hull.planes.iter().any(|&[x, y, z, distance]| {
                            let plane = Vec3::new(x, y, z);
                            graphics(normal).dot(plane).abs() < 0.94
                                && (plane.dot(start) - distance).abs() < 0.003
                                && (plane.dot(end) - distance).abs() < 0.003
                        }) {
                            for (index, vertex) in triangle.iter_mut().enumerate() {
                                vertex.crease[3] = 255;
                                vertex.crease[opposite] = if index == opposite { 255 } else { 0 };
                            }
                        }
                    }
                }
            }
        }
    }
    // Ground that drives differently (v69), each patch with a hard edge a
    // rider reads at a gallop.
    if let Some(spec) = map.spec() {
        for patch in spec.patches {
            ground_patch(&mut v, patch);
        }
    }
    if v.is_empty() {
        return Err("Arena contains no triangles".into());
    }
    Ok(v)
}
#[path = "cinder.rs"]
mod cinder;
#[path = "clover.rs"]
mod clover;
#[path = "coop_oval.rs"]
mod coop_oval;
#[path = "fairground.rs"]
pub(crate) mod fairground;
#[path = "flyover.rs"]
mod flyover;
#[path = "glacier.rs"]
mod glacier;
#[path = "gorge_npcs.rs"]
mod gorge_npcs;
#[path = "gorge_props.rs"]
mod gorge_props;
#[path = "mesa.rs"]
mod mesa;
#[path = "mover_draw.rs"]
mod mover_draw;
#[path = "polder.rs"]
mod polder;
#[path = "quarry.rs"]
mod quarry;
#[path = "rider_shadow.rs"]
mod rider_shadow;
#[path = "serpent.rs"]
mod serpent;
#[path = "speedway.rs"]
mod speedway;
#[path = "stadium.rs"]
pub(crate) mod stadium;
#[path = "track_shadow.rs"]
mod track_shadow;
/// Parts of an arena mesh that lower detail tiers leave out.
#[derive(Clone, Copy, Default)]
struct Detail {
    /// The tail of the course that Ultra low and Low leave out: the trackside dressing and
    /// the crowd quads finer than their tier.
    tail: [u32; 2],
    /// Trailing vertices that are drawn before the rest when the whole arena is drawn: skins
    /// that sit a few centimetres proud of the walls hide those walls from the depth test, so
    /// the walls' fragments are never shaded.
    early: u32,
}
fn mesh(map: ArenaId) -> Result<(Vec<Vertex>, Detail), String> {
    let mut detail = Detail::default();
    let mut v = arena_vertices(map)?;
    if matches!(map, ArenaId::Coop | ArenaId::CoopXl) {
        if map == ArenaId::CoopXl {
            stadium::pit_spurs(&mut v);
        }
        let decor = v.len();
        stadium::dress(&mut v, map);
        // The crowd and then the skins and boards follow the stands, hulls and walls they
        // stand on or sit a few centimetres proud of, so they still win depth ties at range.
        let crowd = stadium::crowd_tiers(&mut v);
        let core = v.len();
        stadium::trackside(&mut v);
        stadium::fit_coop(&mut v[decor..], map);
        detail.tail = crowd.map(|n| (n + v.len() - core) as u32);
    } else {
        stadium::landscape(&mut v, map);
        // Skins, floor detail and props go last so that Low and Ultra low can leave them out.
        let core = v.len();
        stadium::dressing(&mut v, map);
        let tail = (v.len() - core) as u32;
        detail.tail = [tail; 2];
        detail.early = tail;
    }
    Ok((v, detail))
}
#[derive(Clone, Copy)]
struct Reaction {
    ground_tilt: glam::Quat,
    hp: u8,
    side: f32,
    mounted: bool,
    hit: u32,
    buck: u32,
    seen: u32,
    travel_yaw: Option<i16>,
}

impl Reaction {
    fn mount_heading(&mut self, s: &Snapshot, rider: &peck_session::Remote, arena: bool) -> i16 {
        let heading = mounted_yaw(s, rider);
        if !arena {
            self.travel_yaw = None;
            return heading;
        }
        // The snapshot falls back to aim below the steering threshold. Hold
        // the last travel bearing through a stop, and seed it on a new mount.
        let yaw = if heading == rider.yaw
            && f32::from(rider.speed) / 7. < peck_session::STEER_FROM
            && self.mounted
            && self.hp > 0
            && s.tick.abs_diff(self.seen) <= 15
        {
            self.travel_yaw.unwrap_or(heading)
        } else {
            heading
        };
        self.travel_yaw = Some(yaw);
        yaw
    }
}
/// The Bag of Seed's sack, times its built size (about a third of a metre).
const SACK_SIZE: f32 = 1.4;
fn shown_weapon(
    held: peck_session::Weapon,
    fired: peck_session::Weapon,
    shot: u32,
    now: u32,
) -> peck_session::Weapon {
    if shot > 0 && now.saturating_sub(shot) < 7 && fired.uses_ammo() {
        fired
    } else {
        held
    }
}
fn spent_egg(weapon: peck_session::Weapon, fired: u32, now: u32) -> bool {
    weapon == peck_session::Weapon::Egg && fired > 0 && now.saturating_sub(fired) < 24
}

// The local neck axes follow the sloping neck. Roll reaches sideways and twist
// keeps the bill pointing into the reach. A point behind the mount drops out.
fn peck_swing(yaw: i16, to_impact: Vec3, reach: f32) -> f32 {
    let line = to_impact.with_y(0.).normalize_or_zero();
    let (x, z) = (f32::from(yaw) / 10430.378).sin_cos();
    let forward = line.dot(Vec3::new(x, 0., z)).max(0.);
    let side = line.dot(Vec3::new(z, 0., -x));
    1.8 * side * forward * reach
}

/// The neck lowered for the joust: tipped forward toward level.
fn couched_neck() -> glam::Quat {
    glam::Quat::from_rotation_x(COUCH_NECK)
}
const COUCH_NECK: f32 = 0.9;

/// How the ground under a bird lies, against the way it faces: its bank
/// toward `inward` and its fall ahead along `forward` (both graphics-space
/// unit vectors along the ground), radians.
fn ground_lie(map: ArenaId, at: Vec3, forward: Vec3, inward: Vec3) -> (f32, f32) {
    map.trace(at + Vec3::Y * 0.5, Vec3::NEG_Y * 1.2, 0., 0.)
        .map_or((0., 0.), |(_, n)| {
            let n = graphics(n);
            (n.dot(inward).atan2(n.y), n.dot(forward).atan2(n.y))
        })
}

/// What a frame says about a ridden bird, for its lean: all of it from the
/// snapshot, so rivals and replays lean just as the own bird does.
fn bird_sample(
    map: ArenaId,
    s: &Snapshot,
    r: &peck_session::Remote,
    clock: f32,
    forward: Vec3,
    inward: Vec3,
) -> lean::Sample {
    let at = r.position();
    let grounded = r.motion.grounded() || map.on_surf_bank(at);
    let (roll, slope) = if grounded {
        ground_lie(map, at, forward, inward)
    } else {
        (0., 0.)
    };
    let travel = f32::from(r.heading) * std::f32::consts::PI / 32768.;
    lean::Sample {
        clock,
        heading: travel,
        speed: f32::from(r.speed) / 7.,
        height: at.y,
        grounded,
        slick: grounded
            && peck_session::Surface::under(map, at, s.version) == peck_session::Surface::Slick,
        roll,
        slope,
        aim: f32::from(r.yaw) * std::f32::consts::PI / 32768. - travel,
    }
}

/// The neck reaches into a turn ahead of the body, the head keeps nearer
/// level than the body under it, and the tail swings out. `nodes` is the
/// pose in model space before any of it.
fn lead_neck(
    pose: &mut character_render::Pose,
    nodes: &[Mat4],
    mount: &Mount,
    tilt: lean::Tilt,
    amount: f32,
) {
    let model_turn = |node: usize| nodes[node].to_scale_rotation_translation().1;
    // A rising heading turns toward model -X: a turn about -Y.
    let neck = glam::Quat::from_rotation_y(-tilt.neck * amount);
    let base = model_turn(mount.neck_base);
    pose.rotate(mount.neck_base, base.inverse() * neck * base);
    let head = neck * model_turn(mount.head);
    let level = glam::Quat::from_rotation_z(-0.7 * tilt.bank);
    pose.rotate(mount.head, head.inverse() * level * head);
    if let Some(tail) = mount.clips.tail {
        let root = model_turn(tail);
        let swing = glam::Quat::from_rotation_y(0.8 * tilt.neck * amount);
        pose.rotate(tail, root.inverse() * swing * root);
    }
}

fn peck_turn(swing: f32) -> glam::Quat {
    glam::Quat::from_axis_angle(Vec3::new(0., -0.5, 0.75_f32.sqrt()), swing)
}

// The first fully extended pose in the authored Strike clip is at 0.15 seconds.
const STRIKE_CONTACT: f32 = 0.15;

fn peck_extension(weapon: peck_session::Weapon, fired: u32, now: u32) -> Option<f32> {
    let age = now.checked_sub(fired)?;
    if weapon != peck_session::Weapon::Peck || fired == 0 || age >= 24 {
        return None;
    }
    let travel = if age <= 3 {
        age as f32 / 3.
    } else {
        (23 - age) as f32 / 20.
    };
    Some(travel * travel * (3. - 2. * travel))
}
fn impact_pose(r: &Reaction, tick: u32) -> Mat4 {
    if r.hit == 0 {
        return Mat4::IDENTITY;
    }
    let age = tick.saturating_sub(r.hit);
    if r.hp == 0 {
        return impact::roll(age, r.side, false);
    }
    let t = age as f32 / 20.;
    if t >= 1. {
        return Mat4::IDENTITY;
    }
    let punch = (1. - t).powi(2) * (0.75 + (t * 12.).sin() * 0.45);
    Mat4::from_rotation_z(r.side * 0.16 * punch) * Mat4::from_rotation_x(-0.10 * punch)
}
#[derive(Clone, Copy)]
pub enum Camera {
    Opening,
    Home,
    Quality,
    Finish,
    Fallen,
    Rider(Option<Input>),
    Trackside,
    Chase,
    RideChase(Input, bool),
    Preview(ArenaId),
    /// An orbit around the riders in the frame, `angle` radians about the vertical and
    /// `radius` metres out.
    Podium {
        angle: f32,
        radius: f32,
    },
    /// A fixed shot placed by the caller, in graphics coordinates.
    Vantage {
        eye: Vec3,
        target: Vec3,
        fov: f32,
    },
}
/// A fixed wide shot of `focus` from the side `offset` points to, pulled in where cover is in the way.
pub fn vantage(s: &Snapshot, focus: Vec3, offset: Vec3, fov: f32) -> Camera {
    let (eye, target, fov) = camera_arm(s, focus, offset, fov);
    Camera::Vantage { eye, target, fov }
}
/// Orbit the riders in the frame. The centre is where they stand, so a caller shifts it
/// across the screen with `Scene::view_shift` rather than by moving the camera.
pub(crate) fn podium_camera(s: &Snapshot, angle: f32, radius: f32) -> (Vec3, Vec3, f32) {
    let count = s.others.len().max(1) as f32;
    let centre = s
        .others
        .iter()
        .fold(Vec3::ZERO, |sum, rider| sum + rider.position())
        / count;
    let focus = centre + Vec3::Y * 1.25;
    let offset = Vec3::new(
        angle.sin() * radius,
        0.9 + radius * 0.09,
        angle.cos() * radius,
    );
    camera_arm(s, focus, offset, 40.)
}
fn ground_shadow(
    out: &mut Vec<Vertex>,
    map: Option<ArenaId>,
    pos: Vec3,
    yaw: f32,
    scale: f32,
    cast: u8,
) {
    let hit = |p: Vec3| -> Option<(Vec3, Vec3)> {
        if let Some(map) = map {
            let start = graphics(p) + Vec3::Y * 0.15;
            map.trace(start, Vec3::NEG_Y * 22., 0., 0.)
                .map(|(t, n)| (graphics(start - Vec3::Y * (22. * t)), graphics(n)))
        } else {
            Some((p, Vec3::Y))
        }
    };
    let Some((floor, _)) = hit(pos) else { return };
    let height = (pos.y - floor.y).max(0.);
    let drift = Vec3::new(0.58, 0., 0.52) * (height.min(3.) * 0.52 * f32::from(cast.min(2)));
    let Some((surface, normal)) = hit(pos + drift) else {
        return;
    };
    let at = surface + normal * 0.018;
    let heading = Vec3::new(yaw.sin(), 0., -yaw.cos());
    let side = normal.cross(heading).normalize_or_zero();
    let along = side.cross(normal);
    let spread = 1. + 0.14 * height.min(3.);
    let opacity = 0.53 / (1. + height * 0.47);
    let point = |u: f32, v: f32| Vertex {
        crease: [255, 255, 255, 0],
        p: (at + (side * u * 0.30 + along * v * 0.51) * (scale * spread)).to_array(),
        n: [opacity, -1., v],
        rgb: [0.075, 0.091, 0.092],
        kind: u,
    };
    for (u, v) in [
        (-1., -1.),
        (1., -1.),
        (1., 1.),
        (-1., -1.),
        (1., 1.),
        (-1., 1.),
    ] {
        out.push(point(u, v));
    }
}
const OPENING_CUT: u32 = 153;
const OPENING_END: u32 = 312;

/// A real Standard exhibition. The first rider runs from the far curve and
/// the second climbs the bank. The menu and game tests use this same take.
pub(crate) struct Opening(peck_session::Exhibition);

impl Opening {
    pub fn new() -> peck_session::Result<Self> {
        let mut demo = peck_session::Exhibition {
            // The shot is choreographed to how these bots ride: it stays on
            // the rules it was framed under.
            game: peck_session::Game::from_recorded_rules(
                peck_session::Rules {
                    seats: 8,
                    bots: 8,
                    twists: peck_session::Twists::STANDARD,
                    ..Default::default()
                },
                331,
                peck_session::WEAPONS_VERSION - 1,
            )?,
        };
        // The first bot tick resolves the jockey, silks and breed. Showing
        // the spawn state for one frame made the lead change costume on air.
        demo.step()?;
        Ok(Self(demo))
    }

    /// Keep the skip and reduced-motion paths on the same clock.
    pub fn step(&mut self) -> peck_session::Result<bool> {
        self.0.step()?;
        Ok(self.0.game.tick_no >= OPENING_END)
    }

    pub fn frame(&self) -> Option<Snapshot> {
        let game = &self.0.game;
        let id = if game.tick_no < OPENING_CUT {
            1007
        } else {
            1008
        };
        game.broadcast_frame(id)
            .filter(|s| s.own.hp > 0)
            .or_else(|| self.0.frame())
    }
}

/// Track the sprint from beside the rider, then cut to the opposite bank.
/// World-space arcs let the rider aim without whipping the camera around.
fn opening_arm(tick: u32) -> Vec3 {
    let (t, start, end) = if tick < OPENING_CUT {
        (
            tick as f32 / (OPENING_CUT - 1) as f32,
            Vec3::new(322., 5.6, 0.34),
            Vec3::new(315., 5.35, 0.12),
        )
    } else {
        (
            (tick - OPENING_CUT) as f32 / (OPENING_END - OPENING_CUT - 1) as f32,
            Vec3::new(140., 5.8, 0.6),
            Vec3::new(120., 6.4, 1.95),
        )
    };
    let t = t.min(1.);
    let [azimuth, radius, height] = start.lerp(end, t * (2. - t)).to_array();
    let (x, z) = azimuth.to_radians().sin_cos();
    Vec3::new(x * radius, height, z * radius)
}

fn opening_camera(s: &Snapshot) -> (Vec3, Vec3, f32) {
    opening_view(s).0
}

pub(crate) fn opening_title_visible(s: &Snapshot) -> bool {
    s.tick < OPENING_CUT && opening_view(s).1
}

fn opening_view(s: &Snapshot) -> ((Vec3, Vec3, f32), bool) {
    let focus = s.own.pos + Vec3::Y * 1.22;
    let forward = Input {
        yaw: s.own.yaw,
        ..Default::default()
    }
    .direction();
    let offset = opening_arm(s.tick);
    let map = s.arena.map;
    let face = s.own.pos + Vec3::Y * 2.25;
    let beak = focus + forward * 0.9;
    let lead = focus + forward * 2.8;
    let target = focus + forward * 0.31;
    // Test the visible strip in front of the bird as well as the rider. A clear
    // ray to the saddle alone can put a pylon across the beak or title shot.
    let safe = |eye| {
        [focus, target, face, beak]
            .into_iter()
            .all(|at| !map.occluded(eye, at))
    };
    let open = |eye| !map.occluded(eye, lead) && !map.occluded(beak, lead);
    let mut alternative = None;
    for arm in [
        offset,
        offset + Vec3::Y * 1.4,
        Vec3::new(-offset.x, 2.1, offset.z),
        Vec3::new(offset.z, 2.9, -offset.x),
    ] {
        if map.trace(focus, arm, 0.14, 0.28).is_some() || !safe(focus + arm) {
            continue;
        }
        let eye = focus + arm;
        let fov = if s.tick < OPENING_CUT { 38. } else { 45. };
        let view = (graphics(eye), graphics(target), fov);
        if open(eye) {
            return (view, true);
        }
        alternative.get_or_insert(view);
    }
    (
        alternative.unwrap_or_else(|| camera_arm(s, focus, offset, 47.)),
        false,
    )
}

/// The air over an arena, for the course shader: how strongly heat shimmers
/// off the salt, gentler and slower for a player who asks for calm, or
/// below zero for a dusk.
fn venue_air(map: ArenaId, calm: &crate::ui::Accessibility) -> f32 {
    match map {
        ArenaId::Serpent if calm.reduce_motion || calm.reduce_flashes => 0.25,
        ArenaId::Serpent => 1.,
        ArenaId::Cinder => -1.,
        ArenaId::Flyover => -1.,
        ArenaId::Mesa if calm.reduce_motion || calm.reduce_flashes => 0.25,
        ArenaId::Mesa => 1.,
        _ => 0.,
    }
}

/// Widen the establishing shots and raise the camera to retain the viewing angle.
/// Where the menu looks at an arena built for speed from: high enough to
/// show the whole of it.
pub(crate) fn speed_arena_overview(map: ArenaId) -> (Vec3, Vec3) {
    match map {
        ArenaId::Serpent => (Vec3::new(125., 130., 215.), Vec3::new(0., 0., 22.)),
        ArenaId::Quarry => (Vec3::new(105., 120., 190.), Vec3::new(0., 0., 16.)),
        ArenaId::Polder => (Vec3::new(125., 135., 210.), Vec3::new(0., 0., 24.)),
        ArenaId::Cinder => (Vec3::new(95., 150., 185.), Vec3::new(0., 0., 12.)),
        ArenaId::CoopOval => (Vec3::new(110., 120., 200.), Vec3::new(0., 0., 10.)),
        ArenaId::Glacier => (Vec3::new(95., 110., -200.), Vec3::new(0., 6., 20.)),
        ArenaId::Flyover => (Vec3::new(125., 120., 200.), Vec3::new(0., 4., 0.)),
        ArenaId::Mesa => (Vec3::new(130., 140., 215.), Vec3::new(0., 4., 0.)),
        _ => (Vec3::new(140., 150., 235.), Vec3::new(0., 0., 28.)),
    }
}

fn overview_eye(map: ArenaId, eye: Vec3) -> Vec3 {
    let scale = map.scale_xz(Vec3::ONE);
    eye * scale.with_y(scale.x)
}

// A slight angle to the straight brings the lane paint towards Ride
// without putting a stripe through the bill or the rider's eyes.
const HOME_ANGLE: f32 = 0.26;
const HOME_SWAY: f32 = 0.26;

pub(super) fn stage_home(frame: Snapshot) -> Snapshot {
    let rider = (1, frame.own.livery);
    let yaw = -6200 + (HOME_ANGLE * 10430.378).round() as i16;
    idle_rider(frame, rider, Vec3::new(52.4, 0., 30.), yaw)
}

fn home_camera(s: &Snapshot, aspect: f32, left_card: f32, sway: f32) -> ((Vec3, Vec3, f32), f32) {
    let (left, right) = crate::ui::home_backdrop_gap(left_card);
    let width = ((right - left) * aspect).max(0.1);
    // Hold the pitch as the gap narrows so the crowd stays above the crest.
    // Fit the bill and tail at the saddle plane, backing up only on tall windows.
    let half_span = 1.04;
    let distance = (half_span / width).max(4.45);
    let focus = s.own.pos + Vec3::Y * 1.31;
    let (sin, cos) = HOME_ANGLE.sin_cos();
    let offset = Vec3::new(-distance * cos, distance * 0.275, distance * sin + sway);
    let (eye, target, _) = camera_arm(s, focus, offset, 40.);
    let slope = half_span / (eye.distance(target) * width);
    let fov = (2. * slope.atan().to_degrees()).clamp(40., 105.);
    // Leave a little more room ahead of the bill, towards Ride.
    let pan = left + right - 1. + 0.04 * (right - left);
    ((eye, target, fov), pan)
}

/// Frame the rider on the right of Game options. On tall windows widen the
/// lens just enough to keep both the bill and the tail clear of the panel.
fn quality_camera(s: &Snapshot, aspect: f32, panel: f32) -> (Vec3, Vec3, f32) {
    let focus = s.own.pos + Vec3::Y * 1.37;
    let offset = Vec3::new(-4.32, 0.97, 1.25);
    let width = ((1. - panel) * aspect).max(0.1);
    let slope = 1.24 / (offset.length() * width);
    let fov = (2. * slope.atan().to_degrees()).clamp(39., 112.);
    camera_arm(s, focus, offset, fov)
}

fn quiet_opening(s: &Snapshot, rider: (u64, u64)) -> Snapshot {
    idle_rider(s.clone(), rider, Vec3::new(51., 0., 35.), -24576)
}

fn idle_rider(mut frame: Snapshot, (id, livery): (u64, u64), spot: Vec3, yaw: i16) -> Snapshot {
    let map = frame.arena.map;
    frame.id = id;
    frame.own.pos = course_surface(map, map.scale_xz(spot));
    frame.own.vel = Vec3::ZERO;
    frame.own.yaw = yaw;
    frame.own.pitch = 0;
    frame.own.livery = livery;
    frame.own.hp = 100;
    frame.own.dead = 0;
    frame.own.shot = 0;
    frame.own.hurt_tick = 0;
    frame.own.grounded = true;
    frame.own.crouched = false;
    frame.own.kit.foot_ticks = 0;
    frame.own.kit.charge = 0;
    frame.arena.objects.clear();
    let mut rider = peck_session::Remote::from_rider(frame.id, frame.own, frame.tick);
    rider.end = rider.xyz;
    rider.motion = peck_session::RideMotion::new(false, true, false);
    rider.weapon = Weapon::Peck;
    rider.held = Weapon::Peck;
    frame.others.clear();
    frame.others.push(rider);
    frame
}

fn quiet_opening_camera(s: &Snapshot) -> (Vec3, Vec3, f32) {
    camera_arm(
        s,
        s.own.pos + Vec3::new(0., 1.21, -0.42),
        Vec3::new(-5.4, 0.82, 0.8),
        44.,
    )
}
#[derive(Clone, Copy)]
struct FallenShot {
    rider: u64,
    map: ArenaId,
    hurt_tick: u32,
    eye: Vec3,
}

/// The three points that tell the camera where the fallen jockey is: feet, torso and head.
fn fallen_points(j: &ragdoll::Joints) -> [Vec3; 3] {
    [
        j[ragdoll::ANKLE[0]].midpoint(j[ragdoll::ANKLE[1]]),
        j[ragdoll::PELVIS],
        j[ragdoll::CROWN],
    ]
}

/// The kill records this client holds, live or replayed, for telling how each rider fell.
pub fn note_kills(records: &[peck_session::KillRecord]) {
    impact::note_kills(records);
}

/// The death camera. The eye is chosen once per knockout and then holds. The aim follows
/// the tumble through a window of the whole pre-computed fall, so the picture glides rather
/// than lurching with every bounce. With Reduced camera motion the aim and the lens hold
/// still too, wide enough for the entire fall.
fn fallen_camera(
    s: &Snapshot,
    shot: &mut Option<FallenShot>,
    reduce_motion: bool,
) -> (Vec3, Vec3, f32) {
    let body = peck_session::Remote::from_rider(s.id, s.own, s.tick);
    let fall = impact::fall(s.arena.map, s, &body);
    let eye = match *shot {
        Some(last)
            if last.rider == s.id
                && last.map == s.arena.map
                && last.hurt_tick == s.own.hurt_tick =>
        {
            last.eye
        }
        _ => {
            let eye = choose_fallen_eye(s, body, &fall);
            *shot = Some(FallenShot {
                rider: s.id,
                map: s.arena.map,
                hurt_tick: s.own.hurt_tick,
                eye,
            });
            eye
        }
    };
    if reduce_motion {
        // One steady frame: back the eye away along its own sightline until the whole fall
        // fits, then open the lens just far enough to hold it.
        let points: Vec<Vec3> = (0..ragdoll::FRAMES)
            .step_by(4)
            .flat_map(|age| *fall.joints(age as u8))
            .collect();
        let (low, high) = points.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), p| (lo.min(*p), hi.max(*p)),
        );
        let target = (low + high) * 0.5;
        let radius = points.iter().map(|p| p.distance(target)).fold(0., f32::max);
        let away = (eye - target).normalize_or_zero();
        let wanted = ((radius + 0.7) / 0.62).max(eye.distance(target));
        let (eye, _, _) = camera_arm(s, graphics(target), graphics(away * wanted), 47.);
        let to = (target - eye).normalize_or_zero();
        let widest = points
            .iter()
            .map(|p| to.dot((*p - eye).normalize_or_zero()).clamp(-1., 1.).acos())
            .fold(0., f32::max);
        let fov = (2. * (widest + 0.10)).to_degrees().clamp(40., 84.);
        return (eye, target, fov);
    }
    let age = usize::from(body.hurt_age.min(119));
    let (from, to) = (age.saturating_sub(8), (age + 8).min(ragdoll::FRAMES - 1));
    let target = (from..=to).map(|a| fall.focus(a as u8)).sum::<Vec3>() / (to - from + 1) as f32;
    let distance = eye.distance(target);
    // Keep both the airborne jockey and the distant landing readable from this fixed position.
    let half_angle =
        (47_f32.to_radians() * 0.5).tan() * (distance.clamp(3., 5.4) / distance.max(0.1)).max(0.35);
    (eye, target, (2. * half_angle.atan()).to_degrees().min(80.))
}

/// The rider who unseated the viewer, if the snapshot still carries them.
pub fn killer(s: &Snapshot) -> Option<&peck_session::Remote> {
    let id = s.eliminated_by.filter(|&id| id != s.id)?;
    s.others.iter().find(|r| r.id == id)
}

/// Once the fall has played out, turn the fixed death camera to the killer so the
/// player sees who got them and from where. The eye stays put.
fn face_killer(s: &Snapshot, (eye, target, fov): (Vec3, Vec3, f32)) -> (Vec3, Vec3, f32) {
    let Some(rival) = killer(s) else {
        return (eye, target, fov);
    };
    let age = f32::from(peck_session::Remote::from_rider(s.id, s.own, s.tick).hurt_age);
    let t = ((age - 50.) / 30.).clamp(0., 1.);
    let turn = t * t * (3. - 2. * t);
    if turn == 0. {
        return (eye, target, fov);
    }
    let rival = graphics(peck_session::unpack(rival.xyz) + glam::Vec3::Y * 1.6);
    // Swing the look direction, not the look-at point, so a far killer doesn't drag the
    // ragdoll framing through the ground.
    let from = (target - eye).normalize_or_zero();
    let to = (rival - eye).normalize_or_zero();
    let look = from.lerp(to, turn).normalize_or(from);
    (eye, eye + look * eye.distance(target).max(1.), fov)
}

fn choose_fallen_eye(s: &Snapshot, body: peck_session::Remote, fall: &impact::FallPath) -> Vec3 {
    let first = graphics(fall.focus(0));
    let end = graphics(fall.focus(ragdoll::FRAMES as u8 - 1));
    // The long throws are framed from the middle of the flight, in profile.
    let travel = (end - first).with_y(0.);
    let forward = travel
        .try_normalize()
        .unwrap_or_else(|| graphics(fall.trajectory().blow.dir));
    let yaw = Input {
        yaw: body.yaw,
        ..Default::default()
    }
    .yaw_rad();
    let facing = Vec3::new(yaw.sin(), 0., yaw.cos());
    let preferred = Vec3::new(facing.z, 0., -facing.x) * -f32::from(body.hurt_side);
    let side = Vec3::Y.cross(forward) * Vec3::Y.cross(forward).dot(preferred).signum();
    let anchor = first.lerp(end, 0.5);
    // Pull back and rise above a long fall to keep the rider and the arena in the opening shot.
    let drop = (first.y - anchor.y - 1.8).max(0.);
    let pullback = 1. + drop * 0.09 + travel.length() * 0.11;
    let high_drop = (drop - 3.).max(0.);
    let offset = (side * 3. + forward * 1.2) * pullback + Vec3::Y * (2.2 + drop * 0.52 + high_drop);
    // The body can roll end-on between a clear takeoff and landing. Sample the whole
    // tumble before committing to one camera.
    let references = (0..ragdoll::FRAMES as u8).step_by(6).map(|age| {
        let points = fallen_points(fall.joints(age)).map(graphics);
        // A loose bird loses six percent of its horizontal speed per tick.
        let ticks = i32::from(age.saturating_sub(body.hurt_age));
        let coast_seconds = 0.94 * (1. - 0.94_f32.powi(ticks)) / (60. * 0.06);
        (points, coast_seconds)
    });
    let references: Vec<_> = references.collect();
    let rays = references.len() * 3;
    let birds = s
        .arena
        .objects
        .iter()
        .filter(|o| o.kind.is_bird())
        .map(|o| {
            // A loose mount coasts after ejection. A short motion estimate keeps a
            // bird crossing the foreground from immediately masking the fallen rider.
            let velocity = Vec3::from_array(o.velocity.map(f32::from)).with_y(0.);
            let yaw = f32::from(o.yaw) * std::f32::consts::PI / 32768.;
            let shape = glam::Mat3::from_diagonal(Vec3::new(0.68, 0.78, 0.88).recip())
                * glam::Mat3::from_rotation_y(-yaw);
            (unpack(o.xyz) + Vec3::Y * 1.2, shape, velocity)
        });
    let riders = s
        .others
        .iter()
        .filter(|r| r.id != s.id && r.hp > 0)
        .map(|r| {
            let radii = if r.mounted {
                Vec3::new(0.94, 1.44, 0.94)
            } else {
                Vec3::new(0.42, 0.83, 0.42)
            };
            (
                r.position() + Vec3::Y * radii.y,
                glam::Mat3::from_diagonal(radii.recip()),
                Vec3::ZERO,
            )
        });
    let actors: Vec<_> = birds.chain(riders).collect();
    let score = |eye| {
        // Leave room for the upright rider to fall past the camera.
        let start = first;
        let travel = end - start;
        let eye_sim = graphics(eye);
        let t = ((eye_sim - start).dot(travel) / travel.length_squared().max(0.001)).clamp(0., 1.);
        let room = eye_sim.distance(start + travel * t);
        let mut terrain_clear = 0;
        let mut actor_clear = 0;
        for (points, coast) in &references {
            for &at in points {
                if s.arena.map.occluded(eye_sim, at) {
                    continue;
                }
                terrain_clear += 1;
                let obscured = actors.iter().any(|(centre, shape, velocity)| {
                    let ray = *shape * (at - eye_sim);
                    let inv_length = ray.length_squared().max(0.0001).recip();
                    let blocked = |from: Vec3| {
                        let nearest = (-from.dot(ray) * inv_length).clamp(0., 1.);
                        (from + ray * nearest).length_squared() < 1.
                    };
                    let from = *shape * (eye_sim - *centre);
                    // Contact with a wall or another rider can stop the bird early.
                    blocked(from)
                        || (*velocity != Vec3::ZERO
                            && blocked(from - *shape * (*velocity * *coast)))
                });
                if !obscured {
                    actor_clear += 1;
                }
            }
        }
        // Measure the head-to-ankle span perpendicular to the sightline. Once
        // the silhouette is broad enough, keep the preferred broadcast angle.
        let profile = references
            .iter()
            .map(|&([foot, torso, head], _)| {
                let view = (torso - eye_sim).normalize_or_zero();
                ((head - foot).cross(view).length() * 100.).min(90.) as u32
            })
            .min()
            .unwrap_or(0);
        let above = high_drop == 0. || eye.y > start.y;
        (terrain_clear, room >= 1.8, actor_clear, above, profile)
    };
    let (mut eye, _, fov) = camera_arm(s, anchor, offset, 47.);
    let mut visible = score(eye);
    let horizontal = offset.with_y(0.).length();
    for other in [
        Vec3::new(-offset.x, offset.y, -offset.z),
        Vec3::new(offset.z, offset.y, -offset.x),
        Vec3::new(-offset.z, offset.y, offset.x),
        Vec3::Y * (4.4 + high_drop) + forward * 0.35,
        forward * horizontal + Vec3::Y * offset.y,
        -forward * horizontal + Vec3::Y * offset.y,
        side * horizontal + Vec3::Y * offset.y,
        -side * horizontal + Vec3::Y * offset.y,
    ] {
        if visible == (rays, true, rays, true, 90) {
            break;
        }
        let (candidate, _, _) = camera_arm(s, anchor, other, fov);
        let n = score(candidate);
        if n > visible {
            eye = candidate;
            visible = n;
        }
    }
    eye
}
fn finish_camera(s: &Snapshot, aspect: f32) -> (Vec3, Vec3, f32) {
    let yaw = Input {
        yaw: s.own.yaw,
        ..Default::default()
    }
    .yaw_rad();
    let forward = Vec3::new(yaw.sin(), 0., yaw.cos());
    let side = Vec3::new(yaw.cos(), 0., -yaw.sin());
    let mounted = s.own.kit.foot_ticks == 0;
    let height = if !mounted {
        0.91
    } else if s.own.crouched {
        0.77
    } else {
        1.32
    };
    let focus = s.own.pos + Vec3::Y * height;

    let offset = (forward * 3.6 + side * 3.3 + Vec3::Y * 0.94) * if mounted { 1. } else { 0.78 };
    let fov = if s.own.crouched { 51. } else { 44. };
    let minimum = if mounted { 3.6 } else { 2.65 };
    let (mut eye, subject, _) = camera_arm(s, focus, offset, fov);
    // Near a wall, try the far side of the jockey before settling for a tight shot.
    for alternate in [
        Vec3::new(-offset.x, offset.y, -offset.z),
        Vec3::new(-offset.z, offset.y, offset.x),
    ] {
        if eye.distance_squared(subject) >= minimum * minimum {
            break;
        }
        let (candidate, _, _) = camera_arm(s, focus, alternate, fov);
        if candidate.distance_squared(subject) > eye.distance_squared(subject) {
            eye = candidate;
        }
    }
    let distance = eye.distance(subject);
    // Hold the vertical framing if all camera positions are close to cover.
    let half_angle = (fov.to_radians() * 0.5).tan() * (minimum / distance.max(0.1)).max(1.);
    let fov = (2. * half_angle.atan()).to_degrees().min(75.);
    let right = (subject - eye).cross(Vec3::Y).normalize_or_zero();
    let half_width = distance * (fov.to_radians() * 0.5).tan() * aspect;
    (eye, subject - right * half_width * 0.14, fov)
}
fn chase_camera(s: &Snapshot) -> (Vec3, Vec3, f32) {
    let yaw = f32::from(s.own.yaw) / 10430.378;
    let bearing = s
        .own
        .vel
        .with_y(0.)
        .try_normalize()
        .filter(|_| s.own.speed() > 2.)
        .unwrap_or_else(|| Vec3::new(yaw.sin(), 0., yaw.cos()));
    let focus = s.own.pos + Vec3::Y * if s.own.kit.foot_ticks > 0 { 0.95 } else { 1.38 };
    let arm = -bearing * 5.9 + bearing.cross(Vec3::Y) * 2.4 + Vec3::Y * 1.85;
    camera_arm(s, focus, arm, 53.)
}
fn ride_chase(s: &Snapshot, aim: Input, wide: bool) -> (Vec3, Vec3) {
    let eye = s.own.eye();
    let dir = aim.direction();
    let side = Vec3::new(aim.yaw_rad().cos(), 0., -aim.yaw_rad().sin());
    let (back, shoulder, up) = if wide {
        (6.7, 1.85, 1.95)
    } else {
        (3.85, 1.05, 0.82)
    };
    let offset = -dir * back + side * shoulder + Vec3::Y * up;
    let fraction = s
        .arena
        .map
        .trace(eye, offset, 0.20, 0.30)
        .map_or(1., |(t, _)| (t - 0.045).max(0.));
    (graphics(eye + offset * fraction), graphics(eye + dir * 9.))
}
/// How far (m) a camera must stay from the rider's eye to keep the lens out
/// of the rider model.
fn body_clearance(on_foot: bool) -> f32 {
    if on_foot { 0.90 } else { 1.12 }
}

/// The extra distance (m) a camera must clear to change how the own rider is
/// drawn, so a camera hovering at the edge doesn't flicker between the two.
const OWN_BODY_SWITCH: f32 = 0.2;

/// Whether a first-person camera `away` metres from the rider's eye has left
/// it, so the own rider is drawn whole, head included, as rivals see them,
/// rather than as the first-person rig (bird from the saddle, sleeves and
/// gloves) that only reads right from the eye. Below `clear` the rig follows
/// the camera; it takes [`OWN_BODY_SWITCH`] more to switch to the whole
/// rider, and dropping back under `clear` to switch back.
pub(crate) fn own_rider_whole(away: f32, clear: f32, was_whole: bool) -> bool {
    let margin = if was_whole { 0. } else { OWN_BODY_SWITCH };
    away >= clear + margin
}

#[derive(Default)]
struct ChaseArm {
    previous: Option<(f32, f32, u32, bool)>,
    first_person: bool,
}

impl ChaseArm {
    /// Pull in immediately at a wall, then ease back out along the current
    /// clear sightline. Mouse look and the aiming point follow input directly.
    fn extend(&mut self, room: f32, clock: f32, spawn: u32, wide: bool) -> f32 {
        let distance = match self.previous {
            Some((prior, time, life, was_wide))
                if spawn == life && wide == was_wide && (0.0..0.5).contains(&(clock - time)) =>
            {
                let blend = 1. - (-9. * (clock - time)).exp();
                room.min(prior + (room - prior) * blend)
            }
            _ => {
                self.first_person = false;
                room
            }
        };
        self.previous = Some((distance, clock, spawn, wide));
        distance
    }

    fn pose(&mut self, s: &Snapshot, aim: Input, wide: bool, clock: f32) -> Option<(Vec3, Vec3)> {
        let (allowed, target) = ride_chase(s, aim, wide);
        let pivot = graphics(s.own.eye());
        let offset = allowed - pivot;
        let distance = self.extend(offset.length(), clock, s.own.spawn_tick, wide);
        let minimum = body_clearance(s.own.kit.foot_ticks > 0);
        // Keep the lens out of the rider model. Require more clearance to
        // return to chase so a skim along a wall doesn't flicker between views.
        let reopen = if self.first_person { 0.35 } else { 0. };
        self.first_person = distance < minimum + reopen;
        (!self.first_person).then(|| (pivot + offset.normalize_or_zero() * distance, target))
    }
}

fn camera_arm(s: &Snapshot, focus: Vec3, offset: Vec3, fov: f32) -> (Vec3, Vec3, f32) {
    let room = |d| {
        s.arena
            .map
            .trace(focus, d, 0.14, 0.28)
            .map_or(1., |(t, _)| (t - 0.045).max(0.))
    };
    let mut arm = offset * room(offset);
    if arm.length_squared() < 2.5 * 2.5 {
        for d in [
            Vec3::new(-offset.x, offset.y, offset.z),
            Vec3::new(offset.z, 2.4, -offset.x),
            Vec3::Y * 5. + Vec3::Z * 0.4,
        ] {
            let candidate = d * room(d);
            if candidate.length_squared() > arm.length_squared() {
                arm = candidate;
            }
        }
    }
    (graphics(focus + arm), graphics(focus), fov)
}
struct MapMesh {
    groups: [wgpu::BindGroup; 2],
    world: wgpu::Buffer,
    /// The arena mesh inside `arena` and `legacy_arena`, and what lower tiers leave out.
    course: std::ops::Range<u32>,
    detail: Detail,
    arena: std::ops::Range<u32>,
    legacy_arena: std::ops::Range<u32>,
    paddock: std::ops::Range<u32>,
}
struct Footprint {
    point: Vec3,
    back: Vec3,
    birth: f32,
    side: f32,
}
#[derive(Clone, Copy, Default)]
pub struct Viewpoint {
    pub position: Vec3,
    pub yaw: i16,
}

impl Viewpoint {
    pub(super) fn from_camera(eye: Vec3, focus: Vec3) -> Self {
        let forward = graphics(focus - eye);
        Self {
            position: graphics(eye),
            yaw: (forward.x.atan2(forward.z) * (32768. / std::f32::consts::PI)).round() as i32
                as i16,
        }
    }
}

#[derive(Default)]
pub enum ShotPoseSource {
    #[default]
    Recorded,
    Local(Option<(Weapon, f32)>),
}

impl ShotPoseSource {
    fn at(&self, frame: &Snapshot, clock: f32) -> Option<(Weapon, f32)> {
        match *self {
            Self::Recorded => (frame.own.shot > 0).then_some((
                frame.own.kit.last_weapon,
                frame.tick.saturating_sub(frame.own.shot) as f32,
            )),
            Self::Local(shot) => shot
                .filter(|_| frame.own.hp > 0)
                .map(|(weapon, fired)| (weapon, (clock - fired).max(0.) * peck_session::HZ as f32)),
        }
    }
}

/// Smooths the camera from the rider's eyes on foot into the saddle when
/// they get back on, instead of cutting to the bird's position.
#[derive(Default, Clone, Copy)]
pub struct MountBlend {
    /// The rider and whether they were on foot last frame.
    last: Option<(u64, bool)>,
    last_eye: Vec3,
    /// Where the eyes were and when the blend began.
    from: Option<(Vec3, f32)>,
}
/// How long the camera takes to settle into the saddle, in seconds.
const MOUNT_BLEND: f32 = 0.32;
impl MountBlend {
    /// The eye to use this frame, given where the rules put it.
    pub fn eye(&mut self, id: u64, on_foot: bool, alive: bool, eye: Vec3, clock: f32) -> Vec3 {
        if self.last == Some((id, true)) && !on_foot && alive {
            self.from = Some((self.last_eye, clock));
        } else if self.last.is_none_or(|(last, _)| last != id) || !alive {
            self.from = None;
        }
        self.last = Some((id, on_foot));
        let blended = match self.from {
            Some((from, start)) if (0. ..MOUNT_BLEND).contains(&(clock - start)) => {
                let t = (clock - start) / MOUNT_BLEND;
                let k = t * t * (3. - 2. * t);
                // A small hop up and over into the saddle.
                from.lerp(eye, k) + Vec3::Y * 0.22 * (std::f32::consts::PI * t).sin()
            }
            _ => {
                self.from = None;
                eye
            }
        };
        self.last_eye = blended;
        blended
    }
}

/// A loose bird near its rider on foot turns to face the way the rider faces,
/// so they mount it without the view swinging round. Drawing only: the
/// rules keep the bird's own heading.
fn facing_rider(s: &Snapshot, at: peck_session::Vec3, yaw: f32) -> f32 {
    if s.own.kit.foot_ticks == 0 || s.own.hp <= 0 {
        return yaw;
    }
    let distance = (at - s.own.pos).with_y(0.).length();
    let k = ((3.2 - distance) / 2.).clamp(0., 1.);
    if k == 0. {
        return yaw;
    }
    let rider = f32::from(s.own.yaw) / 10430.378;
    let turn = (rider - yaw + std::f32::consts::PI).rem_euclid(std::f32::consts::TAU)
        - std::f32::consts::PI;
    yaw + turn * k * k * (3. - 2. * k)
}

/// The parts of the scene that belong to one camera. Split-screen keeps one
/// per extra player and swaps it in around that player's prepare.
#[derive(Default)]
pub struct ViewState {
    shot_pose: ShotPoseSource,
    jockey_grip: crate::gait::JockeyGrip,
    chase_arm: ChaseArm,
    fallen_shot: Option<FallenShot>,
    target_markers: Vec<crate::rival_marker::TargetMarker>,
    /// Each LAN guest's frames keep their own clock, so their leans do too.
    leans: std::collections::BTreeMap<u64, lean::Lean>,
    camera_roll: lean::CameraRoll,
    matrix: Mat4,
    viewpoint: Viewpoint,
    first_person: bool,
    own_whole: bool,
    mount_blend: MountBlend,
    travel_line: saddle_pose::TravelLine,
}

impl ViewState {
    /// This camera's view-projection, as last prepared: for a couch guest's
    /// HUD to place marks on its own view.
    pub fn matrix(&self) -> Mat4 {
        self.matrix
    }
    /// Where this camera last looked from.
    pub fn viewpoint(&self) -> Viewpoint {
        self.viewpoint
    }
}

/// Anisotropic filtering for the repeating arena textures by graphics tier:
/// High 16, Medium 8, Low 4, Ultra low 1. A custom mix follows its texture
/// detail.
pub fn anisotropy(settings: &crate::ui::Settings) -> u16 {
    if crate::composite::bloom::ultra_low(settings) {
        1
    } else {
        [4, 8, 16][usize::from(settings.texture.min(2))]
    }
}

pub struct Scene {
    training_gates: [Vec<Vertex>; GATES.len()],
    pub show_course_gates: bool,
    pub pace_marker: Option<crate::practice_pace::Marker>,
    pub shot_pose: ShotPoseSource,
    boards: marshal_board::Boards,
    show_boards: bool,
    footprints: Vec<Footprint>,
    chase_arm: ChaseArm,
    fallen_shot: Option<FallenShot>,
    opening_rider: Option<(u64, u64)>,
    pub strides: crate::gait::Strides,
    jockey_grip: crate::gait::JockeyGrip,
    wings: std::collections::BTreeMap<u64, crate::gait::Wings>,
    leans: std::collections::BTreeMap<u64, lean::Lean>,
    /// How far the riding camera rolls with its rider's lean.
    camera_roll: lean::CameraRoll,
    faceoffs: crate::gait::Faceoffs,
    travel_faceoffs: crate::gait::Faceoffs,
    maps: Vec<MapMesh>,
    map: ArenaId,
    /// The arena whose shadows are in the shared sun atlas.
    sun: track_shadow::Sunlight,
    sunlit: Option<ArenaId>,
    /// Detail tier: 0 Ultra low, 1 Low, 2 Medium and up.
    tier: u8,
    device: wgpu::Device,
    legacy_springs: bool,
    reactions: std::collections::BTreeMap<u64, Reaction>,
    /// The slipstream's air from the saddle, 0 to 1, and the clock it was
    /// last eased at.
    draft_air: (f32, f32),
    /// Per-rider pose state: stride, blends, hit flinch and the last drawn body.
    jockeys: std::collections::BTreeMap<u64, crate::equipment::anim::State>,
    pipelines: [wgpu::RenderPipeline; 2],
    cast_riders: bool,
    uniform: wgpu::Buffer,
    paddock: bool,
    dynamic: wgpu::Buffer,
    dyn_count: u32,
    fx_end: u32,
    fx_pipe: wgpu::RenderPipeline,
    fx_group: wgpu::BindGroup,
    fx: combat_fx::Effects,
    chars: CharacterRenderer,
    mounts: Vec<Mount>,
    gear: crate::equipment::Equipment,
    /// The gorges' coyotes, feds and prospectors.
    npcs: gorge_npcs::Npcs,

    pub target_markers: Vec<crate::rival_marker::TargetMarker>,
    pub matrix: Mat4,
    pub viewpoint: Viewpoint,
    pub first_person: bool,
    /// A first-person camera has left the eye (a wall lean) far enough that
    /// the own rider is drawn whole.
    own_whole: bool,
    mount_blend: MountBlend,
    travel_line: saddle_pose::TravelLine,
    /// Menu framing from `ui::backdrop_pan`: Results shift or Home's negative card fraction.
    pub view_shift: f32,
    /// How strongly distant scenery is calmed behind riders in play: 1 normally,
    /// 0 for a comparison frame.
    pub backdrop_calm: f32,
    /// The Golden Goose's pops and runaway chicks (v71).
    goose: combat_fx::golden_goose::Memory,
}
impl Scene {
    /// An arena with the anisotropy that goes with its texture limit.
    pub fn new(
        d: &wgpu::Device,
        q: &wgpu::Queue,
        format: wgpu::TextureFormat,
        texture_limit: u32,
    ) -> Result<Self, String> {
        let anisotropy = match texture_limit {
            1024.. => 16,
            512.. => 8,
            _ => 4,
        };
        Self::with_anisotropy(d, q, format, texture_limit, anisotropy)
    }
    /// An arena whose repeating ground, wall and board textures are
    /// filtered with up to `anisotropy` samples (1 turns it off).
    pub fn with_anisotropy(
        d: &wgpu::Device,
        q: &wgpu::Queue,
        format: wgpu::TextureFormat,
        texture_limit: u32,
        anisotropy: u16,
    ) -> Result<Self, String> {
        let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("course paint"),
            source: wgpu::ShaderSource::Wgsl(include_str!("course.wgsl").into()),
        });
        let attributes =
            wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32,4=>Unorm8x4];
        let pipelines = [0., 1.].map(|cast| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some("stadium"),
                layout: None,
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[wgpu::VertexBufferLayout {
                        array_stride: std::mem::size_of::<Vertex>() as u64,
                        step_mode: wgpu::VertexStepMode::Vertex,
                        attributes: &attributes,
                    }],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some("fs"),
                    compilation_options: wgpu::PipelineCompilationOptions {
                        constants: &[("CAST_RIDERS", cast)],
                        ..Default::default()
                    },
                    targets: &[Some(format.into())],
                }),
                depth_stencil: Some(wgpu::DepthStencilState {
                    format: DEPTH,
                    depth_write_enabled: Some(true),
                    depth_compare: Some(DEPTH_TEST),
                    stencil: Default::default(),
                    bias: Default::default(),
                }),
                primitive: Default::default(),
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        });
        let uniform = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: ((80 + rider_shadow::FLOATS) * 4) as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fx_pipe = combat_fx::pipeline(d, &shader, format, &attributes);
        let fx_group = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("effects camera"),
            layout: &fx_pipe.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let surface = track_texture(
            d,
            q,
            include_bytes!("../../../assets/runtime/surface-grain.png"),
            texture_limit,
            "Crusted salt, clay and aggregate mips",
        )?;
        let stencils = track_texture(
            d,
            q,
            include_bytes!(concat!(env!("OUT_DIR"), "/marshal-boards.png")),
            texture_limit,
            "Marshal board lettering",
        )?;
        // The track, walls and boards are seen at a grazing angle from the
        // saddle: anisotropic filtering keeps them sharp along the view.
        // wgpu needs all three filters Linear for it, and an adapter without
        // anisotropic filtering gets 1 whatever is asked.
        let wrap = d.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            anisotropy_clamp: anisotropy.clamp(1, 16),
            ..Default::default()
        });
        let sun = track_shadow::Sunlight::new(d);
        let mut maps = Vec::new();
        for map in render_maps() {
            debug_assert_eq!(maps.len(), map as usize);
            // Share the course between both recordings' spring layouts in one draw.
            let mut v = Vec::new();
            if map == ArenaId::Coop {
                stadium::spring_overlay(&mut v, map, true);
            }
            let start = v.len() as u32;
            let (course, detail) = mesh(map)?;
            v.extend(course);
            let course = start..v.len() as u32;
            let legacy_arena = 0..v.len() as u32;
            if matches!(map, ArenaId::Coop | ArenaId::CoopXl) {
                stadium::spring_overlay(&mut v, map, false);
            }
            let arena = start..v.len() as u32;
            if map == ArenaId::Coop {
                stadium::paddock(&mut v);
            }
            let paddock = arena.end..v.len() as u32;
            let world = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("arena"),
                contents: bytemuck::cast_slice(&v),
                usage: wgpu::BufferUsages::VERTEX,
            });
            // Send each arena's upload on its own, so the staging copies of all three never
            // sit in host memory together.
            q.submit([]);
            let (sun_atlas, sun_sampler) = (&sun.depth, &sun.sampler);
            let groups = pipelines.each_ref().map(|pipe| {
                d.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("Track materials"),
                    layout: &pipe.get_bind_group_layout(0),
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 5,
                            resource: wgpu::BindingResource::TextureView(&stencils),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(&surface),
                        },
                        wgpu::BindGroupEntry {
                            binding: 4,
                            resource: wgpu::BindingResource::Sampler(&wrap),
                        },
                        wgpu::BindGroupEntry {
                            binding: 0,
                            resource: uniform.as_entire_binding(),
                        },
                        wgpu::BindGroupEntry {
                            binding: 1,
                            resource: wgpu::BindingResource::TextureView(sun_atlas),
                        },
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::Sampler(sun_sampler),
                        },
                    ],
                })
            });
            maps.push(MapMesh {
                groups,
                world,
                course,
                detail,
                arena,
                legacy_arena,
                paddock,
            });
        }
        let dynamic = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 1 << 22,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut chars = CharacterRenderer::with_capacity(d, q, format, DEPTH, 1, 256);
        // The scene uses reversed depth (see `DEPTH_TEST`); the characters share its buffer.
        chars.set_reversed_depth(true);
        chars.ensure_samples(d, 1);
        let mut mounts = Vec::new();
        for (i, (_, bytes)) in BIRDS.into_iter().chain(LODS).enumerate() {
            let (mut asset, joints) = crate::assets::load_bird_rig(bytes, texture_limit)?;
            asset.assign_tint_slots(|s| match s {
                "back" | "chest" | "mantle" | "copper" => Some(0),
                "strap" => Some(1),
                _ => None,
            });
            let saddle = asset.node_index("anchor_saddle").ok_or("missing saddle")?;
            let mut saddle_basis = asset.node_transform(&asset.rest_pose(), saddle);
            saddle_basis.w_axis = glam::Vec4::W;
            let saddle_basis_inverse = saddle_basis.inverse();
            let bit = asset
                .node_rest_position("anchor_eyes")
                .ok_or("missing eye anchor")?
                + Vec3::new(0., -0.09, -0.12);
            let body_mask = asset.part_mask(&["Copper Kite plumage"]);
            let mut kit_masks = [[0; 3]; 3];
            kit_masks[0][0] = asset.part_mask(&["crown_plumes"]);
            for (slot, names) in [
                ["kit_cap", "kit_helmet"],
                ["kit_goggles", "kit_visor"],
                ["kit_scarf", "kit_kerchief"],
            ]
            .iter()
            .enumerate()
            {
                for (i, name) in names.iter().enumerate() {
                    let mask = asset.part_mask(&[name]);
                    if mask == 0 {
                        return Err(format!("Missing wardrobe part {name}"));
                    }
                    kit_masks[slot][i + 1] = mask;
                }
            }
            if body_mask == 0 {
                return Err("Missing bird body".into());
            }
            // The body and each kit piece load as assets of their own: see
            // `assets::split_parts` and `Mount::kit_draws`.
            // The rider camera always uses a full-detail bird, even at low settings.
            let (body, body_masks) =
                crate::assets::mount_body(&asset, body_mask, joints.filter(|_| i < BIRDS.len()));
            let handle = chars.load(d, q, &body);
            drop(body);
            let kit_handles = kit_masks.map(|masks| {
                masks.map(|mask| {
                    (mask != 0).then(|| chars.load(d, q, &crate::assets::split_parts(&asset, mask)))
                })
            });
            let eye_node = asset.node_index("anchor_eyes").ok_or("Missing eye joint")?;
            let eye_rest = asset.node_transform(&asset.rest_pose(), eye_node);
            let eye_rest_inverse = eye_rest.inverse();
            let saddle_view =
                SaddleView::new(asset.fit.transform_point3(eye_rest.w_axis.truncate()));
            let crown = |hat| {
                crate::rival_marker::CrownMesh::new(
                    &asset,
                    body_mask | hat | kit_masks[1][1] | kit_masks[1][2],
                )
            };
            mounts.push(Mount {
                head_bounds: [
                    crown(kit_masks[0][0])?,
                    crown(kit_masks[0][1])?,
                    crown(kit_masks[0][2])?,
                ],
                shadow: rider_shadow::Rig::new(&asset)?,
                toes: [
                    asset.node_index("toe_L").ok_or("missing left toe")?,
                    asset.node_index("toe_R").ok_or("missing right toe")?,
                ],
                body_masks,
                kit_masks,
                pupils: [
                    asset
                        .node_index("anchor_pupil_L")
                        .ok_or("missing left pupil")?,
                    asset
                        .node_index("anchor_pupil_R")
                        .ok_or("missing right pupil")?,
                ],
                eye_node,
                neck_base: asset.node_index("neck_1").ok_or("Missing neck joint")?,
                head: asset.node_index("head").ok_or("Missing head joint")?,
                eye_rest_inverse,
                saddle_view,
                clips: crate::gait::MountClips::new(&asset)?,
                bit,
                bounds: crate::equipment::SkinBounds::new(&asset),
                asset,
                saddle,
                saddle_basis_inverse,
                handle,
                kit_handles,
            });
        }
        let gear = crate::equipment::Equipment::load(d, q, &mut chars, texture_limit)?;
        let npcs = gorge_npcs::Npcs::load(d, q, &mut chars)?;
        Ok(Self {
            gear,
            npcs,
            mounts,
            reactions: Default::default(),
            draft_air: (0., 0.),
            jockeys: Default::default(),
            training_gates: std::array::from_fn(training_gate::mesh),
            show_course_gates: true,
            pace_marker: None,
            shot_pose: Default::default(),
            boards: marshal_board::Boards::new(d),
            show_boards: false,
            strides: Default::default(),
            wings: Default::default(),
            leans: Default::default(),
            camera_roll: Default::default(),
            faceoffs: Default::default(),
            travel_faceoffs: Default::default(),
            footprints: Vec::new(),
            chase_arm: Default::default(),
            jockey_grip: Default::default(),
            fallen_shot: None,
            opening_rider: None,
            pipelines,
            cast_riders: false,
            maps,
            map: ArenaId::Coop,
            sun,
            sunlit: None,
            tier: 2,
            device: d.clone(),
            legacy_springs: false,
            uniform,
            paddock: false,
            dynamic,
            dyn_count: 0,
            fx_end: 0,
            fx_pipe,
            fx_group,
            fx: Default::default(),
            chars,

            target_markers: Vec::new(),
            goose: Default::default(),
            matrix: Mat4::IDENTITY,
            viewpoint: Viewpoint::default(),
            first_person: false,
            own_whole: false,
            mount_blend: Default::default(),
            travel_line: Default::default(),
            view_shift: 0.,
            backdrop_calm: 1.,
        })
    }
    /// Exchange this scene's camera state with another player's.
    pub fn swap_view(&mut self, v: &mut ViewState) {
        use std::mem::swap;
        swap(&mut self.shot_pose, &mut v.shot_pose);
        swap(&mut self.jockey_grip, &mut v.jockey_grip);
        swap(&mut self.chase_arm, &mut v.chase_arm);
        swap(&mut self.fallen_shot, &mut v.fallen_shot);
        swap(&mut self.target_markers, &mut v.target_markers);
        swap(&mut self.leans, &mut v.leans);
        swap(&mut self.camera_roll, &mut v.camera_roll);
        swap(&mut self.matrix, &mut v.matrix);
        swap(&mut self.viewpoint, &mut v.viewpoint);
        swap(&mut self.first_person, &mut v.first_person);
        swap(&mut self.own_whole, &mut v.own_whole);
        swap(&mut self.mount_blend, &mut v.mount_blend);
        swap(&mut self.travel_line, &mut v.travel_line);
    }
    pub fn clear_motion_history(&mut self) {
        self.mount_blend = Default::default();
        self.travel_line = Default::default();
        self.reactions.clear();
        self.jockeys.clear();
        self.wings.clear();
        self.leans.clear();
        self.camera_roll = Default::default();
        self.faceoffs = Default::default();
        self.travel_faceoffs = Default::default();
        self.strides = Default::default();
        self.jockey_grip = Default::default();
        self.footprints.clear();
        self.fallen_shot = None;
        self.opening_rider = None;
        self.chase_arm = Default::default();
        self.own_whole = false;
    }
    pub fn prepare(
        &mut self,
        q: &wgpu::Queue,
        f: Option<&Snapshot>,
        size: (u32, u32),
        clock: f32,
        camera: Camera,
        settings: &crate::ui::Settings,
    ) {
        let reduce_motion = settings.accessibility.reduce_motion;
        // Home and the podium: riders standing for the camera.
        let showing = matches!(camera, Camera::Home | Camera::Podium { .. });
        let still_opening = matches!(camera, Camera::Opening) && reduce_motion;
        if !still_opening {
            self.opening_rider = None;
        }
        let staged = if still_opening {
            f.map(|s| {
                let rider = *self.opening_rider.get_or_insert((s.id, s.own.livery));
                quiet_opening(s, rider)
            })
        } else {
            None
        };
        let f = staged.as_ref().or(f);
        let mut view_shift = self.view_shift;
        self.legacy_springs = f.is_some_and(|s| s.version < 29);
        self.map = match camera {
            Camera::Preview(map) => map,
            _ => f.map_or(ArenaId::Coop, |s| s.arena.map),
        };
        if self.sunlit != Some(self.map) {
            let map = &self.maps[self.map as usize];
            // Skins and props that Low leaves out never cast shadows in any preset.
            let casters = map.arena.start..map.arena.end - map.detail.early;
            self.sun
                .bake(&self.device, q, self.map, &map.world, casters);
            self.sunlit = Some(self.map);
        }
        let chase = if let (Camera::RideChase(input, wide), Some(frame)) = (camera, f) {
            self.chase_arm.pose(frame, input, wide, clock)
        } else {
            self.chase_arm = Default::default();
            None
        };
        if !matches!(camera, Camera::Fallen) {
            self.fallen_shot = None;
        }
        let preview = matches!(camera, Camera::Preview(_));
        let (aim, cinematic) = match camera {
            Camera::Rider(aim) => (aim, false),
            Camera::RideChase(aim, _) => (Some(aim), chase.is_some()),
            Camera::Trackside
            | Camera::Home
            | Camera::Quality
            | Camera::Opening
            | Camera::Finish
            | Camera::Fallen
            | Camera::Chase
            | Camera::Podium { .. }
            | Camera::Vantage { .. }
            | Camera::Preview(_) => (None, true),
        };
        // Nose to a wall, the first-person eye leans back and up off it, so
        // the view shows the wall and its top rather than a slab of texture.
        // On foot the eye steps back a little, without rising.
        let wall_lean = f
            .filter(|s| !cinematic && s.own.hp > 0 && s.own.dead == 0)
            .map_or(Vec3::ZERO, |s| {
                let yaw = aim.map_or(s.own.yaw, |aim| aim.yaw);
                let (back, lift) = if s.own.kit.foot_ticks == 0 {
                    crate::wall_wedge::clearance(s.arena.map, s.own.eye(), yaw)
                } else {
                    (
                        crate::wall_wedge::foot_clearance(s.arena.map, s.own.eye(), yaw),
                        0.,
                    )
                };
                let ahead = graphics(
                    Input {
                        yaw,
                        ..Default::default()
                    }
                    .direction(),
                );
                Vec3::Y * lift - ahead * back
            });
        // A lean that takes the lens out of the rider shows the rider whole.
        self.own_whole = f.is_some_and(|s| {
            !cinematic
                && own_rider_whole(
                    wall_lean.length(),
                    body_clearance(s.own.kit.foot_ticks > 0),
                    self.own_whole,
                )
        });
        let own_whole = self.own_whole;
        let first_person = !cinematic && !own_whole;
        self.first_person = first_person;
        let arena_pose = !still_opening
            && !matches!(
                camera,
                Camera::Home | Camera::Quality | Camera::Finish | Camera::Podium { .. }
            );
        let chase_subject = if cinematic
            && matches!(
                camera,
                Camera::RideChase(..) | Camera::Chase | Camera::Vantage { .. } | Camera::Trackside
            ) {
            f.and_then(|s| chase_rider(s, aim))
        } else if own_whole {
            f.and_then(|s| own_rider(s, aim))
        } else {
            None
        };
        let riders = || f.into_iter().flat_map(|s| &s.others).chain(&chase_subject);
        let jockey_view = !cinematic && f.is_some_and(|s| s.own.hp > 0 && s.own.kit.foot_ticks > 0);
        if !jockey_view {
            self.jockey_grip = Default::default();
        }
        let (w, h) = size;
        let reduce_flashes = settings.accessibility.reduce_flashes;
        let shake = if reduce_motion { 0. } else { settings.shake };
        let mut dyns = vec![];
        let mut rays = Vec::new();
        let mut shadows = Vec::new();
        let mut casters = rider_shadow::Casters::default();
        let mut flashes = Vec::new();
        let mut decals = Vec::new();
        let mut embers = false;
        let mut birds = vec![];
        // Loose birds still reeling from losing their riders, by ticks since.
        let mut tumbling = std::collections::BTreeMap::new();
        let mut loose_birds = Vec::new();
        let mut fallen = Vec::new();
        let mut bodies = Vec::new();
        let mut props = vec![];
        let mut lights = Vec::new();
        let mut riding_view = None;
        let mut first_person_pose = Vec::new();
        self.target_markers.clear();
        self.strides.retain_visible(clock);
        self.faceoffs.update(f, false);
        self.travel_faceoffs.update(
            f.filter(|s| {
                arena_pose
                    && s.version >= peck_session::ARENA_CONTROL_VERSION
                    && s.twists.breakaway()
            }),
            true,
        );
        self.npcs.pose(
            f.and_then(|s| s.gallery.as_ref()),
            f.map_or(Vec3::ZERO, |s| graphics(s.own.pos)),
        );
        self.paddock = f.is_none() && !preview;
        self.show_boards = f.is_some();
        let (eye, focus, fov) = if let Some(s) = f {
            let visible_riders = || riders().filter(|r| !first_person || r.id != s.id);
            self.wings.retain(|_, wings| wings.visible(s.tick));
            let jockey_grip = if jockey_view {
                let stride = self.strides.jockey(s.id, clock, s.own.speed());
                self.jockey_grip.update(s, stride, clock, shake)
            } else {
                glam::Vec2::ZERO
            };
            let mut eye = self.mount_blend.eye(
                s.id,
                s.own.kit.foot_ticks > 0,
                s.own.hp > 0 && s.own.dead == 0,
                graphics(s.own.eye()),
                clock,
            );
            // The first-person rig follows the wall lean, so the camera never
            // sees it from outside, and holds at the saddle through the shakes.
            eye += wall_lean;
            let saddle_eye = eye;
            self.reactions
                .retain(|_, r| r.seen <= s.tick && s.tick - r.seen < 120);
            self.jockeys
                .retain(|_, j| j.seen() <= s.tick && s.tick - j.seen() < 300);
            // The first-person pose can respond locally while the shot effects use confirmed endpoints.
            let shot_pose = self.shot_pose.at(s, clock);
            if let Some((_, age)) = shot_pose.filter(|&(_, age)| age < 6.) {
                let kick = (1. - age / 6.) * shake;
                eye += Vec3::new((clock * 65.).sin() * 0.024, 0.045, 0.) * kick;
            }
            let aim = aim.unwrap_or(Input {
                yaw: s.own.yaw,
                pitch: s.own.pitch,
                ..Default::default()
            });
            if s.own.hurt_tick > 0 && !cinematic {
                let age = s.tick.saturating_sub(s.own.hurt_tick) as f32 / 19.;
                let recoil = (1. - age).clamp(0., 1.).powi(2) * shake;
                let side = graphics(aim.direction()).cross(Vec3::Y).normalize_or_zero();
                eye += (side * f32::from(s.own.hurt_side) * 0.18 - Vec3::Y * 0.13) * recoil;
            }
            if settings.shadows > 0 && !reduce_flashes {
                if s.own.kit.last_weapon != peck_session::Weapon::Peck
                    && s.own.shot > 0
                    && s.tick.saturating_sub(s.own.shot) < 8
                {
                    lights.push((
                        eye,
                        crate::equipment::weapon_color(s.own.kit.last_weapon),
                        4.,
                    ));
                }
                for o in &s.arena.objects {
                    if o.kind == peck_session::ObjectKind::Explosion {
                        let size = peck_session::object_charge(o.yaw)
                            .map_or(1., |c| peck_session::charged_blast(c).0);
                        lights.push((
                            graphics(peck_session::unpack(o.xyz)) + Vec3::Y * 0.35,
                            [1., 0.60, 0.15],
                            6. * size,
                        ));
                    }
                }
                for r in visible_riders() {
                    if r.weapon != peck_session::Weapon::Peck
                        && r.last_shot > 0
                        && s.tick.saturating_sub(r.last_shot) < 8
                    {
                        lights.push((
                            graphics(r.position()) + Vec3::Y * 1.7,
                            crate::equipment::weapon_color(r.weapon),
                            4.,
                        ));
                    }
                }
            }
            for other in visible_riders() {
                let reaction = self.reactions.entry(other.id).or_insert(Reaction {
                    ground_tilt: glam::Quat::IDENTITY,
                    hp: other.hp,
                    side: 1.,
                    mounted: other.mounted,
                    hit: 0,
                    buck: 0,
                    seen: s.tick,
                    travel_yaw: None,
                });
                let mount_yaw =
                    reaction.mount_heading(s, other, arena_pose && mounted_arena_pose(s, other));
                if other.hurt_age < 120 {
                    reaction.hit = s.tick.saturating_sub(u32::from(other.hurt_age));
                    reaction.side = f32::from(other.hurt_side);
                }
                if !other.mounted && reaction.mounted {
                    reaction.buck = s.tick;
                }
                if reaction.hp == 0 && other.hp > 0 {
                    reaction.hit = 0;
                    reaction.buck = 0;
                }
                reaction.hp = other.hp;
                reaction.mounted = other.mounted;
                reaction.seen = s.tick;
                if other.motion.shielded() && other.hp > 0 && !matches!(camera, Camera::Opening) {
                    // Keep the title shot clear. The shield cue remains in every playable view.
                    // Spawn protection: two faint bands of light sweep up the rider.
                    let base = graphics(other.position());
                    let sweep = (s.tick % 48) as f32 / 48.;
                    for band in [sweep, (sweep + 0.5) % 1.] {
                        let fade = (std::f32::consts::PI * band).sin() * 0.8;
                        let rgb = [0.43 * fade, 0.93 * fade, 0.81 * fade];
                        let y = 0.15 + 2.3 * band;
                        let ring = |i: u32, lift: f32| {
                            let a = i as f32 * std::f32::consts::TAU / 16.;
                            base + Vec3::new(1.05 * a.cos(), y + lift, 1.05 * a.sin())
                        };
                        for i in 0..16 {
                            quad(
                                &mut dyns,
                                [
                                    ring(i, 0.),
                                    ring(i + 1, 0.),
                                    ring(i + 1, 0.05),
                                    ring(i, 0.05),
                                ],
                                rgb,
                                4.,
                            );
                        }
                    }
                }
                let hurt = reaction.hit > 0 && s.tick.saturating_sub(reaction.hit) < 20;
                let buck = reaction.buck > 0 && s.tick.saturating_sub(reaction.buck) < 30;
                let age = s.tick.saturating_sub(reaction.hit);
                // A finished LAN match can stay recorded past the normal respawn time.
                let falling = other.hp == 0;
                let fall = falling.then(|| impact::fall(self.map, s, other));
                if reaction.hit > 0
                    && age
                        < if falling {
                            impact::KILL_FEATHER_TICKS
                        } else {
                            32
                        }
                {
                    impact::contact(
                        &mut dyns,
                        &mut rays,
                        &mut flashes,
                        other,
                        age,
                        settings.effects,
                        fall.as_ref(),
                        reduce_flashes,
                    );
                }
                if let Some(fall) = &fall {
                    // The hit-stop: the body holds the moment of the hit.
                    let held = held_age(other.hurt_age);
                    let joints = fall.joints(held);
                    impact::dust(&mut dyns, fall, u32::from(held), settings.effects);
                    // The victim flashes white through the hold.
                    if other.hurt_age < VICTIM_HOLD + 2 && !reduce_flashes {
                        let fade = 1. - f32::from(other.hurt_age) / f32::from(VICTIM_HOLD + 2);
                        let body = joints[ragdoll::PELVIS].midpoint(joints[ragdoll::CHEST]);
                        flashes.push(combat_fx::Flash::flare(
                            body,
                            [1., 0.96, 0.86],
                            3.4,
                            0.95,
                            fade,
                        ));
                    }
                    impact::fallen_shadow(
                        &mut shadows,
                        self.map,
                        joints[ragdoll::ANKLE[0]].midpoint(joints[ragdoll::ANKLE[1]]),
                        joints[ragdoll::CROWN],
                        settings.shadows,
                    );
                    // A jockey drawn alive in the last few ticks fades from that pose.
                    let died = s.tick.saturating_sub(u32::from(other.hurt_age));
                    let last = self
                        .jockeys
                        .get(&other.id)
                        .and_then(|j| j.last.as_ref())
                        .filter(|h| h.tick <= died && h.tick + 12 >= died);
                    fallen.extend(self.gear.ragdoll(
                        other.livery,
                        joints,
                        last.map(|h| (h, u32::from(other.hurt_age))),
                    ));
                }
                if other.hp > 0 && !other.mounted {
                    ground_shadow(
                        &mut shadows,
                        Some(self.map),
                        graphics(other.position()),
                        other.yaw as f32 / 10430.378,
                        0.92,
                        settings.shadows,
                    );
                    let shown = if s.twists.nobody_dies() && !other.mounted {
                        peck_session::Weapon::Peck
                    } else {
                        shown_weapon(other.held, other.weapon, other.last_shot, s.tick)
                    };
                    let body = self.gear.jockey_pose(
                        self.jockeys
                            .entry(other.id)
                            .or_insert_with(|| crate::equipment::anim::State::new(other.id)),
                        other.livery,
                        graphics(other.position()),
                        &crate::equipment::anim::Frame {
                            tick: s.tick,
                            clock,
                            pos: graphics(other.position()),
                            aim_yaw: std::f32::consts::PI - other.yaw as f32 / 10430.378,
                            aim_pitch: other.pitch as f32 * std::f32::consts::FRAC_PI_2 / 32768.,
                            grounded: other.motion.grounded(),
                            crouched: other.motion.crouched(),
                            armed: matches!(
                                shown,
                                peck_session::Weapon::Egg
                                    | peck_session::Weapon::Seed
                                    | peck_session::Weapon::Zap
                                    | peck_session::Weapon::Sling
                            ),
                            hp: other.hp,
                            hurt_age: other.hurt_age,
                            hurt_side: other.hurt_side,
                            buck_age: buck.then(|| s.tick.saturating_sub(reaction.buck)),
                        },
                    );
                    if let Some(j) = self.jockeys.get(&other.id) {
                        self.strides.plant(other.id, clock, j.landed());
                    }
                    self.target_markers.push(crate::rival_marker::TargetMarker {
                        target: peck_session::AimTarget::Rider(other.id),
                        head: body.head,
                        mount: None,
                    });
                    let palm = body.palm;
                    let aim = graphics(
                        Input {
                            yaw: other.yaw,
                            pitch: other.pitch,
                            ..Default::default()
                        }
                        .direction(),
                    );
                    let shot = Shot::recent(
                        other.weapon,
                        unpack(other.end),
                        other.last_shot,
                        s.tick,
                        f32::from(other.speed) / 7.,
                    )
                    .map(|shot| shot.steady(crate::steady_beam(s), f32::from(other.speed) / 7.));
                    if let Some((item, muzzle)) = self.gear.held(
                        shown,
                        palm,
                        aim,
                        0.62,
                        spent_egg(other.weapon, other.last_shot, s.tick),
                    ) {
                        if other.held == peck_session::Weapon::Zap {
                            combat_fx::zap_charge(
                                &mut rays,
                                &mut flashes,
                                &mut dyns,
                                item.model,
                                other.charge,
                                s.tick,
                                f32::from(other.speed) / 7.,
                                peck_session::Balance::at(s.version),
                            );
                        }
                        props.extend(self.gear.mechanical_glove(other.livery, palm, aim));
                        if shown == Weapon::Seed
                            && peck_session::Balance::at(s.version).seed_brawl()
                        {
                            let bag = seed_bag::Bag::of(s, other);
                            seed_bag::sack(
                                &mut dyns,
                                seed_bag::sack_model(palm, aim, SACK_SIZE, 0., bag.shake()),
                            );
                        } else {
                            props.push(item);
                            if let Some(shot) = shot {
                                shot.muzzle(&mut rays, muzzle, aim);
                            }
                        }
                    }
                    bodies.push(body);
                }
                if (other.hp > 0 || falling) && other.mounted {
                    let wings = self.wings.entry(other.id).or_default();
                    let ride_pose = wings.pose(
                        other.motion,
                        s.tick,
                        !other.motion.grounded() && self.map.on_surf_bank(other.position()),
                    );
                    birds.push((
                        if falling {
                            let landing = impact::landing(self.map, other, false);
                            reaction.ground_tilt = landing.tilt;
                            landing.pos
                        } else {
                            graphics(other.position())
                        },
                        f32::from(mount_yaw) * std::f32::consts::PI / 32768.,
                        2.12,
                        other.id,
                        other.speed as f32 / 7.,
                        other.livery,
                        if falling {
                            ("Brake", clock)
                        } else if let Some(reach) =
                            peck_extension(other.weapon, other.last_shot, s.tick)
                        {
                            // The model still recoils via impact_pose when two riders trade hits.
                            ("Strike", STRIKE_CONTACT * reach)
                        } else if hurt {
                            ("Impact", age as f32 / 60. * 1.6 + 0.05)
                        } else if ride_pose == "Flap" {
                            (ride_pose, wings.stroke_time(s.tick))
                        } else {
                            (ride_pose, clock)
                        },
                    ));
                }
            }
            if s.version >= peck_session::WEAPONS_VERSION {
                if s.charging() {
                    combat_fx::charge_fire(&mut flashes, graphics(s.own.pos), s.tick);
                }
                for o in &s.others {
                    if o.mounted && o.hp > 0 && o.motion.couched() {
                        combat_fx::charge_fire(&mut flashes, graphics(o.position()), s.tick);
                    }
                }
            }
            // Sparks where an arcing Zap has hold of someone.
            for chain in combat_fx::zap_cannon::chains(s, self.map) {
                let chain: Vec<Vec3> = chain.into_iter().map(graphics).collect();
                let tick = if reduce_flashes { 0 } else { s.tick };
                combat_fx::zap_cannon::links(&mut rays, &mut flashes, &chain, tick);
            }
            let zapped = zapped_points(s);
            for &point in &zapped {
                // Held still with reduced flashes.
                let tick = if reduce_flashes { 0 } else { s.tick };
                combat_fx::zap_sparks(&mut flashes, graphics(point), tick);
            }
            // Riders thrown up in flames by a charged joust: where from, and
            // for how long, with the flames on them.
            let mut pyres: Vec<(Vec3, u8, u64)> = Vec::new();
            if s.version >= peck_session::WEAPONS_VERSION {
                let me = peck_session::Remote::from_rider(s.id, s.own, s.tick);
                for r in s.others.iter().filter(|r| r.id != s.id).chain([&me]) {
                    if r.hp > 0 || r.hurt_age >= 120 {
                        continue;
                    }
                    let fall = impact::fall(self.map, s, r);
                    if fall.zapped {
                        let body = fall.joints(r.hurt_age);
                        for joint in [ragdoll::PELVIS, ragdoll::HEAD] {
                            let tick = if reduce_flashes { 0 } else { s.tick };
                            combat_fx::zap_sparks(&mut flashes, body[joint], tick);
                        }
                    }
                    if !fall.skyward {
                        continue;
                    }
                    let body = fall.joints(r.hurt_age);
                    for joint in [ragdoll::PELVIS, ragdoll::CHEST, ragdoll::HEAD] {
                        combat_fx::charge_fire(&mut flashes, body[joint], s.tick);
                    }
                    pyres.push((r.position(), r.hurt_age, r.livery));
                }
            }
            for o in &s.arena.objects {
                let pos = graphics(unpack(o.xyz));
                match o.kind {
                    peck_session::ObjectKind::Seed | peck_session::ObjectKind::Egg => {
                        combat_fx::projectile(&mut dyns, &mut rays, o, eye);
                        if o.kind == peck_session::ObjectKind::Egg
                            && peck_session::object_charge(o.yaw)
                                .is_some_and(|c| c >= peck_session::EGG_FULL)
                        {
                            combat_fx::egg_glow(&mut flashes, pos, s.tick);
                        }
                    }
                    peck_session::ObjectKind::Bird | peck_session::ObjectKind::ReturningBird => {
                        loose_birds.push((birds.len(), o.id));
                        if let Some(age) = o.spook_age(s.version) {
                            tumbling.insert(crate::gait::loose_bird_id(o.id), age);
                        }
                        // Its rider is up in the air on fire: round and round
                        // below, tail alight, until they land.
                        let ring = pyres
                            .iter()
                            .find(|&&(centre, _, livery)| {
                                livery == o.livery && centre.distance(unpack(o.xyz)) < 20.
                            })
                            .map(|&(centre, age, _)| {
                                let (at, yaw) = impact::circling(self.map, centre, age);
                                let ahead = Vec3::new(yaw.sin(), 0., yaw.cos());
                                combat_fx::charge_fire(
                                    &mut flashes,
                                    graphics(at - ahead * 0.9 + Vec3::Y * 1.2),
                                    s.tick,
                                );
                                (at, yaw)
                            });
                        let (stands, heads) =
                            ring.unwrap_or((unpack(o.xyz), o.yaw as f32 / 10430.378));
                        let pos = ring.map_or(pos, |(at, _)| graphics(at));
                        birds.push((
                            pos,
                            facing_rider(s, stands, heads),
                            2.12,
                            crate::gait::loose_bird_id(o.id),
                            if ring.is_some() {
                                120.
                            } else {
                                f32::from(o.velocity[0]).hypot(f32::from(o.velocity[2]))
                            },
                            o.livery,
                            if ring.is_some() {
                                ("Run", clock)
                            } else if let Some(age) = o.spook_age(s.version).filter(|&age| age < 16)
                            {
                                ("Impact", f32::from(age) / 60. * 1.6 + 0.05)
                            } else if let Some(age) = impact::startle(s, o) {
                                // The rider is gone: rear, then beat the wings once.
                                if age < 14 {
                                    ("Impact", age as f32 / 60. * 1.6 + 0.05)
                                } else {
                                    ("Flap", (age - 14) as f32 / 24.)
                                }
                            } else if o.kind == peck_session::ObjectKind::ReturningBird
                                && o.velocity[1].unsigned_abs() > 12
                            {
                                ("Glide", clock)
                            } else {
                                ("Run", clock)
                            },
                        ));
                    }
                    peck_session::ObjectKind::Bunting => combat_fx::bunting(&mut dyns, o, clock),
                    peck_session::ObjectKind::ZapWreck => {
                        combat_fx::zap_cannon::wreck(&mut dyns, &mut rays, &mut flashes, o, s.tick)
                    }
                    peck_session::ObjectKind::GoldenEgg => combat_fx::golden_goose::golden_egg(
                        &mut dyns,
                        &mut rays,
                        &mut flashes,
                        o,
                        s.tick,
                    ),
                    peck_session::ObjectKind::Brood => combat_fx::golden_goose::brood(
                        &mut dyns,
                        &mut rays,
                        &mut flashes,
                        &mut self.goose,
                        combat_fx::golden_goose::Sight(self.matrix),
                        o,
                        s,
                    ),
                    peck_session::ObjectKind::Crate
                    | peck_session::ObjectKind::EmpWarning
                    | peck_session::ObjectKind::EmpBlast
                    | peck_session::ObjectKind::Lasso
                    | peck_session::ObjectKind::Hook
                    | peck_session::ObjectKind::HotEgg => combat_fx::breakaway_object(
                        &mut dyns,
                        o,
                        s.arena.map,
                        clock,
                        s.version >= peck_session::WEAPONS_VERSION,
                    ),
                    peck_session::ObjectKind::Explosion => {
                        let age = 1. - f32::from(o.life_left) / peck_session::BLAST_TICKS as f32;
                        combat_fx::egg_burst(
                            &mut dyns,
                            &mut rays,
                            &mut flashes,
                            pos,
                            age,
                            o.id,
                            settings.effects,
                            peck_session::object_charge(o.yaw)
                                .map_or(1., |c| peck_session::charged_blast(c).0),
                        );
                    }
                    _ => {}
                }
            }
            embers = settings.burn_marks
                && self.fx.scorches(
                    self.map,
                    s,
                    eye,
                    &mut decals,
                    if reduce_flashes { 1. } else { f32::INFINITY },
                );
            if !s.practice {
                for (i, (item, p)) in self.map.pads().iter().enumerate() {
                    if !crate::pickups::pad_visible(s, *item) {
                        continue;
                    }
                    let pos = graphics(*p);
                    let progress = 1.
                        - f32::from(s.arena.timers[i])
                            / peck_session::Balance::at(s.version).pad_cooldown(*item) as f32;
                    let lamps = (progress * 6.).floor() as usize;
                    let col = crate::equipment::pit_color(*item);
                    for side in [-0.497_f32, 0.497] {
                        for lamp in 0..lamps {
                            let x = (lamp as f32 - 2.5) * 0.232;
                            let at = |dx, dz| pos + Vec3::new(x + dx, 0.192, side + dz);
                            quad(
                                &mut dyns,
                                [
                                    at(-0.093, -0.029),
                                    at(-0.093, 0.029),
                                    at(0.093, 0.029),
                                    at(0.093, -0.029),
                                ],
                                col,
                                4.,
                            );
                        }
                    }
                }
            }
            if s.practice && self.show_course_gates {
                if let Some(marker) = self.pace_marker {
                    let at = graphics(marker.at) + Vec3::Y * 1.1;
                    let forward = graphics(marker.direction);
                    let side = Vec3::Y.cross(forward);
                    for offset in [-0.7, 0.] {
                        let tip = at + forward * offset;
                        let base = tip - forward * 0.5;
                        for sign in [-1., 1.] {
                            beam(
                                &mut dyns,
                                base + side * sign * 0.5,
                                tip,
                                0.045,
                                [0.36, 0.86, 0.91],
                            );
                        }
                    }
                }
                if let Some((at, _)) = s.trial.waypoint(s.own.pos) {
                    let base = graphics(course_surface(self.map, at)) + Vec3::Y * 0.08;
                    let toward = graphics((at - s.own.pos).with_y(0.)).normalize_or_zero();
                    let cross = toward.cross(Vec3::Y);
                    for row in 0..3 {
                        let point = base - toward * (row as f32 * 1.0);
                        for sign in [-1., 1.] {
                            beam(
                                &mut dyns,
                                point - cross * sign * 0.76 - toward * 0.56,
                                point,
                                0.08,
                                [1., 0.67, 0.17],
                            );
                        }
                    }
                }
                dyns.extend_from_slice(&self.training_gates[usize::from(s.trial.gate)]);
            }
            self.boards.update(s);
            // A kill of your own punches the saddle view in at full strength,
            // whatever Shake says; Reduce motion keeps the camera still.
            let punch = if cinematic {
                0.
            } else {
                kill_punch(s, !reduce_motion)
            };
            let fov = settings.fov
                + if settings.speed_fov && !reduce_motion {
                    s.own.speed().min(peck_session::MAX_RIDE_SPEED) * 0.43
                } else {
                    0.
                }
                - KILL_ZOOM * punch;
            let forward = graphics(aim.direction());
            eye += forward * KILL_PUSH * punch;
            // The slipstream (v58): air streaks past the saddle while you
            // ride a wake, and the wake itself trails behind the rival.
            let drafted = crate::rider_cues::slipstream(s);
            let (air, last) = self.draft_air;
            let dt = (clock - last).clamp(0., 0.1);
            let goal = if crate::rider_cues::drafting(s) && !cinematic {
                1.
            } else {
                0.
            };
            let air = air + (goal - air) * (1. - (-dt * 6.).exp());
            self.draft_air = (air, clock);
            if settings.effects > 0 {
                let right = forward.cross(Vec3::Y).normalize_or_zero();
                let up = right.cross(forward).normalize_or_zero();
                combat_fx::slipstream_air(&mut rays, eye, forward, right, up, clock, air);
                if let Some(rival) = drafted {
                    let h = f32::from(rival.heading) / 10430.378;
                    let dir = graphics(Vec3::new(h.sin(), 0., h.cos()));
                    combat_fx::wake_ribbons(&mut rays, graphics(rival.position()), dir, clock, air);
                }
            }
            let local_shot = Shot::recent(
                s.own.kit.last_weapon,
                s.own.beam,
                s.own.shot,
                s.tick,
                s.own.speed(),
            )
            .map(|shot| {
                shot.steady(crate::steady_beam(s), s.own.speed())
                    .held_on(eye, forward)
            });
            let held = shown_weapon(s.in_hand(), s.own.kit.last_weapon, s.own.shot, s.tick);
            let mounted = !own_whole && !cinematic && s.own.hp > 0 && s.own.kit.foot_ticks == 0;
            let saddle = if mounted && s.twists.breakaway() {
                let yaw = self.travel_line.heading(s.id, s.own.vel, s.own.yaw);
                Some(saddle_pose::SaddlePose::new(saddle_eye, yaw, aim))
            } else {
                self.travel_line = Default::default();
                None
            };
            let side = forward.cross(Vec3::Y).normalize_or_zero();
            let up = side.cross(forward).normalize_or_zero();
            let view_shoulder =
                |lateral: f32| eye - up * 0.40 - forward * 0.06 + side * (lateral * 0.62);
            let peck = peck_extension(s.own.kit.last_weapon, s.own.shot, s.tick)
                .filter(|_| s.own.kit.foot_ticks == 0);
            let mut grip_bob = 0.;
            let own_bag = seed_bag::Bag::own(s);
            let mut own_beak = None;
            if mounted {
                let line = saddle.as_ref().map_or(aim, |p| p.line);
                let pace = (s.own.speed() / 16.).min(1.0);
                let livery = s.own.livery;
                let mount = &self.mounts[peck_session::Appearance::unpack(livery).breed];
                let stride = self.strides.advance(
                    s.id,
                    clock,
                    s.own.speed(),
                    2.12 * mount.asset.fit.x_axis.x,
                );
                let pulse = if reduce_motion {
                    0.
                } else {
                    (stride.phase * std::f32::consts::TAU * 2.).cos()
                };
                let bob = pulse * 0.029 * pace;
                grip_bob = bob * 0.70;

                let thrust = peck.unwrap_or_default() * 0.70;
                let mut local = Default::default();
                let wings = self.wings.entry(s.id).or_default();
                let ride_pose = wings.pose(
                    s.own.motion(),
                    s.tick,
                    !s.own.grounded && self.map.on_surf_bank(s.own.pos),
                );
                let clip = if peck.is_some() { "Strike" } else { ride_pose };
                mount.clips.sample(
                    &mount.asset,
                    stride,
                    clip,
                    if let Some(reach) = peck {
                        STRIKE_CONTACT * reach
                    } else if clip == "Flap" {
                        wings.stroke_time(s.tick)
                    } else {
                        clock
                    },
                    &mut local,
                );
                local.rotate(
                    mount.neck_base,
                    glam::Quat::from_rotation_z(self.faceoffs.bend(s.id)),
                );
                let swing = peck.map_or(0., |reach| {
                    peck_swing(line.yaw, s.own.beam - s.own.eye(), reach)
                });
                if peck.is_some() {
                    local.rotate(mount.neck_base, peck_turn(swing));
                }
                if s.couched && s.own.kit.foot_ticks == 0 {
                    local.rotate(mount.neck_base, couched_neck());
                }
                // The Bag of Seed (v70), a little gentler under the camera.
                seed_bag::Turn::of(own_bag, if reduce_motion { 0.3 } else { 0.8 }).apply(
                    &mut local,
                    mount.neck_base,
                    mount.head,
                );
                let mut nodes = Vec::new();
                mount.asset.model_space(&local, &mut nodes);
                if settings.shadows >= 2 {
                    // Cast from the actual riding position and heading.
                    let model = Mat4::from_translation(graphics(s.own.pos))
                        * Mat4::from_rotation_y(std::f32::consts::PI - line.yaw_rad())
                        * Mat4::from_scale(Vec3::splat(2.12))
                        * mount.asset.fit;
                    casters.add(mount, &nodes, model, true);
                }
                let brake_lift = if clip == "Brake" {
                    let rest_y = mount.bit.y + 0.09;
                    // Keep some of the authored tuck so the long crown stays below the sight line.
                    0.90 * (rest_y - nodes[mount.eye_node].w_axis.y) * mount.asset.fit.y_axis.y
                        - 0.035
                } else {
                    0.
                };
                let frame = if let Some(pose) = &saddle {
                    pose.jacket(&mut dyns);
                    pose.frame()
                } else {
                    Mat4::from_cols(
                        (-side).extend(0.),
                        up.extend(0.),
                        forward.extend(0.),
                        eye.extend(1.),
                    )
                };
                // Rider and bird tilt under a view that stays level.
                // The view stays level, so the ground's lie is left out here.
                let travel = if s.own.vel.with_y(0.).length() > 1. {
                    s.own.vel.x.atan2(s.own.vel.z)
                } else {
                    line.yaw_rad()
                };
                let tilt = self.leans.entry(s.id).or_default().update(lean::Sample {
                    height: s.own.pos.y,
                    grounded: s.own.grounded || self.map.on_surf_bank(s.own.pos),
                    ..lean::Sample::new(
                        s.tick as f32 / 60.,
                        travel,
                        if s.own.kit.foot_ticks == 0 {
                            s.own.speed()
                        } else {
                            0.
                        },
                    )
                });
                let amount = if reduce_motion { 0.3 } else { 1. };
                let frame = frame
                    * Mat4::from_rotation_z(tilt.bank * 0.6 * amount)
                    * Mat4::from_rotation_x(tilt.pitch * 0.35 * amount);
                let rotation = mount.saddle_view.model(
                    frame,
                    fov,
                    pace * 0.07 + 0.30 * thrust,
                    bob - pace * 0.045 + 0.11 * thrust + brake_lift,
                    swing,
                );
                riding_view = Some((rotation, livery));
                own_beak = Some(seed_bag::beak(
                    rotation * mount.asset.fit,
                    nodes[mount.head],
                ));
                mount.asset.palette_from(&nodes, &mut first_person_pose);
                if let Some(shot) = local_shot {
                    shot.seen_by_firer().eyes(
                        &mut rays,
                        &mut flashes,
                        mount
                            .pupils
                            .map(|i| (rotation * mount.asset.fit * nodes[i]).w_axis.truncate()),
                    );
                }
                let bridle =
                    rotation * mount.asset.fit * nodes[mount.eye_node] * mount.eye_rest_inverse;
                let rein_color = crate::garage::paint(livery)[1].map(|c| c * 0.78 + 0.018);
                // The Golden Goose (v71): both hands off the reins, hugging
                // the giant egg against the saddle.
                let hugging = held == Weapon::Goose && first_person && s.own.hp > 0;
                if hugging {
                    const TALL: f32 = 0.5;
                    let foot = frame.transform_point3(Vec3::new(0., -0.6, 0.6));
                    let egg =
                        Mat4::from_cols(frame.x_axis, frame.y_axis, frame.z_axis, foot.extend(1.))
                            * Mat4::from_rotation_x(-0.15);
                    combat_fx::golden_goose::hugged(
                        &mut dyns,
                        &mut rays,
                        &mut flashes,
                        egg,
                        TALL,
                        s.tick,
                        s.id as u32,
                    );
                    let r = combat_fx::golden_goose::egg_radius(0.) * TALL * 0.5;
                    for sign in [-1., 1.] {
                        let mirror = -sign;
                        let right = sign < 0.;
                        let grip = egg.transform_point3(Vec3::new(
                            -(r + 0.02) * mirror,
                            TALL * 0.52,
                            -0.03,
                        ));
                        let fingers = (frame.z_axis.truncate()
                            + frame.x_axis.truncate() * mirror * 0.7)
                            .normalize();
                        let glove = glove_frame(grip, fingers, sign * 0.9, mirror);
                        let (glove, shoulder) = saddle.as_ref().map_or_else(
                            || (glove, view_shoulder(0.32 * mirror)),
                            |p| p.arm(grip, glove, mirror),
                        );
                        props.push(self.gear.glove(right, glove, livery));
                        riding_sleeve(&mut dyns, glove, shoulder, mirror);
                    }
                }
                for sign in [-1., 1.] {
                    let bit = bridle_ring(&mut dyns, bridle, sign);
                    if hugging {
                        continue;
                    }
                    let right = sign < 0.;
                    if right
                        && !matches!(
                            held,
                            peck_session::Weapon::Laser | peck_session::Weapon::Peck
                        )
                    {
                        continue;
                    }
                    let stride = pulse * 0.011 * pace;
                    let mirror = -sign;
                    let grip = saddle_pose::rein_grip(frame, mirror, stride);
                    let reach = (bit - grip).normalize_or_zero();
                    let fingers = (frame.z_axis.truncate() + reach * 0.24).normalize();
                    let glove = glove_frame(grip, fingers, sign * 0.22, mirror);
                    let (glove, shoulder) = saddle.as_ref().map_or_else(
                        || (glove, view_shoulder(0.32 * mirror)),
                        |p| p.arm(grip, glove, mirror),
                    );
                    props.push(self.gear.glove(right, glove, livery));
                    riding_sleeve(&mut dyns, glove, shoulder, mirror);
                    curved_rein(
                        &mut dyns,
                        grip,
                        bit,
                        frame.y_axis.truncate(),
                        rein_color,
                        settings.visuals.materials,
                    );
                }
            }
            if first_person && s.own.hp > 0 {
                let kick = if !reduce_motion
                    && let Some((_, age)) =
                        shot_pose.filter(|&(weapon, age)| weapon == held && age < 13.)
                {
                    (1. - age / 13.).powi(2)
                } else {
                    0.
                };
                // Give the striking bill room, then bring the loaded weapon back with the reins.
                let tuck = peck.unwrap_or_default();
                let reach = 0.51 - 0.075 * kick - 0.04 * tuck;
                let right = 0.285 + 0.045 * tuck + jockey_grip.x;
                let drop = 0.245 + grip_bob - 0.020 * kick + 0.185 * tuck - jockey_grip.y;
                let grip = saddle.as_ref().map_or_else(
                    || eye + forward * reach + side * right - up * drop,
                    |p| p.equipment_grip(reach, right, drop),
                );
                // Keep the item and its shot on the live sight line through the reach limit.
                let direction = (forward + up * 0.075 * kick).normalize();
                // Thrown under Nobody dies: empty hands (the peck has no model).
                let unarmed = s.twists.nobody_dies() && s.own.kit.foot_ticks > 0;
                let held_charge = (!unarmed
                    && held == peck_session::Weapon::Egg
                    && s.twists.breakaway()
                    && s.version >= peck_session::CHARGED_VERSION)
                    .then_some(s.own.kit.charge);
                if let Some((item, muzzle)) = self.gear.held(
                    if unarmed {
                        peck_session::Weapon::Peck
                    } else {
                        held
                    },
                    grip,
                    direction,
                    0.44,
                    spent_egg(s.own.kit.last_weapon, s.own.shot, s.tick) || held_charge.is_some(),
                ) {
                    if let Some(c) = held_charge
                        && !spent_egg(s.own.kit.last_weapon, s.own.shot, s.tick)
                    {
                        // Breakaway (v55): the egg in the launcher's mouth
                        // grows with the running, and a full one glows.
                        let grown = f32::from(c) / f32::from(peck_session::EGG_FULL);
                        let height = 0.09 + 0.13 * grown;
                        // In the cradle, where the loaded shell sits.
                        let cradle = item.model.transform_point3(Vec3::new(0., 0.36, 0.16));
                        let upright = item.model.transform_vector3(Vec3::Y);
                        let centre = cradle + upright.normalize_or_zero() * height * 0.3;
                        props.push(self.gear.egg_at(centre, upright, height));
                        if c >= peck_session::EGG_FULL {
                            combat_fx::egg_glow(&mut flashes, centre, s.tick);
                        }
                    }
                    let (glove, shoulder) = saddle.as_ref().map_or_else(
                        || {
                            (
                                glove_frame(grip, direction, -0.84, 1.),
                                view_shoulder(right),
                            )
                        },
                        |p| p.equipment_arm(grip),
                    );
                    props.push(self.gear.glove(true, glove, s.own.livery));
                    riding_sleeve(&mut dyns, glove, shoulder, 1.);
                    if held == peck_session::Weapon::Zap {
                        combat_fx::zap_charge(
                            &mut rays,
                            &mut flashes,
                            &mut dyns,
                            item.model,
                            s.own.kit.charge,
                            s.tick,
                            s.own.speed(),
                            peck_session::Balance::at(s.version),
                        );
                    }
                    if held == Weapon::Seed && peck_session::Balance::at(s.version).seed_brawl() {
                        // The Bag of Seed (v70): the sack in hand, tipped
                        // toward the beak to pour between mouthfuls.
                        let sack = seed_bag::sack_model(
                            grip,
                            direction,
                            SACK_SIZE * 0.5,
                            own_bag.pour(),
                            own_bag.shake(),
                        );
                        seed_bag::sack(&mut dyns, sack);
                        if let (Some(m), Some((beak, _))) =
                            (own_bag.mouth.filter(|m| m.refill > 0), own_beak)
                        {
                            seed_bag::pour(
                                &mut dyns,
                                (seed_bag::sack_mouth(sack), beak),
                                0.006,
                                m.refill_progress(),
                                clock,
                            );
                        }
                    } else {
                        props.push(item);
                        if let Some(shot) = local_shot {
                            shot.muzzle(&mut rays, muzzle, direction);
                        }
                    }
                }
                if let (Some(age), Some((beak, _))) = (own_bag.since, own_beak) {
                    seed_bag::spray(
                        &mut dyns,
                        &mut flashes,
                        beak,
                        forward,
                        age,
                        s.own.shot ^ s.id as u32,
                    );
                }
            }
            if matches!(camera, Camera::Home) {
                let sway = if reduce_motion {
                    0.
                } else {
                    HOME_SWAY * (clock * 0.35).sin()
                };
                let (view, pan) =
                    home_camera(s, w as f32 / h.max(1) as f32, -self.view_shift, sway);
                view_shift = pan;
                view
            } else if matches!(camera, Camera::Quality) {
                quality_camera(s, w as f32 / h.max(1) as f32, self.view_shift)
            } else if still_opening {
                quiet_opening_camera(s)
            } else if matches!(camera, Camera::Opening) {
                opening_camera(s)
            } else if matches!(camera, Camera::Fallen) {
                let view = fallen_camera(s, &mut self.fallen_shot, reduce_motion);
                if reduce_motion {
                    view
                } else {
                    face_killer(s, view)
                }
            } else if matches!(camera, Camera::Finish) {
                finish_camera(s, w as f32 / h.max(1) as f32)
            } else if let Camera::Vantage { eye, target, fov } = camera {
                (eye, target, fov)
            } else if let Camera::Podium { angle, radius } = camera {
                podium_camera(s, angle, radius)
            } else if let Some((eye, target)) = chase {
                (eye, target, fov)
            } else if matches!(camera, Camera::Chase) {
                chase_camera(s)
            } else if cinematic {
                let a = clock * 0.23;
                (
                    overview_eye(self.map, Vec3::new(a.sin() * 73., 31., a.cos() * 78.)),
                    Vec3::new(0., 1.8, 0.),
                    54.,
                )
            } else {
                (eye, eye + graphics(aim.direction()), fov)
            }
        } else if preview {
            let (eye, target) = match self.map {
                ArenaId::Coop | ArenaId::CoopXl => (
                    overview_eye(self.map, Vec3::new(75., 38., 85.)),
                    self.map.scale_xz(Vec3::new(4., 4., 0.)),
                ),
                ArenaId::RedGorge => (Vec3::new(-59., 34., 87.), Vec3::new(1., 4., -4.)),
                ArenaId::Thornwatch => (Vec3::new(55., 29., 74.), Vec3::new(-3., 5., -5.)),
                ArenaId::Gallery => (Vec3::new(70., 40., 100.), Vec3::new(0., 2., 0.)),
                ArenaId::Clover
                | ArenaId::Serpent
                | ArenaId::Quarry
                | ArenaId::Polder
                | ArenaId::Cinder
                | ArenaId::CoopOval
                | ArenaId::Glacier
                | ArenaId::Flyover
                | ArenaId::Mesa => speed_arena_overview(self.map),
                ArenaId::GorgeRun | ArenaId::Narrows => {
                    (Vec3::new(0., 160., 260.), Vec3::new(0., 0., 0.))
                }
            };
            let drift = Vec3::X * (clock * 0.09).sin() * 2.;
            let side = (target - eye).cross(Vec3::Y).normalize();
            (
                eye + drift,
                target + drift * 0.3 - self.map.scale_xz(side * 18.),
                56.,
            )
        } else {
            let base = Vec3::new(0., 3.72, 0.);
            birds.push((
                base,
                3.20 + settings.inspection_angle,
                2.28,
                0,
                [0., 6., 18.][usize::from(settings.stride_preview.min(2))],
                settings.turntable_livery(),
                if settings.stride_preview == 0 {
                    ("Paddock", clock)
                } else {
                    ("Run", clock)
                },
            ));
            let direction = Vec3::new(4.3, 0., 4.).normalize();
            let lateral = Vec3::new(direction.z, 0., -direction.x);
            let (focus, distance, angle) = match settings.inspection {
                crate::ui::Inspection::Full => (Vec3::Y * 1.13, 4.85, 39.),
                crate::ui::Inspection::Rider => (Vec3::Y * 2.12, 2.75, 36.),
                crate::ui::Inspection::Bird => {
                    let mount = &self.mounts
                        [peck_session::Appearance::unpack(settings.turntable_livery()).breed];
                    let turn = Mat4::from_rotation_y(
                        std::f32::consts::PI - 3.20 - settings.inspection_angle,
                    );
                    let beak = mount.asset.fit.transform_point3(mount.bit) * 2.28;
                    (turn.transform_point3(beak), 2.35, 32.)
                }
            };
            let center = base + focus;
            let eye = center + direction * distance + Vec3::Y * 0.20;
            let slope = (angle * 0.5_f32).to_radians().tan();
            // Keep the model centred in the panel to the right of the 454-unit roster at any aspect ratio.
            let scale = (h as f32 / 680.).min(w as f32 / 900.).clamp(0.53, 1.7);
            let offset = 454. * scale / h as f32 * slope * distance;
            (eye, center - lateral * offset, angle)
        };
        self.viewpoint = Viewpoint::from_camera(eye, focus);
        // The riding cameras roll a little with the rider's lean: a quarter
        // of it behind, hardly at all at the eye.
        let roll_subject = match camera {
            Camera::Rider(_) => f.map(|s| (s.id, aim.map_or(s.own.yaw, |a| a.yaw))),
            Camera::RideChase(..) | Camera::Chase => chase_subject
                .as_ref()
                .zip(f)
                .map(|(r, s)| (r.id, mounted_yaw(s, r))),
            _ => None,
        };
        let follows = settings.accessibility.camera_lean && !reduce_motion;
        let bank = roll_subject
            .filter(|_| follows)
            .and_then(|(id, _)| self.leans.get(&id))
            .map(|l| l.tilt().bank);
        let roll = self
            .camera_roll
            .update(clock, bank, matches!(camera, Camera::Rider(_)));
        let up = roll_subject.map_or(Vec3::Y, |(_, yaw)| {
            let yaw = f32::from(yaw) * std::f32::consts::PI / 32768.;
            Vec3::Y * roll.cos() + lean::inward(yaw) * roll.sin()
        });
        self.matrix = Mat4::from_translation(Vec3::new(view_shift, 0., 0.))
            * projection(fov, w as f32 / h as f32)
            * Mat4::look_at_rh(eye, focus, up);
        if !self.paddock {
            self.gear
                .populate(&mut props, self.map, f, clock, settings.detail, self.matrix);
        }
        let mut uniform = [0.0f32; 80 + rider_shadow::FLOATS];
        uniform[68] = clock;
        let inverse = self.map.scale_xz(Vec3::ONE).recip();
        uniform[76..78].copy_from_slice(&[inverse.x, inverse.z]);
        // Play cameras only. Menus, the podium and the staged shots keep their full colour.
        let in_play = matches!(
            camera,
            Camera::Rider(_)
                | Camera::RideChase(..)
                | Camera::Chase
                | Camera::Trackside
                | Camera::Fallen
                | Camera::Vantage { .. }
        );
        uniform[78] = if in_play { self.backdrop_calm } else { 0. };
        uniform[79] = venue_air(self.map, &settings.accessibility);
        uniform[..16].copy_from_slice(&self.matrix.to_cols_array());
        // Combat lights can push lit paint over the bloom threshold from just off screen.
        let lit = lights
            .iter()
            .take(4)
            .any(|&(pos, _, reach)| combat_fx::light_in_view(self.matrix, pos, reach));
        for (i, (pos, color, reach)) in lights.into_iter().take(4).enumerate() {
            let j = 16 + i * 8;
            uniform[j..j + 4].copy_from_slice(&[pos.x, pos.y, pos.z, reach]);
            uniform[j + 4..j + 7].copy_from_slice(&color);
        }
        uniform[48..64].copy_from_slice(&track_shadow::sunlight(self.map).to_cols_array());
        uniform[67] = f32::from(settings.outlines && !self.paddock);
        // Detail tier for the crowd, trackside dressing and ground paint.
        self.tier = if crate::composite::bloom::ultra_low(settings) {
            0
        } else if settings.detail == 0 {
            1
        } else {
            2
        };
        uniform[71] = f32::from(self.tier);
        let finish = settings.visuals;
        uniform[72..76].copy_from_slice(&[
            f32::from(finish.materials),
            f32::from(finish.lighting),
            f32::from(finish.atmosphere),
            f32::from(finish.crowd),
        ]);
        // Increase the full mesh radius from 39 m on High to 63 m on Ultra.
        let rider_detail = if finish.riders { 4 } else { settings.detail };
        uniform[64..67].copy_from_slice(&eye.to_array());
        let mut poses = Vec::with_capacity(birds.len());
        let mut local_pose = Default::default();
        let mut node_transforms = Vec::new();
        for &(pos, yaw, scale, id, speed, livery, (clip, action_clock)) in &birds {
            let mut palette = vec![];
            let mount = &self.mounts[mount_index(livery, pos, eye, rider_detail)];
            let asset = &mount.asset;
            let idle = (showing && speed < 0.5 && matches!(clip, "Run" | "Paddock"))
                .then(|| menu_idle::idle(id, clock, reduce_motion));
            let (speed, clip, action_clock, pos) =
                idle.map_or((speed, clip, action_clock, pos), |idle| {
                    let facing = Mat4::from_rotation_y(std::f32::consts::PI - yaw);
                    (
                        idle.step,
                        "Run",
                        idle.clock,
                        pos + facing.transform_vector3(Vec3::new(idle.sway, 0., idle.shuffle)),
                    )
                });
            let stride = self
                .strides
                .advance(id, clock, speed, scale * asset.fit.x_axis.x);
            let remote = riders().find(|r| r.id == id);
            let arena = arena_pose && f.zip(remote).is_some_and(|(s, r)| mounted_arena_pose(s, r));
            let stride = if arena {
                stride.for_breed(crate::gait::MountStyle::for_livery(livery), reduce_motion)
            } else {
                stride
            };
            let reaction = self.reactions.get(&id).zip(f);
            let ground_tilt = reaction
                .filter(|(r, _)| r.hp == 0)
                .map_or(glam::Quat::IDENTITY, |(r, _)| r.ground_tilt);
            let facing = |yaw: f32| {
                Mat4::from_rotation_y(std::f32::consts::PI - yaw).transform_vector3(Vec3::Z)
            };
            let upright = idle.is_some() || reaction.is_some_and(|(r, _)| r.hp == 0);
            let tilt = if upright || self.paddock {
                self.leans.remove(&id);
                lean::Tilt::default()
            } else {
                let clock = f.map_or(clock, |s| s.tick as f32 / 60.);
                let sample = remote.zip(f).map_or_else(
                    || lean::Sample::new(clock, yaw, speed),
                    |(r, s)| {
                        let forward = facing(yaw);
                        let inward = (facing(yaw + 0.01) - forward).normalize_or_zero();
                        bird_sample(self.map, s, r, clock, forward, inward)
                    },
                );
                self.leans.entry(id).or_default().update(sample)
            };
            let amount = if reduce_motion { 0.4 } else { 1. };
            mount
                .clips
                .sample(asset, stride, clip, action_clock, &mut local_pose);
            // A landing sinks the body and folds the legs; the rebound springs
            // back through level.
            mount
                .clips
                .squat(asset, 0.4 * tilt.land * amount, &mut local_pose);
            local_pose.rotate(
                mount.neck_base,
                glam::Quat::from_rotation_z(if arena {
                    self.travel_faceoffs.bend(id)
                } else {
                    self.faceoffs.bend(id)
                }),
            );
            if let Some(idle) = idle {
                local_pose.rotate(
                    mount.neck_base,
                    glam::Quat::from_axis_angle(Vec3::new(0., -0.5, 0.75_f32.sqrt()), idle.turn)
                        * glam::Quat::from_rotation_x(idle.dip)
                        * glam::Quat::from_rotation_z(idle.tilt),
                );
            }
            // The joust (v48): a rider with the beak down lowers the neck
            // into a lance.
            if remote.is_some_and(|r| r.mounted && r.motion.couched()) {
                local_pose.rotate(mount.neck_base, couched_neck());
            }
            if clip == "Strike"
                && let Some(r) = remote
            {
                let strike_yaw = self
                    .reactions
                    .get(&id)
                    .and_then(|reaction| reaction.travel_yaw)
                    .unwrap_or(r.yaw);
                local_pose.rotate(
                    mount.neck_base,
                    peck_turn(peck_swing(
                        strike_yaw,
                        unpack(r.end) - r.position(),
                        action_clock / STRIKE_CONTACT,
                    )),
                );
            }
            // The Bag of Seed (v70): the head kicks with each blast and tips
            // back to be filled.
            if let (Some(r), Some(s)) = (remote, f)
                && r.mounted
                && r.hp > 0
            {
                let amount = if reduce_motion { 0.35 } else { 1. };
                seed_bag::Turn::of(seed_bag::Bag::of(s, r), amount).apply(
                    &mut local_pose,
                    mount.neck_base,
                    mount.head,
                );
            }
            asset.model_space(&local_pose, &mut node_transforms);
            if tilt != lean::Tilt::default() {
                // The neck reaches into the turn and overshoots a little, the
                // head stays nearer level than the body, and the tail swings
                // out.
                lead_neck(&mut local_pose, &node_transforms, mount, tilt, amount);
                asset.model_space(&local_pose, &mut node_transforms);
            }
            // In a skid the body turns off its line of travel.
            let yaw = yaw + tilt.slide * amount;
            let lean = tilt.rotation(
                facing(yaw),
                (facing(yaw + 0.01) - facing(yaw)).normalize_or_zero(),
            );
            // A bird that has just lost its rider hops and staggers, and is
            // back on its mark by the time the flight from the blow ends.
            let (lean, pos) = tumbling.get(&id).map_or((lean, pos), |&age| {
                let (roll, hop) = stagger(age);
                let amount = if reduce_motion { 0.25 } else { 1. };
                (
                    glam::Quat::from_axis_angle(facing(yaw), roll * amount) * lean,
                    pos + Vec3::Y * hop * amount,
                )
            });
            let model = Mat4::from_rotation_translation(lean * ground_tilt, pos)
                * Mat4::from_rotation_y(std::f32::consts::PI - yaw)
                * reaction.map_or(Mat4::IDENTITY, |(r, s)| impact_pose(r, s.tick))
                * Mat4::from_scale(Vec3::splat(scale))
                * mount.asset.fit;
            if settings.shadows >= 2
                && !self.paddock
                && casters.has_room()
                && pos.distance_squared(eye) < 36. * 36.
            {
                let mounted = remote.is_some_and(|r| r.mounted && r.hp > 0);
                casters.add(mount, &node_transforms, model, mounted);
            }
            if settings.effects > 0
                && !self.paddock
                && speed > 6.
                && matches!(clip, "Run" | "Strike" | "Impact")
                && let Some(foot) = stride.touchdown
            {
                let facing = Mat4::from_rotation_y(std::f32::consts::PI - yaw);
                let local = asset
                    .fit
                    .transform_point3(node_transforms[mount.toes[foot]].w_axis.truncate());
                let point = pos + facing.transform_vector3(local * scale);
                if let Some((t, _)) =
                    self.map
                        .trace(graphics(point) + Vec3::Y * 0.12, Vec3::NEG_Y * 0.48, 0., 0.)
                {
                    self.footprints.push(Footprint {
                        point: point + Vec3::Y * (0.13 - 0.48 * t),
                        back: -facing.z_axis.truncate(),
                        birth: clock,
                        side: if foot == 0 { 1. } else { -1. },
                    });
                }
            }
            asset.palette_from(&node_transforms, &mut palette);
            let head = &mount.head_bounds[peck_session::Appearance::unpack(livery).headwear];
            poses.push(MountPose {
                crown: head
                    .posed(asset, &palette)
                    .map(|p| model.transform_point3(p)),
                model,
                palette,
                saddle: node_transforms[mount.saddle] * mount.saddle_basis_inverse,
                bridle: model * node_transforms[mount.eye_node] * mount.eye_rest_inverse,
                pupils: mount.pupils.map(|i| node_transforms[i].w_axis.truncate()),
                beak: seed_bag::beak(model, node_transforms[mount.head]),
            });
            ground_shadow(
                &mut shadows,
                (!self.paddock).then_some(self.map),
                pos,
                yaw,
                scale,
                settings.shadows,
            );
        }
        self.cast_riders = casters.count > 0;
        uniform[69] = casters.count as f32;
        // The crowd roars for two seconds after any frag: 1 falling to 0 from the youngest death.
        uniform[70] = f.map_or(0., |s| {
            let own = (s.own.hp <= 0).then(|| s.tick.saturating_sub(s.own.hurt_tick));
            let dead = s
                .others
                .iter()
                .filter(|r| r.hp == 0)
                .map(|r| u32::from(r.hurt_age));
            own.into_iter().chain(dead).min().map_or(0., |age| {
                (1. - age as f32 / (2. * peck_session::HZ as f32)).max(0.)
            })
        });
        let used = if self.cast_riders {
            uniform[80..].copy_from_slice(&casters.data);
            uniform.len()
        } else {
            80
        };
        q.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&uniform[..used]));
        self.footprints
            .retain(|f| (0.0..0.30).contains(&(clock - f.birth)) && !self.paddock);
        for foot in &self.footprints {
            let t = (clock - foot.birth) / 0.30;
            let lateral = foot.back.cross(Vec3::Y) * foot.side;
            let dust = match self.map {
                ArenaId::Thornwatch | ArenaId::Gallery => [0.63, 0.57, 0.37],
                ArenaId::RedGorge | ArenaId::GorgeRun | ArenaId::Narrows => [0.84, 0.62, 0.45],
                ArenaId::Coop | ArenaId::CoopXl => [0.89, 0.72, 0.52],
                ArenaId::Clover => clover::DUST,
                ArenaId::Serpent => serpent::DUST,
                ArenaId::Quarry => quarry::DUST,
                ArenaId::Polder => polder::DUST,
                ArenaId::Cinder => cinder::DUST,
                ArenaId::CoopOval => coop_oval::DUST,
                ArenaId::Glacier => glacier::DUST,
                ArenaId::Flyover => flyover::DUST,
                ArenaId::Mesa => mesa::DUST,
            };
            for i in 0..(2 + usize::from(settings.effects.min(2))) {
                let k = i as f32;
                let c = foot.point
                    + foot.back * t * (0.45 + k * 0.19)
                    + lateral * ((k - 1.) * t * 0.16)
                    + Vec3::Y * (0.03 + (1. - t) * t * (0.6 + k * 0.19));
                let w = (1. - t) * (0.032 + 0.009 * k);
                tri(
                    &mut dyns,
                    c - lateral * w,
                    c + lateral * w,
                    c + Vec3::Y * w + foot.back * w,
                    dust,
                    4.,
                );
            }
        }
        for (index, id) in loose_birds {
            self.target_markers.push(crate::rival_marker::TargetMarker {
                target: peck_session::AimTarget::LooseBird(id),
                head: poses[index].crown,
                mount: None,
            });
        }
        let mut draws: Vec<_> = birds
            .iter()
            .zip(&poses)
            .map(|(&(pos, _, _, _, _, livery, _), pose)| {
                let mount = &self.mounts[mount_index(livery, pos, eye, rider_detail)];
                let mut d = CharDraw::new(mount.handle, pose.model, &pose.palette);
                d.tints = crate::garage::paint(livery);
                d.parts = mount.body_masks.world | mount.kit_mask(livery);
                d
            })
            .collect();
        for (&(pos, yaw, _, id, speed, livery, _), pose) in birds.iter().zip(&poses) {
            let remote = riders().find(|r| r.id == id);
            if remote.is_none() && !self.paddock || remote.is_some_and(|r| r.hp == 0) {
                continue;
            }
            // Speed you can see (v47): the bird's eyes show its speed band.
            if remote.is_some() {
                combat_fx::band_eyes(
                    &mut flashes,
                    pose.pupils.map(|p| pose.model.transform_point3(p)),
                    peck_session::SpeedBand::of(speed),
                    if reduce_flashes { 0. } else { clock },
                    eye,
                );
            }
            let tuck = if remote.is_some_and(|r| r.motion.crouched()) {
                Mat4::from_rotation_x(0.66)
            } else {
                Mat4::IDENTITY
            };
            let level = self
                .leans
                .get(&id)
                .map_or_else(Default::default, |l| l.tilt());
            // The bird's body, turned off its line in a skid as it was drawn.
            let heading =
                std::f32::consts::PI - (yaw + level.slide * if reduce_motion { 0.4 } else { 1. });
            let shown = remote
                .map(|r| shown_weapon(r.held, r.weapon, r.last_shot, f.map_or(0, |s| s.tick)));
            let armed = matches!(
                shown,
                Some(Weapon::Egg | Weapon::Seed | Weapon::Zap | Weapon::Sling)
            );
            // The Golden Goose (v71): the giant egg hugged to the chest.
            let hug = shown == Some(Weapon::Goose) && remote.is_some_and(|r| r.hp > 0);
            let arena_motion = (arena_pose
                && f.zip(remote).is_some_and(|(s, r)| mounted_arena_pose(s, r)))
            .then(|| {
                if reduce_motion {
                    0.
                } else {
                    crate::gait::MountStyle::for_livery(livery).rider_weight
                }
            });
            // With a Zap on them they come half off the saddle, shaking.
            let zapped = f.zip(remote).is_some_and(|(s, r)| {
                zapped_points(s)
                    .iter()
                    .any(|p| p.distance(r.position() + Vec3::Y * 1.3) < 1.)
            });
            let jolt = if zapped && !reduce_motion {
                (clock * 47.).sin()
            } else {
                0.
            };
            let up = if zapped { 0.34 } else { 0. };
            let rider = self.gear.seated_pose(
                self.jockeys
                    .entry(id)
                    .or_insert_with(|| crate::equipment::anim::State::new(id)),
                Mat4::from_translation(Vec3::new(jolt * 0.07, up, 0.))
                    * pose.model
                    * pose.saddle
                    * tuck,
                livery,
                &crate::equipment::anim::Seat {
                    tick: f.map_or(0, |s| s.tick),
                    clock,
                    heading,
                    aim_yaw: if showing && speed < 0.5 {
                        heading + menu_idle::idle(id, clock, reduce_motion).look
                    } else {
                        remote.map_or(heading, |r| std::f32::consts::PI - r.yaw as f32 / 10430.378)
                    },
                    aim_pitch: remote.map_or(0., |r| {
                        r.pitch as f32 * std::f32::consts::FRAC_PI_2 / 32768.
                    }),
                    stride: self.strides.phase(id).unwrap_or(0.),
                    speed,
                    armed,
                    hug,
                    hp: remote.map_or(100, |r| r.hp),
                    hurt_age: remote.map_or(u8::MAX, |r| r.hurt_age),
                    hurt_side: remote.map_or(1, |r| r.hurt_side),
                    arena_motion,
                    level,
                },
            );
            if hug && let Some([left, right]) = rider.reins {
                let mid = (left + right) * 0.5;
                let width = left.distance(right);
                let ahead = Vec3::new(heading.sin(), 0., heading.cos());
                let height = (width * 1.25).clamp(0.6, 1.0);
                let foot = mid + ahead * width * 0.05 - Vec3::Y * height * 0.5;
                let frame = Mat4::from_translation(foot)
                    * Mat4::from_rotation_y(heading)
                    * Mat4::from_rotation_x(-0.12);
                combat_fx::golden_goose::hugged(
                    &mut dyns,
                    &mut rays,
                    &mut flashes,
                    frame,
                    height,
                    f.map_or(0, |s| s.tick),
                    id as u32,
                );
                let tail = pose.model.transform_point3(Vec3::ZERO) * 2. - pose.beak.0;
                combat_fx::golden_goose::glint(
                    &mut rays,
                    &mut flashes,
                    pose.beak.0,
                    tail.with_y(pose.beak.0.y - 0.4),
                    f.map_or(0, |s| s.tick),
                    id as u32,
                );
            }
            if let Some([left, right]) = rider
                .reins
                .filter(|_| !hug && pos.distance_squared(eye) < 24. * 24.)
            {
                let color = crate::garage::paint(livery)[1].map(|c| c * 0.78 + 0.018);
                for (sign, grip) in [(1., left), (-1., if armed { left } else { right })] {
                    let bit = bridle_ring(&mut dyns, pose.bridle, sign);
                    curved_rein(&mut dyns, grip, bit, Vec3::Y, color, finish.materials);
                }
            }
            if let (Some(remote), Some(s)) = (remote, f) {
                let aim = graphics(
                    Input {
                        yaw: remote.yaw,
                        pitch: remote.pitch,
                        ..Default::default()
                    }
                    .direction(),
                );
                let shot = Shot::recent(
                    remote.weapon,
                    unpack(remote.end),
                    remote.last_shot,
                    s.tick,
                    f32::from(remote.speed) / 7.,
                )
                .map(|shot| shot.steady(crate::steady_beam(s), f32::from(remote.speed) / 7.));
                if let Some(shot) = shot {
                    shot.eyes(
                        &mut rays,
                        &mut flashes,
                        pose.pupils.map(|p| pose.model.transform_point3(p)),
                    );
                }
                self.target_markers.push(crate::rival_marker::TargetMarker {
                    target: peck_session::AimTarget::Rider(remote.id),
                    head: rider.head,
                    mount: Some(pose.crown),
                });
                let palm = rider.palm;
                let in_hand = shown_weapon(remote.held, remote.weapon, remote.last_shot, s.tick);
                let bag = seed_bag::Bag::of(s, remote);
                if let Some((item, muzzle)) = self.gear.held(
                    in_hand,
                    palm,
                    aim,
                    0.62,
                    spent_egg(remote.weapon, remote.last_shot, s.tick),
                ) {
                    if remote.held == peck_session::Weapon::Zap {
                        combat_fx::zap_charge(
                            &mut rays,
                            &mut flashes,
                            &mut dyns,
                            item.model,
                            remote.charge,
                            s.tick,
                            f32::from(remote.speed) / 7.,
                            peck_session::Balance::at(s.version),
                        );
                    }
                    props.extend(self.gear.mechanical_glove(livery, palm, aim));
                    if in_hand == Weapon::Seed && peck_session::Balance::at(s.version).seed_brawl()
                    {
                        // The Bag of Seed (v70): a sack in hand, poured
                        // into the beak between mouthfuls.
                        let sack =
                            seed_bag::sack_model(palm, aim, SACK_SIZE, bag.pour(), bag.shake());
                        seed_bag::sack(&mut dyns, sack);
                        if let Some(m) = bag.mouth.filter(|m| m.refill > 0) {
                            seed_bag::pour(
                                &mut dyns,
                                (seed_bag::sack_mouth(sack), pose.beak.0),
                                0.015,
                                m.refill_progress(),
                                clock,
                            );
                        }
                    } else {
                        props.push(item);
                        if let Some(shot) = shot {
                            shot.muzzle(&mut rays, muzzle, aim);
                        }
                    }
                }
                if let Some(age) = bag.since
                    && remote.mounted
                {
                    seed_bag::spray(
                        &mut dyns,
                        &mut flashes,
                        pose.beak.0,
                        aim,
                        age,
                        remote.last_shot ^ remote.id as u32,
                    );
                }
            }
            bodies.push(rider);
        }
        if let Some((mount_frame, livery)) = riding_view {
            let mount = &self.mounts[peck_session::Appearance::unpack(livery).breed];
            let mut bird = CharDraw::new(
                mount.handle,
                mount_frame * mount.asset.fit,
                &first_person_pose,
            );
            bird.tints = crate::garage::paint(livery);
            bird.parts = mount.body_masks.saddle | mount.kit_mask(livery);
            bird.outline = false;
            draws.push(bird);
        }
        props.extend(bodies.iter().map(|body| self.gear.posed(body)));
        props.extend(fallen.iter().map(|body| self.gear.fallen(body)));
        draws.extend(props);
        draws.extend(self.npcs.draws());
        if !self.paddock {
            draws.retain(|draw| {
                self.mounts
                    .iter()
                    .find(|mount| mount.handle == draw.asset)
                    .map(|mount| &mount.bounds)
                    .or_else(|| self.gear.bounds(draw.asset))
                    .is_none_or(|bounds| bounds.visible(self.matrix * draw.model, draw.palette))
            });
        }
        // World birds of a breed share one run regardless of kit. The saddle
        // bird draws separately when its strap selection differs.
        let mut kits = Vec::new();
        for draw in &mut draws {
            if let Some(mount) = self.mounts.iter().find(|m| m.handle == draw.asset) {
                kits.extend(mount.kit_draws(draw));
            }
        }
        draws.extend(kits);
        if !settings.outlines || self.paddock {
            for draw in &mut draws {
                draw.outline = false;
            }
        }
        draws.sort_by_key(|draw| (draw.asset, draw.outline, draw.parts));
        self.chars.look.toon = !self.paddock && settings.outlines;
        // A sky rim on the shaded side keeps a rider readable against rock at range.
        self.chars.look.sky_rim = if self.paddock { 0. } else { 0.7 };
        self.chars.prepare(q, &draws);
        let mut view = CharView::studio(self.matrix, eye, track_shadow::sun_direction(), size);
        view.amb_sky = [0.63, 0.68, 0.77];
        view.amb_ground = [0.44, 0.36, 0.32];
        if self.paddock {
            // The garage's stage light (a level reward), daylight by default.
            let light = settings.stage_light();
            view.sun_dir = Vec3::new(0.18, 0.65, 0.74).normalize();
            view.sun_color = light.sun;
            view.amb_sky = light.sky;
            view.amb_ground = light.ground;
        } else {
            // The character pass expects linear fog colour before gamma encoding.
            view.fog_color = [0.90_f32, 0.76, 0.60].map(|channel| channel.powf(2.2));
            view.fog_density = 0.0014;
        }
        view.encode_gamma = true;
        self.chars.set_view(q, 0, &view);
        // King of the Cake: the cake is sun-lit paint. Its flames, beacon and trail join
        // the effects after the combat flashes, where the bloom gate below looks for light.
        let mut cake_light = Vec::new();
        if let Some(s) = f {
            let view = cake_mesh::View {
                eye,
                units_per_pixel: 2. * (fov.to_radians() * 0.5).tan() / h.max(1) as f32,
                clock,
                cap: if reduce_flashes { 1. } else { f32::INFINITY },
                first_person,
                reduce_motion,
            };
            cake_mesh::draw(s, &view, &mut dyns, &mut shadows, &mut cake_light);
            if let Some(gallery) = &s.gallery {
                fairground::targets(gallery, &mut dyns, eye);
            }
        }
        // What moves about the arena is where the tick says. With no match
        // to show, the menu's view of the arena keeps it turning.
        if !self.map.lifts().is_empty() {
            let tick = f.map_or((clock * 60.) as u32, |s| s.tick);
            mover_draw::lifts(self.map, tick, &mut dyns);
        }
        if !self.map.movers().is_empty() {
            let tick = f.map_or((clock * 60.) as u32, |s| s.tick);
            let dust = match self.map {
                ArenaId::Quarry => quarry::DUST,
                ArenaId::Glacier => glacier::DUST,
                ArenaId::Flyover => flyover::DUST,
                _ => polder::DUST,
            };
            mover_draw::draw(
                self.map,
                tick,
                dust,
                &mut dyns,
                &mut shadows,
                settings.shadows,
            );
        }
        self.dyn_count = dyns.len() as u32;
        dyns.append(&mut shadows);
        // Burns go under the beams. Reduced combat flashes drops flares and keeps every
        // effect at or below display white, so nothing from combat reaches the bloom chain.
        let burns = dyns.len();
        dyns.append(&mut decals);
        let glows = dyns.len();
        let opening = matches!(camera, Camera::Opening);
        let cap = if reduce_flashes {
            1.
        } else if opening {
            1.65
        } else {
            f32::INFINITY
        };
        for mut ray in rays {
            if opening {
                ray.frame_opening();
            }
            ray.ribbon(
                &mut dyns,
                eye,
                2. * (fov.to_radians() * 0.5).tan() / h.max(1) as f32,
                cap,
            );
        }
        for mut flash in flashes {
            if reduce_flashes {
                if flash.flare {
                    continue;
                }
                flash.strength *= 0.32;
                flash.radius *= 0.72;
            }
            flash.draw(&mut dyns, eye, cap);
        }
        dyns.append(&mut cake_light);
        // The bloom chain only sees the HDR target, so light outside the view adds nothing:
        // skip the chain unless a glowing burn, beam, flare, combat light or cake light can reach
        // the screen.
        self.fx.emissive = !reduce_flashes
            && (lit
                || embers && combat_fx::ember_in_view(self.matrix, &dyns[burns..glows])
                || combat_fx::in_view(self.matrix, &dyns[glows..]));
        self.fx_end = dyns.len() as u32;
        if !dyns.is_empty() {
            q.write_buffer(&self.dynamic, 0, bytemuck::cast_slice(&dyns));
        }
    }
    /// Whether the prepared frame holds emissive combat light for the bloom chain.
    pub fn emissive(&self) -> bool {
        self.fx.emissive
    }
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> (u32, u64) {
        let variant = usize::from(self.cast_riders);
        pass.set_pipeline(&self.pipelines[variant]);
        let map = &self.maps[self.map as usize];
        pass.set_bind_group(0, &map.groups[variant], &[]);
        pass.set_vertex_buffer(0, map.world.slice(..));
        let range = if self.paddock {
            map.paddock.clone()
        } else if self.legacy_springs {
            map.legacy_arena.clone()
        } else {
            map.arena.clone()
        };
        if self.paddock || self.tier >= 2 {
            let early = if self.paddock { 0 } else { map.detail.early };
            if early > 0 {
                pass.draw(range.end - early..range.end, 0..1);
                pass.draw(range.start..range.end - early, 0..1);
            } else {
                pass.draw(range, 0..1);
            }
        } else {
            // Low and Ultra low leave out the trackside dressing and finer crowd quads at
            // the tail of the course.
            let course = &map.course;
            let cut = course.end - map.detail.tail[usize::from(self.tier)];
            for part in [range.start..cut, course.end..range.end] {
                if !part.is_empty() {
                    pass.draw(part, 0..1);
                }
            }
        }
        if self.show_boards {
            self.boards.draw(pass);
        }
        if self.dyn_count > 0 {
            pass.set_vertex_buffer(0, self.dynamic.slice(..));
            // Instance 1 marks these as not scenery: see `calm` in course.wgsl.
            pass.draw(0..self.dyn_count, 1..2);
        }
        let counts = self.chars.draw(pass, 0, 1);
        if self.fx_end > self.dyn_count {
            pass.set_pipeline(&self.fx_pipe);
            pass.set_bind_group(0, &self.fx_group, &[]);
            pass.set_vertex_buffer(0, self.dynamic.slice(..));
            pass.draw(self.dyn_count..self.fx_end, 0..1);
        }
        counts
    }
}

#[cfg(test)]
mod riding_gear_tests {
    use super::*;

    #[test]
    fn arena_chase_subject_keeps_travel_heading_with_independent_aim() {
        let mut s = peck_session::Exhibition::new().frame().unwrap();
        s.version = peck_session::ARENA_CONTROL_VERSION;
        s.twists = peck_session::Twists::STANDARD;
        s.others.clear();
        s.own.hp = 100;
        s.own.kit.foot_ticks = 0;
        s.own.vel = Vec3::Z * 18.;
        s.couched = true;
        for yaw in [-16384, 0, 16384, i16::MAX] {
            let aim = Input {
                yaw,
                pitch: 4096,
                ..Input::default()
            };
            let rider = chase_rider(&s, Some(aim)).unwrap();
            assert_eq!(mounted_yaw(&s, &rider), 0);
            assert_eq!((rider.yaw, rider.pitch), (yaw, aim.pitch));
            assert!(rider.motion.couched());
        }
        let rider = chase_rider(&s, None).unwrap();
        let mut reaction = Reaction {
            ground_tilt: glam::Quat::IDENTITY,
            hp: rider.hp,
            side: 1.,
            mounted: true,
            hit: 0,
            buck: 0,
            seen: s.tick,
            travel_yaw: None,
        };
        assert_eq!(reaction.mount_heading(&s, &rider, true), 0);
        let stopped = peck_session::Remote {
            speed: 0,
            yaw: 16384,
            heading: 16384,
            ..rider
        };
        assert_eq!(reaction.mount_heading(&s, &stopped, true), 0);
        reaction.mounted = false;
        assert_eq!(reaction.mount_heading(&s, &stopped, true), 16384);
        s.others.push(rider);
        assert!(chase_rider(&s, None).is_none());
        s.others.clear();
        s.version -= 1;
        assert!(chase_rider(&s, None).is_none());
        assert!(!mounted_arena_pose(&s, &rider));
        s.version += 1;
        s.twists = peck_session::Twists::default();
        assert!(chase_rider(&s, None).is_none());
        assert_eq!(mounted_yaw(&s, &rider), rider.yaw);
    }

    fn ring_centre(section: &[Vertex], sides: usize, offset: usize) -> Vec3 {
        section
            .as_chunks::<6>()
            .0
            .iter()
            .map(|face| Vec3::from_array(face[offset].p))
            .sum::<Vec3>()
            / sides as f32
    }

    fn assert_mesh(mesh: &[Vertex]) {
        for tri in mesh.as_chunks::<3>().0 {
            let a = Vec3::from_array(tri[0].p);
            let b = Vec3::from_array(tri[1].p);
            let c = Vec3::from_array(tri[2].p);
            assert!((b - a).cross(c - a).length_squared() > 1e-16);
            for vertex in tri {
                assert!(Vec3::from_array(vertex.n).is_normalized());
            }
        }
    }

    #[test]
    fn breakaway_sleeves_stay_joined_when_looking_across_the_saddle() {
        let eye = Vec3::new(35., 1.8, -12.);
        for yaw in [0, 16384, -16384, i16::MIN] {
            let aim = Input {
                yaw,
                pitch: -30000,
                ..Input::default()
            };
            let pose = saddle_pose::SaddlePose::new(eye, 16384, aim);
            let frame = pose.frame();
            assert!(frame.transform_vector3(Vec3::Z).abs_diff_eq(Vec3::X, 1e-6));
            let mut mesh = Vec::new();
            pose.jacket(&mut mesh);
            for mirror in [-1., 1.] {
                let grip = saddle_pose::rein_grip(frame, mirror, 0.);
                let glove = glove_frame(grip, Vec3::X, -0.22 * mirror, mirror);
                let (glove, shoulder) = pose.arm(grip, glove, mirror);
                riding_sleeve(&mut mesh, glove, shoulder, mirror);
                let end = ring_centre(&mesh[mesh.len() - 48..], 8, 4);
                assert!(end.abs_diff_eq(shoulder, 1e-5));
            }
            assert_mesh(&mesh);
            assert!(
                mesh.iter()
                    .all(|v| Vec3::from_array(v.p).distance(eye) > 0.20)
            );
        }
    }

    #[test]
    fn rein_finish_follows_the_strap_without_adding_ink() {
        let grip = Vec3::new(0.29, -0.25, -0.51);
        let bit = Vec3::new(0.05, -0.20, -0.74);
        let [plain, finished] = [false, true].map(|materials| {
            let mut v = Vec::new();
            curved_rein(&mut v, grip, bit, Vec3::Y, [0.45, 0.21, 0.1], materials);
            assert_eq!(v.len(), REIN_SEGMENTS * 24);
            v
        });
        for (base, v) in plain.iter().zip(&finished) {
            assert_eq!(base.kind, 4.);
            assert_eq!(base.crease, [255, 255, 255, 0]);
            assert_eq!((v.p, v.n, v.rgb), (base.p, base.n, base.rgb));
            assert_eq!(v.kind, REIN_LEATHER);
            assert_eq!(v.crease[1..], base.crease[1..]);
        }
        for face in finished.as_chunks::<6>().0 {
            let [a, b, c, d, e, f] = face.map(|v| v.crease[0]);
            assert_ne!(a, b);
            assert_eq!([c, d, e, f], [b, b, a, a]);
        }
        for pair in finished.as_chunks::<24>().0.windows(2) {
            for side in 0..4 {
                assert_eq!(pair[0][6 * side + 4].crease, pair[1][6 * side].crease);
            }
        }
    }

    #[test]
    fn reins_share_vertices_and_stay_on_the_bit_when_the_head_moves() {
        for (yaw, height) in [(0_f32, -0.25), (0.75, -0.34), (-1.1, -0.19)] {
            let bridle = Mat4::from_translation(Vec3::new(0., height, -0.74))
                * Mat4::from_rotation_y(std::f32::consts::PI + yaw)
                * Mat4::from_scale(Vec3::new(0.27, 0.27, 0.30))
                * Mat4::from_translation(Vec3::new(0., -2.805, -0.88));
            for sign in [-1., 1.] {
                let grip = Vec3::new(-0.291 * sign, -0.25, -0.515);
                let mut bit_mesh = Vec::new();
                let bit = bridle_ring(&mut bit_mesh, bridle, sign);
                assert_mesh(&bit_mesh);
                // The rein enters the brass between the inner and outer edges.
                let inner = Vec3::from_array(bit_mesh[0].p);
                let outer = Vec3::from_array(bit_mesh[4].p);
                assert!(bit.abs_diff_eq(inner.lerp(outer, 0.21 / 0.41), 1e-6));

                let mut rein = Vec::new();
                curved_rein(&mut rein, grip, bit, Vec3::Y, [0.45, 0.21, 0.1], false);
                assert_eq!(rein.len(), REIN_SEGMENTS * 24);
                assert_mesh(&rein);
                for segment in 1..REIN_SEGMENTS {
                    for side in 0..4 {
                        let prev = (segment - 1) * 24 + side * 6;
                        let next = segment * 24 + side * 6;
                        assert_eq!(rein[prev + 4].p, rein[next].p);
                    }
                }
                let middle = REIN_SEGMENTS / 2 * 24;
                assert!(ring_centre(&rein[..24], 4, 0).abs_diff_eq(grip, 1e-6));
                assert!(ring_centre(&rein[rein.len() - 24..], 4, 4).abs_diff_eq(bit, 1e-6));
                assert!(ring_centre(&rein[middle..middle + 24], 4, 0).y < (grip.y + bit.y) * 0.5);
            }
        }
    }

    #[test]
    fn mirrored_rein_grips_and_recoiling_gear_grip_keep_the_sleeve_joined() {
        for (mirror, roll, forward) in [
            (1., -0.22, Vec3::new(-0.15, 0.06, -1.)),
            (-1., 0.22, Vec3::new(0.15, -0.06, -1.)),
            (1., -0.84, Vec3::new(0.67, 0.20, -1.)),
            (1., -0.84, Vec3::new(-0.67, -0.20, -1.)),
        ] {
            let forward = forward.normalize();
            let grip = Vec3::new(0.29 * mirror, -0.25, -0.51);
            let shoulder = Vec3::new(0.18 * mirror, -0.40, 0.06);
            let hand = Vec3::new(mirror, 1., 1.);
            let frame = glove_frame(grip, forward, roll, mirror);
            assert!(
                frame
                    .transform_point3(THUMB_GRIP * hand)
                    .abs_diff_eq(grip, 1e-6)
            );
            assert!(
                frame
                    .transform_vector3(Vec3::NEG_Z)
                    .abs_diff_eq(forward, 1e-6)
            );
            let inner_cuff = frame.transform_point3(CUFF * hand)
                - frame.transform_vector3(CUFF_AXIS * hand).normalize() * 0.012;
            let mut sleeve = Vec::new();
            riding_sleeve(&mut sleeve, frame, shoulder, mirror);
            assert_eq!(sleeve.len(), 4 * 48);
            assert_mesh(&sleeve);
            assert!(ring_centre(&sleeve[..48], 8, 0).abs_diff_eq(inner_cuff, 1e-6));
            assert!(ring_centre(&sleeve[3 * 48..], 8, 4).abs_diff_eq(shoulder, 1e-6));
            assert!(sleeve[48..96].iter().all(|v| v.rgb[1] < sleeve[0].rgb[1]));
        }
    }
}

#[cfg(test)]
mod opening_tests {
    use super::*;
    #[test]
    fn one_peck_drives_one_forward_stroke_on_every_mount() {
        use peck_session::Weapon;
        assert_eq!(peck_extension(Weapon::Laser, 70, 71), None);
        assert_eq!(peck_extension(Weapon::Peck, 70, 69), None);
        assert_eq!(peck_extension(Weapon::Peck, 70, 94), None);
        for (name, bytes) in BIRDS.into_iter().chain(LODS) {
            let asset = crate::assets::load_bird(bytes, 64).unwrap();
            let clips = crate::gait::MountClips::new(&asset).unwrap();
            let eyes = asset.node_index("anchor_eyes").unwrap();
            let idle = crate::gait::Strides::default().advance(1, 0., 0., 1.);
            let mut pose = Default::default();
            let reach = (70..94)
                .map(|tick| {
                    let extension = peck_extension(Weapon::Peck, 70, tick).unwrap();
                    clips.sample(
                        &asset,
                        idle,
                        "Strike",
                        STRIKE_CONTACT * extension,
                        &mut pose,
                    );
                    (asset.fit * asset.node_transform(&pose, eyes)).w_axis.z * 2.12
                })
                .collect::<Vec<_>>();
            assert!(reach[3] > reach[0] + 0.24, "{name}");
            assert!(reach[..=3].windows(2).all(|w| w[1] >= w[0]));
            assert!(reach[3..].windows(2).all(|w| w[1] <= w[0] + 0.0001));
            assert!((reach[0] - reach[23]).abs() < 0.0001);
        }
    }

    #[test]
    fn saddle_pecks_reach_toward_either_side_without_turning_after_recovery() {
        let bearing = 25_f32.to_radians();
        assert_eq!(peck_swing(0, Vec3::Z, 1.), 0.);
        assert_eq!(peck_swing(0, Vec3::new(1., 0., -1.), 1.), 0.);
        for (name, bytes) in BIRDS {
            let asset = crate::assets::load_bird(bytes, 64).unwrap();
            let neck = asset.node_index("neck_1").unwrap();
            let eye = asset.node_index("anchor_eyes").unwrap();
            let rig = SaddleView::new(
                asset
                    .fit
                    .transform_point3(asset.node_rest_position("anchor_eyes").unwrap()),
            );
            let stride = crate::gait::Strides::default().advance(1, 0., 0., 1.);
            let clips = crate::gait::MountClips::new(&asset).unwrap();
            for side in [-1., 1.] {
                let impact = Vec3::new(side * bearing.sin(), 0., bearing.cos());
                assert_eq!(peck_swing(0, impact, 0.), 0.);
                let swing = peck_swing(0, impact, 1.);
                let mut pose = Default::default();
                clips.sample(&asset, stride, "Strike", STRIKE_CONTACT, &mut pose);
                pose.rotate(neck, peck_turn(swing));
                let view = rig.model(Mat4::IDENTITY, SADDLE_FOV, 0.21, 0.077, swing);
                let point = (view * asset.fit * asset.node_transform(&pose, eye)).w_axis;
                // The view model's positive x points to the rider's left.
                let error = (-point.x).atan2(point.z) - side * bearing;
                assert!(error.abs() < bearing * 0.5, "{name} at {side}: {error}");
            }
        }
    }

    #[test]
    fn saddle_keeps_every_breeds_eyes_in_frame_across_the_lens_range() {
        for (name, bytes) in BIRDS {
            let asset = crate::assets::load_bird(bytes, 64).unwrap();
            let eyes = asset
                .fit
                .transform_point3(asset.node_rest_position("anchor_eyes").unwrap());
            let saddle = SaddleView::new(eyes);
            for fov in [55., 78., 105., 123.] {
                let at = saddle
                    .model(Mat4::IDENTITY, fov, 0., 0., 0.)
                    .transform_point3(eyes);
                let fraction = 0.5 - at.y / (2. * at.z * (fov.to_radians() * 0.5).tan());
                assert!(
                    (0.55..0.715).contains(&fraction),
                    "{name} at {fov}: {fraction}"
                );
                assert!((at.z - (0.23 + eyes.z)).abs() < 0.0001);
            }
        }
    }

    #[test]
    fn chase_camera_releases_from_cover_without_overshoot_or_frame_rate_dependence() {
        let run = |hz: u32| {
            let mut arm = ChaseArm::default();
            assert_eq!(arm.extend(7., 0., 1, true), 7.);
            assert_eq!(arm.extend(1., 0.1, 1, true), 1.);
            let mut distance = 1.;
            for frame in 1..=hz / 10 {
                let clock = 0.1 + frame as f32 / hz as f32;
                let next = arm.extend(7., clock, 1, true);
                assert!(next > distance && next < 7.);
                distance = next;
            }
            assert_eq!(arm.extend(7., 0.21, 2, true), 7.);
            distance
        };
        assert!((run(30) - run(120)).abs() < 0.0001);
    }

    #[test]
    fn close_and_wide_live_cameras_track_aim_and_stop_at_cover() {
        let mut demo = peck_session::Exhibition::new();
        let mut clipped = 0;
        for _ in 0..180 {
            demo.step().unwrap();
            let frame = demo.frame().unwrap();
            for pitch in [-20000, 0, 20000] {
                let aim = Input {
                    yaw: frame.own.yaw,
                    pitch,
                    ..Default::default()
                };
                let origin = frame.own.eye();
                for wide in [false, true] {
                    let (eye, target) = ride_chase(&frame, aim, wide);
                    assert!(graphics(target).distance(origin + aim.direction() * 9.) < 0.001);
                    assert!(!frame.arena.map.occluded(origin, graphics(eye)));
                    if wide && graphics(eye).distance(origin) < 4. {
                        clipped += 1;
                    }
                }
            }
        }
        assert!(clipped > 0);
    }

    #[test]
    fn the_own_rider_is_drawn_whole_once_the_camera_clears_the_eye() {
        for on_foot in [false, true] {
            let clear = body_clearance(on_foot);
            // At the eye and through a small lean the rig follows the camera.
            assert!(!own_rider_whole(0., clear, false));
            assert!(!own_rider_whole(clear, clear, false));
            // Clear of the rider model, the rider is drawn whole, head and all.
            assert!(own_rider_whole(clear + OWN_BODY_SWITCH, clear, false));
            // Hovering at the edge holds the current view: no flicker.
            let edge = clear + OWN_BODY_SWITCH * 0.5;
            assert!(own_rider_whole(edge, clear, true));
            assert!(!own_rider_whole(edge, clear, false));
            // Back near the eye, the first-person rig returns.
            assert!(!own_rider_whole(clear - 0.01, clear, true));
            // A lean that sweeps out and back switches once each way.
            let mut whole = false;
            let mut switches = 0;
            for step in (0..=40).chain((0..40).rev()) {
                let away = step as f32 * 0.04 + (step as f32 * 7.).sin() * 0.03;
                let next = own_rider_whole(away, clear, whole);
                switches += usize::from(next != whole);
                whole = next;
            }
            assert_eq!(switches, 2);
        }
        // The saddle's full wall lean takes the lens out of the rider.
        assert!(own_rider_whole(
            Vec3::new(0., 0.3, 1.5).length(),
            body_clearance(false),
            false
        ));
    }

    #[test]
    fn chase_yields_to_first_person_until_the_camera_clears_the_rider() {
        let mut frame = peck_session::Exhibition::new().frame().unwrap();
        frame.arena.map = ArenaId::Coop;
        let open = Vec3::new(0., 0.001, -39.);
        for (wall, yaw, foot_ticks) in [
            (Vec3::new(33.504, 0.001, -30.526), 29_350, 0),
            (Vec3::new(-43.014, 0.001, -50.875), 6_150, 40),
        ] {
            let aim = Input {
                yaw,
                ..Default::default()
            };
            frame.own.kit.foot_ticks = foot_ticks;
            for wide in [false, true] {
                let mut arm = ChaseArm::default();
                frame.own.pos = wall;
                assert!(arm.pose(&frame, aim, wide, 1.).is_none());

                frame.own.pos = open;
                assert!(arm.pose(&frame, aim, wide, 1.005).is_none());
                let (eye, target) = arm.pose(&frame, aim, wide, 1.25).unwrap();
                let pivot = frame.own.eye();
                assert!(graphics(eye).distance(pivot) > 1.47);
                assert!(graphics(target).distance(pivot + aim.direction() * 9.) < 0.001);
                assert!(!frame.arena.map.occluded(pivot, graphics(eye)));

                frame.own.pos = wall;
                assert!(arm.pose(&frame, aim, wide, 1.26).is_none());
            }
        }
    }

    #[test]
    fn fallen_view_clears_the_loose_bird_and_holds_when_it_moves() {
        let mut demo = peck_session::Exhibition::new();
        demo.step().unwrap();
        let mut s = demo.frame().unwrap();
        s.arena.map = ArenaId::Coop;
        s.own.hp = 0;
        s.own.pos = Vec3::new(41., 0.001, 55.);
        s.own.yaw = i16::MIN;
        s.own.hurt_side = -1;
        s.own.vel = Vec3::ZERO;
        s.own.kit.foot_ticks = 527;
        s.own.hurt_tick = 2712;
        s.others.clear();
        s.arena.objects = vec![peck_session::ObjectView {
            id: 45,
            kind: peck_session::ObjectKind::Bird,
            livery: 0,
            xyz: [5091, 0, 6969],
            yaw: 11934,
            velocity: [0; 3],
            life_left: 0,
        }];
        let bird = graphics(unpack(s.arena.objects[0].xyz) + Vec3::Y * 1.20);
        let mut shot = None;
        let mut first_eye = None;
        for age in 0..120 {
            s.tick = s.own.hurt_tick + age;
            s.own.dead = 120 - age as u8;
            let (eye, _, _) = fallen_camera(&s, &mut shot, false);
            assert!(eye.distance(*first_eye.get_or_insert(eye)) < 0.001);
            let rider = peck_session::Remote::from_rider(s.id, s.own, s.tick);
            let fall = impact::fall(s.arena.map, &s, &rider);
            for point in fallen_points(fall.joints(rider.hurt_age)) {
                let ray = point - eye;
                let t = ((bird - eye).dot(ray) / ray.length_squared()).clamp(0., 1.);
                assert!((eye + ray * t).distance(bird) > 0.70, "blocked at {age}");
            }
            if age == 60 {
                // Move the bird across this camera's opening sightline.
                let torso = graphics(s.own.pos + Vec3::Y * 0.78);
                let centre = graphics(eye.lerp(torso, 0.5));
                s.arena.objects[0].xyz = peck_session::pack(centre - Vec3::Y * 1.20);
            }
        }
        // A new knockout must choose again with the mount now blocking the old angle.
        s.own.hurt_tick += 300;
        s.tick = s.own.hurt_tick;
        s.own.dead = 120;
        let (eye, _, _) = fallen_camera(&s, &mut shot, false);
        assert!(eye.distance(first_eye.unwrap()) > 1.);
    }

    #[test]
    fn finish_shot_keeps_a_clear_sightline_between_result_panels() {
        let mut demo = peck_session::Exhibition::new();
        for _ in 0..180 {
            demo.step().unwrap();
            let mut frame = demo.frame().unwrap();
            for (mounted, crouched, height) in [
                (false, false, 0.91),
                (true, false, 1.32),
                (true, true, 0.77),
            ] {
                frame.own.kit.foot_ticks = if mounted { 0 } else { 60 };
                frame.own.crouched = crouched;
                let subject = graphics(frame.own.pos + Vec3::Y * height);
                for aspect in [4. / 3., 16. / 9., 21. / 9.] {
                    let (eye, target, fov) = finish_camera(&frame, aspect);
                    assert!(!frame.arena.map.occluded(graphics(eye), graphics(subject)));
                    let view = Mat4::look_at_rh(eye, target, Vec3::Y);
                    let lens = Mat4::perspective_rh(fov.to_radians(), aspect, 0.1, 500.);
                    let clip = lens * view * subject.extend(1.);
                    let x = 0.5 + clip.x / (2. * clip.w);
                    assert!(clip.w > 0. && (0.50..0.61).contains(&x), "{x}");
                }
            }
        }
    }
    #[test]
    fn fallen_jockey_stays_visible_from_one_camera_position_through_respawn() {
        let mut demo = peck_session::Exhibition::new();
        demo.step().unwrap();
        let mut s = demo.frame().unwrap();
        s.own.hp = 0;
        s.own.kit.foot_ticks = 60;
        s.own.hurt_tick = 100;
        s.own.vel = Vec3::ZERO;
        for (map, pos, yaw, side) in [
            (ArenaId::Coop, Vec3::new(33.485, 0.001, -30.481), 25573, -1),
            (
                ArenaId::RedGorge,
                Vec3::new(27.710, 0.782, -39.568),
                -17847,
                -1,
            ),
            (
                ArenaId::Thornwatch,
                Vec3::new(-25.481, 0.001, -28.519),
                14079,
                1,
            ),
        ] {
            s.arena.map = map;
            s.own.pos = pos;
            s.own.yaw = yaw;
            s.own.hurt_side = side;
            let mut first_eye = None;
            let mut shot = None;
            for age in 0..120 {
                s.tick = s.own.hurt_tick + age;
                s.own.dead = 120 - age as u8;
                let (eye, target, fov) = fallen_camera(&s, &mut shot, false);
                assert!(eye.distance(*first_eye.get_or_insert(eye)) < 0.001);
                let vp = Mat4::perspective_rh(fov.to_radians(), 4. / 3., 0.1, 500.)
                    * Mat4::look_at_rh(eye, target, Vec3::Y);
                let rider = peck_session::Remote::from_rider(s.id, s.own, s.tick);
                let fall = impact::fall(map, &s, &rider);
                for at in fallen_points(fall.joints(rider.hurt_age)) {
                    let clip = vp * at.extend(1.);
                    assert!(clip.w > 0. && clip.x.abs() < clip.w && clip.y.abs() < clip.w);
                    assert!(
                        !map.occluded(graphics(eye), graphics(at)),
                        "{map:?} tick {age}"
                    );
                }
            }
        }
    }

    #[test]
    fn reduced_camera_motion_holds_the_death_view_still_and_wide_enough_for_the_fall() {
        let mut demo = peck_session::Exhibition::new();
        demo.step().unwrap();
        let mut s = demo.frame().unwrap();
        s.arena.map = ArenaId::Coop;
        s.arena.objects.clear();
        s.others.clear();
        s.own.hp = 0;
        s.own.kit.foot_ticks = 40;
        s.own.pos = Vec3::new(0., 0.001, -39.);
        s.own.hit_by = Weapon::Egg;
        s.own.hurt_bearing = 5000;
        s.own.hurt_tick = 900;
        s.own.vel = Vec3::ZERO;
        let (mut calm_shot, mut shot) = (None, None);
        let mut held = None;
        let mut last = None;
        let mut widest_step = 0.0_f32;
        for age in 0..120 {
            s.tick = s.own.hurt_tick + age;
            s.own.dead = 120 - age as u8;
            let (eye, target, fov) = fallen_camera(&s, &mut calm_shot, true);
            let (e, t, f) = *held.get_or_insert((eye, target, fov));
            assert!(eye.distance(e) < 1e-4 && target.distance(t) < 1e-4 && (fov - f).abs() < 1e-3);
            // The wide lens still holds every joint of the body, at every tick.
            let rider = peck_session::Remote::from_rider(s.id, s.own, s.tick);
            let fall = impact::fall(s.arena.map, &s, &rider);
            let vp = Mat4::perspective_rh(fov.to_radians(), 16. / 9., 0.1, 500.)
                * Mat4::look_at_rh(eye, target, Vec3::Y);
            for p in fall.joints(rider.hurt_age) {
                let clip = vp * p.extend(1.);
                assert!(
                    clip.w > 0. && clip.y.abs() < clip.w,
                    "joint off screen at {age}"
                );
            }
            // The ordinary view follows the body, but smoothly: no tick lurches.
            let (_, follow, _) = fallen_camera(&s, &mut shot, false);
            if let Some(previous) = last {
                widest_step = widest_step.max(follow.distance(previous));
            }
            last = Some(follow);
        }
        assert!(
            widest_step < 0.5,
            "the aim jumped {widest_step} m in one tick"
        );
    }

    #[test]
    fn knockout_camera_keeps_the_jockey_in_profile_through_the_roll_and_landing() {
        let mut demo = peck_session::Exhibition::new();
        demo.step().unwrap();
        let mut s = demo.frame().unwrap();
        s.arena.map = ArenaId::RedGorge;
        s.arena.objects.clear();
        s.others.clear();
        s.own.hp = 0;
        s.own.kit.foot_ticks = 25;
        s.own.hurt_tick = 1;
        for (pos, yaw, side, velocity) in [
            (
                Vec3::new(-23.395, 12.169, 35.340),
                4218,
                -1,
                Vec3::new(-0.75, -2.7, 3.22),
            ),
            (
                Vec3::new(-13.738, 7.773, 18.786),
                27649,
                -1,
                Vec3::new(-5.788, -11.90, -1.767),
            ),
            (
                Vec3::new(-36.947, 1.957, 54.448),
                -32527,
                1,
                Vec3::new(-1.72, -2.7, 3.09),
            ),
        ] {
            s.own.pos = pos;
            s.own.yaw = yaw;
            s.own.hurt_side = side;
            s.own.vel = velocity;
            let mut shot = None;
            for age in 0..120 {
                s.tick = s.own.hurt_tick + age;
                s.own.dead = 120 - age as u8;
                let (eye, target, fov) = fallen_camera(&s, &mut shot, false);
                let vp = Mat4::perspective_rh(fov.to_radians(), 1200. / 720., 0.1, 500.)
                    * Mat4::look_at_rh(eye, target, Vec3::Y);
                let rider = peck_session::Remote::from_rider(s.id, s.own, s.tick);
                let fall = impact::fall(s.arena.map, &s, &rider);
                let [feet, _, head] = fallen_points(fall.joints(rider.hurt_age));
                let pixel = |at: Vec3| vp.project_point3(at) * Vec3::new(600., 360., 0.);
                assert!(pixel(feet).distance(pixel(head)) > 100., "{pos} at {age}");
            }
        }
    }

    #[test]
    fn finish_shot_keeps_the_feet_and_head_in_frame_near_cover() {
        let mut demo = peck_session::Exhibition::new();
        demo.step().unwrap();
        let mut frame = demo.frame().unwrap();
        frame.own.kit.foot_ticks = 0;
        frame.own.crouched = false;
        for (map, position, yaw) in [
            (ArenaId::Coop, Vec3::new(-0.918, 0.880, 0.273), -32668),
            (ArenaId::RedGorge, Vec3::new(3.707, 3.174, 47.217), 4477),
            (
                ArenaId::Thornwatch,
                Vec3::new(-24.581, 2.205, -39.822),
                5470,
            ),
        ] {
            frame.arena.map = map;
            frame.own.pos = position;
            frame.own.yaw = yaw;
            for aspect in [4. / 3., 16. / 9., 21. / 9.] {
                let (eye, target, fov) = finish_camera(&frame, aspect);
                let view = Mat4::look_at_rh(eye, target, Vec3::Y);
                let lens = Mat4::perspective_rh(fov.to_radians(), aspect, 0.1, 500.);
                for height in [0.04, 2.4] {
                    let clip = lens * view * graphics(position + Vec3::Y * height).extend(1.);
                    assert!(clip.w > 0. && clip.y.abs() < clip.w, "{map:?} {height}");
                }
            }
        }
    }

    #[test]
    fn broadcast_keeps_a_live_rider_visible_in_both_shots() {
        let mut demo = Opening::new().unwrap();
        let mut subjects = std::collections::BTreeSet::new();
        let (mut near, mut far) = (f32::MAX, 0.0_f32);
        let mut title_ticks = 0;
        let mut previous = None;
        let mut livery = None;
        for tick in 1..OPENING_END {
            let s = demo.frame().unwrap();
            if let Some(last) = livery.replace(s.own.livery)
                && tick != OPENING_CUT
            {
                assert_eq!(last, s.own.livery, "costume change at {tick}");
            }
            assert_eq!(s.tick, tick);
            assert_eq!(s.id, if tick < OPENING_CUT { 1007 } else { 1008 });
            assert!(s.own.speed() >= 7.9 && s.own.kit.foot_ticks == 0);
            assert_eq!(demo.step().unwrap(), tick + 1 == OPENING_END);
            subjects.insert(s.id);
            assert_eq!(s.others.len(), 8);
            assert!(s.others.iter().any(|r| r.id == s.id && r.hp > 0));
            let (eye, target, _) = opening_camera(&s);
            let arm = graphics(eye) - (s.own.pos + Vec3::Y * 1.22);
            assert!(
                arm.distance(opening_arm(tick)) < 0.001,
                "camera hit cover at {tick}"
            );
            if let Some(last) = previous.replace(arm)
                && tick != OPENING_CUT
            {
                assert!(arm.distance(last) < 0.05, "unexpected camera cut at {tick}");
            }
            // Leave room for the foreground rider's silhouette. A clear
            // centre ray alone still put a second rider through the saddle.
            let dir = (target - eye).normalize();
            let right = dir.cross(Vec3::Y).normalize();
            let up = right.cross(dir);
            for other in s.others.iter().filter(|r| r.id != s.id && r.hp > 0) {
                let to = graphics(other.position() + Vec3::Y * 1.22) - eye;
                let depth = to.dot(dir);
                if depth > 0. {
                    let delta = to.dot(right).hypot(0.64 * to.dot(up)) / depth;
                    assert!(
                        delta > 1.03 / arm.length() + 1.2 / depth,
                        "rider {} behind subject at {tick}",
                        other.id
                    );
                }
            }
            assert!(
                !s.arena.map.occluded(graphics(eye), graphics(target)),
                "blocked on tick {}",
                s.tick
            );
            if opening_title_visible(&s) {
                title_ticks += 1;
                let head = s.own.pos + Vec3::Y * 2.25;
                let forward = Input {
                    yaw: s.own.yaw,
                    ..Default::default()
                }
                .direction();
                let beak = s.own.pos + Vec3::Y * 1.22 + forward * 0.9;
                let space = beak + forward * 1.9;
                for at in [head, beak, space] {
                    assert!(!s.arena.map.occluded(graphics(eye), at), "tick {}", s.tick);
                }
            }
            let range = eye.distance(target);
            near = near.min(range);
            far = far.max(range);
        }
        assert!(subjects.len() >= 2 && near > 1.4 && far < 9.);
        assert!(
            title_ticks == OPENING_CUT - 1,
            "title has only {title_ticks} clear ticks"
        );
        println!(
            "312 broadcast ticks, {} subjects, lens {:.2}–{:.2} m from its subject",
            subjects.len(),
            near,
            far
        );
    }

    #[test]
    fn home_holds_the_selected_rider_in_reduced_motion() {
        let mut menu = crate::finale::Finale::default();
        let first = menu.lounge(0, 0., true).unwrap();
        let later = menu.lounge(2, 8., true).unwrap();
        assert_eq!(first.clock, later.clock);
        assert_eq!(first.frame.own.pos, later.frame.own.pos);
        assert_eq!(first.frame.others[0].livery, 0);
        assert_eq!(later.frame.others[0].livery, 2);
        assert!(menu.lounge(2, 8., false).unwrap().clock > later.clock);
    }

    // Sample the idle loop including the bill, moving plumes and all headwear,
    // even kit hidden by the default livery.
    fn home_mount_silhouette(rider: &peck_session::Remote) -> Vec<Vec3> {
        let yaw = f32::from(rider.yaw) * std::f32::consts::PI / 32768.;
        let model = Mat4::from_translation(graphics(rider.position()))
            * Mat4::from_rotation_y(std::f32::consts::PI - yaw)
            * Mat4::from_scale(Vec3::splat(2.12));
        let mut silhouette = Vec::new();
        for (_, bytes) in BIRDS {
            let asset = crate::assets::load_bird(bytes, 64).unwrap();
            let world = model * asset.fit;
            let idle = asset
                .clips
                .iter()
                .position(|c| c.name == "Paddock")
                .unwrap();
            let mut palette = Vec::new();
            for phase in [0., 0.25, 0.5, 0.75] {
                asset.pose(Some(idle), phase * asset.clips[idle].duration, &mut palette);
                for v in &asset.vertices {
                    let mut at = Vec3::ZERO;
                    for (joint, weight) in v.joints.into_iter().zip(v.weights) {
                        if weight > 0. {
                            at +=
                                palette[usize::from(joint)].transform_point3(v.pos.into()) * weight;
                        }
                    }
                    silhouette.push(world.transform_point3(at));
                }
            }
        }
        silhouette
    }

    #[test]
    fn graphics_preview_keeps_the_full_mount_beside_the_sloping_panel() {
        let shot = crate::finale::Finale::default().quality_preview(0).unwrap();
        let silhouette = home_mount_silhouette(&shot.frame.others[0]);
        for (w, h) in [
            (1280., 720.),
            (660., 440.),
            (960., 720.),
            (660., 1100.),
            (2560., 1080.),
        ] {
            let screen = egui::vec2(w, h);
            let scale = crate::ui::interface_scale(screen, false);
            let pan = crate::ui::backdrop_pan(crate::ui::Page::Advanced, screen);
            let (eye, target, fov) = quality_camera(&shot.frame, w / h, pan);
            let matrix = Mat4::from_translation(Vec3::X * pan)
                * projection(fov, w / h)
                * Mat4::look_at_rh(eye, target, Vec3::Y);
            for &at in &silhouette {
                let p = matrix.project_point3(at);
                let x = w * (1. + p.x) * 0.5;
                let panel = (523. - 78. * (1. - p.y) * 0.5) * scale;
                assert!(
                    x > panel + 4. && x < w - 4. && p.y.abs() < 0.96,
                    "{w}x{h} {p} panel {panel} x {x}"
                );
            }
        }
    }

    #[test]
    fn home_rider_fits_between_the_cards() {
        // Use the real Home shot. A fixture with a single podium stand missed
        // riders prepared behind the paper card and the weekly challenges.
        let shot = crate::finale::Finale::default()
            .lounge(0, 3., false)
            .unwrap();
        assert!(matches!(shot.camera, Camera::Home));
        let frame = shot.frame;
        assert_eq!(frame.others.len(), 1);
        let rider = &frame.others[0];
        assert_eq!((rider.id, rider.livery), (frame.id, frame.own.livery));
        assert!(rider.mounted && rider.speed == 0);
        let silhouette = home_mount_silhouette(rider);
        for (w, h, min_height) in [
            (1280., 720., 0.60),
            (1080., 648., 0.55),
            (660., 440., 0.40),
            (640., 360., 0.60),
            (660., 1100., 0.10),
            (2560., 1080., 0.60),
        ] {
            let left = -crate::ui::backdrop_pan(crate::ui::Page::Home, egui::vec2(w, h));
            let (min, max) = crate::ui::home_backdrop_gap(left);
            for sway in [-HOME_SWAY, 0., HOME_SWAY] {
                let ((eye, target, fov), pan) = home_camera(&frame, w / h, left, sway);
                let matrix = Mat4::from_translation(Vec3::X * pan)
                    * projection(fov, w / h)
                    * Mat4::look_at_rh(eye, target, Vec3::Y);
                let mut low = Vec3::splat(f32::INFINITY);
                let mut high = Vec3::splat(f32::NEG_INFINITY);
                for &at in &silhouette {
                    let p = matrix.project_point3(at);
                    low = low.min(p);
                    high = high.max(p);
                }
                assert!(
                    low.x > 2. * min - 1. && high.x < 2. * max - 1.,
                    "{w}x{h} {low} {high}"
                );
                // Leave room for the update chip above and the foot shadow below.
                assert!(low.y > -0.86 && high.y < 0.76, "{w}x{h} {low} {high}");
                let height = (high.y - low.y) * 0.5;
                assert!(height > min_height, "{w}x{h} {height}");
                // The bill should lead left towards Ride, clear of the rider's face.
                let forward = Input {
                    yaw: rider.yaw,
                    ..Default::default()
                }
                .direction();
                let face = rider.position() + Vec3::Y * 2.;
                let bill = matrix.project_point3(graphics(face + forward * 0.8));
                let lead = (matrix.project_point3(graphics(face)).x - bill.x) * w * 0.5;
                assert!(lead > height * h * 0.2, "{w}x{h} {lead}");
                for offset in [
                    Vec3::Y * 0.06,
                    Vec3::Y * 2.4,
                    Vec3::new(0., 1.3, 1.0),
                    Vec3::new(0., 1.3, -0.9),
                ] {
                    let at = frame.own.pos + offset;
                    assert!(!frame.arena.map.occluded(graphics(eye), at), "{w}x{h} {at}");
                    let point = matrix.project_point3(graphics(at));
                    let x = (point.x + 1.) * 0.5;
                    assert!(
                        (min..max).contains(&x) && point.y.abs() < 1.,
                        "{w}x{h} {point}"
                    );
                }
            }
        }
    }

    #[test]
    fn reduced_opening_holds_the_rider_and_camera_across_the_cut() {
        let mut demo = Opening::new().unwrap();
        demo.step().unwrap();
        let first = demo.frame().unwrap();
        let rider = (first.id, first.own.livery);
        let still = quiet_opening(&first, rider);
        for _ in 1..200 {
            demo.step().unwrap();
        }
        let second = demo.frame().unwrap();
        assert_ne!(first.id, second.id);
        let later = quiet_opening(&second, rider);
        assert_eq!(still.own.pos, later.own.pos);
        assert_eq!(quiet_opening_camera(&still), quiet_opening_camera(&later));
        assert_eq!((later.others[0].id, later.others[0].livery), rider);
        assert_eq!(later.others[0].speed, 0);
        assert!(later.arena.objects.is_empty());
    }
}

#[cfg(test)]
mod mount_tests {
    use super::*;

    #[test]
    fn getting_back_on_eases_the_eye_into_the_saddle() {
        let mut blend = MountBlend::default();
        let foot = Vec3::new(0., 0.9, 0.);
        let saddle = Vec3::new(1.5, 1.4, 0.);
        assert_eq!(blend.eye(7, true, true, foot, 10.), foot);
        // The frame the rules put the rider in the saddle still starts from the old eye.
        let first = blend.eye(7, false, true, saddle, 10.01);
        assert!(first.distance(foot) < 0.1, "{first}");
        let middle = blend.eye(7, false, true, saddle, 10.01 + MOUNT_BLEND / 2.);
        // Halfway across, and lifted above the straight line by the hop.
        assert!(
            middle.x > 0.4 && middle.x < 1.1 && middle.y > (foot.y + saddle.y) / 2. + 0.1,
            "{middle}"
        );
        assert_eq!(
            blend.eye(7, false, true, saddle, 10.02 + MOUNT_BLEND),
            saddle
        );
    }

    #[test]
    fn a_new_rider_or_a_knockout_does_not_blend() {
        let mut blend = MountBlend::default();
        blend.eye(7, true, true, Vec3::ZERO, 1.);
        let other = Vec3::new(9., 1.4, 9.);
        assert_eq!(blend.eye(8, false, true, other, 1.01), other);
        blend.eye(8, true, true, Vec3::ZERO, 2.);
        assert_eq!(blend.eye(8, false, false, other, 2.01), other);
    }

    #[test]
    fn a_nearby_bird_turns_to_face_its_rider_on_foot() {
        let mut s = peck_session::Exhibition::new().frame().expect("frame");
        s.own.hp = 100;
        s.own.kit.foot_ticks = 30;
        s.own.pos = peck_session::Vec3::ZERO;
        s.own.yaw = (1.0_f32 * 10430.378) as i16;
        let near = peck_session::Vec3::new(1., 0., 0.);
        let far = peck_session::Vec3::new(10., 0., 0.);
        assert!((facing_rider(&s, near, -2.) - 1.).abs() < 1e-3);
        assert_eq!(facing_rider(&s, far, -2.), -2.);
        s.own.kit.foot_ticks = 0;
        assert_eq!(facing_rider(&s, near, -2.), -2.);
    }
}

#[cfg(test)]
mod kill_punch_tests {
    use super::*;
    use peck_session::{Game, Rules};

    #[test]
    fn a_kill_punches_in_briefly_and_never_with_reduce_motion() {
        let mut s = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            8,
        )
        .snapshot(1001)
        .unwrap();
        s.own.vel = Vec3::new(22., 0., 0.);
        s.tick = 500;
        s.last_frag.tick = 0;
        assert_eq!(kill_punch(&s, true), 0., "no kill, no punch");
        s.last_frag.tick = 500;
        let curve: Vec<f32> = (0..30)
            .map(|age| {
                s.tick = 500 + age;
                kill_punch(&s, true)
            })
            .collect();
        // In, held for the hit-stop, out, and gone within 0.4 s.
        assert!(curve[0] > 0. && curve[0] < 1.);
        assert!(curve[2..6].iter().all(|&k| k == 1.));
        assert!(curve[6..24].windows(2).all(|w| w[1] <= w[0]));
        assert!(curve[24..].iter().all(|&k| k == 0.));
        // Reduce motion keeps the camera still.
        s.tick = 503;
        assert_eq!(kill_punch(&s, false), 0.);
        // Faster kills punch harder.
        s.own.vel = Vec3::new(5., 0., 0.);
        assert!(kill_punch(&s, true) < 1.);
        s.own.vel = Vec3::new(31., 0., 0.);
        assert!(kill_punch(&s, true) > 1.);
        // Thrown since the kill: the unseat takes over.
        s.last_unseat = 502;
        assert_eq!(kill_punch(&s, true), 0.);
    }

    /// The punch and the victim's hit-stop are their own beat: Shake does
    /// not enter them, and the hold is about 67 ms.
    #[test]
    fn the_kill_beat_ignores_shake() {
        let hold = f32::from(VICTIM_HOLD) / peck_session::HZ as f32;
        assert!((0.06..=0.08).contains(&hold), "{hold} s");
        assert_eq!(held_age(0), 0);
        assert_eq!(held_age(VICTIM_HOLD), 0);
        assert_eq!(held_age(VICTIM_HOLD + 5), 5);
        // At default settings the punch is full strength.
        let mut s = Game::new(
            Rules {
                bots: 1,
                ..Default::default()
            },
            8,
        )
        .snapshot(1001)
        .unwrap();
        s.own.vel = Vec3::new(22., 0., 0.);
        s.last_frag.tick = 500;
        s.tick = 503;
        assert_eq!(kill_punch(&s, true), 1.);
    }
}
