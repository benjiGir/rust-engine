//! Essais du poids : le chargement pèse, et une rampe retient en montant et pousse en descendant.

use engine_voxel::{BlockAccess, GridId, ItemStack, track_links};
use glam::IVec3;

use super::cars::{assemble, block, board_and_drive, build, car, step};
use super::{click, hold};
use crate::net::protocol::ClientMsg;
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;

/// Remplit la première case d'un coffre à bord d'autant de pierres que pèsent `weight` blocs.
fn load_car(server: &mut VoxelServer, id: GridId, weight: u32) {
    let subs = server.mods.subgrids.borrow();
    let mut grid = subs.get(id).expect("la voiture").borrow_mut();
    let registry = grid.registry().clone();
    let chest = grid
        .cells()
        .find(|&c| registry.def(grid.block(c)).behavior.as_deref() == Some("core:chest"))
        .expect("un coffre à bord");
    let inventory = grid
        .ensure_block_entity(chest)
        .and_then(|e| e.caps.as_mut()?.inventory.as_mut())
        .expect("un inventaire");
    inventory.slots[0] = Some(ItemStack {
        item: "core:stone".to_string(),
        count: 64 * weight,
        damage: 0,
    });
}

/// Une voiture portant un coffre, chargé du poids `weight`, aux commandes de laquelle on est.
fn driven(server: &mut VoxelServer, weight: u32) -> (IVec3, GridId) {
    let origin = build(server);
    let chest = block(server, "core:chest", &[]);
    server.edit(origin + IVec3::new(3, 2, 0), chest);
    let id = assemble(server, origin);
    if weight > 0 {
        load_car(server, id, weight);
    }
    board_and_drive(server, origin, id);
    (origin, id)
}

/// Au bout de la ligne de [`build`], tend une rampe de deux blocs sur dix-huit.
pub(super) fn ramp(server: &mut VoxelServer, origin: IVec3) {
    // Au bout de la ligne, une rampe de deux blocs sur dix-huit.
    let low = origin + IVec3::new(22, 0, 0);
    let high = origin + IVec3::new(40, 2, 0);
    for x in 25..=46 {
        for z in -3..=3 {
            for y in -1..=7 {
                server.edit(origin + IVec3::new(x, y, z), engine_voxel::BlockId::AIR);
            }
        }
    }
    let stone = block(server, "core:stone", &[]);
    for y in -1..=1 {
        server.edit(origin + IVec3::new(40, y, 0), stone);
    }
    hold(server, 64);
    let from = low.as_vec3() + glam::Vec3::new(-2.0, 0.0, 0.5);
    click(server, from, low);
    let from_high = high.as_vec3() + glam::Vec3::new(-1.5, 0.0, 0.5);
    click(server, from_high, high);
    assert_eq!(
        track_links(server.streamer().block_entity(low)).len(),
        1,
        "la rampe est tendue : {:?}",
        server.replies
    );
}

#[test]
fn a_loaded_car_pulls_away_more_slowly() {
    let speed_after_a_second = |weight| {
        let mut server = headless();
        let (_, id) = driven(&mut server, weight);
        let player = server.players.current_id();
        server.handle(player, ClientMsg::Throttle(1.0));
        step(&mut server, 60);
        car(&server, id).1
    };
    let empty = speed_after_a_second(0);
    let full = speed_after_a_second(200);
    assert!((1.9..=2.05).contains(&empty), "{empty}");
    assert!(full > 0.7 && full < empty * 0.65, "{full} contre {empty}");
}

#[test]
fn a_ramp_holds_a_car_back_uphill_and_pushes_it_downhill() {
    let mut server = headless();
    let origin = build(&mut server);
    ramp(&mut server, origin);
    server.players.me_mut().inventory.slots = [None; crate::player::inventory::SLOTS];
    let id = assemble(&mut server, origin);
    board_and_drive(&mut server, origin, id);
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Throttle(1.0));
    // Jusqu'au milieu de la rampe.
    let middle = origin.x as f32 + 31.0;
    let mut steps = 0;
    while car(&server, id).0.x < middle {
        step(&mut server, 1);
        steps += 1;
        assert!(steps < 900, "elle monte la rampe : {:?}", car(&server, id));
    }
    let climbing = car(&server, id).1;
    assert!(climbing > 1.0 && climbing < 7.0, "{climbing}");
    // On freine jusqu'à l'arrêt, puis on redescend.
    server.handle(player, ClientMsg::Throttle(-1.0));
    while car(&server, id).1 > 0.0 {
        step(&mut server, 1);
    }
    step(&mut server, 90);
    let going_down = car(&server, id).1;
    assert!(going_down < -3.0, "la descente l'aide : {going_down}");
}
