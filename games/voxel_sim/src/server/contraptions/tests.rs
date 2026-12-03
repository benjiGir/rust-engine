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

/// Un banc tournant : le pivot `kind` sur une roue debout, à qui il manque son eau, dans un
/// espace dégagé. Renvoie la case du pivot.
fn turntable(server: &mut VoxelServer, kind: &str) -> IVec3 {
    load(server);
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    let wheel = feet.floor().as_ivec3() + IVec3::new(10, 4, 0);
    for x in -5..=5 {
        for y in -1..=3 {
            for z in -5..=5 {
                let key = if y < 0 { "core:stone" } else { "core:air" };
                put(server, wheel + IVec3::new(x, y, z), key);
            }
        }
    }
    for d in [IVec3::X * 2, IVec3::new(1, 0, 1), IVec3::new(1, 0, -1)] {
        put(server, wheel + d, "core:glass");
    }
    put(server, wheel, "mecanique:water_wheel");
    put(
        server,
        wheel + IVec3::Y,
        &format!("mecanique:{kind}[facing=up]"),
    );
    steps(server, 30);
    wheel + IVec3::Y
}

fn spin(server: &mut VoxelServer, bearing: IVec3) {
    put(server, bearing + IVec3::new(1, -1, 0), "core:water");
}

fn still(server: &mut VoxelServer, bearing: IVec3) {
    put(server, bearing + IVec3::new(1, -1, 0), "core:air");
}

/// Inverse la roue (ce que fait la clé à molette) : elle relit son sens toute seule.
fn reverse(server: &mut VoxelServer, bearing: IVec3, reversed: bool) {
    let wheel = bearing - IVec3::Y;
    server
        .streamer_mut()
        .ensure_block_entity(wheel)
        .expect("la roue")
        .data = vec![u8::from(reversed)];
}

/// Une barre de deux planches sur le pivot, chevillées, vers l'est.
fn bar(server: &mut VoxelServer, bearing: IVec3) {
    let root = bearing + IVec3::Y;
    put(server, root, "core:oak_planks");
    put(server, root + IVec3::X, "core:oak_planks");
    server.peg_box(root, root + IVec3::X);
}

/// La case du bout de la barre.
fn tip(server: &VoxelServer, bearing: IVec3) -> Option<IVec3> {
    let root = bearing + IVec3::Y;
    [IVec3::X, IVec3::Z, IVec3::NEG_X, IVec3::NEG_Z]
        .into_iter()
        .map(|d| root + d)
        .find(|&at| key_at(server, at) == "core:oak_planks")
}

#[test]
fn a_pivot_turns_its_load_and_rests_on_a_quarter_when_the_rotation_stops() {
    let mut server = headless();
    let bearing = turntable(&mut server, "bearing");
    bar(&mut server, bearing);
    spin(&mut server, bearing);
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel.abs() > 1.5)
    });
    still(&mut server, bearing);
    until(&mut server, 900, |s| driven(s).is_none());
    steps(&mut server, 30);
    // Deux quarts de tour : la barre regarde l'ouest, toujours chevillée.
    assert_eq!(tip(&server, bearing), Some(bearing + IVec3::new(-1, 1, 0)));
    assert_eq!(server.mods.pegs.len(), 1);
    assert!(
        server
            .mods
            .pegs
            .linked(bearing + IVec3::Y, bearing + IVec3::new(-1, 1, 0))
    );
}

#[test]
fn a_pivot_whose_way_is_blocked_does_not_move() {
    let mut server = headless();
    let bearing = turntable(&mut server, "bearing");
    bar(&mut server, bearing);
    // Un poteau de chaque côté : aucun sens n'est libre.
    for z in [-1, 1] {
        put(&mut server, bearing + IVec3::new(1, 1, z), "core:stone");
    }
    spin(&mut server, bearing);
    steps(&mut server, 200);
    assert!(server.rotation_at(bearing).is_some_and(|s| s != 0.0));
    assert!(driven(&server).is_none());
    assert_eq!(tip(&server, bearing), Some(bearing + IVec3::new(1, 1, 0)));
}

#[test]
fn a_pivot_with_a_harvester_reaps_the_circle_it_sweeps() {
    let mut server = headless();
    let bearing = turntable(&mut server, "bearing");
    let root = bearing + IVec3::Y;
    put(&mut server, root, "core:chest");
    put(
        &mut server,
        root + IVec3::X,
        "mecanique:harvester[facing=south]",
    );
    server.peg_box(root, root + IVec3::X);
    let crop = bearing + IVec3::new(0, 1, 1);
    put(&mut server, crop - IVec3::Y, "core:farmland");
    put(&mut server, crop, "core:wheat_3");
    spin(&mut server, bearing);
    until(&mut server, 900, |s| key_at(s, crop) != "core:wheat_3");
    still(&mut server, bearing);
    until(&mut server, 900, |s| driven(s).is_none());
    let streamer = server.streamer();
    let wheat = server
        .registry
        .def(server.registry.base(streamer.world().block(root)))
        .key
        .clone();
    assert_eq!(wheat, "core:chest");
    let stored = streamer
        .block_entity(root)
        .and_then(|e| e.caps.as_ref()?.inventory.as_ref())
        .is_some_and(|i| i.slots.iter().flatten().any(|s| s.item == "core:wheat"));
    assert!(stored, "{:?}", streamer.block_entity(root));
}

