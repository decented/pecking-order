//! HDR world target, bloom mip chain and the final tonemapped resolve.
//!
//! The arena renders into `Rgba16Float`. Its flat palette is display-referred and stays in
//! [0, 1]; only emissive combat light goes above 1.0, and only that light blooms. The chain
//! prefilters at half resolution, downsamples with a dual filter and upsamples with a tent,
//! adding each level onto the next larger one. The composite pass then applies edge
//! smoothing, the legacy highlight sheen, the bloom, a highlight-only tonemap and brightness.
use super::{Composite, Input};
use crate::ui::{GraphicsPreset, Settings};
use std::cell::Cell;

pub const HDR: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Exposure of the summed bloom levels in the final screen blend.
const STRENGTH: f32 = 0.55;

/// Mip levels for the bloom chain: none on Ultra low or with Reduced combat flashes,
/// then 3, 5 and 6 levels for the Low, Medium and High effects tiers. Low starts its
/// chain at quarter resolution (1/4 to 1/16); Medium and High start at half.
///
/// Ultra low and Low share `effects == 0`, so Ultra low is recognised by matching every
/// value the Ultra low preset applies (render scale, detail levels and fixed resolution).
pub fn levels(settings: &Settings) -> u32 {
    if settings.visuals.disable_glow || settings.accessibility.reduce_flashes || ultra_low(settings)
    {
        return 0;
    }
    match settings.effects {
        0 => 3,
        1 => 5,
        _ => 6,
    }
}

/// Divisor of the first bloom level: short chains start at quarter resolution.
fn first_divisor(levels: u32) -> u32 {
    if levels <= 3 { 4 } else { 2 }
}

pub(crate) fn ultra_low(settings: &Settings) -> bool {
    if settings.effects != 0 || settings.dynamic || settings.antialias || settings.scale > 0.6 {
        return false;
    }
    let mut probe = Settings {
        output: settings.output,
        ..Settings::default()
    };
    GraphicsPreset::UltraLow.apply(&mut probe);
    (probe.scale - settings.scale).abs() < 0.001
        && [settings.texture, settings.shadows, settings.detail]
            == [probe.texture, probe.shadows, probe.detail]
}

struct Pipes {
    layout: wgpu::BindGroupLayout,
    prefilter: wgpu::RenderPipeline,
    down: wgpu::RenderPipeline,
    up: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}

impl Pipes {
    fn new(d: &wgpu::Device) -> Self {
        let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("bloom chain"),
            source: wgpu::ShaderSource::Wgsl(include_str!("bloom.wgsl").into()),
        });
        let layout = d.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("bloom level"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let pipeline_layout = d.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("bloom chain"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let pipe = |entry: &str, blend: Option<wgpu::BlendState>| {
            d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(entry),
                layout: Some(&pipeline_layout),
                vertex: wgpu::VertexState {
                    module: &shader,
                    entry_point: Some("vs"),
                    compilation_options: Default::default(),
                    buffers: &[],
                },
                fragment: Some(wgpu::FragmentState {
                    module: &shader,
                    entry_point: Some(entry),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format: HDR,
                        blend,
                        write_mask: wgpu::ColorWrites::COLOR,
                    })],
                }),
                primitive: Default::default(),
                depth_stencil: None,
                multisample: Default::default(),
                multiview_mask: None,
                cache: None,
            })
        };
        let add = wgpu::BlendComponent {
            src_factor: wgpu::BlendFactor::One,
            dst_factor: wgpu::BlendFactor::One,
            operation: wgpu::BlendOperation::Add,
        };
        Self {
            prefilter: pipe("prefilter", None),
            down: pipe("downsample", None),
            up: pipe(
                "upsample",
                Some(wgpu::BlendState {
                    color: add,
                    alpha: add,
                }),
            ),
            sampler: d.create_sampler(&wgpu::SamplerDescriptor {
                label: Some("bloom"),
                mag_filter: wgpu::FilterMode::Linear,
                min_filter: wgpu::FilterMode::Linear,
                ..Default::default()
            }),
            layout,
        }
    }
    fn group(&self, d: &wgpu::Device, view: &wgpu::TextureView) -> wgpu::BindGroup {
        d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("bloom level"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        })
    }
    fn pass(
        split: u32,
        enc: &mut wgpu::CommandEncoder,
        pipe: &wgpu::RenderPipeline,
        group: &wgpu::BindGroup,
        target: &wgpu::TextureView,
        load: wgpu::LoadOp<wgpu::Color>,
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("bloom"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load,
                    store: wgpu::StoreOp::Store,
                },
            })],
            ..Default::default()
        });
        pass.set_pipeline(pipe);
        pass.set_bind_group(0, group, &[]);
        pass.draw(0..3, split..split + 1);
    }
}

