//! Anticrénelage temporel (TAA). Le décor est tracé dans une texture à part, avec un décalage
//! de moins d'un pixel qui change à chaque image ; une passe plein écran le mélange ensuite à
//! l'image précédente (reprojetée avec la profondeur) et écrit le résultat à l'écran, ainsi que
//! dans l'historique de l'image suivante. Voir `taa.wgsl` pour le détail du mélange.
//!
//! Le contour de sélection, le réticule, le bras et l'interface sont dessinés **après**, sans
//! décalage : ils restent nets et ne tremblent pas.

use glam::{Mat4, Vec2};

pub(crate) const SOURCE: &str = include_str!("taa.wgsl");
/// L'historique est stocké en flottants 16 bits : de l'accumulation en 8 bits fait des bandes.
const HISTORY_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;
/// Combien de décalages distincts avant de recommencer la suite.
const JITTER_SAMPLES: u32 = 8;

#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    inverse_view_projection: [[f32; 4]; 4],
    previous_view_projection: [[f32; 4]; 4],
    size: [f32; 2],
    history_valid: f32,
    padding: f32,
}

struct Target {
    size: [u32; 2],
    /// Le décor de cette image (avant le mélange).
    scene: wgpu::Texture,
    scene_view: wgpu::TextureView,
    /// L'historique : un côté se lit pendant que l'autre s'écrit, puis on échange.
    history: [wgpu::TextureView; 2],
}

pub(crate) struct Taa {
    pipeline: wgpu::RenderPipeline,
    layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    surface_format: wgpu::TextureFormat,
    target: Option<Target>,
    /// Le côté de l'historique lu par la prochaine passe.
    read: usize,
    /// La projection (sans décalage) de l'image précédente, si l'historique est valable.
    previous: Option<Mat4>,
    frame: u32,
}

/// Un nombre de la suite de Halton de base `base` (bien répartie entre 0 et 1).
fn halton(mut index: u32, base: u32) -> f32 {
    let (mut result, mut fraction) = (0.0, 1.0);
    while index > 0 {
        fraction /= base as f32;
        result += fraction * (index % base) as f32;
        index /= base;
    }
    result
}

impl Taa {
    pub fn new(device: &wgpu::Device, surface_format: wgpu::TextureFormat) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = |binding, sample_type| {
            entry(
                binding,
                wgpu::BindingType::Texture {
                    sample_type,
                    view_dimension: wgpu::TextureViewDimension::D2,
                    multisampled: false,
                },
            )
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("anticrénelage temporel"),
            entries: &[
                entry(
                    0,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: wgpu::BufferSize::new(size_of::<Uniform>() as u64),
                    },
                ),
                texture(1, wgpu::TextureSampleType::Float { filterable: false }),
                texture(2, wgpu::TextureSampleType::Float { filterable: true }),
                texture(3, wgpu::TextureSampleType::Depth),
                entry(
                    4,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
            ],
        });
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("anticrénelage temporel"),
            source: wgpu::ShaderSource::Wgsl(SOURCE.into()),
        });
        let pipeline_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("anticrénelage temporel"),
            bind_group_layouts: &[Some(&layout)],
            ..Default::default()
        });
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("anticrénelage temporel"),
            layout: Some(&pipeline_layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_screen"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some("fs_resolve"),
                compilation_options: Default::default(),
                targets: &[
                    Some(wgpu::ColorTargetState {
                        format: surface_format,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                    Some(wgpu::ColorTargetState {
                        format: HISTORY_FORMAT,
                        blend: None,
                        write_mask: wgpu::ColorWrites::ALL,
                    }),
                ],
            }),
            primitive: Default::default(),
            depth_stencil: None,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("historique"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("anticrénelage temporel"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        Self {
            pipeline,
            layout,
            sampler,
            uniform,
            surface_format,
            target: None,
            read: 0,
            previous: None,
            frame: 0,
        }
    }

    /// Prépare les textures à la taille de l'image (l'historique est perdu si elle change) et
    /// renvoie le décalage de cette image, en coordonnées d'écran normalisées (de -1 à 1).
    pub fn begin_frame(&mut self, device: &wgpu::Device, size: [u32; 2]) -> Vec2 {
        if self
            .target
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            let create = |label, format, usage| {
                device.create_texture(&wgpu::TextureDescriptor {
                    label: Some(label),
                    size: wgpu::Extent3d {
                        width: size[0].max(1),
                        height: size[1].max(1),
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format,
                    usage,
                    view_formats: &[],
                })
            };
            // COPY_SRC : l'eau copie le décor (voir `water.rs`).
            let scene = create(
                "décor avant anticrénelage",
                self.surface_format,
                wgpu::TextureUsages::RENDER_ATTACHMENT
                    | wgpu::TextureUsages::TEXTURE_BINDING
                    | wgpu::TextureUsages::COPY_SRC,
            );
            let history = |label| {
                create(
                    label,
                    HISTORY_FORMAT,
                    wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::TEXTURE_BINDING,
                )
                .create_view(&Default::default())
            };
            self.target = Some(Target {
                size,
                scene_view: scene.create_view(&Default::default()),
                scene,
                history: [history("historique A"), history("historique B")],
            });
            self.previous = None;
        }
        let index = self.frame % JITTER_SAMPLES + 1;
        self.frame = self.frame.wrapping_add(1);
        let pixel = Vec2::new(halton(index, 2) - 0.5, halton(index, 3) - 0.5);
        pixel * 2.0 / Vec2::new(size[0].max(1) as f32, size[1].max(1) as f32)
    }

    /// La texture et la vue où tracer le décor. À appeler après [`Self::begin_frame`].
    pub fn scene(&self) -> (&wgpu::Texture, &wgpu::TextureView) {
        let target = self.target.as_ref().expect("begin_frame d'abord");
        (&target.scene, &target.scene_view)
    }

    /// Mélange le décor à l'historique et écrit le résultat dans `output`. `view_projection` est
    /// celle de l'image, **sans** décalage.
    pub fn resolve(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        depth: &wgpu::TextureView,
        output: &wgpu::TextureView,
        view_projection: Mat4,
    ) {
        let target = self.target.as_ref().expect("begin_frame d'abord");
        let uniform = Uniform {
            inverse_view_projection: view_projection.inverse().to_cols_array_2d(),
            previous_view_projection: self.previous.unwrap_or(view_projection).to_cols_array_2d(),
            size: [target.size[0] as f32, target.size[1] as f32],
            history_valid: if self.previous.is_some() { 1.0 } else { 0.0 },
            padding: 0.0,
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        let write = 1 - self.read;
        let bind_group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("anticrénelage temporel"),
            layout: &self.layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: self.uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&target.scene_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::TextureView(&target.history[self.read]),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: wgpu::BindingResource::TextureView(depth),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::Sampler(&self.sampler),
                },
            ],
        });
        let attachment = |view| {
            Some(wgpu::RenderPassColorAttachment {
                view,
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::BLACK),
                    store: wgpu::StoreOp::Store,
                },
            })
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("anticrénelage temporel"),
            color_attachments: &[attachment(output), attachment(&target.history[write])],
            ..Default::default()
        });
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &bind_group, &[]);
        pass.draw(0..3, 0..1);
        drop(pass);
        self.read = write;
        self.previous = Some(view_projection);
    }
}
