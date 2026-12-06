//! Niveaux de charge, de fluide et de stock tirés des blocs répliqués.

use std::collections::HashMap;
use std::f32::consts::PI;

use engine_render::CubeInstance;
use engine_voxel::{
    ACCUMULATOR, BlockRegistry, CHUNK_SIZE, Chunk, ChunkStreamer, RESTOCK_GAUGE, SIPHON, World,
    gauge_settings,
};
use glam::{IVec3, Quat, Vec3};

#[derive(Clone, Copy)]
enum Gauge {
    Charge,
    SightGlass,
    Restock,
    LyingTank,
    OilColumn,
    OilVat,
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
                    Some(RESTOCK_GAUGE) if is_model(&def.key, "mecanique:restock_gauge") => {
                        Gauge::Restock
                    }
                    Some("core:tank") if is_model(&def.key, "mecanique:lying_tank") => {
                        Gauge::LyingTank
                    }
                    Some("core:processor") if def.key == "hydrocarbures:distiller" => {
                        Gauge::OilColumn
                    }
                    Some("core:processor") if def.key == "hydrocarbures:tar_vat" => Gauge::OilVat,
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

fn is_model(key: &str, model: &str) -> bool {
    key.split('[').next() == Some(model)
}

fn front(world: &World, cell: IVec3) -> IVec3 {
    let turns = world.registry().def(world.block(cell)).facing_turns();
    [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X][usize::from(turns % 4)]
}

// Repères UV de la fenêtre au centre des quatre faces du carter (2..14/16).
const SIGHT_OFFSET: f32 = 6.0 / 16.0;
const SIGHT_BOTTOM: f32 = 5.13 / 16.0;
const SIPHON_WINDOW: [f32; 2] = [3.70 / 16.0, 4.93 / 16.0];
const TANK_WINDOW: [f32; 2] = [3.88 / 16.0, 4.50 / 16.0];

fn liquid(
    out: &mut Vec<CubeInstance>,
    foot: Vec3,
    normal: Vec3,
    [width, height]: [f32; 2],
    ratio: f32,
    color: Vec3,
    time: f32,
) {
    let height = ratio * height;
    if height < 0.001 {
        return;
    }
    let right = Vec3::Y.cross(normal);
    let extent = |height, width| right.abs() * width + Vec3::Y * height + normal.abs() * 0.004;
    out.push(
        CubeInstance::new(
            foot + Vec3::Y * (height / 2.0),
            extent(height, width),
            color * 0.60,
        )
        .with_light(0.7, 0.36),
    );
    let lip = height.min(0.015);
    out.push(
        CubeInstance::new(
            foot + normal * 0.003 + Vec3::Y * (height - lip / 2.0),
            extent(lip, width),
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

fn restock_ratio(view: &ChunkStreamer, cell: IVec3) -> Option<f32> {
    let (item, target) = gauge_settings(view, cell)
        .1
        .filter(|(_, count)| *count != 0)?;
    let inventory = view
        .block_entity(cell - IVec3::Y)?
        .caps
        .as_ref()?
        .inventory
        .as_ref()?;
    let held = inventory
        .slots
        .iter()
        .flatten()
        .filter(|stack| stack.item == item && stack.damage == 0)
        .map(|stack| stack.count)
        .fold(0, u32::saturating_add);
    Some((held as f32 / target as f32).min(1.0))
}

fn needle(out: &mut Vec<CubeInstance>, centre: Vec3, normal: Vec3, ratio: f32, light: [f32; 2]) {
    let right = Vec3::Y.cross(normal);
    let (s, c) = (PI * (1.0 - ratio)).sin_cos();
    let arm = right * c + Vec3::Y * s;
    out.push(
        CubeInstance::new(
            centre + arm * 0.073,
            Vec3::new(0.026, 0.017, 0.174),
            Vec3::new(0.46, 0.058, 0.025),
        )
        .with_cylinder()
        .with_orientation(Quat::from_rotation_arc(Vec3::Z, arm))
        .with_light(light[0], light[1]),
    );
    out.push(
        CubeInstance::new(
            centre + normal * 0.008,
            Vec3::new(0.043, 0.043, 0.014),
            Vec3::new(0.37, 0.31, 0.24),
        )
        .with_cylinder()
        .with_orientation(Quat::from_rotation_arc(Vec3::Z, normal))
        .with_light(light[0], light[1]),
    );
}

// Repères du bas des fenêtres dans le modèle, de haut en bas.
const COLUMN_OILS: [(&str, f32); 3] = [
    ("hydrocarbures:naphtha", 11.19),
    ("hydrocarbures:diesel", 7.09),
    ("hydrocarbures:heavy_oil", 2.99),
];
const VAT_OILS: [(&str, f32); 1] = [("hydrocarbures:heavy_oil", 3.94)];

fn oil_fill(
    out: &mut Vec<CubeInstance>,
    foot: Vec3,
    normal: Vec3,
    size: [f32; 2],
    tint: Vec3,
    light: [f32; 2],
) {
    let [width, height] = size;
    if height < 0.001 {
        return;
    }
    out.push(
        CubeInstance::new(
            foot + Vec3::Y * height * 0.5,
            Vec3::new(width, height, 0.003),
            tint * 0.68,
        )
        .with_light(light[0], light[1]),
    );
    let lip = height.min(0.009);
    out.push(
        CubeInstance::new(
            foot + normal * 0.002 + Vec3::Y * (height - lip * 0.5),
            Vec3::new(width, lip, 0.003),
            tint.lerp(Vec3::new(0.81, 0.70, 0.52), 0.37),
        )
        .with_light(light[0], light[1]),
    );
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
                if matches!(gauge, Gauge::Restock) {
                    let face = front(world, cell);
                    let normal = face.as_vec3();
                    let offset = 2.0 / 16.0 + 0.009;
                    if (eye - centre).dot(normal) > offset
                        && !world.is_solid(cell + face)
                        && let Some(ratio) = restock_ratio(view.replica(), cell)
                    {
                        let pivot = cell.as_vec3() + Vec3::new(0.5, (16.0 - 6.58) / 16.0, 0.5);
                        let (sky, block) = world.light(cell + face);
                        needle(
                            out,
                            pivot + normal * offset,
                            normal,
                            ratio,
                            [f32::from(sky) / 15.0, f32::from(block) / 15.0],
                        );
                    }
                    continue;
                }
                let Some(caps) = view
                    .replica()
                    .block_entity(cell)
                    .and_then(|e| e.caps.as_ref())
                else {
                    continue;
                };
                if matches!(gauge, Gauge::OilColumn | Gauge::OilVat) {
                    let (tanks, markers, width, height, depth): (_, &[_], _, _, _) =
                        if matches!(gauge, Gauge::OilColumn) {
                            (
                                caps.tanks.get(1..).unwrap_or_default(),
                                &COLUMN_OILS,
                                4.12,
                                1.57,
                                3.0,
                            )
                        } else {
                            (caps.tanks.as_slice(), &VAT_OILS, 3.48, 5.0, 2.5)
                        };
                    for &(key, bottom) in markers {
                        let tanks = tanks.iter().filter(|t| t.fluid.as_deref() == Some(key));
                        let capacity = tanks.clone().map(|t| t.capacity).max().unwrap_or(0);
                        let amount = tanks.map(|t| t.amount).fold(0, u32::saturating_add);
                        if capacity == 0 || amount == 0 {
                            continue;
                        }
                        let Some(fluid) = world.fluids().and_then(|fluids| fluids.get(key)) else {
                            continue;
                        };
                        let (r, g, b, _) = fluid.color;
                        let ratio = (amount as f32 / capacity as f32).min(1.0);
                        let base = cell.as_vec3() + Vec3::new(0.5, bottom / 16.0, 0.5);
                        let offset = (8.0 - depth) / 16.0 + 0.004;
                        for face in [IVec3::NEG_Z, IVec3::Z] {
                            let normal = face.as_vec3();
                            if (eye - base).dot(normal) <= offset || world.is_solid(cell + face) {
                                continue;
                            }
                            let (sky, block) = world.light(cell + face);
                            oil_fill(
                                out,
                                base + normal * offset,
                                normal,
                                [width / 16.0, height / 16.0 * ratio],
                                Vec3::new(r, g, b),
                                [f32::from(sky) / 15.0, f32::from(block) / 15.0],
                            );
                        }
                    }
                    continue;
                }
                if matches!(gauge, Gauge::SightGlass | Gauge::LyingTank) {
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
                    let facing = front(world, cell);
                    let (faces, bottom, window): (&[IVec3], _, _) =
                        if matches!(gauge, Gauge::LyingTank) {
                            (&[facing, -facing], 5.34 / 16.0, TANK_WINDOW)
                        } else {
                            (
                                &[IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z],
                                SIGHT_BOTTOM,
                                SIPHON_WINDOW,
                            )
                        };
                    let base = cell.as_vec3() + Vec3::new(0.5, bottom, 0.5);
                    for &face in faces {
                        let normal = face.as_vec3();
                        if (eye - base).dot(normal) > SIGHT_OFFSET && !world.is_solid(cell + face) {
                            let foot = base + normal * (SIGHT_OFFSET + 0.003);
                            liquid(
                                out,
                                foot,
                                normal,
                                window,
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
