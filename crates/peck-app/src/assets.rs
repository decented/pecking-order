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
