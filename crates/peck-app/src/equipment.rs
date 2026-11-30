//! Original pit equipment and the council jockey, shared by the arena and inspection sheets.
use crate::scene::graphics;
use character_render::{CharDraw, CharacterAsset, CharacterRenderer};
use glam::{Mat4, Vec3};
use peck_session::{Item, ObjectKind, Snapshot, Weapon, unpack};
pub const MODELS: [(&str, &[u8]); 9] = [
    (
        "egg-launcher",
        include_bytes!("../../../assets/runtime/egg-launcher.glb"),
    ),
    (
        "seed-shotgun",
        include_bytes!("../../../assets/runtime/seed-shotgun.glb"),
    ),
    (
        "zap-cannon",
        include_bytes!("../../../assets/runtime/zap-cannon.glb"),
    ),
    (
        "seed-pouch",
        include_bytes!("../../../assets/runtime/seed-pouch.glb"),
    ),
    (
        "racing-egg",
        include_bytes!("../../../assets/runtime/racing-egg.glb"),
    ),
    (
        "acacia",
        include_bytes!("../../../assets/runtime/acacia.glb"),
    ),
    (
        "sandstone",
        include_bytes!("../../../assets/runtime/sandstone.glb"),
    ),
    ("council-jockey", include_bytes!(env!("PECK_RIDER_0"))),
    ("second-jockey", include_bytes!(env!("PECK_RIDER_1"))),
];
pub const COUNCIL_MODELS: &[(&str, &[u8])] = include!(concat!(env!("OUT_DIR"), "/council.rs"));
const GLOVES: [(&str, &[u8]); 2] = [
    (
        "glove-left",
        include_bytes!("../../../assets/runtime/glove-left.glb"),
    ),
    (
        "glove-right",
        include_bytes!("../../../assets/runtime/glove-right.glb"),
    ),
];
const SLING: (&str, &[u8]) = (
    "slingshot",
    include_bytes!("../../../assets/runtime/slingshot.glb"),
);

const STATIONS: [(&str, &[u8]); 4] = [
    (
        "station-egg",
        include_bytes!("../../../assets/runtime/station-egg.glb"),
    ),
    (
        "station-seed",
        include_bytes!("../../../assets/runtime/station-seed.glb"),
    ),
    (
        "station-zap",
        include_bytes!("../../../assets/runtime/station-zap.glb"),
    ),
    (
        "station-health",
        include_bytes!("../../../assets/runtime/station-health.glb"),
    ),
];
const SLING_MODEL: usize = 7 + peck_session::RIDERS + GLOVES.len();
pub fn pit_color(item: Item) -> [f32; 3] {
    item.weapon().map_or([0.96, 0.23, 0.20], weapon_color)
}

/// Model-space palm and joint used by each of the source rigs.
fn palm_socket(asset: &CharacterAsset, name: &str) -> Result<(usize, Vec3), String> {
    let rest = asset.rest_pose();
    if let Some(i) = asset.node_index("hand.R") {
        return Ok((i, Vec3::Y * 0.045));
    }
    if let Some(i) = asset.node_index("forearm.R") {
        let joint = asset.node_transform(&rest, i);
        let elbow = joint.w_axis.truncate();
        let shoulder = asset
            .node_rest_position("arm.R")
            .ok_or("missing shoulder")?;
        let palm = if name == "second-jockey" {
            Vec3::new(-0.22, 0.22, 0.295)
        } else {
            elbow + (elbow - shoulder) * (0.48 / 0.52) * 0.90
        };
        return Ok((i, joint.inverse().transform_point3(palm)));
    }
    // The mechanical council entrants use a rigid chassis and an external glove.
    Ok((
        asset.node_index("hips").ok_or("missing chassis")?,
        Vec3::new(-0.28, 0.16, 0.27),
    ))
}

