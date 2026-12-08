use std::sync::Arc;

use glam::{IVec3, Quat, Vec3};

use crate::block::BlockId;
use crate::grid::{BlockAccess, GridId};
use crate::motion::drive::StructureDrive;
use crate::motion::ship::{ShipInput, StepReport};
use crate::motion::subgrid::{SubGrid, SubGrids, TurnAxis};
use crate::registry::BlockRegistry;
use crate::tech::circuits::placement_state;
use crate::world::World;

fn registry() -> Arc<BlockRegistry> {
    BlockRegistry::builtin()
}

fn id(world: &World, key: &str) -> BlockId {
    world.registry().id(key).unwrap()
}

/// Un monde : un grand sol de pierre à y = 0 (le dessus est à y = 1), et si `water`, un
/// bassin d'eau de y = 1 à 6.
fn arena(water: bool) -> World {
    let mut world = World::with_registry(registry());
    let (stone, water_block) = (id(&world, "core:stone"), id(&world, "core:water"));
    for x in -40..40 {
        for z in -40..40 {
            world.set_block(IVec3::new(x, 0, z), stone);
            if water {
                for y in 1..=6 {
                    world.set_block(IVec3::new(x, y, z), water_block);
                }
            }
        }
    }
    world
}

fn boxed(grid: &mut SubGrid, key: &str, from: IVec3, to: IVec3) {
    let block = grid.registry().id(key).unwrap();
    for x in from.x..=to.x {
        for y in from.y..=to.y {
            for z in from.z..=to.z {
                grid.set_block(IVec3::new(x, y, z), block);
            }
        }
    }
}

/// Un bateau : un radeau de planches de 4 × 1 × 3, posé à `y`.
fn raft(y: f32) -> SubGrid {
    let mut grid = SubGrid::new(GridId(1), registry());
    boxed(
        &mut grid,
        "core:oak_planks",
        IVec3::ZERO,
        IVec3::new(3, 0, 2),
    );
    grid.recenter();
    grid.position = Vec3::new(0.0, y, 0.0);
    grid
}

fn alone(grid: SubGrid) -> SubGrids {
    let mut grids = SubGrids::new(registry());
    grids.insert(grid);
    grids
}

fn run(grids: &mut SubGrids, world: &World, steer: f32, seconds: f32) -> Vec<(GridId, StepReport)> {
    let mut last = Vec::new();
    for _ in 0..(seconds * 60.0) as usize {
        last = grids.step_physics(
            world,
            &|_| true,
            &|_| ShipInput {
                steer,
                ..ShipInput::default()
            },
            1.0 / 60.0,
        );
    }
    last
}

fn read(grids: &SubGrids, number: u32) -> std::cell::Ref<'_, SubGrid> {
    grids.get(GridId(number)).unwrap().borrow()
}

#[test]
fn the_attitude_agrees_with_the_directions_and_survives_a_round_trip() {
    let mut grid = raft(0.0);
    for axis in [TurnAxis::Yaw, TurnAxis::X, TurnAxis::Z] {
        grid.axis = axis;
        grid.yaw = 0.8;
        grid.tilt = Quat::from_rotation_x(0.3);
        let v = Vec3::new(0.3, -1.0, 2.0);
        assert!(
            (grid.attitude() * v - grid.direction_to_world(v)).length() < 1e-4,
            "{axis:?}"
        );
        assert!((grid.direction_to_local(grid.direction_to_world(v)) - v).length() < 1e-4);
    }
    grid.axis = TurnAxis::Yaw;
    // Le lacet reste continu au-delà d'un tour, et le reste est le penchant.
    grid.yaw = 7.0;
    grid.tilt = Quat::from_rotation_z(0.4);
    let attitude = grid.attitude();
    grid.set_attitude(attitude);
    assert!((grid.yaw - 7.0).abs() < 1e-3, "{}", grid.yaw);
    assert!(grid.tilt.angle_between(Quat::from_rotation_z(0.4)) < 1e-3);
}

#[test]
fn a_raft_falls_and_rests_flat_on_the_ground() {
    let world = arena(false);
    let mut grids = alone(raft(10.5));
    run(&mut grids, &world, 0.0, 3.0);
    let grid = read(&grids, 1);
    // Le pivot est au centre du bloc (0,5 au-dessus du dessus du sol, qui est à y = 1).
    assert!(
        (grid.position.y - 1.5).abs() < 0.05,
        "y = {}",
        grid.position.y
    );
    assert!(grid.velocity.length() < 0.1);
    assert!(grid.tilt_angle() < 0.02, "à plat : {}", grid.tilt_angle());
}

