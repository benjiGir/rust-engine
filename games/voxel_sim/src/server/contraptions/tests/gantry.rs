//! Le portique : le chariot, sa charge et ses poutres.

use engine_voxel::GridPos;

use super::lying::clearing;
use super::*;

/// Une file de six poutres vers l'est, une roue à aubes à son bout ouest, et sur la deuxième
/// poutre un chariot qui porte une planche et, au-dessus d'elle, un coffre. Renvoie la première
/// poutre.
fn portico(server: &mut VoxelServer) -> IVec3 {
    let first = clearing(server) - IVec3::X * 2;
    for i in 0..6 {
        put(
            server,
            first + IVec3::X * i,
            "mecanique:gantry_beam[axis=x]",
        );
    }
    put(server, first - IVec3::X, "mecanique:water_wheel[axis=x]");
    let carriage = first + IVec3::new(1, 1, 0);
    put(server, carriage + IVec3::Y, "core:oak_planks");
    put(server, carriage + IVec3::Y * 2, "core:chest");
    put(server, carriage, "mecanique:gantry_carriage[facing=up]");
    server.peg_box(carriage, carriage + IVec3::Y * 2);
    first
}

/// L'eau au-dessus de la roue ; la roue est réglée pour que la poutre tourne dans le sens `way`.
fn run(server: &mut VoxelServer, first: IVec3, way: i32) {
    let water = first + IVec3::new(-1, 1, 0);
    for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        put(server, water + d, "core:glass");
    }
    put(server, water, "core:water");
    for reversed in [false, true] {
        reverse(server, water, reversed);
        steps(server, 40);
        let speed = server.beam_speed(first, IVec3::X).expect("chargé");
        if speed != 0.0 && speed.signum() as i32 == way {
            return;
        }
    }
    panic!("la poutre ne tourne pas dans le sens {way}");
}

/// La poutre au-dessus de laquelle le chariot repose, s'il est posé.
fn parked(server: &VoxelServer, first: IVec3) -> Option<i32> {
    (0..6).find(|&i| key_at(server, first + IVec3::new(i, 1, 0)) == "mecanique:gantry_carriage")
}

#[test]
fn a_gantry_carries_its_load_to_the_end_of_its_beams_and_back() {
    let mut server = headless();
    let first = portico(&mut server);
    steps(&mut server, 60);
    assert!(driven(&server).is_none());
    assert_eq!(parked(&server, first), Some(1));
    run(&mut server, first, 1);
    until(&mut server, 900, |s| {
        driven(s).is_none() && parked(s, first) == Some(5)
    });
    let top = first + IVec3::new(5, 1, 0);
    assert_eq!(key_at(&server, top + IVec3::Y), "core:oak_planks");
    assert_eq!(key_at(&server, top + IVec3::Y * 2), "core:chest");
    assert_eq!(server.mods.pegs.len(), 2);
    // Au bout, il attend, même si la poutre tourne toujours.
    steps(&mut server, 120);
    assert!(driven(&server).is_none());
    for i in 0..6 {
        let beam = first + IVec3::X * i;
        assert_eq!(key_at(&server, beam), "mecanique:gantry_beam");
    }
    // En sens inverse, il revient jusqu'au verre qui tient l'eau.
    run(&mut server, first, -1);
    until(&mut server, 900, |s| {
        driven(s).is_none() && parked(s, first) == Some(1)
    });
    assert_eq!(server.mods.pegs.len(), 2);
    assert!(server.ground_items().is_empty());
}

/// La demande du réseau de la poutre en `at`, rapportée à sa vitesse.
fn load_per_turn(server: &VoxelServer, at: IVec3) -> f32 {
    let kinetics = server.mods.machines.kinetics();
    let net = kinetics.network_at(GridPos::world(at)).expect("un réseau");
    net.state.demand / net.state.speed.abs()
}

#[test]
fn a_carriage_loads_its_beams_parked_and_under_way() {
    let mut server = headless();
    let first = portico(&mut server);
    run(&mut server, first, 1);
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 0.5)
    });
    steps(&mut server, 6);
    assert!(driven(&server).is_some());
    assert!((load_per_turn(&server, first) - 4.0).abs() < 1e-3);
    until(&mut server, 900, |s| {
        driven(s).is_none() && parked(s, first) == Some(5)
    });
    steps(&mut server, 30);
    assert!((load_per_turn(&server, first) - 4.0).abs() < 1e-3);
    // Cassé, il ne demande plus rien.
    put(&mut server, first + IVec3::new(5, 1, 0), "core:air");
    steps(&mut server, 30);
    assert_eq!(load_per_turn(&server, first), 0.0);
}

#[test]
fn a_world_saved_while_a_gantry_moves_finishes_its_way() {
    let dir = std::env::temp_dir().join(format!("voxel-gantry-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut server = headless_in(Some(dir.clone()));
    let first = portico(&mut server);
    run(&mut server, first, 1);
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 1.4)
    });
    let (_, before) = driven(&server).unwrap();
    server.save_now();
    drop(server);

    let mut server = headless_in(Some(dir.clone()));
    let (_, after) = driven(&server).expect("le chariot en route est rechargé");
    assert_eq!(after, before);
    load(&mut server);
    until(&mut server, 900, |s| {
        driven(s).is_none() && parked(s, first) == Some(5)
    });
    assert_eq!(server.mods.pegs.len(), 2);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_gantry_whose_beam_breaks_under_it_rests_where_it_is() {
    let mut server = headless();
    let first = portico(&mut server);
    run(&mut server, first, 1);
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 0.5)
    });
    // La file est coupée derrière lui : plus de rotation.
    put(&mut server, first, "core:air");
    until(&mut server, 900, |s| driven(s).is_none());
    steps(&mut server, 60);
    let at = parked(&server, first).expect("le chariot est posé");
    assert!((2..5).contains(&at), "{at}");
    assert_eq!(key_at(&server, first + IVec3::new(at, 3, 0)), "core:chest");
}
