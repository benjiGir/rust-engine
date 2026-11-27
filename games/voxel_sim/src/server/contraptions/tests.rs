use super::*;
use crate::server::boot::tests::{headless, headless_in};

fn load(server: &mut VoxelServer) {
    for _ in 0..2000 {
        server.stream_world();
        if server.streamer().is_idle() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn steps(server: &mut VoxelServer, count: u32) {
    for _ in 0..count {
        server.fixed_step(1.0 / 60.0);
    }
}

fn id(server: &VoxelServer, key: &str) -> BlockId {
    server.registry.id(key).expect(key)
}

fn put(server: &mut VoxelServer, at: IVec3, key: &str) {
    let block = id(server, key);
    server.edit(at, block);
}

fn key_at(server: &VoxelServer, at: IVec3) -> String {
    let block = server.streamer().world().block(at);
    server.registry.def(server.registry.base(block)).key.clone()
}

/// Un banc : un vérin tourné vers l'est avec deux rallonges, au-dessus d'une dalle dégagée loin
/// du joueur, et une roue à aubes à sec contre son arbre.
fn bench(server: &mut VoxelServer) -> IVec3 {
    load(server);
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    let at = feet.floor().as_ivec3() + IVec3::new(9, 4, 0);
    for x in -4..=7 {
        for y in -1..=3 {
            for z in -2..=4 {
                let key = if y < 0 { "core:stone" } else { "core:air" };
                put(server, at + IVec3::new(x, y, z), key);
            }
        }
    }
    put(server, at, "mecanique:piston[facing=east]");
    for i in 1..=2 {
        put(server, at - IVec3::X * i, "mecanique:piston_rod[axis=x]");
    }
    steps(server, 30);
    at
}

/// Met l'eau sur la roue : le vérin tourne dans le sens qui sort son bras.
fn power(server: &mut VoxelServer, at: IVec3) {
    for side in [IVec3::Z, IVec3::NEG_Z] {
        let wheel = at + side;
        put(server, wheel, "mecanique:water_wheel[axis=z]");
        let water = wheel + IVec3::Y;
        for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
            if water + d != at + IVec3::Y {
                put(server, water + d, "core:glass");
            }
        }
        put(server, at + IVec3::Y, "core:glass");
        put(server, water, "core:water");
        steps(server, 20);
        if server.rotation_at(at).is_some_and(|s| s > 0.0) {
            return;
        }
        put(server, water, "core:air");
        put(server, wheel, "core:air");
        steps(server, 20);
    }
    panic!("aucun côté ne fait tourner le vérin dans le bon sens");
}

fn unpower(server: &mut VoxelServer, at: IVec3) {
    for side in [IVec3::Z, IVec3::NEG_Z] {
        if key_at(server, at + side) == "mecanique:water_wheel" {
            put(server, at + side, "core:air");
        }
    }
}

fn driven(server: &VoxelServer) -> Option<(GridId, StructureDrive)> {
    let subs = server.mods.subgrids.borrow();
    subs.ids()
        .into_iter()
        .find_map(|id| Some((id, subs.get(id)?.borrow().drive.clone()?)))
}

/// Avance jusqu'à ce que `done` soit vrai ; échoue après `limit` pas.
fn until(server: &mut VoxelServer, limit: u32, done: impl Fn(&VoxelServer) -> bool) {
    for _ in 0..limit {
        if done(server) {
            return;
        }
        server.fixed_step(1.0 / 60.0);
    }
    panic!("toujours pas après {limit} pas : {:?}", driven(server));
}

/// Les rallonges du monde autour du banc, plus celles tombées en objets.
fn rods(server: &VoxelServer, at: IVec3) -> u32 {
    let placed = (-4..=7)
        .filter(|&x| key_at(server, at + IVec3::X * x) == "mecanique:piston_rod")
        .count() as u32;
    let dropped: u32 = server
        .ground_items()
        .iter()
        .filter(|i| i.item == "mecanique:piston_rod")
        .map(|i| i.count)
        .sum();
    placed + dropped
}

#[test]
fn a_turning_piston_pushes_its_pegged_load_and_rests_as_blocks() {
    let mut server = headless();
    let at = bench(&mut server);
    let root = at + IVec3::X;
    put(&mut server, root, "core:oak_planks");
    put(&mut server, root + IVec3::Y, "core:oak_planks");
    server.peg_box(root, root + IVec3::Y);
    assert_eq!(server.mods.pegs.len(), 1);
    power(&mut server, at);
    until(&mut server, 120, |s| driven(s).is_some());
    assert!(server.streamer().world().block(root).is_air());
    // Au bout de sa course, il se repose en blocs et n'en bouge plus.
    until(&mut server, 1500, |s| {
        driven(s).is_none() && key_at(s, at + IVec3::X * 2) == "mecanique:piston_head"
    });
    steps(&mut server, 120);
    assert!(driven(&server).is_none());
    assert_eq!(key_at(&server, at + IVec3::X), "mecanique:piston_rod");
    assert_eq!(key_at(&server, at + IVec3::X * 3), "core:oak_planks");
    assert_eq!(key_at(&server, at + IVec3::new(3, 1, 0)), "core:oak_planks");
    assert_eq!(server.mods.pegs.len(), 1);
    assert!(key_at(&server, at - IVec3::X).ends_with("air"));
}

#[test]
fn a_structure_rests_on_a_whole_cell_when_the_rotation_stops() {
    let mut server = headless();
    let at = bench(&mut server);
    put(&mut server, at + IVec3::X, "core:oak_planks");
    power(&mut server, at);
    until(&mut server, 120, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 0.3)
    });
    unpower(&mut server, at);
    until(&mut server, 600, |s| driven(s).is_none());
    assert_eq!(key_at(&server, at + IVec3::X), "mecanique:piston_head");
    assert_eq!(key_at(&server, at + IVec3::X * 2), "core:oak_planks");
    // Sorti, le vérin cache toujours un tronçon : il en reste un de visible.
    assert_eq!(rods(&server, at), 1);
}

