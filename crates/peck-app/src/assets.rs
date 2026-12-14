use crate::scene::{ARENA, BIRD, CREST, DEPTH};
use character_render::{CharDraw, CharView, CharacterAsset, CharacterRenderer};
use glam::{Mat4, Vec3};
use peck_session::Result;
use std::path::Path;

mod plumage;
pub fn document(bytes: &[u8]) -> std::result::Result<gltf::Gltf, String> {
    let doc = gltf::Gltf::from_slice(bytes).map_err(|e| e.to_string())?;
    if doc.blob.is_none() || doc.cameras().count() > 0 || doc.extensions_used().next().is_some() {
        return Err("Expected a self-contained triangle GLB without cameras or extensions".into());
    }
    for material in doc.materials() {
        if material.normal_texture().is_some()
            || material.occlusion_texture().is_some()
            || material.emissive_texture().is_some()
            || material
                .pbr_metallic_roughness()
                .metallic_roughness_texture()
                .is_some()
            || material
                .pbr_metallic_roughness()
                .base_color_texture()
                .is_some_and(|t| t.tex_coord() != 0)
        {
            return Err(format!("Unsupported material on {:?}", material.name()));
        }
    }
    for mesh in doc.meshes() {
        for primitive in mesh.primitives() {
            if primitive.mode() != gltf::mesh::Mode::Triangles
                || primitive.morph_targets().next().is_some()
            {
                return Err("Unsupported topology or morph target".into());
            }
            for (semantic, _) in primitive.attributes() {
                use gltf::Semantic::*;
                if !matches!(
                    semantic,
                    Positions | Normals | TexCoords(0) | Colors(0) | Joints(0) | Weights(0)
                ) {
                    return Err(format!("Unsupported vertex attribute {semantic:?}"));
                }
            }
        }
    }
    Ok(doc)
}
pub fn load_bird(bytes: &[u8], texture_limit: u32) -> std::result::Result<CharacterAsset, String> {
    load_bird_rig(bytes, texture_limit).map(|(bird, _)| bird)
}

pub struct ReinJoints {
    neck: u16,
    body: u16,
}

