//! Essais du service : les départs selon qui est à bord, et le courrier que le train emporte
//! d'une gare à l'autre.

use engine_voxel::{BlockAccess, GridId, ItemStack, MAILBOX_RECEIVED, PACKER_OUTPUT};
use glam::{IVec3, Vec3};

use super::cars::{assemble, block, build, car, feet_to, step};
use crate::net::player_view::{Feedback, Sound};
use crate::net::protocol::{ClientMsg, ScreenAction, ServerMsg};
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;
use crate::server::screens::Screen;
use crate::vehicles::trains::Departure;
use crate::vehicles::trains::play::TrainAction;

fn act(server: &mut VoxelServer, action: TrainAction) {
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Screen(ScreenAction::Train(action)));
}

/// La ligne, sa voiture avec un coffre à bord, et deux gares : « Ouest » et « Est ».
fn line(server: &mut VoxelServer) -> (IVec3, GridId, IVec3) {
    let origin = build(server);
    let chest = block(server, "core:chest", &[]);
    server.edit(origin + IVec3::new(3, 2, 0), chest);
    let id = assemble(server, origin);
    for (x, name) in [(3, "Ouest"), (19, "Est")] {
        let at = origin + IVec3::new(x, 0, -2);
        let sign = block(server, "mecanique:halt", &[0]);
        server.edit(at, sign);
        server.open_screen(Screen::Halt(at));
        act(server, TrainAction::Rename(name.to_string()));
    }
    let cell = {
        let subs = server.mods.subgrids.borrow();
        let grid = subs.get(id).expect("la voiture").borrow();
        grid.cells()
            .find(|&c| {
                let def = server.registry.def(grid.world().block(c));
                def.behavior.as_deref() == Some("core:chest")
            })
            .expect("un coffre à bord")
    };
    // La carte relit la voie toutes les deux secondes.
    step(server, 150);
    (origin, id, cell)
}

/// Un horaire de ces arrêts, rangé dans la voiture `id`.
fn schedule(server: &mut VoxelServer, id: GridId, stops: &[(&str, Departure)]) {
    super::schedules::write_timetable(server, &[], 0);
    for (index, &(name, departure)) in stops.iter().enumerate() {
        act(server, TrainAction::AddStop(name.to_string()));
        let stop = index as u8;
        act(server, TrainAction::SetDeparture { stop, departure });
    }
    server.install_timetable(id, 1.0);
}

fn waiting_at(server: &VoxelServer, id: GridId) -> Option<usize> {
    let railway = server.ecs.resource::<crate::railway::Railway>();
    let timetable = &railway.timetables[&id.0];
    timetable.waited.map(|_| timetable.stop)
}

#[test]
fn a_train_waits_for_a_rider_then_for_the_rider_to_get_off() {
    let mut server = headless();
    let (origin, id, _) = line(&mut server);
    let entity = server.players.entity();
    server.ecs.remove::<crate::components::Predicted>(entity);
    feet_to(&mut server, origin.as_vec3() + Vec3::new(10.5, 0.0, 4.5));
    schedule(
        &mut server,
        id,
        &[("Ouest", Departure::Aboard), ("Est", Departure::Nobody)],
    );
    step(&mut server, 600);
    assert_eq!(waiting_at(&server, id), Some(0), "personne : il attend");

    feet_to(&mut server, origin.as_vec3() + Vec3::new(4.5, 2.0, 0.5));
    step(&mut server, 900);
    assert_eq!(waiting_at(&server, id), Some(1), "monté : il est à Est");
    assert!(car(&server, id).0.x > origin.x as f32 + 14.0);
    step(&mut server, 600);
    assert_eq!(waiting_at(&server, id), Some(1), "encore à bord");

    feet_to(&mut server, origin.as_vec3() + Vec3::new(10.5, 0.0, 4.5));
    step(&mut server, 900);
    assert_eq!(
        waiting_at(&server, id),
        Some(0),
        "descendu : revenu à Ouest"
    );
}

