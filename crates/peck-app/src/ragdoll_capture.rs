//! Capture the fragged-jockey ragdoll through the in-game death camera, one PNG per frame.
use super::{Camera, DEPTH, Scene};
use crate::ui::Settings;
use glam::Vec3;
use peck_session::*;

#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_ragdoll_kills() -> Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (960u32, 540u32);
    let texture = |format, usage| {
        device.create_texture(&wgpu::TextureDescriptor {
            label: None,
            size: wgpu::Extent3d {
                width: w,
                height: h,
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
    let target = texture(
        fmt,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth =
        texture(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
    let color = target.create_view(&Default::default());
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(w * h * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut scene = Scene::new(&device, &queue, fmt, 256)?;
    let game = Game::new(
        Rules {
            bots: 3,
            ..Default::default()
        },
        42,
    );
    let calm = std::env::var("PECK_CAPTURE_CALM").is_ok();
    let ages: Vec<u32> = std::env::var("PECK_CAPTURE_AGES")
        .unwrap_or_else(|_| "0,3,7,12,18,26,36,50,70,119".into())
        .split(',')
        .filter_map(|a| a.parse().ok())
        .collect();
    let mut settings = Settings::default();
    settings.effects = 2;
    settings.accessibility.reduce_motion = calm;
    settings.accessibility.reduce_flashes = calm;
    for (k, (name, weapon, speed, bearing)) in [
        ("egg", Weapon::Egg, 30u8, 0.9f32),
        ("laser", Weapon::Laser, 20, -2.4),
        ("zap", Weapon::Zap, 10, 2.0),
        ("sling", Weapon::Sling, 0, 0.3),
    ]
    .into_iter()
    .enumerate()
    {
        let mut snap = game.snapshot(1001).unwrap();
        snap.others.truncate(1);
        scene.clear_motion_history();
        snap.arena.map = ArenaId::Coop;
        snap.arena.objects.clear();
        let from = Vec3::new(0., 20., -39.);
        let (fraction, _) = snap
            .arena
            .map
            .trace(from, Vec3::NEG_Y * 24., RADIUS, HEIGHT)
            .unwrap();
        snap.own.pos = from - Vec3::Y * (24. * fraction - 0.002);
        snap.own.hp = 0;
        snap.own.kit.foot_ticks = 40;
        snap.own.shot = 0;
        snap.own.yaw = 0;
        snap.own.vel = Vec3::Z * f32::from(speed) / 7.;
        snap.own.hurt_side = 1;
        snap.own.hit_by = weapon;
        snap.own.hurt_bearing = (bearing * 10430.378) as i16;
        let hurt_tick = 600 + 400 * k as u32;
        snap.own.hurt_tick = hurt_tick;
        // The rider's own bird, startled on the other side of the pit.
        snap.arena.objects.push(ObjectView {
            id: 27,
            kind: ObjectKind::Bird,
            life_left: 0,
            livery: snap.own.livery,
            xyz: (snap.own.pos + Vec3::new(-3.2, 0., 2.4))
                .to_array()
                .map(|x| (x * 128.) as i16),
            yaw: 9000,
            velocity: [0; 3],
        });
        for age in ages.iter().copied() {
            snap.tick = hurt_tick + age;
            snap.own.dead = 120 - age as u8;
            let mut me = Remote::from_rider(snap.id, snap.own, snap.tick);
            me.speed = speed;
            snap.others[0] = me;
            scene.prepare(
                &queue,
                Some(&snap),
                (w, h),
                snap.tick as f32 / 60.,
                Camera::Fallen,
                &settings,
            );
            let mut enc = device.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: &color,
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
            enc.copy_texture_to_buffer(
                target.as_image_copy(),
                wgpu::TexelCopyBufferInfo {
                    buffer: &staging,
                    layout: wgpu::TexelCopyBufferLayout {
                        offset: 0,
                        bytes_per_row: Some(w * 4),
                        rows_per_image: Some(h),
                    },
                },
                target.size(),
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
            let img =
                image::RgbaImage::from_raw(w, h, staging.slice(..).get_mapped_range().to_vec())
                    .unwrap();
            img.save(dir.join(format!("{name}-{age:03}.png")))?;
            staging.unmap();
        }
    }
    Ok(())
}
