use glam::{IVec3, Vec3};

use crate::grid::GridId;
use crate::motion::air::testing::{put, registry};
use crate::motion::ship::ShipInput;
use crate::motion::subgrid::{SubGrid, SubGrids};
use crate::world::World;

/// Un avion sans moteur qui regarde vers le sud (+z) : un fuselage, des ailes, une queue.
/// La variante par défaut regarde le nord, son bord d'attaque est donc au sud.
fn plane() -> SubGrid {
    let mut grid = SubGrid::new(GridId(1), registry());
    for z in -4..=3 {
        put(&mut grid, "core:oak_planks", IVec3::new(0, 0, z));
    }
    for x in 1..=5 {
        for z in -1..=1 {
            put(&mut grid, "test:wing", IVec3::new(x, 0, z));
            put(&mut grid, "test:wing", IVec3::new(-x, 0, z));
        }
    }
    for x in [-1, 1] {
        put(&mut grid, "test:elevator", IVec3::new(x, 0, -4));
    }
    put(&mut grid, "test:fin", IVec3::new(0, 1, -4));
    grid.recenter();
    grid.position = Vec3::new(0.0, 150.0, 0.0);
    grid
}

fn fly(grids: &mut SubGrids, pitch: f32, seconds: f32) {
    let world = World::with_registry(registry());
    for _ in 0..(seconds * 60.0) as usize {
        grids.step_physics(
            &world,
            &|_| true,
            &|_| ShipInput {
                steer: 0.0,
                wind: Vec3::ZERO,
                pitch,
            },
            1.0 / 60.0,
        );
    }
}

/// La hauteur et le penchant après `seconds` de vol lancé à 14 blocs/s.
fn launched(pitch: f32, seconds: f32) -> (Vec3, f32, Vec3) {
    let mut grid = plane();
    grid.velocity = Vec3::new(0.0, 0.0, 14.0);
    let mut grids = SubGrids::new(registry());
    grids.insert(grid);
    fly(&mut grids, pitch, seconds);
    let grid = grids.get(GridId(1)).unwrap().borrow();
    (grid.position, grid.tilt_angle(), grid.attitude() * Vec3::Z)
}

#[test]
fn a_launched_plane_glides_instead_of_dropping() {
    let (position, tilt, _) = launched(0.0, 3.0);
    // Sans portance, il tomberait de plus de 40 blocs.
    assert!(position.y > 135.0, "{position}");
    assert!(position.z > 15.0, "{position}");
    assert!(tilt < 0.5, "{tilt}");
}

#[test]
fn the_stick_raises_and_lowers_the_nose() {
    let (up, _, nose_up) = launched(1.0, 1.5);
    let (down, _, nose_down) = launched(-1.0, 1.5);
    assert!(nose_up.y > -0.1, "{nose_up}");
    assert!(nose_down.y < nose_up.y - 0.25, "{nose_up} {nose_down}");
    assert!(up.y > down.y + 2.0, "{up} {down}");
}

#[test]
fn a_crystal_islet_floats_at_the_height_it_holds() {
    let mut grid = SubGrid::new(GridId(1), registry());
    for x in 0..4 {
        for z in 0..4 {
            put(&mut grid, "core:oak_planks", IVec3::new(x, 0, z));
        }
    }
    for (x, z) in [(0, 0), (3, 0), (0, 3), (3, 3)] {
        put(&mut grid, "test:crystal", IVec3::new(x, 1, z));
    }
    grid.recenter();
    grid.position = Vec3::new(0.0, 150.0, 0.0);
    grid.flight.hold = Some(160.0);
    let mut grids = SubGrids::new(registry());
    grids.insert(grid);
    fly(&mut grids, 0.0, 20.0);
    let grid = grids.get(GridId(1)).unwrap().borrow();
    assert!((grid.position.y - 160.0).abs() < 2.5, "{}", grid.position);
    assert!(grid.velocity.length() < 0.3, "{}", grid.velocity);
    assert!(grid.tilt_angle() < 0.05, "{}", grid.tilt_angle());
}