pub struct Model {
    pub asset: CharacterAsset,
    id: usize,
    palette: Vec<Mat4>,
    motion: Vec<Vec<Vec<Mat4>>>,
    palms: Vec<Vec<Vec3>>,
}
pub struct Equipment(pub Vec<Model>);
impl Equipment {
    pub fn load(
        d: &wgpu::Device,
        q: &wgpu::Queue,
        renderer: &mut CharacterRenderer,
        texture_limit: u32,
    ) -> Result<Self, String> {
        let mut models = Vec::new();
        for (index, &(name, bytes)) in MODELS
            .iter()
            .chain(COUNCIL_MODELS)
            .chain(&GLOVES)
            .chain(std::iter::once(&SLING))
            .chain(&STATIONS)
            .enumerate()
        {
            crate::assets::document(bytes)?;
            let jockey = (7..7 + peck_session::RIDERS).contains(&index);
            // The three views share one atlas. Preserve at least one 256px panel per view.
            let limit = if jockey {
                texture_limit.max(768)
            } else {
                texture_limit
            };
            let (mut asset, stats) = CharacterAsset::load_bytes(bytes, limit)?;
            if index > SLING_MODEL {
                asset.assign_tint_slots(|n| (n == "Pit enamel").then_some(0));
            } else if index >= 7 + peck_session::RIDERS {
                asset.assign_tint_slots(|n| (n == "binding").then_some(1));
            }
            if index == 0 && asset.part_mask(&["Loaded shell"]) == 0 {
                return Err("Egg Launcher is missing its chambered shell".into());
            }
            if stats.triangles > 15500 {
                return Err(format!("{name} exceeds mesh budget"));
            }
            let id = renderer.load(d, q, &asset);
            let mut palette = vec![];
            asset.pose(
                asset
                    .clips
                    .iter()
                    .position(|c| c.name.eq_ignore_ascii_case("Ride"))
                    .or_else(|| (!asset.clips.is_empty()).then_some(0)),
                0.,
                &mut palette,
            );
            let mut motion = Vec::new();
            let mut palms = Vec::new();
            if jockey {
                let (joint, local_palm) = palm_socket(&asset, name)?;
                for (action, idle) in [
                    ("Ride", false),
                    ("Run", false),
                    ("Buck", false),
                    ("Run", true),
                ] {
                    let mut poses = Vec::new();
                    let mut positions = Vec::new();
                    let index = asset
                        .clips
                        .iter()
                        .position(|c| c.name.eq_ignore_ascii_case(action));
                    for phase in 0..if idle { 1 } else { 12 } {
                        let mut pose = Vec::new();
                        let mut local = Default::default();
                        asset.sample(
                            index,
                            index.map_or(0., |i| asset.clips[i].duration * phase as f32 / 12.),
                            &mut local,
                        );
                        if idle {
                            // Opposite planted strides average into a balanced, two-foot stance.
                            let mut opposite = Default::default();
                            asset.sample(
                                index,
                                index.map_or(0., |i| asset.clips[i].duration * 0.5),
                                &mut opposite,
                            );
                            local.blend(&opposite, 0.5);
                        }
                        let mut nodes = Vec::new();
                        asset.model_space(&local, &mut nodes);
                        asset.palette_from(&nodes, &mut pose);
                        positions.push(nodes[joint].transform_point3(local_palm));
                        poses.push(pose);
                    }
                    motion.push(poses);
                    palms.push(positions);
                }
            }
            models.push(Model {
                asset,
                id,
                palette,
                motion,
                palms,
            });
        }
        Ok(Self(models))
    }
    pub fn glove(&self, right: bool, frame: Mat4, appearance: u64) -> CharDraw<'_> {
        let m = &self.0[7 + peck_session::RIDERS + usize::from(right)];
        let mut draw = CharDraw::new(m.id, frame, &m.palette);
        draw.tints = crate::garage::paint(appearance);
        draw.outline = false;
        draw
    }
    pub fn palm(&self, draw: &CharDraw<'_>, livery: u64, clip: usize, frame: usize) -> Vec3 {
        let rider = &self.0[7 + peck_session::Appearance::unpack(livery).rider];
        draw.model.transform_point3(rider.palms[clip][frame % 12])
    }
    pub fn mechanical_glove(&self, livery: u64, palm: Vec3, aim: Vec3) -> Option<CharDraw<'_>> {
        let rider = &self.0[7 + peck_session::Appearance::unpack(livery).rider];
        if rider.asset.node_index("forearm.R").is_some() {
            return None;
        }
        let right = aim.cross(Vec3::Y).normalize_or_zero();
        let up = right.cross(aim);
        let frame = Mat4::from_cols(
            right.extend(0.),
            up.extend(0.),
            (-aim).extend(0.),
            (palm - aim * 0.041).extend(1.),
        );
        Some(self.glove(true, frame * Mat4::from_rotation_z(-0.95), livery))
    }
    pub fn held<'a>(
        &'a self,
        weapon: Weapon,
        hand: Vec3,
        forward: Vec3,
        scale: f32,
        spent_egg: bool,
    ) -> Option<(CharDraw<'a>, Vec3)> {
        let (index, grip, bore) = match weapon {
            Weapon::Egg => (0, Vec3::new(0., 0.03, -0.29), Vec3::new(0., 0.444, 0.66)),
            Weapon::Seed => (1, Vec3::new(0., 0.075, -0.22), Vec3::new(0., 0.32, 0.76)),
            Weapon::Zap => (2, Vec3::new(0., 0.06, -0.21), Vec3::new(0., 0.44, 0.91)),
            Weapon::Sling => (SLING_MODEL, Vec3::ZERO, Vec3::new(0., 0.40, 0.035)),
            _ => return None,
        };
        let right = Vec3::Y.cross(forward).normalize_or_zero();
        let up = forward.cross(right);
        let orientation = Mat4::from_cols(
            right.extend(0.),
            up.extend(0.),
            forward.extend(0.),
            hand.extend(1.),
        );
        let model =
            orientation * Mat4::from_scale(Vec3::splat(scale)) * Mat4::from_translation(-grip);
        let item = &self.0[index];
        let mut draw = CharDraw::new(item.id, model, &item.palette);
        if weapon == Weapon::Egg && spent_egg {
            draw.parts &= !item.asset.part_mask(&["Loaded shell"]);
        }
        Some((draw, model.transform_point3(bore)))
    }
    pub fn place(&self, index: usize, pos: Vec3, yaw: f32, height: f32) -> CharDraw<'_> {
        let m = &self.0[index];
        CharDraw::new(
            m.id,
            Mat4::from_translation(pos)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_scale(Vec3::splat(height))
                * m.asset.fit,
            &m.palette,
        )
    }
    pub fn jockey(
        &self,
        livery: u64,
        pos: Vec3,
        yaw: f32,
        clip: usize,
        frame: usize,
    ) -> CharDraw<'_> {
        let m = &self.0[7 + peck_session::Appearance::unpack(livery).rider];
        CharDraw::new(
            m.id,
            Mat4::from_translation(pos)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_scale(Vec3::splat(1.56))
                * m.asset.fit,
            &m.motion[clip][frame % 12],
        )
    }
    pub fn mounted(&self, saddle: Mat4, livery: u64, frame: usize) -> CharDraw<'_> {
        let m = &self.0[7 + peck_session::Appearance::unpack(livery).rider];
        let (offset, height) = if peck_session::Appearance::unpack(livery).rider == 0 {
            (0.12, 1.13)
        } else {
            (0.10, 1.10)
        };
        CharDraw::new(
            m.id,
            saddle
                * Mat4::from_translation(Vec3::Y * offset)
                * Mat4::from_scale(Vec3::splat(height)),
            &m.motion[0][frame % 12],
        )
    }
    pub fn populate<'a>(
        &'a self,
        out: &mut Vec<CharDraw<'a>>,
        f: Option<&Snapshot>,
        clock: f32,
        detail: u8,
        view: Mat4,
    ) {
        let mut submit = |index: usize, draw: CharDraw<'a>| {
            if bounds_visible(view * draw.model, self.0[index].asset.rest_bounds) {
                out.push(draw);
            }
        };
        // Thorn groves and sandstone strata stand outside the catch nets.
        for i in 0..(8 + usize::from(detail) * 4) {
            let a = i as f32 * 2.3999631;
            let pos = Vec3::new(a.cos() * 121., -3.1, a.sin() * 182.);
            let model = if i % 3 == 0 { 5 } else { 6 };
            submit(model, self.place(model, pos, a, 5. + (i % 4) as f32 * 1.7));
        }
        let Some(s) = f else { return };
        if !s.practice {
            for (i, (item, p)) in s.arena.map.pads().iter().enumerate() {
                let index = match item {
                    Item::Egg => 0,
                    Item::Seed => 1,
                    Item::Zap => 2,
                    Item::Health => 3,
                };
                let pos = graphics(*p);
                let tray = &self.0[SLING_MODEL + 1 + index];
                let mut draw = CharDraw::new(tray.id, Mat4::from_translation(pos), &tray.palette);
                draw.tints[0] = pit_color(*item).map(|channel| channel * 0.48);
                draw.outline = false;
                submit(SLING_MODEL + 1 + index, draw);
                if s.arena.timers[i] == 0 {
                    submit(
                        index,
                        self.place(
                            index,
                            pos + Vec3::Y * 0.226,
                            1.57,
                            if *item == Item::Health { 0.48 } else { 0.58 },
                        ),
                    );
                }
            }
        }
        for o in &s.arena.objects {
            if o.kind == ObjectKind::Egg {
                let item = &self.0[4];
                let direction =
                    graphics(Vec3::from_array(o.velocity.map(f32::from))).normalize_or_zero();
                let spin = glam::Quat::from_rotation_arc(
                    Vec3::Y,
                    direction.try_normalize().unwrap_or(Vec3::Y),
                );
                let centre = Mat4::from_translation(graphics(unpack(o.xyz)))
                    * Mat4::from_quat(spin)
                    * Mat4::from_rotation_y((180_u8.saturating_sub(o.life_left)) as f32 * 0.19)
                    * Mat4::from_scale(Vec3::splat(0.45))
                    * Mat4::from_translation(Vec3::NEG_Y * 0.5);
                submit(
                    4,
                    CharDraw::new(item.id, centre * item.asset.fit, &item.palette),
                );
                continue;
            }
            let (index, height) = match o.kind {
                ObjectKind::EggDrop => (0, 0.85),
                ObjectKind::SeedDrop => (1, 0.85),
                ObjectKind::ZapDrop => (2, 0.85),
                _ => continue,
            };
            submit(
                index,
                self.place(index, graphics(unpack(o.xyz)), clock * 2., height),
            );
        }
    }
}
/// Test the whole rigid prop against the six clip planes, with space for its ink outline.
fn bounds_visible(clip: Mat4, (low, high): (Vec3, Vec3)) -> bool {
    let centre = ((low + high) * 0.5).extend(1.);
    let extent = (high - low) * 0.5;
    let w = clip.row(3);
    let margin = w * 1.025;
    [
        margin + clip.row(0),
        margin - clip.row(0),
        margin + clip.row(1),
        margin - clip.row(1),
        clip.row(2),
        w - clip.row(2),
    ]
    .iter()
    .all(|p| p.dot(centre) + p.truncate().abs().dot(extent) >= 0.)
}

pub fn weapon_color(weapon: Weapon) -> [f32; 3] {
    match weapon {
        Weapon::Laser => [1., 0.33, 0.08],
        Weapon::Seed => [1., 0.7, 0.17],
        Weapon::Egg => [0.22, 0.93, 0.75],
        Weapon::Zap => [0.62, 0.45, 1.],
        Weapon::Peck | Weapon::Sling => [0.95, 0.83, 0.62],
    }
}

#[cfg(test)]
mod visibility_tests {
    use super::*;
    #[test]
    fn near_plane_and_screen_edges_keep_partially_visible_props() {
        let vp = Mat4::perspective_rh(90_f32.to_radians(), 1., 0.1, 100.);
        let bounds = (Vec3::splat(-1.), Vec3::ONE);
        let visible =
            |x, y, z| bounds_visible(vp * Mat4::from_translation(Vec3::new(x, y, z)), bounds);
        assert!(visible(0., 0., -0.6));
        assert!(visible(10.5, 0., -10.));
        assert!(!visible(14., 0., -10.));
        assert!(!visible(0., 0., 4.));
        assert!(!visible(0., 0., 103.));
    }
}
