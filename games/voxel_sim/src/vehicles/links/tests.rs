//! Essais des liens dans le jeu : un treuil et un pivot qu'on actionne à bord.

use engine_voxel::{LinkKind, SWIVEL_STEP};
use glam::IVec3;

use crate::server::boot::tests::headless;
use crate::vehicles::flight::tests::ship;

#[test]
fn clicking_a_swivel_mounts_the_arm_then_turns_it() {
    let mut server = headless();
    let cells = [
        (IVec3::new(0, 0, 0), "core:oak_planks".to_string()),
        (IVec3::new(0, 0, -1), "envol:swivel".to_string()),
        (IVec3::new(0, 0, -2), "core:oak_planks".to_string()),
        (IVec3::new(0, 1, -1), "core:oak_planks".to_string()),
        (IVec3::new(1, 1, -1), "envol:winch".to_string()),
    ];
    let id = ship(&mut server, &cells);
    let pivot = IVec3::new(0, 0, -1);
    server.use_swivel(id, pivot, false);
    {
        let subs = server.mods.subgrids.borrow();
        assert_eq!(subs.ids().len(), 2);
        assert_eq!(subs.get(id).unwrap().borrow().len(), 3);
    }
    server.use_swivel(id, pivot, false);
    let subs = server.mods.subgrids.borrow();
    let LinkKind::Swivel { angle } = subs.links.0[0].kind else {
        panic!("un pivot");
    };
    assert!((angle - SWIVEL_STEP).abs() < 1e-5, "{angle}");
    drop(subs);
    // Un treuil sans rien dessous ne s'accroche à rien.
    let arm = server.mods.subgrids.borrow().links.0[0].other().unwrap();
    server.use_winch(arm, IVec3::new(1, 1, -1), false);
    assert_eq!(server.mods.subgrids.borrow().links.0.len(), 1);
}
