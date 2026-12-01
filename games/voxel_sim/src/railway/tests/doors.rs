//! Essais des portes coulissantes : au clic, ensemble, et à quai en horaire.

use glam::{IVec3, Vec3};

use super::cars::{assemble, block, build, click_on, feet_to, step};
use crate::server::VoxelServer;

/// Les identifiants des blocs de la voiture, aux cases où l'on a mis des portes.
fn doors(server: &VoxelServer, id: engine_voxel::GridId) -> Vec<String> {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let mut found: Vec<String> = grid
        .cells()
        .map(|c| server.registry.base(grid.world().block(c)))
        .map(|b| server.registry.def(b).key.clone())
        .filter(|key| key.contains("sliding_door"))
        .collect();
    found.sort();
    found
}

#[test]
fn car_doors_move_together_on_a_click_and_open_at_a_station() {
    let mut server = crate::server::boot::tests::headless();
    let origin = build(&mut server);
    // Deux portes l'une sur l'autre, tournées vers le sud.
    let door = block(&server, "mecanique:sliding_door", &[2]);
    for y in [2, 3] {
        server.edit(origin + IVec3::new(3, y, 0), door);
    }
    let id = assemble(&mut server, origin);
    let both = |state: &str| vec![format!("mecanique:{state}"); 2];
    assert_eq!(doors(&server, id), both("sliding_door"));

    // Un clic sur l'une les ouvre toutes les deux, un second les referme.
    feet_to(&mut server, origin.as_vec3() + Vec3::new(3.5, 0.0, 3.5));
    let handle = origin.as_vec3() + Vec3::new(3.05, 2.5, 0.95);
    click_on(&mut server, handle);
    assert_eq!(doors(&server, id), both("sliding_door_open"));
    click_on(&mut server, handle);
    assert_eq!(doors(&server, id), both("sliding_door"));

    // En horaire : ouvertes à quai, fermées en repartant.
    for (x, name) in [(6, "Ici"), (19, "Loin")] {
        let sign = origin + IVec3::new(x, 0, -2);
        server.edit(sign, block(&server, "mecanique:halt", &[0]));
        server.rename_halt(sign, name);
    }
    super::schedules::write_timetable(&mut server, &["Ici", "Loin"], 3);
    server.install_timetable(id, 1.0);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(6.5, 0.0, 4.0));
    step(&mut server, 150);
    assert_eq!(doors(&server, id), both("sliding_door_open"), "à quai");
    step(&mut server, 60);
    assert_eq!(doors(&server, id), both("sliding_door"), "reparti");
    let reopened = (0..900).any(|_| {
        step(&mut server, 1);
        doors(&server, id) == both("sliding_door_open")
    });
    assert!(reopened, "arrivé à la gare suivante");
    let (here, speed) = super::cars::car(&server, id);
    assert_eq!(speed, 0.0, "{here}");
    assert!(here.x - origin.x as f32 > 12.0, "{here}");
}
