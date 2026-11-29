//! Essais des gabarits : copier une maison, la faire rebâtir sans créer d'objet, sauter ce qui
//! est occupé, lister ce qui manque, la table à dessin.

use engine_voxel::{ItemStack, Template, copy_of};
use glam::{IVec2, IVec3};

use super::play::TemplateAction;
use super::*;
use crate::server::VoxelServer;
use crate::server::boot::tests::headless;
use crate::server::screens::Screen;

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

/// Une dalle de pierre et un grand vide au-dessus du joueur ; renvoie la case (0, 0, 0).
fn ground(server: &mut VoxelServer, size: IVec2) -> IVec3 {
    load(server);
    let feet = crate::player::body(&server.ecs, server.players.entity()).position;
    let origin = feet.floor().as_ivec3() + IVec3::new(4, 8, 4);
    for x in -4..=size.x {
        for z in -4..=size.y {
            for y in -2..=6 {
                let key = if y < 0 { "core:stone" } else { "core:air" };
                put(server, origin + IVec3::new(x, y, z), key);
            }
        }
    }
    origin
}

/// Une maison de 8 × 5 × 8 : sol, murs, porte, fenêtres, toit, une torche et un coffre plein.
fn house(server: &mut VoxelServer, at: IVec3) -> (IVec3, IVec3) {
    for x in 0..8 {
        for z in 0..8 {
            put(server, at + IVec3::new(x, 0, z), "core:stone");
            put(server, at + IVec3::new(x, 4, z), "core:oak_planks");
            let wall = x == 0 || x == 7 || z == 0 || z == 7;
            for y in 1..4 {
                if wall {
                    let window = y == 2 && (x == 2 || z == 2);
                    let key = if window {
                        "core:glass"
                    } else {
                        "core:oak_planks"
                    };
                    put(server, at + IVec3::new(x, y, z), key);
                }
            }
        }
    }
    let door = at + IVec3::new(3, 1, 0);
    for p in [door, door + IVec3::Y] {
        put(server, p, "core:air");
    }
    let block = server.registry.id("core:wooden_door").unwrap();
    let parts = server
        .paired_placement(door, block, glam::Vec3::Z)
        .expect("une porte");
    assert!(server.streamer_mut().place_pair(parts));
    put(server, at + IVec3::new(2, 1, 2), "core:torch");
    let chest = at + IVec3::new(4, 1, 4);
    put(server, chest, "core:chest");
    set_slot(server, chest, 0, stack("core:diamond", 12));
    (at, at + IVec3::new(7, 4, 7))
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

fn totals(server: &VoxelServer, chests: &[IVec3]) -> std::collections::BTreeMap<String, u32> {
    let mut totals = std::collections::BTreeMap::new();
    for &at in chests {
        let streamer = server.streamer();
        let inventory = streamer
            .block_entity(at)
            .and_then(|e| e.caps.as_ref()?.inventory.clone())
            .expect("un coffre");
        for s in inventory.slots.iter().flatten() {
            *totals.entry(s.item.clone()).or_insert(0) += s.count;
        }
    }
    totals
}

/// Copie la boîte et range le gabarit dans un bâtisseur neuf en `builder` (le chantier part vers
/// +z).
fn builder_with(server: &mut VoxelServer, builder: IVec3, area: (IVec3, IVec3)) -> Template {
    let captured = Template::capture(&server.streamer(), &server.content.items, area.0, area.1)
        .expect("une copie");
    let template = captured.template;
    let damage = seal(Design {
        name: "maison".to_string(),
        template: template.clone(),
    })
    .unwrap();
    put(server, builder, "mecanique:builder");
    steps(server, 3);
    set_slot(server, builder, 0, {
        let mut held = stack("mecanique:template", 1);
        held.damage = damage;
        held
    });
    template
}

fn run(server: &mut VoxelServer, builder: IVec3, on: bool) {
    server.open_screen(Screen::Builder(builder));
    server.template_action(TemplateAction::Run(on));
}

#[test]
fn a_house_of_two_hundred_blocks_is_rebuilt_without_creating_a_single_item() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(20, 12));
    let area = house(&mut server, at + IVec3::new(10, 0, 0));
    // Le bâtisseur, sa roue à aubes dessous, et ses coffres de matériaux.
    let builder = at + IVec3::new(1, 0, -1);
    let wheel = builder - IVec3::Y;
    let template = builder_with(&mut server, builder, area);
    let plan = template.plan(&server.registry, 0);
    assert!(plan.len() >= 200, "{} blocs", plan.len());
    assert_eq!(template.pieces(), plan.len());

    let chests = [builder + IVec3::X, builder - IVec3::X, builder + IVec3::Y];
    for &chest in &chests {
        put(&mut server, chest, "core:chest");
        steps(&mut server, 3);
    }
    // Exactement ce qu'il faut, plus un surplus connu de pierre.
    let mut needed = std::collections::BTreeMap::new();
    for planned in &plan {
        let item = server.content.items.of_block(planned.block).unwrap();
        *needed
            .entry(server.content.items.get(item).key.clone())
            .or_insert(0u32) += 1;
    }
    *needed.get_mut("core:stone").unwrap() += 7;
    let mut slot = 0;
    for (item, &count) in &needed {
        let mut left = count;
        while left > 0 {
            let n = left.min(64);
            set_slot(&mut server, chests[slot / 20], slot % 20, stack(item, n));
            slot += 1;
            left -= n;
        }
    }
    let before = totals(&server, &chests);
    assert_eq!(before, needed);

    // Sans rotation, rien ne se pose.
    run(&mut server, builder, true);
    steps(&mut server, 120);
    assert_eq!(server.report(builder).placed, 0);
    assert_eq!(totals(&server, &chests), before);

    put(&mut server, wheel, "mecanique:water_wheel");
    put(&mut server, wheel + IVec3::X, "core:water");
    for _ in 0..80 {
        steps(&mut server, 120);
        if !server.builder_settings(builder).running {
            break;
        }
    }
    let report = server.report(builder);
    assert_eq!(
        (report.placed, report.occupied, report.total),
        (plan.len() as u32, 0, plan.len() as u32),
        "{report:?}"
    );
    assert!(
        !server.builder_settings(builder).running,
        "le chantier fini s'arrête"
    );

    // À l'identique, case par case.
    let origin = server.site(builder).unwrap().origin;
    let size = template.extent();
    for x in 0..size.x {
        for y in 0..size.y {
            for z in 0..size.z {
                let offset = IVec3::new(x, y, z);
                let read = |p: IVec3| {
                    let block = server.streamer().world().block(p);
                    copy_of(&server.registry, &server.content.items, block)
                };
                assert_eq!(
                    read(origin + offset),
                    read(area.0 + offset),
                    "case {offset}"
                );
            }
        }
    }
    // Les coffres n'ont perdu que ce qui a été posé ; le coffre rebâti est vide.
    let after = totals(&server, &chests);
    assert_eq!(
        after
            .into_iter()
            .filter(|(_, n)| *n > 0)
            .collect::<Vec<_>>(),
        vec![("core:stone".to_string(), 7)]
    );
    let rebuilt = totals(&server, &[origin + IVec3::new(4, 1, 4)]);
    assert!(rebuilt.is_empty(), "{rebuilt:?}");
    assert!(server.ground_items().is_empty(), "rien n'est tombé");
}

