use glam::{IVec3, Vec3};

use crate::grid::BlockAccess as _;
use crate::grid::GridId;
use crate::motion::air::testing::{put, registry};
use crate::motion::ship::ShipInput;
use crate::motion::subgrid::{SubGrid, SubGrids};
use crate::world::World;

/// Un chariot sur quatre roues, qui regarde vers le sud (+z).
fn cart() -> SubGrid {
    let mut grid = SubGrid::new(GridId(1), registry());
    for x in 0..3 {
        for z in 0..5 {
            put(&mut grid, "core:oak_planks", IVec3::new(x, 1, z));
        }
    }
    for (x, z) in [(0, 0), (2, 0), (0, 4), (2, 4)] {
        put(&mut grid, "test:wheel", IVec3::new(x, 0, z));
    }
    grid.recenter();
    grid
}

/// Un sol plat dont le dessus est à la hauteur 10, avec une rampe de dalles puis un palier plus
/// haut d'un bloc à partir de z = 12.
fn road(ramp: bool) -> World {
    let mut world = World::with_registry(registry());
    let stone = world.registry().id("core:stone").unwrap();
    let slab = world.registry().id("test:slab").unwrap();
    for x in -12..12 {
        for z in -12..60 {
            world.set_block(IVec3::new(x, 9, z), stone);
            if ramp && z >= 12 {
                let top = if z < 14 { slab } else { stone };
                world.set_block(IVec3::new(x, 10, z), top);
            }
        }
    }
    world
}

fn roll(grid: SubGrid, world: &World, steer: f32, seconds: f32) -> (Vec3, f32, f32) {
    let mut grids = SubGrids::new(registry());
    grids.insert(grid);
    for _ in 0..(seconds * 60.0) as usize {
        grids.step_physics(
            world,
            &|_| true,
            &|_| ShipInput {
                steer,
                wind: Vec3::ZERO,
                pitch: 0.0,
            },
            1.0 / 60.0,
        );
    }
    let grid = grids.get(GridId(1)).unwrap().borrow();
    (grid.position, grid.tilt_angle(), grid.yaw)
}

/// Donne aux roues la rotation d'un arbre à 64 tr/min.
fn driven(mut grid: SubGrid, power: i8) -> SubGrid {
    grid.flight.power = power;
    let wheels = crate::motion::air::parts_of(&grid, crate::motion::air::FlightPart::Wheel);
    for cell in wheels {
        let mut entity = crate::BlockEntity::default();
        entity.caps_mut().kinetic = Some(crate::Kinetic {
            speed: 64.0,
            stress_capacity: 0.0,
            stress_impact: 0.0,
            sides: crate::Sides::ALL,
        });
        grid.set_block_entity(cell, Some(entity));
    }
    grid
}

#[test]
fn a_cart_rests_on_its_wheels() {
    let mut grid = cart();
    grid.position = Vec3::new(0.0, 12.0, 0.0);
    let (position, tilt, _) = roll(grid, &road(false), 0.0, 5.0);
    // Le centre des roues se pose à 0,75 du sol.
    let wheel = position.y - (cart().pivot.y - 0.5);
    assert!((wheel - 10.75).abs() < 0.1, "{position}");
    assert!(
        position.x.abs() < 0.2 && position.z.abs() < 0.2,
        "{position}"
    );
    assert!(tilt < 0.05, "{tilt}");
}

#[test]
fn a_driven_cart_climbs_a_ramp_of_one_block() {
    let mut grid = driven(cart(), 4);
    grid.position = Vec3::new(0.0, 11.3, 0.0);
    let (position, tilt, _) = roll(grid, &road(true), 0.0, 5.0);
    assert!(position.z > 20.0, "{position}");
    assert!(position.y > 12.0, "{position}");
    assert!(tilt < 0.2, "{tilt}");
}

#[test]
fn front_wheels_turn_the_cart() {
    let mut grid = driven(cart(), 2);
    grid.position = Vec3::new(0.0, 11.3, 0.0);
    let (_, tilt, right) = roll(grid, &road(false), 1.0, 2.0);
    assert!(right.abs() > 0.5, "{right}");
    assert!(tilt < 0.2, "{tilt}");
}

/// Donne à un bloc la rotation d'un arbre à 64 tr/min.
fn spin(grid: &mut SubGrid, cell: IVec3) {
    let mut entity = crate::BlockEntity::default();
    entity.caps_mut().kinetic = Some(crate::Kinetic {
        speed: 64.0,
        stress_capacity: 0.0,
        stress_impact: 0.0,
        sides: crate::Sides::ALL,
    });
    grid.set_block_entity(cell, Some(entity));
}

/// Un avion à trois roues libres qui regarde vers le sud (+z), tel qu'on le bâtit en jeu : un
/// rotor pousse à la queue, son moteur devant lui, le poste au milieu.
fn plane() -> SubGrid {
    let mut grid = SubGrid::new(GridId(1), registry());
    for z in -3..=3 {
        put(&mut grid, "core:oak_planks", IVec3::new(0, 0, z));
    }
    for x in 1..=5 {
        for z in -1..=1 {
            put(&mut grid, "test:wing", IVec3::new(x, 0, z));
            put(&mut grid, "test:wing", IVec3::new(-x, 0, z));
        }
    }
    for x in [-1, 1] {
        put(&mut grid, "test:elevator", IVec3::new(x, 0, -3));
    }
    put(&mut grid, "test:fin", IVec3::new(0, 1, -3));
    // Le poste, l'assembleur, puis le moteur (lourd) à la queue.
    put(&mut grid, "core:stone", IVec3::new(0, 0, -4));
    put(&mut grid, "core:stone", IVec3::new(0, 1, 0));
    put(&mut grid, "core:oak_planks", IVec3::new(0, 1, 2));
    put(&mut grid, "test:rotor", IVec3::new(0, 0, -5));
    for arm in [IVec3::X, IVec3::NEG_X, IVec3::Y] {
        for k in 1..=2 {
            put(&mut grid, "test:blade", IVec3::new(0, 0, -5) + arm * k);
        }
    }
    for (x, z) in [(-2, 1), (2, 1), (0, -4)] {
        put(&mut grid, "test:wheel", IVec3::new(x, -1, z));
    }
    grid.recenter();
    spin(&mut grid, IVec3::new(0, 0, -5));
    grid.flight.power = 4;
    grid
}

#[test]
fn a_plane_on_wheels_takes_off_from_a_runway() {
    let mut world = World::with_registry(registry());
    let stone = world.registry().id("core:stone").unwrap();
    for x in -12..12 {
        for z in -12..80 {
            world.set_block(IVec3::new(x, 9, z), stone);
        }
    }
    let mut grid = plane();
    grid.position = Vec3::new(0.0, 11.9, 0.0);
    let mut grids = SubGrids::new(registry());
    grids.insert(grid);
    let start = 11.9;
    let mut left_at = None;
    for step in 0..12 * 60 {
        // On roule, puis on tire sur la manche.
        let pitch = if step < 3 * 60 { 0.0 } else { 0.2 };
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
        let grid = grids.get(GridId(1)).unwrap().borrow();
        if left_at.is_none() && grid.position.y > start + 1.5 {
            left_at = Some(grid.position.z);
        }
    }
    let grid = grids.get(GridId(1)).unwrap().borrow();
    assert!(left_at.is_some_and(|z| z < 75.0), "{left_at:?}");
    assert!(grid.position.y > start + 4.0, "{}", grid.position);
    assert!(grid.tilt_angle() < 0.8, "{}", grid.tilt_angle());
}
