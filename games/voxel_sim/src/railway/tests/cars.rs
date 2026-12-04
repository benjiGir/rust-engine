//! Essais des voitures : poser des bogies, assembler au poste, conduire à bord, s'arrêter
//! devant un obstacle et démonter sans rien perdre.

use engine_voxel::{BlockId, GridId};
use glam::{IVec3, Vec3};

use super::{ground, hold};
use crate::components::{OnGrid, Transform};
use crate::net::protocol::{Aim, ClientMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

pub(super) fn step(server: &mut VoxelServer, count: u32) {
    for _ in 0..count {
        server.sim_step += 1;
        server.fixed_step(1.0 / 60.0);
        server.update_trains();
    }
}

pub(super) fn block(server: &VoxelServer, key: &str, states: &[u8]) -> BlockId {
    let base = server.registry.id(key).expect(key);
    if states.is_empty() {
        base
    } else {
        server.registry.variant(base, states)
    }
}

pub(super) fn feet_to(server: &mut VoxelServer, at: Vec3) {
    let entity = server.players.entity();
    server
        .ecs
        .get_mut::<Transform>(entity)
        .expect("un joueur")
        .position = at;
    server.forget_last_move();
}

/// Un clic droit sur le point `at` du monde.
pub(super) fn click_on(server: &mut VoxelServer, at: Vec3) {
    let entity = server.players.entity();
    let eye = crate::player::eye(&server.ecs, entity, 1.0);
    let aim = Aim {
        frame: None,
        eye,
        forward: (at - eye).normalize(),
    };
    let player = server.players.current_id();
    server.handle(
        player,
        ClientMsg::Use {
            aim,
            sneaking: false,
        },
    );
}

/// Une ligne vers l'est, deux bogies, un plancher, un poste de conduite tourné pour avancer
/// vers l'est, et un poste de montage au bord de la voie.
pub(super) fn build(server: &mut VoxelServer) -> IVec3 {
    build_on(server, |_| "mecanique:track")
}

/// Comme `build`, la voie de chaque case étant choisie par `key`.
fn build_on(server: &mut VoxelServer, key: impl Fn(i32) -> &'static str) -> IVec3 {
    // Les essais de conduite vont au bout de la voie à fond : le déraillement a les siens.
    server.derailment = false;
    let origin = ground(server);
    for x in 0..=22 {
        let track = block(server, key(x), &[2]);
        server.edit(origin + IVec3::new(x, 0, 0), track);
    }
    let bogie = block(server, "mecanique:bogie", &[]);
    for x in [2, 6] {
        server.edit(origin + IVec3::new(x, 1, 0), bogie);
    }
    let planks = block(server, "core:oak_planks", &[]);
    for x in 3..=5 {
        server.edit(origin + IVec3::new(x, 1, 0), planks);
    }
    // Le pupitre regarde l'ouest : on s'y tient à l'ouest, tourné vers l'est.
    let controls = block(server, "mecanique:train_controls", &[3]);
    server.edit(origin + IVec3::new(5, 2, 0), controls);
    let post = block(server, "mecanique:railyard", &[2]);
    server.edit(origin + IVec3::new(4, 0, 3), post);
    origin
}

pub(super) fn assemble(server: &mut VoxelServer, origin: IVec3) -> GridId {
    feet_to(server, origin.as_vec3() + Vec3::new(4.5, 0.0, 5.0));
    click_on(server, origin.as_vec3() + Vec3::new(4.5, 0.15, 3.5));
    let ids = server.mods.subgrids.borrow().ids();
    assert_eq!(ids.len(), 1, "une voiture");
    ids[0]
}

/// Où est le milieu de la voiture, et sa vitesse.
pub(super) fn car(server: &VoxelServer, id: GridId) -> (Vec3, f32) {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    (grid.position, grid.rail.as_ref().expect("sur rails").speed)
}

/// Monte sur le plancher, à l'ouest du poste, et prend les commandes.
pub(super) fn board_and_drive(server: &mut VoxelServer, origin: IVec3, id: GridId) {
    // Sans fenêtre ici : le serveur simule le joueur, et le fait monter à bord.
    let entity = server.players.entity();
    server.ecs.remove::<crate::components::Predicted>(entity);
    feet_to(server, origin.as_vec3() + Vec3::new(3.5, 2.0, 0.5));
    step(server, 5);
    assert_eq!(server.ecs.get::<OnGrid>(entity).map(|g| g.0), Some(id));
    click_on(server, origin.as_vec3() + Vec3::new(5.5, 2.6, 0.5));
    assert!(server.train_gauge(server.players.current_id()).is_some());
}

#[test]
fn a_car_is_assembled_driven_with_its_driver_and_put_back() {
    let mut server = headless();
    let origin = build(&mut server);
    let id = assemble(&mut server, origin);
    let bogie_cell = origin + IVec3::new(2, 1, 0);
    assert!(server.streamer().world().block(bogie_cell).is_air());
    let track = server
        .streamer()
        .world()
        .block(origin + IVec3::new(2, 0, 0));
    assert!(
        engine_voxel::track_axis(&server.registry, track).is_some(),
        "la voie reste"
    );
    let start = car(&server, id).0;
    assert!(
        start.distance(origin.as_vec3() + Vec3::new(4.5, 1.0, 0.5)) < 0.01,
        "{start}"
    );

    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    let entity = server.players.entity();
    let aboard = |server: &VoxelServer| {
        server
            .ecs
            .get::<Transform>(entity)
            .expect("un joueur")
            .position
            - car(server, id).0
    };
    let before = aboard(&server);
    step(&mut server, 150);
    let (here, speed) = car(&server, id);
    assert!(here.x - start.x > 4.0 && speed > 4.0, "{here} {speed}");
    assert!(aboard(&server).distance(before) < 0.1, "le conducteur suit");

    // Au point mort, le frein serré, elle s'arrête.
    server.handle(player, ClientMsg::Throttle(0.0));
    server.handle(player, ClientMsg::TrainBrake(true));
    step(&mut server, 200);
    let (stopped, speed) = car(&server, id);
    assert_eq!(speed, 0.0);

    // On quitte le poste, puis on la démonte là où elle est.
    click_on(&mut server, stopped + Vec3::new(1.0, 1.6, 0.0));
    assert_eq!(server.train_gauge(player), None);
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 30);
    assert_eq!(car(&server, id).1, 0.0, "plus de conducteur");
    let post = origin.as_vec3() + Vec3::new(4.5, 0.15, 3.5);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(4.5, 0.0, 5.0));
    step(&mut server, 2);
    click_on(&mut server, post);
    assert!(server.mods.subgrids.borrow().is_empty(), "démontée");
    let moved = (stopped.x - start.x).round() as i32;
    for (x, y, key) in [
        (2, 1, "mecanique:bogie"),
        (3, 1, "core:oak_planks"),
        (6, 1, "mecanique:bogie"),
        (5, 2, "mecanique:train_controls"),
    ] {
        let at = origin + IVec3::new(x + moved, y, 0);
        let found = server.streamer().world().block(at);
        let name = &server.registry.def(server.registry.base(found)).key;
        assert_eq!(name, key, "en {x},{y} décalé de {moved}");
    }
}

