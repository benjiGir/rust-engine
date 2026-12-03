use glam::{IVec3, Vec3};

use super::*;
use crate::motion::air::testing::{put, registry};
use crate::motion::ship::ShipInput;

/// Un sol de pierre dont le dessus est à la hauteur 10.
fn ground() -> World {
    let mut world = World::with_registry(registry());
    let stone = world.registry().id("core:stone").unwrap();
    for x in -16..16 {
        for z in -16..16 {
            world.set_block(IVec3::new(x, 9, z), stone);
        }
    }
    world
}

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

fn position(grids: &SubGrids, id: GridId) -> Vec3 {
    grids.get(id).unwrap().borrow().position
}

/// Une potence à l'ancre, huit blocs au-dessus du sol, et une caisse posée dessous.
fn crane() -> (SubGrids, GridId, GridId) {
    let mut grids = SubGrids::new(registry());
    let gantry = grids.create();
    {
        let mut grid = grids.get(gantry).unwrap().borrow_mut();
        for x in 0..3 {
            put(&mut grid, "core:oak_planks", IVec3::new(x, 0, 0));
        }
        grid.recenter();
        grid.position = Vec3::new(1.5, 18.5, 0.5);
        grid.set_anchor(Some(IVec3::ZERO));
    }
    let crate_ = grids.create();
    {
        let mut grid = grids.get(crate_).unwrap().borrow_mut();
        put(&mut grid, "core:oak_planks", IVec3::ZERO);
        grid.recenter();
        grid.position = Vec3::new(2.5, 10.6, 0.5);
    }
    (grids, gantry, crate_)
}

#[test]
fn a_winch_hooks_what_is_below_and_lifts_it() {
    let (mut grids, gantry, crate_) = crane();
    let world = ground();
    run(&mut grids, &world, 1.0);
    let winch = IVec3::new(2, 0, 0);
    let link = grids.cast_rope(gantry, winch, &world).expect("une prise");
    assert_eq!(link.other(), Some(crate_));
    for _ in 0..3 {
        grids.reel(gantry, winch, -REEL_STEP);
    }
    run(&mut grids, &world, 6.0);
    let lifted = position(&grids, crate_);
    assert!(lifted.y > 15.0, "{lifted}");
    assert!(!grids.rope_is_slack(gantry, winch));
    // Redescendue jusqu'au sol, la corde mollit.
    for _ in 0..5 {
        grids.reel(gantry, winch, REEL_STEP);
    }
    run(&mut grids, &world, 8.0);
    assert!(grids.rope_is_slack(gantry, winch));
    assert!(position(&grids, crate_).y < 10.8);
    assert!(grids.unlink(gantry, winch));
}

#[test]
fn a_rope_to_the_ground_moors_a_balloon() {
    let mut grids = SubGrids::new(registry());
    let id = grids.create();
    {
        let mut grid = grids.get(id).unwrap().borrow_mut();
        put(&mut grid, "core:oak_planks", IVec3::ZERO);
        put(&mut grid, "core:balloon", IVec3::Y);
        put(&mut grid, "core:balloon", IVec3::Y * 2);
        grid.recenter();
        grid.position = Vec3::new(0.5, 14.0, 0.5);
    }
    let world = ground();
    let link = grids.cast_rope(id, IVec3::ZERO, &world).expect("le sol");
    assert_eq!(link.other(), None);
    run(&mut grids, &world, 6.0);
    let held = position(&grids, id);
    assert!(held.y < 15.0, "retenu : {held}");
    grids.unlink(id, IVec3::ZERO);
    run(&mut grids, &world, 3.0);
    assert!(position(&grids, id).y > held.y + 5.0);
}

#[test]
fn a_swivel_turns_the_arm_built_on_it() {
    let mut grids = SubGrids::new(registry());
    let hull = grids.create();
    let pivot = IVec3::new(0, 1, 0);
    {
        let mut grid = grids.get(hull).unwrap().borrow_mut();
        for x in -1..=1 {
            for z in -1..=1 {
                put(&mut grid, "core:stone", IVec3::new(x, 0, z));
            }
        }
        put(&mut grid, "core:oak_planks", pivot);
        for x in 0..4 {
            put(&mut grid, "core:oak_planks", IVec3::new(x, 2, 0));
        }
        grid.recenter();
        grid.position = Vec3::new(0.0, 12.0, 0.0);
        grid.set_anchor(Some(IVec3::ZERO));
    }
    let arm = grids.mount_arm(hull, pivot).expect("un bras");
    assert_eq!(grids.get(arm).unwrap().borrow().len(), 4);
    assert_eq!(grids.get(hull).unwrap().borrow().len(), 10);
    let tip = |grids: &SubGrids| {
        let grid = grids.get(arm).unwrap().borrow();
        grid.to_world(Vec3::new(3.5, 2.5, 0.5))
    };
    let start = tip(&grids);
    let world = ground();
    run(&mut grids, &world, 2.0);
    assert!(tip(&grids).distance(start) < 0.3, "{} {start}", tip(&grids));
    grids.turn_arm(hull, pivot, SWIVEL_STEP * 2.0);
    run(&mut grids, &world, 4.0);
    let turned = tip(&grids);
    assert!((turned.y - start.y).abs() < 0.3, "{turned}");
    // Un quart de tour : le bout passe de l'est à un autre bord.
    assert!(turned.distance(start) > 3.0, "{turned} {start}");
}

#[test]
fn an_arm_tied_back_to_the_hull_does_not_mount() {
    let mut grids = SubGrids::new(registry());
    let id = grids.create();
    {
        let mut grid = grids.get(id).unwrap().borrow_mut();
        for cell in [
            (0, 0, 0),
            (0, 1, 0),
            (0, 2, 0),
            (1, 2, 0),
            (1, 1, 0),
            (1, 0, 0),
        ] {
            put(&mut grid, "core:oak_planks", IVec3::from(cell));
        }
    }
    assert_eq!(grids.mount_arm(id, IVec3::new(0, 1, 0)), None);
}
