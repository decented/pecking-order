//! Offscreen look at the Bag of Seed (v70) through the real HDR post chain: a
//! rival holding the sack, pouring a mouthful in and blasting, and the same
//! from the own saddle. Writes PNGs to `target/qa-seed/`.
//!
//! cargo test --release -p pecking-order seed_capture -- --ignored --nocapture
use crate::{
    composite::bloom::{HDR, Post},
    scene::{Camera, DEPTH, Scene, graphics},
    ui::Settings,
};
use glam::Vec3;
use peck_session::*;

const W: u32 = 1024;
const H: u32 = 640;

pub(super) fn render(
    device: &wgpu::Device,
    queue: &wgpu::Queue,
    scene: &mut Scene,
    post: &mut Post,
    snap: &Snapshot,
    camera: Camera,
) -> Result<Vec<u8>> {
    let texture = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: W,
                height: H,
                depth_or_array_layers: 1,
            },
            format,
            usage,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            view_formats: &[],
        })
    };
    let depth =
        texture(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
    let out = texture(
        wgpu::TextureFormat::Rgba8Unorm,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let settings = Settings {
        effects: 2,
        shadows: 2,
        detail: 2,
        ..Settings::default()
    };
    scene.prepare(
        queue,
        Some(snap),
        (W, H),
        snap.tick as f32 / 60.,
        camera,
        &settings,
    );
    post.configure(device, queue, (W, H), &settings);
    let view = out.create_view(&Default::default());
    let mut enc = device.create_command_encoder(&Default::default());
    {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: post.target().ok_or("HDR target")?,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &depth,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(crate::scene::DEPTH_CLEAR),
                    store: wgpu::StoreOp::Discard,
                }),
                stencil_ops: None,
            }),
            ..Default::default()
        });
        scene.draw(&mut pass);
    }
    post.resolve(&mut enc, queue, &view, scene.emissive(), None);
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(W * H * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    enc.copy_texture_to_buffer(
        out.as_image_copy(),
        wgpu::TexelCopyBufferInfo {
            buffer: &staging,
            layout: wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(W * 4),
                rows_per_image: Some(H),
            },
        },
        out.size(),
    );
    queue.submit([enc.finish()]);
    let (tx, rx) = std::sync::mpsc::channel();
    staging
        .slice(..)
        .map_async(wgpu::MapMode::Read, move |result| {
            let _ = tx.send(result);
        });
    device.poll(wgpu::PollType::wait_indefinitely())?;
    rx.recv()??;
    let bytes = staging.slice(..).get_mapped_range().to_vec();
    Ok(bytes)
}

#[test]
#[ignore = "needs a GPU adapter; writes PNGs to target/qa-seed"]
fn seed_capture() -> Result<()> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qa-seed");
    std::fs::create_dir_all(&dir)?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let mut post = Post::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm);
    let game = Game::new(
        Rules {
            map: ArenaId::Coop,
            bots: 1,
            ..Rules::default()
        },
        42,
    );
    let mut snap = game.snapshot(1001).ok_or("frame")?;
    assert!(Balance::at(snap.version).seed_brawl());
    let pos = Vec3::new(46., 0.16, -56.);
    snap.own.pos = pos;
    snap.own.vel = Vec3::ZERO;
    snap.own.yaw = 0;
    snap.own.pitch = -1200;
    snap.own.hp = 100;
    snap.own.kit.foot_ticks = 0;
    snap.tick = 600;
    snap.others = vec![Remote::from_rider(2, snap.own, snap.tick)];
    snap.others[0].livery = Appearance {
        coat_rgb: Some([37, 166, 183]),
        ..Default::default()
    }
    .pack();
    let rival = pos + Vec3::new(0., 0., 8.);
    for (name, own) in [
        ("rival-held", false),
        ("rival-blast-2", false),
        ("rival-blast-8", false),
        ("rival-tip", false),
        ("rival-pour", false),
        ("rival-snap", false),
        ("own-held", true),
        ("own-blast-2", true),
        ("own-blast-8", true),
        ("own-pour", true),
    ] {
        let mut scene = Scene::new(&device, &queue, HDR, 256)?;
        let mut s = snap.clone();
        let (blast, refill) = match name.rsplit('-').next() {
            Some("2") => (Some(2), None),
            Some("8") => (Some(8), None),
            Some("tip") => (Some(10), Some(80)),
            Some("pour") => (Some(45), Some(45)),
            Some("snap") => (Some(83), Some(7)),
            _ => (None, None),
        };
        let mouth = SeedMouth {
            blasts: if refill.is_some() { 0 } else { 3 },
            mouthfuls: 1,
            refill: refill.unwrap_or(0),
        };
        let shot = blast.map_or(0, |b| s.tick - b);
        if own {
            s.own.kit.selected = 1;
            s.own.kit.slots[0] = Slot {
                weapon: Weapon::Seed,
                ammo: if refill.is_some() { 8 } else { 7 },
            };
            s.own.kit.last_weapon = Weapon::Seed;
            s.own.shot = shot;
            s.own.beam = s.own.eye() + Vec3::Z * 10.;
            s.others[0].xyz = [0, -10000, 0];
        } else {
            let other = &mut s.others[0];
            other.xyz = rival.to_array().map(|c| (c * 128.) as i16);
            other.mounted = true;
            other.speed = 0;
            other.yaw = 16384;
            other.heading = 16384;
            other.pitch = 0;
            other.hp = 100;
            other.hurt_age = u8::MAX;
            other.held = Weapon::Seed;
            other.weapon = Weapon::Seed;
            other.last_shot = shot;
            other.charge = mouth.pack();
            s.own.kit.last_weapon = Weapon::Laser;
            s.own.shot = 0;
        }
        let camera = if own {
            Camera::Rider(None)
        } else {
            let at = graphics(rival) + Vec3::Y * 2.2;
            Camera::Vantage {
                eye: at + Vec3::new(0., 0.2, -3.2),
                target: at,
                fov: 45.,
            }
        };
        // Two frames, so the scene has a history to blend from.
        render(&device, &queue, &mut scene, &mut post, &s, camera)?;
        let pixels = render(&device, &queue, &mut scene, &mut post, &s, camera)?;
        image::RgbaImage::from_raw(W, H, pixels)
            .ok_or("frame size")?
            .save(dir.join(format!("{name}.png")))?;
    }
    Ok(())
}
