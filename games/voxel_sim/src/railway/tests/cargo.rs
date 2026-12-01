//! Essais du chargement : ouvrir un coffre à bord, remplir et vider une voiture avec les bras de
//! quai, et repartir quand les coffres sont pleins ou vides.

use engine_voxel::{BlockAccess, GridId, ItemStack};
use glam::{IVec3, Vec3};

use super::cars::{assemble, block, build, click_on, feet_to, step};
use crate::net::{
    player_view::Feedback,
    protocol::{ClientMsg, ScreenAction, ServerMsg},
};
use crate::server::VoxelServer;
use crate::server::screens::Screen;
use crate::vehicles::trains::Departure;
use crate::vehicles::trains::play::TrainAction;

/// La voiture de [`build`] avec un coffre sur son plancher, et la case de ce coffre dans la
/// voiture.
fn with_chest(server: &mut VoxelServer) -> (IVec3, GridId, IVec3) {
    let origin = build(server);
    let chest = block(server, "core:chest", &[]);
    server.edit(origin + IVec3::new(3, 2, 0), chest);
    let id = assemble(server, origin);
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let registry = server.registry.clone();
    let cell = grid
        .cells()
        .find(|&c| registry.def(grid.world().block(c)).behavior.as_deref() == Some("core:chest"))
        .expect("un coffre à bord");
    drop(grid);
    drop(subs);
    (origin, id, cell)
}

/// Le nombre d'objets dans le coffre de la voiture.
fn aboard(server: &VoxelServer, id: GridId, cell: IVec3) -> u32 {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let entity = grid.block_entity(cell).expect("un inventaire");
    let inventory = entity.caps.as_ref().and_then(|c| c.inventory.as_ref());
    inventory.map_or(0, |i| i.slots.iter().flatten().map(|s| s.count).sum())
}

/// Un coffre du monde en `pos`, avec `count` pierres.
fn world_chest(server: &mut VoxelServer, pos: IVec3, count: u32) {
    let chest = block(server, "core:chest", &[]);
    server.edit(pos, chest);
    step(server, 2);
    let mut streamer = server.streamer_mut();
    let entity = streamer.ensure_block_entity(pos).expect("un coffre");
    let inventory = entity
        .caps_mut()
        .inventory
        .get_or_insert_with(|| engine_voxel::Inventory::new(27));
    if count > 0 {
        inventory.slots[0] = Some(ItemStack {
            item: "core:stone".to_string(),
            count,
            damage: 0,
        });
    }
}

fn in_world(server: &VoxelServer, pos: IVec3) -> u32 {
    let streamer = server.streamer();
    let entity = streamer.block_entity(pos).expect("un coffre");
    let inventory = entity.caps.as_ref().and_then(|c| c.inventory.as_ref());
    inventory.map_or(0, |i| i.slots.iter().flatten().map(|s| s.count).sum())
}

fn transfer_feedback(server: &VoxelServer, arm: IVec3) -> Vec<(Vec3, Vec3, &str)> {
    server
        .replies
        .iter()
        .filter_map(|(_, msg)| match msg {
            ServerMsg::Feedback(Feedback::DockTransfer {
                arm: cell,
                source,
                target,
                item,
            }) if *cell == arm => Some((*source, *target, item.as_str())),
            _ => None,
        })
        .collect()
}

#[test]
fn a_dock_arm_fills_a_stopped_car_then_signals_and_another_empties_it() {
    let mut server = crate::server::boot::tests::headless();
    let (origin, id, cell) = with_chest(&mut server);
    // Le coffre de la voiture est à l'aplomb de x = 3 ; le bras, un bloc de vide au nord.
    let arm = origin + IVec3::new(3, 2, -2);
    let store = arm + IVec3::new(0, 0, -1);
    world_chest(&mut server, store, 40);
    server.edit(arm, block(&server, "mecanique:dock_loader", &[]));
    step(&mut server, 60);
    assert_eq!(aboard(&server, id, cell), 40);
    assert_eq!(in_world(&server, store), 0);
    let (source, target, item) = transfer_feedback(&server, arm)[0];
    assert_eq!(item, "core:stone");
    assert_eq!(source.floor().as_ivec3().with_y(store.y), store);
    assert!(target.z > arm.z as f32);
    assert_eq!(
        transfer_feedback(&server, arm).len(),
        1,
        "un geste pour les lots rapprochés"
    );
    let power = |server: &VoxelServer| server.streamer().block_entity(arm).map_or(0, |e| e.power);
    assert_eq!(power(&server), 15, "fini");

    server.edit(arm, block(&server, "mecanique:dock_unloader", &[]));
    step(&mut server, 60);
    assert_eq!(aboard(&server, id, cell), 0);
    assert_eq!(in_world(&server, store), 40);
    assert_eq!(
        transfer_feedback(&server, arm),
        [
            (source, target, "core:stone"),
            (target, source, "core:stone")
        ]
    );
    assert_eq!(power(&server), 15);

    server.dismantle_train(id).expect("démontée");
    step(&mut server, 10);
    assert_eq!(power(&server), 0, "plus de train");
}

