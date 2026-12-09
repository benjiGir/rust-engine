//! Essais de la chaudière : sans combustible le train ne roule pas, avec il roule et en brûle.

use engine_voxel::{BlockAccess, GridId, ItemStack};
use glam::IVec3;

use super::cars::{assemble, block, board_and_drive, build, car, step};
use crate::net::player_view::{Feedback, RailMotion, Sound};
use crate::net::protocol::{ClientMsg, ServerMsg};
use crate::railway::Railway;
use crate::railway::steam::Lack;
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

/// Une voiture à grande chaudière : un foyer, deux corps, la soupape (si `valve`), la cheminée,
/// et un coffre.
fn large_car(server: &mut VoxelServer, valve: bool) -> (IVec3, GridId) {
    let origin = build(server);
    let mut put = |key: &str, at: IVec3| {
        let id = block(server, key, &[]);
        server.edit(origin + at, id);
    };
    put("mecanique:firebox", IVec3::new(2, 2, 0));
    put("mecanique:boiler_drum", IVec3::new(2, 3, 0));
    put("mecanique:boiler_drum", IVec3::new(2, 4, 0));
    if valve {
        put("mecanique:safety_valve", IVec3::new(2, 5, 0));
    }
    put("mecanique:chimney", IVec3::new(2, 3, 1));
    put("core:chest", IVec3::new(2, 2, 1));
    let id = assemble(server, origin);
    let chest = find(server, id, "core:chest")[0];
    load_chest(server, id, chest, "core:coal", 8);
    (origin, id)
}

fn find(server: &VoxelServer, id: GridId, key: &str) -> Vec<IVec3> {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let wanted = server.registry.id(key).expect("le bloc");
    let mut found: Vec<IVec3> = grid
        .cells()
        .filter(|&c| grid.world().block(c) == wanted)
        .collect();
    found.sort_by_key(IVec3::to_array);
    found
}

/// L'eau des corps de la voiture.
fn water_aboard(server: &VoxelServer, id: GridId) -> u32 {
    let cells = find(server, id, "mecanique:boiler_drum");
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    cells
        .iter()
        .filter_map(|&c| grid.block_entity(c)?.caps.as_ref()?.tanks.first())
        .map(|t| t.amount)
        .sum()
}

fn pour_into_drums(server: &VoxelServer, id: GridId, amount: u32) {
    let cell = find(server, id, "mecanique:boiler_drum")[0];
    let subs = server.mods.subgrids.borrow();
    let mut grid = subs.get(id).expect("la voiture").borrow_mut();
    let caps = grid.block_entity_mut(cell).and_then(|e| e.caps.as_mut());
    let filled = caps
        .expect("un réservoir")
        .fill(None, "core:water", amount, false);
    assert_eq!(filled, amount);
}

fn lack(server: &VoxelServer, id: GridId) -> Option<Lack> {
    server.ecs.resource::<Railway>().dry.get(&id).copied()
}

#[test]
fn a_large_boiler_needs_water_then_builds_pressure_and_pulls_more() {
    let mut server = headless();
    let (origin, id) = large_car(&mut server, true);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    let start = car(&server, id).0;
    server.handle(player, ClientMsg::Throttle(0.25));
    step(&mut server, 60);
    assert_eq!(lack(&server, id), Some(Lack::Water));
    assert_eq!(car(&server, id).1, 0.0);

    pour_into_drums(&server, id, 2_000);
    step(&mut server, 180);
    assert_eq!(lack(&server, id), None);
    assert!(car(&server, id).0.x > start.x + 0.5);
    assert!(water_aboard(&server, id) < 2_000, "elle boit");
    let power = server.ecs.resource::<Railway>().power[&id];
    assert!(power > 55.0 && power < 112.0, "la pression monte : {power}");
    server.handle(player, ClientMsg::Throttle(0.0));
    step(&mut server, 720);
    let hot = server.ecs.resource::<Railway>().power[&id];
    assert!(
        (hot - 112.0).abs() < 0.5,
        "deux corps sous pression : {hot}"
    );
    let gauge = server.train_gauge(player).expect("aux commandes");
    assert_eq!(gauge.boiler.expect("ses cadrans").pressure, 100);
    let heat = server.ecs.resource::<Railway>().boiler_heat[&id];
    assert_eq!(heat.1, 15);
    assert!(server.replies.iter().any(|(_, msg)| matches!(msg,
        ServerMsg::Feedback(Feedback::RailMotion(RailMotion::SteamJet { car, .. })) if *car == id
    )));
    assert!(server.replies.iter().any(|(_, msg)| matches!(msg,
        ServerMsg::Feedback(Feedback::SoundAt { sound: Sound::Key(key), .. }) if key == crate::world::sound_ids::TRAIN_VALVE_HISS
    )));
    assert!(server.use_car_firebox(id, heat.0));
    assert!(server.replies.iter().any(|(_, msg)| matches!(msg,
        ServerMsg::Feedback(Feedback::RailMotion(RailMotion::FireDoor { car, cell }))
        if *car == id && *cell == heat.0
    )));
}

#[test]
fn a_large_boiler_without_its_valve_does_nothing() {
    let mut server = headless();
    let (origin, id) = large_car(&mut server, false);
    pour_into_drums(&server, id, 2_000);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(0.5));
    step(&mut server, 90);
    assert_eq!(lack(&server, id), Some(Lack::Parts));
    assert_eq!(car(&server, id).1, 0.0);
    assert_eq!(water_aboard(&server, id), 2_000);
}

#[test]
fn a_water_column_standing_on_water_fills_a_stopped_car() {
    let mut server = headless();
    let (origin, id) = large_car(&mut server, true);
    let at = origin + IVec3::new(4, 1, 2);
    let water = block(&server, "core:water", &[]);
    server.edit(at - IVec3::Y, water);
    let column = block(&server, "mecanique:water_column", &[]);
    server.edit(at, column);
    step(&mut server, 600);
    assert!(
        water_aboard(&server, id) >= 3_000,
        "{}",
        water_aboard(&server, id)
    );
    assert!(server.replies.iter().any(|(_, msg)| matches!(msg,
        ServerMsg::Feedback(Feedback::RailMotion(RailMotion::FillColumn { column, target }))
        if *column == at && target.distance(at.as_vec3()) < 4.5
    )));
}