fn mailbox(server: &mut VoxelServer, at: IVec3, to: &str) {
    let block = block(server, "mecanique:mailbox", &[]);
    server.edit(at, block);
    server.set_depot_label(at, to);
}

fn slot(server: &VoxelServer, at: IVec3, index: usize) -> Option<ItemStack> {
    let streamer = server.streamer();
    let caps = streamer.block_entity(at)?.caps.as_ref()?;
    caps.inventory.as_ref()?.slots.get(index)?.clone()
}

fn drop_in(server: &mut VoxelServer, at: IVec3, count: u32) {
    let mut streamer = server.streamer_mut();
    let inventory = streamer
        .block_entity_mut(at)
        .and_then(|e| e.caps.as_mut()?.inventory.as_mut())
        .expect("les cases de la boîte");
    inventory.slots[0] = Some(ItemStack {
        item: "core:stone".to_string(),
        count,
        damage: 0,
    });
}

fn aboard(server: &VoxelServer, id: GridId, cell: IVec3) -> usize {
    let subs = server.mods.subgrids.borrow();
    let grid = subs.get(id).expect("la voiture").borrow();
    let inventory = grid
        .block_entity(cell)
        .and_then(|e| e.caps.as_ref()?.inventory.as_ref());
    inventory.map_or(0, |i| i.slots.iter().flatten().count())
}

#[test]
fn a_parcel_posted_at_one_halt_arrives_in_the_mailbox_of_the_other() {
    let mut server = headless();
    let (origin, id, chest) = line(&mut server);
    let west = origin + IVec3::new(4, 0, -3);
    let east = origin + IVec3::new(17, 0, -3);
    mailbox(&mut server, west, "Est");
    mailbox(&mut server, east, "");
    let flag_sounds = |server: &VoxelServer| {
        server
            .replies
            .iter()
            .filter(|(_, msg)| {
                matches!(msg,
                    ServerMsg::Feedback(Feedback::SoundAt { sound: Sound::Key(key), .. })
                    if key == crate::world::sound_ids::MAIL_FLAG_RAISE
                )
            })
            .count()
    };
    assert_eq!(server.mailbox_station(west).as_deref(), Some("Ouest"));
    assert_eq!(server.mailbox_station(east).as_deref(), Some("Est"));

    // La voiture arrêtée à côté, sans horaire, prend le colis dès qu'il est fait.
    drop_in(&mut server, west, 12);
    step(&mut server, 200);
    assert_eq!(slot(&server, west, 0), None);
    assert_eq!(slot(&server, west, PACKER_OUTPUT), None);
    assert_eq!(aboard(&server, id, chest), 1, "{:?}", server.replies);
    assert_eq!(flag_sounds(&server), 0);

    schedule(
        &mut server,
        id,
        &[("Est", Departure::Wait(5)), ("Ouest", Departure::Wait(600))],
    );
    step(&mut server, 600);
    assert_eq!(aboard(&server, id, chest), 0);
    let received = slot(&server, east, MAILBOX_RECEIVED.start).expect("arrivé");
    let parcel = crate::logistics::parcel_of(received.damage).expect("un colis");
    assert_eq!(parcel.address, "Est");
    assert_eq!(parcel.contents[0].count, 12);
    assert_eq!(flag_sounds(&server), 1);
}

#[test]
fn a_scheduled_train_leaves_the_mail_for_halts_it_does_not_serve() {
    let mut server = headless();
    let (origin, id, chest) = line(&mut server);
    let west = origin + IVec3::new(4, 0, -3);
    mailbox(&mut server, west, "Nord");
    schedule(&mut server, id, &[("Ouest", Departure::Wait(600))]);
    drop_in(&mut server, west, 3);
    step(&mut server, 300);
    assert!(slot(&server, west, PACKER_OUTPUT).is_some(), "il attend");
    assert_eq!(aboard(&server, id, chest), 0);
}
