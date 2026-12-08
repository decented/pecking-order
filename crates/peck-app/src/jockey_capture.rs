//! Capture the jockey animation from a fixed side shot, one PNG per frame, for the review strips.
use super::{Camera, DEPTH, Scene};
use crate::ui::Settings;
use glam::Vec3;
use peck_session::*;

/// One rider's state at a tick of a scripted scene.
#[derive(Clone, Copy)]
struct Beat {
    pos: Vec3,
    yaw: f32,
    pitch: f32,
    vel: Vec3,
    crouched: bool,
    grounded: bool,
    hit: Option<(u32, i8)>,
    mounted: bool,
    dead: bool,
}

type Script = fn(u32) -> Beat;

fn rest() -> Beat {
    Beat {
        pos: Vec3::new(0., 0., -39.),
        yaw: 0.,
        pitch: 0.,
        vel: Vec3::ZERO,
        crouched: false,
        grounded: true,
        hit: None,
        mounted: false,
        dead: false,
    }
}

/// Ground speed from standing, at most 75 m/s^2.
fn run(t: u32, from: u32, to: u32, speed: f32, relative: f32) -> (Vec3, f32) {
    let ramp = |x: f32| x.clamp(0., 1.);
    let up = ramp((t as f32 - from as f32) / 5.);
    let down = ramp((t as f32 - to as f32) / 5.);
    let v = speed * (up - down).max(0.);
    let heading = relative;
    (Vec3::new(heading.sin(), 0., heading.cos()) * v, v)
}

fn travel(t: u32, from: u32, to: u32, speed: f32, relative: f32) -> Beat {
    let mut beat = rest();
    let mut pos = beat.pos;
    for k in 0..=t {
        pos += run(k, from, to, speed, relative).0 / 60.;
    }
    beat.pos = pos;
    beat.vel = run(t, from, to, speed, relative).0;
    beat
}

fn scripts() -> Vec<(&'static str, Script, Vec<u32>, Vec3)> {
    let side = Vec3::new(3.4, 1.15, 0.6);
    vec![
        // Jogs, then stops dead: the legs must close up, not snap.
        (
            "jog-stop",
            |t| travel(t, 20, 70, 4.6, 0.),
            (62..=122).step_by(6).collect(),
            side,
        ),
        // Strafes to the left with the aim straight ahead.
        (
            "strafe",
            |t| travel(t, 10, 400, 3.6, 1.5708),
            (40..=76).step_by(4).collect(),
            Vec3::new(1.2, 1.25, -3.0),
        ),
        // Backs up with the aim straight ahead.
        (
            "backpedal",
            |t| travel(t, 10, 400, 3.0, std::f32::consts::PI),
            (40..=76).step_by(4).collect(),
            side,
        ),
        // Stands, is hit from the left at tick 40.
        (
            "flinch",
            |t| Beat {
                hit: (t >= 40).then_some((40, 1)),
                ..rest()
            },
            vec![38, 40, 41, 42, 43, 45, 47, 50, 54, 58, 64],
            Vec3::new(2.2, 1.2, -2.6),
        ),
        // Runs, is killed at tick 60, and the ragdoll takes over from the pose that was on screen.
        (
            "death",
            |t| Beat {
                hit: (t >= 60).then_some((60, 1)),
                dead: t >= 60,
                ..travel(t, 20, 400, 4.6, 0.)
            },
            vec![58, 59, 60, 61, 62, 63, 65, 68, 72, 78],
            Vec3::new(3.4, 1.4, 1.0),
        ),
        // In the saddle: looks up and down, and is hit from the left at tick 44.
        (
            "ride",
            |t| Beat {
                mounted: true,
                pitch: (t as f32 / 12.).sin() * 0.8,
                hit: (t >= 44).then_some((44, 1)),
                ..travel(t, 5, 400, 14., 0.)
            },
            vec![8, 16, 24, 32, 40, 44, 45, 46, 47, 49, 52, 56],
            Vec3::new(5.2, 1.7, 0.8),
        ),
        // A rival riding past at about 15 m, as seen across the arena.
        (
            "rival",
            |t| Beat {
                mounted: true,
                ..travel(t, 5, 400, 14., 0.)
            },
            vec![10, 20, 30],
            Vec3::new(-13.5, 3.0, 6.0),
        ),
        // Close on the left flank at a canter, once per rider (see below): the
        // boot must sit in the flank's cut-out, neither through the body nor afloat.
        (
            "seat",
            |t| Beat {
                mounted: true,
                ..travel(t, 5, 400, 7., 0.)
            },
            vec![30, 33],
            Vec3::new(2.3, 0.25, -0.15),
        ),
        // The same from ahead and to the left, low: shows the gap (or not)
        // between boot and flank that a side view hides.
        (
            "seat-front",
            |t| Beat {
                mounted: true,
                ..travel(t, 5, 400, 7., 0.)
            },
            vec![30],
            Vec3::new(0.0, 0.1, -3.4),
        ),
        // Looks from straight down to straight up.
        (
            "aim",
            |t| Beat {
                pitch: -1.2 + 2.4 * (t as f32 / 120.).min(1.),
                ..rest()
            },
            (0..=120).step_by(12).collect(),
            side,
        ),
    ]
}

