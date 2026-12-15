//! Offscreen checks of the HDR combat effects through the real post chain.
//!
//! * A sunny arena frame without combat matches the old 8-bit path within 2/255 mean.
//! * A sideways laser shot leaves a halo wider than 6 px at 1280x720.
//! * Reduced combat flashes keeps the beam out of the bloom chain.
use super::{HDR, Post};
use crate::{
    composite::Composite,
    scene::{Camera, DEPTH, Scene},
    ui::Settings,
};
use glam::Vec3;
use peck_session::*;

const W: u32 = 1280;
const H: u32 = 720;

struct Rig {
    device: wgpu::Device,
    queue: wgpu::Queue,
    depth: wgpu::TextureView,
    ldr: wgpu::Texture,
    out: wgpu::Texture,
    black: wgpu::TextureView,
    composite: Composite,
    post: Post,
    old: Scene,
    new: Scene,
}

fn half(bits: u16) -> f32 {
    let sign = if bits & 0x8000 != 0 { -1. } else { 1. };
    let exp = i32::from((bits >> 10) & 0x1f);
    let frac = f32::from(bits & 0x3ff);
    sign * match exp {
        0 => frac * 2f32.powi(-24),
        31 => f32::INFINITY,
        _ => (1. + frac / 1024.) * 2f32.powi(exp - 15),
    }
}

impl Rig {
    /// Changing frame settings alone leaves the original 256px textures and
    /// 4x filtering loaded. Match the live arena loader for preset comparisons.
    fn load_preset(&mut self, settings: &Settings) -> Result<()> {
        let texture = 256 << settings.texture.min(2);
        let filtering = crate::scene::anisotropy(settings);
        self.new = Scene::with_anisotropy(&self.device, &self.queue, HDR, texture, filtering)?;
        println!("texture limit {texture}, anisotropy {filtering}x");
        Ok(())
    }

    fn new() -> Result<Self> {
        let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
        println!("Adapter {}", adapter.get_info().name);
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
        let use_all = wgpu::TextureUsages::RENDER_ATTACHMENT
            | wgpu::TextureUsages::TEXTURE_BINDING
            | wgpu::TextureUsages::COPY_SRC;
        let fmt = wgpu::TextureFormat::Rgba8Unorm;
        let black = device
            .create_texture(&wgpu::TextureDescriptor {
                label: None,
                size: wgpu::Extent3d {
                    width: 1,
                    height: 1,
                    depth_or_array_layers: 1,
                },
                format: HDR,
                usage: wgpu::TextureUsages::TEXTURE_BINDING,
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                view_formats: &[],
            })
            .create_view(&Default::default());
        Ok(Self {
            depth: texture(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT)
                .create_view(&Default::default()),
            ldr: texture(fmt, use_all),
            out: texture(fmt, use_all),
            black,
            composite: Composite::new(&device, fmt),
            post: Post::new(&device, &queue, fmt),
            old: Scene::new(&device, &queue, fmt, 256)?,
            new: Scene::new(&device, &queue, HDR, 256)?,
            device,
            queue,
        })
    }

