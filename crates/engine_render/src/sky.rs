//! Les nuages sont intégrés à demi-résolution. Le ciel les compose à pleine
//! résolution dans les pixels laissés libres par le décor opaque.
//!
//! La passe des nuages mélange son résultat à celui de l'image précédente, reprojeté : quelques
//! dizaines de pas par image suffisent, à coût constant. Deux images s'échangent les rôles.

use bytemuck::{Pod, Zeroable};

use crate::{Camera, Sun};

#[cfg(test)]
mod cost;
mod noise;
#[cfg(test)]
mod tests;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Sky {
    pub overcast: f32,
    pub flash: f32,
    /// Secondes de météo simulée.
    pub time: f32,
    /// Le chemin parcouru par les nuages (x, z), en blocs : le jeu le cumule au fil du vent.
    pub drift: [f32; 2],
    pub seed: u32,
    /// La teinte du haut du ciel propre au lieu : la couleur voulue à midi (rgb, linéaire) et sa
    /// force (w, 0 : le ciel habituel).
    pub zenith: [f32; 4],
}

/// Part de l'image précédente gardée à chaque image (caméra immobile ou presque).
const HISTORY_KEEP: f32 = 0.90;

#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
struct SkyUniform {
    /// Les deux premiers vecteurs incluent les demi angles du champ de vision.
    right: [f32; 4],
    up: [f32; 4],
    forward: [f32; 4],
    eye: [f32; 4],
    sun: [f32; 4],
    horizon: [f32; 4],
    zenith: [f32; 4],
    weather: [f32; 3],
    seed: u32,
    /// Le chemin des nuages : xy maintenant, zw à l'image précédente.
    drift: [f32; 4],
    previous_right: [f32; 4],
    previous_up: [f32; 4],
    previous_forward: [f32; 4],
    /// w : part gardée de l'historique.
    previous_eye: [f32; 4],
}

/// La part d'historique à garder : aucune après un saut (téléportation, heure changée, météo
/// changée), moins pendant un éclair.
fn history_keep(now: &SkyUniform, before: &SkyUniform) -> f32 {
    let squared = |a: [f32; 4], b: [f32; 4]| (0..3).map(|i| (a[i] - b[i]).powi(2)).sum::<f32>();
    let jumped = squared(now.eye, before.eye) > 24.0 * 24.0
        || squared(now.sun, before.sun) > 0.02 * 0.02
        || (now.weather[0] - before.weather[0]).abs() > 0.05
        || now.seed != before.seed;
    if jumped {
        0.0
    } else if now.weather[1] > 0.0 || before.weather[1] > 0.0 {
        0.5
    } else {
        HISTORY_KEEP
    }
}

pub const SKY_SHADER_SOURCE: &str = include_str!("sky.wgsl");
pub const SKY_SHADER_PATH: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/src/sky.wgsl");

const CLOUD_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Rgba16Float;

struct CloudTarget {
    size: [u32; 2],
    views: [wgpu::TextureView; 2],
    /// Pour le ciel : lire l'image `i`.
    images: [wgpu::BindGroup; 2],
    /// Pour les nuages : écrire dans l'image `i` en lisant l'autre.
    inputs: [wgpu::BindGroup; 2],
}

pub(crate) struct SkyPass {
    pipeline: wgpu::RenderPipeline,
    uniform: wgpu::Buffer,
    uniform_layout: wgpu::BindGroupLayout,
    binding: wgpu::BindGroup,
    cloud_pipeline: wgpu::RenderPipeline,
    cloud_layout: wgpu::BindGroupLayout,
    march_layout: wgpu::BindGroupLayout,
    cloud_sampler: wgpu::Sampler,
    noise_sampler: wgpu::Sampler,
    shape_noise: wgpu::TextureView,
    detail_noise: wgpu::TextureView,
    clouds: Option<CloudTarget>,
    /// L'uniforme de l'image en préparation, et celui de la dernière image tracée.
    next: SkyUniform,
    previous: Option<SkyUniform>,
    frame: u32,
    /// L'image des nuages écrite en dernier.
    latest: usize,
}

