//! Original pit equipment and the council jockey, shared by the arena and inspection sheets.
use crate::scene::graphics;
use character_render::{CharDraw, CharacterAsset, CharacterRenderer};
use glam::{Mat4, Vec3};
use peck_session::{Item, ObjectKind, Snapshot, Weapon, unpack};
#[path = "jockey_anim.rs"]
pub(crate) mod anim;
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

/// Use the existing glove UVs. The two mirrored 14-sided sleeves share a
/// centre line at 10/14. A double chevron wraps over the back of each wrist.
/// The normal character material samples this once, including its mip chain.
fn racing_canvas(asset: &mut CharacterAsset, limit: u32) {
    let Some(canvas) = asset.prims.iter().find(|p| {
        p.count == 196 * 3 && asset.materials[p.material].name.as_deref() == Some("canvas")
    }) else {
        return;
    };
    let material = &mut asset.materials[canvas.material];
    if material.texture.is_some() || material.tint_slot.is_some() {
        return;
    }
    let size = match limit {
        1024.. => 256,
        512.. => 128,
        _ => 64,
    };
    // Cover each diagonal and stitch before filtering for small texture
    // budgets. Sampling just the centres loses a whole stitch between rows.
    let cloth = image::RgbaImage::from_fn(256, 256, |x, y| {
        let u = (x as f32 + 0.5) / 256.;
        let v = (y as f32 + 0.5) / 256.;
        let side = ((u + 0.5 - 10. / 14.).rem_euclid(1.) - 0.5).abs();
        let seam = side - 0.22 + 0.055 * v;
        let band = v + 0.48 * side;
        let colour = if seam.abs() < 0.012 {
            [27, 44, 45]
        } else if (-0.024..-0.012).contains(&seam) && (v * 36.).fract() < 0.6 {
            [149, 150, 120]
        } else if seam > 0. {
            [39, 58, 60]
        } else if (0.55..0.602).contains(&band) {
            [196, 115, 62]
        } else if (0.507..0.53).contains(&band) {
            [209, 186, 139]
        } else if !(0.21..0.70).contains(&v) {
            [41, 62, 61]
        } else {
            [53, 85, 82]
        };
        let weave = ((x + 2 * y) % 5) as i16 - 2;
        let [r, g, b] = colour.map(|channel: i16| (channel + weave) as u8);
        image::Rgba([r, g, b, 255])
    });
    let rgba = if size < cloth.width() {
        image::imageops::resize(&cloth, size, size, image::imageops::FilterType::Triangle)
            .into_raw()
    } else {
        cloth.into_raw()
    };
    material.base = [1.; 4];
    material.texture = Some(asset.images.len());
    asset.images.push(character_render::Image {
        w: size,
        h: size,
        rgba,
    });
}

const FULL_BINDING: &str = "glove binding";
const CUFF_ONLY: &str = "glove cuff only";

/// Both gloves have a long trim piece whose tips float outside the canvas.
/// Give the rider camera the cuff alone, sharing the original index buffer.
fn split_glove_binding(asset: &mut CharacterAsset) {
    let Some(i) = asset
        .prims
        .iter()
        .position(|p| asset.materials[p.material].name.as_deref() == Some("binding"))
    else {
        return;
    };
    let binding = &asset.prims[i];
    const STRIP: u32 = 196 * 3;
    if binding.count != STRIP + 440 * 3 || asset.parts.len() > 62 {
        return;
    }
    // Check the exported component order on both mirrored meshes. The strip
    // lies entirely outboard and the wrist band ends at z=0.100 m.
    let indices = &asset.indices[binding.first as usize..(binding.first + binding.count) as usize];
    let (strip, cuff) = indices.split_at(STRIP as usize);
    if !strip
        .iter()
        .all(|&v| asset.vertices[v as usize].pos[0].abs() > 0.04)
        || !cuff
            .iter()
            .all(|&v| asset.vertices[v as usize].pos[2] < 0.11)
    {
        return;
    }
    let full = asset.parts.len();
    let part = asset.parts[binding.part].clone();
    for name in [FULL_BINDING, CUFF_ONLY] {
        asset.parts.push(character_render::Part {
            name: name.into(),
            ..part.clone()
        });
    }
    let mut alternate = binding.clone();
    alternate.first += STRIP;
    alternate.count -= STRIP;
    alternate.part = full + 1;
    asset.prims[i].part = full;
    asset.prims.insert(i + 1, alternate);
}

/// Shared colour for a stationary pad and its HUD marker.
pub fn pit_color(item: Item) -> [f32; 3] {
    item.weapon().map_or([0.96, 0.23, 0.20], weapon_color)
}

