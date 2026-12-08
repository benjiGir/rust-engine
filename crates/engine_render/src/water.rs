//! Ce que l'eau lit du décor : une copie de l'image et de la profondeur, prise après le décor
//! opaque et le ciel, avant le translucide. Le shader des chunks (`water.wgsl`, groupe 3) s'en
//! sert pour la réfraction (le fond déformé par les rides) et les reflets du paysage.
//!
//! On ne peut pas lire une texture dans laquelle on dessine : d'où la copie, et une scène coupée
//! en deux passes.
//!
//! Le même groupe porte les pentes des ondes autour du joueur (voir [`ripples`]).

pub mod ripples;

use ripples::{BLOCKS, Ripples, SIDE};

/// Les réglages lus par `water.wgsl`.
#[repr(C)]
#[derive(Clone, Copy, bytemuck::Pod, bytemuck::Zeroable)]
struct Uniform {
    /// Taille de l'image en pixels.
    size: [f32; 2],
    /// Plans proche et lointain de la caméra, pour retrouver une distance depuis la profondeur.
    near: f32,
    far: f32,
    /// 1 : les copies sont à jour et le shader peut les lire.
    enabled: f32,
    padding: [f32; 3],
    /// Les ondes : coin x et z de leur fenêtre, altitude de leur surface, 1 / côté en blocs
    /// (0 : aucune).
    ripple: [f32; 4],
}

struct Target {
    size: [u32; 2],
    color: wgpu::Texture,
    depth: wgpu::Texture,
    binding: wgpu::BindGroup,
}

pub(crate) struct WaterScene {
    pub layout: wgpu::BindGroupLayout,
    sampler: wgpu::Sampler,
    uniform: wgpu::Buffer,
    format: wgpu::TextureFormat,
    target: Target,
    ripples: wgpu::Texture,
    ripple_window: [f32; 4],
}

impl WaterScene {
    pub fn new(device: &wgpu::Device, format: wgpu::TextureFormat) -> Self {
        let entry = |binding, ty| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty,
            count: None,
        };
        let texture = |sample_type| wgpu::BindingType::Texture {
            sample_type,
            view_dimension: wgpu::TextureViewDimension::D2,
            multisampled: false,
        };
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("décor vu par l'eau"),
            entries: &[
                entry(
                    0,
                    texture(wgpu::TextureSampleType::Float { filterable: true }),
                ),
                entry(1, texture(wgpu::TextureSampleType::Depth)),
                entry(
                    2,
                    wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                ),
                entry(
                    3,
                    wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                ),
                entry(
                    4,
                    texture(wgpu::TextureSampleType::Float { filterable: true }),
                ),
            ],
        });
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("décor vu par l'eau"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("décor vu par l'eau"),
            size: size_of::<Uniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let ripples = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("ondes"),
            size: ripple_extent(),
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: wgpu::TextureFormat::Rgba8Snorm,
            usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
            view_formats: &[],
        });
        let target = Target::new(
            device,
            &layout,
            &sampler,
            &uniform,
            &ripples,
            format,
            [1, 1],
        );
        Self {
            ripples,
            ripple_window: [0.0; 4],
            layout,
            sampler,
            uniform,
            format,
            target,
        }
    }

    /// Prépare les copies d'une image de `size` pixels. Sans l'effet, elles restent à 1 × 1 :
    /// elles ne coûtent rien et le shader ne les lit pas.
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        enabled: bool,
        size: [u32; 2],
        planes: [f32; 2],
    ) {
        let wanted = if enabled { size } else { [1, 1] };
        if self.target.size != wanted {
            self.target = Target::new(
                device,
                &self.layout,
                &self.sampler,
                &self.uniform,
                &self.ripples,
                self.format,
                wanted,
            );
        }
        let uniform = Uniform {
            size: [size[0] as f32, size[1] as f32],
            near: planes[0],
            far: planes[1],
            enabled: f32::from(u8::from(enabled)),
            padding: [0.0; 3],
            ripple: self.ripple_window,
        };
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
    }

    /// Envoie les ondes et leur écume (voir [`Ripples::texels`]).
    pub fn set_ripples(&mut self, queue: &wgpu::Queue, ripples: &Ripples) {
        queue.write_texture(
            self.ripples.as_image_copy(),
            bytemuck::cast_slice(ripples.texels()),
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(SIDE as u32 * 4),
                rows_per_image: Some(SIDE as u32),
            },
            ripple_extent(),
        );
        let origin = ripples.origin();
        self.ripple_window = [
            origin.x as f32,
            origin.y as f32,
            ripples.level(),
            1.0 / BLOCKS as f32,
        ];
    }

    /// Copie le décor déjà dessiné. `color` et `depth` ont la taille donnée à [`Self::prepare`]
    /// et l'usage `COPY_SRC`.
    pub fn copy(
        &self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::Texture,
        depth: &wgpu::Texture,
    ) {
        let [width, height] = self.target.size;
        let size = wgpu::Extent3d {
            width,
            height,
            depth_or_array_layers: 1,
        };
        for (from, to) in [(color, &self.target.color), (depth, &self.target.depth)] {
            encoder.copy_texture_to_texture(from.as_image_copy(), to.as_image_copy(), size);
        }
    }

    pub fn binding(&self) -> &wgpu::BindGroup {
        &self.target.binding
    }
}