pub fn load_bird_rig(
    bytes: &[u8],
    texture_limit: u32,
) -> std::result::Result<(CharacterAsset, Option<ReinJoints>), String> {
    let doc = document(bytes)?;
    if doc.skins().count() != 1 || doc.animations().any(|a| a.name().is_none()) {
        return Err("Bird requires one skin and named clips".into());
    }
    let (mut bird, stats) = CharacterAsset::load_bytes(bytes, texture_limit)?;
    if bird.joint_count() == 0 || bird.joint_count() > 256 || bird.clips.is_empty() {
        return Err("Missing or oversized bird rig".into());
    }
    if stats.triangles > 24000 {
        return Err(format!(
            "Bird exceeds character budget: {} triangles",
            stats.triangles
        ));
    }
    // The opaque, double-sided mantle folds its outline back into the breast
    // in off-centre views. As on the overlying feathers, skip just that outline
    // pass. A zero cutoff keeps every fragment and its depth, on both meshes.
    for m in &mut bird.materials {
        if m.name.as_deref() == Some("mantle")
            && m.double_sided
            && m.alpha == character_render::AlphaMode::Opaque
        {
            m.alpha = character_render::AlphaMode::Mask(0.);
        }
    }
    plumage::finish(&mut bird, &doc);
    // With one skin, its joint order is the renderer's palette order.
    let skin = doc.skins().next().unwrap();
    let joint = |name| skin.joints().position(|j| j.name() == Some(name));
    let reins = joint("neck_4")
        .zip(joint("body"))
        .map(|(neck, body)| ReinJoints {
            neck: neck as u16,
            body: body as u16,
        });
    Ok((bird, reins))
}
/// A copy of `asset` holding only the primitives of the parts in `mask`, for
/// drawing as its own instanced batch with the full asset's joint palette.
///
/// The renderer instances runs of draws that share an asset and a part mask,
/// with one draw call per primitive (two with the outline). A bird's kit (cap,
/// goggles, scarf) varies by rider, so a whole bird under a part mask splits
/// the field into one run per rider. Drawn as a body plus separate kit pieces,
/// every world bird of a breed shares one body run.
///
/// The selected parts draw together, so primitives that differ only in their
/// base-colour factor merge into one: the factor moves into the vertex colour,
/// which the shader multiplies by exactly the same way. Primitives still differ
/// by texture, alpha mode, sidedness and tint slot. Only the vertices and
/// textures the copy uses are kept.
pub fn split_parts(asset: &CharacterAsset, mask: u64) -> CharacterAsset {
    use character_render::{AlphaMode, Material};
    let mut out = asset.clone();
    let material = |p: &character_render::Prim| {
        &asset.materials[p.material.min(asset.materials.len().saturating_sub(1))]
    };
    // Everything about a material but its colour factor.
    let key = |m: &Material| {
        let alpha = match m.alpha {
            AlphaMode::Opaque => (0, 0),
            AlphaMode::Mask(cut) => (1, cut.to_bits()),
            AlphaMode::Blend => (2, 0),
        };
        (m.texture, alpha, m.double_sided, m.tint_slot)
    };
    let kept: Vec<_> = asset
        .prims
        .iter()
        .filter(|p| p.part < 64 && mask >> p.part & 1 == 1)
        .collect();
    let mut groups: Vec<_> = kept.iter().map(|p| key(material(p))).collect();
    groups.sort_unstable();
    groups.dedup();
    let mut remap = vec![u32::MAX; asset.vertices.len()];
    out.vertices.clear();
    out.indices.clear();
    out.prims.clear();
    out.materials.clear();
    for group in &groups {
        let first = out.indices.len() as u32;
        let mut part = usize::MAX;
        let mut template = None;
        for p in kept.iter().filter(|p| key(material(p)) == *group) {
            let m = material(p);
            template.get_or_insert(m);
            part = part.min(p.part);
            // A tint slot replaces the factor's colour; its alpha still counts.
            let factor = if m.tint_slot.is_some() {
                [1., 1., 1., m.base[3]]
            } else {
                m.base
            };
            for &i in &asset.indices[p.first as usize..(p.first + p.count) as usize] {
                let slot = &mut remap[i as usize];
                if *slot == u32::MAX {
                    *slot = out.vertices.len() as u32;
                    let mut v = asset.vertices[i as usize];
                    for (c, f) in v.color.iter_mut().zip(factor) {
                        *c *= f;
                    }
                    out.vertices.push(v);
                }
                out.indices.push(*slot);
            }
        }
        let mut merged = template.expect("a group has a primitive").clone();
        merged.base = [1.; 4];
        out.prims.push(character_render::Prim {
            first,
            count: out.indices.len() as u32 - first,
            material: out.materials.len(),
            part,
        });
        out.materials.push(merged);
    }
    // Images this copy's materials never sample shrink to a texel.
    for (i, image) in out.images.iter_mut().enumerate() {
        if !out.materials.iter().any(|m| m.texture == Some(i)) {
            *image = character_render::Image {
                w: 1,
                h: 1,
                rgba: vec![255; 4],
            };
        }
    }
    out
}

pub struct BodyMasks {
    pub world: u64,
    pub saddle: u64,
}

