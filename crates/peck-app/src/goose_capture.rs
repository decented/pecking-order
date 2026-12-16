//! Offscreen look at the Golden Goose and the Zap Cannon (v71) through the
//! real HDR post chain: the egg under its parachute and landed, a carrier
//! hugging it (and the same from the own saddle), a stream of eggs being
//! laid, chicks firing and scattering, a feather pop, and a white-hot worn
//! Zap with its chain arc and its bang. Writes PNGs to `target/qa-goose/`.
//!
//! cargo test --release -p pecking-order goose_capture -- --ignored --nocapture
use super::seed_capture::render;
use crate::{
    composite::bloom::{HDR, Post},
    scene::{Camera, Scene, graphics},
};
use glam::Vec3;
use peck_session::*;

const W: u32 = 1024;
const H: u32 = 640;

fn rider(template: &Remote, id: u64, at: Vec3, yaw: i16, coat: [u8; 3]) -> Remote {
    let mut r = *template;
    r.id = id;
    r.xyz = at.to_array().map(|c| (c * 128.) as i16);
    r.mounted = true;
    r.speed = 0;
    r.yaw = yaw;
    r.heading = yaw;
    r.pitch = 0;
    r.hp = 100;
    r.hurt_age = u8::MAX;
    r.held = Weapon::Laser;
    r.weapon = Weapon::Laser;
    r.last_shot = 0;
    r.charge = 0;
    r.livery = Appearance {
        coat_rgb: Some(coat),
        ..Default::default()
    }
    .pack();
    r
}

fn golden_egg(at: Vec3, falling: u8, carrier: Option<u64>) -> ObjectView {
    ObjectView {
        velocity: [0; 3],
        life_left: falling,
        id: 900,
        kind: ObjectKind::GoldenEgg,
        livery: carrier.unwrap_or(0),
        xyz: pack(at),
        yaw: i16::from(carrier.is_some()),
    }
}

fn vantage(eye: Vec3, target: Vec3, fov: f32) -> Camera {
    Camera::Vantage {
        eye: graphics(eye),
        target: graphics(target),
        fov,
    }
}

