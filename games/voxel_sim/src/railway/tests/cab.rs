//! Essais de la conduite : la manette à crans, le frein, le frein à main dans une pente et le
//! cadran qui émet un signal.

use engine_voxel::{BlockAccess, GridId};
use glam::IVec3;

use super::cars::{assemble, block, board_and_drive, build, car, step};
use super::weight::ramp;
use crate::net::protocol::ClientMsg;
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

fn send(server: &mut VoxelServer, msg: ClientMsg) {
    let player = server.players.current_id();
    server.handle(player, msg);
}

fn push(server: &mut VoxelServer, power: i8) {
    send(server, ClientMsg::Lever { flame: 0, power });
}

/// La case à bord du premier bloc de ce comportement.
fn cell_of(server: &VoxelServer, id: GridId, behavior: &str) -> IVec3 {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let registry = grid.registry().clone();
    grid.cells()
        .find(|&c| registry.def(grid.block(c)).behavior.as_deref() == Some(behavior))
        .expect(behavior)
}

#[test]
fn the_lever_stays_where_it_is_put_and_the_brake_stops_the_car() {
    let mut server = headless();
    let origin = build(&mut server);
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    push(&mut server, 1);
    step(&mut server, 90);
    let player = server.players.current_id();
    let gauge = server.train_gauge(player).expect("aux commandes");
    assert_eq!(gauge.notch, 1);
    assert!((car(&server, id).1 - 2.0).abs() < 0.05, "le premier cran");
    // Au point mort, elle roule encore sur son élan.
    push(&mut server, -1);
    step(&mut server, 60);
    let coasting = car(&server, id).1;
    assert!(coasting > 1.4 && coasting < 1.7, "{coasting}");
    send(&mut server, ClientMsg::TrainBrake(true));
    step(&mut server, 40);
    assert_eq!(car(&server, id).1, 0.0);
}

#[test]
fn on_a_slope_only_the_handbrake_holds_a_car_nobody_drives() {
    let rolled_after = |set: bool| {
        let mut server = headless();
        let origin = build(&mut server);
        let brake = block(&server, "mecanique:handbrake", &[0]);
        server.edit(origin + IVec3::new(3, 2, 0), brake);
        ramp(&mut server, origin);
        let id = assemble(&mut server, origin);
        board_and_drive(&mut server, origin, id);
        let local = cell_of(&server, id, "core:train_handbrake");
        // Jusqu'au milieu de la rampe, puis on s'y arrête.
        send(&mut server, ClientMsg::Throttle(0.5));
        let mut steps = 0;
        while car(&server, id).0.x < origin.x as f32 + 31.0 {
            step(&mut server, 1);
            steps += 1;
            assert!(steps < 900, "{:?}", car(&server, id));
        }
        send(&mut server, ClientMsg::Throttle(0.0));
        send(&mut server, ClientMsg::TrainBrake(true));
        step(&mut server, 90);
        assert_eq!(car(&server, id).1, 0.0, "le frein tient en pente");
        if set {
            assert!(server.use_car_handbrake(id, local));
        }
        let there = car(&server, id).0;
        server.release_controls(server.players.current_id());
        step(&mut server, 240);
        there.x - car(&server, id).0.x
    };
    assert!(rolled_after(true).abs() < 0.01, "serré, elle reste");
    assert!(rolled_after(false) > 2.0, "sans lui, elle part vers le bas");
}

#[test]
fn a_dial_aboard_signals_past_its_threshold() {
    let mut server = headless();
    let origin = build(&mut server);
    let dial = block(&server, "mecanique:train_dial", &[0]);
    server.edit(origin + IVec3::new(3, 2, 0), dial);
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let local = cell_of(&server, id, "core:train_dial");
    let power = |server: &VoxelServer| {
        let subs = server.mods.subgrids.borrow();
        let grid = subs.get(id).expect("la voiture").borrow();
        grid.block_entity(local).map_or(0, |e| e.power)
    };
    let mut observer = crate::net::entities::EntityTracker::new(1);
    let watch = |server: &VoxelServer, observer: &mut crate::net::entities::EntityTracker| {
        let subs = server.mods.subgrids.borrow();
        let all = crate::net::entities::collect(&server.ecs, &subs, &|_| None);
        let viewer = crate::net::entities::Viewer {
            entity: server.players.me().entity,
            position: car(server, id).0,
            knows: &|_| true,
        };
        let mut messages = Vec::new();
        observer.step(server.sim_step, &viewer, &all, &mut messages);
        messages
            .into_iter()
            .find_map(|msg| match msg {
                crate::net::protocol::ServerMsg::GridInstruments { instruments, .. } => {
                    Some(instruments)
                }
                _ => None,
            })
            .expect("le cadran est envoyé au client qui voit le train")
    };
    // De base : la vitesse, à la moitié de la pointe.
    send(&mut server, ClientMsg::Throttle(0.25));
    step(&mut server, 80);
    assert_eq!(power(&server), 0, "{:?}", car(&server, id));
    let first = watch(&server, &mut observer);
    assert_eq!(first.lever.map(|(_, notch)| notch), Some(1));
    assert_eq!(first.dials[0].0, local);
    assert!((60..=66).contains(&first.dials[0].1));
    send(&mut server, ClientMsg::Throttle(0.75));
    step(&mut server, 70);
    assert!(car(&server, id).1 > 4.0);
    assert_eq!(power(&server), 15);
    let faster = watch(&server, &mut observer);
    assert_eq!(faster.lever.map(|(_, notch)| notch), Some(3));
    assert!(faster.dials[0].1 > 127);
    send(&mut server, ClientMsg::TrainBrake(true));
    step(&mut server, 90);
    assert_eq!(power(&server), 0);
    // Un clic le fait surveiller autre chose.
    assert!(server.use_car_dial(id, local, false));
}
