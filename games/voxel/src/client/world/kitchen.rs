//! Ce qui se voit dans une marmite ouverte, d'après les cases et le réservoir répliqués.

use std::collections::HashMap;

use engine_render::CubeInstance;
use engine_voxel::{
    BlockEntity, BlockRegistry, CHUNK_SIZE, Chunk, ItemRegistry, World, processor_progress,
};
use glam::{IVec3, Vec3};

const POT: &str = "cuisine:pot";
const REACH: f32 = 34.0;
const FLOOR: f32 = 2.0 / 16.0;
const LIP: f32 = 12.0 / 16.0;
const OPENING: f32 = 10.0 / 16.0;

#[derive(Default)]
pub(super) struct Kitchen {
    chunks: HashMap<IVec3, Vec<IVec3>>,
}

impl Kitchen {
    pub(super) fn read_chunk(&mut self, pos: IVec3, chunk: &Chunk, registry: &BlockRegistry) {
        let side = CHUNK_SIZE;
        let origin = World::chunk_origin(pos);
        let cells: Vec<_> = chunk
            .block_entities()
            .filter_map(|(i, _)| {
                let (x, y, z) = (i % side, i / (side * side), i / side % side);
                (registry.def(chunk.get(x, y, z)).key == POT)
                    .then_some(origin + IVec3::new(x as i32, y as i32, z as i32))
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

#[derive(Clone, Copy)]
struct Ingredient {
    color: Vec3,
    shape: Vec3,
}

impl Ingredient {
    fn new(key: &str, color: [f32; 3]) -> Self {
        let shape = if key.contains("cabbage") || key.contains("sliced_fruit") {
            Vec3::new(0.102, 0.020, 0.068)
        } else if key.contains("fillet") {
            Vec3::new(0.147, 0.027, 0.078)
        } else if key.contains("flour") || key.contains("berries") || key.contains("nut") {
            Vec3::new(0.054, 0.043, 0.049)
        } else {
            Vec3::new(0.080, 0.059, 0.074)
        };
        Self {
            color: Vec3::from_array(color),
            shape,
        }
    }
}

struct Contents {
    surface: Option<(f32, Vec3)>,
    ingredients: [Option<Ingredient>; 4],
    cooking: bool,
}

impl Contents {
    fn read(
        entity: &BlockEntity,
        world: &World,
        cell: IVec3,
        items: &ItemRegistry,
    ) -> Option<Self> {
        let caps = entity.caps.as_deref()?;
        let mut ingredients = [None; 4];
        if let Some(inventory) = &caps.inventory {
            for (show, slot) in ingredients.iter_mut().zip(&inventory.slots) {
                *show = slot.as_ref().and_then(|stack| {
                    let def = items.get(items.id(&stack.item)?);
                    Some(Ingredient::new(&stack.item, def.color))
                });
            }
        }
        let surface = caps.tanks.first().and_then(|tank| {
            let fluid = tank.fluid.as_deref()?;
            if tank.amount == 0 || tank.capacity == 0 {
                return None;
            }
            let ratio = (tank.amount as f32 / tank.capacity as f32).clamp(0.0, 1.0);
            let tint = if fluid == "core:water" && ingredients.iter().any(Option::is_some) {
                let broth = Vec3::new(0.34, 0.19, 0.064);
                let tint = ingredients
                    .iter()
                    .flatten()
                    .map(|i| i.color)
                    .reduce(|a, b| a.lerp(b, 0.35))
                    .unwrap_or(broth);
                broth.lerp(tint, 0.19)
            } else if fluid == "core:water" {
                Vec3::new(0.13, 0.26, 0.35)
            } else {
                let (r, g, b, _) = world.fluids()?.get(fluid)?.color;
                Vec3::new(r, g, b)
            };
            Some((ratio, tint))
        });
        let beneath = world.block(cell - IVec3::Y);
        let cooking = processor_progress(entity) > 0.0 && world.registry().def(beneath).heat > 0;
        Some(Self {
            surface,
            ingredients,
            cooking,
        })
    }

    fn draw(&self, out: &mut Vec<CubeInstance>, origin: Vec3, light: [f32; 2], time: f32) {
        let height = self.surface.map_or(FLOOR, |(amount, _)| {
            FLOOR + (LIP - FLOOR - 0.060) * amount.powf(0.64)
        });
        let top = origin + Vec3::new(0.5, height, 0.5);
        let add_light = |p: CubeInstance| p.with_light(light[0], light[1]);
        if let Some((_, tint)) = self.surface {
            let span = OPENING - 0.003;
            out.push(add_light(CubeInstance::new(
                top,
                Vec3::new(span, 0.009, span),
                tint,
            )));
            let band = if self.cooking {
                (time * 2.4).sin() * 0.056
            } else {
                0.0
            };
            out.push(add_light(CubeInstance::new(
                top + Vec3::new(0.026 + band, 0.006, -0.162),
                Vec3::new(0.33, 0.003, 0.016),
                tint.lerp(Vec3::splat(0.91), 0.21),
            )));
            if self.cooking {
                for (i, (x, z)) in [(-0.15, 0.10), (0.18, 0.05), (-0.07, -0.17)]
                    .into_iter()
                    .enumerate()
                {
                    let wave = (time * 1.37 + i as f32 * 0.62).fract();
                    let swell = (std::f32::consts::PI * wave).sin().max(0.0);
                    if swell > 0.12 {
                        let spot = top + Vec3::new(x, 0.013 + 0.013 * swell, z);
                        out.push(add_light(CubeInstance::new(
                            spot,
                            Vec3::new(0.051 * swell, 0.021 * swell, 0.051 * swell),
                            tint.lerp(Vec3::ONE, 0.42),
                        )));
                    }
                }
            }
        }

        for (i, ingredient) in self.ingredients.iter().enumerate() {
            let Some(ingredient) = ingredient else {
                continue;
            };
            let (x, z) = [(-0.13, -0.11), (0.14, 0.10), (-0.11, 0.14), (0.12, -0.15)][i];
            for j in 0..3 {
                let phase = time * 2.2 + i as f32 * 1.5 + j as f32 * 1.9;
                let drift = if self.cooking {
                    phase.sin() * 0.017
                } else {
                    0.0
                };
                let delta = Vec3::new(
                    x + (x * 0.21 + 0.019) * j as f32 + drift,
                    ingredient.shape.y * 0.26 + drift.abs() * 0.38,
                    z * (1.0 - j as f32 * 0.25) - 0.039 * j as f32,
                );
                let piece = CubeInstance::new(
                    top + delta,
                    ingredient.shape * (1.03 - 0.11 * j as f32),
                    ingredient.color.lerp(Vec3::new(0.82, 0.59, 0.34), 0.13),
                )
                .with_yaw((j + i) as f32 * 0.57);
                out.push(add_light(piece));
            }
        }

        if self.cooking {
            for i in 0..6 {
                let age = (time * 0.68 + i as f32 / 6.0).fract();
                let (sin, cos) = (i as f32 * 2.4 + age).sin_cos();
                let drift = 0.07 + age * 0.18;
                let pos = Vec3::new(cos * drift, LIP - height - 0.065 + age * 0.86, sin * drift);
                let mut steam = add_light(
                    CubeInstance::new(
                        top + pos,
                        Vec3::splat(0.135 + age * 0.30),
                        Vec3::new(0.83, 0.84, 0.82),
                    )
                    .with_soft_particle(),
                );
                steam.opacity = (age * 5.0).min(1.0) * (1.0 - age).powi(2) * 0.48;
                out.push(steam);
            }
        }
    }
}

impl crate::VoxelGame {
    pub(crate) fn draw_kitchen(&self, out: &mut Vec<CubeInstance>) {
        let view = &self.client.view;
        let world = view.world();
        let items = &self.client.content.items;
        let eye = self.client.camera.position;
        let time = self.client.renderer.time;
        let limit = out.len() + 2048;
        for &cell in view.kitchen.chunks.values().flatten() {
            let origin = cell.as_vec3();
            if origin.distance_squared(eye) > REACH * REACH {
                continue;
            }
            if out.len() >= limit {
                return;
            }
            let contents = view
                .replica()
                .block_entity(cell)
                .and_then(|entity| Contents::read(entity, world, cell, items));
            if let Some(contents) = contents {
                let (sky, block) = world.light(cell + IVec3::Y);
                let phase =
                    (cell.x.wrapping_mul(3) ^ cell.y ^ cell.z.wrapping_mul(7)).rem_euclid(37);
                contents.draw(
                    out,
                    origin,
                    [f32::from(sky) / 15.0, f32::from(block) / 15.0],
                    time + phase as f32 * 0.11,
                );
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_cooking_pot_emits_steam_and_the_liquid_stays_below_its_rim() {
        let mut pot = Contents {
            surface: Some((1.0, Vec3::splat(0.4))),
            ingredients: [None; 4],
            cooking: false,
        };
        let mut cold = Vec::new();
        pot.draw(&mut cold, Vec3::ZERO, [1.0, 0.0], 0.33);
        assert!(cold.iter().all(|p| p.opacity == 1.0 && p.center[1] < LIP));

        pot.cooking = true;
        let mut cooking = Vec::new();
        pot.draw(&mut cooking, Vec3::ZERO, [1.0, 0.0], 0.33);
        assert!(cooking.iter().any(|p| p.center[1] > LIP && p.opacity < 1.0));
    }
}
