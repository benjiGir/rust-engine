use engine_voxel::MachineAction;

use super::*;
use crate::server::boot::tests::headless;

/// Un serveur au monde chargé, avec une main mécanique posée devant le joueur, sur un sol de
/// pierre et dans de l'air.
fn stage() -> (VoxelServer, IVec3) {
    let mut server = headless();
    for _ in 0..2000 {
        server.stream_world();
        if server.streamer().is_idle() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    // Assez loin pour que le joueur ne ramasse rien, assez près pour son expérience.
    let at = feet.floor().as_ivec3() + IVec3::new(6, 3, 0);
    for x in -2..=3 {
        for y in -2..=2 {
            for z in -2..=2 {
                let key = if y < -1 { "core:stone" } else { "core:air" };
                let block = server.registry.id(key).unwrap();
                server.edit(at + IVec3::new(x, y, z), block);
            }
        }
    }
    let hand = server.registry.id("mecanique:hand").expect("la main");
    server.edit(at, hand);
    steps(&mut server, 6);
    (server, at)
}

fn steps(server: &mut VoxelServer, count: u32) {
    for _ in 0..count {
        server.fixed_step(1.0 / 60.0);
    }
}

fn hold(server: &mut VoxelServer, at: IVec3, key: &str, count: u32) {
    let item = server.content.items.id(key).expect(key);
    server.set_machine_slot(at, 0, Some(ItemStack::new(item, count)));
}

fn held(server: &VoxelServer, at: IVec3) -> Option<(String, u32, u32)> {
    server.machine_slot(at, 0).map(|s| {
        (
            server.content.items.get(s.item).key.clone(),
            s.count,
            s.damage,
        )
    })
}

/// La main se sert de ce qu'elle tient vers l'est.
fn strike(server: &mut VoxelServer, at: IVec3) {
    server.apply_machine_actions(vec![MachineAction::UseFrom {
        machine: at,
        slot: 0,
        pos: at + IVec3::X,
        look: IVec3::X,
    }]);
}

fn set(server: &mut VoxelServer, pos: IVec3, key: &str) {
    let block = server.registry.id(key).expect(key);
    server.edit(pos, block);
}

fn key(server: &VoxelServer, pos: IVec3) -> String {
    let block = server.streamer().world().block(pos);
    server.registry.def(block).key.clone()
}

#[test]
fn a_pickaxe_in_the_hand_mines_wears_and_gives_experience() {
    let (mut server, at) = stage();
    // Un minerai qui vaut toujours de l'expérience.
    set(&mut server, at + IVec3::X, "core:malachite_ore");
    hold(&mut server, at, "core:iron_pickaxe", 1);
    let before = server.players.me().experience.points;
    strike(&mut server, at);
    assert_eq!(key(&server, at + IVec3::X), "core:air");
    assert_eq!(held(&server, at), Some(("core:iron_pickaxe".into(), 1, 1)));
    assert!(server.players.me().experience.points > before);
    assert!(!server.ground_items().is_empty(), "le minerai tombe");
}

#[test]
fn a_pickaxe_leaves_alone_what_is_not_for_it() {
    let (mut server, at) = stage();
    set(&mut server, at + IVec3::X, "core:oak_planks");
    hold(&mut server, at, "core:iron_pickaxe", 1);
    strike(&mut server, at);
    assert_eq!(key(&server, at + IVec3::X), "core:oak_planks");
    assert_eq!(held(&server, at), Some(("core:iron_pickaxe".into(), 1, 0)));
}

#[test]
fn a_hoe_tills_the_ground_below_the_cell_in_front() {
    let (mut server, at) = stage();
    set(&mut server, at + IVec3::new(1, -1, 0), "core:dirt");
    hold(&mut server, at, "core:iron_hoe", 1);
    strike(&mut server, at);
    assert!(key(&server, at + IVec3::new(1, -1, 0)).starts_with("core:farmland"));
    assert_eq!(held(&server, at).map(|h| h.2), Some(1));
}

#[test]
fn a_bucket_is_filled_then_emptied() {
    let (mut server, at) = stage();
    set(&mut server, at + IVec3::new(1, -1, 0), "core:stone");
    set(&mut server, at + IVec3::X, "core:water");
    hold(&mut server, at, "core:bucket", 1);
    strike(&mut server, at);
    let full = held(&server, at).expect("un seau");
    assert_eq!(full.0, "core:water_bucket");
    assert!(full.2 > 0, "il garde la quantité");
    assert_eq!(key(&server, at + IVec3::X), "core:air");
    strike(&mut server, at);
    assert_eq!(held(&server, at), Some(("core:bucket".into(), 1, 0)));
    assert_eq!(key(&server, at + IVec3::X), "core:water");
}

#[test]
fn a_worn_tool_passes_from_the_player_to_the_hand_and_back() {
    let (mut server, at) = stage();
    let pickaxe = server.content.items.id("core:iron_pickaxe").unwrap();
    let worn = ItemStack {
        item: pickaxe,
        count: 1,
        damage: 12,
    };
    let slot = server.players.me().inventory.selected;
    server.players.me_mut().inventory.slots[slot] = Some(worn);
    server.apply_machine_actions(vec![MachineAction::ExchangeHeld { pos: at, slot: 0 }]);
    assert_eq!(server.players.me().inventory.slots[slot], None);
    assert_eq!(held(&server, at), Some(("core:iron_pickaxe".into(), 1, 12)));
    server.apply_machine_actions(vec![MachineAction::ExchangeHeld { pos: at, slot: 0 }]);
    assert_eq!(server.players.me().inventory.slots[slot], Some(worn));
    assert_eq!(held(&server, at), None);
}