#[test]
fn taken_places_are_skipped_and_missing_materials_are_listed() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(12, 8));
    // Trois pierres et deux verres à copier.
    let source = at + IVec3::new(8, 0, 0);
    for x in 0..3 {
        put(&mut server, source + IVec3::X * x, "core:stone");
    }
    for x in 0..2 {
        put(&mut server, source + IVec3::new(x, 1, 0), "core:glass");
    }
    let builder = at + IVec3::new(1, 0, 0);
    builder_with(&mut server, builder, (source, source + IVec3::new(2, 1, 0)));
    let origin = server.site(builder).unwrap().origin;
    put(&mut server, origin, "core:dirt");
    let chest = builder + IVec3::X;
    put(&mut server, chest, "core:chest");
    steps(&mut server, 3);
    set_slot(&mut server, chest, 0, stack("core:stone", 10));

    run(&mut server, builder, true);
    for _ in 0..40 {
        server.build_step(builder);
    }
    let report = server.report(builder);
    assert_eq!((report.placed, report.occupied, report.total), (2, 1, 5));
    assert_eq!(
        report.missing,
        vec![Material {
            item: "core:glass".to_string(),
            damage: 0,
            count: 2
        }]
    );
    assert_eq!(totals(&server, &[chest])["core:stone"], 8);
    assert!(
        server.builder_settings(builder).running,
        "il attend le verre"
    );

    // Le verre arrive : il finit et s'arrête, la terre reste.
    set_slot(&mut server, chest, 1, stack("core:glass", 2));
    for _ in 0..40 {
        server.build_step(builder);
    }
    let report = server.report(builder);
    assert_eq!((report.placed, report.occupied), (4, 1));
    assert!(report.missing.is_empty());
    assert!(!server.builder_settings(builder).running);
    let dirt = server.registry.id("core:dirt").unwrap();
    assert_eq!(server.streamer().world().block(origin), dirt);
}