fn texture(
    d: &wgpu::Device,
    label: &str,
    (width, height): (u32, u32),
    usage: wgpu::TextureUsages,
) -> wgpu::Texture {
    d.create_texture(&wgpu::TextureDescriptor {
        label: Some(label),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: HDR,
        usage,
        view_formats: &[],
    })
}

struct Level {
    view: wgpu::TextureView,
    /// Samples this level.
    group: wgpu::BindGroup,
}

#[derive(Clone, Copy, PartialEq)]
struct Key {
    size: (u32, u32),
    levels: u32,
    antialias: bool,
    sheen: bool,
    /// Plain upscale with no filtering pass, sampled nearest as the old blit did.
    nearest: bool,
}

struct Frame {
    key: Key,
    #[cfg_attr(not(test), allow(dead_code))]
    hdr: wgpu::Texture,
    view: wgpu::TextureView,
    scene_group: wgpu::BindGroup,
    chain: Vec<Level>,
    input: Input,
    brightness: f32,
    strength: Cell<f32>,
}

/// Owns the HDR world target and everything between it and the 8-bit output.
pub struct Post {
    composite: Composite,
    pipes: Pipes,
    black: wgpu::TextureView,
    frame: Option<Frame>,
    bloomed: Cell<u64>,
}

impl Post {
    pub fn new(d: &wgpu::Device, q: &wgpu::Queue, output: wgpu::TextureFormat) -> Self {
        let black = texture(
            d,
            "no bloom",
            (1, 1),
            wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        );
        q.write_texture(
            black.as_image_copy(),
            &[0; 8],
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(8),
                rows_per_image: None,
            },
            wgpu::Extent3d {
                width: 1,
                height: 1,
                depth_or_array_layers: 1,
            },
        );
        Self {
            composite: Composite::new(d, output),
            pipes: Pipes::new(d),
            black: black.create_view(&Default::default()),
            frame: None,
            bloomed: Cell::new(0),
        }
    }

    /// Match the targets to the world resolution and the current settings.
    // The fullscreen triangle carries the layout in its instance index.
    // Bit 0 splits rows, bit 1 splits columns.
    pub fn set_viewport(&mut self, [_, _, width, height]: [f32; 4]) {
        self.composite.split = u32::from(height < 1.) | (u32::from(width < 1.) << 1);
    }

    pub fn configure(
        &mut self,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        size: (u32, u32),
        settings: &Settings,
    ) {
        self.configure_levels(d, q, size, settings, levels(settings));
    }

    pub fn configure_levels(
        &mut self,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        size: (u32, u32),
        settings: &Settings,
        levels: u32,
    ) {
        // Stop before a shared mip would contain fewer than one texel per seat.
        let mut levels = levels;
        if self.composite.split != 0 {
            while levels > 0 {
                let divisor = first_divisor(levels) << (levels - 1);
                if size.1 / divisor >= 2 && (self.composite.split == 1 || size.0 / divisor >= 2) {
                    break;
                }
                levels -= 1;
            }
        }
        let brightness = settings.brightness.clamp(0.7, 1.5);
        let sheen = settings.effects >= 2
            && !settings.visuals.disable_glow
            && !settings.accessibility.reduce_flashes;
        let key = Key {
            size,
            levels,
            antialias: settings.antialias,
            sheen,
            nearest: !settings.antialias && !sheen && brightness == 1.,
        };
        if let Some(frame) = &mut self.frame
            && frame.key == key
        {
            if frame.brightness != brightness {
                frame.input.set_brightness(q, brightness);
                frame.brightness = brightness;
            }
            return;
        }
        // Release the old targets first so a resize never holds two sets at once.
        self.frame = None;
        let usage = wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING;
        #[cfg(test)]
        let usage = usage | wgpu::TextureUsages::COPY_DST;
        let hdr = texture(d, "HDR arena", size, usage | wgpu::TextureUsages::COPY_SRC);
        let view = hdr.create_view(&Default::default());
        let mut chain = Vec::new();
        let first = first_divisor(levels);
        let mut extent = (size.0 * 2 / first, size.1 * 2 / first);
        for _ in 0..levels {
            extent = ((extent.0 / 2).max(1), (extent.1 / 2).max(1));
            let level = texture(d, "bloom level", extent, usage).create_view(&Default::default());
            chain.push(Level {
                group: self.pipes.group(d, &level),
                view: level,
            });
        }
        let input = self.composite.bind(
            d,
            &view,
            chain.first().map_or(&self.black, |level| &level.view),
            key.antialias,
            key.sheen,
            key.nearest,
            brightness,
        );
        self.frame = Some(Frame {
            key,
            scene_group: self.pipes.group(d, &view),
            hdr,
            view,
            chain,
            input,
            brightness,
            strength: Cell::new(0.),
        });
    }

    /// The world colour attachment, once `configure` has run.
    pub fn target(&self) -> Option<&wgpu::TextureView> {
        self.frame.as_ref().map(|frame| &frame.view)
    }

    #[cfg(test)]
    pub fn hdr_texture(&self) -> Option<&wgpu::Texture> {
        self.frame.as_ref().map(|frame| &frame.hdr)
    }

    pub fn levels(&self) -> u32 {
        self.frame.as_ref().map_or(0, |frame| frame.key.levels)
    }

    /// Frames on which the bloom chain ran since creation.
    pub fn bloomed_frames(&self) -> u64 {
        self.bloomed.get()
    }

    /// Run the bloom chain when the frame holds emissive light, then resolve into `output`.
    /// Returns whether the bloom chain ran.
    pub fn resolve(
        &self,
        enc: &mut wgpu::CommandEncoder,
        q: &wgpu::Queue,
        output: &wgpu::TextureView,
        emissive: bool,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) -> bool {
        let Some(frame) = &self.frame else {
            return false;
        };
        let bloom = emissive && !frame.chain.is_empty();
        if bloom {
            let clear = wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT);
            let pipes = &self.pipes;
            Pipes::pass(
                self.composite.split,
                enc,
                &pipes.prefilter,
                &frame.scene_group,
                &frame.chain[0].view,
                clear,
            );
            for pair in frame.chain.windows(2) {
                Pipes::pass(
                    self.composite.split,
                    enc,
                    &pipes.down,
                    &pair[0].group,
                    &pair[1].view,
                    clear,
                );
            }
            for pair in frame.chain.windows(2).rev() {
                Pipes::pass(
                    self.composite.split,
                    enc,
                    &pipes.up,
                    &pair[1].group,
                    &pair[0].view,
                    wgpu::LoadOp::Load,
                );
            }
            self.bloomed.set(self.bloomed.get() + 1);
        }
        let strength = if bloom { STRENGTH } else { 0. };
        if frame.strength.replace(strength) != strength {
            frame.input.set_bloom(q, strength);
        }
        self.composite
            .draw(enc, &frame.input, output, timestamp_writes);
        bloom
    }
}

#[cfg(test)]
#[path = "vfx_capture.rs"]
mod vfx_capture;

#[cfg(test)]
mod gate_tests {
    use super::*;

    #[test]
    fn presets_choose_bloom_levels_and_reduced_flashes_turns_bloom_off() {
        for (preset, expected) in [
            (GraphicsPreset::UltraLow, 0),
            (GraphicsPreset::Low, 3),
            (GraphicsPreset::Medium, 5),
            (GraphicsPreset::High, 6),
            (GraphicsPreset::Ultra, 6),
        ] {
            for output in 0..3 {
                let mut settings = Settings {
                    output,
                    ..Settings::default()
                };
                preset.apply(&mut settings);
                assert_eq!(
                    levels(&settings),
                    expected,
                    "{} at {output}",
                    preset.label()
                );
                settings.accessibility.reduce_flashes = true;
                assert_eq!(levels(&settings), 0);
            }
        }
        // A fresh profile (Low effects at full scale) keeps its bloom.
        assert_eq!(levels(&Settings::default()), 3);
    }
}