#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_jockey_animation() -> Result<()> {
    let dir = std::path::PathBuf::from(std::env::var("PECK_CAPTURE_DIR")?);
    std::fs::create_dir_all(&dir)?;
    let only = std::env::var("PECK_CAPTURE_ONLY").ok();
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = pollster::block_on(instance.request_adapter(&Default::default()))?;
    let (device, queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let (w, h) = (640u32, 560u32);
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
            bots: 1,
            ..Default::default()
        },
        42,
    );
    let mut settings = Settings::default();
    settings.effects = 2;
    for (name, script, shots, offset) in scripts() {
        if only.as_deref().is_some_and(|only| only != name) {
            continue;
        }
        // The seat check runs once per rider; the other scripts keep the default one.
        let riders: Vec<Option<u64>> = if name.starts_with("seat") {
            (0..peck_session::RIDERS)
                .map(|rider| {
                    Some(
                        peck_session::Appearance {
                            rider,
                            ..Default::default()
                        }
                        .pack(),
                    )
                })
                .collect()
        } else {
            vec![None]
        };
        for livery in riders {
            scene.clear_motion_history();
            let mut snap = game.snapshot(1001).unwrap();
            snap.arena.map = ArenaId::Coop;
            snap.arena.objects.clear();
            let last = shots.iter().copied().max().unwrap_or(0);
            let mut index = 0;
            for t in 0..=last {
                let beat = script(t);
                snap.tick = 2000 + t;
                let from = beat.pos + Vec3::Y * 20.;
                let (fraction, _) = snap
                    .arena
                    .map
                    .trace(from, Vec3::NEG_Y * 24., RADIUS, HEIGHT)
                    .unwrap();
                let mut me = snap.own;
                me.pos = from - Vec3::Y * (24. * fraction - 0.002);
                me.vel = beat.vel;
                me.yaw = (beat.yaw * 10430.378) as i16;
                me.pitch = (beat.pitch / std::f32::consts::FRAC_PI_2 * 32768.)
                    .clamp(-32767., 32767.) as i16;
                me.kit.foot_ticks = if beat.mounted { 0 } else { 60 };
                me.kit.selected = 0;
                me.hurt_tick = beat.hit.map_or(0, |(at, _)| 2000 + at);
                me.hurt_side = beat.hit.map_or(1, |(_, side)| side);
                me.hp = if beat.dead { 0 } else { 100 };
                if beat.dead {
                    me.hit_by = Weapon::Laser;
                    me.dead = 120 - (snap.tick - me.hurt_tick).min(119) as u8;
                }
                if let Some(livery) = livery {
                    me.livery = livery;
                }
                me.crouched = beat.crouched;
                me.grounded = beat.grounded;
                snap.own = me;
                let mut remote = Remote::from_rider(snap.id, me, snap.tick);
                remote.speed = (beat.vel.length() * 7.) as u8;
                snap.others = vec![remote];
                let lift = if name.starts_with("seat") { 1.45 } else { 0.85 };
                let focus = crate::scene::graphics(snap.own.pos) + Vec3::Y * lift;
                scene.prepare(
                    &queue,
                    Some(&snap),
                    (w, h),
                    snap.tick as f32 / 60.,
                    Camera::Vantage {
                        eye: focus + offset,
                        target: focus,
                        fov: 38.,
                    },
                    &settings,
                );
                if !shots.contains(&t) {
                    continue;
                }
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
                let file = match livery {
                    Some(livery) => format!(
                        "{name}-r{:02}-t{t:03}.png",
                        peck_session::Appearance::unpack(livery).rider
                    ),
                    None => format!("{name}-{index:02}-t{t:03}.png"),
                };
                img.save(dir.join(file))?;
                staging.unmap();
                index += 1;
            }
        }
    }
    Ok(())
}
