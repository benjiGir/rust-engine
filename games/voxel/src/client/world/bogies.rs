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
const SPRING_DETAIL_REACH: f32 = 36.0;
const WHEEL_RADIUS: f32 = engine_voxel::WHEEL_RADIUS;
const WHEEL_Y: f32 = engine_voxel::RAIL_TOP - 1.0 + WHEEL_RADIUS;
const HALF_WHEELBASE: f32 = 0.70;
const HALF_FRAME: f32 = 0.93;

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
    /// Resserre le bogie en travers : 1 sur la grande voie, moins sur la voie étroite.
    squeeze: f32,
}

impl Truck {
    fn point(&self, local: Vec3) -> Vec3 {
        let local = Vec3::new(local.x, local.y, local.z * self.squeeze);
        let rotated = glam::Quat::from_rotation_z(self.pitch) * local;
        self.anchor + engine_voxel::rotate_y(rotated, self.yaw)
    }
}

/// Les textures du châssis et des roues viennent des faces du bloc de bogie.
fn truck(
    truck: &Truck,
    layers: [u32; 2],
    light: [f32; 2],
    details: bool,
    out: &mut Vec<CubeInstance>,
) {
    const FRAME: Vec3 = Vec3::new(0.75, 0.79, 0.85);
    const STEEL: Vec3 = Vec3::new(0.32, 0.36, 0.41);
    const CAST: Vec3 = Vec3::new(0.15, 0.17, 0.20);
    const TREAD: Vec3 = Vec3::new(0.36, 0.40, 0.44);
    const SPRING: Vec3 = Vec3::new(0.24, 0.27, 0.31);

    // Seules les pièces longues en travers (essieux, traverse) se raccourcissent avec la voie.
    let across = |size: Vec3| {
        let long = size.z > 1.0;
        Vec3::new(
            size.x,
            size.y,
            if long { size.z * truck.squeeze } else { size.z },
        )
    };
    let mut beam = |center, size: Vec3, tint, tilt| {
        let size = across(size);
        out.push(
            CubeInstance::new(truck.point(center), size, tint)
                .with_yaw(truck.yaw)
                .with_swing(truck.pitch + tilt, 0.0)
                .with_surface([layers[0]; 3], Vec3::ZERO, size.min(Vec3::ONE), false, 1.0)
                .with_light(light[0], light[1]),
        );
    };
    // La crapaudine rattache le bogie à la caisse ; la traverse porte sur les ressorts.
    beam(
        Vec3::new(0.0, 0.085, 0.0),
        Vec3::new(0.65, 0.17, 0.64),
        FRAME,
        0.0,
    );
    beam(
        Vec3::new(0.0, -0.055, 0.0),
        Vec3::new(0.58, 0.16, 0.57),
        FRAME,
        0.0,
    );
    beam(
        Vec3::new(0.0, -0.17, 0.0),
        Vec3::new(0.56, 0.15, 1.97),
        FRAME,
        0.0,
    );
    for side in [-1.0, 1.0] {
        let z = side * HALF_FRAME;
        beam(
            Vec3::new(0.0, -0.265, z),
            Vec3::new(2.04, 0.16, 0.17),
            FRAME,
            0.0,
        );
        beam(
            Vec3::new(0.0, -0.179, z),
            Vec3::new(2.06, 0.034, 0.22),
            Vec3::ONE,
            0.0,
        );
        beam(
            Vec3::new(0.0, -0.58, z),
            Vec3::new(0.54, 0.09, 0.20),
            FRAME,
            0.0,
        );
        for end in [-1.0, 1.0] {
            let x = end * HALF_WHEELBASE;
            // Contrefiches laissant voir le vide et les ressorts sous la traverse.
            beam(
                Vec3::new(0.455 * end, -0.455, z),
                Vec3::new(0.50, 0.103, 0.155),
                FRAME,
                end * 0.50,
            );
            beam(
                Vec3::new(x, -0.35, z),
                Vec3::new(0.33, 0.09, 0.21),
                FRAME,
                0.0,
            );
            beam(
                Vec3::new(x, WHEEL_Y, 0.915 * side),
                Vec3::new(0.28, 0.208, 0.18),
                Vec3::ONE,
                0.0,
            );
            // Patin de frein au bord du bandage, juste à l'intérieur du châssis.
            beam(
                Vec3::new(x - end * 0.268, WHEEL_Y + 0.10, 0.76 * side),
                Vec3::new(0.068, 0.16, 0.145),
                FRAME,
                end * -0.35,
            );
        }
    }

    let mut round = |center, radius: f32, depth: f32, tint, texture, spin| {
        let size = across(Vec3::new(2.0 * radius, 2.0 * radius, depth));
        out.push(
            CubeInstance::new(truck.point(center), size, tint)
                .with_yaw(truck.yaw)
                .with_swing(truck.pitch + spin, 0.0)
                .with_surface(texture, Vec3::ZERO, Vec3::ONE, false, 1.0)
                .with_light(light[0], light[1])
                .with_cylinder(),
        );
    };
    for x in [-HALF_WHEELBASE, HALF_WHEELBASE] {
        round(
            Vec3::new(x, WHEEL_Y, 0.0),
            0.072,
            1.68,
            CAST,
            [0; 3],
            -truck.roll,
        );
        for side in [-1.0, 1.0] {
            // Le boudin, côté intérieur, descend le long du rail sans entrer dans son champignon.
            let z = engine_voxel::HALF_GAUGE;
            round(
                Vec3::new(x, WHEEL_Y, z * side),
                WHEEL_RADIUS,
                0.148,
                TREAD,
                [0; 3],
                -truck.roll,
            );
            round(
                Vec3::new(x, WHEEL_Y, (z - 0.086) * side),
                WHEEL_RADIUS + 0.022,
                0.034,
                STEEL,
                [0; 3],
                -truck.roll,
            );
            round(
                Vec3::new(x, WHEEL_Y, (z + 0.076) * side),
                WHEEL_RADIUS - 0.037,
                0.027,
                Vec3::ONE,
                [layers[1]; 3],
                -truck.roll,
            );
            round(
                Vec3::new(x, WHEEL_Y, (z - 0.104) * side),
                WHEEL_RADIUS - 0.047,
                0.016,
                FRAME,
                [layers[1]; 3],
                -truck.roll,
            );
            round(
                Vec3::new(x, WHEEL_Y, 1.014 * side),
                0.093,
                0.044,
                CAST,
                [0; 3],
                0.0,
            );
            round(
                Vec3::new(x, WHEEL_Y, 1.038 * side),
                0.057,
                0.018,
                STEEL,
                [0; 3],
                0.0,
            );
        }
    }

    for side in [-1.0, 1.0] {
        for x in [-0.134, 0.134] {
            let at = Vec3::new(x, -0.531, HALF_FRAME * side);
            if details {
                coil(truck, at, SPRING, light, out);
            } else {
                out.push(
                    CubeInstance::new(
                        truck.point(at + Vec3::Y * 0.106),
                        Vec3::new(0.13, 0.23, 0.13),
                        SPRING,
                    )
                    .with_yaw(truck.yaw)
                    .with_swing(truck.pitch, 0.0)
                    .with_light(light[0], light[1]),
                );
            }
        }
    }
}

