//! Les pièces qui tournent, dessinées **en instances** : une forme par type de pièce, une instance
//! par pièce posée. La carte graphique calcule l'angle (voir `spinners.wgsl`), donc rien n'est
//! renvoyé tant que ni les pièces ni leur vitesse ne changent.

use std::collections::HashMap;
use std::ops::Range;

use bytemuck::{Pod, Zeroable};
use glam::Vec3;
use wgpu::util::DeviceExt;

use crate::RenderStats;

const SOURCE: &str = include_str!("spinners.wgsl");

/// Un sommet d'une forme au repos, relatif au centre de sa case (voir `spinners.wgsl`).
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct SpinVertex {
    position: [f32; 3],
    normal: [i8; 4],
    color: [u8; 4],
    texture: u32,
    uv_position: [f32; 3],
    uv_normal: [i8; 4],
    axis: [i8; 4],
    pivot: [f32; 3],
}

impl SpinVertex {
    /// `uv` : le point et la face d'où viennent les coordonnées de texture ; `spin` : l'axe, le
    /// sens (+1 ou -1 ; 0 pour un tapis qui défile, ±0,5 pour une poulie qui roule avec lui) et le
    /// point de l'axe, relatif au centre de la case.
    pub fn new(
        position: Vec3,
        normal: Vec3,
        color: [f32; 4],
        texture: u32,
        uv: (Vec3, Vec3),
        spin: (Vec3, f32, Vec3),
    ) -> Self {
        let snorm = |v: Vec3, w: f32| {
            [v.x, v.y, v.z, w].map(|x| (x.clamp(-1.0, 1.0) * 127.0).round() as i8)
        };
        Self {
            position: position.to_array(),
            normal: snorm(normal, 0.0),
            color: color.map(|x| (x.clamp(0.0, 1.0) * 255.0).round() as u8),
            texture,
            uv_position: uv.0.to_array(),
            uv_normal: snorm(uv.1, 0.0),
            axis: snorm(spin.0, spin.1),
            pivot: spin.2.to_array(),
        }
    }
}

/// La forme d'un type de pièce.
#[derive(Debug, Clone, Default)]
pub struct SpinMesh {
    pub vertices: Vec<SpinVertex>,
    pub indices: Vec<u32>,
}

/// Une pièce posée.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Pod, Zeroable)]
pub struct SpinInstance {
    /// Le centre de sa case.
    pub centre: [f32; 3],
    /// Le décalage fixe de ses dents, en radians.
    pub tooth: f32,
    /// Son angle à l'instant `since` (radians), sa vitesse (radians par seconde) et cet instant,
    /// à l'heure du rendu ([`crate::Renderer::time`]).
    pub angle: f32,
    pub speed: f32,
    pub since: f32,
    /// Lumière du ciel et des blocs, de 0 à 1.
    pub light: [f32; 2],
    /// Déplacement de la courroie en blocs à `since`, puis sa vitesse en blocs par seconde.
    pub belt: [f32; 2],
}

/// Les deux passes, construites avec le shader des chunks (et refaites avec lui).
pub(crate) struct SpinPipelines {
    opaque: wgpu::RenderPipeline,
    shadow: wgpu::RenderPipeline,
}

/// Le shader des chunks complété par celui des pièces tournantes.
pub(crate) fn shader_source(terrain: &str) -> String {
    format!("{terrain}\n{SOURCE}")
}

/// `groups` : caméra, textures et ombres ; les deux premiers suffisent à la passe des ombres.
pub(crate) fn pipelines(
    device: &wgpu::Device,
    groups: &[Option<&wgpu::BindGroupLayout>],
    format: wgpu::TextureFormat,
    depth: wgpu::TextureFormat,
    terrain: &str,
) -> SpinPipelines {
    let layouts = [
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<SpinVertex>() as u64,
            step_mode: wgpu::VertexStepMode::Vertex,
            attributes: &wgpu::vertex_attr_array![
                0 => Float32x3, 1 => Snorm8x4, 2 => Unorm8x4, 3 => Uint32, 4 => Float32x3,
                5 => Snorm8x4, 6 => Snorm8x4, 11 => Float32x3
            ],
        }),
        Some(wgpu::VertexBufferLayout {
            array_stride: size_of::<SpinInstance>() as u64,
            step_mode: wgpu::VertexStepMode::Instance,
            attributes: &wgpu::vertex_attr_array![7 => Float32x4, 8 => Float32x3, 9 => Float32x2, 10 => Float32x2],
        }),
    ];
    let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some("pièces tournantes"),
        source: wgpu::ShaderSource::Wgsl(shader_source(terrain).into()),
    });
    let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
        label: Some("pièces tournantes"),
        bind_group_layouts: groups,
        ..Default::default()
    });
    let opaque = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some("pièces tournantes"),
        layout: Some(&layout),
        vertex: wgpu::VertexState {
            module: &shader,
            entry_point: Some("vs_spin"),
            buffers: &layouts,
            compilation_options: Default::default(),
        },
        fragment: Some(wgpu::FragmentState {
            module: &shader,
            entry_point: Some("fs_main"),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: None,
                write_mask: wgpu::ColorWrites::ALL,
            })],
            compilation_options: Default::default(),
        }),
        primitive: wgpu::PrimitiveState {
            cull_mode: Some(wgpu::Face::Back),
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: depth,
            depth_write_enabled: Some(true),
            depth_compare: Some(wgpu::CompareFunction::Greater),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState::default(),
        multiview_mask: None,
        cache: None,
    });
    let shadow = crate::sun_shadows::depth_pipeline(
        device,
        &groups[..2],
        &shader,
        "vs_spin_shadow",
        &layouts,
    );
    SpinPipelines { opaque, shadow }
}

