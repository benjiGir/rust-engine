//! Essais de l'aiguilleur : un clic fait tourner le choix du tronçon le plus proche, qui survit
//! aux liaisons et que la carte des voies retient.

use engine_voxel::{Heading, Switch, TrackLink, track_switch};
use glam::{IVec3, Vec3};

use super::cars::{assemble, block, board_and_drive, build, click_on, feet_to, step};
use super::ground;
use crate::net::player_view::Feedback;
use crate::net::protocol::{Aim, ClientMsg, ServerMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

/// Un clic droit accroupi sur le point `at`.
fn sneak_click(server: &mut VoxelServer, at: Vec3) {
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
            sneaking: true,
        },
    );
}

fn switch_at(server: &VoxelServer, track: IVec3) -> Switch {
    track_switch(server.streamer().block_entity(track))
}

#[test]
fn a_lever_turns_the_switch_of_the_nearest_track_and_the_atlas_remembers_it() {
    let mut server = headless();
    let origin = ground(&mut server);
    let track = origin + IVec3::new(5, 0, 0);
    let far = origin + IVec3::new(5, 0, 8);
    for cell in [track, far] {
        let block = block(&server, "mecanique:track", &[2]);
        server.edit(cell, block);
        server
            .streamer_mut()
            .set_block_entity(cell, Some(engine_voxel::track_entity(&[])));
        server.observe_track(cell);
    }
    let lever = origin + IVec3::new(5, 0, 2);
    let lever_block = block(&server, "mecanique:track_switch", &[]);
    server.edit(lever, lever_block);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(5.5, 0.0, 5.0));

    assert_eq!(switch_at(&server, track), Switch::Straight);
    let mut seen = Vec::new();
    for _ in 0..4 {
        click_on(&mut server, lever.as_vec3() + Vec3::new(0.5, 0.1, 0.5));
        seen.push(switch_at(&server, track));
    }
    assert_eq!(
        seen,
        [Switch::Left, Switch::Right, Switch::Straight, Switch::Left]
    );
    // Seul le tronçon le plus proche change.
    assert_eq!(switch_at(&server, far), Switch::Straight);
    // La carte l'a lu, elle aussi.
    let streamer = server.streamer();
    let section = server
        .ecs
        .resource::<crate::railway::Railway>()
        .atlas
        .section(&streamer, track)
        .expect("un tronçon");
    assert_eq!(section.switch, Switch::Left);
}

/// Les messages affichés depuis la dernière fois.
fn toasts(server: &mut VoxelServer) -> Vec<String> {
    std::mem::take(&mut server.replies)
        .into_iter()
        .filter_map(|(_, msg)| match msg {
            ServerMsg::Feedback(Feedback::Toast(text)) => Some(text),
            _ => None,
        })
        .collect()
}

#[test]
fn a_signal_turns_the_switch_and_a_lock_stops_hands_but_not_signals() {
    let mut server = headless();
    let origin = ground(&mut server);
    let track = origin + IVec3::new(5, 0, 0);
    let rail = block(&server, "mecanique:track", &[2]);
    server.edit(track, rail);
    server
        .streamer_mut()
        .set_block_entity(track, Some(engine_voxel::track_entity(&[])));
    server.observe_track(track);
    let lever = origin + IVec3::new(5, 0, 2);
    let switch = block(&server, "mecanique:track_switch", &[]);
    server.edit(lever, switch);
    let signal = lever + IVec3::new(1, 0, 0);
    let handle = block(&server, "core:lever", &[]);
    server.edit(signal, handle);
    step(&mut server, 3);
    let on_lever = lever.as_vec3() + Vec3::new(0.5, 0.1, 0.5);
    let on_signal = signal.as_vec3() + Vec3::new(0.5, 0.1, 0.5);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(5.5, 0.0, 5.0));

    // Un signal qui arrive fait avancer le choix ; celui qui repart, non.
    for (clicks, expected) in [(1, Switch::Left), (2, Switch::Left), (3, Switch::Right)] {
        click_on(&mut server, on_signal);
        step(&mut server, 5);
        assert_eq!(switch_at(&server, track), expected, "clic {clicks}");
    }

    // Verrouillé, la main ne le tourne plus, le signal si.
    sneak_click(&mut server, on_lever);
    click_on(&mut server, on_lever);
    assert_eq!(switch_at(&server, track), Switch::Right);
    for _ in 0..2 {
        click_on(&mut server, on_signal);
        step(&mut server, 5);
    }
    assert_eq!(switch_at(&server, track), Switch::Straight);
    sneak_click(&mut server, on_lever);
    click_on(&mut server, on_lever);
    assert_eq!(switch_at(&server, track), Switch::Left);
}

#[test]
fn a_driver_is_told_the_fork_ahead_and_the_way_taken() {
    let mut server = headless();
    let origin = build(&mut server);
    // Une branche vers le nord-est puis le nord, à partir du tronçon 9.
    let from = origin + IVec3::new(9, 0, 0);
    let to = from + IVec3::new(14, 0, -14);
    let north = block(&server, "mecanique:track", &[0]);
    server.edit(to, north);
    let link = TrackLink {
        offset: [14, 0, -14],
        leave: Heading::ALONG_X,
        arrive: Heading::new(4),
    };
    for (cell, link) in [(from, link), (to, link.mirrored())] {
        server
            .streamer_mut()
            .set_block_entity(cell, Some(engine_voxel::track_entity(&[link])));
    }
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    toasts(&mut server);
    server.handle(player, ClientMsg::Throttle(1.0));
    step(&mut server, 60);
    let said = toasts(&mut server);
    assert_eq!(
        said.iter()
            .filter(|t| t.starts_with("Aiguillage devant"))
            .count(),
        1,
        "{said:?}"
    );
    assert!(
        said.iter().any(|t| t.ends_with("au plus droit")),
        "{said:?}"
    );
    // Il tient à gauche : l'annonce change.
    server.handle(player, ClientMsg::Steer(-1.0));
    step(&mut server, 30);
    let said = toasts(&mut server);
    assert!(said.iter().any(|t| t.ends_with("à gauche")), "{said:?}");
}
