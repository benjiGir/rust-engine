//! Les objets GPU vivants à un instant donné (tampons, textures, groupes de liaison, pipelines) et
//! la mémoire qu'ils occupent. Servent au test « image stable » : sur une scène immobile, après
//! l'échauffement, ces nombres ne doivent plus bouger ; s'ils montent, quelque chose fuit.
//!
//! Ce sont des **nombres d'objets vivants** : un objet créé puis détruit à chaque image n'y
//! apparaît pas.

/// Les compteurs, tels que wgpu les tient (fonction `counters` activée dans `Cargo.toml`).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct GpuCounters {
    pub buffers: i64,
    pub textures: i64,
    pub texture_views: i64,
    pub bind_groups: i64,
    pub render_pipelines: i64,
    pub samplers: i64,
    pub shader_modules: i64,
    pub memory_allocations: i64,
    pub buffer_bytes: i64,
    pub texture_bytes: i64,
}

impl GpuCounters {
    pub(crate) fn read(device: &wgpu::Device) -> Self {
        let hal = device.get_internal_counters().hal;
        Self {
            buffers: hal.buffers.read() as i64,
            textures: hal.textures.read() as i64,
            texture_views: hal.texture_views.read() as i64,
            bind_groups: hal.bind_groups.read() as i64,
            render_pipelines: hal.render_pipelines.read() as i64,
            samplers: hal.samplers.read() as i64,
            shader_modules: hal.shader_modules.read() as i64,
            memory_allocations: hal.memory_allocations.read() as i64,
            buffer_bytes: hal.buffer_memory.read() as i64,
            texture_bytes: hal.texture_memory.read() as i64,
        }
    }
}
