//! Offscreen check of King of the Cake through the real HDR post chain: the cake on its
//! spawn with its beacon, and the cake over a carrier with its trail. Writes PNGs to
//! `target/qa-cake/`.
//!
//! cargo test --release -p pecking-order cake_capture -- --ignored --nocapture
use crate::{
    composite::bloom::{HDR, Post},
    scene::{Camera, DEPTH, Scene, graphics},
    ui::Settings,
};
use glam::Vec3;
use peck_session::{authority::*, *};

const W: u32 = 1280;
const H: u32 = 720;

struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
    depth: wgpu::TextureView,
    out: wgpu::Texture,
    post: Post,
    scene: Scene,
}

impl Rig {
    fn new() -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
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
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        Ok(Self {
            depth: texture(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT)
                .create_view(&Default::default()),
            out: texture(
                fmt,
                wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            ),
            post: Post::new(&device, &queue, fmt),
            scene: Scene::new(&device, &queue, HDR, 256)?,
            device,
            queue,
        })
    }

    /// A new scene with no memory of earlier frames, so a changed pose doesn't animate.
    fn fresh(&mut self) -> Result<()> {
        self.scene = Scene::new(&self.device, &self.queue, HDR, 256)?;
        Ok(())
    }

    /// Render `snap` from `camera`; the 8-bit frame and whether bloom ran.
    fn render(
        &mut self,
        snap: &Snapshot,
        settings: &Settings,
        camera: Camera,
    ) -> Result<(Vec<u8>, bool)> {
        let clock = snap.tick as f32 / 60.;
        self.scene
            .prepare(&self.queue, Some(snap), (W, H), clock, camera, settings);
        self.post
            .configure(&self.device, &self.queue, (W, H), settings);
        let out = self.out.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: self.post.target().ok_or("HDR target")?,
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
                    view: &self.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(crate::scene::DEPTH_CLEAR),
                        store: wgpu::StoreOp::Discard,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            self.scene.draw(&mut pass);
        }
        let bloomed = self
            .post
            .resolve(&mut enc, &self.queue, &out, self.scene.emissive(), None);
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(W * H * 4),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            self.out.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(W * 4),
                    rows_per_image: Some(H),
                },
            },
            self.out.size(),
        );
        self.queue.submit([enc.finish()]);
        let (tx, rx) = std::sync::mpsc::channel();
        staging
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        self.device.poll(wgpu::PollType::wait_indefinitely())?;
        rx.recv()??;
        let bytes = staging.slice(..).get_mapped_range().to_vec();
        Ok((bytes, bloomed))
    }
}

fn save(name: &str, pixels: Vec<u8>) -> Result<()> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qa-cake");
    std::fs::create_dir_all(&dir)?;
    image::RgbaImage::from_raw(W, H, pixels)
        .ok_or("frame size")?
        .save(dir.join(format!("{name}.png")))?;
    Ok(())
}

/// A fixed camera at `target + from`, looking at `target`.
fn vantage(target: Vec3, from: Vec3, fov: f32) -> Camera {
    Camera::Vantage {
        eye: target + from,
        target,
        fov,
    }
}

