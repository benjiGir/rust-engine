//! Les bogies à l'écran : sous chaque bloc de bogie, posé sur la voie ou à bord d'une voiture,
//! le châssis et les roues descendent jusqu'aux rails. Sous une voiture, chacun pivote avec la
//! voie et ses roues tournent.

use std::collections::HashMap;

use engine_render::CubeInstance;
use engine_voxel::{BOGIE, BlockRegistry, CHUNK_SIZE, Chunk, GridId, Heading, SubGrid, World};
use glam::{IVec3, Quat, Vec3};
use voxel_sim::net::entities::NetId;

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
    /// La bascule de la voiture : nulle sur la voie, celle de la caisse une fois couchée.
    lie: Quat,
    /// Resserre le bogie en travers : 1 sur la grande voie, moins sur la voie étroite.
    squeeze: f32,
}

impl Truck {
    fn point(&self, local: Vec3) -> Vec3 {
        let local = Vec3::new(local.x, local.y, local.z * self.squeeze);
        let rotated = Quat::from_rotation_z(self.pitch) * local;
        self.anchor + self.lie * engine_voxel::rotate_y(rotated, self.yaw)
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
    const TREAD: Vec3 = Vec3::new(0.26, 0.29, 0.32);
    const SPRING: Vec3 = Vec3::new(0.16, 0.19, 0.22);

    // Seules les pièces longues en travers (essieux, traverse) se raccourcissent avec la voie.
    let across = |size: Vec3| {
        let long = size.z > 1.0;
        Vec3::new(
            size.x,
            size.y,
            if long { size.z * truck.squeeze } else { size.z },
        )
    };
    // Les pièces d'un même essieu gardent leur déport par rapport au bandage
    // et leur épaisseur. Seule la distance entre les deux roues diminue.
    let wheel_side = |side, offset| (engine_voxel::HALF_GAUGE + offset / truck.squeeze) * side;
    let mut beam = |center, size: Vec3, tint, tilt| {
        let size = across(size);
        out.push(
            CubeInstance::new(truck.point(center), size, tint)
                .with_yaw(truck.yaw)
                .with_swing(truck.pitch + tilt, 0.0)
                .with_surface([layers[0]; 3], Vec3::ZERO, size.min(Vec3::ONE), false, 1.0)
                .with_orientation(truck.lie)
                .with_light(light[0], light[1]),
        );
    };
    // La selle et sa traverse reprennent la largeur du cadre juste sous le pivot.
    beam(
        Vec3::new(0.0, 0.015, 0.0),
        Vec3::new(0.85, 0.27, 1.94),
        FRAME,
        0.0,
    );
    for side in [-1.0, 1.0] {
        let z = side * HALF_FRAME;
        // Longerons au-dessus des bandages. Seules les fusées descendent devant les roues.
        beam(
            Vec3::new(0.0, -0.122, z),
            Vec3::new(2.16, 0.19, 0.17),
            FRAME,
            0.0,
        );
        beam(
            Vec3::new(0.0, -0.019, z),
            Vec3::new(2.19, 0.045, 0.21),
            Vec3::ONE,
            0.0,
        );
        beam(
            Vec3::new(0.0, -0.247, z),
            Vec3::new(0.62, 0.10, 0.23),
            FRAME,
            0.0,
        );
        beam(
            Vec3::new(0.0, -0.566, z),
            Vec3::new(0.57, 0.075, 0.19),
            FRAME,
            0.0,
        );
        for end in [-1.0, 1.0] {
            let x = end * HALF_WHEELBASE;
            beam(
                Vec3::new(0.40 * end, -0.356, z),
                Vec3::new(0.50, 0.08, 0.105),
                FRAME,
                end * 0.80,
            );
            beam(
                Vec3::new(x, -0.275, z),
                Vec3::new(0.20, 0.17, 0.16),
                FRAME,
                0.0,
            );
            beam(
                Vec3::new(x, WHEEL_Y + 0.06, wheel_side(side, 0.165)),
                Vec3::new(0.21, 0.24, 0.18),
                Vec3::ONE,
                0.0,
            );
            // Patin de frein au bord du bandage, juste à l'intérieur du châssis.
            beam(
                Vec3::new(x - end * 0.265, WHEEL_Y + 0.10, wheel_side(side, 0.01)),
                Vec3::new(0.064, 0.13, 0.13),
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
                .with_orientation(truck.lie)
                .with_light(light[0], light[1])
                .with_cylinder(),
        );
    };
    for x in [-HALF_WHEELBASE, HALF_WHEELBASE] {
        round(
            Vec3::new(x, WHEEL_Y, 0.0),
            0.072,
            2.0 * wheel_side(1.0, 0.173),
            CAST,
            [0; 3],
            -truck.roll,
        );
        for side in [-1.0, 1.0] {
            // Le boudin, côté intérieur, descend le long du rail sans entrer dans son champignon.
            round(
                Vec3::new(x, WHEEL_Y, wheel_side(side, 0.0)),
                WHEEL_RADIUS,
                0.148,
                TREAD,
                [0; 3],
                -truck.roll,
            );
            round(
                Vec3::new(x, WHEEL_Y, wheel_side(side, -0.086)),
                WHEEL_RADIUS + 0.022,
                0.034,
                STEEL,
                [0; 3],
                -truck.roll,
            );
            round(
                Vec3::new(x, WHEEL_Y, wheel_side(side, 0.076)),
                WHEEL_RADIUS - 0.037,
                0.027,
                Vec3::ONE,
                [layers[1]; 3],
                -truck.roll,
            );
            round(
                Vec3::new(x, WHEEL_Y, wheel_side(side, -0.104)),
                WHEEL_RADIUS - 0.047,
                0.016,
                FRAME,
                [layers[1]; 3],
                -truck.roll,
            );
            round(
                Vec3::new(x, WHEEL_Y, wheel_side(side, 0.264)),
                0.093,
                0.044,
                CAST,
                [0; 3],
                0.0,
            );
            round(
                Vec3::new(x, WHEEL_Y, wheel_side(side, 0.288)),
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
            const SPRING_HEIGHT: f32 = 0.24;
            if details {
                coil(truck, at, SPRING_HEIGHT, SPRING, light, out);
            } else {
                out.push(
                    CubeInstance::new(
                        truck.point(at + Vec3::Y * (SPRING_HEIGHT * 0.5)),
                        Vec3::new(0.13, SPRING_HEIGHT, 0.13),
                        SPRING,
                    )
                    .with_yaw(truck.yaw)
                    .with_swing(truck.pitch, 0.0)
                    .with_orientation(truck.lie)
                    .with_light(light[0], light[1]),
                );
            }
        }
    }
}

/// Le fil du ressort est visible entre la traverse et sa semelle.
fn coil(
    truck: &Truck,
    base: Vec3,
    height: f32,
    color: Vec3,
    light: [f32; 2],
    out: &mut Vec<CubeInstance>,
) {
    const PER_TURN: usize = 6;
    const SEGMENTS: usize = 3 * PER_TURN;
    let point = |i| {
        let angle = std::f32::consts::TAU * i as f32 / PER_TURN as f32;
        let (sin, cos) = angle.sin_cos();
        truck.point(
            base + Vec3::new(
                cos * 0.077,
                height * i as f32 / SEGMENTS as f32,
                sin * 0.077,
            ),
        )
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

/// Le bogie dont le bloc est en `cell` roule-t-il sur une voie d'un autre écartement ? Alors il se
/// resserre (voie étroite) ou s'élargit (voie large).
fn squeeze_on(world: &World, cell: IVec3) -> f32 {
    let gauge = engine_voxel::track_gauge(world.registry(), world.block(cell - IVec3::Y));
    engine_voxel::half_gauge(gauge) / engine_voxel::HALF_GAUGE
}

impl VoxelGame {
    /// Balance les voitures pour cette image (voir `sway.rs`) ; à bord, le regard suit les
    /// secousses. Rend les poses à remettre ensuite.
    pub(crate) fn sway_cars(&mut self) -> Vec<(NetId, Vec3, Quat)> {
        let view = &mut self.client.view;
        view.sway.begin(self.client.renderer.time);
        let (bogies, sway) = (&mut view.bogies, &mut view.sway);
        let before = view.entities.sway_grids(|grid, yaw_rate| {
            if !bogies.of_car(grid).is_empty() {
                sway.apply(grid, yaw_rate);
            }
        });
        if let Some(deck) = self.client.body.deck() {
            self.client.camera.position.y += self.client.view.sway.bob(deck.grid);
        }
        before
    }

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
                lie: Quat::IDENTITY,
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
                    lie: grid.fallen(),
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
        let path = engine_voxel::segment_path(IVec3::new(0, 10, 0), 2).unwrap();
        for kind in [
            engine_voxel::Gauge::Standard,
            engine_voxel::Gauge::Narrow,
            engine_voxel::Gauge::Wide,
        ] {
            let gauge = engine_voxel::half_gauge(kind);
            let mut pieces = Vec::new();
            let level = Truck {
                anchor: Vec3::new(0.5, 11.0, 0.5),
                yaw: 0.0,
                pitch: 0.0,
                roll: 0.0,
                lie: Quat::IDENTITY,
                squeeze: gauge / engine_voxel::HALF_GAUGE,
            };
            truck(&level, [1, 2], [1.0, 0.0], true, &mut pieces);
            let mut track = Vec::new();
            engine_voxel::track_boxes(&path, kind, &mut track);
            let rail = track
                .iter()
                .find(|piece| piece.rail && piece.center.z > level.anchor.z)
                .unwrap();
            let rail_top = rail.center.y + rail.size.y / 2.0;
            let rail_inner_edge = rail.center.z - level.anchor.z - rail.size.z / 2.0;
            let offset = |piece: &CubeInstance| (piece.center[2] - level.anchor.z).abs();

            let wheels = pieces
                .iter()
                .filter(|p| p.is_cylinder() && p.size[0] == 2.0 * WHEEL_RADIUS);
            assert_eq!(wheels.clone().count(), 4);
            for wheel in wheels {
                assert!((wheel.center[1] - WHEEL_RADIUS - rail_top).abs() < 1e-5);
                assert!((offset(wheel) - gauge).abs() < 1e-5);
            }
            let flanges = pieces
                .iter()
                .filter(|p| p.is_cylinder() && p.size[0] > 2.0 * WHEEL_RADIUS);
            assert_eq!(flanges.clone().count(), 4);
            for flange in flanges {
                assert!(offset(flange) + flange.size[2] / 2.0 < rail_inner_edge);
            }
        }
    }
}