#[test]
fn a_car_stops_before_a_wall_and_needs_its_track() {
    let mut server = headless();
    let origin = build(&mut server);
    // Un bogie sans voie : rien ne s'assemble.
    server.edit(origin + IVec3::new(2, 0, 0), BlockId::AIR);
    let from = origin.as_vec3() + Vec3::new(4.5, 0.0, 5.0);
    feet_to(&mut server, from);
    click_on(&mut server, origin.as_vec3() + Vec3::new(4.5, 0.15, 3.5));
    assert!(server.mods.subgrids.borrow().is_empty());
    let track = block(&server, "mecanique:track", &[2]);
    server.edit(origin + IVec3::new(2, 0, 0), track);
    let id = assemble(&mut server, origin);

    let stone = block(&server, "core:stone", &[]);
    server.edit(origin + IVec3::new(14, 2, 0), stone);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let (here, speed) = car(&server, id);
    assert_eq!(speed, 0.0);
    // Le poste (à une case et demie devant le milieu) s'arrête contre le mur.
    let front = here.x - origin.x as f32;
    assert!((11.0..13.5).contains(&front), "{front}");
    // Au bout de la voie en reculant.
    server.handle(player, ClientMsg::Throttle(-1.0));
    step(&mut server, 500);
    let (here, speed) = car(&server, id);
    assert_eq!(speed, 0.0);
    assert!((here.x - origin.x as f32 - 2.5).abs() < 0.05, "{here}");
}

