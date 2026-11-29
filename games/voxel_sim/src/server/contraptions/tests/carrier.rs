//! Les wagonnets porteurs : prendre une structure, la mener le long d'une voie et la reposer.

use engine_ecs::Entity;
use glam::Vec3;

use super::lying::clearing;
use super::*;
use crate::components::Transform;
use crate::vehicles::carts::{self, Cart, CartKind, Ride};

/// Le niveau des rails d'une voie posée sur la dalle de [`clearing`].
const LEVEL: i32 = -3;

fn cell(base: IVec3, x: i32, z: i32) -> IVec3 {
    base + IVec3::new(x, LEVEL, z)
}

/// Le levier à côté du rail d'assemblage en `rail`.
fn lever(server: &mut VoxelServer, rail: IVec3, side: IVec3, on: bool) {
    let at = rail + side;
    let key = if on { "core:lever_on" } else { "core:air" };
    put(server, at, key);
    if on {
        server
            .streamer_mut()
            .ensure_block_entity(at)
            .expect("le levier")
            .power = 15;
    }
    steps(server, 10);
}

/// Une voie droite d'ouest en est, avec un rail d'assemblage en x = -2 et un autre en x = 2, et sur
/// le premier une planche surmontée d'une autre et flanquée de verre au sud, chevillées.
fn line(server: &mut VoxelServer) -> (IVec3, Entity) {
    let base = clearing(server);
    for x in -4..=4 {
        let key = if x == -2 || x == 2 {
            "mecanique:cart_assembler"
        } else {
            "core:rail"
        };
        put(server, cell(base, x, 0), key);
    }
    steps(server, 10);
    let cart = carts::place(
        &mut server.ecs,
        CartKind::Minecart,
        cell(base, -2, 0),
        Vec3::X,
    )
    .expect("un wagonnet sur le rail");
    steps(server, 10);
    load_up(server, cell(base, -2, 0));
    (base, cart)
}

/// Pose la charge d'essai au-dessus du rail.
fn load_up(server: &mut VoxelServer, rail: IVec3) {
    let root = rail + IVec3::Y;
    put(server, root, "core:oak_planks");
    put(server, root + IVec3::Y, "core:oak_planks");
    put(server, root + IVec3::Z, "core:glass");
    server.peg_box(root, root + IVec3::Y);
    server.peg_box(root, root + IVec3::Z);
}

fn position(server: &VoxelServer, cart: Entity) -> Vec3 {
    server
        .ecs
        .get::<Transform>(cart)
        .expect("le wagonnet")
        .position
}

/// Pousse le wagonnet, dans le sens où il va vers `toward`, jusqu'à ce que `done` soit vrai.
fn push_until(
    server: &mut VoxelServer,
    cart: Entity,
    toward: Vec3,
    done: impl Fn(&VoxelServer) -> bool,
) -> bool {
    let mut heading = toward;
    for _ in 0..900 {
        if done(server) {
            return true;
        }
        if let Some(mut state) = server.ecs.get_mut::<Cart>(cart)
            && let Ride::Rail(motion) = &mut state.ride
        {
            // En virage, il garde son élan ; sur une ligne droite, on vise `toward`.
            let along = motion.tangent().dot(heading);
            let along = if along.abs() > 0.1 {
                along
            } else {
                motion.velocity().dot(motion.tangent())
            };
            motion.speed = 2.5f32.copysign(along);
            heading = motion.velocity().normalize_or(heading);
        }
        server.fixed_step(1.0 / 60.0);
    }
    false
}

fn load_position(server: &VoxelServer) -> Vec3 {
    let (id, _) = driven(server).expect("une charge");
    let subs = server.mods.subgrids.borrow();
    subs.get(id).unwrap().borrow().position
}

