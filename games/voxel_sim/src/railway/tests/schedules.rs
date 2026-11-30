//! Essais des gares et des horaires : nommer les panneaux, écrire un horaire, le ranger dans un
//! poste de conduite, et laisser le train faire la navette.

use glam::{IVec3, Vec3};

use super::cars::{assemble, block, build, car, click_on, feet_to, step};
use crate::net::protocol::{ClientMsg, ScreenAction};
use crate::server::VoxelServer;
use crate::server::screens::Screen;
use crate::vehicles::trains::Departure;
use crate::vehicles::trains::play::TrainAction;

fn act(server: &mut VoxelServer, action: TrainAction) {
    let player = server.players.current_id();
    server.handle(player, ClientMsg::Screen(ScreenAction::Train(action)));
}

/// Pose un panneau de gare en `x`, deux cases au sud de la voie, et le nomme.
fn halt(server: &mut VoxelServer, origin: IVec3, x: i32, name: &str) -> IVec3 {
    let at = origin + IVec3::new(x, 0, -2);
    let sign = block(server, "mecanique:halt", &[0]);
    server.edit(at, sign);
    server.open_screen(Screen::Halt(at));
    act(server, TrainAction::Rename(name.to_string()));
    at
}

/// Un horaire en main, avec ces arrêts de `wait` secondes.
fn write_timetable(server: &mut VoxelServer, stops: &[&str], wait: u16) {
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
    for (index, stop) in stops.iter().enumerate() {
        act(server, TrainAction::AddStop(stop.to_string()));
        act(
            server,
            TrainAction::SetDeparture {
                stop: index as u8,
                departure: Departure::Wait(wait),
            },
        );
    }
}

/// Avance jusqu'à ce que le train attende à quai à l'arrêt `stop`.
fn until_waiting(server: &mut VoxelServer, car: u32, stop: usize) {
    for _ in 0..1200 {
        step(server, 1);
        let timetable = &server.ecs.resource::<crate::railway::Railway>().timetables[&car];
        if timetable.stop == stop && timetable.waited.is_some() {
            return;
        }
    }
    let line = server.scheduled_view(car).expect("un horaire").status;
    panic!("jamais à quai à l'arrêt {stop} : {line}");
}

#[test]
fn a_scheduled_train_shuttles_between_two_halts() {
    let mut server = crate::server::boot::tests::headless();
    let origin = build(&mut server);
    let id = assemble(&mut server, origin);
    let west = halt(&mut server, origin, 3, "Ouest");
    halt(&mut server, origin, 19, "Est");
    let view = server.halt_view(west).expect("un panneau");
    assert_eq!(view.name, "Ouest");
    assert!(view.on_track);

    write_timetable(&mut server, &["Est", "Ouest"], 2);
    assert_eq!(
        server.timetable_view().expect("en main").stations,
        ["Est", "Ouest"]
    );
    // Le poste, cliqué depuis le sol, prend l'horaire.
    feet_to(&mut server, origin.as_vec3() + Vec3::new(5.5, 0.0, 3.0));
    click_on(&mut server, origin.as_vec3() + Vec3::new(5.5, 2.6, 0.95));
    assert_eq!(server.timetable_of(id), Some(id));
    assert!(server.players.me().inventory.slots[0].is_none(), "rangé");

    // Le bogie de tête s'arrête à la hauteur du panneau.
    until_waiting(&mut server, id.0, 0);
    let (east, speed) = car(&server, id);
    assert_eq!(speed, 0.0);
    assert!((east.x - origin.x as f32 - 17.5).abs() < 0.05, "{east}");
    // Puis le train repart en marche arrière vers l'autre gare.
    until_waiting(&mut server, id.0, 1);
    let (back, _) = car(&server, id);
    assert!((back.x - origin.x as f32 - 5.5).abs() < 0.05, "{back}");
    until_waiting(&mut server, id.0, 0);

    // Un mur sur la voie : il attend devant, puis repart quand on l'ôte.
    until_waiting(&mut server, id.0, 1);
    let stone = block(&server, "core:stone", &[]);
    server.edit(origin + IVec3::new(14, 2, 0), stone);
    step(&mut server, 600);
    let line = server.scheduled_view(id.0).expect("un horaire").status;
    assert!(line.contains("obstacle"), "{line}");
    server.edit(origin + IVec3::new(14, 2, 0), engine_voxel::BlockId::AIR);
    until_waiting(&mut server, id.0, 0);

    // Le poste montre l'horaire et le rend.
    feet_to(&mut server, origin.as_vec3() + Vec3::new(17.5, 0.0, 3.0));
    step(&mut server, 2);
    click_on(&mut server, origin.as_vec3() + Vec3::new(18.5, 2.6, 0.95));
    assert_eq!(
        server.players.me().screen,
        Some(Screen::ScheduledTrain(id.0))
    );
    act(&mut server, TrainAction::TakeRoute);
    assert_eq!(server.timetable_of(id), None);
    assert!(server.held_timetable().is_some(), "revenu en main");
}