    fn world_pass(
        enc: &mut wgpu::CommandEncoder,
        view: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        scene: &Scene,
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view,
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
                view: depth,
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

    fn read(&self, texture: &wgpu::Texture, texel: u32) -> Result<Vec<u8>> {
        let staging = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: u64::from(W * H * texel),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        let mut enc = self.device.create_command_encoder(&Default::default());
        enc.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &staging,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(W * texel),
                    rows_per_image: Some(H),
                },
            },
            texture.size(),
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
        Ok(bytes)
    }

    /// The pre-HDR path: an 8-bit world, straight out or through the old composite.
    fn before(&mut self, snap: &Snapshot, settings: &Settings, camera: Camera) -> Result<Vec<u8>> {
        let clock = snap.tick as f32 / 60.;
        self.old
            .prepare(&self.queue, Some(snap), (W, H), clock, camera, settings);
        let ldr = self.ldr.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        Self::world_pass(&mut enc, &ldr, &self.depth, &self.old);
        let sheen = settings.effects >= 2 && !settings.accessibility.reduce_flashes;
        let composite = settings.antialias || sheen;
        if composite {
            let input = self.composite.bind(
                &self.device,
                &ldr,
                &self.black,
                settings.antialias,
                sheen,
                false,
                1.,
            );
            let out = self.out.create_view(&Default::default());
            self.composite.draw(&mut enc, &input, &out, None);
        }
        self.queue.submit([enc.finish()]);
        self.read(if composite { &self.out } else { &self.ldr }, 4)
    }

    /// The game path: HDR world, bloom chain and tonemapped resolve. `force` runs the
    /// bloom chain even without emissive light, as on any frame where someone fires.
    /// Returns the 8-bit frame, the peak HDR channel values and whether bloom ran.
    fn after_with(
        &mut self,
        snap: &Snapshot,
        settings: &Settings,
        camera: Camera,
        force: bool,
    ) -> Result<(Vec<u8>, Vec<f32>, bool)> {
        let clock = snap.tick as f32 / 60.;
        self.new
            .prepare(&self.queue, Some(snap), (W, H), clock, camera, settings);
        self.post
            .configure(&self.device, &self.queue, (W, H), settings);
        let out = self.out.create_view(&Default::default());
        let mut enc = self.device.create_command_encoder(&Default::default());
        Self::world_pass(
            &mut enc,
            self.post.target().ok_or("HDR target")?,
            &self.depth,
            &self.new,
        );
        let bloomed = self.post.resolve(
            &mut enc,
            &self.queue,
            &out,
            force || self.new.emissive(),
            None,
        );
        self.queue.submit([enc.finish()]);
        let hdr = self.read(self.post.hdr_texture().ok_or("HDR texture")?, 8)?;
        let peaks = hdr
            .chunks_exact(8)
            .map(|p| {
                (0..3)
                    .map(|c| half(u16::from_le_bytes([p[c * 2], p[c * 2 + 1]])))
                    .fold(0f32, f32::max)
            })
            .collect();
        Ok((self.read(&self.out, 4)?, peaks, bloomed))
    }

    fn after(&mut self, snap: &Snapshot, settings: &Settings) -> Result<(Vec<u8>, Vec<f32>, bool)> {
        self.after_with(snap, settings, Camera::Rider(None), false)
    }

    /// A Low-preset frame rendered at 80% and upscaled: old nearest blit against the
    /// HDR resolve with the bloom chain forced on.
    fn scaled(&mut self, snap: &Snapshot, settings: &Settings) -> Result<f64> {
        let world = (
            (W as f32 * settings.scale).round() as u32,
            (H as f32 * settings.scale).round() as u32,
        );
        let make = |format, usage| {
            self.device
                .create_texture(&wgpu::TextureDescriptor {
                    label: None,
                    size: wgpu::Extent3d {
                        width: world.0,
                        height: world.1,
                        depth_or_array_layers: 1,
                    },
                    format,
                    usage,
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        };
        let depth = make(DEPTH, wgpu::TextureUsages::RENDER_ATTACHMENT);
        let ldr = make(
            wgpu::TextureFormat::Rgba8Unorm,
            wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
        );
        let clock = snap.tick as f32 / 60.;
        let out = self.out.create_view(&Default::default());
        let camera = Camera::Rider(None);
        self.old
            .prepare(&self.queue, Some(snap), world, clock, camera, settings);
        let mut enc = self.device.create_command_encoder(&Default::default());
        Self::world_pass(&mut enc, &ldr, &depth, &self.old);
        wgpu::util::TextureBlitter::new(&self.device, wgpu::TextureFormat::Rgba8Unorm).copy(
            &self.device,
            &mut enc,
            &ldr,
            &out,
        );
        self.queue.submit([enc.finish()]);
        let old = self.read(&self.out, 4)?;
        self.new
            .prepare(&self.queue, Some(snap), world, clock, camera, settings);
        self.post
            .configure(&self.device, &self.queue, world, settings);
        let mut enc = self.device.create_command_encoder(&Default::default());
        Self::world_pass(
            &mut enc,
            self.post.target().ok_or("HDR target")?,
            &depth,
            &self.new,
        );
        self.post.resolve(&mut enc, &self.queue, &out, true, None);
        self.queue.submit([enc.finish()]);
        Ok(mean_difference(&old, &self.read(&self.out, 4)?))
    }
}

fn arena() -> Snapshot {
    let game = Game::new(
        Rules {
            bots: 3,
            ..Default::default()
        },
        42,
    );
    let mut snap = game.snapshot(1001).unwrap();
    snap.others.truncate(1);
    let pos = Vec3::new(46., 0.16, -56.);
    snap.own.pos = pos;
    snap.own.vel = Vec3::ZERO;
    snap.own.yaw = 0;
    snap.own.shot = 0;
    snap.own.kit.last_weapon = Weapon::Laser;
    let other = &mut snap.others[0];
    other.xyz = (pos + Vec3::new(0., 0., 6.))
        .to_array()
        .map(|c| (c * 128.) as i16);
    other.speed = 0;
    other.yaw = -15000;
    other.pitch = 0;
    other.hp = 100;
    other.hurt_age = 255;
    other.held = Weapon::Laser;
    other.weapon = Weapon::Laser;
    other.last_shot = 0;
    snap.arena.objects.clear();
    snap.tick = 600;
    snap
}

fn mean_difference(a: &[u8], b: &[u8]) -> f64 {
    let sum: u64 = a
        .chunks_exact(4)
        .zip(b.chunks_exact(4))
        .map(|(p, q)| (0..3).map(|c| u64::from(p[c].abs_diff(q[c]))).sum::<u64>())
        .sum();
    sum as f64 / f64::from(W * H * 3)
}

/// Median over image columns left of the shooter of the tallest run of changed pixels.
fn beam_height(calm: &[u8], shot: &[u8]) -> (f32, usize) {
    let changed = |x: u32, y: u32| {
        let i = ((y * W + x) * 4) as usize;
        (0..3).any(|c| calm[i + c].abs_diff(shot[i + c]) > 20)
    };
    let mut runs = Vec::new();
    let mut total = 0;
    for x in 0..(W as f32 * 0.40) as u32 {
        let (mut best, mut run) = (0, 0);
        for y in 0..H {
            if changed(x, y) {
                run += 1;
                total += 1;
                best = best.max(run);
            } else {
                run = 0;
            }
        }
        if best > 0 {
            runs.push(best);
        }
    }
    runs.sort_unstable();
    (runs.get(runs.len() / 2).copied().unwrap_or(0) as f32, total)
}

fn save(name: &str, pixels: Vec<u8>) -> Result<()> {
    if let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") {
        std::fs::create_dir_all(&dir)?;
        image::RgbaImage::from_raw(W, H, pixels)
            .ok_or("frame size")?
            .save(std::path::Path::new(&dir).join(format!("vfx-after-{name}.png")))?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a GPU"]
fn hdr_bloom_keeps_calm_frames_and_widens_laser_halos() -> Result<()> {
    let mut rig = Rig::new()?;
    let calm = arena();

    // 1. Calm frames: identical to the 8-bit path within 2/255 on Low and on High.
    let low = Settings::default();
    let high = Settings {
        effects: 2,
        texture: 2,
        shadows: 2,
        detail: 2,
        antialias: true,
        ..Settings::default()
    };
    let mut views = vec![
        (
            "Coop saddle Low",
            calm.clone(),
            low.clone(),
            Camera::Rider(None),
        ),
        (
            "Coop saddle High",
            calm.clone(),
            high.clone(),
            Camera::Rider(None),
        ),
    ];
    for map in ArenaId::ALL {
        let mut overview = calm.clone();
        overview.arena.map = map;
        for (tier, settings) in [("Low", &low), ("High", &high)] {
            views.push((
                if tier == "Low" {
                    "overview Low"
                } else {
                    "overview High"
                },
                overview.clone(),
                settings.clone(),
                Camera::Trackside,
            ));
        }
    }
    for (label, snap, settings, camera) in &views {
        let old = rig.before(snap, settings, *camera)?;
        // Force the chain on: a calm frame must not glow when someone fires elsewhere.
        let (new, peaks, bloomed) = rig.after_with(snap, settings, *camera, true)?;
        let label = format!("{label} {:?}", snap.arena.map);
        let mut sorted = peaks.clone();
        sorted.sort_unstable_by(f32::total_cmp);
        let diff = mean_difference(&old, &new);
        println!(
            "{label}: calm mean |diff| {diff:.3}/255, HDR peak max {:.3}, p99.9 {:.3}, over 1.0: {}, bloom ran: {bloomed}",
            sorted[sorted.len() - 1],
            sorted[sorted.len() * 999 / 1000],
            peaks.iter().filter(|p| **p > 1.).count(),
        );
        assert!(diff <= 2., "{label} calm frame drifted {diff:.3}/255");
        assert!(bloomed);
        if label.starts_with("Coop saddle Low") {
            save("calm", new)?;
        }
    }
    let mut scaled = low.clone();
    crate::ui::GraphicsPreset::Low.apply(&mut scaled);
    let diff = rig.scaled(&calm, &scaled)?;
    println!("Low preset at 80% scale: calm mean |diff| {diff:.3}/255 against the nearest blit");
    assert!(diff <= 2., "scaled calm frame drifted {diff:.3}/255");

    // 2. A rival's sideways laser: halo height across the beam at 1280x720.
    let (calm_frame, _, _) = rig.after(&calm, &low)?;
    let mut shot = calm.clone();
    shot.others[0].last_shot = shot.tick;
    shot.others[0].end = (shot.others[0].position() + Vec3::new(-7., 1.8, 1.))
        .to_array()
        .map(|c| (c * 128.) as i16);
    let (laser, peaks, bloomed) = rig.after(&shot, &low)?;
    let (height, pixels) = beam_height(&calm_frame, &laser);
    let hot = peaks.iter().filter(|p| **p > 1.).count();
    println!(
        "Laser: halo {height} px tall (median), {pixels} changed pixels, {hot} HDR pixels, bloom ran: {bloomed}"
    );
    assert!(bloomed, "the laser frame must run the bloom chain");
    assert!(height > 6., "laser halo only {height} px");
    save("opponent-eye-beams", laser)?;

    // 3. Reduced combat flashes: same beam, no flares and no bloom.
    let mut calm_settings = low.clone();
    calm_settings.accessibility.reduce_flashes = true;
    let (calm_reduced, _, _) = rig.after(&calm, &calm_settings)?;
    let (reduced, peaks, bloomed) = rig.after(&shot, &calm_settings)?;
    let (reduced_height, reduced_pixels) = beam_height(&calm_reduced, &reduced);
    let hot = peaks.iter().filter(|p| **p > 1.).count();
    println!(
        "Reduced flashes: halo {reduced_height} px, {reduced_pixels} changed pixels, {hot} HDR pixels, bloom ran: {bloomed}"
    );
    assert!(!bloomed);
    assert!(reduced_pixels < pixels);
    save("opponent-eye-beams-reduced-flashes", reduced)?;

    // 4. Review captures of the other emissive effects.
    let mut own = calm.clone();
    own.own.shot = own.tick;
    own.own.kit.last_weapon = Weapon::Laser;
    own.own.beam = own.own.eye() + Vec3::Z * 6.;
    save("eye-beams", rig.after(&own, &low)?.0)?;

    let mut zap = calm.clone();
    zap.own.shot = zap.tick;
    zap.own.kit.last_weapon = Weapon::Zap;
    zap.own.kit.selected = 1;
    zap.own.kit.slots[0] = Slot {
        weapon: Weapon::Zap,
        ammo: peck_session::Balance::at(zap.version).ammo(Weapon::Zap),
    };
    zap.own.beam = zap.own.eye() + Vec3::new(-3.2, -0.6, 20.);
    save("zap-discharge", rig.after(&zap, &low)?.0)?;
    zap.own.shot = 0;
    zap.own.kit.charge = 48;
    save("charge-at-forks", rig.after(&zap, &low)?.0)?;

    let mut blast = calm.clone();
    blast.arena.objects.push(ObjectView {
        velocity: [0; 3],
        id: 3,
        kind: ObjectKind::Explosion,
        life_left: 21,
        livery: 0,
        xyz: (blast.own.pos + Vec3::new(-1., 0.45, 4.5))
            .to_array()
            .map(|c| (c * 128.) as i16),
        yaw: 0,
    });
    // The eye-beam laser leaves both hands on the reins. Hold the Egg Launcher, as the
    // pre-HDR capture did, so the review frame shows the held weapon through the HDR path.
    let reins = rig.after(&blast, &low)?.0;
    blast.own.kit.last_weapon = Weapon::Egg;
    blast.own.kit.selected = 1;
    blast.own.kit.slots[0] = Slot {
        weapon: Weapon::Egg,
        ammo: peck_session::Balance::at(blast.version).ammo(Weapon::Egg),
    };
    let held = rig.after(&blast, &low)?.0;
    let diff = mean_difference(&reins, &held);
    println!("Held Egg Launcher against hands on the reins: mean |diff| {diff:.2}/255");
    assert!(
        diff > 1.,
        "the held Egg Launcher does not draw in the HDR path"
    );
    save("blast-front", held)?;

    let mut hit = calm.clone();
    hit.others[0].hurt_age = 3;
    hit.others[0].hurt_side = -1;
    save("hit-reaction", rig.after(&hit, &low)?.0)?;

    // A burn on the stand wall to the left, fresh and then cooled.
    let eye = calm.own.eye();
    let wall = (0..40).find_map(|k| {
        // Sweep from straight ahead out to both sides, looking for a nearby wall.
        let a = (k / 2) as f32 * 0.05 * if k % 2 == 0 { 1. } else { -1. };
        let dir = Vec3::new(-a.sin(), -0.02, a.cos()).normalize();
        let (t, n) = calm.arena.map.trace(eye, dir * 40., 0., 0.)?;
        (40. * t > 4. && 40. * t < 20. && n.y.abs() < 0.5).then_some((dir, 40. * t))
    });
    if let Some((dir, range)) = wall {
        println!("Scorch test wall at {range:.1} m");
        let end = eye + dir * range;
        let mut burn = calm.clone();
        burn.own.shot = burn.tick;
        burn.own.beam = end;
        burn.arena.objects.push(ObjectView {
            velocity: [0; 3],
            id: 77,
            kind: ObjectKind::Scorch,
            life_left: 255,
            livery: 0,
            xyz: (end - dir * 0.04).to_array().map(|c| (c * 128.) as i16),
            yaw: 0,
        });
        save("scorch-fresh", rig.after(&burn, &low)?.0)?;
        burn.tick += 20;
        save("scorch-glowing", rig.after(&burn, &low)?.0)?;
        burn.tick += 300;
        save("scorch-cooled", rig.after(&burn, &low)?.0)?;
    }
    Ok(())
}

/// Round 20: your own Laser Eyes at a gallop and at the redline, fired at
/// the aim point. The bloom lifts the frame round the sight (a disc of the
/// HUD's keep-out, 48 px at 1280x720) by no more than a gentle wash, so the
/// sight and its ring word stay readable; Reduced combat flashes runs no
/// bloom at all. Saves `vfx-after-own-beam-{gallop,redline}.png`.
#[test]
#[ignore = "requires a GPU"]
fn own_laser_bloom_spares_the_sight() -> Result<()> {
    let mut rig = Rig::new()?;
    let low = Settings::default();
    let high = Settings {
        effects: 2,
        texture: 2,
        shadows: 2,
        detail: 2,
        antialias: true,
        ..Settings::default()
    };
    // The mean lift of the 8-bit frame inside the sight's disc, and the
    // share of its pixels lifted past 60/255.
    let lift = |calm: &[u8], shot: &[u8]| {
        let (cx, cy, r) = (W as f32 * 0.5, H as f32 * 0.5, 48_f32);
        let (mut sum, mut washed, mut n) = (0u64, 0u32, 0u32);
        for y in (cy - r) as u32..(cy + r) as u32 {
            for x in (cx - r) as u32..(cx + r) as u32 {
                if (x as f32 + 0.5 - cx).hypot(y as f32 + 0.5 - cy) > r {
                    continue;
                }
                let i = ((y * W + x) * 4) as usize;
                let up: u32 = (0..3)
                    .map(|c| u32::from(shot[i + c].saturating_sub(calm[i + c])))
                    .sum();
                sum += u64::from(up);
                washed += u32::from(up / 3 > 60);
                n += 1;
            }
        }
        (
            sum as f64 / f64::from(n * 3),
            f64::from(washed) / f64::from(n),
        )
    };
    for (band, speed) in [
        ("trot", 10.5),
        ("canter", 16.),
        ("gallop", 22.),
        ("redline", 30.),
    ] {
        for (tier, settings) in [("Low", &low), ("High", &high)] {
            let mut calm = arena();
            calm.others.clear();
            calm.own.vel = Vec3::Z * speed;
            // The standard rules: one steady beam, its strength by speed.
            calm.twists = peck_session::Twists::STANDARD;
            let (still, _, _) = rig.after(&calm, settings)?;
            let mut own = calm.clone();
            own.own.shot = own.tick;
            own.own.kit.last_weapon = Weapon::Laser;
            let aim = Input {
                yaw: own.own.yaw,
                pitch: own.own.pitch,
                ..Default::default()
            }
            .direction();
            own.own.beam = own.own.eye() + aim * 25.;
            crate::scene::combat_fx::TEST_FULL_OWN_GLOW.with(|g| g.set(true));
            let full = rig.after(&own, settings);
            crate::scene::combat_fx::TEST_FULL_OWN_GLOW.with(|g| g.set(false));
            let (full, _, _) = full?;
            let (full_mean, full_share) = lift(&still, &full);
            let (fired, _, bloomed) = rig.after(&own, settings)?;
            let (mean, share) = lift(&still, &fired);
            println!(
                "own beam {band} {tier}: sight disc lift {mean:.1}/255, {:.0}% washed, bloom ran: {bloomed} \
                 (at a rival's full glow {full_mean:.1}/255, {:.0}%)",
                share * 100.,
                full_share * 100.
            );
            assert!(bloomed || speed < 20., "{band} {tier}: the own beam blooms");
            assert!(
                mean < full_mean || speed < 20.,
                "{band} {tier}: toned down for the firer"
            );
            assert!(
                mean <= OWN_BEAM_SIGHT_LIFT && share <= 0.35,
                "{band} {tier}: the bloom washes the sight: {mean:.1}/255, {:.0}%",
                share * 100.
            );
            if tier == "Low" {
                save(&format!("own-beam-{band}"), fired)?;
            }
            let mut calm_settings = settings.clone();
            calm_settings.accessibility.reduce_flashes = true;
            let (_, _, bloomed) = rig.after(&own, &calm_settings)?;
            assert!(
                !bloomed,
                "{band} {tier}: Reduced combat flashes keeps it out of bloom"
            );
        }
    }
    Ok(())
}

/// The most the own beam may lift the sight's disc, mean per channel.
const OWN_BEAM_SIGHT_LIFT: f64 = 64.;

/// Same-view review frames of the Coop stands, its crowd and a rival's laser on each preset.
#[test]
#[ignore = "requires a GPU"]
fn capture_preset_views() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the preset views");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut stands = arena();
    // Stand on the straight below the grandstand and face it, with the rival ahead firing
    // across the view.
    let spot = Vec3::new(58., 0., -20.);
    let (t, _) = stands
        .arena
        .map
        .trace(spot.with_y(25.), Vec3::NEG_Y * 28., 0., 0.)
        .ok_or("no ground below the stands view")?;
    stands.own.pos = spot.with_y(25. - 28. * t + 0.16);
    stands.own.yaw = 13000;
    let ahead = Input {
        yaw: stands.own.yaw,
        ..Default::default()
    }
    .direction();
    let across = Vec3::Y.cross(ahead).normalize();
    let rival = stands.own.pos + ahead * 7.;
    let other = &mut stands.others[0];
    other.xyz = rival.to_array().map(|c| (c * 128.) as i16);
    other.last_shot = stands.tick;
    other.end = (rival + across * 8. + Vec3::Y * 1.8)
        .to_array()
        .map(|c| (c * 128.) as i16);
    let mut beam = arena();
    beam.others[0].last_shot = beam.tick;
    beam.others[0].end = (beam.others[0].position() + Vec3::new(-7., 1.8, 1.))
        .to_array()
        .map(|c| (c * 128.) as i16);
    for preset in [
        crate::ui::GraphicsPreset::UltraLow,
        crate::ui::GraphicsPreset::Low,
        crate::ui::GraphicsPreset::Medium,
        crate::ui::GraphicsPreset::High,
        crate::ui::GraphicsPreset::Ultra,
    ] {
        let mut settings = Settings {
            output: 1,
            ..Settings::default()
        };
        preset.apply(&mut settings);
        rig.load_preset(&settings)?;
        let tier = preset.label().to_lowercase().replace(' ', "-");
        for (view, snap) in [("stands", &stands), ("beam", &beam)] {
            let (frame, _, bloomed) = rig.after(snap, &settings)?;
            println!("{view} on {}: bloom ran: {bloomed}", preset.label());
            image::RgbaImage::from_raw(W, H, frame)
                .ok_or("frame size")?
                .save(dir.join(format!("perf-{view}-{tier}.png")))?;
        }
    }
    Ok(())
}

/// Review frames of each match arena: a ring of rider-height views and the
/// trackside overview, for the art pass.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_arenas() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the arena views");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::High.apply(&mut settings);
    for map in ArenaId::ALL {
        let mut snap = arena();
        snap.arena.map = map;
        snap.others.clear();
        let name = format!("{map:?}").to_lowercase();
        let (frame, _, _) = rig.after_with(&snap, &settings, Camera::Trackside, false)?;
        image::RgbaImage::from_raw(W, H, frame)
            .ok_or("frame size")?
            .save(dir.join(format!("{name}-overview.png")))?;
        for k in 0..8 {
            let a = k as f32 * std::f32::consts::TAU / 8.;
            let radius = if k % 2 == 0 { 25. } else { 50. };
            let spot = map.scale_xz(Vec3::new(a.cos() * radius, 0., a.sin() * radius));
            let Some((t, _)) = map.trace(spot.with_y(40.), Vec3::NEG_Y * 60., 0., 0.) else {
                continue;
            };
            snap.own.pos = spot.with_y(40. - 60. * t + 0.16);
            // Face across the arena, past its centre.
            let look = -spot.normalize() + Vec3::new(-a.sin(), 0., a.cos()) * 0.4;
            let yaw = look.x.atan2(look.z);
            snap.own.yaw = (yaw / std::f32::consts::PI * 32767.) as _;
            let (frame, _, _) = rig.after(&snap, &settings)?;
            image::RgbaImage::from_raw(W, H, frame)
                .ok_or("frame size")?
                .save(dir.join(format!("{name}-{k}.png")))?;
        }
        // Out over the edge net, toward the outskirts.
        for (k, spot, yaw) in [
            (8, Vec3::new(62., 0., 30.), 0.5f32),
            (9, Vec3::new(-62., 0., -40.), -2.2),
        ] {
            let spot = map.scale_xz(spot);
            if let Some((t, _)) = map.trace(spot.with_y(40.), Vec3::NEG_Y * 60., 0., 0.) {
                snap.own.pos = spot.with_y(40. - 60. * t + 0.16);
                snap.own.yaw = ((std::f32::consts::FRAC_PI_2 * yaw.signum() + yaw * 0.3)
                    / std::f32::consts::PI
                    * 32767.) as _;
                let (frame, _, _) = rig.after(&snap, &settings)?;
                image::RgbaImage::from_raw(W, H, frame)
                    .ok_or("frame size")?
                    .save(dir.join(format!("{name}-{k}.png")))?;
            }
        }
    }
    Ok(())
}

