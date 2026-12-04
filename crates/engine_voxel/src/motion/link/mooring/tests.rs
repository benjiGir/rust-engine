use glam::{IVec3, Vec3};

use super::*;
use crate::motion::air::testing::{put, registry};
use crate::motion::ship::ShipInput;

const EAST: u8 = 1;
const WEST: u8 = 3;

fn run(grids: &mut SubGrids, world: &World, seconds: f32) {
    for _ in 0..(seconds * 60.0) as usize {
        grids.step_physics(
            world,
            &|_| true,
            &|_| ShipInput {
                steer: 0.0,
                wind: Vec3::ZERO,
                pitch: 0.0,
            },
            1.0 / 60.0,
        );
    }
}

fn mooring(registry: &BlockRegistry, key: &str, facing: u8) -> BlockId {
    registry.variant(registry.id(key).unwrap(), &[facing])
}

/// Une amarre et la planche derrière elle, le centre de l'amarre en `at`.
fn raft(grids: &mut SubGrids, key: &str, facing: u8, at: Vec3) -> GridId {
    let id = grids.create();
    let mut grid = grids.get(id).unwrap().borrow_mut();
    let block = mooring(grid.registry(), key, facing);
    grid.set_block(IVec3::ZERO, block);
    let behind = if facing == EAST { -1 } else { 1 };
    put(&mut grid, "core:oak_planks", IVec3::new(behind, 0, 0));
    grid.recenter();
    let off = at - grid.to_world(Vec3::splat(0.5));
    grid.position += off;
    id
}

fn height(grids: &SubGrids, id: GridId) -> f32 {
    grids.get(id).unwrap().borrow().position.y
}

#[test]
fn a_moored_ship_hangs_from_the_anchored_one_until_let_go() {
    let mut grids = SubGrids::new(registry());
    let quay = raft(
        &mut grids,
        "test:mooring_out",
        EAST,
        Vec3::new(0.5, 30.5, 0.5),
    );
    grids
        .get(quay)
        .unwrap()
        .borrow_mut()
        .set_anchor(Some(IVec3::ZERO));
    let boat = raft(
        &mut grids,
        "test:mooring_in",
        WEST,
        Vec3::new(2.3, 30.5, 0.5),
    );
    let world = World::with_registry(registry());
    // Cliquée sur l'arrivée : le lien est porté par elle.
    let link = grids.moor(boat, IVec3::ZERO, &world).unwrap();
    assert_eq!(link.grid, boat);
    assert!(grids.moored(quay, IVec3::ZERO).is_some());
    assert_eq!(
        grids.moor(quay, IVec3::ZERO, &world),
        Err(MooringMiss::Nothing),
        "déjà prise"
    );
    run(&mut grids, &world, 3.0);
    assert!(
        (height(&grids, boat) - 30.5).abs() < 0.2,
        "{}",
        height(&grids, boat)
    );
    assert!(grids.unmoor(quay, IVec3::ZERO));
    run(&mut grids, &world, 1.0);
    assert!(height(&grids, boat) < 29.0, "{}", height(&grids, boat));
}

#[test]
fn a_ship_moors_to_the_ground_from_either_side() {
    let mut world = World::with_registry(registry());
    let block = mooring(world.registry(), "test:mooring_out", EAST);
    world.set_block(IVec3::new(0, 30, 0), block);
    for from_ground in [false, true] {
        let mut grids = SubGrids::new(registry());
        let boat = raft(
            &mut grids,
            "test:mooring_in",
            WEST,
            Vec3::new(2.0, 30.5, 0.5),
        );
        let link = if from_ground {
            grids.moor(GridId::WORLD, IVec3::new(0, 30, 0), &world)
        } else {
            grids.moor(boat, IVec3::ZERO, &world)
        }
        .unwrap();
        assert_eq!(link.grid, boat);
        run(&mut grids, &world, 3.0);
        assert_eq!(grids.links.0.len(), 1);
        assert!(
            (height(&grids, boat) - 30.5).abs() < 0.2,
            "{}",
            height(&grids, boat)
        );
    }
}

#[test]
fn moorings_must_differ_face_each_other_and_be_close() {
    let world = World::with_registry(registry());
    for (key, facing, at) in [
        ("test:mooring_out", WEST, Vec3::new(2.3, 30.5, 0.5)),
        ("test:mooring_in", EAST, Vec3::new(2.3, 30.5, 0.5)),
        ("test:mooring_in", WEST, Vec3::new(5.0, 30.5, 0.5)),
        ("test:mooring_in", WEST, Vec3::new(2.3, 32.0, 0.5)),
    ] {
        let mut grids = SubGrids::new(registry());
        let first = raft(
            &mut grids,
            "test:mooring_out",
            EAST,
            Vec3::new(0.5, 30.5, 0.5),
        );
        raft(&mut grids, key, facing, at);
        assert_eq!(
            grids.moor(first, IVec3::ZERO, &world),
            Err(MooringMiss::Nothing),
            "{key} {facing} {at}"
        );
    }
}
