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
        ("riding-shadow-contact", Weapon::Laser, false, false),
        ("riding-shadow-sun", Weapon::Laser, false, false),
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
        ("fallen-oval", Weapon::Laser, false, false),
        ("fallen-surf", Weapon::Laser, false, false),
        ("finish-near-cover", Weapon::Laser, false, false),
        // Last: it adds riders to the frame.
        ("speed-bands-10m", Weapon::Laser, false, false),
        ("speed-bands-40m", Weapon::Laser, false, false),
        ("joust-beak-down", Weapon::Laser, false, false),
        ("joust-own-beak", Weapon::Laser, false, false),
        ("bunting-10m", Weapon::Laser, false, false),
        ("bunting-30m", Weapon::Laser, false, false),
        ("breakaway-crates", Weapon::Laser, false, false),
        ("breakaway-emp-siren", Weapon::Laser, false, false),
        ("breakaway-emp-blast", Weapon::Laser, false, false),
        ("breakaway-lasso-hook", Weapon::Laser, false, false),
        ("breakaway-lasso", Weapon::Laser, false, false),
        ("breakaway-hook", Weapon::Laser, false, false),
        ("breakaway-hot-egg", Weapon::Laser, false, false),
        ("breakaway-look-ahead", Weapon::Laser, false, false),
        ("breakaway-look-a", Weapon::Laser, false, false),
        ("breakaway-look-b", Weapon::Laser, false, false),
        ("breakaway-look-back", Weapon::Laser, false, false),
        ("breakaway-egg-half", Weapon::Egg, true, false),
        ("breakaway-egg-full", Weapon::Egg, true, false),
        ("breakaway-egg-flight", Weapon::Egg, true, false),
        ("breakaway-egg-blast", Weapon::Egg, true, false),
        ("eyewear-0", Weapon::Laser, false, false),
        ("eyewear-1", Weapon::Laser, false, false),
        ("eyewear-2", Weapon::Laser, false, false),
        ("eyewear-1-side", Weapon::Laser, false, false),
        ("eyewear-2-side", Weapon::Laser, false, false),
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
        snap.own.kit.selected = u8::from(local && weapon.uses_ammo());
        snap.own.kit.slots[0] = Slot {
            weapon,
            ammo: peck_session::Balance::at(snap.version).ammo(weapon),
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
        if name.starts_with("riding-shadow-") {
            scene.clear_motion_history();
            snap.tick = 120;
            snap.own.kit.foot_ticks = 1;
            snap.own.pos.y += 1.;
            snap.others[0].yaw = 8192;
            snap.own.pitch = -6500;
            settings.shadows = if name.ends_with("-sun") { 2 } else { 1 };
        }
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
        snap.couched = name == "joust-own-beak";
        if name.starts_with("bunting-") {
            // A line across the straight ahead: it must read at 30 m.
            let distance = if name.ends_with("10m") { 10. } else { 30. };
            snap.arena.map = ArenaId::Coop;
            snap.own.pos = pos;
            snap.own.yaw = 0;
            snap.own.pitch = 0;
            snap.own.shot = 0;
            snap.own.kit.foot_ticks = 0;
            snap.others.truncate(1);
            snap.others[0].xyz = (pos - Vec3::Z * 80.).to_array().map(|c| (c * 128.) as i16);
            snap.arena.objects.push(ObjectView {
                velocity: [0; 3],
                id: 9,
                kind: ObjectKind::Bunting,
                life_left: 255,
                livery: 0,
                xyz: (pos + Vec3::new(0., 0., distance))
                    .to_array()
                    .map(|c| (c * 128.) as i16),
                yaw: 16384,
            });
        }
        if name.starts_with("breakaway-") {
            snap.arena.map = ArenaId::Coop;
            snap.own.pos = pos;
            snap.own.yaw = 0;
            snap.own.pitch = -1500;
            snap.own.shot = 0;
            snap.own.kit.foot_ticks = 0;
            snap.twists = Twists(Twists::NOBODY_DIES | Twists::BREAKAWAY);
            snap.others.truncate(1);
            snap.others[0].xyz = (pos - Vec3::Z * 80.).to_array().map(|c| (c * 128.) as i16);
            snap.others[0].last_shot = 0;
            snap.others[0].hurt_age = u8::MAX;
            snap.others[0].hp = 100;
            // Riding north at a canter, looking off the line: the bird and
            // the reins keep to the line, the view and the head turn.
            if let Some(look) = match name {
                "breakaway-look-ahead" => Some(0.),
                "breakaway-look-a" => Some(0.8),
                "breakaway-look-b" => Some(-1.4),
                "breakaway-look-back" => Some(2.6),
                _ => None,
            } {
                snap.own.vel = Vec3::Z * 14.;
                snap.own.grounded = true;
                snap.own.yaw = (look * 10430.378_f32) as i16;
                snap.own.pitch = -1200;
            }
            // Galloping with the egg launcher (v55): the egg grows, a full
            // one glows, flies big and bursts wide.
            if let Some(egg) = name.strip_prefix("breakaway-egg-") {
                snap.own.vel = Vec3::Z * 22.;
                snap.own.grounded = true;
                snap.own.kit.charge = if egg == "half" { 50 } else { 100 };
                let full = 1 + i16::from(peck_session::EGG_FULL);
                if egg == "flight" {
                    snap.own.kit.charge = 0;
                    snap.arena.objects.push(ObjectView {
                        id: 14,
                        kind: ObjectKind::Egg,
                        life_left: 168,
                        livery: 0,
                        yaw: full,
                        xyz: (snap.own.eye() + Vec3::new(-1.25, 0.23, 5.6))
                            .to_array()
                            .map(|v| (v * 128.) as i16),
                        velocity: [26, 4, 23],
                    });
                }
                if egg == "blast" {
                    snap.own.kit.charge = 0;
                    snap.arena.objects.push(ObjectView {
                        velocity: [0; 3],
                        id: 3,
                        kind: ObjectKind::Explosion,
                        life_left: 13,
                        livery: 0,
                        xyz: (pos + Vec3::new(-1., 0.45, 7.5))
                            .to_array()
                            .map(|c| (c * 128.) as i16),
                        yaw: full,
                    });
                }
            }
            let at = |v: Vec3| (pos + v).to_array().map(|c| (c * 128.) as i16);
            let object = |id, kind, xyz, life_left, yaw, velocity| ObjectView {
                velocity,
                id,
                kind,
                life_left,
                livery: 0,
                xyz,
                yaw,
            };
            match name {
                "breakaway-crates" => {
                    snap.arena.objects.push(object(
                        20,
                        ObjectKind::Crate,
                        at(Vec3::new(-3., 0., 12.)),
                        255,
                        1,
                        [0; 3],
                    ));
                    snap.arena.objects.push(object(
                        21,
                        ObjectKind::Crate,
                        at(Vec3::new(5., 14., 30.)),
                        255,
                        4,
                        [0; 3],
                    ));
                }
                "breakaway-emp-siren" => {
                    snap.arena.objects.push(object(
                        22,
                        ObjectKind::EmpWarning,
                        at(Vec3::new(0., 0., 14.)),
                        70,
                        0,
                        [0; 3],
                    ));
                }
                "breakaway-emp-blast" => {
                    snap.arena.objects.push(object(
                        23,
                        ObjectKind::EmpBlast,
                        at(Vec3::new(0., 0., 16.)),
                        26,
                        0,
                        [0; 3],
                    ));
                }
                "breakaway-lasso" => {
                    snap.others[0].xyz = at(Vec3::new(1.5, 0., 12.));
                    snap.others[0].mounted = true;
                    snap.arena.objects.push(object(
                        24,
                        ObjectKind::Lasso,
                        at(Vec3::new(1.5, 0., 12.)),
                        20,
                        0,
                        [-2, 0, -11],
                    ));
                }
                "breakaway-hook" => {
                    snap.arena.objects.push(object(
                        25,
                        ObjectKind::Hook,
                        at(Vec3::new(-9., 3., 20.)),
                        2,
                        0,
                        [9, -3, -20],
                    ));
                }
                "breakaway-lasso-hook" => {
                    snap.others[0].xyz = at(Vec3::new(1.5, 0., 12.));
                    snap.others[0].heading = 0;
                    snap.others[0].mounted = true;
                    snap.arena.objects.push(object(
                        24,
                        ObjectKind::Lasso,
                        at(Vec3::new(1.5, 0., 12.)),
                        20,
                        0,
                        [-2, 0, -11],
                    ));
                    snap.arena.objects.push(object(
                        25,
                        ObjectKind::Hook,
                        at(Vec3::new(-9., 3., 20.)),
                        2,
                        0,
                        [9, -3, -20],
                    ));
                }
                _ => {
                    snap.others[0].xyz = at(Vec3::new(0., 0., 8.));
                    snap.others[0].mounted = true;
                    snap.arena.objects.push(object(
                        26,
                        ObjectKind::HotEgg,
                        at(Vec3::new(0., 2.6, 8.)),
                        90,
                        0,
                        [0; 3],
                    ));
                }
            }
        }
        if name == "joust-beak-down" {
            // Two riders crossing in profile 9 m ahead: the near one has the
            // beak down, the far one doesn't.
            snap.arena.map = ArenaId::Coop;
            snap.own.pos = pos;
            snap.own.yaw = 0;
            snap.own.pitch = 0;
            snap.own.shot = 0;
            snap.own.kit.foot_ticks = 0;
            let template = snap.others[0];
            snap.others = [(-2.2, 8., true), (2.2, 11., false)]
                .iter()
                .enumerate()
                .map(|(i, &(x, z, couched))| {
                    let motion = RideMotion::new(false, true, false);
                    Remote {
                        id: 3000 + i as u64,
                        xyz: (pos + Vec3::new(x, 0., z))
                            .to_array()
                            .map(|c| (c * 128.) as i16),
                        yaw: 16384,
                        speed: 24 * 7,
                        mounted: true,
                        hp: 100,
                        hurt_age: u8::MAX,
                        last_shot: 0,
                        motion: if couched { motion.with_couch() } else { motion },
                        ..template
                    }
                })
                .collect();
        }
        if name.starts_with("speed-bands-") {
            let distance = if name.ends_with("10m") { 10. } else { 40. };
            // A trot, a gallop and the redline, side by side 40 m ahead and
            // riding at the camera: their eyes must read apart.
            snap.arena.map = ArenaId::Coop;
            snap.own.pos = pos;
            snap.own.yaw = 0;
            snap.own.pitch = 0;
            snap.own.shot = 0;
            snap.own.kit.foot_ticks = 0;
            let template = snap.others[0];
            let spread = if distance > 20. { 1.8 } else { 1. };
            snap.others = [(-spread, 14.), (0., 24.), (spread, 34.)]
                .iter()
                .enumerate()
                .map(|(i, &(x, speed))| Remote {
                    id: 2000 + i as u64,
                    xyz: (pos + Vec3::new(6. + x, 0., distance))
                        .to_array()
                        .map(|c| (c * 128.) as i16),
                    yaw: i16::MIN,
                    speed: (speed * 7.) as u8,
                    mounted: true,
                    hp: 100,
                    hurt_age: u8::MAX,
                    last_shot: 0,
                    motion: RideMotion::new(false, true, false),
                    ..template
                })
                .collect();
        }
        let mut camera = Camera::Rider(None);
        if let Some(kit) = name.strip_prefix("eyewear-") {
            // Close on a standing bird's head in each pair of eyewear.
            let side = kit.ends_with("-side");
            let eyewear = usize::from(kit.as_bytes()[0] - b'0');
            let at = snap.own.pos + Vec3::new(0., 0., 30.);
            snap.others.truncate(1);
            let other = &mut snap.others[0];
            other.xyz = at.to_array().map(|c| (c * 128.) as i16);
            other.yaw = 0;
            other.heading = 0;
            other.speed = 0;
            other.hp = 100;
            other.mounted = true;
            other.livery = Appearance {
                eyewear,
                ..Appearance::unpack(other.livery)
            }
            .pack();
            other.last_shot = 0;
            let head = crate::scene::graphics(at) + Vec3::new(0., 1.45, -1.3);
            let from = if side {
                Vec3::new(1.2, 0.1, 0.)
            } else {
                Vec3::new(0.55, 0.12, -1.0)
            };
            camera = Camera::Vantage {
                eye: head + from,
                target: head,
                fov: 28.,
            };
        }
        if name == "finish-near-cover" {
            scene.clear_motion_history();
            snap.arena.map = ArenaId::Thornwatch;
            snap.own = Rider::spawn_for(snap.arena.map, snap.id, 0);
            snap.own.pos = Vec3::new(-24.581, 2.205, -39.822);
            snap.own.yaw = 5470;
            snap.others[0] = Remote::from_rider(snap.id, snap.own, snap.tick);
            camera = Camera::Finish;
        }
        if name.starts_with("fallen-") {
            scene.clear_motion_history();
            snap.arena.map = ArenaId::Coop;
            let from = Vec3::new(if name == "fallen-oval" { 54. } else { 25.5 }, 20., 4.);
            let (fraction, _) = snap
                .arena
                .map
                .trace(from, Vec3::NEG_Y * 24., RADIUS, HEIGHT)
                .unwrap();
            snap.own.pos = from - Vec3::Y * (24. * fraction - 0.002);
            snap.own.hp = 0;
            snap.own.dead = 46;
            snap.own.hurt_tick = snap.tick - 74;
            snap.own.hurt_side = 1;
            snap.own.kit.foot_ticks = 0;
            snap.own.shot = 0;
            snap.own.yaw = 0;
            snap.own.vel = Vec3::ZERO;
            snap.others[0] = Remote::from_rider(snap.id, snap.own, snap.tick);
            camera = Camera::Fallen;
        }
        scene.prepare(
            &queue,
            Some(&snap),
            (1024, 640),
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
    // Both the saddle and the jockey use their visible gait for step sounds.
    let mut run = game.snapshot(1001).unwrap();
    run.own.grounded = true;
    for on_foot in [false, true] {
        run.own.kit.foot_ticks = if on_foot { 90 } else { 0 };
        run.own.vel = Vec3::Z * if on_foot { 5. } else { 14. };
        let expected = if on_foot { 3..=6 } else { 4..=9 };
        for camera in [
            Camera::Rider(None),
            Camera::RideChase(Input::default(), false),
            Camera::RideChase(Input::default(), true),
        ] {
            let chase = matches!(camera, Camera::RideChase(..));
            let start = run.own.pos;
            scene.clear_motion_history();
            let mut contacts = 0;
            let mut last = None;
            for tick in 0..60 {
                run.tick = tick;
                // The jockey on foot steps as its position moves, so the
                // rider must actually travel at its speed.
                run.own.pos = start + run.own.vel * (tick as f32 / 60.);
                run.others.clear();
                if chase {
                    run.others
                        .push(Remote::from_rider(run.id, run.own, run.tick));
                }
                scene.prepare(
                    &queue,
                    Some(&run),
                    (1024, 640),
                    tick as f32 / 60.,
                    camera,
                    &Settings::default(),
                );
                let side = scene.strides.rider_foot(&run).expect("grounded footfall");
                if last.is_some_and(|prior| prior != side) {
                    contacts += 1;
                }
                last = Some(side);
            }
            run.own.pos = start;
            // Seen from the chase camera, a jockey on foot is animated with
            // a stride capped at the model's leg reach, so at a run it
            // scampers: shorter, quicker steps than the saddle-view cadence.
            let expected = if on_foot && chase {
                3..=9
            } else {
                expected.clone()
            };
            assert!(
                expected.contains(&contacts),
                "{contacts} footfalls in one second"
            );
        }
    }
    Ok(())
}
