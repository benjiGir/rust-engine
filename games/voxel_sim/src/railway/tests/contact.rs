//! Essais des chocs : l'élan passe d'une voiture à l'autre, l'attelage automatique accroche en
//! douceur, les tampons laissent accoster plus vite, le levier décroche, le jeu se prend au
//! démarrage, et le train bouscule qui se tient sur la voie.

use engine_voxel::{BlockAccess, GridId};
use glam::{IVec3, Vec3};

use super::cars::{assemble, block, board_and_drive, build, car, click_on, feet_to, step};
use crate::net::player_view::{Feedback, RailMotion, Sound};
use crate::net::protocol::{ClientMsg, ServerMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

const COUPLER: &str = "core:train_auto_coupler";

/// La voiture de [`build`], et une seconde plus loin à l'est. `couplers` : un attelage
/// automatique sur les deux bouts qui se font face ; `buffers` : des tampons sur la seconde.
fn two_cars(server: &mut VoxelServer, couplers: bool, buffers: bool) -> (IVec3, GridId, GridId) {
    let origin = build(server);
    let bogie = block(server, "mecanique:bogie", &[]);
    for x in [12, 16] {
        server.edit(origin + IVec3::new(x, 1, 0), bogie);
    }
    let planks = block(server, "core:oak_planks", &[]);
    for x in 13..=15 {
        server.edit(origin + IVec3::new(x, 1, 0), planks);
    }
    // Les deux bouts : un attelage automatique, ou une planche à la même place.
    let end = if couplers {
        block(server, "mecanique:auto_coupler", &[0])
    } else {
        planks
    };
    for x in [7, 11] {
        server.edit(origin + IVec3::new(x, 1, 0), end);
    }
    if buffers {
        let buffer = block(server, "mecanique:buffer", &[0]);
        server.edit(origin + IVec3::new(12, 2, 0), buffer);
    }
    let post = block(server, "mecanique:railyard", &[2]);
    server.edit(origin + IVec3::new(14, 0, 3), post);
    let first = assemble(server, origin);
    feet_to(server, origin.as_vec3() + Vec3::new(14.5, 0.0, 5.0));
    click_on(server, origin.as_vec3() + Vec3::new(14.5, 0.15, 3.5));
    let second = server
        .mods
        .subgrids
        .borrow()
        .ids()
        .into_iter()
        .find(|&id| id != first)
        .expect("la seconde voiture");
    board_and_drive(server, origin, first);
    (origin, first, second)
}

fn throttle(server: &mut VoxelServer, power: f32) {
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(power));
}

fn coupled(server: &VoxelServer, id: GridId) -> bool {
    server.mods.subgrids.borrow().couplings.train(id).cars.len() == 2
}

/// Pousse la première voiture à `power` jusqu'à ce que la seconde bouge ou s'accroche. Renvoie de
/// combien chacune avance vers l'est au pas suivant.
fn bump(server: &mut VoxelServer, power: f32, first: GridId, second: GridId) -> (f32, f32) {
    throttle(server, power);
    for _ in 0..600 {
        step(server, 1);
        if coupled(server, first) || car(server, second).1 != 0.0 {
            let before = [car(server, first).0.x, car(server, second).0.x];
            step(server, 1);
            return (
                (car(server, first).0.x - before[0]) * 60.0,
                (car(server, second).0.x - before[1]) * 60.0,
            );
        }
    }
    panic!("pas de contact : {:?}", car(server, first));
}

fn coupler_cell(server: &VoxelServer, id: GridId) -> (IVec3, String) {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let registry = grid.registry().clone();
    let cell = grid
        .cells()
        .find(|&c| registry.def(grid.block(c)).behavior.as_deref() == Some(COUPLER))
        .expect("un attelage");
    let key = registry.def(registry.base(grid.block(cell))).key.clone();
    (cell, key)
}