#[test]
#[ignore = "needs a GPU adapter; writes PNGs to target/qa-goose"]
fn goose_capture() -> Result<()> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/qa-goose");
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
    assert!(Balance::at(snap.version).zap_heats());
    let pos = Vec3::new(46., 0.16, -56.);
    snap.own.pos = pos;
    snap.own.vel = Vec3::ZERO;
    snap.own.yaw = 0;
    snap.own.pitch = -1200;
    snap.own.hp = 100;
    snap.own.kit.foot_ticks = 0;
    snap.own.kit.last_weapon = Weapon::Laser;
    snap.own.shot = 0;
    snap.tick = 3000;
    snap.arena.objects.clear();
    let template = Remote::from_rider(2, snap.own, snap.tick);
    snap.others.clear();
    let mut shots: Vec<(&str, Snapshot, Camera, Vec<Snapshot>)> = Vec::new();
    let away = |s: &mut Snapshot| s.own.pos = pos + Vec3::new(0., 0., -60.);

    // The golden egg on its way down, and landed.
    let spot = pos + Vec3::new(0., 0., 12.);
    for (name, falling) in [("parachute", 90_u8), ("landed", 0)] {
        let mut s = snap.clone();
        away(&mut s);
        let height = GOOSE_DROP_HEIGHT * f32::from(falling) / GOOSE_FALL_TICKS as f32;
        s.arena
            .objects
            .push(golden_egg(spot + Vec3::Y * height, falling, None));
        let look = spot + Vec3::Y * (height + 2.5);
        let camera = vantage(look + Vec3::new(4., 1.5 - height * 0.1, -12.), look, 50.);
        shots.push((name, s, camera, Vec::new()));
    }

    // A carrier hugging the egg, seen from in front and from its saddle.
    {
        let mut s = snap.clone();
        away(&mut s);
        let mut r = rider(&template, 2, spot, 0, [37, 166, 183]);
        r.held = Weapon::Goose;
        s.others.push(r);
        s.arena.objects.push(golden_egg(spot, 0, Some(2)));
        let at = spot + Vec3::Y * 2.;
        shots.push((
            "carrier",
            s.clone(),
            vantage(at + Vec3::new(2.2, 0.3, 4.2), at, 45.),
            Vec::new(),
        ));
        shots.push((
            "carrier-side",
            s,
            vantage(at + Vec3::new(4.5, 0.2, 0.5), at, 45.),
            Vec::new(),
        ));
        let mut own = snap.clone();
        own.own.kit.selected = 1;
        own.own.kit.slots[0] = Slot {
            weapon: Weapon::Goose,
            ammo: 1,
        };
        own.own.kit.last_weapon = Weapon::Goose;
        own.arena
            .objects
            .push(golden_egg(own.own.pos, 0, Some(own.id)));
        shots.push(("carrier-own", own, Camera::Rider(None), Vec::new()));
    }

    // A laying from `origin`, set off along +z.
    let origin = pos + Vec3::new(0., 0., 6.);
    // Rules v72: the eggs fall every 1.6 m, the bird bearing off east
    // (clear of the hay stack ahead) as it lays.
    let mut steps = [[0i8; 3]; peck_session::GOOSE_EGGS - 1];
    for (k, step) in steps.iter_mut().enumerate() {
        let a = k as f32 * 0.1;
        *step = [
            (16. * a.sin()).round() as i8,
            0,
            (16. * a.cos()).round() as i8,
        ];
    }
    let laying = |age: u32, popped: u16| Brood {
        id: 31,
        owner: 77,
        start: snap.tick - age,
        origin,
        yaw: 0,
        length: 18,
        popped,
        trail: Some(peck_session::Trail { steps }),
    };
    // The brood and its trail, as the wire carries them.
    let sent = |b: Brood| {
        let mut objects = vec![b.object()];
        objects.extend(b.trail_objects());
        objects
    };
    {
        let mut s = snap.clone();
        away(&mut s);
        let b = laying(80, 0);
        s.arena.objects.extend(sent(b));
        // The layer runs on ahead of its last egg.
        let mut r = rider(
            &template,
            77,
            origin + Vec3::new(0., 0., 11.),
            0,
            [210, 120, 40],
        );
        r.speed = 60;
        s.others.push(r);
        let at = origin + Vec3::new(0., 0.5, 4.);
        shots.push((
            "laying",
            s,
            vantage(at + Vec3::new(4.5, 1.6, -1.5), at, 50.),
            Vec::new(),
        ));
    }
    // Chicks hunting a rival: lasers.
    {
        let mut s = snap.clone();
        away(&mut s);
        let b = laying(400, 0);
        s.arena.objects.extend(sent(b));
        let near = b.chick(s.arena.map, 5, s.tick).ok_or("chick 5")?.pos;
        let target = near + Vec3::new(3.5, 0., 1.);
        s.others
            .push(rider(&template, 3, target, 16384, [37, 166, 183]));
        let at = near + Vec3::new(1.5, 0.5, 0.);
        shots.push((
            "chicks-firing",
            s.clone(),
            vantage(at + Vec3::new(-7., 2.2, -6.), at, 52.),
            Vec::new(),
        ));
        let close = near + Vec3::new(0., 0.35, 0.);
        shots.push((
            "chicks-close",
            s,
            vantage(close + Vec3::new(-1.6, 0.4, -1.8), close, 50.),
            Vec::new(),
        ));
    }
    // A feather pop: four chicks popped between two frames.
    {
        let mut before = snap.clone();
        away(&mut before);
        before.tick -= 6;
        before.arena.objects.extend(sent(laying(394, 0)));
        let mut burst = before.clone();
        burst.tick += 1;
        burst.arena.objects[0] = laying(395, 0b1111_0000).object();
        let mut s = snap.clone();
        away(&mut s);
        s.arena.objects.extend(sent(laying(400, 0b1111_0000)));
        let at = origin + Vec3::new(0., 0.5, 9.);
        shots.push((
            "pop",
            s,
            vantage(at + Vec3::new(-5., 1.8, -5.), at, 55.),
            vec![before, burst],
        ));
    }
    // Scattering: the first chicks running off flapping.
    {
        let mut s = snap.clone();
        away(&mut s);
        s.arena.objects.extend(sent(laying(705, 0)));
        let at = origin + Vec3::new(0., 0.5, 7.);
        shots.push((
            "scatter",
            s,
            vantage(at + Vec3::new(-8., 3., -6.), at, 60.),
            Vec::new(),
        ));
    }
    // The Zap Cannon: white-hot and worn, its chain arcing over two riders.
    {
        let mut s = snap.clone();
        away(&mut s);
        let shooter_at = pos + Vec3::new(0., 0., 8.);
        let mut shooter = rider(&template, 4, shooter_at, 0, [200, 60, 60]);
        shooter.held = Weapon::Zap;
        shooter.weapon = Weapon::Zap;
        shooter.charge = ZapGauge { heat: 31, wear: 3 }.pack();
        shooter.last_shot = s.tick - 2;
        let first = shooter_at + Vec3::new(1.5, 0., 7.);
        let second = first + Vec3::new(-5., 0., 4.);
        shooter.end = pack(first + Vec3::Y * 1.3);
        s.others.push(shooter);
        s.others
            .push(rider(&template, 5, first, -16384, [37, 166, 183]));
        s.others
            .push(rider(&template, 6, second, 16384, [90, 200, 90]));
        let at = shooter_at + Vec3::new(0., 1.5, 5.);
        shots.push((
            "zap-chain",
            s.clone(),
            vantage(at + Vec3::new(9., 3., -4.), at, 58.),
            Vec::new(),
        ));
        let gun = shooter_at + Vec3::Y * 1.9;
        let mut close = s.clone();
        close.others[0].last_shot = 0;
        close.others[0].charge = ZapGauge { heat: 31, wear: 4 }.pack();
        shots.push((
            "zap-white-hot",
            close.clone(),
            vantage(gun + Vec3::new(1.4, 0.3, 1.6), gun, 40.),
            Vec::new(),
        ));
        close.others[0].charge = ZapGauge { heat: 12, wear: 2 }.pack();
        shots.push((
            "zap-taped",
            close,
            vantage(gun + Vec3::new(1.4, 0.3, 1.6), gun, 40.),
            Vec::new(),
        ));
    }
    // The bang, and its smoke ring a second later.
    for (name, age) in [("zap-bang", 5_u32), ("zap-ring", 50)] {
        let mut s = snap.clone();
        away(&mut s);
        let at = pos + Vec3::new(0., 0., 10.);
        s.arena.objects.push(ObjectView {
            velocity: [0; 3],
            life_left: (ZAP_WRECK_TICKS - age) as u8,
            id: 950,
            kind: ObjectKind::ZapWreck,
            livery: 4,
            xyz: pack(at),
            yaw: ZapWreck::Exploded.yaw(4),
        });
        let look = at + Vec3::Y * 1.5;
        shots.push((
            name,
            s,
            vantage(look + Vec3::new(5., 0.8, -6.), look, 55.),
            Vec::new(),
        ));
    }

    let only = std::env::var("GOOSE_SHOT").ok();
    for (name, s, camera, lead) in shots {
        if only.as_deref().is_some_and(|o| !name.starts_with(o)) {
            continue;
        }
        let mut scene = Scene::new(&device, &queue, HDR, 256)?;
        for l in &lead {
            render(&device, &queue, &mut scene, &mut post, l, camera)?;
        }
        // Two frames, so the scene has a history to blend from.
        render(&device, &queue, &mut scene, &mut post, &s, camera)?;
        let pixels = render(&device, &queue, &mut scene, &mut post, &s, camera)?;
        image::RgbaImage::from_raw(W, H, pixels)
            .ok_or("frame size")?
            .save(dir.join(format!("{name}.png")))?;
    }
    Ok(())
}