#[test]
#[ignore = "needs a GPU adapter; writes PNGs to target/qa-cake"]
fn cake_capture() -> Result<()> {
    let mut rig = Rig::new()?;
    let settings = Settings {
        effects: 2,
        shadows: 2,
        detail: 2,
        ..Settings::default()
    };
    let mut calm = settings.clone();
    calm.accessibility.reduce_flashes = true;
    let map = ArenaId::Coop;
    let mut game = Game::new(
        Rules {
            map,
            bots: 7,
            seats: 8,
            mode: Mode::Cake,
            ..Rules::default()
        },
        9,
    );
    for _ in 0..90 {
        game.tick(Time::at_tick(u64::from(game.tick_no + 1), HZ)?)?;
    }
    // 1. The cake waiting on its spawn, from riding distance and from across the arena.
    let snap = game.broadcast_frame(1001).ok_or("frame")?;
    let cake = snap.cake.clone().ok_or("no cake in a cake match")?;
    assert!(cake.on_spawn && cake.carrier.is_none());
    let at = graphics(cake.pos);
    let (frame, bloomed) = rig.render(
        &snap,
        &settings,
        vantage(at + Vec3::Y * 0.6, Vec3::new(3.2, 1.6, 4.2), 60.),
    )?;
    assert!(
        bloomed,
        "the cake's flames and beacon must reach the bloom chain"
    );
    save("spawn-close", frame)?;
    let (frame, bloomed) = rig.render(
        &snap,
        &settings,
        vantage(at + Vec3::Y * 9., Vec3::new(30., 6., 44.), 62.),
    )?;
    assert!(bloomed);
    save("spawn-beacon", frame)?;
    let (frame, bloomed) = rig.render(
        &snap,
        &calm,
        vantage(at + Vec3::Y * 9., Vec3::new(30., 6., 44.), 62.),
    )?;
    assert!(
        !bloomed,
        "reduced flashes keeps the cake out of the bloom chain"
    );
    save("spawn-beacon-reduced-flashes", frame)?;

    // 2. A carrier with the cake over the saddle.
    let mut carried = None;
    for _ in 0..60 * 90 {
        game.tick(Time::at_tick(u64::from(game.tick_no + 1), HZ)?)?;
        if let Some(id) = game.cake_carrier()
            && let Some(snap) = game.broadcast_frame(id)
            && snap.cake.as_ref().is_some_and(|c| c.streak > 45)
            && snap.others.iter().any(|r| r.id == id && r.speed > 40)
        {
            carried = Some((id, snap));
            break;
        }
    }
    let (id, snap) = carried.ok_or("nobody carried the cake at speed")?;
    let rider = snap.others.iter().find(|r| r.id == id).ok_or("carrier")?;
    let pos = graphics(rider.position());
    let forward = graphics(
        Input {
            yaw: rider.yaw,
            ..Default::default()
        }
        .direction(),
    )
    .with_y(0.)
    .normalize_or_zero();
    let side = forward.cross(Vec3::Y);
    println!(
        "carrier {id} mounted {} speed {:.1} m/s at tick {}",
        rider.mounted,
        f32::from(rider.speed) / 7.,
        snap.tick
    );
    let (frame, bloomed) = rig.render(
        &snap,
        &settings,
        vantage(
            pos + Vec3::Y * 1.9,
            side * 4.5 - forward * 3.5 + Vec3::Y * 1.2,
            60.,
        ),
    )?;
    assert!(bloomed);
    save("carrier-side", frame)?;
    let (frame, _) = rig.render(
        &snap,
        &settings,
        vantage(
            pos + Vec3::Y * 2.,
            -forward * 7. + side * 1.5 + Vec3::Y * 1.6,
            62.,
        ),
    )?;
    save("carrier-chase", frame)?;
    // The carrier's own saddle: no cake or column through the view.
    let own = game.broadcast_frame(id).ok_or("own frame")?;
    let (frame, _) = rig.render(&own, &settings, Camera::Rider(None))?;
    save("carrier-first-person", frame)?;
    // The carrier's own chase camera.
    let aim = Input {
        yaw: own.own.yaw,
        ..Default::default()
    };
    let (frame, _) = rig.render(&own, &settings, Camera::RideChase(aim, false))?;
    assert!(
        !rig.scene.first_person,
        "the chase arm stayed in the saddle"
    );
    save("carrier-ride-chase", frame)?;
    // The same carrier on foot: the cake rides just over the jockey's head.
    rig.fresh()?;
    let mut afoot = snap.clone();
    for r in afoot.others.iter_mut().filter(|r| r.id == id) {
        r.mounted = false;
    }
    let (frame, _) = rig.render(
        &afoot,
        &settings,
        vantage(
            pos + Vec3::Y * 1.4,
            side * 3.5 - forward * 2.5 + Vec3::Y * 0.6,
            60.,
        ),
    )?;
    save("carrier-on-foot", frame)?;
    Ok(())
}
