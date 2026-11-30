//! Capture fixed combat poses through the in-game cameras for visual regression review.
use crate::{
    scene::{Camera, DEPTH, Scene},
    ui::Settings,
};
use glam::Vec3;
use peck_session::*;

#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_combat_poses() -> Result<()> {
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
                width: 1024,
                height: 640,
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
        size: 1024 * 640 * 4,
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
    let mut snap = game.snapshot(1001).unwrap();
    snap.others.truncate(1);
    let pos = Vec3::new(46., 0.16, -56.);
    snap.own.pos = pos;
    snap.own.vel = Vec3::ZERO;
    snap.own.yaw = 0;
    let other = &mut snap.others[0];
    other.xyz = (pos + Vec3::new(0., 0., 6.))
        .to_array()
        .map(|c| (c * 128.) as i16);
    other.speed = 0;
    other.yaw = -15000;
    other.pitch = 0;
    other.hp = 100;
    other.hurt_age = 255;
    snap.tick = 120;
    let end = snap.own.eye() + Vec3::Z * 6.;
    for (name, weapon, local, hit) in [
        ("eye-beams", Weapon::Laser, true, false),
        ("opponent-eye-beams", Weapon::Laser, false, false),
        ("peck-extension", Weapon::Peck, true, false),
        ("charge-at-forks", Weapon::Zap, true, false),
        ("blast-front", Weapon::Egg, true, false),
        ("blast-shell", Weapon::Egg, true, false),
        ("held-egg", Weapon::Egg, true, false),
        ("held-zap", Weapon::Zap, true, false),
        ("held-seed", Weapon::Seed, true, false),
        ("held-sling", Weapon::Sling, true, false),
        ("opponent-grip", Weapon::Seed, false, false),
        ("hit-reaction", Weapon::Laser, true, true),
        ("opponent-egg", Weapon::Egg, false, false),
        ("opponent-zap", Weapon::Zap, false, false),
        ("seed-flight", Weapon::Seed, true, false),
        ("egg-flight", Weapon::Egg, true, false),
        ("zap-discharge", Weapon::Zap, true, false),
        ("tray-egg", Weapon::Laser, true, false),
        ("tray-seed", Weapon::Laser, true, false),
        ("tray-zap", Weapon::Laser, true, false),
        ("tray-health", Weapon::Laser, true, false),
        ("tray-recharging", Weapon::Laser, true, false),
        ("surf-coop", Weapon::Laser, true, false),
        ("surf-gorge", Weapon::Laser, true, false),
        ("surf-thornwatch", Weapon::Laser, true, false),
        ("loose-bird-coasting", Weapon::Sling, true, false),
        ("loose-bird-stopped", Weapon::Sling, true, false),
        ("riding-upright", Weapon::Laser, false, false),
        ("riding-slide", Weapon::Laser, false, false),
        ("jockey-standing", Weapon::Sling, false, false),
        ("jockey-running", Weapon::Sling, false, false),
        ("saddle-slide", Weapon::Laser, true, false),
        ("air-glide", Weapon::Laser, false, false),
        ("air-wingbeat", Weapon::Laser, false, false),
        ("bank-wings", Weapon::Laser, false, false),
        ("sign-coop", Weapon::Laser, false, false),
        ("sign-gorge", Weapon::Laser, false, false),
        ("sign-outpost", Weapon::Laser, false, false),
        ("sign-back", Weapon::Laser, false, false),
        ("sign-buckled", Weapon::Laser, false, false),
        ("sign-broken", Weapon::Laser, false, false),
        ("impact-plumage", Weapon::Laser, false, false),
        ("impact-jacket", Weapon::Laser, false, false),
        ("impact-throw", Weapon::Laser, false, false),
        ("impact-landing", Weapon::Laser, false, false),
        ("impact-on-foot", Weapon::Laser, false, false),
        ("coop-ink", Weapon::Laser, false, false),
        ("coop-plain", Weapon::Laser, false, false),
        ("gorge-ink", Weapon::Laser, false, false),
        ("gorge-plain", Weapon::Laser, false, false),
        ("outpost-ink", Weapon::Laser, false, false),
        ("outpost-plain", Weapon::Laser, false, false),
    ] {
        snap.tick += 24;
        snap.own.shot = if local && weapon == Weapon::Laser {
            snap.tick
        } else {
            0
        };
        snap.arena.objects.clear();
        if name.starts_with("blast-") {
            snap.arena.objects.push(ObjectView {
                velocity: [0; 3],
                id: 3,
                kind: ObjectKind::Explosion,
                life_left: if name == "blast-front" { 21 } else { 13 },
                livery: 0,
                xyz: (pos + Vec3::new(-1., 0.45, 4.5))
                    .to_array()
                    .map(|c| (c * 128.) as i16),
                yaw: 0,
            });
        }
        if weapon == Weapon::Peck {
            snap.own.shot = snap.tick - 5;
        }
        snap.own.kit.charge = if name == "charge-at-forks" { 48 } else { 0 };
        snap.own.kit.last_weapon = weapon;
        snap.own.kit.foot_ticks = u16::from(weapon == Weapon::Sling);
        snap.own.kit.selected = u8::from(local && weapon.ammo() > 0);
        snap.own.kit.slots[0] = Slot {
            weapon,
            ammo: weapon.ammo(),
        };
        snap.own.beam = end;
        let other = &mut snap.others[0];
        other.held = if local { Weapon::Laser } else { weapon };
        other.weapon = weapon;
        other.last_shot = if local { 0 } else { snap.tick };
        other.end = (other.position() + Vec3::new(-7., 1.8, 1.))
            .to_array()
            .map(|c| (c * 128.) as i16);
        other.hurt_age = if hit { 3 } else { 255 };
        other.hurt_side = 1;
        if name == "zap-discharge" {
            snap.own.shot = snap.tick;
            snap.own.beam = snap.own.eye() + Vec3::new(-3.2, -0.6, 20.);
        }
        if name == "egg-flight" {
            snap.own.shot = snap.tick - 12;
            snap.arena.objects.push(ObjectView {
                id: 14,
                kind: ObjectKind::Egg,
                life_left: 168,
                livery: 0,
                yaw: 0,
                xyz: (snap.own.eye() + Vec3::new(-1.25, 0.23, 5.6))
                    .to_array()
                    .map(|v| (v * 128.) as i16),
                velocity: [26, 4, 23],
            });
        }
        if name == "seed-flight" {
            snap.own.shot = snap.tick - 3;
            for k in 0..10 {
                let angle = k as f32 * 2.399963;
                let offset = Vec3::new(
                    2.1 + angle.cos() * 0.36,
                    -0.18 + angle.sin() * 0.42,
                    6.6 + angle.cos() * 0.10,
                );
                snap.arena.objects.push(ObjectView {
                    id: 45 + k,
                    kind: ObjectKind::Seed,
                    life_left: 10,
                    livery: 0,
                    yaw: 0,
                    xyz: (snap.own.eye() + offset)
                        .to_array()
                        .map(|v| (v * 128.) as i16),
                    velocity: [
                        (18. + (k as f32).sqrt() * angle.cos() * 1.5) as i8,
                        (angle.sin() * 3.) as i8,
                        70,
                    ],
                });
            }
        }
        if name.starts_with("tray-") || name.starts_with("surf-") {
            other.hp = 0;
            snap.own.shot = 0;
            let (eye_pos, target) = if name.starts_with("tray-") {
                let pad = match name {
                    "tray-seed" => 2,
                    "tray-zap" => 4,
                    "tray-health" => 5,
                    _ => 0,
                };
                let at = ArenaId::Coop.pads()[pad].1;
                let side = if name == "tray-recharging" || name == "tray-health" {
                    -1.
                } else {
                    1.
                };
                snap.arena.timers[pad] = if name == "tray-recharging" { 600 } else { 0 };
                (
                    at + Vec3::new(1.6 * side, 0.02, -3.9 * side),
                    at + Vec3::Y * 0.38,
                )
            } else {
                snap.arena.map = match name {
                    "surf-gorge" => ArenaId::RedGorge,
                    "surf-thornwatch" => ArenaId::Thornwatch,
                    _ => ArenaId::Coop,
                };
                (Vec3::new(-16., 0.01, -28.), Vec3::new(-25., 2.4, -15.))
            };
            snap.own.pos = eye_pos;
            let aim = target - snap.own.eye();
            snap.own.yaw = (aim.x.atan2(aim.z) * 10430.378) as i16;
            snap.own.pitch = (aim.y.atan2(aim.x.hypot(aim.z)) * 20860.75) as i16;
        }
        if name.starts_with("loose-bird-") {
            snap.arena.map = ArenaId::Coop;
            snap.own.pos = pos;
            snap.own.yaw = 0;
            snap.own.pitch = 0;
            other.hp = 0;
            snap.arena.objects.push(ObjectView {
                id: 27,
                kind: ObjectKind::Bird,
                life_left: 240,
                livery: Appearance {
                    breed: 1,
                    headwear: 2,
                    neckwear: 1,
                    ..Default::default()
                }
                .pack(),
                xyz: (pos + Vec3::Z * 4.2).to_array().map(|x| (x * 128.) as i16),
                yaw: 16000,
                velocity: if name == "loose-bird-coasting" {
                    [11, 0, 1]
                } else {
                    [0; 3]
                },
            });
        }
        if name.starts_with("riding-") || name.starts_with("jockey-") || name == "saddle-slide" {
            snap.arena.map = ArenaId::Coop;
            snap.own.pos = pos;
            snap.own.yaw = 0;
            snap.own.pitch = 0;
            snap.own.crouched = name == "saddle-slide";
            snap.own.shot = 0;
            snap.own.kit.foot_ticks = 0;
            other.hp = 100;
            other.hurt_age = u8::MAX;
            other.last_shot = 0;
            other.xyz = (pos + Vec3::Z * 4.7).to_array().map(|x| (x * 128.) as i16);
            other.mounted = !name.starts_with("jockey-");
            other.motion = RideMotion::new(name == "riding-slide", true, false);
            other.speed = if name == "jockey-running" { 35 } else { 0 };
        }
        if matches!(name, "air-glide" | "air-wingbeat" | "bank-wings") {
            snap.own.crouched = false;
            snap.own.pos = pos;
            snap.own.pitch = 0;
            snap.own.yaw = 0;
            snap.own.kit.foot_ticks = 1;
            snap.own.shot = 0;
            other.mounted = true;
            other.last_shot = 0;
            other.speed = 80;
            other.hp = 100;
            other.motion = RideMotion::new(false, false, false);
            let at = if name == "bank-wings" {
                let from = Vec3::new(-25., 20., -15.);
                let (t, n) = snap
                    .arena
                    .map
                    .trace(from, Vec3::NEG_Y * 25., RADIUS, HEIGHT)
                    .unwrap();
                let at = from - Vec3::Y * (25. * t - 0.01);
                assert!(snap.arena.map.on_surf_bank(at));
                snap.own.pos = at + n * 3.1 - Vec3::Z * 2.5;
                at
            } else {
                pos + Vec3::new(0., 1.2, 4.8)
            };
            other.xyz = at.to_array().map(|x| (x * 128.) as i16);
            let aim = at + Vec3::Y - snap.own.eye();
            snap.own.yaw = (aim.x.atan2(aim.z) * 10430.378) as i16;
            snap.own.pitch = (aim.y.atan2(aim.x.hypot(aim.z)) * 20860.75) as i16;
            if name == "air-wingbeat" {
                let end = snap.tick;
                snap.tick = end - 7;
                scene.prepare(
                    &queue,
                    Some(&snap),
                    (1024, 640),
                    snap.tick as f32 / 60.,
                    Camera::Rider(None),
                    &Settings::default(),
                );
                snap.tick += 1;
                snap.others[0].motion = RideMotion::new(false, false, true);
                scene.prepare(
                    &queue,
                    Some(&snap),
                    (1024, 640),
                    snap.tick as f32 / 60.,
                    Camera::Rider(None),
                    &Settings::default(),
                );
                snap.tick = end;
            }
        }
        if name.starts_with("sign-") {
            snap.arena.map = match name {
                "sign-gorge" => ArenaId::RedGorge,
                "sign-outpost" => ArenaId::Thornwatch,
                _ => ArenaId::Coop,
            };
            let index = if name == "sign-gorge" { 4 } else { 0 };
            let board = snap.arena.map.signs()[index];
            snap.arena.sign_damage[index] = match name {
                "sign-buckled" => 60,
                "sign-broken" => 100,
                _ => 0,
            };
            snap.others[0].hp = 0;
            snap.own.kit.foot_ticks = 1;
            snap.own.shot = 0;
            let far = if name == "sign-back" { 1. } else { -1. };
            snap.own.pos = board + Vec3::new(1.2, -1.85, 5.8 * far);
            let aim = board - snap.own.eye() - Vec3::Y * 0.4;
            snap.own.yaw = (aim.x.atan2(aim.z) * 10430.378) as i16;
            snap.own.pitch = (aim.y.atan2(aim.x.hypot(aim.z)) * 20860.75) as i16;
        }
        if name.starts_with("impact-") {
            snap.arena.map = ArenaId::Coop;
            snap.own.pos = pos;
            snap.own.pitch = 0;
            snap.own.yaw = 0;
            snap.own.kit.foot_ticks = 1;
            snap.own.shot = 0;
            let r = &mut snap.others[0];
            r.xyz = (pos + Vec3::Z * 6.0).to_array().map(|x| (x * 128.) as i16);
            r.yaw = 0;
            r.speed = 36;
            r.livery = Appearance {
                coat_rgb: Some([37, 166, 183]),
                ..Default::default()
            }
            .pack();
            r.mounted = !matches!(name, "impact-jacket" | "impact-on-foot");
            r.hurt_side = 1;
            r.last_shot = 0;
            r.hp = if matches!(name, "impact-plumage" | "impact-jacket") {
                66
            } else {
                0
            };
            r.hurt_age = match name {
                "impact-landing" | "impact-on-foot" => 63,
                "impact-throw" => 13,
                "impact-plumage" => 10,
                _ => 3,
            };
            snap.tick += 80;
        }
        let mut settings = Settings::default();
        if name.ends_with("-ink") || name.ends_with("-plain") {
            let map = if name.starts_with("coop-") {
                ArenaId::Coop
            } else if name.starts_with("gorge-") {
                ArenaId::RedGorge
            } else {
                ArenaId::Thornwatch
            };
            snap.arena.map = map;
            snap.own = Rider::spawn_for(map, 1, 0);
            snap.tick = 120;
            snap.others[0].xyz = [0, -10000, 0];
            snap.others[0].last_shot = 0;
            settings.outlines = name.ends_with("-ink");
        }
        scene.prepare(
            &queue,
            Some(&snap),
            (1024, 640),
            snap.tick as f32 / 60.,
            Camera::Rider(None),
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
                        load: wgpu::LoadOp::Clear(1.),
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
                    bytes_per_row: Some(4096),
                    rows_per_image: Some(640),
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
            image::RgbaImage::from_raw(1024, 640, staging.slice(..).get_mapped_range().to_vec())
                .unwrap();
        img.save(dir.join(format!("{name}.png")))?;
        staging.unmap();
    }
    Ok(())
}