#[test]
fn a_carried_drill_digs_its_way_and_fills_the_chest_behind_it() {
    let mut server = headless();
    let at = bench(&mut server);
    let chest = at + IVec3::X;
    let drill = at + IVec3::X * 2;
    put(&mut server, chest, "core:chest");
    put(&mut server, drill, "mecanique:drill[facing=east]");
    server.peg_box(chest, drill);
    for x in 3..=4 {
        put(&mut server, at + IVec3::X * x, "core:stone");
    }
    power(&mut server, at);
    until(&mut server, 2400, |s| {
        driven(s).is_none() && key_at(s, at + IVec3::X * 4) == "mecanique:drill"
    });
    let chest = at + IVec3::X * 3;
    assert_eq!(key_at(&server, chest), "core:chest");
    let streamer = server.streamer();
    let stored: u32 = streamer
        .block_entity(chest)
        .and_then(|e| e.caps.as_ref()?.inventory.as_ref())
        .map(|inventory| {
            inventory
                .slots
                .iter()
                .flatten()
                .filter(|s| s.item == "core:cobblestone")
                .map(|s| s.count)
                .sum()
        })
        .unwrap_or(0);
    assert_eq!(stored, 2, "{:?}", streamer.block_entity(chest));
}

#[test]
fn breaking_a_piston_never_loses_a_rod() {
    let mut server = headless();
    let at = bench(&mut server);
    power(&mut server, at);
    // Cassé en plein mouvement.
    until(&mut server, 120, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 0.3)
    });
    put(&mut server, at, "core:air");
    until(&mut server, 600, |s| driven(s).is_none());
    steps(&mut server, 30);
    assert_eq!(rods(&server, at), 2);
}

#[test]
fn breaking_an_extended_piston_at_rest_gives_back_the_hidden_rod() {
    let mut server = headless();
    let at = bench(&mut server);
    power(&mut server, at);
    until(&mut server, 1500, |s| {
        driven(s).is_none() && key_at(s, at + IVec3::X * 2) == "mecanique:piston_head"
    });
    put(&mut server, at, "core:air");
    steps(&mut server, 30);
    assert_eq!(rods(&server, at), 2);
}

#[test]
fn a_world_saved_while_a_structure_moves_picks_the_movement_up_again() {
    let dir = std::env::temp_dir().join(format!("voxel-verin-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut server = headless_in(Some(dir.clone()));
    let at = bench(&mut server);
    put(&mut server, at + IVec3::X, "core:oak_planks");
    put(&mut server, at + IVec3::new(1, 1, 0), "core:oak_planks");
    server.peg_box(at + IVec3::X, at + IVec3::new(1, 1, 0));
    power(&mut server, at);
    until(&mut server, 120, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 0.3)
    });
    let (_, before) = driven(&server).unwrap();
    server.save_now();
    drop(server);

    let mut server = headless_in(Some(dir.clone()));
    let (_, after) = driven(&server).expect("la structure en mouvement est rechargée");
    assert_eq!(after, before);
    load(&mut server);
    until(&mut server, 1500, |s| {
        driven(s).is_none() && key_at(s, at + IVec3::X * 2) == "mecanique:piston_head"
    });
    assert_eq!(key_at(&server, at + IVec3::new(3, 1, 0)), "core:oak_planks");
    assert_eq!(server.mods.pegs.len(), 1);
    assert_eq!(rods(&server, at), 1);
    let _ = std::fs::remove_dir_all(&dir);
}
