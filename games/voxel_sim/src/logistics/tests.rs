//! Essais de la logistique : emballer, trier, déballer, commander à distance.

use engine_voxel::{ItemStack, PACKER_OUTPUT};
use glam::{IVec2, IVec3};

use super::play::ParcelAction;
use super::*;
use crate::net::protocol::{ClientMsg, ScreenAction};
use crate::server::VoxelServer;
use crate::server::boot::tests::{headless, headless_in};
use crate::server::screen_actions::ScreenView;
use crate::server::screens::Screen;

const PLATE: &str = "mecanique:iron_plate";

fn load(server: &mut VoxelServer) {
    for _ in 0..2000 {
        server.stream_world();
        if server.streamer().is_idle() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
}

fn steps(server: &mut VoxelServer, count: u32) {
    for _ in 0..count {
        // La fenêtre et le serveur dédié comptent leurs pas avant chacun d'eux.
        server.sim_step += 1;
        server.fixed_step(1.0 / 60.0);
    }
}

fn put(server: &mut VoxelServer, at: IVec3, key: &str) {
    let block = server.registry.id(key).expect(key);
    server.edit(at, block);
}

/// Une dalle de pierre dégagée au-dessus du joueur ; renvoie la case (0, 0, 0) posée dessus.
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

fn stack(item: &str, count: u32) -> ItemStack {
    ItemStack {
        item: item.to_string(),
        count,
        damage: 0,
    }
}

fn set_slot(server: &mut VoxelServer, at: IVec3, slot: usize, value: ItemStack) {
    let mut streamer = server.streamer_mut();
    let mut entity = streamer.block_entity(at).cloned().unwrap_or_default();
    let inventory = entity
        .caps_mut()
        .inventory
        .get_or_insert_with(|| engine_voxel::Inventory::new(27));
    inventory.slots[slot] = Some(value);
    assert!(streamer.set_block_entity(at, Some(entity)));
}

fn slots(server: &VoxelServer, at: IVec3) -> Vec<Option<ItemStack>> {
    server.slots_at(at).expect("un inventaire")
}

fn count(server: &VoxelServer, at: IVec3, item: &str) -> u32 {
    slots(server, at)
        .iter()
        .flatten()
        .filter(|s| s.item == item)
        .map(|s| s.count)
        .sum()
}

#[test]
fn a_packer_packs_what_stops_arriving_and_an_unpacker_gives_it_back() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(4, 2));
    let (packer, unpacker) = (at, at + IVec3::X * 3);
    put(&mut server, packer, "mecanique:packer");
    put(&mut server, unpacker, "mecanique:unpacker");
    server.set_depot_label(packer, "atelier/forge");
    steps(&mut server, 10);
    // Un outil usé voyage avec son usure.
    let mut tool = stack("core:iron_pickaxe", 1);
    tool.damage = 17;
    set_slot(&mut server, packer, 0, stack(PLATE, 40));
    set_slot(&mut server, packer, 4, tool.clone());
    steps(&mut server, 60);
    assert!(
        slots(&server, packer)[PACKER_OUTPUT].is_none(),
        "une seconde ne suffit pas"
    );
    steps(&mut server, 90);
    let filled = slots(&server, packer);
    let parcel = filled[PACKER_OUTPUT].clone().expect("un colis");
    assert_eq!(parcel.item, "mecanique:parcel");
    assert!(filled[..PACKER_OUTPUT].iter().all(Option::is_none));
    assert_eq!(address_of(parcel.damage).as_deref(), Some("atelier/forge"));
    assert_eq!(
        parcel_of(parcel.damage).unwrap().contents,
        vec![stack(PLATE, 40), tool.clone()]
    );

    set_slot(&mut server, unpacker, 0, parcel.clone());
    steps(&mut server, 20);
    let opened = slots(&server, unpacker);
    assert!(opened[0].is_none(), "le colis a disparu");
    assert_eq!(count(&server, unpacker, PLATE), 40);
    assert!(opened.contains(&Some(tool)));
    assert!(parcel_of(parcel.damage).is_none(), "sa fiche aussi");
}

#[test]
fn a_full_unpacker_keeps_the_rest_in_the_parcel() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(2, 2));
    put(&mut server, at, "mecanique:unpacker");
    steps(&mut server, 10);
    for slot in 1..9 {
        set_slot(&mut server, at, slot, stack("core:stone", 64));
    }
    let damage = seal(Parcel {
        address: "x".to_string(),
        contents: vec![stack(PLATE, 64), stack("core:coal", 5)],
    })
    .unwrap();
    set_slot(
        &mut server,
        at,
        0,
        ItemStack {
            item: "mecanique:parcel".to_string(),
            count: 1,
            damage,
        },
    );
    steps(&mut server, 20);
    assert_eq!(count(&server, at, PLATE), 64);
    assert_eq!(
        parcel_of(damage).unwrap().contents,
        vec![stack("core:coal", 5)]
    );
}

