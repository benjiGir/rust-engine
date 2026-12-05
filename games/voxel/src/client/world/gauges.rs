//! Niveaux de charge et de fluide tirés des blocs répliqués.

use std::collections::HashMap;

use engine_render::CubeInstance;
use engine_voxel::{ACCUMULATOR, BlockRegistry, CHUNK_SIZE, Chunk, SIPHON, World};
use glam::{IVec3, Vec3};

#[derive(Clone, Copy)]
enum Gauge {
    Charge,
    SightGlass,
}

#[derive(Default)]
pub(super) struct Gauges {
    chunks: HashMap<IVec3, Vec<(IVec3, Gauge)>>,
}

impl Gauges {
    pub(super) fn read_chunk(&mut self, pos: IVec3, chunk: &Chunk, registry: &BlockRegistry) {
        let side = CHUNK_SIZE;
        let origin = World::chunk_origin(pos);
        let cells: Vec<_> = chunk
            .block_entities()
            .filter_map(|(index, _)| {
                let (x, y, z) = (index % side, index / (side * side), index / side % side);
                let def = registry.def(chunk.get(x, y, z));
                let gauge = match def.behavior.as_deref() {
                    Some(ACCUMULATOR) => Gauge::Charge,
                    Some(SIPHON) if def.key == "savoir:siphon" => Gauge::SightGlass,
                    _ => return None,
                };
                Some((origin + IVec3::new(x as i32, y as i32, z as i32), gauge))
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

// Repères UV de la fenêtre au centre des quatre faces du carter (2..14/16).
const SIGHT_OFFSET: f32 = 6.0 / 16.0;
const SIGHT_BOTTOM: f32 = 5.13 / 16.0;
const SIGHT_HEIGHT: f32 = 4.93 / 16.0;
const SIGHT_WIDTH: f32 = 3.70 / 16.0;

fn liquid(
    out: &mut Vec<CubeInstance>,
    foot: Vec3,
    normal: Vec3,
    ratio: f32,
    color: Vec3,
    time: f32,
) {
    let height = ratio * SIGHT_HEIGHT;
    if height < 0.001 {
        return;
    }
    let right = Vec3::Y.cross(normal);
    let extent = |height, width| right.abs() * width + Vec3::Y * height + normal.abs() * 0.004;
    out.push(
        CubeInstance::new(
            foot + Vec3::Y * (height / 2.0),
            extent(height, SIGHT_WIDTH),
            color * 0.60,
        )
        .with_light(0.7, 0.36),
    );
    let lip = height.min(0.015);
    out.push(
        CubeInstance::new(
            foot + normal * 0.003 + Vec3::Y * (height - lip / 2.0),
            extent(lip, SIGHT_WIDTH),
            color.lerp(Vec3::ONE, 0.26),
        )
        .with_light(0.8, 0.64),
    );
    if height > 0.06 {
        let phase = (time * 0.53).fract();
        for (x, y) in [(-0.049, phase), (0.054, (phase + 0.55).fract())] {
            out.push(
                CubeInstance::new(
                    foot + normal * 0.004 + right * x + Vec3::Y * (0.012 + y * (height - 0.034)),
                    extent(0.013, 0.013),
                    color.lerp(Vec3::ONE, 0.43),
                )
                .with_light(0.8, 0.48),
            );
        }
    }
}

impl crate::VoxelGame {
    pub(crate) fn draw_workshop_gauges(&self, out: &mut Vec<CubeInstance>) {
        const RANGE: f32 = 34.0;
        let view = &self.client.view;
        let eye = self.client.camera.position;
        let world = view.world();
        for cells in view.gauges.chunks.values() {
            for &(cell, gauge) in cells {
                let centre = cell.as_vec3() + Vec3::new(0.5, 0.705, 0.5);
                if centre.distance_squared(eye) > RANGE * RANGE {
                    continue;
                }
                let Some(caps) = view
                    .replica()
                    .block_entity(cell)
                    .and_then(|e| e.caps.as_ref())
                else {
                    continue;
                };
                if matches!(gauge, Gauge::SightGlass) {
                    let Some(tank) = caps
                        .tanks
                        .first()
                        .filter(|t| t.amount > 0 && t.capacity > 0)
                    else {
                        continue;
                    };
                    let Some(key) = tank.fluid.as_deref() else {
                        continue;
                    };
                    let tint = world
                        .fluids()
                        .and_then(|r| r.get(key))
                        .map(|d| d.color)
                        .or_else(|| {
                            (key == "core:quintessence").then_some((0.45, 0.95, 0.55, 0.85))
                        });
                    let Some((r, g, b, _)) = tint else {
                        continue;
                    };
                    let ratio = (tank.amount as f32 / tank.capacity as f32).clamp(0.0, 1.0);
                    let base = cell.as_vec3() + Vec3::new(0.5, SIGHT_BOTTOM, 0.5);
                    for face in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
                        let normal = face.as_vec3();
                        if (eye - base).dot(normal) > SIGHT_OFFSET && !world.is_solid(cell + face) {
                            let foot = base + normal * (SIGHT_OFFSET + 0.003);
                            liquid(
                                out,
                                foot,
                                normal,
                                ratio,
                                Vec3::new(r, g, b),
                                self.client.renderer.time,
                            );
                        }
                    }
                    continue;
                }

                let Some(energy) = caps.energy.as_ref().filter(|e| e.capacity != 0) else {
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
