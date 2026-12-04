//! Essais de la plaque tournante : la voiture tourne avec son plateau et repart dans le nouveau
//! sens ; le plateau refuse ce qui n'y tient pas ou ce que le décor gêne.

use engine_voxel::{BlockId, GridId};
use glam::{IVec3, Vec3};

use super::cars::{assemble, block, board_and_drive, build, car, click_on, feet_to, step};
use crate::net::protocol::{Aim, ClientMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

/// La ligne de [`build`], un palier sous la case `under` : le plateau couvre les cases 0 à 8.
fn plate(server: &mut VoxelServer, under: i32) -> (IVec3, IVec3) {
    let origin = build(server);
    let pivot = origin + IVec3::new(under, -1, 0);
    let table = block(server, "mecanique:turntable", &[]);
    server.edit(pivot, table);
    (origin, pivot)
}

fn at(server: &VoxelServer, cell: IVec3) -> BlockId {
    server.streamer().world().block(cell)
}

fn yaw(server: &VoxelServer, id: GridId) -> f32 {
    let subs = server.mods.subgrids.borrow();
    subs.get(id).expect("la voiture").borrow().yaw
}

#[test]
fn a_car_turns_with_its_plate_and_leaves_on_the_new_line() {
    let mut server = headless();
    let (origin, pivot) = plate(&mut server, 4);
    let slanted = block(&server, "mecanique:track", &[1]);
    for k in 4..=14 {
        server.edit(origin + IVec3::new(4 + k, 0, -k), slanted);
    }
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let (before, _) = car(&server, id);
    let facing = yaw(&server, id);

    server.turn_table(pivot, -1).expect("elle tourne");
    assert!(at(&server, origin + IVec3::new(0, 0, 0)).is_air());
    assert_eq!(at(&server, origin + IVec3::new(7, 0, -3)), slanted);
    assert!(server.turn_table(pivot, -1).is_err(), "elle tourne déjà");
    step(&mut server, 60);
    let half = yaw(&server, id) - facing;
    assert!(half < -0.2 && half > -0.6, "à mi-course : {half}");
    step(&mut server, 90);
    let turned = yaw(&server, id) - facing;
    assert!(
        (turned + std::f32::consts::FRAC_PI_4).abs() < 1e-3,
        "{turned}"
    );
    let (after, speed) = car(&server, id);
    assert!(after.distance(before) < 1e-2, "{before} puis {after}");
    assert_eq!(speed, 0.0);
    // Le conducteur a tourné avec elle et garde ses commandes.
    let player = server.players.current_id();
    assert!(server.train_gauge(player).is_some());

    server.handle(player, ClientMsg::Throttle(0.25));
    step(&mut server, 480);
    let (gone, _) = car(&server, id);
    let moved = gone - after;
    assert!(
        moved.x > 3.0 && moved.z < -3.0,
        "vers le nord-est : {moved}"
    );
    assert!(
        (moved.x + moved.z).abs() < 0.2,
        "sur la diagonale : {moved}"
    );
}

#[test]
fn a_click_turns_the_plate_and_a_sneaking_click_turns_it_back() {
    let mut server = headless();
    let (origin, _) = plate(&mut server, 4);
    server.players.me_mut().inventory.slots = [None; crate::player::inventory::SLOTS];
    feet_to(&mut server, origin.as_vec3() + Vec3::new(0.5, 0.0, 2.5));
    click_on(&mut server, origin.as_vec3() + Vec3::new(0.5, 0.05, 0.5));
    let slanted = origin + IVec3::new(5, 0, 1);
    assert!(at(&server, origin).is_air(), "{:?}", server.replies);
    assert!(!at(&server, slanted).is_air());
    step(&mut server, 150);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(7.5, 0.0, 5.5));
    let entity = server.players.entity();
    let eye = crate::player::eye(&server.ecs, entity, 1.0);
    let end = origin.as_vec3() + Vec3::new(7.5, 0.05, 3.5);
    let aim = Aim {
        frame: None,
        eye,
        forward: (end - eye).normalize(),
    };
    let player = server.players.current_id();
    server.handle(
        player,
        ClientMsg::Use {
            aim,
            sneaking: true,
        },
    );
    assert!(
        !at(&server, origin).is_air(),
        "revenue : {:?}",
        server.replies
    );
    assert!(at(&server, slanted).is_air());
}

#[test]
fn a_car_that_overhangs_or_would_hit_something_stays_put() {
    let mut server = headless();
    let (origin, pivot) = plate(&mut server, 8);
    assemble(&mut server, origin);
    let why = server.turn_table(pivot, 1).expect_err("elle dépasse");
    assert!(why.contains("tout entière"), "{why}");

    let mut server = headless();
    let (origin, pivot) = plate(&mut server, 4);
    assemble(&mut server, origin);
    let planks = block(&server, "core:oak_planks", &[]);
    server.edit(origin + IVec3::new(5, 1, -1), planks);
    let why = server.turn_table(pivot, -1).expect_err("un mur");
    assert!(why.contains("gêne"), "{why}");
    assert!(!at(&server, origin).is_air(), "rien n'a bougé");
}

#[test]
fn a_signal_reaching_the_pivot_turns_an_empty_plate_once_each_time() {
    let mut server = headless();
    let (origin, pivot) = plate(&mut server, 4);
    // Le poste de montage serait sur le chemin du second cran.
    server.edit(origin + IVec3::new(4, 0, 3), BlockId::AIR);
    let lever = pivot + IVec3::new(0, 0, 1);
    server.edit(lever + IVec3::new(0, 0, 1), BlockId::AIR);
    let handle = block(&server, "core:lever", &[]);
    server.edit(lever, handle);
    step(&mut server, 3);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(4.5, 0.0, 3.5));
    let on_lever = lever.as_vec3() + Vec3::new(0.5, 0.1, 0.5);
    // Le signal arrive : un cran. Il repart : rien. Il revient : un autre.
    for cell in [
        IVec3::new(5, 0, 1),
        IVec3::new(5, 0, 1),
        IVec3::new(4, 0, 1),
    ] {
        click_on(&mut server, on_lever);
        step(&mut server, 150);
        assert!(at(&server, origin).is_air(), "{:?}", server.replies);
        assert!(!at(&server, origin + cell).is_air(), "{cell}");
    }
    assert!(!at(&server, origin + IVec3::new(4, 0, 0)).is_air());
}

#[test]
fn a_track_lever_beside_the_plate_turns_it() {
    let mut server = headless();
    let (origin, _) = plate(&mut server, 4);
    let lever = origin + IVec3::new(2, 0, 2);
    let handle = block(&server, "mecanique:track_switch", &[]);
    server.edit(lever, handle);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(2.5, 0.0, 5.0));
    click_on(&mut server, lever.as_vec3() + Vec3::new(0.5, 0.1, 0.5));
    assert!(at(&server, origin).is_air(), "{:?}", server.replies);
}
