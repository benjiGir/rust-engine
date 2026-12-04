//! Essais de la grande voie : poser un tronçon, tirer une voie d'un bout à l'autre, la payer, la
//! défaire sans rien créer.

use engine_voxel::{TrackLink, track_axis, track_links};
use glam::{IVec3, Vec3};

use crate::net::protocol::{Aim, ClientMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

const TRACK: &str = "mecanique:track";

fn load(server: &mut VoxelServer) {
    for _ in 0..2000 {
        server.stream_world();
        if server.streamer().is_idle() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

/// Une dalle de pierre vide au-dessus du joueur ; renvoie sa case (0, 0, 0).
fn ground(server: &mut VoxelServer) -> IVec3 {
    load(server);
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    let origin = feet.floor().as_ivec3() + IVec3::new(0, 8, 0);
    let stone = server.registry.id("core:stone").unwrap();
    for x in -3..=24 {
        for z in -20..=6 {
            for y in -1..=5 {
                let block = if y < 0 {
                    stone
                } else {
                    engine_voxel::BlockId::AIR
                };
                server.edit(origin + IVec3::new(x, y, z), block);
            }
        }
    }
    origin
}

fn hold(server: &mut VoxelServer, count: u32) -> engine_voxel::ItemId {
    let item = server.content.items.id(TRACK).expect("la voie");
    let items = server.content.items.clone();
    let inventory = &mut server.players.me_mut().inventory;
    inventory.slots = [None; crate::player::inventory::SLOTS];
    inventory.selected = 0;
    inventory.add(item, count, &items);
    item
}

fn links(server: &VoxelServer, at: IVec3) -> Vec<TrackLink> {
    track_links(server.streamer().block_entity(at))
}

fn owned(server: &VoxelServer, item: engine_voxel::ItemId) -> u32 {
    server.players.me().inventory.count(item)
}

/// Les voies tombées au sol.
fn dropped(server: &mut VoxelServer, item: engine_voxel::ItemId) -> u32 {
    let mut total = 0;
    server
        .ecs
        .query::<&crate::player::drops::DroppedItem>()
        .for_each(|_, drop| {
            if drop.stack.item == item {
                total += drop.stack.count;
            }
        });
    total
}

/// Un clic droit depuis les pieds `from` sur le dessus du sol en `cell`.
fn click(server: &mut VoxelServer, from: Vec3, cell: IVec3) {
    let entity = server.players.entity();
    server
        .ecs
        .get_mut::<crate::components::Transform>(entity)
        .expect("un joueur")
        .position = from;
    server.forget_last_move();
    let eye = crate::player::eye(&server.ecs, entity, 1.0);
    let at = cell.as_vec3() + Vec3::new(0.5, 0.02, 0.5);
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

#[test]
fn a_track_is_placed_pulled_into_a_curve_and_taken_back_without_creating_anything() {
    let mut server = headless();
    let origin = ground(&mut server);
    let item = hold(&mut server, 64);
    let start = origin + IVec3::new(0, 0, 0);
    let from = start.as_vec3() + Vec3::new(-2.0, 0.0, 0.5);

    // Voie en main, sur le sol nu : un simple bloc, dans le sens du regard (l'est).
    click(&mut server, from, start);
    let block = server.streamer().world().block(start);
    assert_eq!(track_axis(&server.registry, block), Some(2), "vers l'est");
    assert!(server.streamer().block_entity(start).is_some(), "signalé");
    assert_eq!(owned(&server, item), 63);

    // Un clic sur le tronçon le choisit sans rien poser.
    click(&mut server, from, start);
    assert_eq!(
        server.track_anchor(server.players.current_id()),
        Some(start.to_array())
    );
    assert_eq!(owned(&server, item), 63);

    // Un second clic à distance, en regardant vers le nord-est : la courbe et son bout.
    let end = origin + IVec3::new(14, 0, -6);
    let from_end = end.as_vec3() + Vec3::new(-2.0, 0.0, 3.0);
    click(&mut server, from_end, end);
    let there = links(&server, end);
    let here = links(&server, start);
    assert_eq!(here.len(), 1, "une liaison");
    assert_eq!(there, vec![here[0].mirrored()]);
    let block = server.streamer().world().block(end);
    assert_eq!(track_axis(&server.registry, block), Some(1), "nord-est");
    let cost = here[0].cost(start) + 1;
    assert!(cost > 14, "{cost}");
    assert_eq!(owned(&server, item), 63 - cost);
    assert_eq!(server.track_anchor(server.players.current_id()), None);

    // Casser un bout : les rails de la liaison tombent, une seule fois.
    server.edit(start, engine_voxel::BlockId::AIR);
    assert_eq!(dropped(&mut server, item), cost - 1);
    assert!(links(&server, end).is_empty());
    server.edit(end, engine_voxel::BlockId::AIR);
    assert_eq!(dropped(&mut server, item), cost - 1);
}

#[test]
fn nothing_is_built_without_enough_track_or_through_a_wall() {
    let mut server = headless();
    let origin = ground(&mut server);
    let item = hold(&mut server, 10);
    let from = origin.as_vec3() + Vec3::new(-2.0, 0.0, 0.5);
    click(&mut server, from, origin);
    click(&mut server, from, origin);
    let end = origin + IVec3::new(20, 0, 0);
    let from_end = end.as_vec3() + Vec3::new(-3.0, 0.0, 0.5);
    click(&mut server, from_end, end);
    assert!(links(&server, origin).is_empty(), "pas assez de voies");
    assert!(server.streamer().world().block(end).is_air());
    assert_eq!(owned(&server, item), 9);

    // Assez de voies, mais un mur en travers.
    let item = hold(&mut server, 64);
    let stone = server.registry.id("core:stone").unwrap();
    for z in -1..=1 {
        server.edit(origin + IVec3::new(10, 0, z), stone);
    }
    click(&mut server, from_end, end);
    assert!(links(&server, origin).is_empty(), "un mur");
    assert_eq!(owned(&server, item), 64);
    // Le tronçon reste choisi : une fois le mur ôté, le même clic passe.
    for z in -1..=1 {
        server.edit(origin + IVec3::new(10, 0, z), engine_voxel::BlockId::AIR);
    }
    click(&mut server, from_end, end);
    assert_eq!(links(&server, origin).len(), 1);
    assert_eq!(owned(&server, item), 64 - 20);

    // Les mêmes deux tronçons ne se relient pas deux fois.
    click(&mut server, from, origin);
    click(&mut server, from_end, end);
    assert_eq!(links(&server, origin).len(), 1);
    assert_eq!(owned(&server, item), 44);
}

mod cab;
mod cargo;
mod cars;
mod contact;
mod couplers;
mod derail;
mod doors;
mod handcar;
mod schedules;
mod service;
mod steam;
mod switches;
mod turntable;
mod weight;
mod whistle;
