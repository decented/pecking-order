//! The gorges' set dressing: scrub, skulls, bones and fallen rock at the
//! foot of the walls, and saguaros, dead trees and boulders up on the rim.
//! Baked once into the course's still geometry; nothing here is solid, so
//! it only stands where a rider can't reach: against the walls, or above
//! them.
//!
//! The props are built in Blender by `tools/gorge_props.py`.
use super::{Vertex, graphics};
use glam::{Mat4, Quat, Vec3};
use peck_session::ArenaId;
use peck_session::gallery::{Layout, layout};

macro_rules! prop {
    ($name:literal) => {
        include_bytes!(concat!("../../../assets/runtime/props/", $name, ".glb"))
    };
}

#[derive(Clone, Copy)]
pub(super) enum Prop {
    SaguaroA,
    SaguaroB,
    PricklyPear,
    Scrub,
    Tumbleweed,
    Skull,
    RocksA,
    RocksB,
    RocksC,
    Crates,
    WagonWheel,
    DeadTree,
    Signpost,
    Bones,
}
const FILES: [&[u8]; 14] = [
    prop!("saguaro-a"),
    prop!("saguaro-b"),
    prop!("prickly-pear"),
    prop!("scrub"),
    prop!("tumbleweed"),
    prop!("skull"),
    prop!("rocks-a"),
    prop!("rocks-b"),
    prop!("rocks-c"),
    prop!("crates"),
    prop!("wagon-wheel"),
    prop!("dead-tree"),
    prop!("signpost"),
    prop!("bones"),
];

/// Half the canyon's width, where the walls stand.
const WALL: f32 = 10.6;

/// One prop's triangles: position, normal and colour, model space.
type Mesh = Vec<(Vec3, Vec3, [f32; 3])>;

fn load(bytes: &[u8]) -> Mesh {
    let mut out = Vec::new();
    let Ok(gltf) = gltf::Gltf::from_slice(bytes) else {
        return out;
    };
    let blob = gltf.blob.as_deref();
    for node in gltf.document.nodes() {
        let Some(mesh) = node.mesh() else {
            continue;
        };
        let at = Mat4::from_cols_array_2d(&node.transform().matrix());
        for primitive in mesh.primitives() {
            let reader = primitive.reader(|_| blob);
            let colour = primitive
                .material()
                .pbr_metallic_roughness()
                .base_color_factor();
            let colour = [colour[0], colour[1], colour[2]];
            let (Some(points), Some(normals)) = (reader.read_positions(), reader.read_normals())
            else {
                continue;
            };
            let points: Vec<Vec3> = points.map(|p| at.transform_point3(p.into())).collect();
            let normals: Vec<Vec3> = normals
                .map(|n| at.transform_vector3(n.into()).normalize_or_zero())
                .collect();
            let indices: Vec<u32> = match reader.read_indices() {
                Some(i) => i.into_u32().collect(),
                None => (0..points.len() as u32).collect(),
            };
            for i in indices {
                let i = i as usize;
                out.push((points[i], normals[i], colour));
            }
        }
    }
    out
}

/// A repeatable number in 0..1 for `seed`.
fn chance(seed: u32) -> f32 {
    let mut h = seed.wrapping_mul(0x9E37_79B9) ^ 0x85EB_CA6B;
    h ^= h >> 15;
    h = h.wrapping_mul(0x2C1B_3C6D);
    h ^= h >> 12;
    h = h.wrapping_mul(0x297A_2D39);
    h ^= h >> 15;
    (h & 0xFF_FFFF) as f32 / 0x100_0000 as f32
}

/// The ground under `point`, game space, if there is any within reach.
fn ground(map: ArenaId, point: Vec3) -> Option<f32> {
    let top = point.y + 60.;
    map.trace(point.with_y(top), Vec3::NEG_Y * 90., 0., 0.)
        .map(|(t, _)| top - t * 90.)
}

/// Nothing stands where the course needs room.
fn clear(l: &Layout, q: Vec3) -> bool {
    let flat = |a: Vec3| a.with_y(0.).distance(q.with_y(0.));
    l.targets
        .iter()
        .all(|t| flat(t.at) > 3.5 && flat(t.to) > 3.5)
        && l.boulders.iter().all(|b| flat(b.at) > b.half + 4.)
        && l.gates.iter().all(|g| flat(g.at) > g.half + 3.)
}