#[test]
fn a_chute_filtered_on_an_address_only_takes_matching_parcels() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(2, 2));
    let parcel = |address: &str| {
        let damage = seal(Parcel {
            address: address.to_string(),
            contents: vec![stack(PLATE, 1)],
        })
        .unwrap();
        ItemStack {
            item: "mecanique:parcel".to_string(),
            count: 1,
            damage,
        }
    };
    let (other, mine) = (parcel("mine/entrée"), parcel("atelier/forge"));
    let (below, chute, above) = (at, at + IVec3::Y, at + IVec3::Y * 2);
    put(&mut server, below, "core:chest");
    put(&mut server, chute, "mecanique:chute");
    // Le filtre se pose par l'écran du bloc, avant qu'il y ait quoi que ce soit à prendre.
    server.open_screen(Screen::AddressFilter(chute));
    server.parcel_action(ParcelAction::SetFilter(" atelier/* ".to_string()));
    assert_eq!(
        server.filter_view(chute),
        Some(Some("@atelier/*".to_string()))
    );
    put(&mut server, above, "core:chest");
    set_slot(&mut server, above, 0, other.clone());
    set_slot(&mut server, above, 1, stack(PLATE, 3));
    set_slot(&mut server, above, 2, mine.clone());
    steps(&mut server, 240);
    assert_eq!(
        slots(&server, below).iter().flatten().collect::<Vec<_>>(),
        [&mine]
    );
    assert_eq!(slots(&server, above)[0], Some(other));
    assert_eq!(count(&server, above, PLATE), 3);

    server.parcel_action(ParcelAction::SetFilter(String::new()));
    assert_eq!(server.filter_view(chute), Some(None));
}

#[test]
fn cart_loaders_move_parcels_and_tools_without_losing_their_data() {
    let damage = seal(Parcel {
        address: "quai".to_string(),
        contents: vec![stack(PLATE, 2)],
    })
    .unwrap();
    let parcel = ItemStack {
        item: "mecanique:parcel".to_string(),
        count: 1,
        damage,
    };
    let mut from = engine_voxel::Inventory::new(3);
    from.slots[0] = Some(parcel.clone());
    from.slots[1] = Some(stack(PLATE, 10));
    let mut to = engine_voxel::Inventory::new(3);
    assert_eq!(
        crate::vehicles::cart_play::move_items(&mut from, &mut to, 4),
        4
    );
    assert_eq!(to.slots[0], Some(parcel));
    assert_eq!(to.slots[1], Some(stack(PLATE, 3)));
    assert_eq!(from.slots[1], Some(stack(PLATE, 7)));
}

/// Un entrepôt : un coffre, son magasinier dessus et une emballeuse contre lui, plus un guichet.
fn warehouse(server: &mut VoxelServer, at: IVec3) -> (IVec3, IVec3, IVec3) {
    let (chest, packer, desk) = (at, at + IVec3::X, at + IVec3::X * 4);
    put(server, chest, "core:chest");
    put(server, chest + IVec3::Y, "mecanique:stockkeeper");
    put(server, packer, "mecanique:packer");
    put(server, desk, "mecanique:order_desk");
    steps(server, 20);
    (chest, packer, desk)
}

#[test]
fn an_order_comes_out_of_the_packer_without_creating_anything() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(6, 2));
    let (chest, packer, desk) = warehouse(&mut server, at);
    set_slot(&mut server, chest, 0, stack(PLATE, 50));
    set_slot(&mut server, chest, 5, stack(PLATE, 30));
    steps(&mut server, 20);

    let guest = {
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        server.add_ghost("Invité", feet + glam::Vec3::X * 2.0)
    };
    let previous = server.players.set_acting(Some(guest));
    server.open_screen(Screen::Depot(desk));
    server.players.set_acting(previous);
    let act = |server: &mut VoxelServer, action: ParcelAction| {
        server.handle(guest, ClientMsg::Screen(ScreenAction::Parcel(action)));
    };
    let view = |server: &mut VoxelServer| {
        let previous = server.players.set_acting(Some(guest));
        let view = server.screen_view();
        server.players.set_acting(previous);
        match view {
            Some(ScreenView::Depot(view)) => view,
            other => panic!("l'écran du guichet : {other:?}"),
        }
    };
    let shown = view(&mut server);
    assert_eq!((shown.keepers, shown.served), (1, 1));
    assert_eq!(shown.stock.len(), 1);
    assert_eq!(shown.stock[0].count, 80);

    act(&mut server, ParcelAction::SetDelivery("maison".to_string()));
    act(
        &mut server,
        ParcelAction::Order {
            item: PLATE.to_string(),
            damage: 0,
            count: 64,
        },
    );
    assert_eq!(view(&mut server).stock[0].available, 16, "64 réservés");
    assert!(!server.ecs.resource::<Depots>().anchors().is_empty());
    steps(&mut server, 30);
    let parcel = slots(&server, packer)[PACKER_OUTPUT]
        .clone()
        .expect("le colis");
    let content = parcel_of(parcel.damage).unwrap();
    assert_eq!(content.address, "maison");
    assert_eq!(content.contents, vec![stack(PLATE, 64)]);
    assert_eq!(count(&server, chest, PLATE), 16);
    assert!(server.ecs.resource::<Depots>().orders.is_empty());
    assert!(server.ecs.resource::<Depots>().anchors().is_empty());
}

