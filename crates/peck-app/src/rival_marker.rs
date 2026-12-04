//! Place identity markers above the animated heads visible to the camera.
use character_render::{CharacterAsset, SkinVertex};
use glam::{Mat4, Vec2, Vec3};

pub type Crown = [Vec3; 25];

fn skinned(vertex: &SkinVertex, palette: &[Mat4]) -> Vec3 {
    let mut position = Vec3::ZERO;
    for (joint, weight) in vertex.joints.into_iter().zip(vertex.weights) {
        if weight > 0. {
            position += palette[usize::from(joint)].transform_point3(vertex.pos.into()) * weight;
        }
    }
    position
}

pub struct CrownMesh([usize; 25]);

impl CrownMesh {
    pub fn new(asset: &CharacterAsset, visible: u64) -> Result<Self, String> {
        let (low, high) = asset.rest_bounds;
        let brow = low.y + (high.y - low.y) * 0.75;
        let mut palette = Vec::new();
        asset.pose(None, 0., &mut palette);
        // Use points on the mesh. The near corner of an enclosing box can project
        // far above the bill when two ostriches meet at pecking distance.
        let directions: Crown = std::array::from_fn(|i| {
            if i == 24 {
                return Vec3::Y;
            }
            let angle = (i % 8) as f32 * std::f32::consts::FRAC_PI_4;
            let elevation = [0_f32, 35., 65.][i / 8].to_radians();
            Vec3::new(
                angle.sin() * elevation.cos(),
                elevation.sin(),
                angle.cos() * elevation.cos(),
            )
        });
        let mut score = [f32::NEG_INFINITY; 25];
        let mut vertices = [0; 25];
        let mut included = vec![false; asset.vertices.len()];
        for prim in &asset.prims {
            if prim.part < 64 && visible & (1 << prim.part) == 0 {
                continue;
            }
            for &v in &asset.indices[prim.first as usize..(prim.first + prim.count) as usize] {
                included[v as usize] = true;
            }
        }
        for (index, (v, used)) in asset.vertices.iter().zip(included).enumerate() {
            if !used {
                continue;
            }
            let rest = skinned(v, &palette);
            if rest.y >= brow {
                for (i, direction) in directions.iter().enumerate() {
                    let distance = rest.dot(*direction);
                    if distance > score[i] {
                        score[i] = distance;
                        vertices[i] = index;
                    }
                }
            }
        }
        if !score[0].is_finite() {
            return Err("Missing visible head geometry".into());
        }
        Ok(Self(vertices))
    }

    pub fn posed(&self, asset: &CharacterAsset, palette: &[Mat4]) -> Crown {
        self.0.map(|i| skinned(&asset.vertices[i], palette))
    }
}

pub struct TargetMarker {
    pub target: peck_session::AimTarget,
    pub head: Crown,
    pub mount: Option<Crown>,
}

impl TargetMarker {
    pub fn pin(&self, view: Mat4) -> Option<Vec2> {
        let mut left = f32::INFINITY;
        let mut right = f32::NEG_INFINITY;
        let mut top = f32::NEG_INFINITY;
        for (i, point) in self
            .head
            .iter()
            .chain(self.mount.iter().flatten())
            .enumerate()
        {
            let clip = view * point.extend(1.);
            if clip.w <= 0. || clip.z < 0. || clip.z > clip.w {
                return None;
            }
            if i < self.head.len() {
                let x = clip.x / clip.w;
                left = left.min(x);
                right = right.max(x);
            }
            top = top.max(clip.y / clip.w);
        }
        let pin = Vec2::new((left + right) * 0.5, top);
        (pin.x.abs() <= 0.96 && pin.y.abs() <= 0.90).then_some(pin)
    }
}
