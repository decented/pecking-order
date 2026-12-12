//! Offscreen desktop benchmark of the arena renderer with active authority bots.
use crate::{
    scene::{DEPTH, Scene},
    ui::{GraphicsPreset, Settings},
};
use peck_session::{authority::*, *};
use std::time::{Duration, Instant};

const REMATCH_SEED_STRIDE: u64 = 53;

#[derive(Clone, Copy, Default)]
pub enum RulesProfile {
    #[default]
    Standard,
    Classic,
}

impl RulesProfile {
    pub fn parse(name: &str) -> Option<Self> {
        match name {
            "standard" => Some(Self::Standard),
            "classic" => Some(Self::Classic),
            _ => None,
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Classic => "classic",
        }
    }

    fn twists(self) -> Twists {
        match self {
            Self::Standard => Twists::STANDARD,
            Self::Classic => Twists(0),
        }
    }
}

pub fn run(
    seconds: u32,
    mut rules: Rules,
    profile: RulesProfile,
    output: (u32, u32),
    scale: Option<f32>,
    high_shadows: bool,
    antialias: bool,
    recommended: bool,
    software: bool,
) -> Result<()> {
    rules.twists = profile.twists();
    // WGPU_BACKEND (for example dx12 or vulkan) narrows the backends tried.
    // `software` asks for the CPU fallback adapter (WARP on Windows, llvmpipe
    // on Linux), as on a CI runner with no GPU.
    let ins = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle_from_env());
    let adapter = pollster::block_on(ins.request_adapter(&wgpu::RequestAdapterOptions {
        force_fallback_adapter: software,
        ..Default::default()
    }))?;
    let info = adapter.get_info();
    let (d, q) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
        required_features: wgpu::Features::TIMESTAMP_QUERY,
        memory_hints: crate::gpu::MEMORY,
        ..Default::default()
    }))?;
    let fmt = wgpu::TextureFormat::Rgba8Unorm;
    let mut settings = Settings {
        output: if output == (1920, 1080) { 2 } else { 1 },
        ..Settings::default()
    };
    let preset = GraphicsPreset::recommended(info.device_type);
    if recommended {
        preset.apply(&mut settings);
    }
    if high_shadows {
        settings.shadows = 2;
    }
    if let Some(scale) = scale {
        settings.scale = scale;
    }
    settings.antialias |= antialias;
    let world = (
        (output.0 as f32 * settings.scale).round() as u32,
        (output.1 as f32 * settings.scale).round() as u32,
    );
    let make = |(width, height), format, usage| {
        d.create_texture(&wgpu::TextureDescriptor {
            label: Some("benchmark attachment"),
            size: wgpu::Extent3d {
                width,
                height,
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
    let attachment = wgpu::TextureUsages::RENDER_ATTACHMENT;
    let color = make(output, fmt, attachment);
    let depth = make(world, DEPTH, attachment);
    // The same HDR target, bloom chain and resolve as the game window.
    let mut post = crate::composite::bloom::Post::new(&d, &q, fmt);
    post.configure(&d, &q, world, &settings);
    let levels = post.levels();
    let query = d.create_query_set(&wgpu::QuerySetDescriptor {
        label: None,
        ty: wgpu::QueryType::Timestamp,
        count: 4,
    });
    let buf = |usage| {
        d.create_buffer(&wgpu::BufferDescriptor {
            label: None,
            size: 256,
            usage,
            mapped_at_creation: false,
        })
    };
    let resolved = buf(wgpu::BufferUsages::QUERY_RESOLVE | wgpu::BufferUsages::COPY_SRC);
    let read = buf(wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::COPY_DST);
    let mut scene = Scene::with_anisotropy(
        &d,
        &q,
        crate::composite::bloom::HDR,
        256 << settings.texture,
        crate::scene::anisotropy(&settings),
    )?;
    let bots = rules.bots;
    let edition = if option_env!("PECK_COUNCIL_CREDIT").is_some() {
        "council"
    } else {
        "club"
    };
    println!(
        "benchmark profile={} rules_version={VERSION} twists={} edition={edition} adapter={:?} backend={:?} window_1_seed={} window_2_seed={} rematch_seed_stride={REMATCH_SEED_STRIDE}",
        profile.name(),
        rules.twists.0,
        info.name,
        info.backend,
        match_seed(1, 1),
        match_seed(2, 1),
    );
    println!(
        "{} / {} / {:?} / {}x{} offscreen, {}x{} arena, {}{}{}. {bots} bots on {}. Alternating full-field overview and saddle camera. HDR RGBA16F arena with a {levels}-level bloom chain on frames with emissive combat light. GPU timing covers the arena, bloom and tonemap resolve.",
        info.name,
        info.driver_info,
        info.backend,
        output.0,
        output.1,
        world.0,
        world.1,
        if recommended {
            preset.label()
        } else {
            "Low effects"
        },
        if high_shadows {
            " with High shadows"
        } else {
            ""
        },
        if settings.antialias {
            " with edge smoothing"
        } else {
            ""
        },
        rules.map.title(),
    );
    println!(
        "window,frames,sim_ticks,matches,peak_simultaneous_blasts,mean_fps,cpu_p50_ms,cpu_p99_ms,gpu_p50_ms,gpu_p99_ms,work_p99_ms,interval_p99_ms,alloc_peak_MiB,reserved_peak_MiB,character_draws_mean,character_triangles_mean,shots_seen,emissive_frames_pct,bloom_frames_pct,arena_p99_ms,bloom_p99_ms,resolve_p99_ms,arena_overview_p99_ms,arena_saddle_p99_ms"
    );
    for window in 1..=2 {
        let mut matches = 1;
        let mut game = benchmark_match(rules, window, matches)?;
        let mut cpu = Vec::new();
        let mut gpu = Vec::new();
        // Per pass: the arena, the bloom chain (between the arena's end and
        // the resolve's start) and the tonemap resolve.
        let mut arena = Vec::new();
        let mut chain = Vec::new();
        let mut resolve = Vec::new();
        let mut by_camera = [Vec::new(), Vec::new()];
        let mut work = Vec::new();
        let mut intervals = Vec::new();
        let mut peak = 0;
        let mut reserved = 0;
        let mut blast = 0;
        let mut ticks = 0;
        let mut calls = 0u64;
        let mut triangles = 0u64;
        let mut shots = std::collections::HashSet::new();
        let mut emissive = 0u64;
        let bloomed = post.bloomed_frames();
        let start = Instant::now();
        let mut deadline = start;
        while start.elapsed().as_secs_f64() < f64::from(seconds) {
            let begin = Instant::now();
            let time = start.elapsed().as_secs_f64();
            let due = (time * 60.).floor() as u64 + 1;
            while ticks < due {
                if game.outcome().is_some() {
                    matches += 1;
                    game = benchmark_match(rules, window, matches)?;
                }
                game.tick(Time::at_tick(u64::from(game.tick_no + 1), HZ)?)?;
                ticks += 1;
            }
            let overview = (time as u32 / (seconds / 2).clamp(1, 60)).is_multiple_of(2);
            let frame = if overview {
                game.broadcast_frame(1001)
            } else {
                game.snapshot(1001)
            }
            .ok_or("missing benchmark rider")?;
            if frame.version != VERSION || frame.twists != rules.twists {
                return Err("benchmark snapshot rules do not match the selected profile".into());
            }
            blast = blast.max(
                frame
                    .arena
                    .objects
                    .iter()
                    .filter(|o| o.kind == ObjectKind::Explosion)
                    .count(),
            );
            shots.extend(
                frame
                    .others
                    .iter()
                    .filter(|r| r.last_shot > 0)
                    .map(|r| (r.id, r.last_shot)),
            );
            if frame.own.shot > 0 {
                shots.insert((frame.id, frame.own.shot));
            }
            scene.prepare(
                &q,
                Some(&frame),
                world,
                time as f32,
                if overview {
                    crate::scene::Camera::Trackside
                } else {
                    crate::scene::Camera::Rider(None)
                },
                &settings,
            );
            let mut enc = d.create_command_encoder(&Default::default());
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("timed stadium"),
                    color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                        view: post.target().ok_or("missing HDR target")?,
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
                    timestamp_writes: Some(wgpu::RenderPassTimestampWrites {
                        query_set: &query,
                        beginning_of_pass_write_index: Some(0),
                        end_of_pass_write_index: Some(1),
                    }),
                    ..Default::default()
                });
                let (drawn, tris) = scene.draw(&mut pass);
                calls += u64::from(drawn);
                triangles += tris;
            }
            emissive += u64::from(scene.emissive());
            post.resolve(
                &mut enc,
                &q,
                &color,
                scene.emissive(),
                Some(wgpu::RenderPassTimestampWrites {
                    query_set: &query,
                    beginning_of_pass_write_index: Some(2),
                    end_of_pass_write_index: Some(3),
                }),
            );
            enc.resolve_query_set(&query, 0..4, &resolved, 0);
            enc.copy_buffer_to_buffer(&resolved, 0, &read, 0, 32);
            q.submit([enc.finish()]);
            cpu.push(begin.elapsed().as_secs_f64() * 1000.);
            let (tx, rx) = std::sync::mpsc::channel();
            read.slice(..32).map_async(wgpu::MapMode::Read, move |r| {
                let _ = tx.send(r);
            });
            d.poll(wgpu::PollType::wait_indefinitely())?;
            rx.recv()??;
            let bytes = read.slice(..32).get_mapped_range();
            let ts: &[u64] = bytemuck::cast_slice(&bytes);
            let ms = |a: usize, b: usize| {
                ts[b].wrapping_sub(ts[a]) as f64 * f64::from(q.get_timestamp_period()) * 1e-6
            };
            gpu.push(ms(0, 3));
            arena.push(ms(0, 1));
            if std::env::var_os("PECK_BENCH_TRACE").is_some() {
                crate::diag!(
                    "frame {} {} arena {:.2} shots {}",
                    arena.len(),
                    if overview { "overview" } else { "saddle" },
                    ms(0, 1),
                    blast
                );
            }
            by_camera[usize::from(!overview)].push(ms(0, 1));
            chain.push(ms(1, 2));
            resolve.push(ms(2, 3));
            drop(bytes);
            read.unmap();
            work.push(begin.elapsed().as_secs_f64() * 1000.);
            if (work.len() == 1 || work.len() % 300 == 0)
                && let Some(r) = d.generate_allocator_report()
            {
                peak = peak.max(r.total_allocated_bytes);
                reserved = reserved.max(r.total_reserved_bytes);
            }
            deadline += Duration::from_secs_f64(1. / 60.);
            std::thread::sleep(deadline.saturating_duration_since(Instant::now()));
            if Instant::now().saturating_duration_since(deadline) > Duration::from_millis(20) {
                deadline = Instant::now();
            }
            intervals.push(begin.elapsed().as_secs_f64() * 1000.);
        }
        for samples in [
            &mut cpu,
            &mut gpu,
            &mut work,
            &mut intervals,
            &mut arena,
            &mut chain,
            &mut resolve,
        ] {
            samples.sort_unstable_by(f64::total_cmp);
        }
        for samples in &mut by_camera {
            samples.sort_unstable_by(f64::total_cmp);
        }
        let n = cpu.len();
        let sample = |s: &[f64], p: f64| s[((n - 1) as f64 * p).round() as usize];
        let p99 = |s: &[f64]| s.get(((s.len().max(1) - 1) as f64 * 0.99).round() as usize).copied().unwrap_or(0.);
        println!(
            "{window},{n},{ticks},{matches},{blast},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.0},{},{:.1},{:.1},{:.2},{:.2},{:.2},{:.2},{:.2}",
            n as f64 / start.elapsed().as_secs_f64(),
            sample(&cpu, 0.5),
            sample(&cpu, 0.99),
            sample(&gpu, 0.5),
            sample(&gpu, 0.99),
            sample(&work, 0.99),
            sample(&intervals, 0.99),
            peak as f64 / 1048576.,
            reserved as f64 / 1048576.,
            calls as f64 / n as f64,
            triangles as f64 / n as f64,
            shots.len(),
            emissive as f64 * 100. / n as f64,
            (post.bloomed_frames() - bloomed) as f64 * 100. / n as f64,
            sample(&arena, 0.99),
            sample(&chain, 0.99),
            sample(&resolve, 0.99),
            p99(&by_camera[0]),
            p99(&by_camera[1]),
        );
        for match_no in 2..=matches {
            eprintln!(
                "benchmark window={window} match={match_no} seed={}",
                match_seed(window, match_no)
            );
        }
    }
    Ok(())
}

