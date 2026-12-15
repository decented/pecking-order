//! Offscreen look at how a bird and its rider lean, through the real HDR post
//! chain: a hard turn at speed, the straight before it, a bank, a landing and
//! a glide, each from the side, the front and the chase camera. The rider is
//! driven along a path tick by tick first, so every spring has its history.
//! Writes PNGs to `target/qa-lean/<LEAN_TAG or "now">/`.
//!
//! cargo test --release -p pecking-order lean_capture -- --ignored --nocapture
use crate::{
    composite::bloom::{HDR, Post},
    scene::{Camera, DEPTH, Scene, graphics},
    ui::Settings,
};
use glam::Vec3;
use peck_session::*;

const W: u32 = 1024;
const H: u32 = 640;

struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
    post: Post,
}

impl Rig {
    fn render(
        &mut self,
        scene: &mut Scene,
        snap: &Snapshot,
        camera: Camera,
        settings: &Settings,
        draw: bool,
    ) -> Result<Option<Vec<u8>>> {
        let (device, queue) = (&self.device, &self.queue);
        scene.prepare(
            queue,
            Some(snap),
            (W, H),
            snap.tick as f32 / 60.,
            camera,
            settings,
        );
        if !draw {
            return Ok(None);
        }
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
        self.post.configure(device, queue, (W, H), settings);
        let view = out.create_view(&Default::default());
        let mut enc = device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.post.target().ok_or("HDR target")?,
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
        self.post
            .resolve(&mut enc, queue, &view, scene.emissive(), None);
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
        Ok(Some(bytes))
    }
}

/// Where the rider is `t` seconds before the shot (t <= 0 at the shot).
#[derive(Clone, Copy)]
struct State {
    pos: Vec3,
    vel: Vec3,
    grounded: bool,
}

/// A run along an arc that ends at `end`, heading `heading` (radians, the
/// yaw convention: +Z is 0) at `speed`, turning `rate` rad/s.
fn arc(end: Vec3, heading: f32, speed: f32, rate: f32, t: f32) -> (Vec3, Vec3) {
    let h = heading + rate * t;
    let vel = Vec3::new(h.sin(), 0., h.cos()) * speed;
    let offset = |h: f32| {
        if rate.abs() < 1e-4 {
            Vec3::new(h.sin(), 0., h.cos()) * speed * t
        } else {
            Vec3::new(-h.cos(), 0., h.sin()) * (speed / rate)
        }
    };
    let pos = if rate.abs() < 1e-4 {
        end + offset(h)
    } else {
        end + offset(h) - offset(heading)
    };
    (pos, vel)
}

/// A point on a steep banking, and its normal.
fn find_bank() -> Option<(ArenaId, Vec3, Vec3)> {
    for map in [
        ArenaId::CoopOval,
        ArenaId::Serpent,
        ArenaId::Clover,
        ArenaId::Polder,
    ] {
        for xi in -70..70 {
            for zi in -70..70 {
                let (x, z) = (xi as f32 * 2.5, zi as f32 * 2.5);
                if let Some((t, n)) = map.trace(Vec3::new(x, 60., z), Vec3::NEG_Y * 120., 0., 0.)
                    && n.y > 0.74
                    && n.y < 0.86
                {
                    return Some((map, Vec3::new(x, 60. - 120. * t, z), n));
                }
            }
        }
    }
    None
}

