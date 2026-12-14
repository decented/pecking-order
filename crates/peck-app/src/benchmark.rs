//! Offscreen desktop benchmark of the arena renderer with active authority bots.
use crate::{
    scene::{DEPTH, Scene},
    ui::{GraphicsPreset, Settings},
};
use peck_session::{authority::*, *};
use std::time::{Duration, Instant};

const REMATCH_SEED_STRIDE: u64 = 53;
const HITCH_MS: f64 = 100.;

// Camera passes may have no samples in a short window or with fixed rider views.
fn percentile(sorted: &[f64], fraction: f64) -> f64 {
    let index = (sorted.len().saturating_sub(1) as f64 * fraction).round() as usize;
    sorted.get(index).copied().unwrap_or_default()
}

struct Hitch {
    frame: usize,
    match_no: u64,
    tick: u32,
    time: f64,
    interval_ms: f64,
    cpu_ms: f64,
    gpu_ms: f64,
    work_ms: f64,
    overview: bool,
}

impl Hitch {
    fn report(&self, window: u64) {
        eprintln!(
            "hitch window={window} frame={} time_s={:.3} match={} seed={} tick={} camera={} interval_ms={:.3} cpu_ms={:.3} gpu_ms={:.3} work_ms={:.3}",
            self.frame,
            self.time,
            self.match_no,
            match_seed(window, self.match_no),
            self.tick,
            if self.overview { "overview" } else { "rider" },
            self.interval_ms,
            self.cpu_ms,
            self.gpu_ms,
            self.work_ms,
        );
    }
}

#[derive(Clone, Copy, Default)]
enum RulesProfile {
    #[default]
    Standard,
    Classic,
}

