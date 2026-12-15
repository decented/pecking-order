use crate::scene::{CREST, DEPTH, Scene};
use egui_wgpu::{Renderer, ScreenDescriptor};
use peck_session::{Result, Snapshot};
use std::{
    sync::{Arc, mpsc},
    time::Instant,
};
use winit::{
    dpi::{LogicalSize, PhysicalSize},
    window::Window,
};

pub const DEFAULT_WINDOW_SIZE: LogicalSize<f64> = LogicalSize::new(1200., 720.);
/// Small allocator blocks. The default reserves 128 to 256 MiB blocks, so a few MiB over a
/// block boundary doubled the reservation; on an iGPU that memory is taken from system RAM.
pub const MEMORY: wgpu::MemoryHints = wgpu::MemoryHints::MemoryUsage;
#[derive(Default)]
pub(super) struct Views {
    drawn: bool,
    pub(super) emissive: bool,
}

impl Views {
    fn record(&mut self, emissive: bool) {
        self.drawn = true;
        self.emissive |= emissive;
    }

    /// Both live split screen and the offscreen benchmark use the same clears,
    /// depth buffer, scissors and per-frame glow decision.
    pub(super) fn draw(
        &mut self,
        scene: &Scene,
        enc: &mut wgpu::CommandEncoder,
        world: &wgpu::TextureView,
        depth: &wgpu::TextureView,
        [x, y, w, h]: [u32; 4],
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> (u32, u64) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("arena view"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: world,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: if !self.drawn {
                        wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.67,
                            g: 0.79,
                            b: 0.79,
                            a: 1.,
                        })
                    } else {
                        wgpu::LoadOp::Load
                    },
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
            timestamp_writes,
            ..Default::default()
        });
        pass.set_viewport(x as f32, y as f32, w as f32, h as f32, 0., 1.);
        pass.set_scissor_rect(x, y, w, h);
        let counts = scene.draw(&mut pass);
        self.record(scene.emissive());
        counts
    }
}

/// Round the shared edges once. On odd render sizes the right or lower
/// half has one pixel less and its projection must use that smaller size.
pub(super) fn view_pixels((width, height): (u32, u32), [x, y, w, h]: [f32; 4]) -> Option<[u32; 4]> {
    let edge = |part: f32, span: u32| ((part * span as f32).round() as u32).min(span);
    let (left, top) = (edge(x, width), edge(y, height));
    let (right, bottom) = (edge(x + w, width), edge(y + h, height));
    if left >= right || top >= bottom {
        return None;
    }
    Some([left, top, right - left, bottom - top])
}

#[test]
fn split_cameras_share_odd_edges_and_skip_empty_views() {
    for size in [(1, 1), (1, 5), (13, 1), (13, 9), (853, 479), (1280, 720)] {
        for players in 1..=4 {
            let mut covered = vec![false; (size.0 * size.1) as usize];
            for part in crate::ui::split_parts(players) {
                let Some([x, y, w, h]) = view_pixels(size, part) else {
                    continue;
                };
                assert!(w > 0 && h > 0 && x + w <= size.0 && y + h <= size.1);
                for row in y..y + h {
                    for col in x..x + w {
                        assert!(!std::mem::replace(
                            &mut covered[(row * size.0 + col) as usize],
                            true
                        ));
                    }
                }
            }
            let vacant = if players == 3 {
                (size.0 / 2) * (size.1 / 2)
            } else {
                0
            };
            assert_eq!(covered.iter().filter(|p| !**p).count(), vacant as usize);
        }
    }
}

#[test]
fn every_view_can_light_the_frame_and_the_next_frame_starts_clean() {
    for n in 2..=4 {
        for bright in 0..n {
            let mut views = Views::default();
            for i in 0..n {
                views.record(i == bright);
            }
            assert!(std::mem::take(&mut views).emissive);
            assert!(!views.drawn && !views.emissive);
        }
    }
}