#[test]
fn a_powered_assembler_loads_a_cart_which_unloads_on_the_next_one() {
    let mut server = headless();
    let (base, cart) = line(&mut server);
    let (from, to) = (cell(base, -2, 0), cell(base, 2, 0));
    assert!(driven(&server).is_none(), "sans courant, il ne prend rien");
    lever(&mut server, from, IVec3::NEG_Z, true);
    let (_, drive) = driven(&server).expect("la charge est prise");
    assert!(drive.cart().is_some());
    assert_eq!(key_at(&server, from + IVec3::Y), "core:air");
    assert_eq!(key_at(&server, from + IVec3::new(0, 1, 1)), "core:air");
    // Chargé, il ne se casse pas.
    server.break_cart(cart);
    assert!(server.ecs.get::<Cart>(cart).is_some());

    lever(&mut server, to, IVec3::NEG_Z, true);
    let middle = base.x as f32 + 0.5;
    assert!(push_until(&mut server, cart, Vec3::X, |s| {
        position(s, cart).x > middle
    }));
    let load = load_position(&server);
    assert!((load.x - position(&server, cart).x).abs() < 0.01);
    assert!(push_until(&mut server, cart, Vec3::X, |s| {
        driven(s).is_none()
    }));
    assert_eq!(key_at(&server, to + IVec3::Y), "core:oak_planks");
    assert_eq!(key_at(&server, to + IVec3::Y * 2), "core:oak_planks");
    assert_eq!(key_at(&server, to + IVec3::new(0, 1, 1)), "core:glass");
    assert_eq!(key_at(&server, to), "mecanique:cart_assembler");
    // Les chevilles sont revenues avec les blocs.
    assert!(server.mods.pegs.linked(to + IVec3::Y, to + IVec3::Y * 2));
}

#[test]
fn a_wall_stops_a_loaded_cart() {
    let mut server = headless();
    let (base, cart) = line(&mut server);
    lever(&mut server, cell(base, -2, 0), IVec3::NEG_Z, true);
    assert!(driven(&server).is_some());
    // Un linteau au niveau du haut de la charge : le wagonnet passerait, pas elle.
    let lintel = cell(base, 1, 0) + IVec3::Y * 2;
    put(&mut server, lintel, "core:stone");
    assert!(!push_until(&mut server, cart, Vec3::X, |s| {
        position(s, cart).x > lintel.x as f32 + 0.2
    }));
    let reached = position(&server, cart).x;
    assert!(
        reached > lintel.x as f32 - 1.0 && reached < lintel.x as f32 + 0.2,
        "arrêté contre le linteau : {reached}"
    );
    assert!((load_position(&server).x - reached).abs() < 0.01);
    assert_eq!(key_at(&server, lintel), "core:stone");
}

/// Le contenu du coffre de la structure portée.
fn aboard(server: &VoxelServer) -> Vec<String> {
    let (id, _) = driven(server).expect("une charge");
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).unwrap().borrow();
    grid.cells()
        .filter_map(|c| {
            let inventory = grid.block_entity(c)?.caps.as_ref()?.inventory.as_ref()?;
            Some(inventory.slots.iter().flatten().map(|s| s.item.clone()))
        })
        .flatten()
        .collect()
}

#[test]
fn tools_on_a_cart_dig_their_way_and_reap_what_they_pass() {
    let mut server = headless();
    let (base, cart) = line(&mut server);
    let from = cell(base, -2, 0);
    // Sur le verre : un foret tourné vers l'est, un coffre au-dessus, une faucheuse au flanc.
    put(&mut server, from + IVec3::Y, "mecanique:drill[facing=east]");
    put(&mut server, from + IVec3::Y * 2, "core:chest");
    put(
        &mut server,
        from + IVec3::new(0, 1, 1),
        "mecanique:harvester[facing=south]",
    );
    server.peg_box(from + IVec3::Y, from + IVec3::Y * 2);
    server.peg_box(from + IVec3::Y, from + IVec3::new(0, 1, 1));
    let wall = cell(base, 0, 0) + IVec3::Y;
    put(&mut server, wall, "core:stone");
    let soil = cell(base, 0, 1);
    put(&mut server, soil, "core:farmland");
    put(&mut server, soil + IVec3::Y, "core:wheat_3");
    lever(&mut server, from, IVec3::NEG_Z, true);
    assert!(driven(&server).is_some());

    let past = wall.x as f32 + 1.2;
    assert!(push_until(&mut server, cart, Vec3::X, |s| {
        position(s, cart).x > past
    }));
    assert_eq!(key_at(&server, wall), "core:air");
    assert_ne!(key_at(&server, soil + IVec3::Y), "core:wheat_3");
    let loot = aboard(&server);
    assert!(loot.iter().any(|i| i == "core:cobblestone"), "{loot:?}");
    assert!(loot.iter().any(|i| i == "core:wheat"), "{loot:?}");
}