impl SkyPass {
    pub(crate) fn new(
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
    ) -> Self {
        let uniform_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("uniforme du ciel"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: wgpu::BufferSize::new(size_of::<SkyUniform>() as u64),
                },
                count: None,
            }],
        });
        let cloud_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("image des nuages"),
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
        let texture = |binding, view_dimension| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: true },
                view_dimension,
                multisampled: false,
            },
            count: None,
        };
        let sampler = |binding| wgpu::BindGroupLayoutEntry {
            binding,
            visibility: wgpu::ShaderStages::FRAGMENT,
            ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
            count: None,
        };
        let march_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("entrées des nuages"),
            entries: &[
                sampler(1),
                texture(2, wgpu::TextureViewDimension::D3),
                texture(3, wgpu::TextureViewDimension::D3),
                sampler(4),
                texture(5, wgpu::TextureViewDimension::D2),
            ],
        });
        let (pipeline, cloud_pipeline) = pipelines(
            device,
            format,
            depth_format,
            &uniform_layout,
            &cloud_layout,
            &march_layout,
            SKY_SHADER_SOURCE,
        );
        let uniform = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("paramètres du ciel"),
            size: size_of::<SkyUniform>() as u64,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let binding = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("paramètres du ciel"),
            layout: &uniform_layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: uniform.as_entire_binding(),
            }],
        });
        let cloud_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("filtrage des nuages"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let noise_sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("bruit des nuages"),
            address_mode_u: wgpu::AddressMode::Repeat,
            address_mode_v: wgpu::AddressMode::Repeat,
            address_mode_w: wgpu::AddressMode::Repeat,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        Self {
            pipeline,
            uniform,
            uniform_layout,
            binding,
            cloud_pipeline,
            cloud_layout,
            march_layout,
            cloud_sampler,
            noise_sampler,
            shape_noise: noise::shape_texture(device, queue),
            detail_noise: noise::detail_texture(device, queue),
            clouds: None,
            next: SkyUniform::zeroed(),
            previous: None,
            frame: 0,
            latest: 0,
        }
    }

    pub(crate) fn prepare_pipelines(
        &self,
        device: &wgpu::Device,
        format: wgpu::TextureFormat,
        depth_format: wgpu::TextureFormat,
        source: &str,
    ) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
        pipelines(
            device,
            format,
            depth_format,
            &self.uniform_layout,
            &self.cloud_layout,
            &self.march_layout,
            source,
        )
    }

    pub(crate) fn set_pipelines(
        &mut self,
        pipelines: (wgpu::RenderPipeline, wgpu::RenderPipeline),
    ) {
        (self.pipeline, self.cloud_pipeline) = pipelines;
    }

    /// `horizon` garde la couleur de fond du monde (rgb) et l'immersion (w).
    pub(crate) fn prepare(
        &mut self,
        camera: &Camera,
        aspect: f32,
        sun: Sun,
        weather: Sky,
        horizon: [f32; 4],
    ) {
        let forward = camera.forward();
        let right = camera.right();
        let half_height = (camera.fov_y * 0.5).tan();
        self.next = SkyUniform {
            right: (right * (half_height * aspect)).extend(0.0).to_array(),
            up: (right.cross(forward) * half_height).extend(0.0).to_array(),
            forward: forward.extend(0.0).to_array(),
            eye: camera.position.extend(0.0).to_array(),
            sun: sun.direction.extend(0.0).to_array(),
            horizon,
            zenith: weather.zenith,
            weather: [weather.overcast, weather.flash, weather.time],
            seed: weather.seed,
            drift: [weather.drift[0], weather.drift[1], 0.0, 0.0],
            previous_right: [0.0; 4],
            previous_up: [0.0; 4],
            previous_forward: [0.0; 4],
            previous_eye: [0.0; 4],
        };
    }

    pub(crate) fn encode_clouds(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        encoder: &mut wgpu::CommandEncoder,
        size: [u32; 2],
        timestamp_writes: Option<wgpu::RenderPassTimestampWrites<'_>>,
    ) {
        let size = size.map(|side| side.div_ceil(2).max(1));
        if self
            .clouds
            .as_ref()
            .is_none_or(|target| target.size != size)
        {
            self.clouds = Some(self.create_target(device, size));
            self.previous = None;
        }
        let mut uniform = self.next;
        if let Some(before) = &self.previous {
            uniform.previous_right = before.right;
            uniform.previous_up = before.up;
            uniform.previous_forward = before.forward;
            uniform.previous_eye = before.eye;
            uniform.previous_eye[3] = history_keep(&uniform, before);
            uniform.drift[2] = before.drift[0];
            uniform.drift[3] = before.drift[1];
        }
        // Le numéro de l'image décale les échantillons (lu dans `right.w`).
        self.frame = (self.frame + 1) % 64;
        uniform.right[3] = self.frame as f32;
        queue.write_buffer(&self.uniform, 0, bytemuck::bytes_of(&uniform));
        self.previous = Some(uniform);
        self.latest = 1 - self.latest;
        let target = self.clouds.as_ref().expect("cible de la passe des nuages");
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("nuages volumétriques"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: &target.views[self.latest],
                depth_slice: None,
                resolve_target: None,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                    store: wgpu::StoreOp::Store,
                },
            })],
            timestamp_writes,
            ..Default::default()
        });
        pass.set_pipeline(&self.cloud_pipeline);
        pass.set_bind_group(0, &self.binding, &[]);
        pass.set_bind_group(1, &target.inputs[self.latest], &[]);
        pass.draw(0..3, 0..1);
    }

    fn create_target(&self, device: &wgpu::Device, size: [u32; 2]) -> CloudTarget {
        let views = [0, 1].map(|_| {
            device
                .create_texture(&wgpu::TextureDescriptor {
                    label: Some("nuages à demi-résolution"),
                    size: wgpu::Extent3d {
                        width: size[0],
                        height: size[1],
                        depth_or_array_layers: 1,
                    },
                    mip_level_count: 1,
                    sample_count: 1,
                    dimension: wgpu::TextureDimension::D2,
                    format: CLOUD_FORMAT,
                    usage: wgpu::TextureUsages::RENDER_ATTACHMENT
                        | wgpu::TextureUsages::TEXTURE_BINDING,
                    view_formats: &[],
                })
                .create_view(&Default::default())
        });
        let view = |binding, view| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::TextureView(view),
        };
        let sampler = |binding, sampler| wgpu::BindGroupEntry {
            binding,
            resource: wgpu::BindingResource::Sampler(sampler),
        };
        let images = [0, 1].map(|i| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("image des nuages"),
                layout: &self.cloud_layout,
                entries: &[view(0, &views[i]), sampler(1, &self.cloud_sampler)],
            })
        });
        let inputs = [0, 1].map(|i| {
            device.create_bind_group(&wgpu::BindGroupDescriptor {
                label: Some("entrées des nuages"),
                layout: &self.march_layout,
                entries: &[
                    sampler(1, &self.cloud_sampler),
                    view(2, &self.shape_noise),
                    view(3, &self.detail_noise),
                    sampler(4, &self.noise_sampler),
                    view(5, &views[1 - i]),
                ],
            })
        });
        CloudTarget {
            size,
            views,
            images,
            inputs,
        }
    }

    pub(crate) fn draw(&self, pass: &mut wgpu::RenderPass<'_>) {
        let clouds = self.clouds.as_ref().expect("nuages calculés avant le ciel");
        pass.set_pipeline(&self.pipeline);
        pass.set_bind_group(0, &self.binding, &[]);
        pass.set_bind_group(1, &clouds.images[self.latest], &[]);
        pass.draw(0..3, 0..1);
    }
}

