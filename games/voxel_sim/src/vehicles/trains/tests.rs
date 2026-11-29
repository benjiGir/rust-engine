//! Essais des trains en horaire : la navette mine–usine, le monde rechargé en route, deux trains
//! sur une boucle à sémaphores, un aiguillage, et les écrans à deux joueurs.

use engine_voxel::{BlockAccess, ItemStack, forced_switch, rail_at};
use glam::{IVec2, IVec3, Vec3};

use super::play::TrainAction;
use super::*;
use crate::net::protocol::{ClientMsg, ScreenAction};
use crate::player::inventory::ItemStack as Held;
use crate::player::item_data::{self, ItemData};
use crate::server::VoxelServer;
use crate::server::boot::tests::{headless, headless_in};
use crate::server::screen_actions::ScreenView;
use crate::server::screens::Screen;
use crate::vehicles::carts::{self, Cart, CartCargo, CartKind, Ride};

fn load(server: &mut VoxelServer) {
    for _ in 0..2000 {
        server.stream_world();
        if server.streamer().is_idle() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn step(server: &mut VoxelServer) {
    server.fixed_step(1.0 / 60.0);
}

fn steps(server: &mut VoxelServer, count: u32) {
    for _ in 0..count {
        step(server);
    }
}

fn put(server: &mut VoxelServer, at: IVec3, key: &str) {
    let block = server.registry.id(key).expect(key);
    server.edit(at, block);
}

/// Une dalle de pierre dégagée de `size.x` sur `size.y` cases, au-dessus du joueur. Renvoie la
/// case (0, 0, 0) de la voie, posée sur la dalle.
fn ground(server: &mut VoxelServer, size: IVec2) -> IVec3 {
    load(server);
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    let origin = feet.floor().as_ivec3() + IVec3::new(4, 8, 4);
    for x in -3..=size.x + 3 {
        for z in -3..=size.y + 3 {
            for y in -1..=2 {
                let key = if y < 0 { "core:stone" } else { "core:air" };
                put(server, origin + IVec3::new(x, y, z), key);
            }
        }
    }
    origin
}

fn rails(server: &mut VoxelServer, cells: impl IntoIterator<Item = IVec3>) {
    for at in cells {
        put(server, at, "core:rail");
    }
}

fn station(server: &mut VoxelServer, at: IVec3, name: &str) {
    put(server, at, "mecanique:station");
    server.rename_station(at, name);
}

/// Une locomotive en `head` tournée vers `look`, avec du charbon, et un wagon coffre attelé sur
/// la case derrière. Renvoie le numéro de la locomotive et les deux wagons.
fn train(server: &mut VoxelServer, head: IVec3, look: IVec3) -> (u32, [engine_ecs::Entity; 2]) {
    let loco = carts::place(&mut server.ecs, CartKind::Locomotive, head, look.as_vec3())
        .expect("un rail sous la locomotive");
    let wagon = carts::place(
        &mut server.ecs,
        CartKind::Chest,
        head - look,
        look.as_vec3(),
    )
    .expect("un rail sous le wagon");
    assert_eq!(carts::toggle_coupling(&server.ecs, loco, wagon), Some(true));
    server
        .ecs
        .get_mut::<CartCargo>(loco)
        .expect("le foyer")
        .0
        .slots[0] = Some(ItemStack {
        item: "core:coal".to_string(),
        count: 64,
        damage: 0,
    });
    let number = server.ecs.get::<Cart>(loco).expect("la locomotive").id;
    (number, [loco, wagon])
}

/// Une feuille de route écrite, rangée dans la locomotive `number`.
fn schedule(server: &mut VoxelServer, number: u32, stops: &[(&str, Departure)]) {
    let route = Route {
        stops: stops
            .iter()
            .map(|&(station, departure)| Stop {
                station: station.to_string(),
                departure,
            })
            .collect(),
    };
    let sheet = item_data::write(|s| {
        s.create(ItemData {
            route: Some(route),
            ..ItemData::default()
        })
    })
    .expect("une fiche");
    server.ecs.resource_mut::<Trains>().list.insert(
        number,
        Train::new(ItemStack {
            item: "mecanique:route".to_string(),
            count: 1,
            damage: item_data::EXTENDED | sheet,
        }),
    );
}

fn state(server: &VoxelServer, number: u32) -> Train {
    server.ecs.resource::<Trains>().list[&number].clone()
}

/// Tous les wagons, avec leur numéro et leur position.
fn positions(server: &VoxelServer) -> Vec<(u32, Vec3)> {
    carts::all(&server.ecs)
        .into_iter()
        .map(|e| {
            let cart = server.ecs.get::<Cart>(e).expect("un wagon");
            let position = server
                .ecs
                .get::<crate::components::Transform>(e)
                .expect("sa position")
                .position;
            (cart.id, position)
        })
        .collect()
}

/// Un des wagons est-il au milieu de la case `rail` ?
fn someone_at(server: &VoxelServer, rail: IVec3) -> bool {
    let middle = rail.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
    positions(server)
        .iter()
        .any(|(_, p)| Vec3::new(p.x - middle.x, 0.0, p.z - middle.z).length() < 0.35)
}

fn all_on_rails(server: &VoxelServer) -> bool {
    carts::all(&server.ecs).into_iter().all(|e| {
        server
            .ecs
            .get::<Cart>(e)
            .is_some_and(|c| matches!(c.ride, Ride::Rail(_)))
    })
}

/// Avance jusqu'à ce que le train soit à quai à `name`.
fn arrive(server: &mut VoxelServer, number: u32, name: &str, limit: u32) {
    for _ in 0..limit {
        step(server);
        let train = state(server, number);
        if train.waited.is_some() && train.route().stops[train.stop].station == name {
            return;
        }
    }
    panic!(
        "pas arrivé à {name} : {:?}, wagons {:?}",
        state(server, number),
        positions(server)
    );
}

/// Avance jusqu'à ce que le train quitte son quai.
fn leave(server: &mut VoxelServer, number: u32, limit: u32) {
    for _ in 0..limit {
        step(server);
        if state(server, number).waited.is_none() {
            return;
        }
    }
    panic!("toujours à quai : {:?}", state(server, number));
}

/// La voie de la navette : une ligne droite, la mine près d'un bout et l'usine près de l'autre.
fn shuttle(server: &mut VoxelServer) -> IVec3 {
    let at = ground(server, IVec2::new(20, 2));
    rails(server, (0..=20).map(|x| at + IVec3::X * x));
    station(server, at + IVec3::new(3, 0, 1), "Mine");
    station(server, at + IVec3::new(17, 0, 1), "Usine");
    steps(server, 5);
    at
}

#[test]
fn a_train_shuttles_between_mine_and_factory_and_waits_for_its_cargo() {
    let mut server = headless();
    let at = shuttle(&mut server);
    let (number, [_, wagon]) = train(&mut server, at + IVec3::X * 8, IVec3::X);
    schedule(
        &mut server,
        number,
        &[("Usine", Departure::Empty), ("Mine", Departure::Full)],
    );
    let stone = server
        .content
        .items
        .id("core:cobblestone")
        .expect("les pavés");
    let full = ItemStack {
        item: "core:cobblestone".to_string(),
        count: server.content.items.get(stone).max_stack,
        damage: 0,
    };
    server.ecs.get_mut::<CartCargo>(wagon).unwrap().0.slots[0] = Some(full.clone());

    arrive(&mut server, number, "Usine", 900);
    assert!(
        someone_at(&server, at + IVec3::X * 17),
        "{:?}",
        positions(&server)
    );
    // La gare annonce le train, une seule fois (ses wagons ne comptent pas à part).
    let station = server
        .station_view(at + IVec3::new(17, 0, 1))
        .expect("la gare");
    assert_eq!(
        station.at_platform,
        [format!("Train n° {number}, départ wagons vides")]
    );
    // Chargé, il attend qu'on le vide.
    steps(&mut server, 180);
    assert!(state(&server, number).waited.is_some());
    assert!(someone_at(&server, at + IVec3::X * 17));
    server.ecs.get_mut::<CartCargo>(wagon).unwrap().0.slots[0] = None;
    leave(&mut server, number, 10);

    // La voie s'arrête après l'usine : il repart en marche arrière.
    arrive(&mut server, number, "Mine", 900);
    assert!(
        someone_at(&server, at + IVec3::X * 3),
        "{:?}",
        positions(&server)
    );
    steps(&mut server, 180);
    assert!(state(&server, number).waited.is_some(), "pas encore plein");
    for slot in &mut server.ecs.get_mut::<CartCargo>(wagon).unwrap().0.slots {
        *slot = Some(full.clone());
    }
    leave(&mut server, number, 10);

    server
        .ecs
        .get_mut::<CartCargo>(wagon)
        .unwrap()
        .0
        .slots
        .fill(None);
    arrive(&mut server, number, "Usine", 900);
    assert!(all_on_rails(&server));
}

#[test]
fn a_signal_departure_waits_for_the_station_to_be_powered() {
    let mut server = headless();
    let at = shuttle(&mut server);
    let (number, _) = train(&mut server, at + IVec3::X * 8, IVec3::X);
    schedule(
        &mut server,
        number,
        &[("Usine", Departure::Signal), ("Mine", Departure::Wait(2))],
    );
    arrive(&mut server, number, "Usine", 900);
    steps(&mut server, 180);
    assert!(state(&server, number).waited.is_some());
    let lever = at + IVec3::new(17, 0, 2);
    put(&mut server, lever, "core:lever_on");
    server
        .streamer_mut()
        .ensure_block_entity(lever)
        .expect("le levier")
        .power = 15;
    put(&mut server, lever + IVec3::X, "core:stone");
    leave(&mut server, number, 60);
    // L'attente en secondes ensuite.
    arrive(&mut server, number, "Mine", 900);
    steps(&mut server, 90);
    assert!(state(&server, number).waited.is_some());
    leave(&mut server, number, 60);
}

#[test]
fn a_world_saved_while_a_train_travels_finishes_the_trip() {
    let dir = std::env::temp_dir().join(format!("voxel-train-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let mut server = headless_in(Some(dir.clone()));
    let at = shuttle(&mut server);
    let (number, _) = train(&mut server, at + IVec3::X * 6, IVec3::X);
    schedule(
        &mut server,
        number,
        &[("Usine", Departure::Wait(2)), ("Mine", Departure::Wait(2))],
    );
    for _ in 0..900 {
        step(&mut server);
        if positions(&server)
            .iter()
            .any(|(_, p)| p.x > (at.x + 11) as f32)
        {
            break;
        }
    }
    let before = state(&server, number);
    assert_eq!(before.status, Status::Travelling);
    server.save_now();
    drop(server);
    assert!(dir.join("trains.bin").exists());
    assert!(dir.join("rails.bin").exists());

    let mut server = headless_in(Some(dir.clone()));
    let after = state(&server, number);
    assert_eq!((after.stop, &after.sheet), (before.stop, &before.sheet));
    let names = server.ecs.resource::<RailMap>().0.station_names();
    assert_eq!(names, ["Mine", "Usine"]);
    // Avant même que le terrain soit là, il attend sans se perdre.
    steps(&mut server, 2);
    load(&mut server);
    arrive(&mut server, number, "Usine", 900);
    assert!(someone_at(&server, at + IVec3::X * 17));
    arrive(&mut server, number, "Mine", 1200);
    assert!(all_on_rails(&server));
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn two_trains_share_a_loop_with_semaphores_without_touching() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(15, 7));
    let at_ = |x: i32, z: i32| at + IVec3::new(x, 0, z);
    // Dans l'ordre du tour, pour que les virages se forment.
    rails(&mut server, (0..=15).map(|x| at_(x, 0)));
    rails(&mut server, (1..=7).map(|z| at_(15, z)));
    rails(&mut server, (0..=14).rev().map(|x| at_(x, 7)));
    rails(&mut server, (1..=6).rev().map(|z| at_(0, z)));
    station(&mut server, at_(8, -1), "Nord");
    station(&mut server, at_(7, 8), "Sud");
    for semaphore in [at_(4, -1), at_(16, 3), at_(11, 8), at_(-1, 4)] {
        put(&mut server, semaphore, "mecanique:semaphore");
    }
    steps(&mut server, 40);
    let (north, _) = train(&mut server, at_(11, 0), IVec3::X);
    let (south, _) = train(&mut server, at_(3, 7), IVec3::NEG_X);
    // Des attentes différentes : l'un rattrape l'autre et doit patienter.
    schedule(
        &mut server,
        north,
        &[("Sud", Departure::Wait(1)), ("Nord", Departure::Wait(1))],
    );
    schedule(
        &mut server,
        south,
        &[("Nord", Departure::Wait(8)), ("Sud", Departure::Wait(8))],
    );

    let mut stops = std::collections::BTreeMap::from([(north, (0, 0)), (south, (0, 0))]);
    let mut blocked = false;
    let mut closest = f32::MAX;
    for _ in 0..5400 {
        step(&mut server);
        for (&number, (last, count)) in &mut stops {
            let train = state(&server, number);
            blocked |= train.status == Status::Blocked;
            if train.stop != *last {
                *last = train.stop;
                *count += 1;
            }
        }
        let all = positions(&server);
        for &(a, pa) in &all {
            for &(b, pb) in &all {
                // Les wagons 1 et 2 forment un train, les 3 et 4 l'autre.
                if (a - 1) / 2 != (b - 1) / 2 {
                    closest = closest.min(pa.distance(pb));
                }
            }
        }
    }
    assert!(closest > 1.5, "les trains se touchent presque : {closest}");
    assert!(all_on_rails(&server));
    assert!(blocked, "aucun n'a attendu à un sémaphore");
    for (number, (_, count)) in stops {
        assert!(count >= 4, "le train {number} n'a fait que {count} arrêts");
    }
}

#[test]
fn a_train_sets_its_junction_and_gives_it_back() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(16, 6));
    let at_ = |x: i32, z: i32| at + IVec3::new(x, 0, z);
    rails(&mut server, (0..=16).map(|x| at_(x, 0)));
    rails(&mut server, (1..=6).map(|z| at_(8, z)));
    station(&mut server, at_(2, -1), "Ouest");
    station(&mut server, at_(14, -1), "Est");
    station(&mut server, at_(9, 5), "Branche");
    steps(&mut server, 40);
    let junction = at_(8, 0);
    let curved = |server: &VoxelServer| {
        rail_at(&*server.streamer(), junction)
            .expect("l'aiguillage")
            .shape
            .is_curve()
    };
    assert!(!curved(&server));
    let (number, _) = train(&mut server, at_(11, 0), IVec3::NEG_X);
    schedule(
        &mut server,
        number,
        &[
            ("Branche", Departure::Wait(1)),
            ("Est", Departure::Wait(1)),
            ("Ouest", Departure::Wait(1)),
            ("Branche", Departure::Wait(1)),
        ],
    );
    let mut turned = false;
    for _ in 0..900 {
        step(&mut server);
        turned |= curved(&server);
        if state(&server, number).waited.is_some() {
            break;
        }
    }
    assert!(turned);
    assert!(someone_at(&server, at_(8, 5)), "{:?}", positions(&server));
    arrive(&mut server, number, "Est", 900);
    steps(&mut server, 2);
    // Passé, l'aiguillage retrouve son signal : tout droit.
    assert_eq!(forced_switch(&*server.streamer(), junction), None);
    assert!(!curved(&server));
    arrive(&mut server, number, "Ouest", 900);
    assert!(all_on_rails(&server));
    // Le virage part vers l'est : depuis l'ouest, la branche est inaccessible.
    leave(&mut server, number, 120);
    steps(&mut server, 120);
    let train = state(&server, number);
    assert_eq!(train.status, Status::NoPath);
    assert_eq!(super::play::status_line(&train), "Aucune voie vers Branche");
}

#[test]
fn two_players_edit_stations_and_route_sheets() {
    let mut server = headless();
    let at = shuttle(&mut server);
    let mine = at + IVec3::new(3, 0, 1);
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    let guest = server.add_ghost("Invité", feet + Vec3::X * 2.0);
    let open = |server: &mut VoxelServer, screen: Screen| {
        let previous = server.players.set_acting(Some(guest));
        server.open_screen(screen);
        server.players.set_acting(previous);
    };
    let view = |server: &mut VoxelServer| {
        let previous = server.players.set_acting(Some(guest));
        let view = server.screen_view();
        server.players.set_acting(previous);
        view
    };
    let act = |server: &mut VoxelServer, action: TrainAction| {
        server.handle(guest, ClientMsg::Screen(ScreenAction::Train(action)));
    };

    open(&mut server, Screen::Station(mine));
    act(&mut server, TrainAction::Rename("  Carrière  ".to_string()));
    let Some(ScreenView::Station(station)) = view(&mut server) else {
        panic!("l'écran de la gare");
    };
    assert_eq!(station.name, "Carrière");
    assert!(station.on_track);
    assert!(
        server.players.local().screen.is_none(),
        "l'hôte n'a rien ouvert"
    );

    let sheet = server
        .content
        .items
        .id("mecanique:route")
        .expect("la feuille");
    {
        let player = server.players.get_mut(guest).unwrap();
        player.inventory.selected = 0;
        player.inventory.slots[0] = Some(Held {
            item: sheet,
            count: 1,
            damage: 0,
        });
    }
    open(&mut server, Screen::Route);
    act(&mut server, TrainAction::AddStop("Usine".to_string()));
    act(&mut server, TrainAction::AddStop("Carrière".to_string()));
    act(&mut server, TrainAction::AddStop("Ailleurs".to_string()));
    act(&mut server, TrainAction::RemoveStop(2));
    act(&mut server, TrainAction::RemoveStop(9));
    act(&mut server, TrainAction::MoveStop { stop: 1, up: true });
    act(
        &mut server,
        TrainAction::SetDeparture {
            stop: 0,
            departure: Departure::Wait(9999),
        },
    );
    let Some(ScreenView::Route(route)) = view(&mut server) else {
        panic!("l'écran de la feuille");
    };
    assert_eq!(route.stations, ["Carrière", "Usine"]);
    assert_eq!(
        route.stops,
        [
            Stop {
                station: "Carrière".to_string(),
                departure: Departure::Wait(MAX_WAIT),
            },
            Stop {
                station: "Usine".to_string(),
                departure: Departure::default(),
            },
        ]
    );

    // Rangée dans une locomotive puis reprise : la même feuille revient dans la main.
    let (number, [loco, _]) = train(&mut server, at + IVec3::X * 8, IVec3::X);
    let damage = server.players.get(guest).unwrap().inventory.slots[0]
        .expect("la feuille tenue")
        .damage;
    server.players.get_mut(guest).unwrap().inventory.slots[0] = None;
    server.ecs.resource_mut::<Trains>().list.insert(
        number,
        Train::new(ItemStack {
            item: "mecanique:route".to_string(),
            count: 1,
            damage,
        }),
    );
    steps(&mut server, 2);
    let id = *server
        .ecs
        .get::<crate::net::entities::NetId>(loco)
        .expect("le numéro réseau");
    open(&mut server, Screen::Cart(id));
    let Some(ScreenView::Train(shown)) = view(&mut server) else {
        panic!("l'horaire de la locomotive");
    };
    assert_eq!(shown.stops.len(), 2);
    act(&mut server, TrainAction::TakeRoute);
    assert!(server.ecs.resource::<Trains>().list.is_empty());
    let inventory = &server.players.get(guest).unwrap().inventory;
    assert!(
        inventory
            .slots
            .iter()
            .flatten()
            .any(|s| s.item == sheet && s.damage == damage)
    );
}

#[test]
fn breaking_the_locomotive_drops_its_route_sheet() {
    let mut server = headless();
    let at = shuttle(&mut server);
    let (number, [loco, _]) = train(&mut server, at + IVec3::X * 8, IVec3::X);
    schedule(&mut server, number, &[("Usine", Departure::Wait(2))]);
    steps(&mut server, 10);
    let dropped = carts::remove(&mut server.ecs, loco);
    assert!(dropped.iter().any(|s| s.item == "mecanique:route"));
    assert!(server.ecs.resource::<Trains>().list.is_empty());
    steps(&mut server, 10);
}