/// The arenas built for speed: the menu's overview and a rider's view from
/// the high line of the first banking, looking along it.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_speed_arenas() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the arena views");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::High.apply(&mut settings);
    for map in ArenaId::ALL {
        let Some(spec) = map.spec() else { continue };
        let mut snap = arena();
        snap.arena.map = map;
        snap.others.clear();
        let name = map.slug();
        let (eye, target) = crate::scene::speed_arena_overview(map);
        let overview = Camera::Vantage {
            eye,
            target,
            fov: 56.,
        };
        let (frame, _, _) = rig.after_with(&snap, &settings, overview, false)?;
        image::RgbaImage::from_raw(W, H, frame)
            .ok_or("frame size")?
            .save(dir.join(format!("{name}-overview.png")))?;
        let lane = spec.lanes[0];
        for (shot, at) in [("bank", lane.len() / 3), ("bank-exit", lane.len() * 3 / 4)] {
            let look = lane[at + 1] - lane[at];
            snap.own.pos = lane[at] + Vec3::Y * 0.16;
            snap.own.yaw = (look.x.atan2(look.z) / std::f32::consts::PI * 32767.) as _;
            let (frame, _, _) = rig.after(&snap, &settings)?;
            image::RgbaImage::from_raw(W, H, frame)
                .ok_or("frame size")?
                .save(dir.join(format!("{name}-{shot}.png")))?;
        }
        // Where a road winds between levels: the view down it from near its
        // top, and the floor it comes down to.
        if let Some(road) = spec.roads.first() {
            let top = road.len() - 6;
            let floor = Vec3::new(30., 0.16, -24.);
            for (shot, at, towards) in [
                ("road", road[top] + Vec3::Y * 0.16, road[top - 2]),
                ("floor", floor, Vec3::new(-10., 3., 8.)),
            ] {
                let look = towards - at;
                snap.own.pos = at;
                snap.own.yaw = (look.x.atan2(look.z) / std::f32::consts::PI * 32767.) as _;
                let (frame, _, _) = rig.after(&snap, &settings)?;
                image::RgbaImage::from_raw(W, H, frame)
                    .ok_or("frame size")?
                    .save(dir.join(format!("{name}-{shot}.png")))?;
            }
        }
        // A rider's view of the first and the last thing that moves here,
        // from fifteen metres towards the middle of the arena.
        let movers = map.movers();
        for (shot, index) in [("mover", 0), ("mover-far", movers.len().saturating_sub(1))] {
            let Some(mover) = movers.get(index) else {
                break;
            };
            // When it is going its fastest: a boulder with its dust behind it.
            let fastest = (0..mover.period())
                .max_by(|a, b| {
                    let pace = |t: &u32| mover.pose(*t, 0.).vel.length();
                    pace(a).total_cmp(&pace(b))
                })
                .unwrap_or(0);
            snap.tick = fastest + 20;
            let pose = mover.pose(snap.tick, 0.);
            let inward = -pose.pos.with_y(0.).normalize_or_zero();
            let aside = Vec3::new(-inward.z, 0., inward.x);
            let from = pose.pos + (inward + aside * 0.45).normalize() * 15.;
            let Some((t, _)) = map.trace(from.with_y(40.), Vec3::NEG_Y * 60., 0., 0.) else {
                continue;
            };
            snap.own.pos = from.with_y(40. - 60. * t + 0.16);
            let look = pose.pos - snap.own.pos;
            snap.own.yaw = (look.x.atan2(look.z) / std::f32::consts::PI * 32767.) as _;
            let (frame, _, _) = rig.after(&snap, &settings)?;
            image::RgbaImage::from_raw(W, H, frame)
                .ok_or("frame size")?
                .save(dir.join(format!("{name}-{shot}.png")))?;
        }
    }
    Ok(())
}

