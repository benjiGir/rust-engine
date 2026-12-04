//! Les fils à l'écran : ceux des isolateurs des chunks reçus, dessinés en quelques segments
//! qui pendent un peu.

use std::collections::HashMap;

use engine_render::CubeInstance;
use engine_voxel::{BlockRegistry, CHUNK_SIZE, Chunk, INSULATOR, World, wire_ends};
use glam::{IVec3, Vec3};

use super::couplers::cord;
use crate::VoxelGame;

/// Au-delà, un fil ne se dessine plus.
const REACH: f32 = 128.0;
const THICK: f32 = 0.045;
const FERRULE: f32 = 0.091;
/// La flèche d'un fil, par case de portée.
const SAG: f32 = 0.043;
const INSULATOR_BLOCK: &str = "courant:insulator";

#[derive(Default)]
pub struct Wires {
    /// Par chunk : chaque isolateur et ses fils.
    chunks: HashMap<IVec3, Vec<(IVec3, Vec<IVec3>)>>,
}

impl Wires {
    pub fn read_chunk(&mut self, pos: IVec3, chunk: &Chunk, registry: &BlockRegistry) {
        let side = CHUNK_SIZE;
        let insulators: Vec<_> = chunk
            .block_entities()
            .filter_map(|(index, entity)| {
                let (x, y, z) = (index % side, index / (side * side), index / side % side);
                let behavior = registry.def(chunk.get(x, y, z)).behavior.as_deref();
                if behavior != Some(INSULATOR) {
                    return None;
                }
                let ends = wire_ends(Some(entity));
                let cell = World::chunk_origin(pos) + IVec3::new(x as i32, y as i32, z as i32);
                (!ends.is_empty()).then_some((cell, ends))
            })
            .collect();
        if insulators.is_empty() {
            self.chunks.remove(&pos);
        } else {
            self.chunks.insert(pos, insulators);
        }
    }

    pub fn forget_chunk(&mut self, pos: IVec3) {
        self.chunks.remove(&pos);
    }

    /// Les fils à dessiner, une fois chacun : ceux que l'autre bout, s'il est reçu, confirme.
    fn spans(&self, world: &World) -> Vec<(IVec3, IVec3)> {
        let mut spans = Vec::new();
        for (cell, ends) in self.chunks.values().flatten() {
            for &end in ends {
                let other = *cell + end;
                let (chunk, _) = World::split(other);
                if world.chunk(chunk).is_none() {
                    spans.push((*cell, other));
                    continue;
                }
                let confirmed = self
                    .chunks
                    .get(&chunk)
                    .is_some_and(|list| list.iter().any(|(c, e)| *c == other && e.contains(&-end)));
                if confirmed && cell.to_array() < other.to_array() {
                    spans.push((*cell, other));
                }
            }
        }
        spans
    }
}

impl VoxelGame {
    pub(crate) fn draw_wires(&mut self, out: &mut Vec<CubeInstance>) {
        let view = &self.client.view;
        let eye = self.client.camera.position;
        let Some(layer) = self
            .client
            .registry
            .id(INSULATOR_BLOCK)
            .map(|b| self.client.registry.def(b).face_textures[2])
        else {
            return;
        };
        let world = view.replica().world();
        for (a, b) in view.wires.spans(world) {
            let (from, to) = (
                a.as_vec3() + Vec3::splat(0.5),
                b.as_vec3() + Vec3::splat(0.5),
            );
            if from.distance(eye) > REACH && to.distance(eye) > REACH {
                continue;
            }
            let distance = from.distance(to);
            let sag = SAG * distance;
            let segments = (distance * 2.0).ceil().clamp(4.0, 48.0) as u32;
            let point = |t: f32| from.lerp(to, t) - Vec3::Y * (4.0 * sag * t * (1.0 - t));
            let collar = 0.24 / distance;
            for (inside, end) in [(from, point(collar)), (to, point(1.0 - collar))] {
                let mut fitting = cord(inside, end, FERRULE, 0);
                fitting.color = [0.45, 0.25, 0.095];
                let (sky, block) = world.light(end.floor().as_ivec3());
                out.push(fitting.with_light(f32::from(sky) / 15.0, f32::from(block) / 15.0));
            }
            for i in 0..segments {
                let t = |i| collar + i as f32 * (1.0 - 2.0 * collar) / segments as f32;
                let (start, end) = (point(t(i)), point(t(i + 1)));
                let overlap = (end - start).normalize_or_zero() * 0.006;
                let (sky, block) = world.light(((start + end) / 2.0).floor().as_ivec3());
                out.push(
                    cord(start - overlap, end + overlap, THICK, layer)
                        .with_light(f32::from(sky) / 15.0, f32::from(block) / 15.0),
                );
            }
        }
    }
}