/// Give the split body two mutually exclusive index ranges for the same leather.
/// Only the saddle view supplies its own moving reins. Keep the world indices in
/// their original order and share the vertices, skin, material and textures.
pub fn mount_body(
    asset: &CharacterAsset,
    mask: u64,
    joints: Option<ReinJoints>,
) -> (CharacterAsset, BodyMasks) {
    let mut body = split_parts(asset, mask);
    let whole = BodyMasks {
        world: mask,
        saddle: mask,
    };
    let Some(joints) = joints else {
        return (body, whole);
    };
    let Some(index) = body
        .prims
        .iter()
        .position(|p| body.materials[p.material].name.as_deref() == Some("strap"))
    else {
        return (body, whole);
    };
    let strap = &body.prims[index];
    let mut kept = Vec::with_capacity(strap.count as usize);
    let mut strips = [[0; 2]; 2];
    // Each side has a rigid neck length and a short return bound to the
    // body. The saddle leather ends at y=2.042, the returns start at 2.249.
    // The cheekpieces overlap the neck in height but are bound to the head.
    let strip = |i: u32| {
        let v = &body.vertices[i as usize];
        if v.weights[0] != 1. || v.pos[1] <= 2.15 {
            return None;
        }
        let segment = match v.joints[0] {
            j if j == joints.neck => 0,
            j if j == joints.body => 1,
            _ => return None,
        };
        Some((usize::from(v.pos[0] < 0.), segment))
    };
    let indices = &body.indices[strap.first as usize..(strap.first + strap.count) as usize];
    let (triangles, tail) = indices.as_chunks::<3>();
    if !tail.is_empty() {
        return (body, whole);
    }
    for tri in triangles {
        if let Some((side, segment)) = strip(tri[0])
            && tri[1..].iter().all(|&i| strip(i) == Some((side, segment)))
        {
            strips[side][segment] += 1;
        } else {
            kept.extend_from_slice(tri);
        }
    }
    // If the authored mesh changes, prefer intact tack to clipping a new part.
    let world = body.parts.len();
    if strips != [[64; 2]; 2] || world + 1 >= 64 {
        return (body, whole);
    }
    let saddle = world + 1;
    let part = body.parts[strap.part].clone();
    for name in ["world_strap", "saddle_strap"] {
        body.parts.push(character_render::Part {
            name: name.into(),
            ..part.clone()
        });
    }
    let alternate = character_render::Prim {
        part: saddle,
        first: body.indices.len() as u32,
        count: kept.len() as u32,
        material: strap.material,
    };
    body.indices.extend(kept);
    body.prims[index].part = world;
    body.prims.insert(index + 1, alternate);
    (
        body,
        BodyMasks {
            world: mask | (1 << world),
            saddle: mask | (1 << saddle),
        },
    )
}

