use std::sync::Arc;

use glam::{IVec3, Vec3};

use super::*;
use crate::grid::GridId;
use crate::motion::ship::ShipInput;
use crate::motion::subgrid::{SubGrid, SubGrids};
use crate::registry::BlockRegistry;
use crate::world::World;

/// Les blocs du jeu, et de quoi voler.
fn registry() -> Arc<BlockRegistry> {
    let mut registry = (*BlockRegistry::builtin()).clone();
    registry
        .add_source(
            "test",
            r#"[
                (id: "test:brazier", name: "Brasero", color: (1,0,0), flight: Brazier),
                (id: "test:cloth", name: "Voile", color: (1,1,1), mass: 0.1),
                (id: "test:rotor", name: "Rotor", color: (0,0,1), boxes: [(from: (2, 2, 0), to: (14, 14, 12))], states: [Facing6], flight: Rotor),
                (id: "test:blade", name: "Pale", color: (0,1,1), mass: 0.2, flight: Blade),
            ]"#,
            "test",
        )
        .unwrap();
    Arc::new(registry)
}

fn put(grid: &mut SubGrid, key: &str, cell: IVec3) {
    let block = grid.registry().id(key).unwrap();
    grid.set_block(cell, block);
}

/// Un brasero sur une planche, sous une cloche de toile de 5 × 5 cases intérieures, haute de
/// `walls`, ouverte en dessous.
fn balloon(walls: i32) -> SubGrid {
    let mut grid = SubGrid::new(GridId(1), registry());
    put(&mut grid, "core:oak_planks", IVec3::ZERO);
    put(&mut grid, "test:brazier", IVec3::Y);
    for y in 2..=3 {
        put(&mut grid, "core:oak_planks", IVec3::new(1, y - 1, 0));
    }
    let floor = 3;
    for x in -3..=3 {
        for z in -3..=3 {
            put(&mut grid, "test:cloth", IVec3::new(x, floor + walls, z));
            if x.abs() == 3 || z.abs() == 3 {
                for y in floor..floor + walls {
                    put(&mut grid, "test:cloth", IVec3::new(x, y, z));
                }
            }
        }
    }
    grid.recenter();
    grid.position = Vec3::new(0.0, 100.0, 0.0);
    grid
}

#[test]
fn an_open_bell_of_cloth_holds_the_air_under_its_top() {
    let grid = balloon(4);
    let held = pocket(&grid);
    assert_eq!(held.cells, 25 * 4);
    assert!((held.center.y - 5.0).abs() < 1e-3, "{:?}", held.center);
}

#[test]
fn a_hole_lets_out_the_air_at_and_below_it() {
    let mut grid = balloon(4);
    grid.set_block(IVec3::new(3, 4, 0), crate::block::BlockId::AIR);
    assert_eq!(pocket(&grid).cells, 25 * 2);
    grid.set_block(IVec3::new(0, 7, 0), crate::block::BlockId::AIR);
    assert_eq!(pocket(&grid).cells, 0);
}

#[test]
fn the_air_warms_while_there_is_fuel_and_leaks_through_a_tear() {
    let mut flight = Flight {
        flame: MAX_FLAME,
        fuel: 1_000.0,
        ..Flight::default()
    };
    for _ in 0..30 * 20 {
        flight.advance(100, 1, 0.05);
    }
    assert!((flight.heat - 100.0).abs() < 0.1, "{}", flight.heat);
    assert!(flight.fuel < 1_000.0 - 250.0);
    flight.advance(40, 1, 0.05);
    assert!(flight.heat <= 40.0);
    flight.fuel = 0.0;
    for _ in 0..60 * 20 {
        flight.advance(40, 1, 0.05);
    }
    assert!(flight.heat < 0.1);
}

fn fly(grids: &mut SubGrids, world: &World, wind: Vec3, seconds: f32) {
    for _ in 0..(seconds * 60.0) as usize {
        grids.step_physics(
            world,
            &|_| true,
            &|_| ShipInput {
                steer: 0.0,
                wind,
                pitch: 0.0,
            },
            1.0 / 60.0,
        );
    }
}

#[test]
fn hot_air_lifts_the_balloon_and_the_wind_carries_it() {
    let mut grid = balloon(4);
    let volume = pocket(&grid).cells as f32;
    grid.flight.heat = volume;
    let mut grids = SubGrids::new(registry());
    grids.insert(grid);
    let world = World::with_registry(registry());
    fly(&mut grids, &world, Vec3::new(3.0, 0.0, 0.0), 8.0);
    let grid = grids.get(GridId(1)).unwrap().borrow();
    assert!(grid.position.y > 102.0, "{}", grid.position);
    assert!(grid.position.x > 2.0, "{}", grid.position);
    assert!(grid.tilt_angle() < 0.35, "{}", grid.tilt_angle());
}

#[test]
fn a_rotor_counts_the_blades_in_its_plane() {
    let mut grid = SubGrid::new(GridId(1), registry());
    let rotor_block = grid.registry().id("test:rotor").unwrap();
    // Face au nord : il pousse vers le sud, ses pales dans le plan x/y.
    grid.set_block(IVec3::ZERO, rotor_block);
    for k in 1..=6 {
        put(&mut grid, "test:blade", IVec3::new(k, 0, 0));
    }
    put(&mut grid, "test:blade", IVec3::new(0, 1, 0));
    put(&mut grid, "test:blade", IVec3::new(0, 0, 1));
    let found = rotor(&grid, IVec3::ZERO);
    assert_eq!(found.blades, MAX_ARM as u8 + 1);
    assert_eq!(found.thrust, IVec3::Z);
    assert!(!found.lifting());
}