/// The results podium on each match arena, as the results screen frames
/// it (slid toward the open gap between the panel and the standings),
/// across the camera's ease in and its swing: `podium-NAME-SECONDS.png`.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_podium() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the podium views");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::High.apply(&mut settings);
    let mut demo = Exhibition::new();
    demo.step()?;
    let lounge = demo.frame().ok_or("a frame")?;
    let stands: Vec<_> = lounge
        .others
        .iter()
        .take(3)
        .enumerate()
        .map(|(i, r)| crate::finale::Stand {
            id: 1 + i as u64,
            livery: r.livery,
            score: 0,
        })
        .collect();
    rig.new.view_shift =
        crate::ui::backdrop_pan(crate::ui::Page::Results, egui::vec2(W as f32, H as f32));
    for map in ArenaId::ALL {
        let mut base = lounge.clone();
        base.arena.map = map;
        let site = crate::finale::Site::find(map);
        let frame = crate::finale::staged(&base, site, &stands);
        let name = format!("{map:?}").to_lowercase();
        println!("{name}: site {} facing {:.2}", site.pos, site.azimuth);
        for clock in [0., 3., 7., 14., 21.] {
            let shot = crate::finale::orbit(frame.clone(), site, base.tick, clock, false, 1., 1.);
            let (pixels, _, _) = rig.after_with(&shot.frame, &settings, shot.camera, false)?;
            image::RgbaImage::from_raw(W, H, pixels)
                .ok_or("frame size")?
                .save(dir.join(format!("podium-{name}-{clock:02}.png")))?;
        }
    }
    Ok(())
}

/// A rider held forward from a spawn until pinned to a wall, in each match
/// arena and on the Gorge Run drop-in: the saddle view with the eye's lean off
/// the wall (`wall-NAME-after`) and without it (`wall-NAME-before`). Prints the
/// share of each frame that isn't the wall face, judged as pixels within a
/// small colour distance of the frame's centre.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_wall_wedge() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the wall views");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::High.apply(&mut settings);
    for (map, id) in [
        (ArenaId::Coop, 1),
        (ArenaId::CoopXl, 1),
        (ArenaId::RedGorge, 3),
        (ArenaId::Thornwatch, 2),
        (ArenaId::GorgeRun, 1),
    ] {
        let mut rider = Rider::spawn_for(map, id, 0);
        let yaw = rider.yaw;
        let mut wedged = 0;
        for _ in 0..60 * 30 {
            move_on(
                map,
                &mut rider,
                Input {
                    forward: 1,
                    yaw,
                    ..Default::default()
                },
                map == ArenaId::GorgeRun,
            );
            let mut probe = arena();
            probe.arena.map = map;
            probe.own = rider;
            if crate::wall_wedge::pressed_to_wall(&probe) {
                wedged += 1;
                if wedged > 30 {
                    break;
                }
            }
        }
        let name = format!("{map:?}").to_lowercase();
        if wedged <= 30 {
            println!("{name}: spawn {id} never met a wall");
            continue;
        }
        let mut snap = arena();
        snap.arena.map = map;
        snap.others.clear();
        snap.own = rider;
        for (lean, label) in [(false, "before"), (true, "after")] {
            crate::wall_wedge::NO_CLEARANCE.store(!lean, std::sync::atomic::Ordering::Relaxed);
            let (frame, _, _) = rig.after(&snap, &settings)?;
            let image = image::RgbaImage::from_raw(W, H, frame).ok_or("frame size")?;
            let centre = *image.get_pixel(W / 2, H / 3);
            let wall = image
                .pixels()
                .filter(|p| {
                    (0..3)
                        .map(|c| (i32::from(p[c]) - i32::from(centre[c])).abs())
                        .sum::<i32>()
                        < 60
                })
                .count();
            println!(
                "{name} {label}: {:.0}% of the frame is not the wall face",
                100. * (1. - wall as f64 / f64::from(W * H))
            );
            image.save(dir.join(format!("wall-{name}-{label}.png")))?;
        }
    }
    crate::wall_wedge::NO_CLEARANCE.store(false, std::sync::atomic::Ordering::Relaxed);
    Ok(())
}

/// A kill at a gallop from the saddle, the victim 8 m ahead, frame by frame
/// over the punch at default settings (`punch-default-TT`) and with Reduce
/// motion (`punch-still-TT`). The victim holds the hit and flashes in both;
/// only the default set's camera moves. Prints, per frame, the share of
/// pixels off the settled frame, and the share where the two sets differ:
/// the punch alone.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_kill_punch() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the kill punch");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut snap = arena();
    // The arena helper's open spot, looking down the field.
    let own = snap.own.pos;
    snap.own.yaw = 0;
    snap.own.vel = Vec3::new(0., 0., 22.);
    snap.last_frag.tick = 400;
    {
        let victim = &mut snap.others[0];
        victim.xyz = (own + Vec3::new(0., 0., 8.))
            .to_array()
            .map(|c| (c * 128.) as i16);
        victim.yaw = 32000;
        victim.hp = 0;
        victim.mounted = false;
        victim.hurt_side = 1;
    }
    let ages = [0u32, 1, 2, 3, 4, 5, 6, 8, 14, 23, 30];
    let mut sets = Vec::new();
    for (label, reduce) in [("default", false), ("still", true)] {
        let mut settings = Settings {
            output: 1,
            ..Settings::default()
        };
        crate::ui::GraphicsPreset::High.apply(&mut settings);
        settings.accessibility.reduce_motion = reduce;
        let mut frames = Vec::new();
        for age in ages {
            snap.tick = 400 + age;
            snap.others[0].hurt_age = age as u8;
            let (frame, _, _) = rig.after(&snap, &settings)?;
            frames.push(frame.clone());
            image::RgbaImage::from_raw(W, H, frame)
                .ok_or("frame size")?
                .save(dir.join(format!("punch-{label}-{age:02}.png")))?;
        }
        sets.push(frames);
    }
    let share = |a: &[u8], b: &[u8]| {
        let off = a
            .chunks(4)
            .zip(b.chunks(4))
            .filter(|(p, q)| p.iter().zip(q.iter()).any(|(x, y)| x.abs_diff(*y) > 6))
            .count();
        100. * off as f64 / f64::from(W * H)
    };
    for (label, frames) in ["default", "still"].iter().zip(&sets) {
        let settled = frames.last().unwrap();
        let off: Vec<String> = frames
            .iter()
            .map(|f| format!("{:.1}", share(f, settled)))
            .collect();
        println!("{label}: % of pixels off the settled frame by age {ages:?}: {off:?}");
    }
    let punch: Vec<String> = sets[0]
        .iter()
        .zip(&sets[1])
        .map(|(a, b)| format!("{:.1}", share(a, b)))
        .collect();
    println!("the punch alone (default against still), %: {punch:?}");
    Ok(())
}

