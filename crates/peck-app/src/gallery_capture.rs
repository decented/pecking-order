//! Capture the practice courses at fixed points of a scripted run, for
//! review: `PECK_CAPTURE_DIR=... cargo test --release -p pecking-order
//! capture_ -- --ignored`.
use crate::{
    scene::{Camera, DEPTH, Scene, graphics},
    ui::Settings,
};
use glam::Vec3;
use peck_session::authority::Authority;
use peck_session::gallery::{BoulderState, FALL_TICKS, layout};
use peck_session::*;

const W: u32 = 1024;
const H: u32 = 640;

#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_gallery() -> Result<()> {
    ride_and_capture(
        ArenaId::Gallery,
        (Vec3::new(95., 95., 130.), Vec3::ZERO),
        &[
            (20., "gallery-warm-up"),
            (95., "gallery-sweeper"),
            (300., "gallery-chicane"),
            (560., "gallery-jump"),
            (680., "gallery-high"),
            (760., "gallery-pens"),
            (850., "gallery-slider"),
            (960., "gallery-behind"),
        ],
        &[],
    )
}

#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_narrows() -> Result<()> {
    ride_and_capture(
        ArenaId::Narrows,
        (Vec3::new(0., 300., 300.), Vec3::new(0., 0., 0.)),
        &[
            (-50., "narrows-mesa"),
            (150., "narrows-snake"),
            (222., "narrows-gunline"),
            (248., "narrows-gunline-close"),
            (292., "narrows-fork"),
            (346., "narrows-fuse"),
            (404., "narrows-storm-rises"),
            (440., "narrows-storm"),
            (512., "narrows-mud"),
            (575., "narrows-rockfall"),
            (620., "narrows-bend"),
            (650., "narrows-log"),
            (700., "narrows-home"),
        ],
        &[],
    )
}

#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_npcs() -> Result<()> {
    for (map, end) in [(ArenaId::GorgeRun, 890.), (ArenaId::Narrows, 700.)] {
        ride(
            map,
            (Vec3::new(0., 300., 300.), Vec3::ZERO),
            &[],
            &[],
            Some(end),
        )?;
    }
    Ok(())
}

#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_gorge() -> Result<()> {
    ride_and_capture(
        ArenaId::GorgeRun,
        (Vec3::new(0., 330., 330.), Vec3::new(0., 0., 20.)),
        &[
            (-50., "gorge-mesa"),
            (8., "gorge-drop"),
            (30., "gorge-gate"),
            (60., "gorge-landing"),
            (92., "gorge-fork"),
            (104., "gorge-fork-turning"),
            (128., "gorge-bend"),
            (195., "gorge-coyotes"),
            (212., "gorge-miner"),
            (262., "gorge-rockfall-coming"),
            (300., "gorge-rockfall"),
            (322., "gorge-rockfall-close"),
            (345., "gorge-rockfall-broken"),
            (362., "gorge-second-fork"),
            (440., "gorge-garden"),
            (616., "gorge-hairpin"),
            (634., "gorge-needle"),
            (682., "gorge-logs"),
            (712., "gorge-mud-coming"),
            (734., "gorge-mud"),
            (800., "gorge-last-rockfall"),
            (888., "gorge-finish"),
        ],
        // Break the first two rockfalls by hand; leave the last standing.
        &[(0, 330.), (1, 590.)],
    )
}

/// The first gorge rockfall coming down, frame by frame from the saddle:
/// it falls as the ride passes 250 m, at 22 m/s (about 2.7 ticks a metre).
/// `PECK_CAPTURE_DIR=... cargo test --release -p pecking-order capture_rockfall -- --ignored`
#[test]
#[ignore = "requires a GPU and PECK_CAPTURE_DIR"]
fn capture_rockfall() -> Result<()> {
    let marks: Vec<(f32, String)> = [0., 3., 6., 9., 12., 15., 18., 22., 28., 36., 48.]
        .into_iter()
        .map(|m| (250.2 + m, format!("rockfall-{:03}", (m * 2.73) as u32)))
        .collect();
    let marks: Vec<(f32, &str)> = marks.iter().map(|(m, n)| (*m, n.as_str())).collect();
    ride_and_capture(
        ArenaId::GorgeRun,
        (Vec3::new(-3., 40., 250.), Vec3::new(-3., 0., 197.)),
        &marks,
        &[],
    )
}

/// Ride `map`'s line at 22 m/s, shooting a view at each mark, after an
/// overview from `overview` (eye, target, game space). Rockfalls listed in
/// `smash` break as the ride passes the given progress.
fn ride_and_capture(
    map: ArenaId,
    overview: (Vec3, Vec3),
    marks: &[(f32, &str)],
    smash: &[(usize, f32)],
) -> Result<()> {
    ride(map, overview, marks, smash, None)
}

