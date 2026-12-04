//! Essais du vol : un ballon qu'on garnit et qu'on pilote, un rotor que fait tourner le moteur.

use engine_voxel::{BlockAccess, BlockId, GridId};
use glam::{IVec3, Vec3};

use crate::components::Transform;
use crate::net::protocol::{Aim, ClientMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

const DT: f32 = 1.0 / 60.0;

fn id(server: &VoxelServer, key: &str) -> BlockId {
    server.registry.id(key).expect(key)
}

/// Un vaisseau de ces blocs, haut dans le ciel, à côté du joueur.
pub(crate) fn ship(server: &mut VoxelServer, cells: &[(IVec3, String)]) -> GridId {
    for _ in 0..2000 {
        server.stream_world();
        if server.streamer().is_idle() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let entity = server.players.entity();
    server
        .ecs
        .get_mut::<Transform>(entity)
        .expect("un joueur")
        .position
        .y += 60.0;
    server.forget_last_move();
    let eye = crate::player::eye(&server.ecs, entity, 1.0);
    let shared = server.mods.subgrids.clone();
    let ship = shared.borrow_mut().create();
    {
        let subs = shared.borrow();
        let mut grid = subs.get(ship).unwrap().borrow_mut();
        for (cell, key) in cells {
            let block = id(server, key);
            grid.set_block(*cell, block);
        }
        grid.pivot = Vec3::splat(0.5);
        grid.position = eye + Vec3::new(0.0, 0.0, -2.0);
    }
    for (cell, _) in cells {
        server.notify_aboard(ship, *cell);
    }
    ship
}

fn use_cell(server: &mut VoxelServer, ship: GridId, cell: IVec3) {
    let player = server.players.current_id();
    let eye = crate::player::eye(&server.ecs, server.players.entity(), 1.0);
    let aim = {
        let subs = server.mods.subgrids.borrow();
        let grid = subs.get(ship).unwrap().borrow();
        let local = grid.to_local(eye);
        Aim {
            frame: Some(ship),
            eye: local,
            forward: (cell.as_vec3() + Vec3::new(0.5, 0.5, 0.9) - local).normalize(),
        }
    };
    server.handle(
        player,
        ClientMsg::Use {
            aim,
            sneaking: false,
        },
    );
}

fn hold(server: &mut VoxelServer, key: &str, count: u32) {
    let item = server.content.items.id(key).expect(key);
    let items = server.content.items.clone();
    let inventory = &mut server.players.me_mut().inventory;
    inventory.slots = [None; crate::player::inventory::SLOTS];
    inventory.selected = 0;
    if count > 0 {
        inventory.add(item, count, &items);
    }
}

fn run(server: &mut VoxelServer, seconds: f32) {
    for _ in 0..(seconds / DT) as usize {
        server.sim_step += 1;
        server.fixed_step(DT);
    }
}

fn at(server: &VoxelServer, ship: GridId) -> Vec3 {
    server
        .mods
        .subgrids
        .borrow()
        .get(ship)
        .unwrap()
        .borrow()
        .position
}

/// Une cloche de voilure de 5 × 5 × 4 cases d'air au-dessus d'un brasero, sur un plancher.
fn balloon() -> Vec<(IVec3, String)> {
    let mut cells = vec![
        (IVec3::new(0, 0, 0), "envol:flight_deck".to_string()),
        (IVec3::new(1, 0, 0), "core:oak_planks".to_string()),
        (IVec3::new(1, -1, 0), "core:oak_planks".to_string()),
        (IVec3::new(2, -1, 0), "core:oak_planks".to_string()),
        (IVec3::new(2, 0, 0), "envol:brazier".to_string()),
        (IVec3::new(3, 0, 0), "core:oak_planks".to_string()),
    ];
    for y in 1..=2 {
        cells.push((IVec3::new(3, y, 0), "core:oak_planks".to_string()));
    }
    let canvas = || "envol:canvas".to_string();
    for x in -1..=5 {
        for z in -3..=3 {
            cells.push((IVec3::new(x, 7, z), canvas()));
            if x == -1 || x == 5 || z == -3 || z == 3 {
                for y in 3..7 {
                    cells.push((IVec3::new(x, y, z), canvas()));
                }
            }
        }
    }
    cells
}

#[test]
fn fed_by_hand_the_balloon_rises_when_the_pilot_opens_the_flame() {
    let mut server = headless();
    let ship = ship(&mut server, &balloon());
    // Retenu le temps de le préparer.
    let anchored = IVec3::new(1, -1, 0);
    let set_anchor = |server: &mut VoxelServer, cell| {
        let subs = server.mods.subgrids.borrow();
        subs.get(ship).unwrap().borrow_mut().set_anchor(cell);
    };
    set_anchor(&mut server, Some(anchored));
    hold(&mut server, "core:coal", 3);
    use_cell(&mut server, ship, IVec3::new(2, 0, 0));
    use_cell(&mut server, ship, IVec3::new(2, 0, 0));
    let fuel = |server: &VoxelServer| {
        server
            .mods
            .subgrids
            .borrow()
            .get(ship)
            .unwrap()
            .borrow()
            .flight
            .fuel
    };
    assert_eq!(fuel(&server), 3200.0);
    hold(&mut server, "core:coal", 0);
    use_cell(&mut server, ship, IVec3::ZERO);
    let player = server.players.current_id();
    for _ in 0..8 {
        server.handle(player, ClientMsg::Lever { flame: 1, power: 0 });
    }
    server.update_helm();
    run(&mut server, 25.0);
    let gauge = server.flight_gauge(player).expect("aux commandes");
    assert_eq!(gauge.flame, 8);
    assert!(gauge.volume >= 100, "{gauge:?}");
    assert!(gauge.heat > 90, "{gauge:?}");
    let start = at(&server, ship);
    set_anchor(&mut server, None);
    run(&mut server, 4.0);
    assert!(
        at(&server, ship).y > start.y + 1.0,
        "{} {start}",
        at(&server, ship)
    );
    assert!(fuel(&server) < 3200.0 - 200.0);
}

#[test]
fn the_engine_takes_coal_from_the_chest_and_turns_the_rotor() {
    let mut server = headless();
    let rotor = "envol:rotor[facing=east]".to_string();
    let engine = "envol:ember_engine[axis=x]".to_string();
    let mut cells = vec![
        (IVec3::new(0, 0, 0), "envol:flight_deck".to_string()),
        (IVec3::new(1, 0, 0), "core:chest".to_string()),
        (IVec3::new(2, 0, 0), engine),
        (IVec3::new(3, 0, 0), rotor),
    ];
    for arm in [IVec3::Y, IVec3::NEG_Y, IVec3::Z, IVec3::NEG_Z] {
        cells.push((IVec3::new(3, 0, 0) + arm, "envol:blade".to_string()));
    }
    let ship = ship(&mut server, &cells);
    {
        let subs = server.mods.subgrids.borrow();
        let mut grid = subs.get(ship).unwrap().borrow_mut();
        let mut entity = grid
            .block_entity(IVec3::new(1, 0, 0))
            .cloned()
            .unwrap_or_default();
        let inventory = entity
            .caps_mut()
            .inventory
            .get_or_insert_with(|| engine_voxel::Inventory::new(27));
        inventory.insert(None, "core:coal", 2, false);
        grid.set_block_entity(IVec3::new(1, 0, 0), Some(entity));
    }
    use_cell(&mut server, ship, IVec3::ZERO);
    let player = server.players.current_id();
    for _ in 0..4 {
        server.handle(player, ClientMsg::Lever { flame: 0, power: 1 });
    }
    server.update_helm();
    let start = at(&server, ship);
    run(&mut server, 1.5);
    let speed = {
        let subs = server.mods.subgrids.borrow();
        let grid = subs.get(ship).unwrap().borrow();
        grid.block_entity(IVec3::new(3, 0, 0))
            .and_then(|e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
    };
    assert_eq!(speed.map(f32::abs), Some(64.0));
    // Face à l'est, le rotor pousse vers l'ouest (-x). Il tombe, mais il avance.
    let gauge = server.flight_gauge(player).expect("aux commandes");
    assert!(
        gauge.heading.is_some_and(|d| (250..=290).contains(&d)),
        "{gauge:?}"
    );
    assert!(
        at(&server, ship).x < start.x - 0.3,
        "{} {start}",
        at(&server, ship)
    );
}

#[test]
fn the_altimeter_signals_the_height() {
    let mut server = headless();
    let ship = ship(&mut server, &[(IVec3::ZERO, "envol:altimeter".to_string())]);
    {
        let subs = server.mods.subgrids.borrow();
        let mut grid = subs.get(ship).unwrap().borrow_mut();
        grid.position.y = 64.0 + 16.0 * 5.0 + 8.0;
        grid.set_anchor(Some(IVec3::ZERO));
    }
    run(&mut server, 0.1);
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(ship).unwrap().borrow();
    assert_eq!(grid.block_entity(IVec3::ZERO).map(|e| e.power), Some(5));
}

#[test]
fn a_flat_rotor_lifts_the_ship_when_the_flame_lever_goes_up() {
    let mut server = headless();
    let hub = IVec3::new(1, 1, 0);
    let mut cells = vec![
        (IVec3::ZERO, "envol:flight_deck".to_string()),
        (
            IVec3::new(1, 0, 0),
            "envol:ember_engine[axis=y]".to_string(),
        ),
        (hub, "envol:rotor[facing=up]".to_string()),
        // Un contrepoids : le moyeu au-dessus du centre de masse, sinon elle se couche.
        (IVec3::new(2, 0, 0), "envol:flight_deck".to_string()),
    ];
    for arm in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        for k in 1..=2 {
            cells.push((hub + arm * k, "envol:blade".to_string()));
        }
    }
    let ship = ship(&mut server, &cells);
    server
        .mods
        .subgrids
        .borrow()
        .get(ship)
        .unwrap()
        .borrow_mut()
        .flight
        .fuel = 3_200.0;
    use_cell(&mut server, ship, IVec3::ZERO);
    let player = server.players.current_id();
    for _ in 0..8 {
        server.handle(player, ClientMsg::Lever { flame: 1, power: 0 });
    }
    server.update_helm();
    let start = at(&server, ship);
    run(&mut server, 4.0);
    let gauge = server.flight_gauge(player).expect("aux commandes");
    assert!(gauge.lever && !gauge.braziers, "{gauge:?}");
    assert!(
        at(&server, ship).y > start.y + 1.0,
        "{} {start}",
        at(&server, ship)
    );
}