const ARENA_CONTROL_LOOKS: [(&str, f32, f32); 6] = [
    ("forward", 0., 0.),
    ("yaw-left-045", -45., 0.),
    ("yaw-left-090", -90., 0.),
    ("yaw-left-135", -135., 0.),
    ("pitch-up-025", 0., 25.),
    ("pitch-down-025", 0., -25.),
];

fn arena_control_aim(yaw: f32, pitch: f32) -> Input {
    Input {
        yaw: (yaw * (32768. / 180.)).round() as i16,
        pitch: (pitch * (32768. / 90.)).round() as i16,
        ..Default::default()
    }
}

fn arena_controls_snapshot() -> Snapshot {
    let game = Game::new(
        Rules {
            bots: 1,
            twists: Twists::STANDARD,
            ..Default::default()
        },
        42,
    );
    let mut snap = game.snapshot(1001).expect("arena rider");
    snap.arena.objects.clear();
    snap.tick = 600;
    // Open floor on the south side of The Coop.
    snap.own.pos = Vec3::new(24., 0.16, -60.);
    snap.own.vel = Vec3::Z * 24.;
    snap.own.yaw = 0;
    snap.own.pitch = 0;
    snap.own.grounded = true;
    snap.own.kit = Loadout::default();
    snap
}

#[test]
fn arena_controls_fixture_has_clear_saddle_sightlines() {
    let snap = arena_controls_snapshot();
    assert_eq!(snap.arena.map, ArenaId::Coop);
    assert_eq!(snap.twists, Twists::STANDARD);
    assert!(snap.breakaway.is_some());
    assert!(snap.own.grounded && snap.own.hp > 0 && snap.own.dead == 0);
    assert_eq!(snap.own.kit.foot_ticks, 0);
    assert_eq!(snap.own.vel, Vec3::Z * 24.);
    assert!(snap.others.is_empty() && snap.arena.objects.is_empty());
    let eye = snap.own.eye();
    for (label, yaw, pitch) in ARENA_CONTROL_LOOKS {
        let level = arena_control_aim(yaw, 0.).direction();
        let aim = arena_control_aim(yaw, pitch).direction();
        for span in [level * 12., aim * 3.] {
            assert!(
                snap.arena.map.trace(eye, span, 0., 0.).is_none(),
                "{label}: cover in the saddle sightline"
            );
        }
    }
}

/// Look down the two lines from cheek rings to gloves at a fixed stride.
/// Keep the output size constant to compare silhouettes across detail settings.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_saddle_reins() -> Result<()> {
    use crate::ui::GraphicsPreset;
    let dir = std::path::PathBuf::from(
        std::env::var_os("PECK_CAPTURE_DIR").ok_or("set PECK_CAPTURE_DIR for the rein captures")?,
    );
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut snap = arena_controls_snapshot();
    let aim = arena_control_aim(0., -25.);
    snap.own.pitch = aim.pitch;
    for preset in [
        GraphicsPreset::UltraLow,
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
    ] {
        let mut settings = Settings {
            output: 1,
            speed_fov: false,
            ..Settings::default()
        };
        preset.apply(&mut settings);
        rig.load_preset(&settings)?;
        settings.shadows = 0;
        let tier = preset.label().to_lowercase().replace(' ', "-");
        for (breed, (name, _)) in crate::scene::BIRDS.into_iter().enumerate() {
            snap.own.livery = Appearance {
                breed,
                ..Appearance::unpack(snap.own.livery)
            }
            .pack();
            let (pixels, _, _) =
                rig.after_with(&snap, &settings, Camera::Rider(Some(aim)), false)?;
            assert!(rig.new.first_person);
            let path = dir.join(format!("reins-{name}-{tier}.png"));
            image::save_buffer(path, &pixels, W, H, image::ColorType::Rgba8)?;
        }
    }
    Ok(())
}

/// Compare the same rider, daylight and camera with each mount. A shared
/// custom coat makes it possible to judge markings without relying on paint.
#[test]
#[ignore = "requires a graphics adapter and PECK_CAPTURE_DIR"]
fn capture_mount_styles() -> Result<()> {
    use crate::ui::GraphicsPreset;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut finale = crate::finale::Finale::default();
    for preset in [GraphicsPreset::UltraLow, GraphicsPreset::Ultra] {
        let mut settings = Settings {
            output: 1,
            ..Settings::default()
        };
        preset.apply(&mut settings);
        rig.load_preset(&settings)?;
        let tier = preset.label().to_lowercase().replace(' ', "-");
        for (breed, (name, _)) in crate::scene::BIRDS.into_iter().enumerate() {
            for (look, coat, headwear) in [("natural", 0, 0), ("team", 4, 1)] {
                let livery = Appearance {
                    breed,
                    coat,
                    headwear,
                    ..Appearance::default()
                }
                .pack();
                let shot = finale.quality_preview(livery).ok_or("no preview rider")?;
                let (pixels, _, _) = rig.after_with(&shot.frame, &settings, shot.camera, false)?;
                let path = dir.join(format!("mount-{name}-{look}-{tier}.png"));
                image::save_buffer(path, &pixels, W, H, image::ColorType::Rgba8)?;
            }
        }
    }
    Ok(())
}

/// Four saddle cameras, their live HUD painters and the final composite.
#[test]
#[ignore = "requires a graphics adapter and PECK_CAPTURE_DIR"]
fn capture_couch_match() -> Result<()> {
    use crate::ui::{GraphicsPreset, GuestHud, TextSize};
    use peck_session::authority::{Authority, Time};
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        ..Settings::default()
    };
    GraphicsPreset::Medium.apply(&mut settings);
    settings.accessibility.large_hud = true;
    settings.accessibility.text_size = TextSize::Huge;
    rig.load_preset(&settings)?;
    let mut game = Game::new(
        Rules {
            map: ArenaId::CoopXl,
            seats: 8,
            bots: 8,
            twists: Twists::STANDARD,
            ..Rules::default()
        },
        247,
    );
    for tick in 1..=600 {
        game.tick(Time::at_tick(tick, HZ)?)?;
    }
    let scores: Vec<_> = game.scores().collect();
    let parts = crate::ui::split_parts(4);
    let size = (W, H);
    let render_size = (
        (W as f32 * settings.scale).round() as u32,
        (H as f32 * settings.scale).round() as u32,
    );
    let depth = crate::gpu::depth(&rig.device, render_size.0, render_size.1);
    rig.post.set_viewport(parts[0]);
    rig.post
        .configure(&rig.device, &rig.queue, render_size, &settings);

    let mut views = crate::gpu::Views::default();
    let mut huds = Vec::with_capacity(parts.len());
    let mut primary_viewpoint = crate::scene::Viewpoint::default();
    for (seat, &part) in parts.iter().enumerate() {
        let frame = game.snapshot(1001 + seat as u64).ok_or("missing saddle")?;
        let pixels = crate::gpu::view_pixels(render_size, part).ok_or("empty view")?;
        rig.new.clear_motion_history();
        rig.new.prepare(
            &rig.queue,
            Some(&frame),
            (pixels[2], pixels[3]),
            frame.tick as f32 / HZ as f32,
            Camera::Rider(None),
            &settings,
        );
        let mut enc = rig.device.create_command_encoder(&Default::default());
        views.draw(
            &rig.new,
            &mut enc,
            rig.post.target().ok_or("missing HDR target")?,
            &depth,
            pixels,
            None,
        );
        rig.queue.submit([enc.finish()]);
        if seat == 0 {
            primary_viewpoint = rig.new.viewpoint;
        }
        huds.push(GuestHud {
            number: seat + 1,
            frame: Some(frame),
            scores: scores.clone(),
            bindings: settings.controller_bindings.clone(),
            peck_verb: "Hold RB".into(),
            matrix: rig.new.matrix,
            camera_yaw: rig.new.viewpoint.yaw,
            ..Default::default()
        });
    }
    let ctx = egui::Context::default();
    let mut fonts = egui::FontDefinitions::default();
    fonts.font_data.insert(
        "barlow".into(),
        std::sync::Arc::new(egui::FontData::from_static(include_bytes!(
            "../../../assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf"
        ))),
    );
    fonts.families.insert(
        egui::FontFamily::Name("Display".into()),
        vec!["barlow".into()],
    );
    ctx.set_fonts(fonts);
    let out = crate::ui::capture_couch_hud(
        &ctx,
        egui::Rect::from_min_size(egui::Pos2::ZERO, egui::vec2(W as f32, H as f32)),
        (&huds[0], primary_viewpoint),
        &huds[1..],
        &parts,
        settings,
    );
    let mut hud = egui_wgpu::Renderer::new(
        &rig.device,
        wgpu::TextureFormat::Rgba8Unorm,
        Default::default(),
    );
    for (id, delta) in &out.textures_delta.set {
        hud.update_texture(&rig.device, &rig.queue, *id, delta);
    }
    let jobs = ctx.tessellate(out.shapes, out.pixels_per_point);
    let screen = egui_wgpu::ScreenDescriptor {
        size_in_pixels: [size.0, size.1],
        pixels_per_point: out.pixels_per_point,
    };
    let output = rig.out.create_view(&Default::default());
    let mut enc = rig.device.create_command_encoder(&Default::default());
    rig.post
        .resolve(&mut enc, &rig.queue, &output, views.emissive, None);
    let extras = hud.update_buffers(&rig.device, &rig.queue, &mut enc, &jobs, &screen);
    {
        let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("couch HUD"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &output,
                resolve_target: None,
                depth_slice: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        hud.render(&mut pass.forget_lifetime(), &jobs, &screen);
    }
    rig.queue.submit(extras.into_iter().chain([enc.finish()]));
    save("couch-match", rig.read(&rig.out, 4)?)
}

