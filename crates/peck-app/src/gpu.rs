use crate::scene::{CREST, DEPTH, Scene};
use egui_wgpu::{Renderer, ScreenDescriptor};
use peck_session::{Result, Snapshot};
use std::sync::Arc;
use winit::window::Window;
pub struct Display {
    pub window: Arc<Window>,
    surface: wgpu::Surface<'static>,
    d: wgpu::Device,
    q: wgpu::Queue,
    cfg: wgpu::SurfaceConfiguration,
    depth: wgpu::TextureView,
    bloom: crate::bloom::Bloom,
    bloom_source: Option<wgpu::BindGroup>,
    output: u8,
    scaled: Option<wgpu::TextureView>,
    render_size: (u32, u32),
    scale: f32,
    tune_frames: u16,
    elapsed: f32,
    texture: u8,
    blitter: wgpu::util::TextureBlitter,
    pub scene: Scene,
    eg: Renderer,
    pub state: egui_winit::State,
    pub ctx: egui::Context,
    pub crest: egui::TextureHandle,
    pub portraits: egui::TextureHandle,
    pub plans: [egui::TextureHandle; 3],
    pub poster: egui::TextureHandle,
}
fn depth(d: &wgpu::Device, w: u32, h: u32) -> wgpu::TextureView {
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
impl Display {
    pub fn new(window: Arc<Window>, settings: &mut crate::ui::Settings) -> Result<Self> {
        let ins = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
        let surface = ins.create_surface(window.clone())?;
        let size = window.inner_size();
        let adapter = pollster::block_on(ins.request_adapter(&wgpu::RequestAdapterOptions {
            compatible_surface: Some(&surface),
            ..Default::default()
        }))?;
        if settings.hardware_preset {
            let quality = match adapter.get_info().device_type {
                wgpu::DeviceType::DiscreteGpu => 2,
                wgpu::DeviceType::IntegratedGpu => 1,
                _ => 0,
            };
            settings.texture = quality;
            settings.effects = quality;
            settings.shadows = quality;
            settings.detail = quality;
            settings.hardware_preset = false;
        }
        let texture = settings.texture;
        let (d, q) = pollster::block_on(adapter.request_device(&Default::default()))?;
        let mut cfg = surface
            .get_default_config(&adapter, size.width.max(1), size.height.max(1))
            .ok_or("missing surface config")?;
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
        let scene = Scene::new(
            &d,
            &q,
            cfg.format,
            [256, 512, 1024][usize::from(texture.min(2))],
        )?;
        let bloom = crate::bloom::Bloom::new(&d, cfg.format);
        let blitter = wgpu::util::TextureBlitter::new(&d, cfg.format);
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
        let crest = ctx.load_texture(
            "Crest",
            egui::ColorImage::from_rgba_unmultiplied(
                [im.width() as usize, im.height() as usize],
                im.as_raw(),
            ),
            Default::default(),
        );
        let art = image::load_from_memory(include_bytes!(
            "../../../assets/runtime/salt-flats-programme.png"
        ))?
        .to_rgba8();
        let poster = ctx.load_texture(
            "Salt Flats race print",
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
        for (name, bytes) in [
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
        ] {
            let im = image::load_from_memory(bytes)?.to_rgba8();
            plans.push(ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied([280, 444], &im),
                egui::TextureOptions::LINEAR,
            ));
        }
        let eg = Renderer::new(&d, cfg.format, Default::default());
        Ok(Self {
            window,
            surface,
            d,
            q,
            cfg,
            depth,
            bloom,
            bloom_source: None,
            output: 0,
            scaled: None,
            render_size,
            scale: 1.,
            tune_frames: 0,
            elapsed: 0.,
            texture,
            blitter,
            scene,
            eg,
            state,
            ctx,
            crest,
            poster,
            portraits,
            plans: plans.try_into().ok().expect("three courses"),
        })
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
    pub fn prepare(
        &mut self,
        f: Option<&Snapshot>,
        clock: f32,
        settings: &crate::ui::Settings,
        camera: crate::scene::Camera,
        dt: f32,
    ) {
        if self.window.fullscreen().is_none() && self.output != settings.output {
            self.output = settings.output;
            if matches!(self.output, 1 | 2) {
                let (w, h) = if self.output == 1 {
                    (1280, 720)
                } else {
                    (1920, 1080)
                };
                let _ = self
                    .window
                    .request_inner_size(winit::dpi::PhysicalSize::new(w, h));
            }
        }
        if self.texture != settings.texture {
            match Scene::new(
                &self.d,
                &self.q,
                self.cfg.format,
                [256, 512, 1024][usize::from(settings.texture.min(2))],
            ) {
                Ok(scene) => {
                    self.scene = scene;
                    self.texture = settings.texture;
                }
                Err(e) => eprintln!("Loading graphics: {e}"),
            }
        }
        if settings.dynamic {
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
        let bloom = settings.effects >= 2;
        if self.render_size != size || self.bloom_source.is_some() != bloom {
            self.render_size = size;
            self.depth = depth(&self.d, size.0, size.1);
            self.scaled = (bloom || size != (self.cfg.width, self.cfg.height)).then(|| {
                self.d
                    .create_texture(&wgpu::TextureDescriptor {
                        label: Some("scaled stadium"),
                        size: wgpu::Extent3d {
                            width: size.0,
                            height: size.1,
                            depth_or_array_layers: 1,
                        },
                        mip_level_count: 1,
                        sample_count: 1,
                        dimension: wgpu::TextureDimension::D2,
                        format: self.cfg.format,
                        usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                            | wgpu::TextureUsages::TEXTURE_BINDING,
                        view_formats: &[],
                    })
                    .create_view(&Default::default())
            });
            self.bloom_source = self
                .scaled
                .as_ref()
                .filter(|_| bloom)
                .map(|src| self.bloom.bind(&self.d, src));
        }
        self.scene
            .prepare(&self.q, f, self.render_size, clock, camera, settings);
    }
    pub fn draw(&mut self, output: egui::FullOutput, draw_world: bool) {
        self.state
            .handle_platform_output(&self.window, output.platform_output);
        let jobs = self.ctx.tessellate(output.shapes, output.pixels_per_point);
        for (id, delta) in &output.textures_delta.set {
            self.eg.update_texture(&self.d, &self.q, *id, delta);
        }
        let frame = match self.surface.get_current_texture() {
            wgpu::CurrentSurfaceTexture::Success(t)
            | wgpu::CurrentSurfaceTexture::Suboptimal(t) => t,
            wgpu::CurrentSurfaceTexture::Outdated | wgpu::CurrentSurfaceTexture::Lost => {
                self.resize(self.cfg.width, self.cfg.height);
                return;
            }
            _ => return,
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
        if draw_world {
            {
                let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                    label: Some("arena"),
                    color_attachments: &[attachment(
                        self.scaled.as_ref().unwrap_or(&target),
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
                            load: wgpu::LoadOp::Clear(1.),
                            store: wgpu::StoreOp::Discard,
                        }),
                        stencil_ops: None,
                    }),
                    ..Default::default()
                });
                self.scene.draw(&mut pass);
            }
            if let Some(group) = &self.bloom_source {
                self.bloom.draw(&mut enc, group, &target);
            } else if let Some(src) = &self.scaled {
                self.blitter.copy(&self.d, &mut enc, src, &target);
            }
        }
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
        self.q.submit(extra.into_iter().chain([enc.finish()]));
        frame.present();
        for id in &output.textures_delta.free {
            self.eg.free_texture(id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
