//! Les rotations couchées : le moulin à toile et le pont-levis.

use glam::Vec3;

use super::*;
use crate::components::{OnGrid, Transform};

/// Un espace dégagé au-dessus d'une dalle, loin du joueur. Renvoie la case de l'actionneur, assez
/// haute pour que deux cases de bras passent dessous.
pub(super) fn clearing(server: &mut VoxelServer) -> IVec3 {
    load(server);
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    let at = feet.floor().as_ivec3() + IVec3::new(10, 6, 0);
    for x in -4..=4 {
        for y in -4..=4 {
            for z in -3..=3 {
                let key = if y == -4 { "core:stone" } else { "core:air" };
                put(server, at + IVec3::new(x, y, z), key);
            }
        }
    }
    at
}

/// Un moyeu tourné vers le sud, un arbre derrière lui, et devant lui une croix de `sails` toiles
/// chevillées autour d'une planche. Renvoie la case du moyeu.
fn windmill(server: &mut VoxelServer, sails: usize) -> IVec3 {
    let hub = clearing(server);
    put(server, hub + IVec3::NEG_Z, "mecanique:shaft[axis=z]");
    let root = hub + IVec3::Z;
    put(server, root, "core:oak_planks");
    let arms = [IVec3::X, IVec3::Y, IVec3::NEG_X, IVec3::NEG_Y];
    let places = arms
        .iter()
        .flat_map(|&d| [(root + d, root), (root + d * 2, root + d)]);
    for (at, inner) in places.take(sails) {
        put(server, at, "mecanique:sail[facing=south]");
        server.peg_box(inner, at);
    }
    put(server, hub, "mecanique:windmill[facing=south]");
    hub
}

/// La rotation que le réseau donne à l'arbre derrière le moyeu.
fn shaft_speed(server: &VoxelServer, hub: IVec3) -> f32 {
    server
        .mods
        .machines
        .kinetics()
        .speed_at(engine_voxel::GridPos::world(hub + IVec3::NEG_Z))
}

fn sails_in_place(server: &VoxelServer, hub: IVec3) -> usize {
    let root = hub + IVec3::Z;
    [IVec3::X, IVec3::Y, IVec3::NEG_X, IVec3::NEG_Y]
        .iter()
        .flat_map(|&d| [root + d, root + d * 2])
        .filter(|&at| key_at(server, at) == "mecanique:sail")
        .count()
}

fn power_hub(server: &mut VoxelServer, hub: IVec3, on: bool) {
    let lever = hub + IVec3::Y;
    let key = if on { "core:lever_on" } else { "core:air" };
    put(server, lever, key);
    if on {
        server
            .streamer_mut()
            .ensure_block_entity(lever)
            .expect("le levier")
            .power = 15;
    }
}

#[test]
fn a_windmill_with_enough_sails_turns_and_drives_its_shaft_until_powered() {
    let mut server = headless();
    let hub = windmill(&mut server, 8);
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel.abs() > 1.2)
    });
    let (id, drive) = driven(&server).unwrap();
    assert_eq!(drive.axis(), engine_voxel::TurnAxis::Z);
    assert!(drive.goal > 0);
    assert_eq!(server.rotation_at(hub), Some(8.0));
    assert_eq!(shaft_speed(&server, hub), 8.0);
    // Il continue bien au-delà d'un tour.
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 4.2)
    });
    assert_eq!(driven(&server).unwrap().0, id);
    power_hub(&mut server, hub, true);
    until(&mut server, 900, |s| driven(s).is_none());
    steps(&mut server, 90);
    assert!(driven(&server).is_none());
    assert_eq!(sails_in_place(&server, hub), 8);
    assert_eq!(server.mods.pegs.len(), 8);
    assert_eq!(server.rotation_at(hub), Some(0.0));
    assert_eq!(shaft_speed(&server, hub), 0.0);
    // Le courant coupé, il repart ; la clé à molette l'inverse.
    server
        .streamer_mut()
        .ensure_block_entity(hub)
        .expect("le moyeu")
        .data = vec![1];
    power_hub(&mut server, hub, false);
    until(&mut server, 900, |s| driven(s).is_some());
    assert!(driven(&server).unwrap().1.goal < 0);
    assert_eq!(server.rotation_at(hub), Some(-8.0));
}

#[test]
fn a_windmill_short_of_a_sail_or_blocked_stays_still() {
    let mut server = headless();
    let hub = windmill(&mut server, 7);
    steps(&mut server, 120);
    assert!(driven(&server).is_none());
    assert_eq!(server.rotation_at(hub), Some(0.0));
    // La huitième toile, mais un bloc au milieu de son premier quart de tour.
    let root = hub + IVec3::Z;
    put(&mut server, root + IVec3::new(1, 1, 0), "core:stone");
    put(
        &mut server,
        root + IVec3::NEG_Y * 2,
        "mecanique:sail[facing=south]",
    );
    server.peg_box(root + IVec3::NEG_Y, root + IVec3::NEG_Y * 2);
    steps(&mut server, 120);
    assert!(driven(&server).is_none());
    assert_eq!(server.rotation_at(hub), Some(0.0));
    put(&mut server, root + IVec3::new(1, 1, 0), "core:air");
    until(&mut server, 120, |s| driven(s).is_some());
}

