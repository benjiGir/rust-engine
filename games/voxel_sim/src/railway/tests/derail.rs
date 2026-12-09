//! Essais du déraillement : le bout de voie à fond ou en douceur, le choc violent, la courbe
//! serrée, et le cric qui repose la voiture.

use engine_voxel::{BlockId, GridId, track_links};
use glam::{IVec3, Vec3};

use super::cars::{assemble, block, board_and_drive, build, car, step};
use super::{click, hold};
use crate::net::player_view::{Feedback, RailMotion, Sound};
use crate::net::protocol::{ClientMsg, ServerMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

fn on_rails(server: &VoxelServer, id: GridId) -> bool {
    let subs = server.mods.subgrids.borrow();
    subs.get(id).expect("la voiture").borrow().rail.is_some()
}

fn blocks(server: &VoxelServer, id: GridId) -> usize {
    server
        .mods
        .subgrids
        .borrow()
        .get(id)
        .expect("là")
        .borrow()
        .len()
}

fn throttle(server: &mut VoxelServer, power: f32) {
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(power));
}

/// Une voiture conduite à `power` pendant `steps` pas sur la ligne de [`build`].
fn run(power: f32, steps: u32, derailment: bool) -> (VoxelServer, IVec3, GridId) {
    let mut server = headless();
    let origin = build(&mut server);
    server.derailment = derailment;
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    throttle(&mut server, power);
    step(&mut server, steps);
    (server, origin, id)
}

#[test]
fn the_end_of_the_line_taken_fast_throws_the_car_off_with_all_it_carries() {
    let (server, origin, id) = run(1.0, 400, true);
    assert!(!on_rails(&server, id), "{:?}", server.replies);
    assert_eq!(blocks(&server, id), 6, "rien n'est détruit");
    assert!(server.replies.iter().any(|(_, msg)| matches!(msg,
        ServerMsg::Feedback(Feedback::RailMotion(RailMotion::Derail { contacts, .. }))
        if contacts[0].distance(contacts[1]) > 1.0
    )));
    assert!(server.replies.iter().any(|(_, msg)| matches!(msg,
        ServerMsg::Feedback(Feedback::SoundAt { sound: Sound::Key(key), .. })
        if key == crate::world::sound_ids::TRAIN_DERAIL
    )));
    let subs = server.mods.subgrids.borrow();
    let at = subs.get(id).expect("là").borrow().position;
    assert!(at.x > origin.x as f32 + 17.0, "partie vers l'avant : {at}");
    assert_eq!(server.train_gauge(server.players.current_id()), None);
}

#[test]
fn a_car_off_its_rails_lies_on_the_ground_bogies_and_all() {
    let (mut server, origin, id) = run(1.0, 400, true);
    step(&mut server, 300);
    let bogie = block(&server, "mecanique:bogie", &[]);
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("là").borrow();
    assert!(grid.tilt_angle() > 1.0, "couchée : {}", grid.tilt_angle());
    let nose = grid.nose.abs();
    let across = Vec3::new(nose.z, 0.0, nose.x);
    let mut lowest = f32::MAX;
    for cell in grid.cells().filter(|&c| grid.world().block(c) == bogie) {
        let under = cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
        for corner in 0..8 {
            let sign = |bit: u32| if corner >> bit & 1 == 0 { -1.0 } else { 1.0 };
            let down = if corner >> 2 & 1 == 0 { -0.76 } else { 0.0 };
            let local = under + nose * 1.05 * sign(0) + across * sign(1) + Vec3::Y * down;
            lowest = lowest.min(grid.to_world(local).y - origin.y as f32);
        }
    }
    assert!(
        lowest.abs() < 0.1,
        "un bogie touche le sol sans s'y enfoncer : {lowest}"
    );
}

#[test]
fn a_slow_arrival_or_a_world_without_derailment_just_stops() {
    for (power, derailment) in [(0.375, true), (1.0, false)] {
        let (server, _, id) = run(power, 600, derailment);
        assert!(on_rails(&server, id), "{power} {derailment}");
        assert_eq!(car(&server, id).1, 0.0);
    }
}