fn ripple_extent() -> wgpu::Extent3d {
    wgpu::Extent3d {
        width: SIDE as u32,
        height: SIDE as u32,
        depth_or_array_layers: 1,
    }
}

/// La seconde moitié de la scène : on reprend l'image et la profondeur là où elles en étaient.
/// Le chronomètre de la scène, commencé dans la première passe, se termine ici.
pub(crate) fn resume_scene<'a>(
    encoder: &'a mut wgpu::CommandEncoder,
    view: &wgpu::TextureView,
    depth: &wgpu::TextureView,
    timing: Option<wgpu::RenderPassTimestampWrites<'a>>,
) -> wgpu::RenderPass<'a> {
    encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
        label: Some("scène : translucide"),
        color_attachments: &[Some(wgpu::RenderPassColorAttachment {
            view,
            depth_slice: None,
            resolve_target: None,
            ops: wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            },
        })],
        depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
            view: depth,
            depth_ops: Some(wgpu::Operations {
                load: wgpu::LoadOp::Load,
                store: wgpu::StoreOp::Store,
            }),
            stencil_ops: None,
        }),
        timestamp_writes: timing.and_then(|mut timing| {
            timing.beginning_of_pass_write_index = None;
            timing.end_of_pass_write_index.is_some().then_some(timing)
        }),
        ..Default::default()
    })
}

impl Target {
    fn new(
        device: &wgpu::Device,
        layout: &wgpu::BindGroupLayout,
        sampler: &wgpu::Sampler,
        uniform: &wgpu::Buffer,
        ripples: &wgpu::Texture,
        format: wgpu::TextureFormat,
        size: [u32; 2],
    ) -> Self {
        let create = |label, format| {
            device.create_texture(&wgpu::TextureDescriptor {
                label: Some(label),
                size: wgpu::Extent3d {
                    width: size[0],
                    height: size[1],
                    depth_or_array_layers: 1,
                },
                mip_level_count: 1,
                sample_count: 1,
                dimension: wgpu::TextureDimension::D2,
                format,
                usage: wgpu::TextureUsages::COPY_DST | wgpu::TextureUsages::TEXTURE_BINDING,
                view_formats: &[],
            })
        };
        let color = create("image du décor", format);
        let depth = create("profondeur du décor", crate::renderer::DEPTH_FORMAT);
        let color_view = color.create_view(&Default::default());
        let depth_view = depth.create_view(&Default::default());
        let ripple_view = ripples.create_view(&Default::default());
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("décor vu par l'eau"),
            layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(&color_view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&depth_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(sampler),
                },
                wgpu::BindGroupEntry {
                    binding: 3,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 4,
                    resource: wgpu::BindingResource::TextureView(&ripple_view),
                },
            ],
        });
        Self {
            size,
            color,
            depth,
            binding,
        }
    }
}