pub fn check(dir: &Path) -> Result<()> {
    std::fs::create_dir_all(dir)?;
    let crest = image::load_from_memory(CREST)?.to_rgba8();
    if crest.dimensions() != (384, 256) || crest.pixels().all(|p| p[3] == 0) {
        return Err("invalid crest".into());
    }
    crest.save(dir.join("crest.png"))?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    println!("Adapter {}", adapter.get_info().name);
    let (d, q) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let fmt = wgpu::TextureFormat::Rgba8UnormSrgb;
    crate::scene::Scene::new(&d, &q, fmt, 256)?;
    crate::composite::Composite::new(&d, fmt);
    let mut renderer = CharacterRenderer::with_capacity(&d, &q, fmt, DEPTH, 1, 2);
    let bird = load_bird(BIRD, 1024)?;
    crate::scene::check_arena()?;
    let (arena, _) = CharacterAsset::load_bytes(ARENA, 1024)?;
    let models = crate::equipment::MODELS
        .iter()
        .chain(crate::scene::BIRDS[1..].iter())
        .chain(crate::scene::LODS.iter())
        .map(|(name, bytes)| {
            document(bytes)?;
            Ok((*name, CharacterAsset::load_bytes(bytes, 1024)?.0))
        })
        .collect::<std::result::Result<Vec<_>, String>>()?;
    for (label, asset) in [("copper-kite", &bird), ("course", &arena)]
        .into_iter()
        .chain(models.iter().map(|(name, model)| (*name, model)))
    {
        let id = renderer.load(&d, &q, asset);
        let clips: Vec<_> = std::iter::once(None)
            .chain((0..asset.clips.len()).map(Some))
            .collect();
        for clip in clips {
            let mut sheet = image::RgbaImage::new(256 * 4, 256 * 2);
            for k in 0..8 {
                let angle = if clip.is_some() {
                    1.1
                } else {
                    k as f32 * std::f32::consts::TAU / 8.
                };
                let eye = Vec3::new(
                    angle.sin() * 2.3,
                    if label == "course" { 2.1 } else { 1.02 },
                    angle.cos() * 2.3,
                );
                let focus = Vec3::Y * 0.47;
                let vp = Mat4::perspective_rh(32f32.to_radians(), 1., 0.01, 100.)
                    * Mat4::look_at_rh(eye, focus, Vec3::Y);
                let view =
                    CharView::studio(vp, eye, Vec3::new(-0.4, 0.8, 0.3).normalize(), (256, 256));
                let mut palette = vec![];
                asset.pose(
                    clip,
                    clip.map_or(0., |i| asset.clips[i].duration * k as f32 / 8.),
                    &mut palette,
                );
                let model = if label == "course" {
                    Mat4::from_scale(Vec3::splat(1.12 / asset.extent.max_element())) * asset.fit
                } else {
                    Mat4::from_translation(Vec3::Y * 0.5)
                        * Mat4::from_scale(Vec3::splat((1.15 / asset.extent.max_element()).min(1.)))
                        * Mat4::from_translation(-Vec3::Y * 0.5)
                        * asset.fit
                };
                let target = d.create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d {
                        width: 256,
                        height: 256,
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: fmt,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
                    view_formats: &[],
                });
                let mut enc = d.create_command_encoder(&Default::default());
                let mut draw = CharDraw::new(id, model, &palette);
                if asset.part_index("Copper Kite plumage").is_some() {
                    draw.parts = asset.part_mask(&["Copper Kite plumage", "crown_plumes"]);
                }
                renderer.render(
                    &d,
                    &q,
                    &mut enc,
                    &target.create_view(&Default::default()),
                    1,
                    &view,
                    [0.25, 0.33, 0.35],
                    &[draw],
                );
                let staging = d.create_buffer(&wgpu::BufferDescriptor {
                    label: None,
                    size: 256 * 256 * 4,
                    usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
                    mapped_at_creation: false,
                });
                enc.copy_texture_to_buffer(
                    target.as_image_copy(),
                    wgpu::TexelCopyBufferInfo {
                        buffer: &staging,
                        layout: wgpu::TexelCopyBufferLayout {
                            offset: 0,
                            bytes_per_row: Some(1024),
                            rows_per_image: Some(256),
                        },
                    },
                    target.size(),
                );
                q.submit([enc.finish()]);
                let (tx, rx) = std::sync::mpsc::channel();
                staging.slice(..).map_async(wgpu::MapMode::Read, move |r| {
                    let _ = tx.send(r);
                });
                d.poll(wgpu::PollType::wait_indefinitely())?;
                rx.recv()??;
                let pixels = staging.slice(..).get_mapped_range();
                let img =
                    image::RgbaImage::from_raw(256, 256, pixels.to_vec()).ok_or("readback size")?;
                if img.pixels().all(|p| p == img.get_pixel(0, 0)) {
                    return Err(format!("empty view for {label}").into());
                }
                image::imageops::replace(&mut sheet, &img, (k % 4) * 256, (k / 4) * 256);
            }
            let name = clip.map_or("turntable", |i| asset.clips[i].name.as_str());
            sheet.save(dir.join(format!("{label}-{name}.png")))?;
        }
        println!(
            "{label}: {} mesh parts, {} joints, {} clips",
            asset.parts.len(),
            asset.joint_count(),
            asset.clips.len()
        );
    }
    Ok(())
}

#[cfg(test)]
mod draw_stats {
    use super::*;

