//! Capture the Gallop Gallery at fixed points of a scripted run, for review:
//! `PECK_CAPTURE_DIR=... cargo test --release -p pecking-order capture_gallery -- --ignored`.
use crate::{
    scene::{Camera, DEPTH, Scene, fairground::on_line, graphics},
    ui::Settings,
};
use glam::Vec3;
use peck_session::authority::Authority;
use peck_session::gallery::course;
use peck_session::*;

const W: u32 = 1024;
const H: u32 = 640;

#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_gallery() -> Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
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
    let target = texture(
        fmt,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let depth =
        texture(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
    let color = target.create_view(&Default::default());
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(W * H * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    let mut scene = Scene::new(&device, &queue, fmt, 256)?;
    let settings = Settings {
        detail: 3,
        ..Settings::default()
    };
    let mut shoot = |snap: &Snapshot, camera: Camera, name: &str| -> Result<()> {
        scene.prepare(
            &queue,
            Some(snap),
            (W, H),
            snap.tick as f32 / 60.,
            camera,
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
                    bytes_per_row: Some(W * 4),
                    rows_per_image: Some(H),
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
        let img = image::RgbaImage::from_raw(W, H, staging.slice(..).get_mapped_range().to_vec())
            .unwrap();
        img.save(dir.join(format!("{name}.png")))?;
        staging.unmap();
        Ok(())
    };

    let mut game = Game::new(Rules::gallery(), 3);
    game.seat_for_capture(1);
    let snap = |game: &Game| {
        let mut s = game.snapshot(1).unwrap();
        s.others.clear();
        s
    };
    let first = snap(&game);
    shoot(
        &first,
        Camera::Vantage {
            eye: Vec3::new(95., 95., 130.),
            target: Vec3::new(0., 0., 0.),
            fov: 52.,
        },
        "gallery-overview",
    )?;
    shoot(&first, Camera::Rider(None), "gallery-start")?;
    // Ride the line at 22 m/s, looking at whatever target is up.
    let speed = 22.;
    let mut along = -course::RUN_UP;
    let marks = [
        (20., "gallery-warm-up"),
        (95., "gallery-sweeper"),
        (300., "gallery-chicane"),
        (560., "gallery-jump"),
        (680., "gallery-high"),
        (760., "gallery-pens"),
        (850., "gallery-slider"),
        (960., "gallery-behind"),
    ];
    let mut next = 0;
    let mut killed = false;
    while next < marks.len() {
        along += speed * DT;
        let (pos, dir) = on_line(along);
        game.place_for_capture(1, pos + Vec3::Y * 0.004, dir * speed);
        let time = authority::Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        // Knock down the first target in the sweeper, to see it fall.
        let view = game.gallery_view().unwrap();
        if !killed
            && along > 110.
            && let Some(seat) = view.targets.iter().find_map(|t| match t {
                TargetState::Up { seat, .. } => Some(*seat),
                _ => None,
            })
        {
            game.knock_down_for_capture(1001 + u64::from(seat));
            killed = true;
        }
        let (mark, name) = marks[next];
        if along >= mark {
            next += 1;
            let mut s = snap(&game);
            // Aim at the nearest target that is up, else down the line.
            let eye = s.own.eye();
            let aim = course::TARGETS
                .iter()
                .zip(&view.targets)
                .filter(|(_, st)| matches!(st, TargetState::Up { .. }))
                .map(|(t, _)| t.at + Vec3::Y * 0.55)
                .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)))
                .map_or(dir, |at| (at - eye).normalize());
            s.own.yaw = (aim.x.atan2(aim.z) * 10430.378) as i32 as i16;
            s.own.pitch = (aim.y.asin() * 20860.75) as i16;
            shoot(&s, Camera::Rider(None), name)?;
            if name == "gallery-sweeper" {
                let eye = graphics(s.own.pos) + Vec3::new(0., 30., 0.) - graphics(dir) * 30.;
                shoot(
                    &s,
                    Camera::Vantage {
                        eye,
                        target: graphics(s.own.pos + dir * 30.),
                        fov: 50.,
                    },
                    "gallery-sweeper-above",
                )?;
            }
        }
    }
    Ok(())
}