#[test]
#[ignore = "needs a GPU adapter; writes PNGs to target/qa-lean"]
fn lean_capture() -> Result<()> {
    let tag = std::env::var("LEAN_TAG").unwrap_or_else(|_| "now".into());
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/qa-lean")
        .join(tag);
    std::fs::create_dir_all(&dir)?;
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let post = Post::new(&device, &queue, wgpu::TextureFormat::Rgba8Unorm);
    let mut rig = Rig {
        device,
        queue,
        post,
    };
    let settings = Settings {
        effects: 2,
        shadows: 2,
        detail: 2,
        ..Settings::default()
    };
    let bank = find_bank();
    if bank.is_none() {
        eprintln!("no surf bank found; skipping the bank shots");
    }
    type Path = Box<dyn Fn(f32) -> State>;
    let ground = Vec3::new(46., 0.16, -56.);
    let mut shots: Vec<(&str, ArenaId, Path)> = vec![
        (
            "straight",
            ArenaId::Coop,
            Box::new(move |t| {
                let (pos, vel) = arc(ground, 0.4, 34., 0., t);
                State {
                    pos: pos.with_y(ground.y),
                    vel,
                    grounded: true,
                }
            }),
        ),
        (
            "turn",
            ArenaId::Coop,
            Box::new(move |t| {
                let (pos, vel) = arc(ground, 0.4, 34., 0.9, t);
                State {
                    pos: pos.with_y(ground.y),
                    vel,
                    grounded: true,
                }
            }),
        ),
        (
            "landing",
            ArenaId::Coop,
            Box::new(move |t| {
                let (pos, vel) = arc(ground, 0.4, 22., 0., t);
                // Touch down 5 ticks before the shot, after a 0.8 s fall.
                let land = -5. / 60.;
                let air = (land - t).max(0.);
                let fall = if t < land {
                    4. * air + 11.5 * air * air
                } else {
                    0.
                };
                let vy = if t < land { -(4. + 23. * air) } else { 0. };
                State {
                    pos: pos.with_y(ground.y + fall),
                    vel: vel.with_y(vy),
                    grounded: t >= land || air > 0.8,
                }
            }),
        ),
        (
            "glide",
            ArenaId::Coop,
            Box::new(move |t| {
                let (pos, vel) = arc(ground + Vec3::Y * 5., 0.4, 28., 0.6, t);
                State {
                    pos: pos.with_y(ground.y + 5. - 1.5 * t),
                    vel: vel.with_y(-1.5),
                    grounded: false,
                }
            }),
        ),
    ];
    if let Some((map, p, n)) = bank {
        let along = n.cross(Vec3::Y).normalize();
        shots.push((
            "bank",
            map,
            Box::new(move |t| {
                // Along the banking, on whatever ground is under the line.
                let flat = p + along * 26. * t;
                let y = map
                    .trace(flat + Vec3::Y * 4., Vec3::NEG_Y * 8., 0., 0.)
                    .map_or(flat.y, |(k, _)| flat.y + 4. - 8. * k);
                State {
                    pos: flat.with_y(y),
                    vel: along * 26.,
                    grounded: true,
                }
            }),
        ));
    }
    for (name, map, path) in &shots {
        let game = Game::new(
            Rules {
                map: *map,
                bots: 1,
                twists: Twists(Twists::BREAKAWAY),
                ..Rules::default()
            },
            42,
        );
        let base = game.snapshot(1001).ok_or("frame")?;
        let at = path(0.);
        eprintln!("{name}: {:?} at {}", map, at.pos);
        let heading = at.vel.x.atan2(at.vel.z);
        let forward = graphics(Vec3::new(heading.sin(), 0., heading.cos()));
        let left = Vec3::Y.cross(forward);
        let centre = graphics(at.pos) + Vec3::Y * 1.7;
        let views = [
            (
                "side",
                Camera::Vantage {
                    eye: centre + left * 6.5 + Vec3::Y * 0.3,
                    target: centre,
                    fov: 45.,
                },
            ),
            (
                "front",
                Camera::Vantage {
                    eye: centre + forward * 6.5 + Vec3::Y * 0.3,
                    target: centre,
                    fov: 45.,
                },
            ),
            (
                "chase",
                Camera::RideChase(
                    Input {
                        yaw: (heading * 10430.378) as i16,
                        pitch: -1500,
                        ..Default::default()
                    },
                    false,
                ),
            ),
        ];
        for (view, camera) in views {
            let mut scene = Scene::new(&rig.device, &rig.queue, HDR, 256)?;
            let warm = 90;
            let mut pixels = None;
            for k in 0..=warm {
                let t = (k as f32 - warm as f32) / 60.;
                let state = path(t);
                let mut s = base.clone();
                s.tick = 600 + k;
                s.own.pos = state.pos;
                s.own.vel = state.vel;
                s.own.grounded = state.grounded;
                s.own.flapped = false;
                s.own.crouched = false;
                s.own.yaw = (state.vel.x.atan2(state.vel.z) * 10430.378) as i16;
                s.own.pitch = -600;
                s.own.hp = 100;
                s.own.kit.foot_ticks = 0;
                s.others.clear();
                let camera = match camera {
                    Camera::RideChase(mut input, wide) => {
                        input.yaw = s.own.yaw;
                        Camera::RideChase(input, wide)
                    }
                    Camera::Vantage { eye, target, fov } => {
                        // The fixed shots ride along with the bird.
                        let shift = graphics(state.pos) - graphics(at.pos);
                        Camera::Vantage {
                            eye: eye + shift,
                            target: target + shift,
                            fov,
                        }
                    }
                    other => other,
                };
                let last = k == warm;
                pixels = rig.render(&mut scene, &s, camera, &settings, last)?;
            }
            image::RgbaImage::from_raw(W, H, pixels.ok_or("no frame")?)
                .ok_or("frame size")?
                .save(dir.join(format!("{name}-{view}.png")))?;
        }
    }
    Ok(())
}