#[test]
fn a_raft_floats_on_water_around_the_waterline() {
    let world = arena(true);
    let mut grids = alone(raft(5.0));
    run(&mut grids, &world, 0.0, 8.0);
    let grid = read(&grids, 1);
    // Il flotte : ni au fond (y = 1,5), ni sorti de l'eau. Le dessus de l'eau est à y = 7.
    assert!(
        grid.position.y > 6.4 && grid.position.y < 7.2,
        "y = {}",
        grid.position.y
    );
    assert!(grid.velocity.y.abs() < 0.2, "il se stabilise");
    assert!(grid.tilt_angle() < 0.05, "à plat : {}", grid.tilt_angle());
}

#[test]
fn a_raft_loaded_on_one_side_leans_without_capsizing() {
    let world = arena(true);
    let mut grid = raft(6.8);
    boxed(
        &mut grid,
        "core:iron_block",
        IVec3::new(3, 1, 1),
        IVec3::new(3, 1, 1),
    );
    grid.recenter();
    let mut grids = alone(grid);
    run(&mut grids, &world, 0.0, 10.0);
    let grid = read(&grids, 1);
    let end = grid.direction_to_world(Vec3::X);
    assert!(end.y < -0.05, "le côté chargé (+x) s'enfonce : {end}");
    assert!(
        grid.tilt_angle() < 1.2,
        "sans se retourner : {}",
        grid.tilt_angle()
    );
}

#[test]
fn balloons_lift_a_heavy_structure_and_an_off_centre_one_tilts_it() {
    let world = arena(false);
    // Un ballon par bloc du dessus : portance 48 pour une masse de 24.
    let mut even = raft(1.5);
    boxed(
        &mut even,
        "core:balloon",
        IVec3::new(0, 1, 0),
        IVec3::new(3, 1, 2),
    );
    even.recenter();
    even.position.y = 2.0;
    let mut grids = alone(even);
    run(&mut grids, &world, 0.0, 3.0);
    assert!(read(&grids, 1).position.y > 6.0, "il monte");
    assert!(read(&grids, 1).tilt_angle() < 0.05, "d'aplomb");

    let mut side = raft(1.5);
    boxed(
        &mut side,
        "core:balloon",
        IVec3::new(3, 1, 0),
        IVec3::new(3, 1, 2),
    );
    side.recenter();
    side.position.y = 20.0;
    let mut grids = alone(side);
    run(&mut grids, &world, 0.0, 1.0);
    let end = read(&grids, 1).direction_to_world(Vec3::X);
    assert!(end.y > 0.2, "le bord porté monte : {end}");
}

/// Une hélice qui regarde vers +x, reliée à un « moteur » : on règle sa vitesse à la main.
fn with_propeller(grid: &mut SubGrid, at: IVec3, speed: f32) {
    let propeller = grid.registry().id("core:propeller").unwrap();
    grid.set_block(at, propeller);
    let mut entity = placement_state("core:propeller", Vec3::X).unwrap();
    entity.caps_mut().kinetic = Some(crate::Kinetic {
        speed,
        stress_capacity: 0.0,
        stress_impact: 96.0,
        sides: crate::Sides::ALL,
    });
    grid.set_block_entity(at, Some(entity));
}

#[test]
fn a_propeller_pushes_forward_and_an_off_centre_one_turns_the_structure() {
    let world = arena(true);
    let ship = |z: i32, x: i32, speed: f32| {
        let mut grid = raft(6.8);
        with_propeller(&mut grid, IVec3::new(x, 1, z), speed);
        grid.recenter();
        alone(grid)
    };
    // Au centre (z = 1) : pousse tout droit, sans tourner.
    let mut straight = ship(1, 0, 64.0);
    run(&mut straight, &world, 0.0, 4.0);
    {
        let grid = read(&straight, 1);
        assert!(grid.velocity.x > 1.0, "avance : {}", grid.velocity.x);
        assert!(grid.yaw.abs() < 0.2, "tout droit : {}", grid.yaw);
        assert!(
            grid.tilt_angle() < 0.6,
            "sans piquer du nez : {}",
            grid.tilt_angle()
        );
    }
    // Sans rotation reçue : l'hélice ne pousse pas.
    let mut idle = ship(1, 0, 0.0);
    run(&mut idle, &world, 0.0, 4.0);
    assert!(read(&idle, 1).velocity.x.abs() < 0.2);
    // Sur le côté (z = 0) : elle fait aussi tourner (le couple autour du centre de masse).
    let mut side = ship(0, 3, 64.0);
    run(&mut side, &world, 0.0, 3.0);
    assert!(
        read(&side, 1).yaw.abs() > 0.1,
        "tourne : {}",
        read(&side, 1).yaw
    );
}

