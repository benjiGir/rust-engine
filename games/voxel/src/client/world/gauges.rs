//! Les cadrans du banc lisent la charge des blocs répliqués.

use std::collections::HashMap;

use engine_render::CubeInstance;
use engine_voxel::{ACCUMULATOR, BlockRegistry, CHUNK_SIZE, Chunk, World};
use glam::{IVec3, Vec3};

#[derive(Default)]
pub(super) struct Gauges {
    chunks: HashMap<IVec3, Vec<IVec3>>,
}

impl Gauges {
    pub(super) fn read_chunk(&mut self, pos: IVec3, chunk: &Chunk, registry: &BlockRegistry) {
        let side = CHUNK_SIZE;
        let origin = World::chunk_origin(pos);
        let cells: Vec<_> = chunk
            .block_entities()
            .filter_map(|(index, _)| {
                let (x, y, z) = (index % side, index / (side * side), index / side % side);
                let is_bank =
                    registry.def(chunk.get(x, y, z)).behavior.as_deref() == Some(ACCUMULATOR);
                is_bank.then_some(origin + IVec3::new(x as i32, y as i32, z as i32))
            })
            .collect();
        if cells.is_empty() {
            self.forget_chunk(pos);
        } else {
            self.chunks.insert(pos, cells);
        }
    }

    pub(super) fn forget_chunk(&mut self, pos: IVec3) {
        self.chunks.remove(&pos);
    }
}

impl crate::VoxelGame {
    pub(crate) fn draw_workshop_gauges(&self, out: &mut Vec<CubeInstance>) {
        const RANGE: f32 = 34.0;
        let view = &self.client.view;
        let eye = self.client.camera.position;
        let world = view.world();
        for cells in view.gauges.chunks.values() {
            for &cell in cells {
                let centre = cell.as_vec3() + Vec3::new(0.5, 0.705, 0.5);
                if centre.distance_squared(eye) > RANGE * RANGE {
                    continue;
                }
                let Some(energy) = view
                    .replica()
                    .block_entity(cell)
                    .and_then(|e| e.caps.as_ref()?.energy.as_ref())
                    .filter(|e| e.capacity != 0)
                else {
                    continue;
                };
                let ratio = (energy.amount as f32 / energy.capacity as f32).clamp(0.0, 1.0);
                for face in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
                    let normal = face.as_vec3();
                    if (eye - centre).dot(normal) <= 0.5 || world.is_solid(cell + face) {
                        continue;
                    }
                    let right = normal.cross(Vec3::Y);
                    let width = right.abs();
                    let at = centre + normal * 0.501;
                    let (sky, block) = world.light(cell + face);
                    for i in 0..8 {
                        let amount = (ratio * 8.0 - i as f32).clamp(0.0, 1.0);
                        let x = -0.216 + i as f32 * 0.061;
                        let size = |length| width * length + Vec3::Y * 0.056 + normal.abs() * 0.005;
                        out.push(
                            CubeInstance::new(
                                at + right * x,
                                size(0.046),
                                Vec3::new(0.105, 0.16, 0.16),
                            )
                            .with_light(f32::from(sky) / 15.0, f32::from(block) / 15.0),
                        );
                        if amount > 0.0 {
                            let lit = at + normal * 0.004 + right * (x - 0.023 * (1.0 - amount));
                            out.push(
                                CubeInstance::new(
                                    lit,
                                    size(0.046 * amount),
                                    Vec3::new(0.22, 0.76, 0.56),
                                )
                                .with_light(0.7, 0.72),
                            );
                        }
                    }
                }
            }
        }
    }
}