/// Le fil du ressort est visible entre la traverse et sa semelle.
fn coil(truck: &Truck, base: Vec3, color: Vec3, light: [f32; 2], out: &mut Vec<CubeInstance>) {
    const PER_TURN: usize = 6;
    const SEGMENTS: usize = 3 * PER_TURN;
    let point = |i| {
        let angle = std::f32::consts::TAU * i as f32 / PER_TURN as f32;
        let (sin, cos) = angle.sin_cos();
        truck.point(base + Vec3::new(cos * 0.077, 0.21 * i as f32 / SEGMENTS as f32, sin * 0.077))
    };
    let mut start = point(0);
    for i in 1..=SEGMENTS {
        let end = point(i);
        let direction = end - start;
        out.push(
            CubeInstance::new(
                (start + end) * 0.5,
                Vec3::new(direction.length() + 0.018, 0.035, 0.035),
                color,
            )
            .with_yaw(direction.z.atan2(direction.x))
            .with_swing(direction.y.atan2(direction.x.hypot(direction.z)), 0.0)
            .with_light(light[0], light[1]),
        );
        start = end;
    }
}

fn light_at(world: &World, at: Vec3) -> [f32; 2] {
    let (sky, block) = world.light(at.floor().as_ivec3());
    [f32::from(sky) / 15.0, f32::from(block) / 15.0]
}

/// Le bogie dont le bloc est en `cell` roule-t-il sur la voie étroite ? Alors il se resserre.
fn squeeze_on(world: &World, cell: IVec3) -> f32 {
    if engine_voxel::track_is_narrow(world.registry(), world.block(cell - IVec3::Y)) {
        engine_voxel::NARROW_HALF_GAUGE / engine_voxel::HALF_GAUGE
    } else {
        1.0
    }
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
            let distance = anchor.distance(eye);
            if distance > REACH {
                continue;
            }
            let axis = engine_voxel::track_axis(registry, world.block(cell - IVec3::Y));
            let unit = Heading::new(axis.unwrap_or(2)).unit();
            let placed = Truck {
                anchor,
                yaw: unit.y.atan2(unit.x),
                pitch: 0.0,
                roll: 0.0,
                squeeze: squeeze_on(world, cell),
            };
            truck(
                &placed,
                layers(world.block(cell)),
                light_at(world, anchor),
                distance < SPRING_DETAIL_REACH,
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
                    squeeze: squeeze_on(world, (anchor + Vec3::Y * 0.1).floor().as_ivec3()),
                };
                let light = light_at(world, anchor + Vec3::Y * 0.5);
                truck(
                    &carried,
                    layers(grid.world().block(cell)),
                    light,
                    anchor.distance(eye) < SPRING_DETAIL_REACH,
                    out,
                );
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
            squeeze: 1.0,
        };
        truck(&level, [1, 2], [1.0, 0.0], true, &mut out);
        let wheels: Vec<_> = out
            .iter()
            .filter(|p| p.is_cylinder() && p.size[0] == 2.0 * WHEEL_RADIUS)
            .collect();
        assert_eq!(wheels.len(), 4);
        for wheel in wheels {
            let rail = 10.0 + engine_voxel::RAIL_TOP;
            let lowest = wheel.center[1] - WHEEL_RADIUS;
            assert!((lowest - rail).abs() < 1e-5, "{lowest} contre {rail}");
            assert!(((wheel.center[2] - 0.5).abs() - engine_voxel::HALF_GAUGE).abs() < 1e-5);
        }
    }
}
