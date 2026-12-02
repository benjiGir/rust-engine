//! Essais de l'aiguilleur : un clic fait tourner le choix du tronçon le plus proche, qui survit
//! aux liaisons et que la carte des voies retient.

use engine_voxel::{Switch, track_switch};
use glam::{IVec3, Vec3};

use super::cars::{block, click_on, feet_to};
use super::ground;
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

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