/// Les formes et les instances sur la carte graphique.
#[derive(Default)]
pub(crate) struct Spinners {
    /// Sommets et indices de toutes les formes.
    geometry: Option<(wgpu::Buffer, wgpu::Buffer)>,
    /// Par type : ses indices et son premier sommet.
    shapes: HashMap<u32, (Range<u32>, i32)>,
    instances: Option<wgpu::Buffer>,
    /// Les dessins : un type et ses instances.
    draws: Vec<(u32, Range<u32>)>,
}

impl Spinners {
    pub(crate) fn set_shapes(&mut self, device: &wgpu::Device, shapes: &[(u32, SpinMesh)]) {
        let mut vertices: Vec<SpinVertex> = Vec::new();
        let mut indices: Vec<u32> = Vec::new();
        self.shapes.clear();
        self.draws.clear();
        for (kind, mesh) in shapes {
            let start = indices.len() as u32;
            let base = vertices.len() as i32;
            vertices.extend_from_slice(&mesh.vertices);
            indices.extend_from_slice(&mesh.indices);
            self.shapes
                .insert(*kind, (start..indices.len() as u32, base));
        }
        self.geometry = (!indices.is_empty()).then(|| {
            let buffer = |contents: &[u8], usage| {
                device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("formes tournantes"),
                    contents,
                    usage,
                })
            };
            (
                buffer(bytemuck::cast_slice(&vertices), wgpu::BufferUsages::VERTEX),
                buffer(bytemuck::cast_slice(&indices), wgpu::BufferUsages::INDEX),
            )
        });
    }

    pub(crate) fn set_instances<'a>(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        groups: impl Iterator<Item = (u32, &'a [SpinInstance])>,
    ) {
        let mut all: Vec<SpinInstance> = Vec::new();
        self.draws.clear();
        for (kind, list) in groups {
            let start = all.len() as u32;
            all.extend_from_slice(list);
            self.draws.push((kind, start..all.len() as u32));
        }
        if all.is_empty() {
            return;
        }
        let bytes: &[u8] = bytemuck::cast_slice(&all);
        let fits = self
            .instances
            .as_ref()
            .is_some_and(|b| b.size() >= bytes.len() as u64);
        if !fits {
            // De la marge : poser des pièces une à une ne recrée pas le tampon à chaque fois.
            self.instances = Some(device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("pièces tournantes"),
                size: (bytes.len() as u64).next_power_of_two().max(4096),
                usage: wgpu::BufferUsages::VERTEX | wgpu::BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }));
        }
        if let Some(buffer) = &self.instances {
            queue.write_buffer(buffer, 0, bytes);
        }
    }

    /// La passe opaque : la caméra, les textures et les ombres sont déjà liées.
    pub(crate) fn draw(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &SpinPipelines,
        stats: &mut RenderStats,
    ) {
        self.encode(pass, &pipelines.opaque, stats);
    }

    /// La passe des ombres : la caméra du soleil et les textures sont déjà liées.
    pub(crate) fn draw_shadow(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipelines: &SpinPipelines,
        stats: &mut RenderStats,
    ) {
        self.encode(pass, &pipelines.shadow, stats);
    }

    fn encode(
        &self,
        pass: &mut wgpu::RenderPass<'_>,
        pipeline: &wgpu::RenderPipeline,
        stats: &mut RenderStats,
    ) {
        let (Some((vertices, indices)), Some(instances)) = (&self.geometry, &self.instances) else {
            return;
        };
        if self.draws.is_empty() {
            return;
        }
        pass.set_pipeline(pipeline);
        pass.set_vertex_buffer(0, vertices.slice(..));
        pass.set_vertex_buffer(1, instances.slice(..));
        pass.set_index_buffer(indices.slice(..), wgpu::IndexFormat::Uint32);
        for (kind, range) in &self.draws {
            let Some((shape, base)) = self.shapes.get(kind) else {
                continue;
            };
            pass.draw_indexed(shape.clone(), *base, range.clone());
            stats.triangles += (shape.len() / 3) * range.len();
        }
    }
}