#[test]
fn a_bogie_only_goes_on_a_track() {
    let mut server = headless();
    let origin = ground(&mut server);
    let item = hold(&mut server, 1);
    let bogie = server
        .content
        .items
        .id("mecanique:bogie")
        .expect("le bogie");
    let items = server.content.items.clone();
    let inventory = &mut server.players.me_mut().inventory;
    inventory.slots = [None; crate::player::inventory::SLOTS];
    inventory.add(bogie, 2, &items);
    assert_ne!(item, bogie);
    let track = block(&server, "mecanique:track", &[2]);
    server.edit(origin + IVec3::new(3, 0, 0), track);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(0.5, 0.0, 0.5));
    // Sur le sol nu : refusé.
    click_on(&mut server, origin.as_vec3() + Vec3::new(2.5, 0.0, 1.5));
    assert_eq!(server.players.me().inventory.count(bogie), 2);
    assert!(
        server
            .streamer()
            .world()
            .block(origin + IVec3::new(2, 0, 1))
            .is_air()
    );
    // Sur la voie : posé juste au-dessus.
    click_on(&mut server, origin.as_vec3() + Vec3::new(3.5, 0.02, 0.5));
    assert_eq!(server.players.me().inventory.count(bogie), 1);
    let above = origin + IVec3::new(3, 1, 0);
    assert!(!server.streamer().world().block(above).is_air());
    assert!(server.streamer().block_entity(above).is_some(), "signalé");
}

#[test]
fn two_cars_are_coupled_driven_as_one_train_and_parted() {
    let mut server = headless();
    let origin = build(&mut server);
    let first = assemble(&mut server, origin);
    // Une seconde voiture plus loin sur la même ligne.
    let bogie = block(&server, "mecanique:bogie", &[]);
    let planks = block(&server, "core:oak_planks", &[]);
    for x in [11, 15] {
        server.edit(origin + IVec3::new(x, 1, 0), bogie);
    }
    for x in 12..=14 {
        server.edit(origin + IVec3::new(x, 1, 0), planks);
    }
    let second = server
        .assemble_train(origin + IVec3::new(11, 1, 0))
        .expect("assemblée");

    // La barre d'attelage, sur la moitié avant de la première.
    let drawbar = server
        .content
        .items
        .id("mecanique:drawbar")
        .expect("la barre");
    let items = server.content.items.clone();
    let inventory = &mut server.players.me_mut().inventory;
    inventory.slots = [None; crate::player::inventory::SLOTS];
    inventory.selected = 0;
    inventory.add(drawbar, 1, &items);
    let side = origin.as_vec3() + Vec3::new(5.5, 1.5, 0.95);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(5.5, 0.0, 3.0));
    click_on(&mut server, side);
    let train = server.mods.subgrids.borrow().couplings.train(first);
    assert_eq!(train.cars.len(), 2, "attelées");

    // Conduite depuis la première, les deux avancent d'autant jusqu'au bout de la voie.
    server.players.me_mut().inventory.slots[0] = None;
    board_and_drive(&mut server, origin, first);
    let player = server.players.current_id();
    let start = [car(&server, first).0, car(&server, second).0];
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let here = [car(&server, first).0, car(&server, second).0];
    for (here, start) in here.iter().zip(start) {
        // À un jeu d'attelage près : celle qui suit attend qu'il se tende.
        let off = (here.x - start.x - 7.0).abs();
        assert!(off < 0.05 + engine_voxel::COUPLING_PLAY, "{start} {here}");
    }
    assert_eq!(car(&server, second).1, 0.0, "au bout");
    server.handle(player, ClientMsg::Throttle(-1.0));
    step(&mut server, 500);
    let back = car(&server, first).0;
    assert!((back.x - origin.x as f32 - 2.5).abs() < 0.05, "{back}");

    // Détachée, la première part seule, rejoint l'autre et la pousse devant elle.
    server.handle(player, ClientMsg::Throttle(0.0));
    step(&mut server, 5);
    server
        .hitch(engine_voxel::CarEnd {
            car: first,
            front: true,
        })
        .expect("détachées");
    let left = car(&server, second).0;
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 300);
    let pushed = car(&server, second).0;
    assert!(pushed.x > left.x + 0.5, "poussée : {pushed} {left}");
    let moved = car(&server, first).0;
    assert!(
        moved.x < pushed.x - 3.0,
        "sans la traverser : {moved} {pushed}"
    );

    // Réattelées, puis la première démontée : plus d'attelage.
    server.handle(player, ClientMsg::Throttle(0.0));
    server.handle(player, ClientMsg::TrainBrake(true));
    step(&mut server, 200);
    // La seconde, assemblée sans poste, a son avant à l'ouest.
    server
        .hitch(engine_voxel::CarEnd {
            car: second,
            front: true,
        })
        .expect("attelées");
    server.dismantle_train(first).expect("démontée");
    assert!(server.mods.subgrids.borrow().couplings.is_empty());
    assert_eq!(server.train_gauge(player), None);
}