/// Compare the same gallop stride from six looks, with an Egg Launcher held to
/// the side and a chase reference for the bird's travel line.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_arena_controls() -> Result<()> {
    let dir = std::path::PathBuf::from(
        std::env::var_os("PECK_CAPTURE_DIR")
            .ok_or("set PECK_CAPTURE_DIR for the Arena captures")?,
    );
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        speed_fov: false,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::High.apply(&mut settings);
    // Keep world shadows out of same-camera pose comparisons.
    settings.shadows = 0;
    let base = arena_controls_snapshot();
    let save = |label: &str, pixels: &[u8]| -> Result<()> {
        let path = dir.join(format!("arena-controls-{label}.png"));
        image::save_buffer(&path, pixels, W, H, image::ColorType::Rgba8)?;
        println!("{}", path.display());
        Ok(())
    };
    let saddle = |rig: &mut Rig, snap: &Snapshot, aim: Input| -> Result<Vec<u8>> {
        let (pixels, _, _) = rig.after_with(snap, &settings, Camera::Rider(Some(aim)), false)?;
        assert!(rig.new.first_person);
        let eye = rig.new.viewpoint.position;
        let target = crate::scene::graphics(eye + aim.direction() * 3.);
        let clip = rig.new.matrix * target.extend(1.);
        assert!(
            clip.w > 0. && clip.x.abs().max(clip.y.abs()) < 0.001 * clip.w,
            "camera missed its input aim {aim:?}"
        );
        Ok(pixels)
    };

    let mut side = None;
    for (label, yaw, pitch) in ARENA_CONTROL_LOOKS {
        let aim = arena_control_aim(yaw, pitch);
        let mut snap = base.clone();
        snap.own.yaw = aim.yaw;
        snap.own.pitch = aim.pitch;
        let pixels = saddle(&mut rig, &snap, aim)?;
        save(label, &pixels)?;
        if yaw == -90. {
            side = Some((snap, aim, pixels, rig.new.matrix));
        }
    }

    let (side, aim, reins, side_view) = side.expect("90-degree side look");
    let mut held = side.clone();
    held.own.kit.selected = 1;
    held.own.kit.slots[0] = Slot {
        weapon: Weapon::Egg,
        ammo: Balance::at(held.version).ammo(Weapon::Egg),
    };
    let item = saddle(&mut rig, &held, aim)?;
    save("yaw-left-090-held-egg", &item)?;
    assert!(rig.new.matrix.abs_diff_eq(side_view, 1e-4));

    let (chase, _, _) = rig.after_with(&held, &settings, Camera::Chase, false)?;
    save("chase-held-egg", &chase)?;
    let eye = rig.new.viewpoint.position;
    let rider = held.own.pos + Vec3::Y * 1.4;
    let clip = rig.new.matrix * crate::scene::graphics(rider).extend(1.);
    assert!(!rig.new.first_person && eye.z < held.own.pos.z - 4.);
    assert!(!held.arena.map.occluded(eye, rider));
    assert!(clip.w > 0. && clip.x.abs().max(clip.y.abs()) < 0.9 * clip.w);

    // Same camera, location and speed. Only the bird's travel direction changes.
    let mut aligned = side;
    aligned.own.vel = -Vec3::X * 24.;
    let aligned = saddle(&mut rig, &aligned, aim)?;
    assert!(rig.new.matrix.abs_diff_eq(side_view, 1e-4));
    assert!(
        mean_difference(&reins, &aligned) > 0.05,
        "travel change missing"
    );
    // At full left the right hand is behind the camera frustum. Turning
    // towards the hand should bring the equipment back into view.
    let left_diff = mean_difference(&reins, &item);
    assert!(
        left_diff < 0.05,
        "right hand followed a left look: {left_diff}"
    );
    let right = arena_control_aim(65., 0.);
    let mut bare = base;
    bare.own.yaw = right.yaw;
    held.own.yaw = right.yaw;
    let empty = saddle(&mut rig, &bare, right)?;
    let right_view = rig.new.matrix;
    let visible = saddle(&mut rig, &held, right)?;
    save("yaw-right-065-held-egg", &visible)?;
    assert!(rig.new.matrix.abs_diff_eq(right_view, 1e-4));
    let right_diff = mean_difference(&empty, &visible);
    assert!(right_diff > 0.05, "right hand missing: {right_diff}");
    Ok(())
}

/// The slipstream in 3D, through the real scene and post chain: from the
/// saddle at 24 m/s behind a rival running away 12 m ahead (in the wake), at
/// 50 m (out of reach) and 12 m off to the side (off-axis). Whether each is
/// drafting comes from the rules' own test, as the authority's `drafting`
/// bit does. Each frame is set against the same frame with no wake, after
/// a second for the air to swell, and prints the share of the frame that
/// changed and the share that turned mint (the wake ribbons).
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_slipstream_scene() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the slipstream");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let base = {
        let game = Game::new(
            Rules {
                bots: 3,
                twists: Twists::STANDARD,
                ..Default::default()
            },
            42,
        );
        let mut snap = game.snapshot(1001).ok_or("snapshot")?;
        snap.others.truncate(1);
        snap.arena.objects.clear();
        snap.own.pos = Vec3::new(46., 0.16, -56.);
        snap.own.vel = Vec3::new(0., 0., 24.);
        snap.own.yaw = 0;
        snap.own.shot = 0;
        snap.own.kit.foot_ticks = 0;
        snap.own.hp = 100;
        snap.own.dead = 0;
        let other = &mut snap.others[0];
        other.speed = (24. * 7.) as u8;
        other.heading = 0;
        other.yaw = 0;
        other.pitch = 0;
        other.mounted = true;
        other.hp = 100;
        other.hurt_age = 255;
        snap
    };
    if base.breakaway.is_none() || base.version < ROUND_13_VERSION {
        return Err("the capture needs Breakaway riding at v60".into());
    }
    let render = |snap: &Snapshot| -> Result<Vec<u8>> {
        let mut rig = Rig::new()?;
        let mut settings = Settings {
            output: 1,
            ..Settings::default()
        };
        crate::ui::GraphicsPreset::High.apply(&mut settings);
        let mut frame = Vec::new();
        let mut snap = snap.clone();
        for t in 0..=60 {
            snap.tick = 600 + t;
            frame = rig.after(&snap, &settings)?.0;
        }
        Ok(frame)
    };
    for (label, ahead) in [
        ("wake-12m", Vec3::new(0., 0., 12.)),
        ("wake-50m", Vec3::new(0., 0., 50.)),
        ("off-axis-12m", Vec3::new(10.4, 0., 6.)),
    ] {
        let mut snap = base.clone();
        snap.others[0].xyz = (snap.own.pos + ahead).to_array().map(|c| (c * 128.) as i16);
        snap.drafting = in_slipstream(&snap.own, snap.others.iter().filter_map(Wake::of));
        let shown = crate::rider_cues::drafting(&snap);
        let with = render(&snap)?;
        // The same frame without the authority's bit: same riders, same
        // poses, no wake drawn.
        let mut still = snap.clone();
        still.drafting = false;
        let without = render(&still)?;
        let (mut changed, mut mint) = (0, 0);
        for (p, q) in with.chunks(4).zip(without.chunks(4)) {
            if p.iter().zip(q).take(3).any(|(a, b)| a.abs_diff(*b) > 20) {
                changed += 1;
                // Mint laid over the red track adds green and takes red away;
                // the white air streaks add red as well.
                let added = |c: usize| i32::from(p[c]) - i32::from(q[c]);
                if added(1) > 30 && added(0) < 0 {
                    mint += 1;
                }
            }
        }
        let share = |n: u32| 100. * f64::from(n) / f64::from(W * H);
        println!(
            "{label}: drafting {shown}; {:.2}% of the frame changed, {:.2}% mint",
            share(changed),
            share(mint)
        );
        for (name, pixels) in [("on", with), ("still", without)] {
            image::RgbaImage::from_raw(W, H, pixels)
                .ok_or("frame size")?
                .save(dir.join(format!("slipstream-{label}-{name}.png")))?;
        }
        if label == "wake-12m" {
            assert!(shown, "12 m behind a running rival is in the wake");
            assert!(share(mint) >= 0.3, "wake ribbons: {:.2}% mint", share(mint));
        } else {
            assert!(!shown, "{label} is out of the wake");
            assert!(share(mint) < 0.05, "{label}: {:.2}% mint", share(mint));
        }
    }
    Ok(())
}

#[test]
#[ignore = "requires a graphics adapter"]
fn split_filters_keep_the_other_seats_dark() -> Result<()> {
    let mut rig = Rig::new()?;
    let mut settings = Settings::default();
    crate::ui::GraphicsPreset::Ultra.apply(&mut settings);
    let out = rig.out.create_view(&Default::default());
    for width in [1., 0.5] {
        rig.post.set_viewport([0., 0., width, 0.5]);
        rig.post
            .configure(&rig.device, &rig.queue, (W, H), &settings);
        let hdr = rig.post.hdr_texture().unwrap();
        let mut pixels = vec![0u16; (W * H * 4) as usize];
        let edge = (W as f32 * width) as u32;
        for y in H / 2 - 8..H / 2 {
            for x in edge - 8..edge {
                let i = ((y * W + x) * 4) as usize;
                pixels[i..i + 3].fill(0x4800); // 8.0 in binary16
            }
        }
        rig.queue.write_texture(
            hdr.as_image_copy(),
            bytemuck::cast_slice(&pixels),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(W * 8),
                rows_per_image: None,
            },
            hdr.size(),
        );
        let mut enc = rig.device.create_command_encoder(&Default::default());
        assert!(rig.post.resolve(&mut enc, &rig.queue, &out, true, None));
        rig.queue.submit([enc.finish()]);
        let frame = rig.read(&rig.out, 4)?;
        let mut halo = false;
        for (i, pixel) in frame.as_chunks::<4>().0.iter().enumerate() {
            let (x, y) = (i as u32 % W, i as u32 / W);
            if x >= edge || y >= H / 2 {
                assert_eq!(pixel[0], 0, "glow leaked at {x}, {y}");
            } else if x < edge - 8 || y < H / 2 - 8 {
                halo |= pixel[0] > 0;
            }
        }
        assert!(halo, "bright seat must still bloom");
    }
    Ok(())
}