#[test]
fn the_helm_turns_the_raft_and_the_hull_keeps_the_sign() {
    let world = arena(true);
    let mut right = alone(raft(6.8));
    run(&mut right, &world, 1.0, 2.0);
    assert!(
        read(&right, 1).yaw > 0.3,
        "à droite : {}",
        read(&right, 1).yaw
    );
    let mut left = alone(raft(6.8));
    run(&mut left, &world, -1.0, 2.0);
    assert!(
        read(&left, 1).yaw < -0.3,
        "à gauche : {}",
        read(&left, 1).yaw
    );
    // Les frottements arrêtent la rotation quand on lâche la barre.
    run(&mut right, &world, 0.0, 5.0);
    assert!(read(&right, 1).yaw_rate.abs() < 0.05);
}

#[test]
fn terrain_blocks_the_structure_and_stops_its_speed() {
    let mut world = arena(false);
    // Un mur de pierre devant : x = 6, de y = 1 à 6, large.
    let stone = id(&world, "core:stone");
    for y in 1..=6 {
        for z in -10..10 {
            world.set_block(IVec3::new(6, y, z), stone);
        }
    }
    let mut grid = raft(1.5);
    with_propeller(&mut grid, IVec3::new(0, 1, 1), 64.0);
    grid.recenter();
    grid.position.y = 1.6;
    let mut grids = alone(grid);
    run(&mut grids, &world, 0.0, 6.0);
    let grid = read(&grids, 1);
    let (_, hi) = grid.local_bounds().unwrap();
    let front = grid.to_world(Vec3::new((hi.x + 1) as f32, 0.5, 1.5)).x;
    assert!(front <= 6.1, "ne traverse pas : avant = {front}");
    assert!(grid.velocity.x.abs() < 0.5, "arrêté : {}", grid.velocity.x);
}

#[test]
fn two_structures_stack_instead_of_passing_through_each_other() {
    let world = arena(false);
    let mut grids = alone(raft(1.5));
    let mut upper = raft(8.0);
    upper.id = GridId(2);
    grids.insert(upper);
    run(&mut grids, &world, 0.0, 4.0);
    let (low, high) = (read(&grids, 1).position.y, read(&grids, 2).position.y);
    assert!((low - 1.5).abs() < 0.05, "{low}");
    assert!((high - 2.5).abs() < 0.08, "posé dessus : {high}");
}

#[test]
fn a_driven_structure_pushes_a_ship_without_being_pushed() {
    let world = arena(false);
    let mut grids = alone(raft(1.5));
    let mut pusher = SubGrid::new(GridId(2), registry());
    boxed(
        &mut pusher,
        "core:oak_planks",
        IVec3::ZERO,
        IVec3::new(0, 0, 2),
    );
    pusher.recenter();
    pusher.position = Vec3::new(-4.0, 1.5, 0.0);
    pusher.drive = Some(StructureDrive {
        anchor: IVec3::ZERO,
        dir: IVec3::X,
        travel: 0.0,
        goal: 0,
        pace: 1.0,
        pegs: Vec::new(),
    });
    grids.insert(pusher);
    for _ in 0..120 {
        grids.get(GridId(2)).unwrap().borrow_mut().position.x += 2.0 / 60.0;
        run(&mut grids, &world, 0.0, 1.0 / 60.0);
    }
    assert!(
        (read(&grids, 2).position.x - 0.0).abs() < 0.05,
        "à sa place imposée"
    );
    assert!(
        read(&grids, 1).position.x > 1.5,
        "poussé : {}",
        read(&grids, 1).position.x
    );
}

