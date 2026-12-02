//! Nearby mounts cast soft shadows from their animated joints onto the arena.
use character_render::CharacterAsset;
use glam::{Mat4, Vec3};

const RIDERS: usize = 4;
const BONES: usize = 9;
// One centre and two vec4s per bone, matching RiderShadow in course.wgsl.
const STRIDE: usize = 4 + BONES * 8;
pub(super) const FLOATS: usize = RIDERS * STRIDE;

pub(super) struct Rig {
    tail: usize,
    chest: usize,
    neck: usize,
    hocks: [usize; 2],
}
impl Rig {
    pub fn new(asset: &CharacterAsset) -> Result<Self, String> {
        let joint = |name| {
            asset
                .node_index(name)
                .ok_or_else(|| format!("Missing mount shadow joint {name}"))
        };
        Ok(Self {
            tail: joint("tail_1")?,
            chest: joint("neck_1")?,
            neck: joint("neck_4")?,
            hocks: [joint("tarsus_L")?, joint("tarsus_R")?],
        })
    }
}

pub(super) struct Casters {
    pub data: [f32; FLOATS],
    pub count: usize,
}
impl Default for Casters {
    fn default() -> Self {
        Self {
            data: [0.; FLOATS],
            count: 0,
        }
    }
}
impl Casters {
    pub fn has_room(&self) -> bool {
        self.count < RIDERS
    }
    pub fn add(&mut self, mount: &super::Mount, nodes: &[Mat4], model: Mat4, mounted: bool) {
        let point = |index: usize| model.transform_point3(nodes[index].w_axis.truncate());
        let rig = &mount.shadow;
        let tail = point(rig.tail);
        let chest = point(rig.chest);
        let neck = point(rig.neck);
        let head = point(mount.eye_node);
        let beak = head + model.transform_vector3(Vec3::Z * 0.23);
        let seat = point(mount.saddle);
        let hock = rig.hocks.map(point);
        let toe = mount.toes.map(point);
        let hips = tail.lerp(chest, 0.38);
        let centre = hips.lerp(head, 0.25);
        let bones = [
            (tail, chest, 0.34),
            (chest, neck, 0.105),
            (neck, head, 0.078),
            (head, beak, 0.15),
            (hips, hock[0], 0.08),
            (hock[0], toe[0], 0.05),
            (hips, hock[1], 0.08),
            (hock[1], toe[1], 0.05),
            (seat, seat + Vec3::Y * 0.60, if mounted { 0.19 } else { 0. }),
        ];
        let start = self.count * STRIDE;
        self.data[start..start + 4].copy_from_slice(&centre.extend(0.).to_array());
        for (slot, (a, b, radius)) in self.data[start + 4..start + STRIDE]
            .chunks_exact_mut(8)
            .zip(bones)
        {
            slot[..4].copy_from_slice(&a.extend(radius).to_array());
            slot[4..].copy_from_slice(&b.extend(0.).to_array());
        }
        self.count += 1;
    }
}