#[test]
fn the_jack_puts_the_car_back_on_a_straight_track() {
    let (mut server, origin, id) = run(1.0, 400, true);
    step(&mut server, 200);
    assert!(server.rerail_at(origin + IVec3::new(30, 0, 0)).is_err());
    server
        .rerail_at(origin + IVec3::new(8, 0, 0))
        .expect("reposée");
    assert!(server.replies.iter().any(|(_, msg)| matches!(
        msg,
        ServerMsg::Feedback(Feedback::RailMotion(RailMotion::Jack { .. }))
    )));
    assert!(on_rails(&server, id));
    let (at, speed) = car(&server, id);
    let wanted = origin.as_vec3() + Vec3::new(8.5, 1.0, 0.5);
    assert!(at.distance(wanted) < 0.6, "{at} au lieu de {wanted}");
    assert_eq!(speed, 0.0);
    // Elle roule de nouveau.
    board_and_drive_again(&mut server, id);
    throttle(&mut server, 0.25);
    step(&mut server, 60);
    assert!(car(&server, id).0.x > at.x + 0.5);
}

fn board_and_drive_again(server: &mut VoxelServer, id: GridId) {
    let here = car(server, id).0;
    super::cars::feet_to(server, here + Vec3::new(-1.0, 1.0, 0.0));
    step(server, 5);
    super::cars::click_on(server, here + Vec3::new(1.0, 1.6, 0.0));
    assert!(server.train_gauge(server.players.current_id()).is_some());
}

#[test]
fn a_violent_shock_derails_both_cars() {
    let mut server = headless();
    let origin = build(&mut server);
    server.derailment = true;
    let bogie = block(&server, "mecanique:bogie", &[]);
    for x in [12, 16] {
        server.edit(origin + IVec3::new(x, 1, 0), bogie);
    }
    let planks = block(&server, "core:oak_planks", &[]);
    for x in 13..=15 {
        server.edit(origin + IVec3::new(x, 1, 0), planks);
    }
    let first = assemble(&mut server, origin);
    let second = server
        .assemble_train(origin + IVec3::new(12, 1, 0))
        .expect("assemblée");
    if let Some(rail) = server
        .mods
        .subgrids
        .borrow()
        .get(first)
        .expect("là")
        .borrow_mut()
        .rail
        .as_mut()
    {
        rail.speed = 8.0;
    }
    step(&mut server, 60);
    assert!(!on_rails(&server, first), "{:?}", car(&server, first));
    assert!(!on_rails(&server, second));
}

#[test]
fn a_tight_curve_taken_flat_out_spills_the_car() {
    let spilled = |power: f32| {
        let mut server = headless();
        let origin = build(&mut server);
        server.derailment = true;
        // La ligne s'arrête en 10 et tourne court vers le nord.
        for x in 11..=22 {
            server.edit(origin + IVec3::new(x, 0, 0), BlockId::AIR);
        }
        hold(&mut server, 64);
        let start = origin + IVec3::new(10, 0, 0);
        let end = origin + IVec3::new(18, 0, -8);
        click(
            &mut server,
            start.as_vec3() + Vec3::new(-2.0, 0.0, 0.5),
            start,
        );
        click(&mut server, end.as_vec3() + Vec3::new(0.5, 0.0, 2.5), end);
        assert!(
            !track_links(server.streamer().block_entity(start)).is_empty(),
            "la courbe est tendue : {:?}",
            server.replies
        );
        let track = block(&server, "mecanique:track", &[0]);
        for z in -18..=-9 {
            server.edit(origin + IVec3::new(18, 0, z), track);
        }
        server.players.me_mut().inventory.slots = [None; crate::player::inventory::SLOTS];
        let id = assemble(&mut server, origin);
        board_and_drive(&mut server, origin, id);
        throttle(&mut server, power);
        let mut went = false;
        for _ in 0..600 {
            step(&mut server, 1);
            if !on_rails(&server, id) {
                went = true;
                break;
            }
            if car(&server, id).0.z < origin.z as f32 - 10.0 {
                break;
            }
        }
        let at = server
            .mods
            .subgrids
            .borrow()
            .get(id)
            .expect("là")
            .borrow()
            .position;
        (went, at - origin.as_vec3())
    };
    let (slow, at) = spilled(0.5);
    assert!(!slow, "à quatre blocs par seconde, elle passe : {at}");
    assert!(at.z < -8.0, "{at}");
    let (fast, at) = spilled(1.0);
    assert!(fast, "à fond, elle verse : {at}");
}