/// Ride `map`'s line as [`ride_and_capture`] does, and, with `npcs` set to
/// the end of the line, close views of each baddie as it pops up, stands,
/// and goes down.
fn ride(
    map: ArenaId,
    overview: (Vec3, Vec3),
    marks: &[(f32, &str)],
    smash: &[(usize, f32)],
    npcs: Option<f32>,
) -> Result<()> {
    let l = layout(map);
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

    let mut game = Game::new(Rules::course(map), 3);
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
            eye: graphics(overview.0),
            target: graphics(overview.1),
            fov: 52.,
        },
        &format!("{}-overview", map_name(map)),
    )?;
    shoot(
        &first,
        Camera::Rider(None),
        &format!("{}-start", map_name(map)),
    )?;
    // Ride the line at 22 m/s, looking at whatever target is up.
    let speed = 22.;
    let mut along = -l.run_up;
    let mut next = 0;
    let mut killed = false;
    let mut downed = std::collections::HashSet::new();
    while next < marks.len() || npcs.is_some_and(|end| along < end) {
        along += speed * DT;
        let (pos, dir) = l.on_line(along);
        game.place_for_capture(1, pos + Vec3::Y * 0.004, dir * speed);
        for &(index, at) in smash {
            if along >= at
                && matches!(
                    game.gallery_view().unwrap().boulders[index],
                    BoulderState::Down { .. }
                )
            {
                game.smash_for_capture(index);
            }
        }
        let time = authority::Time::at_tick(u64::from(game.tick_no) + 1, HZ).unwrap();
        game.tick(time).unwrap();
        // With PECK_ROCK_SIDE set, the first rockfall from a fixed spot
        // beside the line, every few ticks as it comes down.
        if std::env::var_os("PECK_ROCK_SIDE").is_some()
            && let BoulderState::Down { since, .. } = game.gallery_view().unwrap().boulders[0]
        {
            let age = game.tick_no - since;
            if age % 6 == 0 && age <= 96 {
                let b = &l.boulders[0];
                let across = Vec3::new(b.dir.z, 0., -b.dir.x);
                let snap_now = snap(&game);
                shoot(
                    &snap_now,
                    Camera::Vantage {
                        eye: graphics(b.at - b.dir * 30. + across * 4. + Vec3::Y * 4.),
                        target: graphics(b.at + Vec3::Y * 6.),
                        fov: 60.,
                    },
                    &format!("rock-side-{age:03}"),
                )?;
            }
        }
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
        if npcs.is_some() {
            let view = game.gallery_view().unwrap();
            let rider = l.on_line(along).0;
            for (i, (t, state)) in l.targets.iter().zip(&view.targets).enumerate() {
                let kind = match t.kind {
                    gallery::TargetKind::Coyote => "coyote",
                    gallery::TargetKind::Fed => "fed",
                    gallery::TargetKind::Miner => "prospector",
                    _ => continue,
                };
                let (place, label) = match *state {
                    TargetState::Up { since, seat } => {
                        let age = game.tick_no - since;
                        if age == 44 && t.kind != gallery::TargetKind::Miner {
                            game.knock_down_for_capture(1001 + u64::from(seat));
                            downed.insert(i);
                        }
                        if ![6, 18, 30, 42].contains(&age) {
                            continue;
                        }
                        (t.place(age), format!("up-{age:02}"))
                    }
                    TargetState::Hit { at, after } if downed.contains(&i) => {
                        let age = game.tick_no - at;
                        if ![8, 20, 40].contains(&age) {
                            continue;
                        }
                        (t.place(after), format!("down-{age:02}"))
                    }
                    _ => continue,
                };
                let s = snap(&game);
                let from = (rider - place).with_y(0.).normalize_or_zero();
                let side = Vec3::new(from.z, 0., -from.x);
                let eye = place + from * 4.2 + side * 1.6 + Vec3::Y * 1.5;
                shoot(
                    &s,
                    Camera::Vantage {
                        eye: graphics(eye),
                        target: graphics(place + Vec3::Y * 0.8),
                        fov: 45.,
                    },
                    &format!("npc-{}-{i:02}-{kind}-{label}", map_name(map)),
                )?;
                // How the baddie reads at play range, from the rider's side.
                if label == "up-18" {
                    for range in [8., 20.] {
                        let eye = place + from * range + side * range * 0.15 + Vec3::Y * 1.6;
                        shoot(
                            &s,
                            Camera::Vantage {
                                eye: graphics(eye),
                                target: graphics(place + Vec3::Y * 0.8),
                                fov: 60.,
                            },
                            &format!("npc-{}-{i:02}-{kind}-range-{range:02}", map_name(map)),
                        )?;
                    }
                }
            }
        }
        let Some(&(mark, name)) = marks.get(next) else {
            continue;
        };
        if along >= mark {
            next += 1;
            let mut s = snap(&game);
            // Aim at the nearest target that is up, else down the line.
            let eye = s.own.eye();
            // At a rockfall, look at it.
            let rock = view.next_boulder().and_then(|(_, b, state)| match state {
                BoulderState::Down { since, .. }
                    if game.tick_no >= since + FALL_TICKS && b.along - along < 60. =>
                {
                    Some(b.at + Vec3::Y * 2.5)
                }
                _ => None,
            });
            let aim = rock
                .or_else(|| {
                    l.targets
                        .iter()
                        .zip(&view.targets)
                        .filter(|(_, st)| matches!(st, TargetState::Up { .. }))
                        .map(|(t, _)| t.at + Vec3::Y * 0.8)
                        .filter(|at| (*at - eye).with_y(0.).normalize_or_zero().dot(dir) > 0.)
                        .min_by(|a, b| a.distance(eye).total_cmp(&b.distance(eye)))
                })
                .map_or(dir, |at| (at - eye).normalize());
            s.own.yaw = (aim.x.atan2(aim.z) * 10430.378) as i32 as i16;
            s.own.pitch = (aim.y.asin() * 20860.75) as i16;
            shoot(&s, Camera::Rider(None), name)?;
            if name == "gallery-sweeper" || name == "gorge-bend" {
                let eye = graphics(s.own.pos) + Vec3::new(0., 30., 0.) - graphics(dir) * 30.;
                shoot(
                    &s,
                    Camera::Vantage {
                        eye,
                        target: graphics(s.own.pos + dir * 30.),
                        fov: 50.,
                    },
                    &format!("{name}-above"),
                )?;
            }
        }
    }
    Ok(())
}

fn map_name(map: ArenaId) -> &'static str {
    match map {
        ArenaId::GorgeRun => "gorge",
        ArenaId::Narrows => "narrows",
        _ => "gallery",
    }
}
