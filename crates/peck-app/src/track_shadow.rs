//! A fixed sun casts the stadium's architecture onto the track. Baked when the arena changes.
use super::{DEPTH, Vertex};
use glam::{Mat4, Vec3};
use peck_session::ArenaId;

pub(super) fn sun_direction() -> Vec3 {
    Vec3::new(-0.58, 0.68, -0.52).normalize()
}
pub(super) fn sunlight(map: ArenaId) -> Mat4 {
    let sun = sun_direction();
    // Keep the far corners of XL inside the atlas at the same sun angle.
    let width = map.scale_xz(Vec3::X * 142.).x;
    Mat4::orthographic_rh(-width, width, -154., 154., 1., 462.)
        * Mat4::look_at_rh(sun * 222., Vec3::ZERO, Vec3::Y)
}
/// One sun atlas shared by every arena. Only the arena on screen needs its shadows, so the
/// atlas is baked again when the arena changes instead of keeping one per arena.
pub(super) struct Sunlight {
    pub depth: wgpu::TextureView,
    pub sampler: wgpu::Sampler,
    pipeline: wgpu::RenderPipeline,
    group: wgpu::BindGroup,
    sun: wgpu::Buffer,
}
impl Sunlight {
    pub(super) fn new(d: &wgpu::Device) -> Self {
        let depth = d
            .create_texture(&wgpu::TextureDescriptor {
                label: Some("Afternoon sun atlas"),
                size: wgpu::Extent3d {
                    width: 1536,
                    height: 1536,
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format: DEPTH,
                usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
            .create_view(&Default::default());
        let sun = d.create_buffer(&wgpu::BufferDescriptor {
            label: Some("Sun projection"),
            size: 64,
            mapped_at_creation: false,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
        });
        let code = d.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("Stadium shadow caster"),
            source: wgpu::ShaderSource::Wgsl(
                "@group(0) @binding(0) var<uniform> sun:mat4x4f;
            @vertex fn vs(@location(0) p:vec3f,@location(3) kind:f32)->@builtin(position) vec4f {
              let material = select(kind, kind - 32., kind >= 32.);
              if ((material>=7.5 && material<10.5) || material>20.5 || (material>4.5 && material<5.5)) { return vec4f(2.,2.,2.,1.); }
              return sun*vec4f(p,1.); }"
                    .into(),
            ),
        });
        let pipeline = d.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("Bake stadium shadows"),
            layout: None,
            vertex: wgpu::VertexState {
                module: &code,
                entry_point: Some("vs"),
                compilation_options: Default::default(),
                buffers: &[wgpu::VertexBufferLayout {
                    array_stride: std::mem::size_of::<Vertex>() as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32,
                            offset: 36,
                            shader_location: 3,
                        },
                    ],
                }],
            },
            fragment: None,
            primitive: Default::default(),
            depth_stencil: Some(wgpu::DepthStencilState {
                format: DEPTH,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::Less),
                stencil: Default::default(),
                bias: wgpu::DepthBiasState {
                    constant: 2,
                    slope_scale: 1.8,
                    clamp: 0.,
                },
            }),
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let group = d.create_bind_group(&wgpu::BindGroupDescriptor {
            label: None,
            layout: &pipeline.get_bind_group_layout(0),
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: sun.as_entire_binding(),
            }],
        });
        let sampler = d.create_sampler(&wgpu::SamplerDescriptor {
            compare: Some(wgpu::CompareFunction::LessEqual),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            depth,
            sampler,
            pipeline,
            group,
            sun,
        }
    }
    /// Render the shadow casters of one arena into the atlas.
    pub(super) fn bake(
        &self,
        d: &wgpu::Device,
        q: &wgpu::Queue,
        map: ArenaId,
        mesh: &wgpu::Buffer,
        vertices: std::ops::Range<u32>,
    ) {
        q.write_buffer(
            &self.sun,
            0,
            bytemuck::cast_slice(&sunlight(map).to_cols_array()),
        );
        let (depth, pipeline, group) = (&self.depth, &self.pipeline, &self.group);
        let mut enc = d.create_command_encoder(&Default::default());
        {
            let mut pass = enc.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("Stadium sunlight"),
                color_attachments: &[],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                ..Default::default()
            });
            pass.set_pipeline(pipeline);
            pass.set_bind_group(0, group, &[]);
            pass.set_vertex_buffer(0, mesh.slice(..));
            pass.draw(vertices, 0..1);
        }
        q.submit([enc.finish()]);
    }
}