impl RulesProfile {
    fn parse(name: &str) -> Option<Self> {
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

struct Plan {
    seconds: u32,
    warmup: u32,
    rules: Rules,
    profile: RulesProfile,
    output: (u32, u32),
    preset: Option<GraphicsPreset>,
    scale: Option<f32>,
    high_shadows: bool,
    antialias: bool,
    recommended: bool,
    software: bool,
    // None keeps the alternating overview and rider benchmark.
    views: Option<usize>,
}

impl Plan {
    fn parse(args: &[String]) -> Result<Self> {
        use crate::usage;
        let mut options = args.iter().peekable();
        let mut seconds = 600;
        if let Some(value) = options.next_if(|arg| !arg.starts_with("--")) {
            seconds = value
                .parse::<u32>()
                .map_err(|_| usage(format!("Benchmark seconds must be a number, not {value}.")))?
                .clamp(1, 600);
        }
        let mut bots = 8;
        let mut profile = RulesProfile::default();
        let mut map = ArenaId::default();
        let mut output = (1280, 720);
        let mut scale = None;
        let mut high_shadows = false;
        let mut antialias = false;
        let mut recommended = false;
        let mut software = false;
        let mut preset = None;
        let mut views = None;
        let mut warmup = 0;
        while let Some(option) = options.next() {
            match option.as_str() {
                "--views" => {
                    views = Some(
                        options
                            .next()
                            .and_then(|s| s.parse::<usize>().ok())
                            .filter(|n| (1..=4).contains(n))
                            .ok_or_else(|| usage("Choose 1 to 4 rider views for --views."))?,
                    );
                }
                "--warmup" => {
                    warmup = options
                        .next()
                        .and_then(|s| s.parse::<u32>().ok())
                        .filter(|&n| n <= 600)
                        .ok_or_else(|| usage("Choose 0 to 600 seconds for --warmup."))?;
                }
                "--preset" => {
                    preset = Some(match options.next().map(String::as_str) {
                        Some("ultra-low") => GraphicsPreset::UltraLow,
                        Some("low") => GraphicsPreset::Low,
                        Some("medium") => GraphicsPreset::Medium,
                        Some("high") => GraphicsPreset::High,
                        Some("ultra") => GraphicsPreset::Ultra,
                        _ => {
                            return Err(usage(
                                "Choose ultra-low, low, medium, high or ultra for --preset.",
                            ));
                        }
                    });
                }
                "--rules" => {
                    profile = options
                        .next()
                        .and_then(|name| RulesProfile::parse(name))
                        .ok_or_else(|| usage("Choose standard or classic for --rules."))?;
                }
                "--arena" => {
                    let name = options.next().ok_or_else(|| usage("Missing arena name."))?;
                    map = name.parse().map_err(usage)?;
                }
                "--scale" => {
                    let percent = options
                        .next()
                        .ok_or_else(|| usage("Missing render scale."))?
                        .parse::<u8>()
                        .ok()
                        .filter(|p| (40..=100).contains(p))
                        .ok_or_else(|| usage("Choose a render scale from 40 to 100 percent."))?;
                    scale = Some(f32::from(percent) / 100.);
                }
                "--bots" => {
                    bots = options
                        .next()
                        .ok_or_else(|| usage("Missing bot count."))?
                        .parse::<u8>()
                        .map_err(|_| usage("The bot count must be a number from 1 to 16."))?
                        .clamp(1, 16);
                }
                "--high-shadows" => high_shadows = true,
                "--antialias" => antialias = true,
                "--recommended" => recommended = true,
                "--software" => software = true,
                "--1080p" => output = (1920, 1080),
                _ => {
                    return Err(usage(format!(
                        "Unknown benchmark option {option}. See --help."
                    )));
                }
            }
        }
        if views.is_some_and(|count| count > usize::from(bots)) {
            return Err(usage(
                "Each view needs a bot. Raise --bots or reduce --views.",
            ));
        }
        if preset.is_some() && recommended {
            return Err(usage("Choose either --preset or --recommended."));
        }
        let rules = Rules {
            map,
            seats: bots,
            bots,
            twists: profile.twists(),
            ..Rules::default()
        };
        Ok(Self {
            seconds,
            warmup,
            rules,
            profile,
            output,
            preset,
            scale,
            high_shadows,
            antialias,
            recommended,
            software,
            views,
        })
    }

    fn settings(&self, device: wgpu::DeviceType) -> Settings {
        let mut settings = Settings {
            output: if self.output == (1920, 1080) { 2 } else { 1 },
            ..Settings::default()
        };
        if self.recommended {
            GraphicsPreset::recommended(device).apply(&mut settings);
        } else if let Some(preset) = self.preset {
            preset.apply(&mut settings);
        }
        if self.high_shadows {
            settings.shadows = 2;
        }
        if let Some(scale) = self.scale {
            settings.scale = scale;
        }
        settings.antialias |= self.antialias;
        settings.dynamic = false;
        settings
    }
}

pub fn run(args: &[String]) -> Result<()> {
    let plan = Plan::parse(args)?;
    let Plan {
        seconds,
        warmup,
        rules,
        profile,
        output,
        software,
        views,
        ..
    } = plan;
    let players = views.unwrap_or(1);
    let parts = crate::ui::split_parts(players);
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
    let settings = plan.settings(info.device_type);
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
    post.set_viewport(parts[0]);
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
    let cameras = views.map_or_else(
        || "Alternating overview and saddle".to_owned(),
        |n| format!("{n} rider view(s)"),
    );
    let quality = GraphicsPreset::name_of(&settings);
    let label = quality.to_ascii_lowercase().replace(' ', "-");
    println!(
        "benchmark profile={} rules_version={VERSION} twists={} edition={edition} adapter={:?} backend={:?} window_1_seed={} window_2_seed={} rematch_seed_stride={REMATCH_SEED_STRIDE} views={players} cameras={} preset={label} warmup_s={warmup} scale_pct={:.0} arena={:?} bots={bots}",
        profile.name(),
        rules.twists.0,
        info.name,
        info.backend,
        match_seed(1, 1),
        match_seed(2, 1),
        if views.is_some() {
            "riders"
        } else {
            "alternating"
        },
        settings.scale * 100.,
        rules.map,
    );
    println!(
        "{} / {} / {:?} / {}x{} offscreen, {}x{} arena, {quality} at {:.0}%, shadows {}, edge smoothing {}. {bots} bots on {}. {cameras}. HDR RGBA16F arena with a {levels}-level bloom chain on frames with emissive combat light. GPU timing covers the arena, bloom and tonemap resolve.",
        info.name,
        info.driver_info,
        info.backend,
        output.0,
        output.1,
        world.0,
        world.1,
        settings.scale * 100.,
        settings.shadows,
        settings.antialias,
        rules.map.title(),
    );
    println!(
        "window,frames,sim_ticks,matches,peak_simultaneous_blasts,mean_fps,cpu_p50_ms,cpu_p99_ms,gpu_p50_ms,gpu_p99_ms,work_p99_ms,interval_p99_ms,alloc_peak_MiB,reserved_peak_MiB,character_draws_mean,character_triangles_mean,shots_seen,emissive_frames_pct,bloom_frames_pct,arena_p99_ms,bloom_p99_ms,resolve_p99_ms,arena_overview_p99_ms,arena_saddle_p99_ms,interval_p95_ms,interval_max_ms,hitches_over_100ms,views"
    );
    let trace = std::env::var_os("PECK_BENCH_TRACE").is_some();
    // Warm-up uses a different seed and never contributes to either sample.
    for window in u64::from(warmup == 0)..=2 {
        let seconds = if window == 0 { warmup } else { seconds };
        scene.clear_motion_history();
        let mut states: [crate::scene::ViewState; 4] = Default::default();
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
        let mut hitches = Vec::new();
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
        loop {
            let begin = Instant::now();
            let time = begin.duration_since(start).as_secs_f64();
            if !intervals.is_empty() && time >= f64::from(seconds) {
                break;
            }
            let due = (time * 60.).floor() as u64 + 1;
            while ticks < due {
                if game.outcome().is_some() {
                    matches += 1;
                    scene.clear_motion_history();
                    states = Default::default();
                    game = benchmark_match(rules, window, matches)?;
                }
                game.tick(Time::at_tick(u64::from(game.tick_no + 1), HZ)?)?;
                ticks += 1;
            }
            let overview =
                views.is_none() && (time as u32 / (seconds / 2).clamp(1, 60)).is_multiple_of(2);
            let mut frame_views = crate::gpu::Views::default();
            let mut enc = d.create_command_encoder(&Default::default());
            for (index, &part) in parts.iter().enumerate() {
                let id = 1001 + index as u64;
                let frame = if overview {
                    game.broadcast_frame(id)
                } else {
                    game.snapshot(id)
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
                        .map(|r| (matches, r.id, r.last_shot)),
                );
                if frame.own.shot > 0 {
                    shots.insert((matches, frame.id, frame.own.shot));
                }
                let pixels = crate::gpu::view_pixels(world, part)
                    .ok_or("benchmark viewport has no pixels")?;
                let camera = if overview {
                    crate::scene::Camera::Trackside
                } else if frame.own.dead > 0 {
                    crate::scene::Camera::Fallen
                } else {
                    crate::scene::Camera::Rider(None)
                };
                if index != 0 {
                    scene.swap_view(&mut states[index]);
                }
                scene.prepare(
                    &q,
                    Some(&frame),
                    (pixels[2], pixels[3]),
                    time as f32,
                    camera,
                    &settings,
                );
                let last = index + 1 == players;
                let stamps = (index == 0 || last).then_some(wgpu::RenderPassTimestampWrites {
                    query_set: &query,
                    beginning_of_pass_write_index: (index == 0).then_some(0),
                    end_of_pass_write_index: last.then_some(1),
                });
                let (drawn, tris) = frame_views.draw(
                    &scene,
                    &mut enc,
                    post.target().ok_or("missing HDR target")?,
                    &depth,
                    pixels,
                    stamps,
                );
                calls += u64::from(drawn);
                triangles += tris;
                if players > 1 {
                    // Submit before the next camera replaces the shared uniforms,
                    // just like Display::draw_view. One resolve covers all seats.
                    q.submit([enc.finish()]);
                    enc = d.create_command_encoder(&Default::default());
                }
                if index != 0 {
                    scene.swap_view(&mut states[index]);
                }
            }
            emissive += u64::from(frame_views.emissive);
            post.resolve(
                &mut enc,
                &q,
                &color,
                frame_views.emissive,
                Some(wgpu::RenderPassTimestampWrites {
                    query_set: &query,
                    beginning_of_pass_write_index: Some(2),
                    end_of_pass_write_index: Some(3),
                }),
            );
            enc.resolve_query_set(&query, 0..4, &resolved, 0);
            enc.copy_buffer_to_buffer(&resolved, 0, &read, 0, 32);
            q.submit([enc.finish()]);
            let cpu_ms = begin.elapsed().as_secs_f64() * 1000.;
            cpu.push(cpu_ms);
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
            let gpu_ms = ms(0, 3);
            gpu.push(gpu_ms);
            arena.push(ms(0, 1));
            if trace {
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
            let work_ms = begin.elapsed().as_secs_f64() * 1000.;
            work.push(work_ms);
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
            let interval_ms = begin.elapsed().as_secs_f64() * 1000.;
            intervals.push(interval_ms);
            // Defer I/O until the end of the window so slow logging cannot
            // turn one missed frame into a series of them.
            if window != 0 && interval_ms > HITCH_MS {
                hitches.push(Hitch {
                    frame: intervals.len(),
                    match_no: matches,
                    tick: game.tick_no,
                    time,
                    interval_ms,
                    cpu_ms,
                    gpu_ms,
                    work_ms,
                    overview,
                });
            }
        }
        if window == 0 {
            continue;
        }
        let elapsed = start.elapsed().as_secs_f64();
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
        let p99 = |s: &[f64]| percentile(s, 0.99);
        println!(
            "{window},{n},{ticks},{matches},{blast},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.0},{},{:.1},{:.1},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{:.2},{},{players}",
            n as f64 / elapsed,
            percentile(&cpu, 0.5),
            p99(&cpu),
            percentile(&gpu, 0.5),
            p99(&gpu),
            p99(&work),
            p99(&intervals),
            peak as f64 / 1048576.,
            reserved as f64 / 1048576.,
            calls as f64 / n as f64,
            triangles as f64 / n as f64,
            shots.len(),
            emissive as f64 * 100. / n as f64,
            (post.bloomed_frames() - bloomed) as f64 * 100. / n as f64,
            p99(&arena),
            p99(&chain),
            p99(&resolve),
            p99(&by_camera[0]),
            p99(&by_camera[1]),
            percentile(&intervals, 0.95),
            percentile(&intervals, 1.),
            hitches.len(),
        );
        for hitch in hitches {
            hitch.report(window);
        }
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
    fn timing_percentiles_use_each_pass_sample_count() {
        assert_eq!(percentile(&[], 0.99), 0.);
        assert_eq!(percentile(&[2.5], 0.95), 2.5);
        let samples: Vec<_> = (1..=101).map(f64::from).collect();
        assert_eq!(percentile(&samples, 0.5), 51.);
        assert_eq!(percentile(&samples, 0.95), 96.);
        assert_eq!(percentile(&samples, 0.99), 100.);
        assert_eq!(percentile(&samples, 1.), 101.);
    }

    fn plan(args: &str) -> Result<Plan> {
        Plan::parse(
            &args
                .split_whitespace()
                .map(str::to_owned)
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn benchmark_layouts_select_independent_riders_and_real_quality_settings() -> Result<()> {
        let default = plan("")?;
        assert_eq!(
            (default.views, default.seconds, default.warmup),
            (None, 600, 0)
        );
        for (index, (key, expected)) in [
            ("ultra-low", "Ultra low"),
            ("low", "Low"),
            ("medium", "Medium"),
            ("high", "High"),
            ("ultra", "Ultra"),
        ]
        .into_iter()
        .enumerate()
        {
            let count = 1 + index % 4;
            let p = plan(&format!(
                "10 --1080p --preset {key} --views {count} --warmup 3 --bots 4 --arena coop-xl --rules standard"
            ))?;
            let settings = p.settings(wgpu::DeviceType::Cpu);
            assert_eq!(GraphicsPreset::name_of(&settings), expected);
            assert!(!settings.dynamic);
            assert_eq!((p.seconds, p.warmup, p.rules.map), (10, 3, ArenaId::CoopXl));
            assert_eq!(p.views, Some(count));
            let game = benchmark_match(p.rules, 1, 1)?;
            for i in 0..count {
                let id = 1001 + i as u64;
                let view = game.snapshot(id).unwrap();
                assert_eq!((view.id, view.twists), (id, Twists::STANDARD));
            }
        }
        let custom =
            plan("--scale 67 --high-shadows --antialias --views 2 --preset low --rules classic")?;
        let settings = custom.settings(wgpu::DeviceType::Cpu);
        assert_eq!(
            (settings.scale, settings.shadows, settings.antialias),
            (0.67, 2, true)
        );
        assert_eq!(custom.rules.twists, Twists(0));
        for bad in [
            "--warmup",
            "--warmup 601",
            "--views 0",
            "--views 5",
            "--views 3 --bots 2",
            "--views",
            "--preset nope",
            "--preset ultra --recommended",
        ] {
            assert!(plan(bad).is_err(), "{bad}");
        }
        Ok(())
    }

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