#[test]
fn a_world_saved_while_a_windmill_turns_keeps_turning() {
    let dir = std::env::temp_dir().join(format!("voxel-windmill-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut server = headless_in(Some(dir.clone()));
    let hub = windmill(&mut server, 8);
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 1.4)
    });
    let (_, before) = driven(&server).unwrap();
    server.save_now();
    drop(server);

    let mut server = headless_in(Some(dir.clone()));
    let (id, after) = driven(&server).expect("les ailes en mouvement sont rechargées");
    assert_eq!(after, before);
    let axis = server.mods.subgrids.borrow().get(id).unwrap().borrow().axis;
    assert_eq!(axis, engine_voxel::TurnAxis::Z);
    load(&mut server);
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 2.5)
    });
    assert_eq!(shaft_speed(&server, hub), 8.0);
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_lying_hinge_lowers_a_drawbridge_and_raises_it_again() {
    let mut server = headless();
    let hinge = clearing(&mut server);
    let wheel = hinge + IVec3::Z;
    put(&mut server, wheel, "mecanique:water_wheel[axis=z]");
    // Le pont, dressé devant la charnière.
    let root = hinge + IVec3::NEG_Z;
    for i in 0..3 {
        put(&mut server, root + IVec3::Y * i, "core:oak_planks");
    }
    server.peg_box(root, root + IVec3::Y * 2);
    put(&mut server, hinge, "mecanique:hinge[facing=north]");
    // L'eau d'un côté de la roue, tenue par du verre.
    let water = wheel + IVec3::Y;
    for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        put(&mut server, water + d, "core:glass");
    }
    put(&mut server, water, "core:water");
    steps(&mut server, 40);
    // Il faut un sens positif pour ouvrir : au besoin, la roue est inversée.
    if server.rotation_at(hinge).is_some_and(|s| s < 0.0) {
        reverse(&mut server, wheel + IVec3::Y, true);
    }
    let down = [root + IVec3::NEG_X, root + IVec3::NEG_X * 2];
    until(&mut server, 900, |s| {
        driven(s).is_none() && key_at(s, hinge) == "mecanique:hinge_open"
    });
    for at in down {
        assert_eq!(key_at(&server, at), "core:oak_planks", "{at}");
    }
    let block = server.streamer().world().block(hinge);
    assert_eq!(
        block,
        id(&server, "mecanique:hinge_open[facing=north]"),
        "la charnière garde son orientation"
    );
    let reversed = server
        .streamer()
        .block_entity(wheel)
        .is_some_and(|e| e.data.first() == Some(&1));
    reverse(&mut server, wheel + IVec3::Y, !reversed);
    until(&mut server, 900, |s| {
        driven(s).is_none() && key_at(s, hinge) == "mecanique:hinge"
    });
    for i in 1..3 {
        assert_eq!(key_at(&server, root + IVec3::Y * i), "core:oak_planks");
    }
    assert_eq!(server.mods.pegs.len(), 2);
}

/// Un tablier de quatre planches contre une charnière tournée vers le sud, une roue derrière elle
/// qui la lève vers l'est. Renvoie la case de la charnière.
fn drawbridge(server: &mut VoxelServer) -> IVec3 {
    let hinge = clearing(server);
    let wheel = hinge + IVec3::NEG_Z;
    put(server, wheel, "mecanique:water_wheel[axis=z]");
    let water = wheel + IVec3::Y;
    for d in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
        put(server, water + d, "core:glass");
    }
    put(server, water, "core:water");
    put(server, hinge, "mecanique:hinge[facing=south]");
    steps(server, 30);
    if server.rotation_at(hinge).is_some_and(|speed| speed < 0.0) {
        server
            .streamer_mut()
            .ensure_block_entity(wheel)
            .expect("la roue")
            .data = vec![1];
        steps(server, 30);
    }
    assert!(server.rotation_at(hinge).is_some_and(|speed| speed > 0.0));
    hinge
}

#[test]
fn a_rising_drawbridge_lifts_who_stands_on_it_until_it_gets_too_steep() {
    let mut server = headless();
    let hinge = drawbridge(&mut server);
    let root = hinge + IVec3::Z;
    let player = server.players.entity();
    let feet = (root + IVec3::X * 3).as_vec3() + Vec3::new(0.5, 1.0, 0.5);
    for i in 0..4 {
        put(&mut server, root + IVec3::X * i, "core:oak_planks");
    }
    server.peg_box(root, root + IVec3::X * 3);
    // Sans fenêtre ici : c'est le serveur qui porte le joueur et le laisse glisser.
    server.ecs.remove::<crate::components::Predicted>(player);
    server
        .ecs
        .get_mut::<Transform>(player)
        .expect("le joueur")
        .position = feet;
    let place = |s: &VoxelServer| s.ecs.get::<Transform>(player).expect("le joueur").position;
    until(&mut server, 900, |s| {
        driven(s).is_some_and(|(_, d)| d.travel > 0.35)
    });
    assert!(server.ecs.has::<OnGrid>(player), "porté");
    let lifted = place(&server);
    assert!(lifted.y > feet.y + 1.0, "{feet} → {lifted}");
    until(&mut server, 900, |s| {
        driven(s).is_none_or(|(_, d)| d.travel > 0.7)
    });
    steps(&mut server, 2);
    assert!(!server.ecs.has::<OnGrid>(player), "il a glissé");
}