/// Bake the props for `map` into `v`.
pub(super) fn dress(v: &mut Vec<Vertex>, map: ArenaId) {
    if !matches!(map, ArenaId::GorgeRun | ArenaId::Narrows) {
        return;
    }
    let meshes: Vec<Mesh> = FILES.iter().map(|bytes| load(bytes)).collect();
    let l = layout(map);
    let mut put = |prop: Prop, at: Vec3, yaw: f32, scale: f32| {
        let m = Mat4::from_scale_rotation_translation(
            Vec3::splat(scale),
            Quat::from_rotation_y(yaw),
            graphics(at),
        );
        for &(p, n, rgb) in &meshes[prop as usize] {
            v.push(Vertex {
                crease: [255, 255, 255, 0],
                p: m.transform_point3(p).to_array(),
                n: m.transform_vector3(n).normalize_or_zero().to_array(),
                rgb,
                kind: 4.,
            });
        }
    };
    // At the foot of the walls: small things a rider passes by.
    const FOOT: [(Prop, f32, f32); 9] = [
        (Prop::Scrub, 1.0, 1.5),
        (Prop::Scrub, 0.8, 1.2),
        (Prop::PricklyPear, 1.0, 1.4),
        (Prop::Skull, 1., 1.3),
        (Prop::Bones, 0.9, 1.1),
        (Prop::RocksA, 0.4, 0.7),
        (Prop::RocksC, 0.35, 0.6),
        (Prop::Tumbleweed, 0.8, 1.1),
        (Prop::WagonWheel, 0.9, 1.1),
    ];
    // Up on the rim, seen against the sky.
    const RIM: [(Prop, f32, f32); 7] = [
        (Prop::SaguaroA, 0.9, 1.3),
        (Prop::SaguaroB, 0.9, 1.3),
        (Prop::SaguaroA, 0.8, 1.1),
        (Prop::DeadTree, 0.9, 1.3),
        (Prop::RocksB, 0.8, 1.6),
        (Prop::Scrub, 1.0, 1.6),
        (Prop::PricklyPear, 1.0, 1.5),
    ];
    let mut seed = map as u32 * 7919;
    let mut next = || {
        seed += 1;
        chance(seed)
    };
    for side in [-1., 1.] {
        let mut along = -l.run_up;
        while along < l.length + 20. {
            along += 1.8 + 3. * next();
            let (p, dir) = l.on_line(along);
            let across = Vec3::new(dir.z, 0., -dir.x) * side;
            // Against the wall, on the canyon floor.
            if next() < 0.85 {
                let q = p + across * (WALL - 1.1 - 1.4 * next()) + dir * (next() - 0.5);
                let (prop, low, high) = FOOT[(next() * FOOT.len() as f32) as usize % FOOT.len()];
                if let Some(y) = ground(map, q)
                    && (y - p.y).abs() < 0.35
                    && clear(l, q)
                {
                    let size = low + (high - low) * next();
                    put(prop, q.with_y(y), next() * std::f32::consts::TAU, size);
                }
            }
            // Up on the rim, set back from the edge.
            if next() < 0.7 {
                let q = p + across * (WALL + 2.5 + 18. * next());
                let (prop, low, high) = RIM[(next() * RIM.len() as f32) as usize % RIM.len()];
                if let Some(y) = ground(map, q)
                    && y > p.y + 3.
                {
                    let size = low + (high - low) * next();
                    put(
                        prop,
                        q.with_y(y - 0.05),
                        next() * std::f32::consts::TAU,
                        size,
                    );
                }
            }
        }
    }
    // A signpost and crates at the drop in, where the run starts.
    let (p, dir) = l.on_line(-l.run_up + 6.);
    let across = Vec3::new(dir.z, 0., -dir.x);
    for (prop, off, yaw) in [
        (Prop::Signpost, across * 6.5, 0.4),
        (Prop::Crates, -across * 7.5 + dir * 3., 1.1),
        (Prop::RocksB, -across * 12. - dir * 4., 0.),
        (Prop::SaguaroA, across * 13. + dir * 8., 2.),
    ] {
        let q = p + off;
        if let Some(y) = ground(map, q) {
            put(prop, q.with_y(y), yaw, 1.);
        }
    }
}

/// Stand props at render-space spots (`prop`, foot, yaw, scale), for the
/// match arenas' outskirts.
pub(super) fn scatter(v: &mut Vec<Vertex>, spots: &[(Prop, Vec3, f32, f32)]) {
    let meshes: Vec<Mesh> = FILES.iter().map(|bytes| load(bytes)).collect();
    for &(prop, at, yaw, scale) in spots {
        let m = Mat4::from_scale_rotation_translation(
            Vec3::splat(scale),
            Quat::from_rotation_y(yaw),
            at,
        );
        for &(p, n, rgb) in &meshes[prop as usize] {
            v.push(Vertex {
                crease: [255, 255, 255, 0],
                p: m.transform_point3(p).to_array(),
                n: m.transform_vector3(n).normalize_or_zero().to_array(),
                rgb,
                kind: 4.,
            });
        }
    }
}

/// Red Gorge's landmark formations, built in Blender by
/// `tools/red_gorge_landmarks.py`: an arch, a balanced rock, a butte, a
/// cluster of spires and a fin.
#[derive(Clone, Copy)]
pub(super) enum Landmark {
    Arch,
    BalancedRock,
    Butte,
    Spires,
    Fin,
}
const LANDMARKS: [&[u8]; 5] = [
    include_bytes!("../../../assets/runtime/landmarks/arch.glb"),
    include_bytes!("../../../assets/runtime/landmarks/balanced-rock.glb"),
    include_bytes!("../../../assets/runtime/landmarks/butte.glb"),
    include_bytes!("../../../assets/runtime/landmarks/spires.glb"),
    include_bytes!("../../../assets/runtime/landmarks/fin.glb"),
];

/// Stand landmark formations at render-space spots (`which`, foot, yaw, scale).
pub(super) fn landmarks(v: &mut Vec<Vertex>, spots: &[(Landmark, Vec3, f32, f32)]) {
    for &(which, at, yaw, scale) in spots {
        let m = Mat4::from_scale_rotation_translation(
            Vec3::splat(scale),
            Quat::from_rotation_y(yaw),
            at,
        );
        for (p, n, rgb) in load(LANDMARKS[which as usize]) {
            v.push(Vertex {
                crease: [255, 255, 255, 0],
                p: m.transform_point3(p).to_array(),
                n: m.transform_vector3(n).normalize_or_zero().to_array(),
                rgb,
                kind: 4.,
            });
        }
    }
}
