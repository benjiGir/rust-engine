//! Essais des coupleurs de voie : un signal attelle ou détache des voitures arrêtées à leur
//! hauteur, sans barre d'attelage.

use engine_voxel::{BlockEntity, GridId};
use glam::IVec3;

use super::cars::{assemble, block, build, step};

/// Fait tourner les pas, coupleurs compris.
fn run(server: &mut VoxelServer, count: u32) {
    for _ in 0..count {
        step(server, 1);
        server.update_couplers();
    }
}
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

fn cars_in_train(server: &VoxelServer, car: GridId) -> usize {
    server
        .mods
        .subgrids
        .borrow()
        .couplings
        .train(car)
        .cars
        .len()
}

/// Un bloc de pierre qui émet `power`, à côté de `at`.
fn power(server: &mut VoxelServer, at: IVec3, power: u8) {
    let stone = block(server, "core:stone", &[]);
    server.edit(at, stone);
    let entity = BlockEntity {
        power,
        ..BlockEntity::default()
    };
    server.streamer_mut().set_block_entity(at, Some(entity));
}

#[test]
fn a_powered_coupler_joins_two_cars_and_a_powered_uncoupler_parts_them() {
    let mut server = headless();
    let origin = build(&mut server);
    let first = assemble(&mut server, origin);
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
    assert_eq!(cars_in_train(&server, first), 1);

    // Sans signal, le coupleur n'attelle rien.
    let spot = origin + IVec3::new(7, 0, 2);
    let coupler = block(&server, "mecanique:track_coupler", &[]);
    server.edit(spot, coupler);
    run(&mut server, 30);
    assert_eq!(cars_in_train(&server, first), 1, "pas alimenté");

    // Alimenté, il attelle les deux voitures.
    power(&mut server, spot + IVec3::new(0, 0, 1), 15);
    run(&mut server, 30);
    assert_eq!(cars_in_train(&server, first), 2, "attelées");
    assert_eq!(cars_in_train(&server, second), 2);

    // Un découpleur, signal tenu, les sépare ; le coupleur remplacé ne les rattelle pas.
    let uncoupler = block(&server, "mecanique:track_uncoupler", &[]);
    server.edit(spot, uncoupler);
    run(&mut server, 30);
    assert_eq!(cars_in_train(&server, first), 1, "détachées");
    run(&mut server, 60);
    assert_eq!(cars_in_train(&server, first), 1);

    // Trop loin de la voie des voitures, rien ne se passe.
    server.edit(spot, coupler);
    power(&mut server, spot + IVec3::new(0, 0, 1), 0);
    run(&mut server, 30);
    assert_eq!(cars_in_train(&server, first), 1);
}
