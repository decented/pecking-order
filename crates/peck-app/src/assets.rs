use crate::scene::{ARENA, BIRD, CREST, DEPTH};
use character_render::{CharDraw, CharView, CharacterAsset, CharacterRenderer};
use glam::{Mat4, Vec3};
use peck_session::Result;
use std::path::Path;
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
    let doc = document(bytes)?;
    if doc.skins().count() != 1 || doc.animations().any(|a| a.name().is_none()) {
        return Err("Bird requires one skin and named clips".into());
    }
    let (bird, stats) = CharacterAsset::load_bytes(bytes, texture_limit)?;
    if bird.joint_count() == 0 || bird.joint_count() > 256 || bird.clips.is_empty() {
        return Err("Missing or oversized bird rig".into());
    }
    if stats.triangles > 24000 {
        return Err(format!(
            "Bird exceeds character budget: {} triangles",
            stats.triangles
        ));
    }
    Ok(bird)
}
/// A copy of `asset` holding only the primitives of the parts in `mask`, for
/// drawing as its own instanced batch with the full asset's joint palette.
///
/// The renderer instances runs of draws that share an asset and a part mask,
/// with one draw call per primitive (two with the outline). A bird's kit (cap,
/// goggles, scarf) varies by rider, so a whole bird under a part mask splits
/// the field into one run per rider. Drawn as a body plus separate kit pieces,
/// every bird of a breed shares one body run.
///
/// The copy is always drawn whole, so primitives that differ only in their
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