    type Corner = ([u32; 3], [u16; 4], [u32; 4], Option<usize>);
    /// Every triangle of a part: each corner's position, joints, colour as the
    /// shader sees it (vertex colour times factor, rounded), and texture.
    fn triangles(a: &CharacterAsset, mask: u64) -> Vec<[Corner; 3]> {
        let mut out: Vec<_> = a
            .prims
            .iter()
            .filter(|p| p.part < 64 && mask >> p.part & 1 == 1)
            .flat_map(|p| {
                let m = &a.materials[p.material];
                let factor = if m.tint_slot.is_some() {
                    [1., 1., 1., m.base[3]]
                } else {
                    m.base
                };
                a.indices[p.first as usize..(p.first + p.count) as usize]
                    .chunks_exact(3)
                    .map(move |t| {
                        [t[0], t[1], t[2]].map(|i| {
                            let v = &a.vertices[i as usize];
                            let mut colour = [0; 4];
                            for k in 0..4 {
                                colour[k] = (v.color[k] * factor[k] * 4096.).round() as u32;
                            }
                            (v.pos.map(f32::to_bits), v.joints, colour, m.texture)
                        })
                    })
            })
            .collect();
        out.sort_unstable();
        out
    }

    #[test]
    fn the_mantle_keeps_its_fill_and_the_head_keeps_its_outline() {
        use character_render::AlphaMode;
        for (name, bytes) in crate::scene::BIRDS.into_iter().chain(crate::scene::LODS) {
            let asset = load_bird(bytes, 64).unwrap();
            let alpha = |which: &str| {
                asset
                    .materials
                    .iter()
                    .find(|m| m.name.as_deref() == Some(which))
                    .unwrap()
                    .alpha
            };
            assert_eq!(alpha("mantle"), AlphaMode::Mask(0.), "{name}");
            assert_eq!(alpha("beak"), AlphaMode::Opaque, "{name}");
            assert_eq!(alpha("strap"), AlphaMode::Opaque, "{name}");
        }
    }

    #[test]
    fn breed_markings_preserve_the_saddle_rig_and_feather_roots() {
        for (name, bytes) in crate::scene::BIRDS.iter().chain(&crate::scene::LODS) {
            let (source, _) = CharacterAsset::load_bytes(bytes, 64).unwrap();
            let (styled, reins) = load_bird_rig(bytes, 64).unwrap();
            assert!(reins.is_some(), "{name}");
            assert_eq!(source.indices, styled.indices, "{name}");
            assert_eq!(source.vertices.len(), styled.vertices.len(), "{name}");
            assert_eq!(source.joint_count(), styled.joint_count(), "{name}");
            assert_eq!(
                (source.fit, source.extent),
                (styled.fit, styled.extent),
                "{name}"
            );

            let mut plume = vec![false; source.vertices.len()];
            for p in &source.prims {
                if source.materials[p.material].name.as_deref() == Some("plume") {
                    let start = p.first as usize;
                    for &index in &source.indices[start..start + p.count as usize] {
                        plume[index as usize] = true;
                    }
                }
            }
            let mut moved = false;
            let mut tinted = false;
            for ((a, b), feather) in source.vertices.iter().zip(&styled.vertices).zip(plume) {
                assert_eq!(
                    (a.uv, a.joints, a.weights),
                    (b.uv, b.joints, b.weights),
                    "{name}"
                );
                if a.pos != b.pos {
                    assert!(
                        feather && a.uv[1] < 1.,
                        "{name} moved a non-feather or root"
                    );
                    moved = true;
                }
                if a.color != b.color {
                    assert!(feather, "{name} recolored a non-feather");
                    tinted = true;
                }
            }
            assert!(tinted, "{name} kept the original markings");
            assert_eq!(moved, !name.starts_with("copper-kite"), "{name}");
        }
    }

