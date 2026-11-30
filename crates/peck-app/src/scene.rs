#[path = "combat_fx.rs"]
mod combat_fx;
#[path = "impact.rs"]
mod impact;
#[path = "marshal_board.rs"]
mod marshal_board;
use bytemuck::{Pod, Zeroable};
use character_render::{CharDraw, CharView, CharacterAsset, CharacterRenderer};
use combat_fx::Shot;
use glam::{Mat4, Vec3};
use peck_session::ArenaId;
use peck_session::{GATES, Input, Snapshot, unpack};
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
struct Mount {
    clips: crate::gait::MountClips,
    body_mask: u64,
    kit_masks: [[u64; 3]; 3],
    toes: [usize; 2],
    pupils: [usize; 2],
    eye_node: usize,
    eye_rest_inverse: Mat4,
    asset: CharacterAsset,
    handle: usize,
    saddle: usize,
    saddle_basis_inverse: Mat4,
    bit: Vec3,
}
impl Mount {
    fn parts(&self, livery: u64) -> u64 {
        let a = peck_session::Appearance::unpack(livery);
        self.body_mask
            | self.kit_masks[0][a.headwear]
            | self.kit_masks[1][a.eyewear]
            | self.kit_masks[2][a.neckwear]
    }
}
pub const CREST: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/crest.png"));
pub const DEPTH: wgpu::TextureFormat = wgpu::TextureFormat::Depth32Float;
pub fn graphics(p: Vec3) -> Vec3 {
    Vec3::new(p.x, p.y, -p.z)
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

pub fn check_arena() -> Result<(), String> {
    ArenaId::ALL
        .into_iter()
        .try_for_each(|id| arena_vertices(id).map(|_| ()))
}
fn arena_vertices(map: ArenaId) -> Result<Vec<Vertex>, String> {
    let doc = crate::assets::document(match map {
        ArenaId::Coop => ARENA,
        ArenaId::RedGorge => include_bytes!("../../../assets/runtime/red-gorge.glb"),
        ArenaId::Thornwatch => include_bytes!("../../../assets/runtime/thornwatch.glb"),
    })?;
    let blob = doc.blob.as_deref().ok_or("Empty arena GLB")?;
    let mut v = Vec::new();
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
            let (kind, color) = match primitive.material().name() {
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
                name => return Err(format!("Unmapped arena material {name:?}")),
            };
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
            if indices.len() % 3 != 0 || indices.iter().any(|&i| i as usize >= positions.len()) {
                return Err("Invalid triangle indices".into());
            }
            let surf_bank = hull.name.to_ascii_lowercase().contains("surf");
            let ink = !matches!(
                hull.kind,
                "floor" | "net" | "oval" | "canyon_floor" | "savanna_floor"
            );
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
    if v.is_empty() {
        return Err("Arena contains no triangles".into());
    }
    Ok(v)
}
#[path = "stadium.rs"]
mod stadium;
#[path = "track_shadow.rs"]
mod track_shadow;
fn mesh(map: ArenaId) -> Result<Vec<Vertex>, String> {
    let mut v = arena_vertices(map)?;
    if map == ArenaId::Coop {
        stadium::dress(&mut v);
    } else {
        stadium::landscape(&mut v, map);
    }
    Ok(v)
}
#[derive(Clone, Copy)]
struct Reaction {
    hp: u8,
    side: f32,
    mounted: bool,
    hit: u32,
    buck: u32,
    seen: u32,
}
fn shown_weapon(
    held: peck_session::Weapon,
    fired: peck_session::Weapon,
    shot: u32,
    now: u32,
) -> peck_session::Weapon {
    if shot > 0 && now.saturating_sub(shot) < 7 && fired.ammo() > 0 {
        fired
    } else {
        held
    }
}
fn spent_egg(weapon: peck_session::Weapon, fired: u32, now: u32) -> bool {
    weapon == peck_session::Weapon::Egg && fired > 0 && now.saturating_sub(fired) < 24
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
    Rider(Option<Input>),
    Trackside,
    Chase,
    RideChase(Input, bool),
    Preview(ArenaId),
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
fn opening_camera(s: &Snapshot) -> (Vec3, Vec3, f32) {
    let focus = s.own.pos + Vec3::Y * 1.10;
    let tick = s.tick as f32;
    // Fixed dolly directions keep the picture steady when a bot snaps its aim.
    let offset = if s.tick < 153 {
        let t = (tick / 153.).clamp(0., 1.);
        Vec3::new(-4.7 - t, 0.38 + t * 0.60, 3.2 - t * 2.7)
    } else {
        let t = ((tick - 153.) / 159.).clamp(0., 1.);
        Vec3::new(4.5 + t * 1.5, 1.15 + t * 0.45, -3.6 + t * 0.9)
    };
    camera_arm(s, focus, offset, 47.)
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
fn ride_chase(s: &Snapshot, aim: Input, wide: bool, fov: f32) -> (Vec3, Vec3, f32) {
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
    (
        graphics(eye + offset * fraction),
        graphics(eye + dir * 9.),
        fov,
    )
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
    group: wgpu::BindGroup,
    world: wgpu::Buffer,
    count: u32,
    full_count: u32,
}
struct Footprint {
    point: Vec3,
    back: Vec3,
    birth: f32,
    side: f32,
}
pub struct Scene {
    boards: marshal_board::Boards,
    show_boards: bool,
    footprints: Vec<Footprint>,
    pub planted_side: Option<usize>,
    strides: crate::gait::Strides,
    wings: std::collections::BTreeMap<u64, crate::gait::Wings>,
    maps: Vec<MapMesh>,
    map: ArenaId,
    reactions: std::collections::BTreeMap<u64, Reaction>,
    pipe: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    paddock: bool,
    dynamic: wgpu::Buffer,
    dyn_count: u32,
    fx_end: u32,
    fx_pipe: wgpu::RenderPipeline,
    fx_group: wgpu::BindGroup,
    chars: CharacterRenderer,
    mounts: Vec<Mount>,
    gear: crate::equipment::Equipment,

    pub matrix: Mat4,
}
impl Scene {
    pub fn new(
        d: &wgpu::Device,
        q: &wgpu::Queue,
        format: wgpu::TextureFormat,
        texture_limit: u32,
    ) -> Result<Self, String> {
        let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("course paint"),
            source: wgpu::ShaderSource::Wgsl(include_str!("course.wgsl").into()),
        });
        let attributes =
            wgpu::vertex_attr_array![0=>Float32x3,1=>Float32x3,2=>Float32x3,3=>Float32,4=>Unorm8x4];
        let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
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
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let uniform = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 272,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let fx_pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("emissive combat effects"),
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
                entry_point: Some("energy_fs"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState::ALPHA_BLENDING),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            primitive: Default::default(),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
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
        let wrap = d.create_sampler(&wgpu::SamplerDescriptor {
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });
        let mut maps = Vec::new();
        for map in ArenaId::ALL {
            let mut v = mesh(map)?;
            let count = v.len() as u32;
            if map == ArenaId::Coop {
                stadium::paddock(&mut v);
            }
            let world = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some("arena"),
                contents: bytemuck::cast_slice(&v),
                usage: wgpu::BufferUsages::VERTEX,
            });
            let (sun_atlas, sun_sampler) = track_shadow::bake(d, q, &world, count);
            let group = d.create_bind_group(&wgpu::BindGroupDescriptor {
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
                        resource: wgpu::BindingResource::TextureView(&sun_atlas),
                    },
                    wgpu::BindGroupEntry {
                        binding: 2,
                        resource: wgpu::BindingResource::Sampler(&sun_sampler),
                    },
                ],
            });
            maps.push(MapMesh {
                group,
                world,
                count,
                full_count: v.len() as u32,
            });
        }
        let dynamic = d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 1 << 22,
            usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let mut chars = CharacterRenderer::with_capacity(d, q, format, DEPTH, 1, 256);
        chars.ensure_samples(d, 1);
        let mut mounts = Vec::new();
        for (_, bytes) in BIRDS.into_iter().chain(LODS) {
            let mut asset = crate::assets::load_bird(bytes, texture_limit)?;
            asset.assign_tint_slots(|s| match s {
                "back" | "chest" | "mantle" | "copper" => Some(0),
                "strap" => Some(1),
                _ => None,
            });
            let saddle = asset.node_index("anchor_saddle").ok_or("missing saddle")?;
            let mut saddle_basis = asset.node_transform(&asset.rest_pose(), saddle);
            saddle_basis.w_axis = glam::Vec4::W;
            let saddle_basis_inverse = saddle_basis.inverse();
            let handle = chars.load(d, q, &asset);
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
            let eye_node = asset.node_index("anchor_eyes").ok_or("Missing eye joint")?;
            let eye_rest_inverse = asset.node_transform(&asset.rest_pose(), eye_node).inverse();
            mounts.push(Mount {
                toes: [
                    asset.node_index("toe_L").ok_or("missing left toe")?,
                    asset.node_index("toe_R").ok_or("missing right toe")?,
                ],
                body_mask,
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
                eye_rest_inverse,
                clips: crate::gait::MountClips::new(&asset)?,
                bit,
                asset,
                saddle,
                saddle_basis_inverse,
                handle,
            });
        }
        let gear = crate::equipment::Equipment::load(d, q, &mut chars, texture_limit)?;
        Ok(Self {
            gear,
            mounts,
            reactions: Default::default(),
            boards: marshal_board::Boards::new(d),
            show_boards: false,
            strides: Default::default(),
            wings: Default::default(),
            footprints: Vec::new(),
            planted_side: None,
            pipe,
            maps,
            map: ArenaId::Coop,
            uniform,
            paddock: false,
            dynamic,
            dyn_count: 0,
            fx_end: 0,
            fx_pipe,
            fx_group,
            chars,

            matrix: Mat4::IDENTITY,
        })
    }
    pub fn clear_motion_history(&mut self) {
        self.reactions.clear();
        self.wings.clear();
        self.strides = Default::default();
        self.footprints.clear();
        self.planted_side = None;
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
        self.map = match camera {
            Camera::Preview(map) => map,
            _ => f.map_or(ArenaId::Coop, |s| s.arena.map),
        };
        let preview = matches!(camera, Camera::Preview(_));
        let (aim, cinematic) = match camera {
            Camera::Rider(aim) => (aim, false),
            Camera::Trackside
            | Camera::Opening
            | Camera::Chase
            | Camera::RideChase(_, _)
            | Camera::Preview(_) => (None, true),
        };
        let (w, h) = size;
        let mut dyns = vec![];
        let mut rays = Vec::new();
        let mut shadows = Vec::new();
        let mut flashes = Vec::new();
        let mut birds = vec![];
        let mut props = vec![];
        let mut lights = Vec::new();
        let mut riding_view = None;
        let mut first_person_pose = Vec::new();
        self.strides.retain_visible(clock);
        self.planted_side = None;
        self.paddock = f.is_none() && !preview;
        self.show_boards = f.is_some();
        let (eye, focus, fov) = if let Some(s) = f {
            self.wings.retain(|_, wings| wings.visible(s.tick));
            let mut eye = graphics(s.own.eye());
            self.reactions
                .retain(|_, r| r.seen <= s.tick && s.tick - r.seen < 120);
            if s.own.shot > 0 && s.tick.saturating_sub(s.own.shot) < 6 {
                let kick = (1. - s.tick.saturating_sub(s.own.shot) as f32 / 6.) * settings.shake;
                eye += Vec3::new((clock * 65.).sin() * 0.024, 0.045, 0.) * kick;
            }
            let aim = aim.unwrap_or(Input {
                yaw: s.own.yaw,
                pitch: s.own.pitch,
                ..Default::default()
            });
            if s.own.hurt_tick > 0 && !cinematic {
                let age = s.tick.saturating_sub(s.own.hurt_tick) as f32 / 19.;
                let recoil = (1. - age).clamp(0., 1.).powi(2) * settings.shake;
                let side = graphics(aim.direction()).cross(Vec3::Y).normalize_or_zero();
                eye += (side * f32::from(s.own.hurt_side) * 0.18 - Vec3::Y * 0.13) * recoil;
            }
            if settings.shadows > 0 {
                if s.own.shot > 0 && s.tick.saturating_sub(s.own.shot) < 8 {
                    lights.push((
                        eye,
                        crate::equipment::weapon_color(s.own.kit.last_weapon),
                        4.,
                    ));
                }
                for o in &s.arena.objects {
                    if o.kind == peck_session::ObjectKind::Explosion {
                        lights.push((
                            graphics(peck_session::unpack(o.xyz)) + Vec3::Y * 0.35,
                            [1., 0.60, 0.15],
                            6.,
                        ));
                    }
                }
                for r in &s.others {
                    if r.last_shot > 0 && s.tick.saturating_sub(r.last_shot) < 8 {
                        lights.push((
                            graphics(r.position()) + Vec3::Y * 1.7,
                            crate::equipment::weapon_color(r.weapon),
                            4.,
                        ));
                    }
                }
            }
            for other in &s.others {
                let reaction = self.reactions.entry(other.id).or_insert(Reaction {
                    hp: other.hp,
                    side: 1.,
                    mounted: other.mounted,
                    hit: 0,
                    buck: 0,
                    seen: s.tick,
                });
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
                let hurt = reaction.hit > 0 && s.tick.saturating_sub(reaction.hit) < 20;
                let buck = reaction.buck > 0 && s.tick.saturating_sub(reaction.buck) < 30;
                let age = s.tick.saturating_sub(reaction.hit);
                if reaction.hit > 0 && age < 32 {
                    impact::contact(&mut dyns, other, age, settings.effects);
                }
                let falling = other.hp == 0 && other.hurt_age < 120;
                if falling {
                    let pos = impact::landing(self.map, other, true);
                    let heading = std::f32::consts::PI - f32::from(other.yaw) / 10430.378;
                    let mut rider = self.gear.jockey(
                        other.livery,
                        Vec3::ZERO,
                        0.,
                        2,
                        (age as usize * 12 / 34).min(11),
                    );
                    rider.model = Mat4::from_translation(pos)
                        * Mat4::from_rotation_y(heading)
                        * impact::roll(age, reaction.side, true)
                        * rider.model;
                    ground_shadow(
                        &mut shadows,
                        Some(self.map),
                        pos,
                        heading,
                        1.02,
                        settings.shadows,
                    );
                    props.push(rider);
                }
                if other.hp > 0 && !other.mounted {
                    let pace = f32::from(other.speed) / 7.;
                    let (clip, frame) = if buck {
                        let start = reaction.buck;
                        (2, (s.tick.saturating_sub(start) as usize * 12 / 30).min(11))
                    } else if pace < 0.5 {
                        (3, 0)
                    } else {
                        let stride = self.strides.advance(other.id, clock, pace, 0.86);
                        (1, (stride.phase * 12.) as usize)
                    };
                    ground_shadow(
                        &mut shadows,
                        Some(self.map),
                        graphics(other.position()),
                        other.yaw as f32 / 10430.378,
                        0.92,
                        settings.shadows,
                    );
                    let mut rider = self.gear.jockey(
                        other.livery,
                        graphics(other.position()),
                        std::f32::consts::PI - other.yaw as f32 / 10430.378,
                        clip,
                        frame,
                    );
                    rider.model *= impact_pose(reaction, s.tick);
                    let palm = self.gear.palm(&rider, other.livery, clip, frame);
                    let aim = graphics(
                        Input {
                            yaw: other.yaw,
                            pitch: other.pitch,
                            ..Default::default()
                        }
                        .direction(),
                    );
                    let shot =
                        Shot::recent(other.weapon, unpack(other.end), other.last_shot, s.tick);
                    if let Some((item, muzzle)) = self.gear.held(
                        shown_weapon(other.held, other.weapon, other.last_shot, s.tick),
                        palm,
                        aim,
                        0.62,
                        spent_egg(other.weapon, other.last_shot, s.tick),
                    ) {
                        if other.held == peck_session::Weapon::Zap {
                            combat_fx::zap_charge(
                                &mut rays,
                                &mut flashes,
                                item.model,
                                other.charge,
                                s.tick,
                                f32::from(other.speed) / 7.,
                            );
                        }
                        props.extend(self.gear.mechanical_glove(other.livery, palm, aim));
                        props.push(item);
                        if let Some(shot) = shot {
                            shot.muzzle(&mut rays, muzzle, aim);
                        }
                    }
                    props.push(rider);
                }
                if (other.hp > 0 || falling) && other.mounted {
                    let ride_pose = self.wings.entry(other.id).or_default().pose(
                        other.motion,
                        s.tick,
                        !other.motion.grounded() && self.map.on_surf_bank(other.position()),
                    );
                    birds.push((
                        if falling {
                            impact::landing(self.map, other, false)
                        } else {
                            graphics(other.position())
                        },
                        other.yaw as f32 * std::f32::consts::PI / 32768.,
                        2.12,
                        other.id,
                        other.speed as f32 / 7.,
                        other.livery,
                        if falling {
                            "Brake"
                        } else if hurt {
                            "Impact"
                        } else if other.weapon == peck_session::Weapon::Peck
                            && other.last_shot > 0
                            && s.tick.saturating_sub(other.last_shot) < 24
                        {
                            "Strike"
                        } else {
                            ride_pose
                        },
                    ));
                }
            }
            for o in &s.arena.objects {
                let pos = graphics(unpack(o.xyz));
                match o.kind {
                    peck_session::ObjectKind::Seed | peck_session::ObjectKind::Egg => {
                        combat_fx::projectile(&mut dyns, &mut rays, o, eye)
                    }
                    peck_session::ObjectKind::Bird | peck_session::ObjectKind::ReturningBird => {
                        birds.push((
                            pos,
                            o.yaw as f32 / 10430.378,
                            2.12,
                            u64::MAX - o.id as u64,
                            f32::from(o.velocity[0]).hypot(f32::from(o.velocity[2])),
                            o.livery,
                            "Run",
                        ));
                    }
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
                        );
                    }
                    peck_session::ObjectKind::Scorch if pos.distance_squared(eye) < 24. * 24. => {
                        // Lay the burn against the actual collision plane. A crossed billboard
                        // protrudes through the eye when the rider fires beside a wall.
                        let hit = [
                            Vec3::X,
                            Vec3::NEG_X,
                            Vec3::Y,
                            Vec3::NEG_Y,
                            Vec3::Z,
                            Vec3::NEG_Z,
                        ]
                        .into_iter()
                        .filter_map(|ray| {
                            let delta = ray * 0.14;
                            self.map
                                .trace(graphics(pos), delta, 0., 0.)
                                .map(|(t, n)| (t, pos + graphics(delta) * t, graphics(n)))
                        })
                        .min_by(|a, b| a.0.total_cmp(&b.0));
                        if let Some((_, surface, normal)) = hit {
                            let centre = surface + normal * 0.008;
                            let tangent = normal.any_orthonormal_vector();
                            let up = normal.cross(tangent);
                            let edge = |k: u32| {
                                let a = (k % 10) as f32 * std::f32::consts::TAU / 10.;
                                let r = 0.043 + 0.010 * (a * 3. + o.id as f32).sin();
                                tangent * (a.cos() * r) + up * (a.sin() * r * 0.85)
                            };
                            for k in 0..10 {
                                let a = edge(k);
                                let b = edge(k + 1);
                                tri(
                                    &mut dyns,
                                    centre,
                                    centre + a * 0.60,
                                    centre + b * 0.60,
                                    [0.24, 0.18, 0.12],
                                    4.,
                                );
                                quad(
                                    &mut dyns,
                                    [centre + a * 0.60, centre + a, centre + b, centre + b * 0.60],
                                    [0.38, 0.29, 0.19],
                                    4.,
                                );
                            }
                        }
                    }
                    _ => {}
                }
            }
            if !s.practice {
                for (i, (item, p)) in self.map.pads().iter().enumerate() {
                    let pos = graphics(*p);
                    let progress = 1. - f32::from(s.arena.timers[i]) / item.cooldown() as f32;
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
            if s.practice {
                let (x, z, _) = GATES[s.trial.gate as usize];
                let ground = self
                    .map
                    .trace(Vec3::new(x, 25., z), Vec3::NEG_Y * 28., 0., 0.)
                    .map_or(0., |(t, _)| 25. - t * 28.);
                let base = graphics(Vec3::new(x, ground + 0.03, z));
                if let Some((at, _)) = s.trial.waypoint(s.own.pos) {
                    let surface = self
                        .map
                        .trace(at.with_y(22.), Vec3::NEG_Y * 25., 0., 0.)
                        .map_or(at.y, |(t, _)| 22. - 25. * t);
                    let base = graphics(at.with_y(surface + 0.08));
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
                let col = [0.25, 1., 0.77];
                for k in 0..32 {
                    let a = std::f32::consts::TAU * k as f32 / 32.;
                    let b = a + 0.19635;
                    let p = |t: f32| base + Vec3::new(t.cos() * 2.7, 0.02, t.sin() * 2.7);
                    beam(&mut dyns, p(a), p(b), 0.075, col);
                }
                for off in [-2.6, 2.6] {
                    let p = base + Vec3::X * off;
                    beam(&mut dyns, p, p + Vec3::Y * 2.9, 0.06, col);
                }
            }
            self.boards.update(self.map, s.arena.sign_damage);
            let forward = graphics(aim.direction());
            let side = forward.cross(Vec3::Y).normalize_or_zero();
            let local_shot = Shot::recent(s.own.kit.last_weapon, s.own.beam, s.own.shot, s.tick);
            let held = shown_weapon(
                s.own.kit.handheld(),
                s.own.kit.last_weapon,
                s.own.shot,
                s.tick,
            );
            let up = side.cross(forward).normalize_or_zero();
            let mut grip_bob = 0.;
            if !cinematic && s.own.hp > 0 && s.own.kit.foot_ticks == 0 {
                // Keep the mounted view aligned to the sight line. The beak sits
                // below the reticle and the player's own reins lead into the saddle.

                let pace = (s.own.speed() / 16.).min(1.0);
                let livery = s.own.livery;
                let mount = &self.mounts[peck_session::Appearance::unpack(livery).breed];
                let stride = self.strides.advance(
                    s.id,
                    clock,
                    s.own.speed(),
                    2.12 * mount.asset.fit.x_axis.x,
                );
                if s.own.grounded && !s.own.crouched && s.own.speed() > 2. {
                    self.planted_side = Some(usize::from(stride.phase >= 0.5));
                }
                let pulse = (stride.phase * std::f32::consts::TAU * 2.).cos();
                let bob = pulse * 0.029 * pace;
                grip_bob = bob * 0.70;

                let peck_age = s.tick.saturating_sub(s.own.shot);
                let striking = s.own.shot > 0
                    && s.own.kit.last_weapon == peck_session::Weapon::Peck
                    && peck_age < 24;
                let thrust = if striking {
                    let t = peck_age as f32 / 24.;
                    (t * 6.).min(1.) * (1. - t).powi(2)
                } else {
                    0.
                };
                let offset = eye + forward * (0.23 + pace * 0.07 + 0.30 * thrust)
                    - up * (1.23 - bob + pace * 0.045 - 0.24 * thrust);
                let mut rotation = Mat4::from_cols(
                    (-side).extend(0.),
                    up.extend(0.),
                    forward.extend(0.),
                    offset.extend(1.),
                );
                let mut local = Default::default();
                let wings = self.wings.entry(s.id).or_default();
                let ride_pose = wings.pose(
                    s.own.motion(),
                    s.tick,
                    !s.own.grounded && self.map.on_surf_bank(s.own.pos),
                );
                let clip = if striking { "Strike" } else { ride_pose };
                mount.clips.sample(
                    &mount.asset,
                    stride,
                    clip,
                    if striking {
                        peck_age as f32 * 0.024
                    } else if clip == "Flap" {
                        wings.stroke_time(s.tick)
                    } else {
                        clock
                    },
                    &mut local,
                );
                let mut nodes = Vec::new();
                mount.asset.model_space(&local, &mut nodes);
                if clip == "Brake" {
                    let rest_y = mount.bit.y + 0.09;
                    let drop = (rest_y - nodes[mount.eye_node].w_axis.y) * mount.asset.fit.y_axis.y;
                    rotation.w_axis += (up * (drop - 0.035)).extend(0.);
                }
                riding_view = Some((rotation, livery));
                mount.asset.palette_from(&nodes, &mut first_person_pose);
                if let Some(shot) = local_shot {
                    shot.eyes(
                        &mut rays,
                        mount
                            .pupils
                            .map(|i| (rotation * mount.asset.fit * nodes[i]).w_axis.truncate()),
                    );
                }
                let bridle =
                    rotation * mount.asset.fit * nodes[mount.eye_node] * mount.eye_rest_inverse;
                for sign in [-1., 1.] {
                    let bit = bridle.transform_point3(mount.bit + Vec3::X * sign * 0.145);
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
                    let hand =
                        eye + forward * 0.48 - side * (0.32 * sign) - up * (0.247 + stride * sign);
                    let hand_frame = Mat4::from_cols(
                        side.extend(0.),
                        up.extend(0.),
                        (-forward).extend(0.),
                        hand.extend(1.),
                    );
                    props.push(self.gear.glove(right, hand_frame, livery));
                    let hand = hand + forward * 0.041 - up * 0.007;
                    let slack = bit.lerp(hand, 0.4) - up * 0.026;
                    beam(
                        &mut dyns,
                        hand,
                        slack,
                        0.008,
                        crate::garage::paint(livery)[1],
                    );
                    beam(
                        &mut dyns,
                        slack,
                        bit,
                        0.006,
                        crate::garage::paint(livery)[1],
                    );
                }
            }
            if !cinematic && s.own.hp > 0 {
                let age = s.tick.saturating_sub(s.own.shot) as f32;
                let kick = if s.own.shot > 0 && age < 13. {
                    (1. - age / 13.).powi(2)
                } else {
                    0.
                };
                let grip = eye + forward * (0.51 - 0.075 * kick) + side * 0.285
                    - up * (0.245 + grip_bob - 0.020 * kick);
                let direction = (forward + up * 0.075 * kick).normalize();
                if let Some((item, muzzle)) = self.gear.held(
                    held,
                    grip,
                    direction,
                    0.44,
                    spent_egg(s.own.kit.last_weapon, s.own.shot, s.tick),
                ) {
                    let glove = Mat4::from_cols(
                        side.extend(0.),
                        up.extend(0.),
                        (-forward).extend(0.),
                        (grip - forward * 0.041 + up * 0.007).extend(1.),
                    );
                    props.push(self.gear.glove(
                        true,
                        glove * Mat4::from_rotation_z(-0.95),
                        s.own.livery,
                    ));
                    if held == peck_session::Weapon::Zap {
                        combat_fx::zap_charge(
                            &mut rays,
                            &mut flashes,
                            item.model,
                            s.own.kit.charge,
                            s.tick,
                            s.own.speed(),
                        );
                    }
                    props.push(item);
                    if let Some(shot) = local_shot {
                        shot.muzzle(&mut rays, muzzle, direction);
                    }
                }
            }
            let fov = settings.fov
                + if settings.speed_fov {
                    s.own.speed().min(peck_session::MAX_RIDE_SPEED) * 0.43
                } else {
                    0.
                };
            if matches!(camera, Camera::Opening) {
                opening_camera(s)
            } else if let Camera::RideChase(input, wide) = camera {
                ride_chase(s, input, wide, fov)
            } else if matches!(camera, Camera::Chase) {
                chase_camera(s)
            } else if cinematic {
                let a = clock * 0.23;
                (
                    Vec3::new(a.sin() * 73., 31., a.cos() * 78.),
                    Vec3::new(0., 1.8, 0.),
                    54.,
                )
            } else {
                (eye, eye + graphics(aim.direction()), fov)
            }
        } else if preview {
            let (eye, target) = match self.map {
                ArenaId::Coop => (Vec3::new(75., 38., 85.), Vec3::new(4., 4., 0.)),
                ArenaId::RedGorge => (Vec3::new(-59., 34., 87.), Vec3::new(1., 4., -4.)),
                ArenaId::Thornwatch => (Vec3::new(55., 29., 74.), Vec3::new(-3., 5., -5.)),
            };
            let drift = Vec3::X * (clock * 0.09).sin() * 2.;
            let side = (target - eye).cross(Vec3::Y).normalize();
            (eye + drift, target + drift * 0.3 - side * 18., 56.)
        } else {
            let base = Vec3::new(0., 3.72, 0.);
            birds.push((
                base,
                3.20 + settings.inspection_angle,
                2.28,
                0,
                [0., 6., 18.][usize::from(settings.stride_preview.min(2))],
                settings.livery,
                if settings.stride_preview == 0 {
                    "Paddock"
                } else {
                    "Run"
                },
            ));
            let direction = Vec3::new(4.3, 0., 4.).normalize();
            let lateral = Vec3::new(direction.z, 0., -direction.x);
            let (focus, distance, angle) = match settings.inspection {
                crate::ui::Inspection::Full => (Vec3::Y * 1.13, 4.85, 39.),
                crate::ui::Inspection::Rider => (Vec3::Y * 2.12, 2.75, 36.),
                crate::ui::Inspection::Bird => {
                    let mount =
                        &self.mounts[peck_session::Appearance::unpack(settings.livery).breed];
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
        self.matrix = Mat4::perspective_rh(fov.to_radians(), w as f32 / h as f32, 0.055, 950.)
            * Mat4::look_at_rh(eye, focus, Vec3::Y);
        if !self.paddock {
            self.gear
                .populate(&mut props, f, clock, settings.detail, self.matrix);
        }
        let mut uniform = [0.0f32; 68];
        uniform[..16].copy_from_slice(&self.matrix.to_cols_array());
        for (i, (pos, color, reach)) in lights.into_iter().take(4).enumerate() {
            let j = 16 + i * 8;
            uniform[j..j + 4].copy_from_slice(&[pos.x, pos.y, pos.z, reach]);
            uniform[j + 4..j + 7].copy_from_slice(&color);
        }
        uniform[48..64].copy_from_slice(&track_shadow::sunlight().to_cols_array());
        uniform[67] = f32::from(settings.outlines && !self.paddock);
        uniform[64..67].copy_from_slice(&eye.to_array());
        q.write_buffer(&self.uniform, 0, bytemuck::cast_slice(&uniform));
        let mut palettes = vec![];
        let mut seats = Vec::with_capacity(birds.len());
        let mut local_pose = Default::default();
        let mut node_transforms = Vec::new();
        for &(pos, yaw, scale, id, speed, livery, clip) in &birds {
            let mut palette = vec![];
            let mount = &self.mounts[mount_index(livery, pos, eye, settings.detail)];
            let asset = &mount.asset;
            let stride = self
                .strides
                .advance(id, clock, speed, scale * asset.fit.x_axis.x);
            let action_clock = if clip == "Flap" {
                self.wings
                    .get(&id)
                    .zip(f)
                    .map_or(0., |(w, s)| w.stroke_time(s.tick))
            } else if clip == "Impact" {
                self.reactions
                    .get(&id)
                    .and_then(|r| f.map(|s| s.tick.saturating_sub(r.hit) as f32 / 60. * 1.6 + 0.05))
                    .unwrap_or(clock)
            } else if clip == "Strike" {
                f.and_then(|s| {
                    s.others
                        .iter()
                        .find(|r| r.id == id)
                        .map(|r| s.tick.saturating_sub(r.last_shot) as f32 * 0.024)
                })
                .unwrap_or(clock)
            } else {
                clock
            };
            mount
                .clips
                .sample(asset, stride, clip, action_clock, &mut local_pose);
            asset.model_space(&local_pose, &mut node_transforms);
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
            seats.push((
                node_transforms[mount.saddle] * mount.saddle_basis_inverse,
                mount.pupils.map(|i| node_transforms[i].w_axis.truncate()),
                if speed > 0.25 {
                    (stride.phase * 12.) as usize
                } else {
                    (clock * 7.) as usize
                },
            ));
            palettes.push(palette);
            ground_shadow(
                &mut shadows,
                (!self.paddock).then_some(self.map),
                pos,
                yaw,
                scale,
                settings.shadows,
            );
        }
        self.footprints
            .retain(|f| (0.0..0.30).contains(&(clock - f.birth)) && !self.paddock);
        for foot in &self.footprints {
            let t = (clock - foot.birth) / 0.30;
            let lateral = foot.back.cross(Vec3::Y) * foot.side;
            let dust = match self.map {
                ArenaId::Thornwatch => [0.63, 0.57, 0.37],
                ArenaId::RedGorge => [0.84, 0.62, 0.45],
                ArenaId::Coop => [0.89, 0.72, 0.52],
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
        let mut draws: Vec<_> = birds
            .iter()
            .zip(&palettes)
            .map(|(&(pos, yaw, h, id, _, livery, _), p)| {
                let mount = &self.mounts[mount_index(livery, pos, eye, settings.detail)];
                let m = Mat4::from_translation(pos)
                    * Mat4::from_rotation_y(std::f32::consts::PI - yaw)
                    * self
                        .reactions
                        .get(&id)
                        .zip(f)
                        .map_or(Mat4::IDENTITY, |(r, s)| impact_pose(r, s.tick))
                    * Mat4::from_scale(Vec3::splat(h))
                    * mount.asset.fit;
                let mut d = CharDraw::new(mount.handle, m, p);
                d.tints = crate::garage::paint(livery);
                d.parts = mount.parts(livery);
                d
            })
            .collect();
        for (&(pos, yaw, h, id, _, livery, _), (saddle, pupils, frame)) in birds.iter().zip(seats) {
            let mount = &self.mounts[mount_index(livery, pos, eye, settings.detail)];
            let remote = f.and_then(|s| s.others.iter().find(|r| r.id == id));
            if remote.is_none() && !self.paddock || remote.is_some_and(|r| r.hp == 0) {
                continue;
            }
            let model = Mat4::from_translation(pos)
                * Mat4::from_rotation_y(std::f32::consts::PI - yaw)
                * self
                    .reactions
                    .get(&id)
                    .zip(f)
                    .map_or(Mat4::IDENTITY, |(r, s)| impact_pose(r, s.tick))
                * Mat4::from_scale(Vec3::splat(h))
                * mount.asset.fit;
            let tuck = if remote.is_some_and(|r| r.motion.crouched()) {
                Mat4::from_rotation_x(0.66)
            } else {
                Mat4::IDENTITY
            };
            let rider = self.gear.mounted(model * saddle * tuck, livery, frame);
            if let (Some(remote), Some(s)) = (remote, f) {
                let aim = graphics(
                    Input {
                        yaw: remote.yaw,
                        pitch: remote.pitch,
                        ..Default::default()
                    }
                    .direction(),
                );
                let shot =
                    Shot::recent(remote.weapon, unpack(remote.end), remote.last_shot, s.tick);
                if let Some(shot) = shot {
                    shot.eyes(&mut rays, pupils.map(|p| model.transform_point3(p)));
                }
                let palm = self.gear.palm(&rider, livery, 0, frame);
                if let Some((item, muzzle)) = self.gear.held(
                    shown_weapon(remote.held, remote.weapon, remote.last_shot, s.tick),
                    palm,
                    aim,
                    0.62,
                    spent_egg(remote.weapon, remote.last_shot, s.tick),
                ) {
                    if remote.held == peck_session::Weapon::Zap {
                        combat_fx::zap_charge(
                            &mut rays,
                            &mut flashes,
                            item.model,
                            remote.charge,
                            s.tick,
                            f32::from(remote.speed) / 7.,
                        );
                    }
                    props.extend(self.gear.mechanical_glove(livery, palm, aim));
                    props.push(item);
                    if let Some(shot) = shot {
                        shot.muzzle(&mut rays, muzzle, aim);
                    }
                }
            }
            props.push(rider);
        }
        if let Some((mount_frame, livery)) = riding_view {
            let mount = &self.mounts[peck_session::Appearance::unpack(livery).breed];
            let mut bird = CharDraw::new(
                mount.handle,
                mount_frame * mount.asset.fit,
                &first_person_pose,
            );
            bird.tints = crate::garage::paint(livery);
            bird.parts = mount.parts(livery);
            bird.outline = false;
            draws.push(bird);
        }
        draws.extend(props);
        if !settings.outlines || self.paddock {
            for draw in &mut draws {
                draw.outline = false;
            }
        }
        draws.sort_by_key(|draw| (draw.asset, draw.outline, draw.parts));
        self.chars.look.toon = !self.paddock && settings.outlines;
        self.chars.prepare(q, &draws);
        let mut view = CharView::studio(
            self.matrix,
            eye,
            Vec3::new(-0.43, 0.88, 0.29).normalize(),
            size,
        );
        view.amb_sky = [0.63, 0.68, 0.77];
        view.amb_ground = [0.44, 0.36, 0.32];
        if self.paddock {
            view.sun_dir = Vec3::new(0.18, 0.65, 0.74).normalize();
            view.sun_color = [1.43, 1.28, 1.12];
            view.amb_sky = [0.48, 0.55, 0.65];
            view.amb_ground = [0.39, 0.32, 0.28];
        }
        view.encode_gamma = true;
        self.chars.set_view(q, 0, &view);
        self.dyn_count = dyns.len() as u32;
        dyns.append(&mut shadows);
        for ray in rays {
            ray.ribbon(
                &mut dyns,
                eye,
                2. * (fov.to_radians() * 0.5).tan() / h.max(1) as f32,
            );
        }
        for flash in flashes {
            flash.draw(&mut dyns, eye);
        }
        self.fx_end = dyns.len() as u32;
        if !dyns.is_empty() {
            q.write_buffer(&self.dynamic, 0, bytemuck::cast_slice(&dyns));
        }
    }
    pub fn draw(&self, pass: &mut wgpu::RenderPass<'_>) -> (u32, u64) {
        pass.set_pipeline(&self.pipe);
        let map = &self.maps[self.map as usize];
        pass.set_bind_group(0, &map.group, &[]);
        pass.set_vertex_buffer(0, map.world.slice(..));
        let range = if self.paddock {
            map.count..map.full_count
        } else {
            0..map.count
        };
        pass.draw(range, 0..1);
        if self.show_boards {
            self.boards.draw(pass);
        }
        if self.dyn_count > 0 {
            pass.set_vertex_buffer(0, self.dynamic.slice(..));
            pass.draw(0..self.dyn_count, 0..1);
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
mod opening_tests {
    use super::*;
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
                    let (eye, target, _) = ride_chase(&frame, aim, wide, 82.);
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
    fn broadcast_keeps_a_live_rider_visible_in_both_shots() {
        let mut demo = peck_session::Exhibition::new();
        let mut subjects = std::collections::BTreeSet::new();
        let (mut near, mut far) = (f32::MAX, 0.0_f32);
        for _ in 0..312 {
            demo.step().unwrap();
            let s = demo.frame().unwrap();
            subjects.insert(s.id);
            assert_eq!(s.others.len(), 8);
            assert!(s.others.iter().any(|r| r.id == s.id && r.hp > 0));
            let (eye, target, _) = opening_camera(&s);
            assert!(
                !s.arena.map.occluded(graphics(eye), graphics(target)),
                "blocked on tick {}",
                s.tick
            );
            let range = eye.distance(target);
            near = near.min(range);
            far = far.max(range);
        }
        assert!(subjects.len() >= 2 && near > 1.4 && far < 9.);
        println!(
            "312 broadcast ticks, {} subjects, lens {:.2}–{:.2} m from its subject",
            subjects.len(),
            near,
            far
        );
    }
}
