//! Essais de la draisine : la poser sur la voie, pédaler, avoir faim, la reprendre.

use engine_voxel::BlockId;
use glam::{IVec3, Vec3};

use super::cars::{block, car, click_on, feet_to, step};
use super::{ground, owned};
use crate::net::protocol::{Aim, ClientMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

fn hold_handcar(server: &mut VoxelServer) -> engine_voxel::ItemId {
    let item = server
        .content
        .items
        .id("mecanique:handcar")
        .expect("la draisine");
    let items = server.content.items.clone();
    let inventory = &mut server.players.me_mut().inventory;
    inventory.slots = [None; crate::player::inventory::SLOTS];
    inventory.selected = 0;
    inventory.add(item, 1, &items);
    item
}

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

/// La fatigue accumulée, points perdus compris.
fn exhaustion(server: &VoxelServer) -> f32 {
    let hunger = &server.players.me().hunger;
    hunger.exhaustion - 4.0 * (hunger.food + hunger.saturation)
}

#[test]
fn a_handcar_is_placed_pedalled_and_taken_back() {
    let mut server = headless();
    let origin = ground(&mut server);
    for x in 0..=22 {
        let track = block(&server, "mecanique:track", &[2]);
        server.edit(origin + IVec3::new(x, 0, 0), track);
    }
    let item = hold_handcar(&mut server);
    // Regardant vers l'est, clic sur le tronçon 4.
    feet_to(&mut server, origin.as_vec3() + Vec3::new(1.5, 0.0, 0.5));
    click_on(&mut server, origin.as_vec3() + Vec3::new(4.5, 0.15, 0.5));
    assert_eq!(owned(&server, item), 0);
    let ids = server.mods.subgrids.borrow().ids();
    assert_eq!(ids.len(), 1, "une draisine");
    let id = ids[0];
    assert!(
        server
            .streamer()
            .world()
            .block(origin + IVec3::new(4, 1, 0))
            .is_air()
    );

    // À bord, sur la planche, aux commandes.
    server.players.me_mut().inventory.slots[0] = None;
    // Sans fenêtre ici : le serveur simule le joueur, et le fait monter à bord.
    let entity = server.players.entity();
    server.ecs.remove::<crate::components::Predicted>(entity);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(3.5, 2.0, 0.5));
    step(&mut server, 5);
    click_on(&mut server, origin.as_vec3() + Vec3::new(4.3, 2.5, 0.5));
    let player = server.players.current_id();
    assert!(server.train_gauge(player).is_some(), "aux commandes");
    let before = exhaustion(&server);
    server.handle(player, ClientMsg::Throttle(1.0));
    let mut top: f32 = 0.0;
    for _ in 0..180 {
        step(&mut server, 1);
        server.tire_pedallers(1.0 / 60.0);
        top = top.max(car(&server, id).1.abs());
    }
    let moved = {
        let subs = server.mods.subgrids.borrow();
        subs.get(id).expect("la draisine").borrow().position.x - origin.x as f32
    };
    assert!(moved > 8.0, "elle avance vers l'est : {moved}");
    assert!(top <= 4.01, "à la force des jambes : {top}");
    assert!(exhaustion(&server) > before, "pédaler donne faim");

    // Arrêtée, un clic accroupi sur le pupitre la reprend.
    server.handle(player, ClientMsg::Throttle(0.0));
    server.handle(player, ClientMsg::TrainBrake(true));
    step(&mut server, 120);
    let controls = {
        let subs = server.mods.subgrids.borrow();
        let grid = subs.get(id).expect("la draisine").borrow();
        let registry = server.registry.clone();
        let cell = grid
            .cells()
            .find(|&c| {
                registry.def(grid.world().block(c)).behavior.as_deref()
                    == Some("core:train_controls")
            })
            .expect("le pupitre");
        grid.to_world(cell.as_vec3() + Vec3::new(0.5, 0.6, 0.5))
    };
    feet_to(&mut server, controls + Vec3::new(0.0, -0.5, 2.0));
    sneak_click(&mut server, controls);
    assert!(server.mods.subgrids.borrow().ids().is_empty(), "reprise");
    assert_eq!(owned(&server, item), 1);
}

#[test]
fn a_handcar_wants_room_and_a_straight_section() {
    let mut server = headless();
    let origin = ground(&mut server);
    let track = origin + IVec3::new(4, 0, 0);
    let rail = block(&server, "mecanique:track", &[2]);
    server.edit(track, rail);
    let item = hold_handcar(&mut server);
    // Une construction touche la place : rien n'est posé, la draisine reste en main.
    let planks = block(&server, "core:oak_planks", &[]);
    server.edit(origin + IVec3::new(4, 1, 1), planks);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(1.5, 0.0, 0.5));
    click_on(&mut server, origin.as_vec3() + Vec3::new(4.5, 0.15, 0.5));
    assert_eq!(owned(&server, item), 1);
    assert!(server.mods.subgrids.borrow().ids().is_empty());
    server.edit(origin + IVec3::new(4, 1, 1), BlockId::AIR);
    click_on(&mut server, origin.as_vec3() + Vec3::new(4.5, 0.15, 0.5));
    assert_eq!(owned(&server, item), 0);
}