pub struct Display {
    pub window: Arc<Window>,
    instance: wgpu::Instance,
    surface: wgpu::Surface<'static>,
    d: wgpu::Device,
    q: wgpu::Queue,
    cfg: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    /// HDR world target, bloom chain and tonemapped resolve into the surface.
    post: crate::composite::bloom::Post,
    output: u8,
    /// The display mode last applied: fullscreen, and on which monitor.
    display_mode: (bool, Option<String>),
    /// The monitors' names and when they were last asked for.
    monitors: (Vec<String>, Option<Instant>),
    render_size: (u32, u32),
    last_world_present: Option<Instant>,
    frame_interval: f32,
    scale: f32,
    tune_frames: u16,
    elapsed: f32,
    /// Texture detail level and anisotropy of the arena asked for, and of the one loaded.
    requested_texture: Option<(u8, u16)>,
    loaded_texture: Option<(u8, u16)>,
    scene_load: Option<mpsc::Receiver<Result<Scene>>>,
    pub scene: Option<Scene>,
    eg: Renderer,
    pub state: egui_winit::State,
    /// Save the next drawn frame here (photo mode).
    pub photo_to: Option<std::path::PathBuf>,
    /// How the last photo went, for the status line.
    pub photo_saved: Option<std::result::Result<std::path::PathBuf, String>>,
    /// The surface can be copied from, so photos are possible.
    photo_ready: bool,
    /// Grab the next world image (before the HUD), scaled to this width.
    pub grab_world: Option<u32>,
    /// The last grabbed world image.
    pub grabbed: Option<std::result::Result<image::RgbaImage, String>>,
    pub ctx: egui::Context,
    pub crest: egui::TextureHandle,
    pub portraits: egui::TextureHandle,
    pub plans: [egui::TextureHandle; crate::ui::PLANS],
    pub menu_art: egui::TextureHandle,
    pub recommended_graphics: crate::ui::GraphicsPreset,
    /// The refresh rate of the monitor the window is on, when known.
    pub refresh_millihertz: Option<u32>,
    /// The part of the window the next prepared view fills: x, y, width,
    /// height as fractions. The whole window unless split-screen is on.
    pub viewport: [f32; 4],
    /// World views already drawn this frame by `draw_view`.
    views: Views,
    pub split_active: bool,
}
pub(crate) fn depth(d: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
    d.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d {
            width: w,
            height: h,
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
    .create_view(&Default::default())
}
fn tuned_scale(scale: f32, frames_per_second: f32, target: f32) -> f32 {
    if frames_per_second < target * 0.92 {
        scale - 0.075
    } else if frames_per_second >= target * 0.98 {
        scale + 0.025
    } else {
        scale
    }
}
fn achievable_rate(target: u16, cap: u16, refresh_millihertz: Option<u32>) -> f32 {
    let requested = f32::from(target.min(cap.clamp(30, 240))).max(1.);
    refresh_millihertz
        .filter(|v| *v > 0)
        .map_or(requested, |v| requested.min(v as f32 / 1000.))
}

/// Instead of a silent panic or a freeze, a lost device (a driver reset, a
/// GPU switch) or an error nothing caught becomes a crash report and a
/// Restart or Quit choice, on the next pass of the event loop.
pub fn watch_device(device: &wgpu::Device) {
    device.set_device_lost_callback(|reason, message| {
        // Destroyed is the game itself letting the device go.
        if reason != wgpu::DeviceLostReason::Destroyed {
            crate::crash::gpu_fault(format!("The graphics device was lost: {message}"));
        }
    });
    device.on_uncaptured_error(Arc::new(|error| {
        crate::crash::gpu_fault(format!("Graphics error: {error}"));
    }));
}

pub fn fit_window(requested: PhysicalSize<u32>, monitor: PhysicalSize<u32>) -> PhysicalSize<u32> {
    let width = monitor.width.saturating_sub(40).max(1);
    let height = monitor.height.saturating_sub(72).max(1);
    let scale = (f64::from(width) / f64::from(requested.width.max(1)))
        .min(f64::from(height) / f64::from(requested.height.max(1)))
        .min(1.);
    PhysicalSize::new(
        (f64::from(requested.width) * scale).floor().max(1.) as u32,
        (f64::from(requested.height) * scale).floor().max(1.) as u32,
    )
}
/// The monitor called `name`, among `names`: its place in the list.
pub fn monitor_index(names: &[String], name: Option<&str>) -> Option<usize> {
    name.and_then(|name| names.iter().position(|n| n == name))
}

/// Where a window of `window` size sits centred on a monitor at `at` of
/// `size`, kept on it when larger.
pub fn centred_on(
    at: winit::dpi::PhysicalPosition<i32>,
    size: PhysicalSize<u32>,
    window: PhysicalSize<u32>,
) -> winit::dpi::PhysicalPosition<i32> {
    let half = |monitor: u32, window: u32| ((i64::from(monitor) - i64::from(window)) / 2).max(0);
    winit::dpi::PhysicalPosition::new(
        (i64::from(at.x) + half(size.width, window.width)) as i32,
        (i64::from(at.y) + half(size.height, window.height)) as i32,
    )
}

/// The monitor named `name` among those `monitors` offers.
pub fn find_monitor(
    monitors: impl Iterator<Item = winit::monitor::MonitorHandle>,
    name: Option<&str>,
) -> Option<winit::monitor::MonitorHandle> {
    let name = name?;
    monitors
        .into_iter()
        .find(|m| m.name().as_deref() == Some(name))
}

impl Display {
    /// The monitors by name, and the one the window is on, refreshed at
    /// most every two seconds (the Graphics tab's Monitor row).
    pub fn monitors(&mut self) -> (Vec<String>, Option<usize>) {
        let stale = self
            .monitors
            .1
            .is_none_or(|at| at.elapsed().as_secs_f32() > 2.);
        if stale {
            self.monitors = (
                self.window
                    .available_monitors()
                    .enumerate()
                    .map(|(i, m)| m.name().unwrap_or_else(|| format!("Monitor {}", i + 1)))
                    .collect(),
                Some(Instant::now()),
            );
        }
        let current = self
            .window
            .current_monitor()
            .and_then(|m| m.name())
            .and_then(|name| monitor_index(&self.monitors.0, Some(&name)));
        (self.monitors.0.clone(), current)
    }
    /// Put the window in the display mode the settings ask for, when they
    /// changed since it was last applied: borderless fullscreen or a window,
    /// on the chosen monitor (or where it is).
    pub fn apply_display_mode(&mut self, fullscreen: bool, monitor: Option<&str>) {
        if self.display_mode.0 == fullscreen && self.display_mode.1.as_deref() == monitor {
            return;
        }
        self.set_display_mode(fullscreen, monitor);
    }
    /// [`Display::apply_display_mode`] now, whatever was applied before
    /// (F11 and the fullscreen button, which follow the window's own state).
    pub fn set_display_mode(&mut self, fullscreen: bool, monitor: Option<&str>) {
        self.display_mode = (fullscreen, monitor.map(str::to_owned));
        let target = find_monitor(self.window.available_monitors(), monitor);
        if fullscreen {
            let on = target.or_else(|| self.window.current_monitor());
            self.window
                .set_fullscreen(Some(winit::window::Fullscreen::Borderless(on)));
        } else {
            if self.window.fullscreen().is_some() {
                self.window.set_fullscreen(None);
            }
            let elsewhere =
                target.filter(|t| self.window.current_monitor().and_then(|m| m.name()) != t.name());
            if let Some(t) = elsewhere {
                self.window.set_outer_position(centred_on(
                    t.position(),
                    t.size(),
                    self.window.outer_size(),
                ));
            }
        }
    }
    pub fn new(window: Arc<Window>, settings: &mut crate::ui::Settings) -> Result<Self> {
        let ins = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = ins.create_surface(window.clone())?;
        let size = window.inner_size();
        let adapter = pollster::block_on(ins.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        use crate::ui::GraphicsPreset;
        let recommended_graphics = GraphicsPreset::recommended(adapter.get_info().device_type);
        if settings.hardware_preset {
            recommended_graphics.apply(settings);
            settings.hardware_preset = false;
        }
        crate::crash::set_adapter(&adapter.get_info());
        let refresh_millihertz = window
            .current_monitor()
            .and_then(|screen| screen.refresh_rate_millihertz());
        settings.match_display(refresh_millihertz);
        let (d, q) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            memory_hints: MEMORY,
            ..Default::default()
        }))?;
        watch_device(&d);
        let mut cfg = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("missing surface config")?;
        let photo_ready = surface
            .get_capabilities(&adapter)
            .usages
            .contains(wgpu::TextureUsages::COPY_SRC);
        if photo_ready {
            cfg.usage |= wgpu::TextureUsages::COPY_SRC;
        }
        if let Some(f) = surface
            .get_capabilities(&adapter)
            .formats
            .into_iter()
            .find(|f| !f.is_srgb())
        {
            cfg.format = f;
        }
        surface.configure(&d, &cfg);
        let depth = depth(&d, cfg.width, cfg.height);
        let post = crate::composite::bloom::Post::new(&d, &q, cfg.format);
        let render_size = (cfg.width, cfg.height);
        let ctx = egui::Context::default();
        let mut fonts = egui::FontDefinitions::default();
        fonts.font_data.insert(
            "barlow".into(),
            Arc::new(egui::FontData::from_static(include_bytes!(
                "../../../assets/fonts/BarlowCondensed-ExtraBoldItalic.ttf"
            ))),
        );
        fonts.families.insert(
            egui::FontFamily::Name("Display".into()),
            vec!["barlow".into()],
        );
        ctx.set_fonts(fonts);
        let state = egui_winit::State::new(
            ctx.clone(),
            egui::ViewportId::ROOT,
            &*window,
            Some(window.scale_factor() as f32),
            None,
            None,
        );
        let im = image::load_from_memory(CREST)?.to_rgba8();
        let mut icon = image::RgbaImage::new(64, 64);
        let height = (60 * im.height() / im.width()).clamp(1, 60);
        let badge = image::imageops::thumbnail(&im, 60, height);
        image::imageops::overlay(&mut icon, &badge, 2, i64::from((64 - height) / 2));
        let icon = winit::window::Icon::from_rgba(icon.into_raw(), 64, 64).ok();
        #[cfg(windows)]
        winit::platform::windows::WindowExtWindows::set_taskbar_icon(&*window, icon.clone());
        window.set_window_icon(icon);
        let crest = ctx.load_texture(
            "Crest",
            egui::ColorImage::from_rgba_unmultiplied(
                [im.width() as usize, im.height() as usize],
                im.as_raw(),
            ),
            Default::default(),
        );
        let art = image::load_from_memory(include_bytes!("../../../assets/runtime/coop-menu.png"))?
            .to_rgba8();
        let menu_art = ctx.load_texture(
            "Coop match still",
            egui::ColorImage::from_rgba_unmultiplied(
                [art.width() as usize, art.height() as usize],
                art.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        );
        let atlas = image::load_from_memory(include_bytes!(env!("PECK_PORTRAITS")))?.to_rgba8();
        let portraits = ctx.load_texture(
            "Council portraits",
            egui::ColorImage::from_rgba_unmultiplied(
                [atlas.width() as usize, atlas.height() as usize],
                &atlas,
            ),
            egui::TextureOptions::LINEAR,
        );
        let mut plans = Vec::new();
        let baked: [(&str, &[u8]); crate::ui::PLANS] = [
            (
                "Coop",
                include_bytes!(concat!(env!("OUT_DIR"), "/course-plan.png")).as_slice(),
            ),
            (
                "Gorge",
                include_bytes!(concat!(env!("OUT_DIR"), "/red-gorge-plan.png")).as_slice(),
            ),
            (
                "Thornwatch",
                include_bytes!(concat!(env!("OUT_DIR"), "/thornwatch-plan.png")).as_slice(),
            ),
            (
                "Clover",
                include_bytes!(concat!(env!("OUT_DIR"), "/clover-plan.png")).as_slice(),
            ),
            (
                "Serpent",
                include_bytes!(concat!(env!("OUT_DIR"), "/serpent-plan.png")).as_slice(),
            ),
            (
                "Quarry",
                include_bytes!(concat!(env!("OUT_DIR"), "/quarry-plan.png")).as_slice(),
            ),
            (
                "Polder",
                include_bytes!(concat!(env!("OUT_DIR"), "/polder-plan.png")).as_slice(),
            ),
            (
                "Cinder",
                include_bytes!(concat!(env!("OUT_DIR"), "/cinder-plan.png")).as_slice(),
            ),
            (
                "CoopOval",
                include_bytes!(concat!(env!("OUT_DIR"), "/coop-oval-plan.png")).as_slice(),
            ),
            (
                "Glacier",
                include_bytes!(concat!(env!("OUT_DIR"), "/glacier-plan.png")).as_slice(),
            ),
            (
                "Flyover",
                include_bytes!(concat!(env!("OUT_DIR"), "/flyover-plan.png")).as_slice(),
            ),
            (
                "Mesa",
                include_bytes!(concat!(env!("OUT_DIR"), "/mesa-plan.png")).as_slice(),
            ),
        ];
        for (name, bytes) in baked {
            let im = image::load_from_memory(bytes)?.to_rgba8();
            plans.push(ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied([280, 444], &im),
                egui::TextureOptions::LINEAR,
            ));
        }
        let eg = Renderer::new(&d, cfg.format, Default::default());
        Ok(Self {
            photo_to: None,
            photo_saved: None,
            photo_ready,
            grab_world: None,
            grabbed: None,
            window,
            instance: ins,
            surface,
            d,
            q,
            cfg,
            depth,
            post,
            output: 0,
            display_mode: (settings.fullscreen, settings.monitor.clone()),
            monitors: (Vec::new(), None),
            render_size,
            last_world_present: None,
            frame_interval: 0.,
            scale: settings.scale.clamp(0.4, 1.),
            tune_frames: 0,
            elapsed: 0.,
            requested_texture: None,
            loaded_texture: None,
            scene_load: None,
            scene: None,
            eg,
            state,
            ctx,
            crest,
            menu_art,
            portraits,
            plans: plans.try_into().ok().expect("a handle for each plan"),
            recommended_graphics,
            refresh_millihertz,
            viewport: [0., 0., 1., 1.],
            views: Views::default(),
            split_active: false,
        })
    }
    /// Look again at the monitor the window is on (after a move or resize).
    pub fn check_monitor(&mut self) {
        self.refresh_millihertz = self
            .window
            .current_monitor()
            .and_then(|screen| screen.refresh_rate_millihertz());
    }
    /// The frame limit that matches the window's monitor.
    pub fn display_cap(&self) -> u16 {
        crate::ui::display_cap(self.refresh_millihertz)
    }
    /// The monitor's refresh rate in whole hertz, when known.
    pub fn refresh_hz(&self) -> Option<u16> {
        self.refresh_millihertz
            .filter(|&v| v > 0)
            .map(|v| (v.saturating_add(500) / 1000).min(u32::from(u16::MAX)) as u16)
    }
    pub fn load_scene(&mut self, texture: u8, anisotropy: u16) -> Result<()> {
        let texture = (texture.min(2), anisotropy);
        if let Some(load) = &self.scene_load {
            let result = match load.try_recv() {
                Ok(result) => result,
                Err(mpsc::TryRecvError::Empty) => return Ok(()),
                Err(mpsc::TryRecvError::Disconnected) => Err("Arena loader stopped".into()),
            };
            self.scene_load = None;
            if self.requested_texture == Some(texture) {
                self.scene = Some(result?);
                self.loaded_texture = Some(texture);
            } else {
                self.requested_texture = None;
            }
        }
        if self.loaded_texture == Some(texture) {
            self.requested_texture = Some(texture);
        } else if self.requested_texture != Some(texture) {
            self.requested_texture = Some(texture);
            let (send, receive) = mpsc::channel();
            let device = self.d.clone();
            let queue = self.q.clone();
            let format = crate::composite::bloom::HDR;
            std::thread::Builder::new()
                .name("arena-loader".into())
                .spawn(move || {
                    let result = Scene::with_anisotropy(
                        &device,
                        &queue,
                        format,
                        [256, 512, 1024][usize::from(texture.0)],
                        texture.1,
                    );
                    let _ = send.send(result.map_err(Into::into));
                })?;
            self.scene_load = Some(receive);
        }
        Ok(())
    }
    pub fn retry_scene(&mut self) {
        if self.scene.is_none() && self.scene_load.is_none() {
            self.requested_texture = None;
        }
    }
    pub fn textures_loading(&self) -> bool {
        self.scene_load.is_some()
    }
    pub fn resize(&mut self, w: u32, h: u32) {
        if w == 0 || h == 0 {
            return;
        }
        self.cfg.width = w;
        self.cfg.height = h;
        self.surface.configure(&self.d, &self.cfg);
        self.render_size = (0, 0);
    }
    pub fn apply_window_size(&mut self, output: u8) {
        if self.window.fullscreen().is_some() || self.output == output {
            return;
        }
        self.output = output;
        let requested = match output {
            1 => PhysicalSize::new(1280, 720),
            2 => PhysicalSize::new(1920, 1080),
            _ => DEFAULT_WINDOW_SIZE.to_physical(self.window.scale_factor()),
        };
        let fitted = self
            .window
            .current_monitor()
            .map_or(requested, |monitor| fit_window(requested, monitor.size()));
        let _ = self.window.request_inner_size(fitted);
    }
    pub fn prepare(
        &mut self,
        f: Option<&Snapshot>,
        clock: f32,
        settings: &crate::ui::Settings,
        camera: crate::scene::Camera,
        frame_time: Option<f32>,
    ) {
        if settings.dynamic {
            if let Some(dt) = frame_time {
                self.tune_frames += 1;
                self.elapsed += dt;
                if self.tune_frames >= 45 {
                    let fps = f32::from(self.tune_frames) / self.elapsed.max(0.001);
                    let refresh = self
                        .window
                        .current_monitor()
                        .and_then(|screen| screen.refresh_rate_millihertz());
                    let target = achievable_rate(settings.target, settings.cap, refresh);
                    self.scale = tuned_scale(self.scale, fps, target);
                    self.tune_frames = 0;
                    self.elapsed = 0.;
                }
            } else {
                self.tune_frames = 0;
                self.elapsed = 0.;
            }
            self.scale = self.scale.clamp(settings.minimum.clamp(0.4, 1.), 1.);
        } else {
            self.tune_frames = 0;
            self.elapsed = 0.;
            self.scale = settings.scale.clamp(0.4, 1.);
        }
        let size = (
            (self.cfg.width as f32 * self.scale).round().max(1.) as u32,
            (self.cfg.height as f32 * self.scale).round().max(1.) as u32,
        );
        if self.render_size != size {
            self.render_size = size;
            self.depth = depth(&self.d, size.0, size.1);
        }
        self.post.set_viewport(self.viewport);
        self.post.configure(&self.d, &self.q, size, settings);
        self.prepare_view(f, clock, settings, camera);
    }

    /// Prepare the scene for the current `viewport` alone, after `prepare`
    /// has sized the frame. Split-screen calls it once per extra player.
    pub fn prepare_view(
        &mut self,
        f: Option<&Snapshot>,
        clock: f32,
        settings: &crate::ui::Settings,
        camera: crate::scene::Camera,
    ) {
        let size =
            view_pixels(self.render_size, self.viewport).map_or((1, 1), |[_, _, w, h]| (w, h));
        if let Some(scene) = &mut self.scene {
            scene.prepare(&self.q, f, size, clock, camera, settings);
        }
    }

    /// Draw the prepared scene into its viewport now, so the next
    /// `prepare_view` can reuse the scene's buffers. The first view of a
    /// frame clears the world image; `draw` then skips its own world pass.
    pub fn draw_view(&mut self) {
        let (Some(scene), Some(world)) = (self.scene.as_ref(), self.post.target()) else {
            return;
        };
        let Some(pixels) = view_pixels(self.render_size, self.viewport) else {
            return;
        };
        let mut enc = self.d.create_command_encoder(&Default::default());
        self.views
            .draw(scene, &mut enc, world, &self.depth, pixels, None);
        self.q.submit([enc.finish()]);
    }
    pub fn draw(&mut self, output: egui::FullOutput, draw_world: bool) {
        let views = std::mem::take(&mut self.views);
        self.state
            .handle_platform_output(&self.window, output.platform_output);
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        for (id, delta) in &output.textures_delta.set {
            self.eg.update_texture(&self.d, &self.q, *id, delta);
        }
        let (frame, suboptimal) = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t) => (Some(t), false),
            wgpu::CurrentSurfaceTexture::Suboptimal(t) => (Some(t), true),
            wgpu::CurrentSurfaceTexture::Outdated => {
                let size = self.window.inner_size();
                self.resize(size.width, size.height);
                (None, false)
            }
            wgpu::CurrentSurfaceTexture::Lost => {
                if let Ok(surface) = self.instance.create_surface(self.window.clone()) {
                    self.surface = surface;
                    let size = self.window.inner_size();
                    self.resize(size.width, size.height);
                }
                (None, false)
            }
            _ => (None, false),
        };
        let Some(frame) = frame else {
            for id in &output.textures_delta.free {
                self.eg.free_texture(id);
            }
            return;
        };
        let target = frame.texture.create_view(&Default::default());
        let mut enc = self.d.create_command_encoder(&Default::default());
        let screen = ScreenDescriptor {
            size_in_pixels: [self.cfg.width, self.cfg.height],
            pixels_per_point: output.pixels_per_point,
        };
        let extra = self
            .eg
            .update_buffers(&self.d, &self.q, &mut enc, &jobs, &screen);
        let attachment = |view, load| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        if let Some(scene) = self.scene.as_ref().filter(|_| draw_world)
            && let Some(world) = self.post.target()
        {
            if !views.drawn {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("arena"),
                    color_attachments: &[attachment(
                        world,
                        wgpu::LoadOp::Clear(wgpu::Color {
                            r: 0.67,
                            g: 0.79,
                            b: 0.79,
                            a: 1.,
                        }),
                    )],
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
                scene.draw(&mut pass);
            }
            self.post.resolve(
                &mut enc,
                &self.q,
                &target,
                views.emissive || (!views.drawn && scene.emissive()),
                None,
            );
        }
        // A clip frame is the world alone: copy it before the HUD goes on.
        let grab = self.grab_world.take().map(|width| {
            if self.photo_ready && draw_world {
                Ok((width, self.copy_out(&mut enc, &frame.texture)))
            } else {
                Err("This display can't be captured.".to_owned())
            }
        });
        {
            let pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("HUD"),
                color_attachments: &[attachment(
                    &target,
                    if draw_world {
                        wgpu::LoadOp::Load
                    } else {
                        wgpu::LoadOp::Clear(wgpu::Color::BLACK)
                    },
                )],
                ..Default::default()
            });
            self.eg.render(&mut pass.forget_lifetime(), &jobs, &screen);
        }
        let photo = self.photo_to.take().map(|path| {
            if !self.photo_ready || !draw_world {
                return Err((path, "This display can't be captured.".to_owned()));
            }
            Ok((path, self.copy_out(&mut enc, &frame.texture)))
        });
        self.q.submit(extra.into_iter().chain([enc.finish()]));
        let size = (self.cfg.width, self.cfg.height);
        match grab {
            Some(Ok((width, (buffer, row)))) => {
                self.grabbed = Some(self.read_back(buffer, row, size).map(|image| {
                    let height = (size.1 * width / size.0.max(1)).max(1) & !1;
                    image::imageops::resize(
                        &image,
                        width,
                        height,
                        image::imageops::FilterType::Triangle,
                    )
                }));
            }
            Some(Err(error)) => self.grabbed = Some(Err(error)),
            None => {}
        }
        match photo {
            Some(Ok((path, (buffer, row)))) => {
                let size = (self.cfg.width, self.cfg.height);
                self.photo_saved = Some(self.save_photo(path, buffer, row, size));
            }
            Some(Err((_, error))) => self.photo_saved = Some(Err(error)),
            None => {}
        }
        frame.present();
        if draw_world {
            let now = Instant::now();
            if let Some(last) = self.last_world_present.replace(now) {
                let interval = now.duration_since(last).as_secs_f32();
                if interval > 0.45 {
                    self.frame_interval = 0.;
                } else if self.frame_interval == 0. {
                    self.frame_interval = interval;
                } else {
                    self.frame_interval += (interval - self.frame_interval) * 0.10;
                }
            }
        } else {
            self.last_world_present = None;
            self.frame_interval = 0.;
        }
        if suboptimal {
            let size = self.window.inner_size();
            self.resize(size.width, size.height);
        }
        for id in &output.textures_delta.free {
            self.eg.free_texture(id);
        }
    }

    /// Queue a copy of the drawn frame into a readable buffer. Returns the
    /// buffer and its padded row length.
    fn copy_out(
        &self,
        enc: &mut wgpu::CommandEncoder,
        texture: &wgpu::Texture,
    ) -> (wgpu::Buffer, u32) {
        let (w, h) = (self.cfg.width, self.cfg.height);
        let row = (w * 4).div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT;
        let buffer = self.d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("photo"),
            size: u64::from(row) * u64::from(h),
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        enc.copy_texture_to_buffer(
            texture.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(row),
                    rows_per_image: Some(h),
                },
            },
            texture.size(),
        );
        (buffer, row)
    }
    /// Read the copied frame back and write it as a PNG.
    fn save_photo(
        &self,
        path: std::path::PathBuf,
        buffer: wgpu::Buffer,
        row: u32,
        size: (u32, u32),
    ) -> std::result::Result<std::path::PathBuf, String> {
        let image = self.read_back(buffer, row, size)?;
        if let Some(folder) = path.parent() {
            std::fs::create_dir_all(folder).map_err(|e| e.to_string())?;
        }
        image.save(&path).map_err(|e| e.to_string())?;
        Ok(path)
    }
    /// Wait for a copied frame and unpack it as an opaque RGBA image.
    fn read_back(
        &self,
        buffer: wgpu::Buffer,
        row: u32,
        (w, h): (u32, u32),
    ) -> std::result::Result<image::RgbaImage, String> {
        let (tx, rx) = mpsc::channel();
        buffer
            .slice(..)
            .map_async(wgpu::MapMode::Read, move |result| {
                let _ = tx.send(result);
            });
        self.d
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|e| e.to_string())?;
        rx.recv()
            .map_err(|e| e.to_string())?
            .map_err(|e| e.to_string())?;
        let bgra = matches!(
            self.cfg.format,
            wgpu::TextureFormat::Bgra8Unorm | wgpu::TextureFormat::Bgra8UnormSrgb
        );
        let mut pixels = Vec::with_capacity((w * h * 4) as usize);
        {
            let data = buffer.slice(..).get_mapped_range();
            for line in data.chunks(row as usize).take(h as usize) {
                pixels.extend_from_slice(&line[..(w * 4) as usize]);
            }
        }
        buffer.unmap();
        for px in pixels.chunks_exact_mut(4) {
            if bgra {
                px.swap(0, 2);
            }
            px[3] = 255;
        }
        image::RgbaImage::from_raw(w, h, pixels).ok_or_else(|| "bad frame size".to_owned())
    }
    pub fn render_status(&self) -> String {
        let (width, height) = self.render_size;
        if self.frame_interval > 0. {
            format!(
                "{:.0} fps   ·   {width} × {height} arena",
                self.frame_interval.recip()
            )
        } else {
            format!("{width} × {height} arena")
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Round 17: the chosen monitor is found by name, a window opens
    /// centred on it, and the choice survives a save.
    #[test]
    fn the_display_mode_finds_and_centres_on_the_chosen_monitor() {
        let names = ["DP-1".to_owned(), "HDMI-A-1".to_owned()];
        assert_eq!(monitor_index(&names, Some("HDMI-A-1")), Some(1));
        assert_eq!(monitor_index(&names, Some("gone")), None);
        assert_eq!(monitor_index(&names, None), None);
        let at = winit::dpi::PhysicalPosition::new(1920, 0);
        let centred = centred_on(
            at,
            PhysicalSize::new(2560, 1440),
            PhysicalSize::new(1200, 720),
        );
        assert_eq!((centred.x, centred.y), (1920 + 680, 360));
        // A window larger than the monitor stays on it, from its corner.
        let big = centred_on(
            at,
            PhysicalSize::new(800, 600),
            PhysicalSize::new(1200, 720),
        );
        assert_eq!((big.x, big.y), (1920, 0));
        let mut settings = crate::ui::Settings {
            fullscreen: true,
            ..Default::default()
        };
        settings.monitor = Some("HDMI-A-1".into());
        let saved = serde_json::to_string(&settings).unwrap();
        let read: crate::ui::Settings = serde_json::from_str(&saved).unwrap();
        assert!(read.fullscreen);
        assert_eq!(read.monitor.as_deref(), Some("HDMI-A-1"));
        // No choice: nothing written, so older builds read the same file.
        let plain = serde_json::to_string(&crate::ui::Settings::default()).unwrap();
        assert!(!plain.contains("\"monitor\""));
    }

    /// An error nothing caught reaches the crash net instead of panicking,
    /// and dropping the device is not a fault.
    #[test]
    #[ignore = "requires a GPU"]
    fn an_uncaught_graphics_error_is_a_fault_not_a_panic() -> Result<()> {
        let ins = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let adapter = pollster::block_on(ins.request_adapter(&Default::default()))?;
        let (device, _queue) = pollster::block_on(adapter.request_device(&Default::default()))?;
        watch_device(&device);
        let _ = crate::crash::take_gpu_fault();
        // MAP_READ may not go with STORAGE: a validation error.
        let _ = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("invalid"),
            size: 16,
            usage: wgpu::BufferUsages::MAP_READ | wgpu::BufferUsages::STORAGE,
            mapped_at_creation: false,
        });
        let fault = crate::crash::take_gpu_fault().ok_or("no fault")?;
        assert!(fault.starts_with("Graphics error:"), "{fault}");
        drop(device);
        assert_eq!(crate::crash::take_gpu_fault(), None);
        Ok(())
    }

    #[test]
    fn window_presets_fit_the_monitor_and_keep_their_aspect() {
        let requested = PhysicalSize::new(1920, 1080);
        assert_eq!(
            fit_window(requested, PhysicalSize::new(2560, 1440)),
            requested
        );
        let fitted = fit_window(requested, PhysicalSize::new(1280, 800));
        assert!(fitted.width < 1280 && fitted.height < 800);
        assert!((f64::from(fitted.width) / f64::from(fitted.height) - 16. / 9.).abs() < 0.01);
    }

    #[test]
    fn render_resolution_tracks_the_achievable_frame_budget() {
        let capped = achievable_rate(60, 30, Some(144000));
        let display = achievable_rate(120, 144, Some(59940));
        assert_eq!(capped, 30.);
        assert!((display - 59.94).abs() < 0.001);
        assert_eq!(achievable_rate(90, 144, None), 90.);
        assert!(tuned_scale(0.8, 30., capped) > 0.8);
        assert!(tuned_scale(0.8, 51., display) < 0.8);
        assert_eq!(tuned_scale(0.8, 57., display), 0.8);
    }
}