#[test]
fn orders_wait_for_the_packer_and_the_stock_and_survive_a_reload() {
    let dir = std::env::temp_dir().join(format!("voxel-parcels-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let (chest, packer, desk) = {
        let mut server = headless_in(Some(dir.clone()));
        let at = ground(&mut server, IVec2::new(6, 2));
        let (chest, packer, desk) = warehouse(&mut server, at);
        set_slot(&mut server, chest, 0, stack(PLATE, 64));
        set_slot(&mut server, chest, 1, stack("core:coal", 10));
        // L'emballeuse est occupée : la commande attend.
        set_slot(&mut server, packer, PACKER_OUTPUT, stack("core:stone", 1));
        steps(&mut server, 20);
        server.open_screen(Screen::Depot(desk));
        for (item, count) in [(PLATE, 20), (PLATE, 100), ("core:coal", 10)] {
            server.parcel_action(ParcelAction::Order {
                item: item.to_string(),
                damage: 0,
                count,
            });
        }
        let orders = server.ecs.resource::<Depots>().orders.clone();
        assert_eq!(
            orders.len(),
            2,
            "les deux commandes de plaques n'en font qu'une"
        );
        assert_eq!(orders[0].remaining, 64, "pas plus que le stock");
        steps(&mut server, 30);
        assert_eq!(count(&server, chest, PLATE), 64);
        server.save_now();
        (chest, packer, desk)
    };
    let mut server = headless_in(Some(dir.clone()));
    load(&mut server);
    assert_eq!(server.ecs.resource::<Depots>().orders.len(), 2);
    assert!(server.depot_view(desk).is_some());
    server
        .streamer_mut()
        .block_entity_mut(packer)
        .expect("l'emballeuse")
        .caps_mut()
        .inventory
        .as_mut()
        .unwrap()
        .slots[PACKER_OUTPUT] = None;
    steps(&mut server, 30);
    let parcel = slots(&server, packer)[PACKER_OUTPUT]
        .clone()
        .expect("le colis");
    // Les deux commandes pour la même adresse partent dans le même colis.
    assert_eq!(
        parcel_of(parcel.damage).unwrap().contents,
        vec![stack(PLATE, 64), stack("core:coal", 10)]
    );
    assert_eq!(
        count(&server, chest, PLATE) + count(&server, chest, "core:coal"),
        0
    );
    assert!(server.ecs.resource::<Depots>().orders.is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

#[test]
fn a_packer_with_loose_items_still_serves_an_order() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(6, 2));
    let (chest, packer, desk) = warehouse(&mut server, at);
    set_slot(&mut server, chest, 0, stack(PLATE, 10));
    set_slot(&mut server, packer, 0, stack("core:stone", 3));
    steps(&mut server, 20);
    server.open_screen(Screen::Depot(desk));
    server.parcel_action(ParcelAction::Order {
        item: PLATE.to_string(),
        damage: 0,
        count: 10,
    });
    steps(&mut server, 30);
    let parcel = slots(&server, packer)[PACKER_OUTPUT]
        .clone()
        .expect("le colis");
    assert_eq!(
        parcel_of(parcel.damage).unwrap().contents,
        vec![stack(PLATE, 10)]
    );
}

#[test]
fn a_gauge_orders_what_its_chest_lacks_and_only_once() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(6, 4));
    let (chest, packer, _) = warehouse(&mut server, at);
    set_slot(&mut server, chest, 0, stack(PLATE, 50));
    let shop = at + IVec3::Z * 3;
    put(&mut server, shop, "core:chest");
    set_slot(&mut server, shop, 0, stack(PLATE, 6));
    let gauge = shop + IVec3::Y;
    put(&mut server, gauge, "mecanique:restock_gauge");
    steps(&mut server, 20);
    server.set_target(gauge, Some((PLATE, 16)));
    server.open_screen(Screen::Depot(gauge));
    server.parcel_action(ParcelAction::SetDelivery("boutique".to_string()));
    steps(&mut server, 300);
    let parcel = slots(&server, packer)[PACKER_OUTPUT]
        .clone()
        .expect("le colis");
    let content = parcel_of(parcel.damage).unwrap();
    assert_eq!(content.address, "boutique");
    assert_eq!(content.contents, vec![stack(PLATE, 10)]);
    assert_eq!(count(&server, chest, PLATE), 40, "commandé une seule fois");
}
