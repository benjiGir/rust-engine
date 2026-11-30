//! Les bogies à l'écran : sous chaque bloc de bogie, posé sur la voie ou à bord d'une voiture,
//! le châssis et les roues descendent jusqu'aux rails. Sous une voiture, chacun pivote avec la
//! voie et ses roues tournent.

use std::collections::HashMap;

use engine_render::CubeInstance;
use engine_voxel::{BOGIE, BlockRegistry, CHUNK_SIZE, Chunk, GridId, Heading, SubGrid, World};
use glam::{IVec3, Vec3};

use crate::VoxelGame;

/// Au-delà, un bogie ne se dessine plus.
const REACH: f32 = 128.0;
/// Le centre d'une roue, sous le bas du bloc de bogie : posée sur le rail.
const WHEEL_Y: f32 = -0.49;
/// Le côté du carré dont deux, croisés, font une roue.
const WHEEL: f32 = 0.44;

#[derive(Default)]
pub struct Bogies {
    /// Les bogies posés dans les chunks reçus.
    chunks: HashMap<IVec3, Vec<IVec3>>,
    /// Les cases de bogie de chaque structure, et la version de ses blocs.
    cars: HashMap<GridId, (u64, Vec<IVec3>)>,
}

fn is_bogie(registry: &BlockRegistry, block: engine_voxel::BlockId) -> bool {
    registry.def(block).behavior.as_deref() == Some(BOGIE)
}

impl Bogies {
    /// Un chunk reçu ou changé.
    pub fn read_chunk(&mut self, pos: IVec3, chunk: &Chunk, registry: &BlockRegistry) {
        let side = CHUNK_SIZE;
        let found: Vec<IVec3> = chunk
            .block_entities()
            .filter_map(|(index, _)| {
                let (x, y, z) = (index % side, index / (side * side), index / side % side);
                is_bogie(registry, chunk.get(x, y, z))
                    .then(|| World::chunk_origin(pos) + IVec3::new(x as i32, y as i32, z as i32))
            })
            .collect();
        if found.is_empty() {
            self.chunks.remove(&pos);
        } else {
            self.chunks.insert(pos, found);
        }
    }

    pub fn forget_chunk(&mut self, pos: IVec3) {
        self.chunks.remove(&pos);
    }

    /// Les cases de bogie d'une structure, de l'avant vers l'arrière.
    fn of_car(&mut self, grid: &SubGrid) -> &[IVec3] {
        let fresh = self
            .cars
            .get(&grid.id)
            .is_some_and(|(revision, _)| *revision == grid.revision());
        if !fresh {
            let registry = grid.world().registry();
            let mut cells: Vec<IVec3> = grid
                .cells()
                .filter(|&c| is_bogie(registry, grid.world().block(c)))
                .collect();
            let ahead = |c: &IVec3| c.as_vec3().dot(grid.nose);
            cells.sort_by(|a, b| ahead(b).total_cmp(&ahead(a)));
            self.cars.insert(grid.id, (grid.revision(), cells));
        }
        &self.cars[&grid.id].1
    }
}

/// Où et comment dessiner un bogie : le bas de son bloc, son cap, son penchant et ses roues.
struct Truck {
    anchor: Vec3,
    yaw: f32,
    pitch: f32,
    roll: f32,
}