#[test]
fn a_turned_and_shifted_site_moves_and_stops_the_builder() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(12, 8));
    let source = at + IVec3::new(8, 0, 0);
    for x in 0..3 {
        put(&mut server, source + IVec3::X * x, "core:stone");
    }
    let builder = at + IVec3::new(2, 0, 0);
    builder_with(&mut server, builder, (source, source + IVec3::X * 2));
    // Devant lui, centrée.
    let plain = server.site(builder).unwrap();
    assert_eq!(plain.origin, builder + IVec3::new(-1, 0, 1));
    run(&mut server, builder, true);
    server.template_action(TemplateAction::Turn);
    server.template_action(TemplateAction::Shift { axis: 1, by: 2 });
    assert!(!server.builder_settings(builder).running);
    let moved = server.site(builder).unwrap();
    assert_eq!(moved.origin, builder + IVec3::new(0, 2, 1));
    assert_eq!(moved.plan.last().unwrap().at, IVec3::new(0, 0, 2));

    server.template_action(TemplateAction::Preview(true));
    server.sim_step = 9;
    steps(&mut server, 1);
    let previews = &server.ecs.resource::<Builders>().previews;
    assert_eq!(previews.len(), 1);
    assert_eq!(previews[0].cells.len(), 3);
}

#[test]
fn the_drawing_table_renames_duplicates_and_erases() {
    let mut server = headless();
    let at = ground(&mut server, IVec2::new(2, 2));
    let item = server.content.items.id("mecanique:template").unwrap();
    let damage = seal(Design {
        name: String::new(),
        template: Template {
            size: [1, 1, 1],
            palette: vec![engine_voxel::TemplateBlock {
                block: "core:stone".to_string(),
                data: Vec::new(),
            }],
            cells: vec![1],
            halves: 0,
        },
    })
    .unwrap();
    let held = |damage| crate::player::inventory::ItemStack {
        item,
        count: 1,
        damage,
    };
    {
        let inventory = &mut server.players.me_mut().inventory;
        inventory.selected = 0;
        inventory.slots[0] = Some(held(damage));
        inventory.slots[1] = Some(held(0));
    }
    put(&mut server, at, "mecanique:drawing_table");
    server.open_screen(Screen::DrawingTable(at));
    assert_eq!(server.table_view().blanks, 1);

    server.template_action(TemplateAction::Rename("  Cabane ".to_string()));
    assert_eq!(server.table_view().held.unwrap().name, "Cabane");
    server.template_action(TemplateAction::Duplicate);
    let copy = server.players.me().inventory.slots[1].unwrap();
    assert_ne!(copy.damage, damage);
    assert_eq!(card_of(copy.damage), card_of(damage));
    server.template_action(TemplateAction::Erase);
    assert_eq!(server.players.me().inventory.slots[0], Some(held(0)));
    assert!(design_of(damage).is_none(), "sa fiche est libérée");
    assert!(design_of(copy.damage).is_some(), "la copie reste");
}
