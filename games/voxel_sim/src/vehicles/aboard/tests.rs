//! Essais de la construction à bord : miner, poser, scier, jeter l'ancre, choisir ce qui part.

use engine_voxel::{BlockAccess, BlockId, GridId};
use glam::{IVec3, Vec3};

use crate::components::Transform;
use crate::net::protocol::{Aim, ClientMsg, DigPhase};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

fn id(server: &VoxelServer, key: &str) -> BlockId {
    server.registry.id(key).expect(key)
}

fn load(server: &mut VoxelServer) {
    for _ in 0..2000 {
        server.stream_world();
        if server.streamer().is_idle() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn eye(server: &VoxelServer) -> Vec3 {
    crate::player::eye(&server.ecs, server.players.entity(), 1.0)
}

/// Un vaisseau de ces blocs, loin au-dessus du terrain, la case (0, 0, 0) à deux blocs devant
/// les yeux du joueur.
fn ship(server: &mut VoxelServer, cells: &[(IVec3, &str)]) -> GridId {
    load(server);
    let entity = server.players.entity();
    server
        .ecs
        .get_mut::<Transform>(entity)
        .expect("un joueur")
        .position
        .y += 60.0;
    server.forget_last_move();
    let shared = server.mods.subgrids.clone();
    let ship = shared.borrow_mut().create();
    {
        let subs = shared.borrow();
        let mut grid = subs.get(ship).unwrap().borrow_mut();
        for &(cell, key) in cells {
            let block = id(server, key);
            grid.set_block(cell, block);
        }
        grid.pivot = Vec3::splat(0.5);
        grid.position = eye(server) + Vec3::new(0.0, 0.0, -2.0);
    }
    ship
}

/// La visée de l'œil vers le point local `at`, donnée dans le repère du vaisseau.
fn aim_at(server: &VoxelServer, ship: GridId, at: Vec3) -> Aim {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(ship).unwrap().borrow();
    let local = grid.to_local(eye(server));
    Aim {
        frame: Some(ship),
        eye: local,
        forward: (at - local).normalize(),
    }
}

/// Mine la case jusqu'au bout.
fn mine(server: &mut VoxelServer, ship: GridId, cell: IVec3) {
    let player = server.players.current_id();
    let aim = aim_at(server, ship, cell.as_vec3() + Vec3::new(0.5, 0.5, 0.9));
    let dig = |phase| ClientMsg::Dig {
        aim,
        phase,
        pos: cell,
        face: IVec3::Z,
        grid: Some(ship),
    };
    server.handle(player, dig(DigPhase::Start));
    for _ in 0..600 {
        server.tick_digs(1.0 / 60.0);
    }
    server.handle(player, dig(DigPhase::Finish));
}

fn use_at(server: &mut VoxelServer, ship: GridId, at: Vec3) {
    let player = server.players.current_id();
    let aim = aim_at(server, ship, at);
    server.handle(
        player,
        ClientMsg::Use {
            aim,
            sneaking: false,
        },
    );
}

fn hold(server: &mut VoxelServer, key: &str, count: u32) -> engine_voxel::ItemId {
    let item = server.content.items.id(key).expect(key);
    let items = server.content.items.clone();
    let inventory = &mut server.players.me_mut().inventory;
    inventory.slots = [None; crate::player::inventory::SLOTS];
    inventory.selected = 0;
    if count > 0 {
        inventory.add(item, count, &items);
    }
    item
}

fn held(server: &mut VoxelServer, item: engine_voxel::ItemId) -> u32 {
    server
        .players
        .me_mut()
        .inventory
        .slots
        .iter()
        .flatten()
        .filter(|s| s.item == item)
        .map(|s| s.count)
        .sum()
}

fn blocks(server: &VoxelServer, ship: GridId) -> usize {
    server
        .mods
        .subgrids
        .borrow()
        .get(ship)
        .map_or(0, |g| g.borrow().len())
}

/// Cinq planches en ligne vers la droite, une torche sur la dernière.
fn plank_line(server: &mut VoxelServer) -> GridId {
    let mut cells: Vec<(IVec3, &str)> = (0..5)
        .map(|x| (IVec3::new(x - 1, 0, 0), "core:oak_planks"))
        .collect();
    cells.push((IVec3::new(3, 1, 0), "core:torch"));
    ship(server, &cells)
}

#[test]
fn mining_a_ship_fills_the_inventory_and_cuts_it_in_two() {
    let mut server = headless();
    let line = plank_line(&mut server);
    let planks = hold(&mut server, "core:oak_planks", 0);
    mine(&mut server, line, IVec3::new(1, 0, 0));
    assert_eq!(held(&mut server, planks), 1);
    let ids = server.mods.subgrids.borrow().ids();
    assert_eq!(ids.len(), 2, "sciée en deux");
    let mut sizes: Vec<usize> = ids.iter().map(|&i| blocks(&server, i)).collect();
    sizes.sort();
    // Le morceau de droite garde sa torche.
    assert_eq!(sizes, vec![2, 3]);
}

#[test]
fn what_stood_on_a_mined_block_falls_with_it() {
    let mut server = headless();
    let line = plank_line(&mut server);
    let torch = hold(&mut server, "core:torch", 0);
    mine(&mut server, line, IVec3::new(3, 0, 0));
    assert_eq!(held(&mut server, torch), 1);
    assert_eq!(blocks(&server, line), 4);
}

#[test]
fn a_block_is_placed_against_the_aimed_face_of_a_ship() {
    let mut server = headless();
    let line = plank_line(&mut server);
    let planks = hold(&mut server, "core:oak_planks", 3);
    // La face tournée vers le joueur (+z) de la case (0, 0, 0).
    use_at(&mut server, line, Vec3::new(0.5, 0.5, 1.0));
    assert_eq!(blocks(&server, line), 7);
    assert_eq!(held(&mut server, planks), 2);
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(line).unwrap().borrow();
    assert!(!grid.block(IVec3::new(0, 0, 1)).is_air());
}

#[test]
fn an_anchor_needs_the_ground_and_holds_the_ship_until_raised() {
    let mut server = headless();
    let ship = ship(
        &mut server,
        &[(IVec3::ZERO, "core:anchor"), (IVec3::X, "core:oak_planks")],
    );
    hold(&mut server, "core:oak_planks", 0);
    let anchored = |server: &VoxelServer| {
        let subs = server.mods.subgrids.borrow();
        subs.get(ship).unwrap().borrow().anchor().is_some()
    };
    use_at(&mut server, ship, Vec3::new(0.5, 0.5, 0.55));
    assert!(!anchored(&server), "le sol est trop loin");
    // Un sol à dix blocs sous elle.
    let below = {
        let subs = server.mods.subgrids.borrow();
        let grid = subs.get(ship).unwrap().borrow();
        grid.cell_center_in_world(IVec3::ZERO).floor().as_ivec3() - IVec3::Y * 10
    };
    let stone = id(&server, "core:stone");
    server.edit(below, stone);
    use_at(&mut server, ship, Vec3::new(0.5, 0.5, 0.55));
    assert!(anchored(&server));
    let height = |server: &VoxelServer| {
        let subs = server.mods.subgrids.borrow();
        subs.get(ship).unwrap().borrow().position.y
    };
    let held_at = height(&server);
    for _ in 0..60 {
        server.sim_step += 1;
        server.fixed_step(1.0 / 60.0);
    }
    assert_eq!(height(&server), held_at);
    use_at(&mut server, ship, Vec3::new(0.5, 0.5, 0.55));
    assert!(!anchored(&server));
    for _ in 0..60 {
        server.sim_step += 1;
        server.fixed_step(1.0 / 60.0);
    }
    assert!(height(&server) < held_at - 0.5, "relevée, elle tombe");
}

#[test]
fn pegs_choose_what_leaves_and_come_back_when_it_lands() {
    let mut server = headless();
    load(&mut server);
    let base = eye(&server).floor().as_ivec3() + IVec3::Y * 20;
    let (assembler, planks) = (
        id(&server, "core:assembler"),
        id(&server, "core:oak_planks"),
    );
    server.edit(base, assembler);
    for x in 1..=3 {
        server.edit(base + IVec3::X * x, planks);
    }
    server.peg_box(base, base + IVec3::X * 2);
    let ship = server.assemble(base).expect("assemblée");
    assert_eq!(blocks(&server, ship), 3, "la quatrième reste");
    assert!(server.mods.pegs.is_empty());
    server.land_grid(ship).expect("reposée");
    assert_eq!(server.mods.pegs.len(), 2);
    let again = server.assemble(base).expect("réassemblée");
    assert_eq!(blocks(&server, again), 3);
}

#[test]
fn a_chest_aboard_a_flying_ship_opens_and_closes_when_the_ship_leaves() {
    use crate::server::screens::Screen;
    let mut server = headless();
    let cells = [(IVec3::ZERO, "core:chest".to_string())];
    let ship = crate::vehicles::flight::tests::ship(&mut server, &cells);
    server
        .mods
        .subgrids
        .borrow()
        .get(ship)
        .unwrap()
        .borrow_mut()
        .velocity = Vec3::X * 0.5;
    use_at(&mut server, ship, Vec3::new(0.5, 0.5, 0.8));
    assert_eq!(
        server.players.me().screen,
        Some(Screen::CarChest {
            car: ship.0,
            pos: IVec3::ZERO
        })
    );
    // Maj + clic sur une pile : elle va dans le coffre du bord.
    let stone = hold(&mut server, "core:stone", 12);
    assert!(server.quick_move(crate::server::ui::SlotRef::Player(
        crate::player::inventory::Slot::Main(0)
    )));
    assert_eq!(held(&mut server, stone), 0);
    server.fixed_step(1.0 / 60.0);
    assert!(
        server.players.me().screen.is_some(),
        "à portée, il reste ouvert"
    );
    server
        .mods
        .subgrids
        .borrow()
        .get(ship)
        .unwrap()
        .borrow_mut()
        .position
        .x += 40.0;
    server.fixed_step(1.0 / 60.0);
    assert_eq!(server.players.me().screen, None);
}

#[test]
fn a_structure_assembled_crouching_holds_by_its_anchor() {
    let mut server = headless();
    load(&mut server);
    let base = eye(&server).floor().as_ivec3() + IVec3::Y * 20;
    let ground = (0..120)
        .map(|d| base - IVec3::Y * d)
        .find(|&p| server.streamer().world().is_solid(p))
        .expect("un sol");
    let base = ground + IVec3::Y * 12;
    let (assembler, anchor) = (id(&server, "core:assembler"), id(&server, "core:anchor"));
    server.edit(base, assembler);
    server.edit(base + IVec3::X, anchor);
    let ship = server.assemble(base).expect("assemblée");
    assert!(server.anchor_new(ship));
    let subs = server.mods.subgrids.borrow();
    assert!(subs.get(ship).unwrap().borrow().anchor().is_some());
}

#[test]
fn blocks_broken_aboard_are_told_like_the_others_and_the_anchor_chain_shows() {
    let mut server = headless();
    load(&mut server);
    let ground = {
        let from = eye(&server).floor().as_ivec3();
        (0..120)
            .map(|d| from - IVec3::Y * d)
            .find(|&p| server.streamer().world().is_solid(p))
            .expect("un sol")
    };
    let base = ground + IVec3::Y * 12;
    let (assembler, anchor, planks) = (
        id(&server, "core:assembler"),
        id(&server, "core:anchor"),
        id(&server, "core:oak_planks"),
    );
    server.edit(base, assembler);
    server.edit(base + IVec3::X, anchor);
    server.edit(base + IVec3::X * 2, planks);
    let ship = server.assemble(base).expect("assemblée");
    assert!(server.net_ropes().is_empty());
    assert!(server.anchor_new(ship));
    assert_eq!(server.net_ropes().len(), 1, "la chaîne jusqu'au sol");
    let mut broken = server
        .ecs
        .resource::<engine_ecs::Events<crate::events::BlockBroken>>()
        .reader();
    let cell = {
        let subs = server.mods.subgrids.borrow();
        let grid = subs.get(ship).unwrap().borrow();
        grid.cells().find(|&c| grid.block(c) == planks).unwrap()
    };
    assert!(server.break_aboard(ship, cell));
    let told: Vec<_> = broken
        .read(
            &server
                .ecs
                .resource::<engine_ecs::Events<crate::events::BlockBroken>>(),
        )
        .map(|e| (e.grid, e.pos, e.block))
        .collect();
    assert_eq!(told, [(ship, cell, planks)]);
}