#[test]
fn breaking_the_ground_under_a_resting_ship_lets_it_fall() {
    let mut world = arena(false);
    // Une plate-forme à y = 10.
    let stone = id(&world, "core:stone");
    for x in -4..4 {
        for z in -4..4 {
            world.set_block(IVec3::new(x, 10, z), stone);
        }
    }
    let mut grids = alone(raft(11.5));
    run(&mut grids, &world, 0.0, 4.0);
    assert!((read(&grids, 1).position.y - 11.5).abs() < 0.05);
    for x in -4..4 {
        for z in -4..4 {
            world.set_block(IVec3::new(x, 10, z), BlockId::AIR);
        }
    }
    run(&mut grids, &world, 0.0, 3.0);
    let y = read(&grids, 1).position.y;
    assert!((y - 1.5).abs() < 0.1, "tombé : {y}");
}

#[test]
fn a_ship_rests_on_a_slab_at_half_height() {
    let mut registry = (*registry()).clone();
    registry
        .add_source(
            "test",
            r#"[(id: "test:slab", name: "D", color: (1,1,1), boxes: [(from: (0,0,0), to: (16,8,16))])]"#,
            "test",
        )
        .unwrap();
    let registry = Arc::new(registry);
    let mut world = World::with_registry(registry.clone());
    let slab = id(&world, "test:slab");
    for x in -6..6 {
        for z in -6..6 {
            world.set_block(IVec3::new(x, 1, z), slab);
        }
    }
    let mut grid = SubGrid::new(GridId(1), registry.clone());
    boxed(
        &mut grid,
        "core:oak_planks",
        IVec3::ZERO,
        IVec3::new(3, 0, 2),
    );
    grid.recenter();
    grid.position = Vec3::new(0.0, 4.0, 0.0);
    let mut grids = SubGrids::new(registry);
    grids.insert(grid);
    run(&mut grids, &world, 0.0, 3.0);
    let y = read(&grids, 1).position.y;
    // Le dessus de la dalle est à y = 1,5.
    assert!((y - 2.0).abs() < 0.05, "posé sur la dalle : {y}");
}

#[test]
fn a_ship_without_its_terrain_waits() {
    let world = arena(false);
    let mut grids = alone(raft(10.0));
    for _ in 0..60 {
        let reports = grids.step_physics(&world, &|_| false, &|_| ShipInput::default(), 1.0 / 60.0);
        assert!(reports[0].1.frozen);
    }
    assert_eq!(read(&grids, 1).position.y, 10.0);
    run(&mut grids, &world, 0.0, 1.0);
    assert!(read(&grids, 1).position.y < 8.0, "il reprend sa chute");
}

#[test]
fn the_swell_rocks_a_raft_afloat_and_leaves_a_beached_one_alone() {
    // La hauteur la plus basse et la plus haute, et le plus fort penchant, une fois posé.
    let rock = |water: bool| {
        let world = arena(water);
        let mut grids = alone(raft(if water { 6.8 } else { 1.5 }));
        let (mut low, mut high, mut tilt) = (f32::MAX, f32::MIN, 0.0_f32);
        for step in 0..1200 {
            grids.set_swell(Some(crate::Swell::new(f64::from(step) / 60.0, 1.0)));
            run(&mut grids, &world, 0.0, 1.0 / 60.0 + 1e-4);
            if step > 600 {
                let grid = read(&grids, 1);
                low = low.min(grid.position.y);
                high = high.max(grid.position.y);
                tilt = tilt.max(grid.tilt_angle());
            }
        }
        (high - low, tilt)
    };
    let (heave, tilt) = rock(true);
    assert!(heave > 0.03 && heave < 0.4, "il monte et descend : {heave}");
    assert!(tilt > 0.004 && tilt < 0.2, "il roule et tangue : {tilt}");
    let (heave, tilt) = rock(false);
    assert!(heave < 0.005 && tilt < 0.005, "à terre : {heave}, {tilt}");
}

#[test]
fn flowing_water_carries_a_raft_downstream() {
    let mut world = arena(true);
    // La surface descend vers +x.
    for x in -20..20 {
        for z in -20..20 {
            let (chunk, [cx, cy, cz]) = World::split(IVec3::new(x, 6, z));
            let amount = (4096 - (x + 20) * 100) as u16;
            world
                .chunk_mut(chunk)
                .set_fluid_amount(cx, cy, cz, Some(amount));
        }
    }
    let mut grids = alone(raft(6.8));
    run(&mut grids, &world, 0.0, 8.0);
    let grid = read(&grids, 1);
    assert!(grid.position.x > 0.2, "x = {}", grid.position.x);
    assert!(grid.position.z.abs() < 0.1, "z = {}", grid.position.z);
}