#[test]
fn a_hinge_opens_a_quarter_waits_and_closes_the_other_way() {
    let mut server = headless();
    let hinge = turntable(&mut server, "hinge");
    bar(&mut server, hinge);
    // Un pivot tourne comme son arbre : il faut la roue inversée pour l'ouvrir.
    reverse(&mut server, hinge, true);
    spin(&mut server, hinge);
    until(&mut server, 600, |s| {
        driven(s).is_none() && key_at(s, hinge) == "mecanique:hinge_open"
    });
    let open = hinge + IVec3::new(0, 1, 1);
    assert_eq!(tip(&server, hinge), Some(open));
    // Elle tourne toujours, mais la porte reste ouverte.
    steps(&mut server, 240);
    assert!(driven(&server).is_none());
    assert_eq!(tip(&server, hinge), Some(open));
    reverse(&mut server, hinge, false);
    until(&mut server, 600, |s| {
        driven(s).is_none() && key_at(s, hinge) == "mecanique:hinge"
    });
    assert_eq!(tip(&server, hinge), Some(hinge + IVec3::new(1, 1, 0)));
    steps(&mut server, 240);
    assert!(driven(&server).is_none());
    assert_eq!(server.mods.pegs.len(), 1);
}

#[test]
fn a_world_saved_mid_turn_finishes_its_quarter() {
    let dir = std::env::temp_dir().join(format!("voxel-pivot-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut server = headless_in(Some(dir.clone()));
    let hinge = turntable(&mut server, "hinge");
    bar(&mut server, hinge);
    reverse(&mut server, hinge, true);
    spin(&mut server, hinge);
    until(&mut server, 600, |s| {
        driven(s).is_some_and(|(_, d)| d.travel.abs() > 0.3)
    });
    let (_, before) = driven(&server).unwrap();
    server.save_now();
    drop(server);

    let mut server = headless_in(Some(dir.clone()));
    let (id, after) = driven(&server).expect("la structure en mouvement est rechargée");
    assert_eq!(after, before);
    let yaw = server.mods.subgrids.borrow().get(id).unwrap().borrow().yaw;
    assert!((yaw - after.travel * std::f32::consts::FRAC_PI_2).abs() < 1e-4);
    load(&mut server);
    until(&mut server, 900, |s| {
        driven(s).is_none() && key_at(s, hinge) == "mecanique:hinge_open"
    });
    assert_eq!(tip(&server, hinge), Some(hinge + IVec3::new(0, 1, 1)));
    let _ = std::fs::remove_dir_all(dir);
}

mod carrier;
mod gantry;
mod lying;

/// Une poulie loin au-dessus d'une dalle, un plancher de deux planches chevillées pendu dessous.
fn hoist(server: &mut VoxelServer) -> IVec3 {
    load(server);
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    let at = feet.floor().as_ivec3() + IVec3::new(10, 7, 0);
    for x in -4..=4 {
        for y in -5..=3 {
            for z in -3..=3 {
                let key = if y == -5 { "core:stone" } else { "core:air" };
                put(server, at + IVec3::new(x, y, z), key);
            }
        }
    }
    put(server, at, "mecanique:rope_pulley");
    let hook = at - IVec3::Y;
    put(server, hook, "core:oak_planks");
    put(server, hook + IVec3::X, "core:oak_planks");
    server.peg_box(hook, hook + IVec3::X);
    steps(server, 30);
    at
}

/// Met la poulie en marche par une roue à aubes contre son arbre ; `up` : la roue à l'envers,
/// comme le fait la clé à molette.
fn wind(server: &mut VoxelServer, at: IVec3, up: bool) {
    let wheel = at + IVec3::X;
    put(server, wheel, "mecanique:water_wheel[axis=x]");
    server
        .streamer_mut()
        .ensure_block_entity(wheel)
        .expect("la roue")
        .data = vec![u8::from(up)];
    let water = wheel + IVec3::Y;
    for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        put(server, water + d, "core:glass");
    }
    put(server, water, "core:water");
    steps(server, 20);
    assert!(
        server
            .rotation_at(at)
            .is_some_and(|s| s != 0.0 && (s < 0.0) == up),
        "rotation : {:?}",
        server.rotation_at(at)
    );
}

#[test]
fn a_rope_pulley_lowers_its_load_to_the_ground_and_hauls_it_back() {
    let mut server = headless();
    let at = hoist(&mut server);
    let cell = |n: i32| at - IVec3::Y * n;
    wind(&mut server, at, false);
    // La dalle est à cinq cases : le plancher descend de trois, sur une corde de trois.
    until(&mut server, 900, |s| {
        driven(s).is_none() && key_at(s, cell(4)) == "core:oak_planks"
    });
    steps(&mut server, 60);
    for n in 1..=3 {
        assert_eq!(key_at(&server, cell(n)), "mecanique:rope", "case {n}");
    }
    assert_eq!(key_at(&server, cell(4) + IVec3::X), "core:oak_planks");
    assert!(server.mods.pegs.linked(cell(4), cell(4) + IVec3::X));
    put(&mut server, at + IVec3::new(1, 1, 0), "core:air");
    put(&mut server, at + IVec3::X, "core:air");
    steps(&mut server, 60);
    wind(&mut server, at, true);
    until(&mut server, 900, |s| {
        driven(s).is_none() && key_at(s, cell(1)) == "core:oak_planks"
    });
    steps(&mut server, 60);
    assert!(driven(&server).is_none());
    for n in 2..=4 {
        assert!(key_at(&server, cell(n)).ends_with("air"), "case {n}");
    }
    assert_eq!(key_at(&server, cell(1) + IVec3::X), "core:oak_planks");
}

#[test]
fn breaking_a_rope_pulley_takes_its_rope_back() {
    let mut server = headless();
    let at = hoist(&mut server);
    for n in 1..=3 {
        put(&mut server, at - IVec3::Y * n, "mecanique:rope");
    }
    put(&mut server, at, "core:air");
    for n in 1..=3 {
        assert!(
            key_at(&server, at - IVec3::Y * n).ends_with("air"),
            "case {n}"
        );
    }
}