fn range_scene(map: ArenaId, start: Vec3, yaw: f32) -> Option<Snapshot> {
    let ground = |p: Vec3| {
        map.trace(p.with_y(30.), Vec3::NEG_Y * 50., 0., 0.)
            .map(|(t, _)| p.with_y(30. - 50. * t + 0.16))
    };
    let mut snap = arena();
    snap.arena.map = map;
    let own = ground(start)?;
    snap.own.pos = own;
    snap.own.yaw = (yaw / std::f32::consts::PI * 32767.) as _;
    let ahead = Vec3::new(yaw.sin(), 0., yaw.cos());
    let side = Vec3::new(ahead.z, 0., -ahead.x);
    let template = snap.others.pop()?;
    for (k, (d, s)) in [(15., -3.), (30., 4.), (50., -6.)].into_iter().enumerate() {
        let p = ground(own + ahead * d + side * s)?;
        let mut o = template;
        o.id = 2000 + k as u64;
        o.livery = k as u64 * 7 + 3;
        o.xyz = p.to_array().map(|c| (c * 128.) as i16);
        o.yaw = ((yaw + 1.2 * k as f32) / std::f32::consts::PI * 32767.) as _;
        snap.others.push(o);
    }
    Some(snap)
}

fn clear_range(map: ArenaId) -> Snapshot {
    // Check from saddle height before drawing. The capture checks again from
    // the actual animated camera. Never silently omit a missing rival.
    // North first; a terraced arena has its long clear runs east and west.
    for yaw in [0., std::f32::consts::FRAC_PI_2] {
        for x in [0., 52., -52., 24., -24., 12., -12., 36., -36.] {
            for z in [-60., -35., -15., 0.] {
                if let Some(snap) = range_scene(map, Vec3::new(x, 0., z), yaw) {
                    let eye = snap.own.pos + Vec3::Y * 2.;
                    if snap.others.iter().all(|o| {
                        [0.8, 1.7].into_iter().all(|h| {
                            map.trace(eye, o.position() + Vec3::Y * h - eye, 0., 0.)
                                .is_none()
                        })
                    }) {
                        return snap;
                    }
                }
            }
        }
    }
    panic!("No clear range for {map:?}");
}

#[test]
fn every_arena_has_three_visible_range_subjects() {
    for map in ArenaId::ALL {
        let snap = clear_range(map);
        assert_eq!(snap.others.len(), 3);
        // Ahead is north, or east where only that way is clear.
        let yaw = f32::from(snap.own.yaw) / 32767. * std::f32::consts::PI;
        let ahead = Vec3::new(yaw.sin(), 0., yaw.cos());
        for (rider, distance) in snap.others.iter().zip([15., 30., 50.]) {
            let run = (rider.position() - snap.own.pos).dot(ahead);
            assert!((run - distance).abs() < 0.02, "{map:?} {run}");
        }
    }
}

/// Rivals at 15, 30 and 50 m ahead in each match arena, to judge how well a
/// rider stands out against the ground and the backdrop at range.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_readability() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the readability views");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::High.apply(&mut settings);
    for map in ArenaId::ALL {
        let name = format!("{map:?}").to_lowercase();
        let snap = clear_range(map);
        let (frame, _, _) = rig.after(&snap, &settings)?;
        let eye = rig.new.viewpoint.position;
        for rider in &snap.others {
            let point = rider.position() + Vec3::Y * 1.5;
            assert!(
                map.trace(eye, point - eye, 0., 0.).is_none(),
                "{map:?} occluded"
            );
            let clip = rig.new.matrix * crate::scene::graphics(point).extend(1.);
            assert!(
                clip.w > 0.
                    && clip.x.abs().max(clip.y.abs()) < 0.95 * clip.w
                    && (0.0..=clip.w).contains(&clip.z),
                "{map:?} off screen"
            );
        }
        image::RgbaImage::from_raw(W, H, frame)
            .ok_or("frame size")?
            .save(dir.join(format!("read-{name}-clear.png")))?;
        // The bank and rock wall remain useful examples of occlusion.
        let blocked = range_scene(map, Vec3::new(-40., 0., 20.), 1.9)
            .ok_or("missing ground in terrain fixture")?;
        let (frame, _, _) = rig.after(&blocked, &settings)?;
        image::RgbaImage::from_raw(W, H, frame)
            .ok_or("frame size")?
            .save(dir.join(format!("read-{name}-terrain.png")))?;
    }
    Ok(())
}

/// The saddle view along The Coop's back straight at Medium: standing still,
/// then eight frames riding at 24 m/s to judge the track 5–25 m ahead for
/// sharpness and for shimmer from one frame to the next.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_track_grazing() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the grazing track views");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    rig.new = Scene::new(&rig.device, &rig.queue, HDR, 512)?;
    let mut settings = Settings {
        output: 1,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::Medium.apply(&mut settings);
    let mut snap = arena();
    snap.others.clear();
    let start = Vec3::new(53., 30., -10.);
    let (t, _) = snap
        .arena
        .map
        .trace(start, Vec3::NEG_Y * 50., 0., 0.)
        .ok_or("no ground on the back straight")?;
    let start = start.with_y(30. - 50. * t + 0.16);
    snap.own.pos = start;
    let (frame, _, _) = rig.after(&snap, &settings)?;
    image::RgbaImage::from_raw(W, H, frame)
        .ok_or("frame size")?
        .save(dir.join("grazing-still.png"))?;
    // Nudged 2 cm at a time on the same tick: a band-limited track barely changes
    // far out, while detail finer than the pixels flickers.
    for k in 0..4u32 {
        snap.own.pos = start + Vec3::Z * (0.02 * k as f32);
        let (frame, _, _) = rig.after(&snap, &settings)?;
        image::RgbaImage::from_raw(W, H, frame)
            .ok_or("frame size")?
            .save(dir.join(format!("grazing-nudge-{k}.png")))?;
    }
    snap.own.vel = Vec3::Z * 24.;
    for k in 0..8u32 {
        snap.tick += 1;
        snap.own.pos = start + Vec3::Z * (0.4 * k as f32);
        let (frame, _, _) = rig.after(&snap, &settings)?;
        image::RgbaImage::from_raw(W, H, frame)
            .ok_or("frame size")?
            .save(dir.join(format!("grazing-move-{k}.png")))?;
    }
    Ok(())
}

/// A grounded rival against a section of The Coop stand. Run along the
/// banking so all three ranges are visible without a barricade in front.
fn stand_rival(range: f32, moving: bool, firing: bool) -> Snapshot {
    let mut s = arena();
    let map = s.arena.map;
    let place = |x, z| {
        let from = Vec3::new(x, 25., z);
        let (t, _) = map.trace(from, Vec3::NEG_Y * 40., 0., 0.).unwrap();
        from.with_y(25. - 40. * t + 0.16)
    };
    let start_z = match range {
        15. => 27.,
        22. => 39.,
        _ => 53.,
    };
    s.own.pos = place(52., start_z);
    let lateral = 9_f32;
    let rival = place(
        52. + lateral,
        start_z - (range * range - lateral * lateral).sqrt(),
    );
    let line = (rival - s.own.pos).with_y(0.);
    // Keep the bird's head clear of the rival in first person.
    s.own.yaw = ((line.x.atan2(line.z) - 0.16) * 10430.378) as i16;
    let other = &mut s.others[0];
    other.xyz = pack(rival);
    other.yaw = 0;
    other.heading = 0;
    other.motion = RideMotion::default();
    other.speed = if moving { 147 } else { 0 };
    other.last_shot = if firing { s.tick } else { 0 };
    other.end = pack(rival + Vec3::Z * 10. + Vec3::Y * 1.8);
    s
}

/// A rival's arcing Zap on another, and a rival thrown up by a charged joust.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_zap_and_pyre() -> Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        speed_fov: false,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::High.apply(&mut settings);
    let mut snap = stand_rival(15., false, false);
    let at = snap.others[0].position();
    let across = Vec3::new(-7., 0., 2.);
    let mut victim = snap.others[0];
    victim.id += 1;
    victim.xyz = pack(at + across);
    snap.others.truncate(1);
    snap.others.push(victim);
    snap.others[0].weapon = Weapon::Zap;
    snap.others[0].held = Weapon::Zap;
    snap.others[0].end = pack(at + across + Vec3::Y * 1.3);
    let mut frame = Vec::new();
    for step in 0..6_u32 {
        let mut now = snap.clone();
        now.tick += step;
        now.others[0].last_shot = now.tick;
        frame = rig.after(&now, &settings)?.0;
    }
    image::RgbaImage::from_raw(W, H, std::mem::take(&mut frame))
        .ok_or("frame size")?
        .save(dir.join("zap-arc.png"))?;
    crate::scene::note_kills(&[peck_session::KillRecord {
        seq: 1,
        tick: snap.tick + 20,
        killer: snap.others[0].id,
        victim: victim.id,
        killer_rider: 0,
        victim_rider: 0,
        weapon: Weapon::Peck,
        flags: peck_session::kill_flags::JOUST,
        speed: 300,
        distance: 30,
    }]);
    for age in 0..=50_u8 {
        let mut now = snap.clone();
        now.tick += 20 + u32::from(age);
        now.others[1].hp = 0;
        now.others[1].mounted = false;
        now.others[1].hurt_age = age;
        now.arena.objects.push(peck_session::ObjectView {
            velocity: [0; 3],
            life_left: 0,
            id: 9001,
            kind: peck_session::ObjectKind::Bird,
            livery: victim.livery,
            xyz: victim.xyz,
            yaw: 0,
        });
        frame = rig.after(&now, &settings)?.0;
    }
    image::RgbaImage::from_raw(W, H, frame)
        .ok_or("frame size")?
        .save(dir.join("pyre.png"))?;
    Ok(())
}