#[test]
fn a_timetable_names_what_it_cannot_reach_and_survives_a_reload() {
    let mut server = crate::server::boot::tests::headless();
    let origin = build(&mut server);
    let id = assemble(&mut server, origin);
    write_timetable(&mut server, &["Nulle part"], 5);
    server.install_timetable(id, 1.0);
    // La carte relit la voie toutes les deux secondes.
    step(&mut server, 150);
    let line = server.scheduled_view(id.0).expect("un horaire").status;
    assert!(line.contains("introuvable"), "{line}");

    let dir = std::env::temp_dir().join(format!("horaires-{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dossier");
    crate::railway::save(&server.ecs, &dir);
    let mut ecs = engine_ecs::World::new();
    crate::railway::setup(&mut ecs, Some(&dir));
    let loaded = ecs.resource::<crate::railway::Railway>();
    assert_eq!(loaded.timetables[&id.0].sign, 1.0);
    assert!(!loaded.atlas.is_empty());
    drop(loaded);
    std::fs::remove_file(dir.join("timetables.bin")).expect("écrit");
    std::fs::remove_file(dir.join("tracks.bin")).expect("écrit");
    std::fs::remove_dir(&dir).expect("vide");
}

#[test]
fn a_coupled_train_follows_a_timetable_held_by_its_flipped_car() {
    let mut server = crate::server::boot::tests::headless();
    let origin = build(&mut server);
    let first = assemble(&mut server, origin);
    let bogie = block(&server, "mecanique:bogie", &[]);
    let planks = block(&server, "core:oak_planks", &[]);
    for x in [9, 12] {
        server.edit(origin + IVec3::new(x, 1, 0), bogie);
    }
    for x in 10..=11 {
        server.edit(origin + IVec3::new(x, 1, 0), planks);
    }
    // Sans poste, son avant regarde vers l'ouest : elle est retournée dans le train.
    let second = server
        .assemble_train(origin + IVec3::new(9, 1, 0))
        .expect("assemblée");
    server
        .hitch(engine_voxel::CarEnd {
            car: second,
            front: true,
        })
        .expect("attelées");
    halt(&mut server, origin, 3, "Ouest");
    halt(&mut server, origin, 20, "Est");
    write_timetable(&mut server, &["Est", "Ouest"], 1);
    // Son avant à l'ouest : « en avant » pour elle, c'est vers Ouest, qu'on vise en second.
    server.install_timetable(second, -1.0);
    let apart = car(&server, second).0.x - car(&server, first).0.x;
    for (stop, leader, at) in [(0, second, 20.5), (1, first, 3.5)] {
        until_waiting(&mut server, second.0, stop);
        let (here, speed) = car(&server, leader);
        assert_eq!(speed, 0.0);
        // Le bogie de tête est à la gare, le milieu de sa voiture un peu en retrait.
        let back = (origin.x as f32 + at - here.x).abs();
        assert!(
            (back - 1.5).abs() < 0.1 || (back - 2.0).abs() < 0.1,
            "{back}"
        );
        let now = car(&server, second).0.x - car(&server, first).0.x;
        assert!((now - apart).abs() < 0.05, "{now} au lieu de {apart}");
    }
}