/// Les pièces d'un bogie. `layers` : les textures du châssis et des roues.
fn truck(truck: &Truck, layers: [u32; 2], light: [f32; 2], out: &mut Vec<CubeInstance>) {
    let (sin, cos) = truck.pitch.sin_cos();
    let mut part = |at: Vec3, size: Vec3, wheel: bool, turn: f32| {
        let leaned = Vec3::new(at.x * cos - at.y * sin, at.x * sin + at.y * cos, at.z);
        let center = truck.anchor + engine_voxel::rotate_y(leaned, truck.yaw);
        let layer = layers[usize::from(wheel)];
        out.push(
            CubeInstance::new(center, size, Vec3::ONE)
                .with_yaw(truck.yaw)
                .with_swing(truck.pitch + turn, 0.0)
                .with_surface([layer; 3], Vec3::ZERO, size.min(Vec3::ONE), false, 1.0)
                .with_light(light[0], light[1]),
        );
    };
    // Le pivot et la traverse.
    part(
        Vec3::new(0.0, -0.06, 0.0),
        Vec3::new(0.34, 0.14, 0.34),
        false,
        0.0,
    );
    part(
        Vec3::new(0.0, -0.19, 0.0),
        Vec3::new(0.5, 0.16, 1.96),
        false,
        0.0,
    );
    for side in [-1.0, 1.0] {
        part(
            Vec3::new(0.0, -0.36, 0.93 * side),
            Vec3::new(1.7, 0.18, 0.12),
            false,
            0.0,
        );
    }
    for end in [-0.55, 0.55] {
        part(
            Vec3::new(end, WHEEL_Y, 0.0),
            Vec3::new(0.12, 0.12, 1.74),
            false,
            -truck.roll,
        );
        for side in [-1.0, 1.0] {
            let at = Vec3::new(end, WHEEL_Y, engine_voxel::HALF_GAUGE * side);
            for (offset, width) in [(0.0, 0.13), (std::f32::consts::FRAC_PI_4, 0.12)] {
                part(
                    at,
                    Vec3::new(WHEEL, WHEEL, width),
                    true,
                    offset - truck.roll,
                );
            }
        }
    }
}

fn light_at(world: &World, at: Vec3) -> [f32; 2] {
    let (sky, block) = world.light(at.floor().as_ivec3());
    [f32::from(sky) / 15.0, f32::from(block) / 15.0]
}

impl VoxelGame {
    pub(crate) fn draw_bogies(&mut self, out: &mut Vec<CubeInstance>) {
        let eye = self.client.camera.position;
        let view = &mut self.client.view;
        let world = view.replica.world();
        let registry = world.registry();
        let layers = |block| {
            let textures = registry.def(block).face_textures;
            [textures[1], textures[2]]
        };
        // Posés dans le monde : tournés comme le tronçon dessous.
        for &cell in view.bogies.chunks.values().flatten() {
            let anchor = cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
            if anchor.distance(eye) > REACH {
                continue;
            }
            let axis = engine_voxel::track_axis(registry, world.block(cell - IVec3::Y));
            let unit = Heading::new(axis.unwrap_or(2)).unit();
            let placed = Truck {
                anchor,
                yaw: unit.y.atan2(unit.x),
                pitch: 0.0,
                roll: 0.0,
            };
            truck(
                &placed,
                layers(world.block(cell)),
                light_at(world, anchor),
                out,
            );
        }
        // Sous les voitures.
        for grid in view.entities.grids() {
            if grid.nose == Vec3::ZERO || grid.position.distance(eye) > REACH {
                continue;
            }
            let heading = grid.nose.z.atan2(grid.nose.x) + grid.yaw;
            for (index, &cell) in view.bogies.of_car(grid).iter().enumerate() {
                let anchor = grid.to_world(cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5));
                let carried = Truck {
                    anchor,
                    yaw: heading + grid.swivel[index.min(1)],
                    pitch: grid.pitch,
                    roll: grid.roll,
                };
                let light = light_at(world, anchor + Vec3::Y * 0.5);
                truck(&carried, layers(grid.world().block(cell)), light, out);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wheels_sit_on_the_rails() {
        let mut out = Vec::new();
        let level = Truck {
            anchor: Vec3::new(0.5, 11.0, 0.5),
            yaw: 0.0,
            pitch: 0.0,
            roll: 0.0,
        };
        truck(&level, [1, 2], [1.0, 0.0], &mut out);
        // Le bas d'une roue droite touche le dessus d'un rail posé dans la case du dessous.
        let lowest = out
            .iter()
            .filter(|p| p.size[0] == WHEEL && p.size[2] == 0.13)
            .map(|p| p.center[1] - WHEEL / 2.0)
            .fold(f32::MAX, f32::min);
        let rail = 10.0 + engine_voxel::RAIL_TOP;
        assert!((lowest - rail).abs() < 0.08, "{lowest} contre {rail}");
    }
}
