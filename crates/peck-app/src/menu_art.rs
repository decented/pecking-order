//! Renders the Home screen's still hero art through the real renderer, so it can be made
//! again whenever the arena's look changes. The still is also what Low and Ultra low show.
use crate::{
    composite::bloom::{HDR, Post},
    scene::{Camera, DEPTH, Scene},
    ui::{GraphicsPreset, Settings},
};
use peck_session::{authority::*, *};

const SIZE: (u32, u32) = (1280, 1152);
/// A fixed seed and tick: the picture is the same every time it is made.
const SEED: u64 = 4217;
const TICK: u64 = 300;
const SUBJECT: u64 = 1001;

/// Where the subject rides and which way it faces, in the arena's own coordinates.
#[derive(Clone, Copy)]
struct Staging {
    x: f32,
    z: f32,
    /// Bearing of travel in radians, clockwise from +z.
    heading: f32,
}
/// The grandstand crowd behind the rider and the rival at the bend, as the first still
/// had neither.
const CHOSEN: Staging = Staging {
    x: 58.,
    z: 0.,
    heading: 2.967_06,
};

impl Staging {
    /// The subject at a gallop with a rival ahead and to one side, both firing eye beams.
    fn compose(self, game: &Game) -> Result<Snapshot> {
        let mut frame = game.snapshot(SUBJECT).ok_or("missing subject rider")?;
        let map = frame.arena.map;
        let ahead = Vec3::new(self.heading.sin(), 0., self.heading.cos());
        let side = Vec3::new(ahead.z, 0., -ahead.x);
        let ground = |p: Vec3| {
            map.trace(p.with_y(12.), Vec3::NEG_Y * 24., 0., 0.)
                .map_or(0., |(t, _)| 12. - 24. * t)
        };
        let place = |p: Vec3| p.with_y(ground(p) + 0.01);
        let heading = |bearing: f32| (bearing * 10430.378) as i32 as i16;
        let own = place(Vec3::new(self.x, 0., self.z));
        let rival = place(own - ahead * 11. - side * 3.5);
        frame.own.pos = own;
        frame.own.vel = ahead * 14.;
        frame.own.yaw = heading(self.heading);
        frame.own.pitch = 0;
        frame.own.kit.foot_ticks = 0;
        frame.own.grounded = true;
        frame.own.hp = 100;
        frame.own.dead = 0;
        frame.own.hurt_tick = 0;
        frame.own.shot = frame.tick;
        frame.own.kit.last_weapon = Weapon::Laser;
        frame.own.beam = own + ahead * 20. + Vec3::Y * 1.7;
        frame.arena.objects.clear();
        frame.others.truncate(1);
        let mut other = Remote::from_rider(
            frame.others[0].id,
            {
                let mut r = frame.own;
                r.pos = rival;
                r.vel = ahead * 9.;
                r.yaw = heading(self.heading + 0.25);
                r.livery = Appearance {
                    breed: 2,
                    rider: 1,
                    coat: 3,
                    ..Appearance::default()
                }
                .pack();
                r.beam = own + ahead * 6. + Vec3::Y * 1.7;
                r
            },
            frame.tick,
        );
        other.last_shot = frame.tick;
        other.weapon = Weapon::Laser;
        frame.others[0] = other;
        // Draw the subject with the others, as the match chase view does.
        frame
            .others
            .push(Remote::from_rider(frame.id, frame.own, frame.tick));
        Ok(frame)
    }
}

/// Render the Coop at High quality with riders in the fight, in the framing of the original
/// screenshot: a chase view of a rider mid-gallop with rivals ahead.
///
/// `PECK_MENU_ART=assets/runtime/coop-menu.png cargo test --release -p pecking-order
/// render_coop_menu_art -- --ignored` writes the still. `PECK_MENU_TICKS=600,900,1200`
/// writes one numbered candidate for each tick next to it instead, for choosing a moment.
#[test]
#[ignore = "requires a GPU and writes PECK_MENU_ART"]
fn render_coop_menu_art() -> Result<()> {
    let out = std::path::PathBuf::from(std::env::var("PECK_MENU_ART")?);
    // `PECK_MENU_SCENES=x,z,heading_degrees;...` renders candidates; without it the chosen one.
    let scenes: Vec<Staging> = std::env::var("PECK_MENU_SCENES").map_or_else(
        |_| vec![CHOSEN],
        |list| {
            list.split(';')
                .filter_map(|item| {
                    let n: Vec<f32> = item
                        .split(',')
                        .filter_map(|v| v.trim().parse().ok())
                        .collect();
                    (n.len() == 3).then(|| Staging {
                        x: n[0],
                        z: n[1],
                        heading: n[2].to_radians(),
                    })
                })
                .collect()
        },
    );
    let ins = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(ins.request_adapter(&Default::default()))?;
    let (d, q) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        memory_hints: crate::gpu::MEMORY,
        ..Default::default()
    }))?;
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let mut settings = Settings {
        output: 2,
        ..Settings::default()
    };
    GraphicsPreset::High.apply(&mut settings);
    let make = |format, usage| {
        d.create_texture(&wgpu::TextureDescriptor {
            label: Some("menu art"),
            size: wgpu::Extent3d {
                width: SIZE.0,
                height: SIZE.1,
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
    let color = make(
        fmt,
        wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
    );
    let color_view = color.create_view(&Default::default());
    let depth =
        make(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT).create_view(&Default::default());
    let mut post = Post::new(&d, &q, fmt);
    post.configure(&d, &q, SIZE, &settings);
    let mut scene = Scene::new(&d, &q, HDR, 1024)?;
    let rules = Rules {
        bots: 6,
        seats: 8,
        ..Default::default()
    };
    let mut game = Game::new(rules, SEED);
    let staging = d.create_buffer(&wgpu::BufferDescriptor {
        label: None,
        size: u64::from(SIZE.0 * SIZE.1 * 4),
        usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
        mapped_at_creation: false,
    });
    for (n, scene_spec) in scenes.iter().enumerate() {
        while u64::from(game.tick_no) < TICK {
            game.tick(Time::at_tick(u64::from(game.tick_no) + 1, HZ)?)?;
        }
        let frame = scene_spec.compose(&game)?;
        scene.clear_motion_history();
        scene.prepare(
            &q,
            Some(&frame),
            SIZE,
            frame.tick as f32 / 60.,
            Camera::Finish,
            &settings,
        );
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("menu art"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: post.target().ok_or("missing HDR target")?,
                    resolve_target: None,
                    depth_slice: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.67,
                            g: 0.79,
                            b: 0.79,
                            a: 1.,
                        }),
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
        post.resolve(&mut enc, &q, &color_view, scene.emissive(), None);
        enc.copy_texture_to_buffer(
            color.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(SIZE.0 * 4),
                    rows_per_image: Some(SIZE.1),
                },
            },
            color.size(),
        );
        q.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        d.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let rgba = image::RgbaImage::from_raw(
            SIZE.0,
            SIZE.1,
            staging.slice(..).get_mapped_range().to_vec(),
        )
        .ok_or("unexpected readback size")?;
        staging.unmap();
        let rgb = image::DynamicImage::ImageRgba8(rgba).to_rgb8();
        let path = if scenes.len() == 1 {
            out.clone()
        } else {
            out.with_file_name(format!(
                "{}-{n}.png",
                out.file_stem()
                    .and_then(|s| s.to_str())
                    .unwrap_or("menu-art")
            ))
        };
        rgb.save(path)?;
    }
    Ok(())
}