fn pipelines(
    device: &wgpu::Device,
    format: wgpu::TextureFormat,
    depth_format: wgpu::TextureFormat,
    uniform_layout: &wgpu::BindGroupLayout,
    cloud_layout: &wgpu::BindGroupLayout,
    march_layout: &wgpu::BindGroupLayout,
    source: &str,
) -> (wgpu::RenderPipeline, wgpu::RenderPipeline) {
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("shader du ciel"),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    });
    let create_pipeline = |entry, target: wgpu::TextureFormat, layouts, depth_stencil| {
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some(entry),
            bind_group_layouts: layouts,
            ..Default::default()
        });
        device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some(entry),
            layout: Some(&layout),
            vertex: wgpu::VertexState {
                module: &shader,
                entry_point: Some("vs_sky"),
                buffers: &[],
                compilation_options: Default::default(),
            },
            fragment: Some(wgpu::FragmentState {
                module: &shader,
                entry_point: Some(entry),
                targets: &[Some(target.into())],
                compilation_options: Default::default(),
            }),
            primitive: Default::default(),
            depth_stencil,
            multisample: Default::default(),
            multiview_mask: None,
            cache: None,
        })
    };
    let sky_layouts = [Some(uniform_layout), Some(cloud_layout)];
    let cloud_layouts = [Some(uniform_layout), Some(march_layout)];
    let pipeline = create_pipeline(
        "fs_sky",
        format,
        &sky_layouts[..],
        Some(wgpu::DepthStencilState {
            format: depth_format,
            depth_write_enabled: Some(false),
            depth_compare: Some(wgpu::CompareFunction::Equal),
            stencil: Default::default(),
            bias: Default::default(),
        }),
    );
    let cloud_pipeline = create_pipeline("fs_clouds", CLOUD_FORMAT, &cloud_layouts[..], None);
    (pipeline, cloud_pipeline)
}
