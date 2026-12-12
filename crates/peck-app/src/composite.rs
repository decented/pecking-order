//! Final HDR resolve: edge smoothing, legacy sheen, bloom, tonemap and brightness.
#[path = "bloom.rs"]
pub mod bloom;
use wgpu::util::DeviceExt;

pub struct Input {
    group: wgpu::BindGroup,
    options: wgpu::Buffer,
}

impl Input {
    pub fn set_brightness(&self, queue: &wgpu::Queue, brightness: f32) {
        const BRIGHTNESS_OFFSET: u64 = 2 * size_of::<u32>() as u64;
        queue.write_buffer(
            &self.options,
            BRIGHTNESS_OFFSET,
            bytemuck::bytes_of(&brightness),
        );
    }
    pub fn set_bloom(&self, queue: &wgpu::Queue, strength: f32) {
        const BLOOM_OFFSET: u64 = 3 * size_of::<u32>() as u64;
        queue.write_buffer(&self.options, BLOOM_OFFSET, bytemuck::bytes_of(&strength));
    }
}

pub struct Composite {
    split: u32,
    pipe: wgpu::RenderPipeline,
    sampler: wgpu::Sampler,
}
impl Composite {
    pub fn new(d: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let shader = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("arena composite"),
            source: wgpu::ShaderSource::Wgsl(include_str!("composite.wgsl").into()),
        });
        let pipe = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("arena composite"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[],
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs"),
                compilation_options: Default::default(),
                targets: &[Some(format.into())],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = d.create_sampler(&wgpu::SamplerDescriptor {
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipe,
            sampler,
            split: 0,
        }
    }
    pub fn bind(
        &self,
        d: &wgpu::Device,
        source: &wgpu::TextureView,
        glow: &wgpu::TextureView,
        antialias: bool,
        sheen: bool,
        nearest: bool,
        brightness: f32,
    ) -> Input {
        let flags = [
            u32::from(antialias) | u32::from(nearest) << 1,
            u32::from(sheen),
            brightness.to_bits(),
            0f32.to_bits(),
        ];
        let options = d.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("arena composite options"),
            contents: bytemuck::cast_slice(&flags),
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let group = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &self.pipe.get_bind_group_layout(0),
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(source),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: options.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(glow),
                },
            ],
        });
        Input { group, options }
    }
    pub fn draw(
        &self,
        enc: &mut wgpu::CommandEncoder,
        input: &Input,
        target: &wgpu::TextureView,
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("arena composite"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: target,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes,
            ..Default::default()
        });
        pass.set_pipeline(&self.pipe);
        pass.set_bind_group(0, &input.group, &[]);
        pass.draw(0..3, self.split..self.split + 1);
    }
}