    #[test]
    fn saddle_omits_only_the_four_baked_rein_strips() {
        for (name, bytes) in crate::scene::BIRDS {
            let (mut asset, joints) = load_bird_rig(bytes, 64).unwrap();
            asset.assign_tint_slots(|s| (s == "strap").then_some(1));
            let mask = asset.part_mask(&["Copper Kite plumage"]);
            let (body, masks) = mount_body(&asset, mask, joints);
            assert_ne!(masks.world, masks.saddle, "{name}");
            assert_eq!(
                triangles(&body, masks.world),
                triangles(&asset, mask),
                "{name}"
            );

            // Independent fixture from the shipped GLBs, in source triangle order.
            // Keep saddle leather and both 64-triangle cheekpieces in the middle.
            let mut expected = asset;
            let strap = expected
                .prims
                .iter_mut()
                .find(|p| {
                    mask & (1 << p.part) != 0
                        && expected.materials[p.material].name.as_deref() == Some("strap")
                })
                .unwrap();
            assert_eq!(strap.count, 1360 * 3, "{name}");
            let start = strap.first as usize;
            let indices = &mut expected.indices[start..start + strap.count as usize];
            let kept = [
                &indices[..512 * 3],
                &indices[640 * 3..704 * 3],
                &indices[832 * 3..],
            ]
            .concat();
            indices[..kept.len()].copy_from_slice(&kept);
            strap.count -= 256 * 3;
            assert_eq!(
                triangles(&body, masks.saddle),
                triangles(&expected, mask),
                "{name}"
            );
            for selection in [masks.world, masks.saddle] {
                let leather = body.prims.iter().filter(|p| {
                    selection & (1 << p.part) != 0
                        && body.materials[p.material].tint_slot == Some(1)
                });
                assert_eq!(leather.count(), 1, "{name}");
            }
        }
    }

    #[test]
    fn unrecognised_rein_geometry_keeps_the_whole_body() {
        let (mut asset, mut joints) = load_bird_rig(BIRD, 64).unwrap();
        asset.assign_tint_slots(|s| (s == "strap").then_some(1));
        let mask = asset.part_mask(&["Copper Kite plumage"]);
        // Only the lower two strips match. A partial edit would leave loose ends.
        joints.as_mut().unwrap().neck = u16::MAX;
        let (body, masks) = mount_body(&asset, mask, joints);
        assert_eq!((masks.world, masks.saddle), (mask, mask));
        assert_eq!(
            triangles(&body, character_render::ALL_PARTS),
            triangles(&asset, mask)
        );
    }

    /// A bird split into body and kit pieces holds exactly the triangles of
    /// those parts, coloured and textured the same, and in under half the
    /// primitives.
    #[test]
    fn a_split_bird_keeps_every_triangle_of_its_parts_and_no_more() {
        for (name, bytes) in crate::scene::BIRDS.iter().chain(&crate::scene::LODS) {
            let asset = load_bird(bytes, 64).unwrap();
            let body = asset.part_mask(&["Copper Kite plumage"]);
            let mut whole = 0;
            for mask in [
                body,
                asset.part_mask(&["crown_plumes"]),
                asset.part_mask(&["kit_cap"]),
                asset.part_mask(&["kit_helmet"]),
                asset.part_mask(&["kit_goggles"]),
                asset.part_mask(&["kit_visor"]),
                asset.part_mask(&["kit_scarf"]),
                asset.part_mask(&["kit_kerchief"]),
            ] {
                assert_ne!(mask, 0, "{name}");
                let piece = split_parts(&asset, mask);
                assert_eq!(
                    triangles(&piece, character_render::ALL_PARTS),
                    triangles(&asset, mask),
                    "{name}"
                );
                assert!(piece.vertices.len() <= asset.vertices.len());
                whole += piece.prims.len();
            }
            println!("{name}: {} primitives drawn as {whole}", asset.prims.len());
            assert!(whole * 2 < asset.prims.len(), "{name}");
        }
    }
}