#[test]
fn a_car_that_bumps_another_hands_it_its_momentum() {
    let mut server = headless();
    let (_, first, second) = two_cars(&mut server, false, false);
    let (mine, theirs) = bump(&mut server, 0.5, first, second);
    assert!(!coupled(&server, first));
    assert!(theirs > 1.0, "la seconde part : {theirs}");
    assert!(
        mine < theirs - 0.1,
        "la première est freinée : {mine} {theirs}"
    );
}

#[test]
fn a_gentle_touch_couples_and_a_hard_one_bounces() {
    let mut server = headless();
    let (_, first, second) = two_cars(&mut server, true, false);
    bump(&mut server, 0.25, first, second);
    assert!(coupled(&server, first), "à deux blocs par seconde");

    let mut server = headless();
    let (_, first, second) = two_cars(&mut server, true, false);
    let (_, theirs) = bump(&mut server, 0.375, first, second);
    assert!(
        !coupled(&server, first),
        "à trois blocs par seconde, c'est trop"
    );
    assert!(theirs > 1.0, "elles se renvoient : {theirs}");

    let mut server = headless();
    let (_, first, second) = two_cars(&mut server, true, true);
    bump(&mut server, 0.375, first, second);
    assert!(coupled(&server, first), "les tampons amortissent");
    let received = server.replies.iter().any(|(_, msg)| {
        matches!(msg,
            ServerMsg::Feedback(Feedback::RailMotion(RailMotion::Impact { ends, force }))
            if *force > 150 && ends.iter().any(|&(car, _)| car == second)
        )
    });
    assert!(received, "les tampons réagissent au contact côté client");
    assert!(server.replies.iter().any(|(_, msg)| matches!(msg,
        ServerMsg::Feedback(Feedback::SoundAt { sound: Sound::Key(key), .. })
        if key == crate::world::sound_ids::TRAIN_COUPLE
    )));
}

#[test]
fn the_slack_is_taken_up_and_the_lever_unhooks() {
    let mut server = headless();
    let (_, first, second) = two_cars(&mut server, true, false);
    bump(&mut server, 0.25, first, second);
    let apart = |server: &VoxelServer| car(server, first).0.distance(car(server, second).0);
    step(&mut server, 30);
    let pulling = apart(&server);
    throttle(&mut server, -0.25);
    step(&mut server, 90);
    assert!(car(&server, first).1 < -1.0);
    let backing = apart(&server);
    let slack = 2.0 * engine_voxel::COUPLING_PLAY;
    assert!(
        (pulling - backing - slack).abs() < 0.03,
        "{pulling} puis {backing}"
    );
    throttle(&mut server, 0.0);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::TrainBrake(true));
    step(&mut server, 120);
    let (cell, key) = coupler_cell(&server, first);
    assert_eq!(key, "mecanique:auto_coupler_closed");
    assert!(server.use_car_auto_coupler(first, cell));
    assert!(!coupled(&server, first), "{:?}", server.replies);
    assert_eq!(coupler_cell(&server, first).1, "mecanique:auto_coupler");
    assert!(server.replies.iter().any(|(_, msg)| matches!(msg,
        ServerMsg::Feedback(Feedback::RailMotion(RailMotion::Release { car, cell: lever }))
        if *car == first && *lever == cell
    )));
}

#[test]
fn a_rolling_car_knocks_whoever_stands_on_the_track() {
    let mut server = headless();
    let origin = build(&mut server);
    let id = assemble(&mut server, origin);
    let entity = server.players.entity();
    server.ecs.remove::<crate::components::Predicted>(entity);
    let spot = origin.as_vec3() + Vec3::new(9.5, 0.2, 0.5);
    feet_to(&mut server, spot);
    let before = server.players.me().vitals.hits;
    if let Some(rail) = server
        .mods
        .subgrids
        .borrow()
        .get(id)
        .expect("la voiture")
        .borrow_mut()
        .rail
        .as_mut()
    {
        rail.speed = 8.0;
    }
    step(&mut server, 40);
    assert!(server.players.me().vitals.hits > before, "heurté");
}