/// Model-space palm and joint used by each of the source rigs.
pub(crate) fn palm_socket(asset: &CharacterAsset, name: &str) -> Result<(usize, Vec3), String> {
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
    bounds: SkinBounds,
    palette: Vec<Mat4>,
    /// How a jockey is posed from the snapshot, for the jockey models.
    anim: Option<anim::Rig>,
    /// A rider whose rig cannot be animated holds this pose: palm and crown, in model space.
    still: Option<(Vec3, crate::rival_marker::Crown)>,
    /// How a fragged jockey's ragdoll is read onto this rig, for the jockey models.
    rig: Option<crate::scene::ragdoll::Rig>,
}
/// Both cameras share one mesh and palette. Resolve the glove parts
/// once when loading the kit, including the original asset fallback.
#[derive(Clone, Copy)]
struct GloveParts {
    saddle: u64,
    world: u64,
}

impl GloveParts {
    fn of(asset: &CharacterAsset) -> Self {
        Self {
            saddle: !asset.part_mask(&[FULL_BINDING]),
            world: !asset.part_mask(&[CUFF_ONLY]),
        }
    }
}

pub struct Equipment(pub Vec<Model>, [GloveParts; GLOVES.len()]);
/// A standing jockey is this tall in metres.
pub(crate) const JOCKEY_HEIGHT: f32 = 1.56;
/// A posed ragdoll waiting to be drawn; the draw borrows its palette.
pub struct Fallen {
    livery: u64,
    model: Mat4,
    palette: Vec<Mat4>,
}
/// A jockey posed for this frame; the draw borrows its palette.
pub struct Posed {
    livery: u64,
    model: Mat4,
    palette: Vec<Mat4>,
    /// Where the right palm is, in world space.
    pub palm: Vec3,
    pub reins: Option<[Vec3; 2]>,
    /// The head's marker points, in world space.
    pub head: crate::rival_marker::Crown,
}
impl Model {
    /// Run `solve` on this model's rig, remember where the body ended up for a ragdoll, and
    /// gather what the weapon and the target marker need.
    fn posed(
        &self,
        state: &mut anim::State,
        livery: u64,
        tick: u32,
        solve: impl FnOnce(&mut anim::State, &anim::Rig) -> (Mat4, anim::Solved),
    ) -> Option<Posed> {
        let rig = self.anim.as_ref()?;
        let (model, solved) = solve(state, rig);
        state.remember(tick, model, &solved);
        Some(Posed {
            livery,
            palm: model.transform_point3(solved.palm),
            reins: solved
                .reins
                .map(|grips| grips.map(|p| model.transform_point3(p))),
            head: solved.crown.map(|p| model.transform_point3(p)),
            palette: solved.palette,
            model,
        })
    }
    fn held_still(&self, livery: u64, model: Mat4) -> Posed {
        let (palm, crown) = self.still.unwrap_or_default();
        Posed {
            livery,
            palm: model.transform_point3(palm),
            reins: None,
            head: crown.map(|p| model.transform_point3(p)),
            palette: self.palette.clone(),
            model,
        }
    }
}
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
                if index < SLING_MODEL {
                    split_glove_binding(&mut asset);
                    racing_canvas(&mut asset, texture_limit);
                }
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
            let mut anim = None;
            let mut still = None;
            let mut rig = None;
            if jockey {
                let head = crate::rival_marker::CrownMesh::new(&asset, u64::MAX)?;
                let (joint, local_palm) = palm_socket(&asset, name)?;
                let scale = JOCKEY_HEIGHT * asset.fit.x_axis.x;
                let nodes = {
                    let mut nodes = Vec::new();
                    asset.model_space(&anim::stance(&asset), &mut nodes);
                    nodes
                };
                still = Some((
                    nodes[joint].transform_point3(local_palm),
                    head.posed(&asset, &palette),
                ));
                // The balanced stance a jockey holds on foot is where a ragdoll starts.
                let to_world = Mat4::from_scale(Vec3::splat(JOCKEY_HEIGHT)) * asset.fit;
                rig = crate::scene::ragdoll::Rig::new(&asset, nodes, to_world.inverse());
                anim = anim::Rig::new(&asset, (joint, local_palm), scale, head);
            }
            models.push(Model {
                bounds: SkinBounds::new(&asset),
                asset,
                id,
                palette,
                anim,
                still,
                rig,
            });
        }
        let parts =
            std::array::from_fn(|i| GloveParts::of(&models[7 + peck_session::RIDERS + i].asset));
        Ok(Self(models, parts))
    }

    pub fn bounds(&self, handle: usize) -> Option<&SkinBounds> {
        let index = handle.checked_sub(self.0.first()?.id)?;
        self.0
            .get(index)
            .filter(|model| model.id == handle)
            .map(|model| &model.bounds)
    }
    pub fn glove(&self, right: bool, frame: Mat4, appearance: u64) -> CharDraw<'_> {
        self.glove_draw(right, frame, appearance, self.1[usize::from(right)].saddle)
    }
    fn glove_draw(&self, right: bool, frame: Mat4, appearance: u64, parts: u64) -> CharDraw<'_> {
        let m = &self.0[7 + peck_session::RIDERS + usize::from(right)];
        let mut draw = CharDraw::new(m.id, frame, &m.palette);
        draw.parts = parts;
        draw.tints = crate::garage::paint(appearance);
        draw.outline = false;
        draw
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
        Some(self.glove_draw(
            true,
            frame * Mat4::from_rotation_z(-0.95),
            livery,
            self.1[1].world,
        ))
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
    /// An egg `height` tall centred on `centre`, its long axis along `along`.
    pub fn egg_at(&self, centre: Vec3, along: Vec3, height: f32) -> CharDraw<'_> {
        let item = &self.0[4];
        let spin = glam::Quat::from_rotation_arc(Vec3::Y, along.try_normalize().unwrap_or(Vec3::Y));
        let model = Mat4::from_translation(centre)
            * Mat4::from_quat(spin)
            * Mat4::from_scale(Vec3::splat(height))
            * Mat4::from_translation(Vec3::NEG_Y * 0.5);
        CharDraw::new(item.id, model * item.asset.fit, &item.palette)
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
    /// Pose a jockey on foot from this frame's snapshot.
    pub fn jockey_pose(
        &self,
        state: &mut anim::State,
        livery: u64,
        pos: Vec3,
        frame: &anim::Frame,
    ) -> Posed {
        let m = &self.0[7 + peck_session::Appearance::unpack(livery).rider];
        let place = |yaw: f32| {
            Mat4::from_translation(pos)
                * Mat4::from_rotation_y(yaw)
                * Mat4::from_scale(Vec3::splat(JOCKEY_HEIGHT))
                * m.asset.fit
        };
        m.posed(state, livery, frame.tick, |state, rig| {
            let solved = state.on_foot(rig, &m.asset, frame);
            (place(solved.yaw), solved)
        })
        .unwrap_or_else(|| m.held_still(livery, place(frame.aim_yaw)))
    }
    /// Pose a jockey in the saddle, `saddle` being the seat in world space.
    pub fn seated_pose(
        &self,
        state: &mut anim::State,
        saddle: Mat4,
        livery: u64,
        seat: &anim::Seat,
    ) -> Posed {
        let m = &self.0[7 + peck_session::Appearance::unpack(livery).rider];
        // Riders built from a full avatar (Stampede's seated rig, with a spine) share the first
        // council rider's seat; the club riders and simpler rigs sit a little lower.
        let (offset, height) = if m.asset.node_index("spine").is_some() {
            (0.12, 1.13)
        } else {
            (0.10, 1.10)
        };
        let model = saddle
            * Mat4::from_translation(Vec3::Y * offset)
            * Mat4::from_scale(Vec3::splat(height));
        m.posed(state, livery, seat.tick, |state, rig| {
            (model, state.seated(rig, &m.asset, seat))
        })
        .unwrap_or_else(|| m.held_still(livery, model))
    }
    pub fn posed<'a>(&'a self, body: &'a Posed) -> CharDraw<'a> {
        let m = &self.0[7 + peck_session::Appearance::unpack(body.livery).rider];
        CharDraw::new(m.id, body.model, &body.palette)
    }
    /// A fragged jockey's pose for the skeleton `joints` (graphics space): the model
    /// matrix that places it and the joint palette to draw with. A jockey who was drawn
    /// alive a moment ago fades from that last pose, so nothing pops on the hit that kills.
    pub fn ragdoll(
        &self,
        livery: u64,
        joints: &crate::scene::ragdoll::Joints,
        last: Option<(&anim::Handoff, u32)>,
    ) -> Option<Fallen> {
        let m = &self.0[7 + peck_session::Appearance::unpack(livery).rider];
        let mut nodes = m.rig.as_ref()?.pose(joints);
        let model = Mat4::from_scale(Vec3::splat(JOCKEY_HEIGHT)) * m.asset.fit;
        if let Some((live, age)) = last {
            let weight = age as f32 / anim::HANDOFF_TICKS as f32;
            if weight < 1. {
                let live: Vec<Mat4> = live.nodes.iter().map(|n| model.inverse() * *n).collect();
                nodes = anim::hand_off(&live, &nodes, weight);
            }
        }
        let mut palette = Vec::new();
        m.asset.palette_from(&nodes, &mut palette);
        Some(Fallen {
            livery,
            model,
            palette,
        })
    }
    pub fn fallen<'a>(&'a self, body: &'a Fallen) -> CharDraw<'a> {
        let m = &self.0[7 + peck_session::Appearance::unpack(body.livery).rider];
        CharDraw::new(m.id, body.model, &body.palette)
    }
    pub fn populate<'a>(
        &'a self,
        out: &mut Vec<CharDraw<'a>>,
        map: peck_session::ArenaId,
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
        // Thorn groves and sandstone strata stand outside the catch nets; a
        // canyon course winds out that far, and has its own buttes.
        let canyon = matches!(
            map,
            peck_session::ArenaId::GorgeRun | peck_session::ArenaId::Narrows
        );
        // An arena built from data brings its own country.
        for i in 0..if canyon || map.spec().is_some() {
            0
        } else {
            8 + usize::from(detail) * 4
        } {
            let a = i as f32 * 2.3999631;
            let pos = map.scale_xz(Vec3::new(a.cos() * 121., -3.1, a.sin() * 182.));
            let model = if i % 3 == 0 { 5 } else { 6 };
            let mut scenery = self.place(model, pos, a, 5. + (i % 4) as f32 * 1.7);
            scenery.outline = false;
            submit(model, scenery);
        }
        let Some(s) = f else { return };
        if !s.practice {
            for (i, (item, p)) in s.arena.map.pads().iter().enumerate() {
                if !crate::pickups::pad_visible(s, *item) {
                    continue;
                }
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
                // A charged Breakaway egg (v55) flies as big as it grew.
                let size = peck_session::object_charge(o.yaw).map_or(0.45, |c| {
                    0.36 + 0.24 * f32::from(c) / f32::from(peck_session::EGG_FULL)
                });
                let centre = Mat4::from_translation(graphics(unpack(o.xyz)))
                    * Mat4::from_quat(spin)
                    * Mat4::from_rotation_y((180_u8.saturating_sub(o.life_left)) as f32 * 0.19)
                    * Mat4::from_scale(Vec3::splat(size))
                    * Mat4::from_translation(Vec3::NEG_Y * 0.5);
                submit(
                    4,
                    CharDraw::new(item.id, centre * item.asset.fit, &item.palette),
                );
                continue;
            }
            if o.kind == ObjectKind::ZapWreck {
                // v71: a spent Zap Cannon on its side, tumbling as it flies
                // if it was thrown away.
                let (pos, tumble) = crate::scene::combat_fx::zap_cannon::wreck_place(o);
                let m = &self.0[2];
                let model = Mat4::from_translation(pos + Vec3::Y * 0.12)
                    * Mat4::from_rotation_y(o.id as f32 * 2.4)
                    * Mat4::from_rotation_z(tumble)
                    * Mat4::from_scale(Vec3::splat(0.75))
                    * m.asset.fit;
                submit(2, CharDraw::new(m.id, model, &m.palette));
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

pub struct SkinBounds(Vec<(usize, Vec3, Vec3)>);

impl SkinBounds {
    pub fn new(asset: &CharacterAsset) -> Self {
        let mut boxes =
            vec![(Vec3::splat(f32::INFINITY), Vec3::splat(f32::NEG_INFINITY)); asset.joint_count()];
        for vertex in &asset.vertices {
            let position = Vec3::from_array(vertex.pos);
            for (joint, weight) in vertex.joints.into_iter().zip(vertex.weights) {
                if weight > 0. {
                    let (min, max) = &mut boxes[usize::from(joint)];
                    *min = min.min(position);
                    *max = max.max(position);
                }
            }
        }
        Self(
            boxes
                .into_iter()
                .enumerate()
                .filter(|(_, (min, _))| min.is_finite())
                .map(|(joint, (min, max))| (joint, (min + max) * 0.5, (max - min) * 0.5))
                .collect(),
        )
    }

    pub fn visible(&self, clip: Mat4, palette: &[Mat4]) -> bool {
        let mut low = Vec3::splat(f32::INFINITY);
        let mut high = Vec3::splat(f32::NEG_INFINITY);
        // Each skinned vertex lies in the convex hull of its weighted joint positions.
        for &(joint, centre, extent) in &self.0 {
            let Some(matrix) = palette.get(joint) else {
                return true;
            };
            let centre = matrix.transform_point3(centre);
            let extent = matrix.x_axis.truncate().abs() * extent.x
                + matrix.y_axis.truncate().abs() * extent.y
                + matrix.z_axis.truncate().abs() * extent.z;
            low = low.min(centre - extent);
            high = high.max(centre + extent);
        }
        !low.is_finite()
            || bounds_visible(
                clip,
                (low - Vec3::splat(0.0005), high + Vec3::splat(0.0005)),
            )
    }
}

/// Test the whole model against the six clip planes, with space for its ink outline.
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

/// A Breakaway gadget's colour, on its crate and in the HUD.
pub fn gadget_color(gadget: peck_session::Gadget) -> [f32; 3] {
    match gadget {
        peck_session::Gadget::Lasso => weapon_color(Weapon::Lasso),
        peck_session::Gadget::Rod => weapon_color(Weapon::Rod),
        peck_session::Gadget::Hook => weapon_color(Weapon::Hook),
        peck_session::Gadget::HotEgg => weapon_color(Weapon::HotEgg),
        peck_session::Gadget::None => [0.8, 0.8, 0.8],
    }
}

pub fn weapon_color(weapon: Weapon) -> [f32; 3] {
    match weapon {
        Weapon::Laser => [1., 0.33, 0.08],
        Weapon::Seed => [1., 0.7, 0.17],
        Weapon::Egg => [0.22, 0.93, 0.75],
        Weapon::Zap => [0.62, 0.45, 1.],
        Weapon::Peck | Weapon::Sling => [0.95, 0.83, 0.62],
        Weapon::Lasso => [0.98, 0.45, 0.62],
        Weapon::Hook => [0.75, 0.78, 0.82],
        Weapon::HotEgg => [1., 0.55, 0.12],
        Weapon::Rod => [0.45, 0.85, 1.],
        // Safety yellow.
        Weapon::Hazard => [0.95, 0.74, 0.08],
        // Gold.
        Weapon::Goose => [1., 0.82, 0.2],
    }
}

#[cfg(test)]
mod visibility_tests {
    use super::*;

    #[test]
    fn racing_sleeves_follow_texture_detail_without_extra_draws() {
        for (_, bytes) in GLOVES {
            for (limit, size) in [(256, 64), (512, 128), (1024, 256)] {
                let (mut asset, _) = CharacterAsset::load_bytes(bytes, limit).unwrap();
                let before = (asset.prims.len(), asset.indices.len(), asset.images.len());
                racing_canvas(&mut asset, limit);
                let image = asset.images.last().unwrap();
                assert_eq!((image.w, image.h), (size, size));
                assert_eq!(image.rgba.len(), (4 * size * size) as usize);
                // A future authored texture must always take precedence.
                racing_canvas(&mut asset, limit);
                assert_eq!(
                    before,
                    (
                        asset.prims.len(),
                        asset.indices.len(),
                        asset.images.len() - 1
                    )
                );
            }
        }
    }

    #[test]
    fn glove_views_keep_the_cuff_and_hide_only_the_forearm_strip_up_close() {
        for (name, bytes) in GLOVES {
            let (mut asset, _) = CharacterAsset::load_bytes(bytes, 64).unwrap();
            let original = asset.prims.clone();
            split_glove_binding(&mut asset);
            let parts = GloveParts::of(&asset);
            for (mask, skip) in [(parts.saddle, 196 * 3), (parts.world, 0)] {
                let mut visible = asset.prims.iter().filter(|p| mask & (1 << p.part) != 0);
                for src in &original {
                    let p = visible.next().unwrap();
                    let binding = asset.materials[src.material].name.as_deref() == Some("binding");
                    let offset = if binding { skip } else { 0 };
                    assert_eq!(p.material, src.material, "{name}");
                    assert_eq!(p.first, src.first + offset, "{name}");
                    assert_eq!(p.count, src.count - offset, "{name}");
                }
                assert!(visible.next().is_none(), "{name}");
            }
        }
    }

    #[test]
    fn an_offscreen_rest_pose_can_move_into_view_through_its_joint_palette() {
        let asset = CharacterAsset::ground_disc(1., [1.; 3]);
        let bounds = SkinBounds::new(&asset);
        let clip = Mat4::perspective_rh(1.1, 1., 0.1, 100.)
            * Mat4::from_translation(Vec3::new(15., 0., -8.));

        assert!(!bounds.visible(clip, &[Mat4::IDENTITY]));
        assert!(bounds.visible(clip, &[Mat4::from_translation(Vec3::X * -10.)]));
        assert!(bounds.visible(clip, &[]));
    }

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