/// A rival and your own bird riding straight, then turning hard each way,
/// for judging the lean by eye.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_lean() -> Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut settings = Settings {
        output: 1,
        speed_fov: false,
        ..Settings::default()
    };
    crate::ui::GraphicsPreset::High.apply(&mut settings);
    let start = stand_rival(15., true, false);
    let toward = (start.others[0].position() - start.own.pos).with_y(0.);
    let facing_us = ((-toward.x).atan2(-toward.z) * 10430.378) as i16;
    for (name, rival_turn) in [("straight", 0.), ("left", -1.6_f32), ("right", 1.6)] {
        let mut frame = Vec::new();
        for step in 0..45_u32 {
            let mut snap = start.clone();
            snap.tick += step;
            // End facing the camera, having turned at a steady rate to get there.
            let yaw =
                facing_us.wrapping_add((rival_turn * (step as f32 - 44.) / 60. * 10430.378) as i16);
            let rival = &mut snap.others[0];
            rival.yaw = yaw;
            rival.heading = yaw;
            rival.speed = 147;
            frame = rig.after(&snap, &settings)?.0;
        }
        image::RgbaImage::from_raw(W, H, std::mem::take(&mut frame))
            .ok_or("frame size")?
            .save(dir.join(format!("lean-{name}.png")))?;
        // Your own bird at the same pace and turn.
        for step in 0..45_u32 {
            let mut snap = start.clone();
            snap.tick += 100 + step;
            let turned = rival_turn * (step as f32 - 44.) / 60.;
            snap.own.yaw = start.own.yaw.wrapping_add((turned * 10430.378) as i16);
            let way = f32::from(snap.own.yaw) / 10430.378;
            snap.own.vel = Vec3::new(way.sin(), 0., way.cos()) * 18.;
            frame = rig.after(&snap, &settings)?.0;
        }
        image::RgbaImage::from_raw(W, H, frame)
            .ok_or("frame size")?
            .save(dir.join(format!("lean-own-{name}.png")))?;
    }
    Ok(())
}

#[test]
fn the_grandstand_reference_has_a_clear_grounded_rival_at_each_range() {
    for distance in [15., 22., 30.] {
        let s = stand_rival(distance, true, true);
        let eye = s.own.eye();
        let other = s.others[0];
        let pos = other.position();
        assert!(((pos - s.own.pos).with_y(0.).length() - distance).abs() < 0.01);
        assert!(s.arena.map.trace(pos, Vec3::NEG_Y * 0.25, 0., 0.).is_some());
        for h in [0.8, 1.7] {
            assert!(
                s.arena
                    .map
                    .trace(eye, pos + Vec3::Y * h - eye, 0., 0.)
                    .is_none(),
                "obstructed at {distance} m"
            );
        }
    }
}

/// Compare still and galloping silhouettes with clear air and with a beam.
/// These are deliberately the same views for every preset.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_grandstand_rivals() -> Result<()> {
    use crate::ui::GraphicsPreset;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    for preset in [
        GraphicsPreset::UltraLow,
        GraphicsPreset::Low,
        GraphicsPreset::Medium,
        GraphicsPreset::High,
        GraphicsPreset::Ultra,
    ] {
        let mut settings = Settings {
            output: 1,
            speed_fov: false,
            ..Settings::default()
        };
        preset.apply(&mut settings);
        rig.load_preset(&settings)?;
        let tier = preset.label().to_lowercase().replace(' ', "-");
        for range in [15., 22., 30.] {
            for (pose, moving, firing) in [
                ("still", false, false),
                ("run", true, false),
                ("beam", true, true),
            ] {
                let snap = stand_rival(range, moving, firing);
                let (frame, _, _) = rig.after(&snap, &settings)?;
                let point = snap.others[0].position() + Vec3::Y * 1.5;
                let eye = rig.new.viewpoint.position;
                assert!(snap.arena.map.trace(eye, point - eye, 0., 0.).is_none());
                let clip = rig.new.matrix * crate::scene::graphics(point).extend(1.);
                assert!(
                    clip.w > 0.
                        && clip.x.abs().max(clip.y.abs()) < 0.9 * clip.w
                        && (0.0..=clip.w).contains(&clip.z)
                );
                let pixel = (clip.truncate() / clip.w * Vec3::new(0.5, -0.5, 1.)
                    + Vec3::new(0.5, 0.5, 0.))
                    * Vec3::new(W as f32, H as f32, 1.);
                println!(
                    "range {range} pose {pose} preset {tier} at {:.0} {:.0}",
                    pixel.x, pixel.y
                );
                let path = dir.join(format!("rival-{range}-{pose}-{tier}.png"));
                image::save_buffer(path, &frame, W, H, image::ColorType::Rgba8)?;
            }
        }
    }
    Ok(())
}

/// A rival 30 m away in each match arena on the lowest and High presets, drawn twice:
/// with the distant scenery as painted (`before`) and calmed as in play (`after`).
/// The Coop view puts the rival against the grandstand.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_distant_rivals() -> Result<()> {
    use crate::ui::GraphicsPreset;
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    for preset in [GraphicsPreset::UltraLow, GraphicsPreset::High] {
        let mut settings = Settings {
            output: 1,
            speed_fov: false,
            ..Settings::default()
        };
        preset.apply(&mut settings);
        rig.load_preset(&settings)?;
        let tier = preset.label().to_lowercase().replace(' ', "-");
        for map in ArenaId::ALL {
            let name = format!("{map:?}").to_lowercase();
            // The rival 30 m out is the only one in the stand view and the second
            // of three on a clear range.
            let (snap, rival) = if map == ArenaId::Coop {
                (stand_rival(30., false, false), 0)
            } else {
                (clear_range(map), 1)
            };
            for (stage, calm) in [("before", 0.), ("after", 1.)] {
                rig.new.backdrop_calm = calm;
                let (frame, _, _) = rig.after(&snap, &settings)?;
                let point = snap.others[rival].position() + Vec3::Y * 1.5;
                let eye = rig.new.viewpoint.position;
                assert!(
                    map.trace(eye, point - eye, 0., 0.).is_none(),
                    "{map:?} occluded"
                );
                let clip = rig.new.matrix * crate::scene::graphics(point).extend(1.);
                assert!(
                    clip.w > 0.
                        && clip.x.abs().max(clip.y.abs()) < 0.95 * clip.w
                        && (0.0..=clip.w).contains(&clip.z),
                    "{map:?} off screen"
                );
                println!(
                    "{name} {tier} {stage}: rival at {:.0} {:.0}",
                    (clip.x / clip.w * 0.5 + 0.5) * W as f32,
                    (0.5 - clip.y / clip.w * 0.5) * H as f32
                );
                let path = dir.join(format!("distant-{name}-{tier}-{stage}.png"));
                image::save_buffer(path, &frame, W, H, image::ColorType::Rgba8)?;
            }
        }
    }
    Ok(())
}

/// The Coop grandstand crowd from track level at 15, 22 and 30 m, to judge the
/// fans at the range a rider sees them.
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_stands() -> Result<()> {
    let Ok(dir) = std::env::var("PECK_CAPTURE_DIR") else {
        println!("Set PECK_CAPTURE_DIR to save the stands views");
        return Ok(());
    };
    let dir = std::path::PathBuf::from(dir);
    std::fs::create_dir_all(&dir)?;
    let mut rig = Rig::new()?;
    let mut snap = arena();
    snap.others.clear();
    for preset in [
        crate::ui::GraphicsPreset::Low,
        crate::ui::GraphicsPreset::High,
    ] {
        let mut settings = Settings {
            output: 1,
            ..Settings::default()
        };
        preset.apply(&mut settings);
        rig.load_preset(&settings)?;
        let tier = preset.label().to_lowercase().replace(' ', "-");
        // Render space: the stands rise from x = 70 m, bays along z.
        // Stand high enough on the banking to see over the lip.
        // The former 15 m camera was behind a wooden barricade.
        for (range, z) in [(15_f32, 21.), (22., -18.), (30., -22.)] {
            let target = Vec3::new(74., 6.7, z);
            let mut eye = Vec3::new(60., 0., z + (range * range - 14. * 14.).sqrt());
            let game = Vec3::new(eye.x, 25., -eye.z);
            let (t, _) = snap
                .arena
                .map
                .trace(game, Vec3::NEG_Y * 40., 0., 0.)
                .ok_or("no ground below the stands view")?;
            eye.y = 25. - 40. * t + 2.1;
            // World collision ends at the boundary. Check up to that point.
            let from = crate::scene::graphics(eye);
            let ray = crate::scene::graphics(target) - from;
            assert!(
                snap.arena
                    .map
                    .trace(from, ray * (3.5 / ray.x), 0., 0.)
                    .is_none()
            );
            let (frame, _, _) = rig.after_with(
                &snap,
                &settings,
                Camera::Vantage {
                    eye,
                    target,
                    fov: 60.,
                },
                false,
            )?;
            image::RgbaImage::from_raw(W, H, frame)
                .ok_or("frame size")?
                .save(dir.join(format!("stands-{range}-{tier}.png")))?;
        }
    }
    Ok(())
}