#[test]
fn a_cart_keeps_its_load_when_there_is_no_room() {
    let mut server = headless();
    let (base, cart) = line(&mut server);
    let (from, to) = (cell(base, -2, 0), cell(base, 2, 0));
    lever(&mut server, from, IVec3::NEG_Z, true);
    assert!(push_until(&mut server, cart, Vec3::X, |s| {
        position(s, cart).x >= to.x as f32 + 0.45
    }));
    if let Some(mut state) = server.ecs.get_mut::<Cart>(cart)
        && let Ride::Rail(motion) = &mut state.ride
    {
        motion.speed = 0.0;
    }
    put(&mut server, to + IVec3::new(0, 1, 1), "core:stone");
    lever(&mut server, to, IVec3::NEG_Z, true);
    assert!(driven(&server).is_some_and(|(_, d)| d.cart().is_some()));
    assert_eq!(key_at(&server, to + IVec3::Y), "core:air");
    // La place libérée, couper puis rétablir le courant la repose.
    put(&mut server, to + IVec3::new(0, 1, 1), "core:air");
    lever(&mut server, to, IVec3::NEG_Z, false);
    lever(&mut server, to, IVec3::NEG_Z, true);
    assert!(driven(&server).is_none());
    assert_eq!(key_at(&server, to + IVec3::new(0, 1, 1)), "core:glass");
}

#[test]
fn a_curve_turns_the_load_with_the_cart() {
    let mut server = headless();
    let base = clearing(&mut server);
    // D'ouest en est le long de z = -1, puis un virage vers le sud en x = 2.
    for x in -3..=1 {
        let key = if x == -2 {
            "mecanique:cart_assembler"
        } else {
            "core:rail"
        };
        put(&mut server, cell(base, x, -1), key);
    }
    put(&mut server, cell(base, 2, 0), "core:rail");
    put(&mut server, cell(base, 2, 1), "mecanique:cart_assembler");
    put(&mut server, cell(base, 2, 2), "core:rail");
    put(&mut server, cell(base, 2, -1), "core:rail");
    steps(&mut server, 10);
    let (from, to) = (cell(base, -2, -1), cell(base, 2, 1));
    let cart = carts::place(&mut server.ecs, CartKind::Minecart, from, Vec3::X).unwrap();
    steps(&mut server, 10);
    load_up(&mut server, from);
    // La planche flanquée au sud devient une bûche couchée d'est en ouest.
    put(&mut server, from + IVec3::new(0, 1, 1), "core:oak_x_log");
    server.peg_box(from + IVec3::Y, from + IVec3::new(0, 1, 1));
    lever(&mut server, from, IVec3::NEG_Z, true);
    assert!(driven(&server).is_some());
    lever(&mut server, to, IVec3::X, true);
    assert!(push_until(&mut server, cart, Vec3::X, |s| {
        driven(s).is_none()
    }));
    assert_eq!(key_at(&server, to + IVec3::Y), "core:oak_planks");
    // Parti vers l'est avec la bûche à sa droite, il arrive vers le sud : elle est à l'ouest.
    assert_eq!(key_at(&server, to + IVec3::new(-1, 1, 0)), "core:oak_z_log");
}

#[test]
fn a_world_saved_with_a_loaded_cart_keeps_it_loaded() {
    let dir = std::env::temp_dir().join(format!("voxel-carrier-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut server = headless_in(Some(dir.clone()));
    let (base, cart) = line(&mut server);
    lever(&mut server, cell(base, -2, 0), IVec3::NEG_Z, true);
    lever(&mut server, cell(base, 2, 0), IVec3::NEG_Z, true);
    let middle = base.x as f32 + 0.5;
    assert!(push_until(&mut server, cart, Vec3::X, |s| {
        position(s, cart).x > middle
    }));
    let (_, before) = driven(&server).unwrap();
    server.save_now();
    drop(server);

    let mut server = headless_in(Some(dir.clone()));
    let (_, after) = driven(&server).expect("la charge est rechargée");
    assert_eq!(after, before);
    load(&mut server);
    steps(&mut server, 10);
    let cart = carts::all(&server.ecs)[0];
    assert!((load_position(&server).x - position(&server, cart).x).abs() < 0.01);
    assert!(push_until(&mut server, cart, Vec3::X, |s| {
        driven(s).is_none()
    }));
    assert_eq!(
        key_at(&server, cell(base, 2, 0) + IVec3::new(0, 1, 1)),
        "core:glass"
    );
    let _ = std::fs::remove_dir_all(dir);
}