#[test]
fn a_chest_aboard_opens_when_stopped_and_closes_with_the_car() {
    let mut server = crate::server::boot::tests::headless();
    let (origin, id, cell) = with_chest(&mut server);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(3.5, 0.0, 3.0));
    step(&mut server, 2);
    click_on(&mut server, origin.as_vec3() + Vec3::new(3.5, 2.5, 0.9));
    assert_eq!(
        server.players.me().screen,
        Some(Screen::CarChest {
            car: id.0,
            pos: cell
        })
    );
    // Maj + clic sur une pile de l'inventaire : elle va dans le coffre de la voiture.
    let items = server.content.items.clone();
    let stone = items.id("core:stone").expect("la pierre");
    let inventory = &mut server.players.me_mut().inventory;
    inventory.slots = [None; crate::player::inventory::SLOTS];
    inventory.add(stone, 12, &items);
    assert!(server.quick_move(crate::server::ui::SlotRef::Player(
        crate::player::inventory::Slot::Main(0)
    )));
    assert_eq!(aboard(&server, id, cell), 12);
    assert_eq!(
        server.open_container_view().expect("ouvert").raw.len(),
        engine_voxel::layout_of(&server.registry, block(&server, "core:chest", &[]))
            .expect("un coffre")
            .total()
    );
    server.dismantle_train(id).expect("démontée");
    step(&mut server, 2);
    assert_eq!(server.players.me().screen, None);
}

#[test]
fn a_scheduled_train_leaves_once_its_chests_are_full_or_empty() {
    let mut server = crate::server::boot::tests::headless();
    let (origin, id, cell) = with_chest(&mut server);
    for (x, name) in [(3, "Ouest"), (19, "Est")] {
        let at = origin + IVec3::new(x, 0, -3);
        server.edit(at, block(&server, "mecanique:halt", &[0]));
        server.open_screen(Screen::Halt(at));
        act(&mut server, TrainAction::Rename(name.to_string()));
    }
    let sheet = server
        .content
        .items
        .id("mecanique:timetable")
        .expect("l'horaire");
    let items = server.content.items.clone();
    let inventory = &mut server.players.me_mut().inventory;
    inventory.slots = [None; crate::player::inventory::SLOTS];
    inventory.selected = 0;
    inventory.add(sheet, 1, &items);
    server.open_screen(Screen::Timetable);
    for (index, (name, departure)) in [("Ouest", Departure::Full), ("Est", Departure::Empty)]
        .into_iter()
        .enumerate()
    {
        act(&mut server, TrainAction::AddStop(name.to_string()));
        let stop = index as u8;
        act(&mut server, TrainAction::SetDeparture { stop, departure });
    }
    // La carte relit la voie toutes les deux secondes.
    step(&mut server, 150);
    server.install_timetable(id, 1.0);
    step(&mut server, 600);
    let line = server.scheduled_view(id.0).expect("un horaire").status;
    assert_eq!(line, "À quai à Ouest, départ coffres pleins");

    // On remplit le coffre de la voiture : il part, arrive à Est et attend d'être vidé.
    let fill = |server: &mut VoxelServer, count: u32| {
        let subs = server.mods.subgrids.borrow();
        let mut grid = subs.get(id).expect("la voiture").borrow_mut();
        let inventory = grid
            .block_entity_mut(cell)
            .and_then(|e| e.caps.as_mut()?.inventory.as_mut())
            .expect("un inventaire");
        for slot in &mut inventory.slots[..27] {
            *slot = (count > 0).then(|| ItemStack {
                item: "core:stone".to_string(),
                count,
                damage: 0,
            });
        }
    };
    fill(&mut server, 64);
    step(&mut server, 900);
    let line = server.scheduled_view(id.0).expect("un horaire").status;
    assert_eq!(line, "À quai à Est, départ coffres vides");
    fill(&mut server, 0);
    step(&mut server, 900);
    let line = server.scheduled_view(id.0).expect("un horaire").status;
    assert_eq!(line, "À quai à Ouest, départ coffres pleins");
}

fn act(server: &mut VoxelServer, action: TrainAction) {
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Screen(ScreenAction::Train(action)));
}
