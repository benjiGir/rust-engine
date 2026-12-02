//! Essais de la chaudière : sans combustible le train ne roule pas, avec il roule et en brûle.

use engine_voxel::{BlockAccess, GridId, ItemStack};
use glam::IVec3;

use super::cars::{assemble, block, board_and_drive, build, car, step};
use crate::net::protocol::ClientMsg;
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

/// Un coffre et une chaudière sur le plancher de la voiture ; renvoie la case du coffre à bord.
fn steam_car(server: &mut VoxelServer) -> (IVec3, GridId, IVec3) {
    let origin = build(server);
    let chest = block(server, "core:chest", &[]);
    server.edit(origin + IVec3::new(3, 2, 0), chest);
    let boiler = block(server, "mecanique:boiler", &[]);
    server.edit(origin + IVec3::new(4, 2, 0), boiler);
    let id = assemble(server, origin);
    let cell = {
        let subs = server.mods.subgrids.borrow();
        let grid = subs.get(id).expect("la voiture").borrow();
        let registry = server.registry.clone();
        grid.cells()
            .find(|&c| {
                registry.def(grid.world().block(c)).behavior.as_deref() == Some("core:chest")
            })
            .expect("un coffre à bord")
    };
    (origin, id, cell)
}

fn load_chest(server: &mut VoxelServer, id: GridId, chest: IVec3, item: &str, count: u32) {
    let subs = server.mods.subgrids.borrow();
    let mut grid = subs.get(id).expect("la voiture").borrow_mut();
    let entity = grid.ensure_block_entity(chest).expect("un coffre");
    let inventory = entity
        .caps_mut()
        .inventory
        .get_or_insert_with(|| engine_voxel::Inventory::new(27));
    inventory.slots[0] = Some(ItemStack {
        item: item.to_string(),
        count,
        damage: 0,
    });
}

fn fuel_left(server: &VoxelServer, id: GridId, chest: IVec3) -> u32 {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let entity = grid.block_entity(chest).expect("un coffre");
    let inventory = entity.caps.as_ref().and_then(|c| c.inventory.as_ref());
    inventory.map_or(0, |i| i.slots.iter().flatten().map(|s| s.count).sum())
}

#[test]
fn a_boiler_car_needs_fuel_in_its_chests_to_move() {
    let mut server = headless();
    let (origin, id, chest) = steam_car(&mut server);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    let start = car(&server, id).0;

    // Sans combustible : la voiture reste là, gaz à fond.
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 240);
    let (here, speed) = car(&server, id);
    assert_eq!(speed, 0.0);
    assert!(here.distance(start) < 0.01, "{start} {here}");

    // Du charbon dans le coffre : elle roule, et en brûle un peu.
    load_chest(&mut server, id, chest, "core:coal", 3);
    step(&mut server, 240);
    let (here, speed) = car(&server, id);
    assert!(here.x - start.x > 3.0, "{start} {here}");
    assert!(speed >= 0.0);
    assert_eq!(fuel_left(&server, id, chest), 2, "un charbon pris");

    // À l'arrêt, la veilleuse use dix fois moins vite : le reste du charbon dure longtemps.
    server.handle(player, ClientMsg::Throttle(0.0));
    step(&mut server, 600);
    assert_eq!(fuel_left(&server, id, chest), 2);
}

#[test]
fn a_car_without_a_boiler_runs_as_before() {
    let mut server = headless();
    let origin = build(&mut server);
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    let start = car(&server, id).0;
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 240);
    assert!(car(&server, id).0.x - start.x > 3.0);
}

#[test]
fn lava_in_a_tank_aboard_feeds_the_boiler() {
    let mut server = headless();
    let origin = build(&mut server);
    let tank = block(&server, "core:tank", &[]);
    server.edit(origin + IVec3::new(3, 2, 0), tank);
    let boiler = block(&server, "mecanique:boiler", &[]);
    server.edit(origin + IVec3::new(4, 2, 0), boiler);
    let id = assemble(&mut server, origin);
    let cell = cell_of(&server, id, "core:tank");

    // Un seau de lave versé dans le réservoir à bord : il redevient un seau vide.
    let items = server.content.items.clone();
    let lava = items.id("core:lava_bucket").expect("le seau de lave");
    let slot = server.players.me().inventory.selected;
    server.players.me_mut().inventory.slots[slot] = Some(crate::player::inventory::ItemStack {
        item: lava,
        count: 1,
        damage: 1000,
    });
    assert!(server.use_car_tank(id, cell));
    let held = server.players.me().inventory.slots[slot].expect("un seau");
    assert_eq!(items.get(held.item).key, "core:bucket");
    assert_eq!(tank_amount(&server, id, cell), 1000);

    // Le train roule et puise une dose de 100 mB à la fois.
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    let start = car(&server, id).0;
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 240);
    assert!(car(&server, id).0.x - start.x > 3.0);
    assert_eq!(tank_amount(&server, id, cell), 900);

    // Le seau vide reprend ce qui reste, un seau au plus.
    assert!(server.use_car_tank(id, cell));
    let held = server.players.me().inventory.slots[slot].expect("un seau");
    assert_eq!(items.get(held.item).key, "core:lava_bucket");
    assert_eq!(held.damage, 900);
    assert_eq!(tank_amount(&server, id, cell), 0);
}

fn cell_of(server: &VoxelServer, id: GridId, key: &str) -> IVec3 {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let wanted = server.registry.id(key);
    grid.cells()
        .find(|&c| Some(server.registry.base(grid.block(c))) == wanted)
        .expect("le bloc à bord")
}

fn tank_amount(server: &VoxelServer, id: GridId, cell: IVec3) -> u32 {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let entity = grid.block_entity(cell).expect("un réservoir");
    let tank = entity.caps.as_ref().and_then(|c| c.tanks.first());
    tank.map_or(0, |t| t.amount)
}
