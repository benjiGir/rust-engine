//! Essai des amarres dans le jeu : ce qui est dans un coffre passe d'un vaisseau à l'autre.

use engine_voxel::{GridId, GridPos, Grids};
use glam::{IVec3, Vec3};

use crate::server::VoxelServer;
use crate::server::boot::tests::headless;
use crate::vehicles::flight::tests::ship;

const DT: f32 = 1.0 / 60.0;

/// Deux vaisseaux à l'ancre dont les amarres se font face : à chacun un bloc `store` derrière.
fn quay_and_boat(server: &mut VoxelServer, store: &str) -> (GridId, GridId) {
    let blocks = |behind: i32, mooring: &str| {
        [
            (IVec3::ZERO, mooring.to_string()),
            (IVec3::new(behind, 0, 0), store.to_string()),
        ]
    };
    let quay = ship(server, &blocks(-1, "envol:mooring_out[facing=east]"));
    let boat = ship(server, &blocks(1, "envol:mooring_in[facing=west]"));
    let shared = server.mods.subgrids.clone();
    let subs = shared.borrow();
    let mut first = subs.get(quay).unwrap().borrow_mut();
    let mut second = subs.get(boat).unwrap().borrow_mut();
    second.position = first.position + Vec3::new(2.0, 0.0, 0.0);
    first.set_anchor(Some(IVec3::ZERO));
    second.set_anchor(Some(IVec3::ZERO));
    (quay, boat)
}

fn steps(server: &mut VoxelServer, n: usize) {
    for _ in 0..n {
        server.fixed_step(DT);
    }
}

fn with_caps<R>(
    server: &VoxelServer,
    at: GridPos,
    f: impl FnOnce(&mut engine_voxel::Capabilities) -> R,
) -> R {
    let subs = server.mods.subgrids.borrow();
    let grids = Grids::with_subgrids(&server.world, &subs);
    grids
        .write(at, |e| f(e.caps.as_mut().expect("une réserve")))
        .expect("un bloc actif")
}

#[test]
fn what_is_behind_the_departure_ends_up_behind_the_arrival() {
    let mut server = headless();
    let (quay, boat) = quay_and_boat(&mut server, "core:chest");
    steps(&mut server, 10);
    let source = GridPos::new(quay, IVec3::new(-1, 0, 0));
    let out = GridPos::new(quay, IVec3::ZERO);
    let into = GridPos::new(boat, IVec3::ZERO);
    let target = GridPos::new(boat, IVec3::new(1, 0, 0));
    with_caps(&server, source, |c| {
        let chest = c.inventory.as_mut().unwrap();
        assert_eq!(chest.insert(None, "core:coal", 20, false), 20);
    });
    with_caps(&server, out, |c| {
        assert_eq!(c.fill(None, "core:water", 1_500, false), 1_500);
        assert_eq!(c.energy.as_mut().unwrap().insert(None, 900, false), 900);
    });
    // Pas encore amarrés : rien ne traverse.
    steps(&mut server, 60);
    assert_eq!(
        with_caps(&server, target, |c| c
            .inventory
            .as_ref()
            .unwrap()
            .count("core:coal")),
        0
    );
    server.use_mooring(quay, IVec3::ZERO);
    assert_eq!(server.mods.subgrids.borrow().links.0.len(), 1);
    steps(&mut server, 240);
    let coal = |s: &VoxelServer, at| {
        with_caps(s, at, |c| c.inventory.as_ref().unwrap().count("core:coal"))
    };
    assert_eq!(coal(&server, target), 20);
    assert_eq!(coal(&server, source), 0);
    let (water, energy) = with_caps(&server, into, |c| {
        (
            c.fluid_amount("core:water"),
            c.energy.as_ref().unwrap().amount,
        )
    });
    assert_eq!((water, energy), (1_500, 900));
    server.use_mooring(boat, IVec3::ZERO);
    assert!(server.mods.subgrids.borrow().links.0.is_empty());
}

#[test]
fn water_and_energy_go_from_the_store_behind_to_the_store_behind() {
    for (store, water, energy) in [("core:tank", 800, 0), ("core:battery", 0, 600)] {
        let mut server = headless();
        let (quay, boat) = quay_and_boat(&mut server, store);
        steps(&mut server, 10);
        let source = GridPos::new(quay, IVec3::new(-1, 0, 0));
        let target = GridPos::new(boat, IVec3::new(1, 0, 0));
        with_caps(&server, source, |c| {
            c.fill(None, "core:water", water, false);
            if let Some(battery) = c.energy.as_mut() {
                battery.insert(None, energy, false);
            }
        });
        server.use_mooring(quay, IVec3::ZERO);
        steps(&mut server, 240);
        let held = with_caps(&server, target, |c| {
            (
                c.fluid_amount("core:water"),
                c.energy.as_ref().map_or(0, |e| e.amount),
            )
        });
        assert_eq!(held, (water, energy), "{store}");
    }
}