#[test]
fn a_buffer_stop_halts_a_car_right_against_its_beam() {
    let mut server = headless();
    let origin = build(&mut server);
    let id = assemble(&mut server, origin);
    // Posé face à la voie, sur un tronçon.
    let buffer = block(&server, "mecanique:buffer_stop", &[1]);
    server.edit(origin + IVec3::new(12, 1, 0), buffer);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    let (mut top, mut last): (f32, f32) = (0.0, 0.0);
    for _ in 0..600 {
        step(&mut server, 1);
        let speed = car(&server, id).1;
        top = top.max(speed);
        if speed > 0.0 {
            last = speed;
        }
    }
    // Il a pris de la vitesse, puis il est arrivé au pas.
    assert!(top > 2.5, "{top}");
    assert!(last < 1.2, "arrivé à {last}");
    let (here, speed) = car(&server, id);
    assert_eq!(speed, 0.0);
    // Le nez de la voiture (2,5 blocs devant le milieu) touche la traverse, au milieu de sa case.
    let nose = here.x - origin.x as f32 + 2.5;
    assert!((12.3..=12.51).contains(&nose), "{nose}");
}

#[test]
fn a_car_runs_on_narrow_track_but_stops_where_the_gauge_changes() {
    // Toute en voie étroite : la voiture avance jusqu'au bout.
    let mut server = headless();
    let origin = build_on(&mut server, |_| "mecanique:track_narrow");
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let (here, _) = car(&server, id);
    assert!(here.x - origin.x as f32 > 16.0, "{here}");
    // Voie large après la case 11 : les deux voies ne se joignent pas, la voiture s'arrête avant.
    let mut server = headless();
    let origin = build_on(&mut server, |x| {
        if x <= 11 {
            "mecanique:track_narrow"
        } else {
            "mecanique:track"
        }
    });
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let (here, speed) = car(&server, id);
    assert_eq!(speed, 0.0);
    assert!(here.x - origin.x as f32 + 2.0 < 12.0, "{here}");
}

#[test]
fn a_car_runs_on_wide_track_and_wide_track_does_not_join_the_others() {
    let mut server = headless();
    let origin = build_on(&mut server, |_| "mecanique:track_wide");
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let (here, _) = car(&server, id);
    assert!(here.x - origin.x as f32 > 16.0, "{here}");
    // Voie étroite puis voie large : elles ne se joignent pas non plus.
    let mut server = headless();
    let origin = build_on(&mut server, |x| {
        if x <= 11 {
            "mecanique:track_wide"
        } else {
            "mecanique:track_narrow"
        }
    });
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let (here, speed) = car(&server, id);
    assert_eq!(speed, 0.0);
    assert!(here.x - origin.x as f32 + 2.0 < 12.0, "{here}");
}

#[test]
fn phantom_track_is_standard_track_to_the_trains() {
    let mut server = headless();
    let phantom = server.registry.id("mecanique:track_phantom").expect("voie");
    assert!(engine_voxel::track_phantom(&server.registry, phantom));
    // Moitié voie ordinaire, moitié fantôme : elles se joignent.
    let origin = build_on(&mut server, |x| {
        if x <= 11 {
            "mecanique:track"
        } else {
            "mecanique:track_phantom"
        }
    });
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let (here, _) = car(&server, id);
    assert!(here.x - origin.x as f32 > 16.0, "{here}");
}

#[test]
fn a_car_runs_on_a_monorail_which_joins_only_monorail() {
    let mut server = headless();
    let origin = build_on(&mut server, |_| "mecanique:track_mono");
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let (here, _) = car(&server, id);
    assert!(here.x - origin.x as f32 > 16.0, "{here}");

    let mut server = headless();
    let origin = build_on(&mut server, |x| {
        if x <= 11 {
            "mecanique:track_mono"
        } else {
            "mecanique:track"
        }
    });
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 400);
    let (here, speed) = car(&server, id);
    assert_eq!(speed, 0.0);
    assert!(here.x - origin.x as f32 + 2.0 < 12.0, "{here}");
}