fn match_seed(window: u64, match_no: u64) -> u64 {
    let offset = if match_no == 1 {
        0
    } else {
        match_no * REMATCH_SEED_STRIDE
    };
    246 + window + offset
}

fn benchmark_match(rules: Rules, window: u64, match_no: u64) -> Result<Game> {
    let seed = match_seed(window, match_no);
    let game = Game::new(rules, seed);
    if game.rules() != rules || game.seed() != seed {
        return Err("benchmark authority does not match the selected rules and seed".into());
    }
    Ok(game)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn named_profiles_reach_the_rendered_snapshots() -> Result<()> {
        assert_eq!(RulesProfile::default().twists(), Twists::STANDARD);
        assert!(RulesProfile::parse("unknown").is_none());
        for (name, twists) in [("standard", Twists::STANDARD), ("classic", Twists(0))] {
            let profile = RulesProfile::parse(name).unwrap();
            assert_eq!(profile.name(), name);
            let rules = Rules {
                twists: profile.twists(),
                bots: 3,
                seats: 3,
                ..Rules::default()
            };
            for (window, match_no, seed) in [(1, 1, 247), (2, 1, 248), (2, 2, 354)] {
                let game = benchmark_match(rules, window, match_no)?;
                let snapshot = game.broadcast_frame(1001).unwrap();
                assert_eq!(game.seed(), seed);
                assert_eq!((snapshot.version, snapshot.twists), (VERSION, twists));
            }
        }
        Ok(())
    }
}
