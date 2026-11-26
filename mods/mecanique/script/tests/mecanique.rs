//! Les tests de Mécanique, sans fenêtre : le vrai script dans un petit monde.
//! Lancer : `cargo xtask test-mod mecanique`.

use engine_mods::menu::UI_REFRESH;
use engine_mods::player::PlayerSnapshot;
use engine_mods::testing::{
    Harness, MACHINES_LOADED, MACHINES_NEIGHBOR, MACHINES_PLACED, MACHINES_TICK,
};
use engine_voxel::{GridPos, MachineAction};
use glam::{IVec3, Vec3};

const AT: IVec3 = IVec3::new(0, 100, 0);

fn press() -> Harness {
    let mut h = Harness::for_mod("mecanique").unwrap();
    h.place(AT, "mecanique:press");
    h.machines(MACHINES_PLACED, &[AT]).unwrap();
    h
}

/// Fait tourner la presse `ticks` ticks (en la réveillant tant qu'elle demande à l'être).
fn run(h: &mut Harness, ticks: u32) {
    for _ in 0..ticks {
        let requests = h.machines(MACHINES_TICK, &[AT]).unwrap();
        if requests.schedules.is_empty() {
            break;
        }
    }
}

#[test]
fn the_press_turns_an_ingot_into_a_plate_when_the_shaft_spins() {
    let mut h = press();
    h.put(AT, 0, "core:iron_ingot", 3);
    // À 32 tr/min la presse avance de 2 ticks de recette par tick de jeu : la recette (2 s =
    // 40 ticks de recette) dure donc 20 ticks.
    h.set_speed(AT, 32.0);
    run(&mut h, 20);
    assert_eq!(h.slot_of(AT, 0), Some(("core:iron_ingot".into(), 2)));
    assert_eq!(h.slot_of(AT, 1), Some(("mecanique:iron_plate".into(), 1)));
    run(&mut h, 20);
    assert_eq!(h.slot_of(AT, 1), Some(("mecanique:iron_plate".into(), 2)));
}

#[test]
fn without_rotation_nothing_happens_and_the_press_sleeps() {
    let mut h = press();
    h.put(AT, 0, "core:iron_ingot", 1);
    let requests = h.machines(MACHINES_TICK, &[AT]).unwrap();
    assert!(requests.schedules.is_empty(), "la presse s'endort");
    assert_eq!(h.slot_of(AT, 1), None);
}

#[test]
fn a_full_output_blocks_the_press_and_a_different_item_too() {
    let mut h = press();
    h.set_speed(AT, 64.0);
    h.put(AT, 0, "core:iron_ingot", 1);
    h.put(AT, 1, "mecanique:copper_plate", 3);
    run(&mut h, 100);
    assert_eq!(
        h.slot_of(AT, 0),
        Some(("core:iron_ingot".into(), 1)),
        "sortie occupée par autre chose"
    );
    h.put(AT, 1, "mecanique:iron_plate", 64);
    run(&mut h, 100);
    assert_eq!(
        h.slot_of(AT, 0),
        Some(("core:iron_ingot".into(), 1)),
        "sortie pleine"
    );
}

#[test]
fn an_item_without_a_recipe_is_left_alone() {
    let mut h = press();
    h.set_speed(AT, 64.0);
    h.put(AT, 0, "core:stick", 5);
    run(&mut h, 50);
    assert_eq!(h.slot_of(AT, 0), Some(("core:stick".into(), 5)));
    assert_eq!(h.slot_of(AT, 1), None);
}

fn placed(key: &str) -> Harness {
    let mut h = Harness::for_mod("mecanique").unwrap();
    h.place(AT, key);
    h.machines(MACHINES_PLACED, &[AT]).unwrap();
    h
}

/// Le joueur tient la clé à molette et regarde le milieu du bloc `AT` depuis la direction `from`.
fn aim_with_wrench(h: &mut Harness, from: Vec3) {
    // Un peu à côté du centre exact, où passent les arêtes de certaines boîtes.
    let centre = AT.as_vec3() + Vec3::splat(0.52);
    let held = Some(h.item_id("mecanique:wrench"));
    h.set_player(PlayerSnapshot {
        eye: centre + from * 3.0,
        look: -from,
        held,
        ..PlayerSnapshot::default()
    });
}

#[test]
fn the_crank_spins_on_right_click_then_stops() {
    let mut h = placed("mecanique:crank");
    assert_eq!(h.speed_of(AT), 0.0);
    let (taken, requests) = h.use_block(AT).unwrap();
    assert!(taken);
    assert_eq!(h.speed_of(AT), 24.0);
    // Le tour dure 5 s = 100 ticks : un tick programmé le termine.
    assert_eq!(requests.schedules, vec![(GridPos::world(AT), 100)]);
    h.machines(MACHINES_TICK, &[AT]).unwrap();
    assert_eq!(h.speed_of(AT), 0.0);
}

#[test]
fn a_crank_reloaded_in_the_middle_of_a_turn_stops() {
    let mut h = placed("mecanique:crank");
    h.use_block(AT).unwrap();
    h.machines(MACHINES_LOADED, &[AT]).unwrap();
    assert_eq!(h.speed_of(AT), 0.0);
}

#[test]
fn the_water_wheel_turns_only_with_water_against_its_paddles() {
    let mut h = placed("mecanique:water_wheel");
    assert_eq!(h.speed_of(AT), 0.0, "au sec");
    // Au bout de l'arbre (la roue est debout), l'eau ne touche pas les aubes.
    h.place(AT + IVec3::Y, "core:water");
    h.machines(MACHINES_NEIGHBOR, &[AT]).unwrap();
    assert_eq!(h.speed_of(AT), 0.0);
    h.place(AT + IVec3::X, "core:water");
    let requests = h.machines(MACHINES_TICK, &[AT]).unwrap();
    assert_eq!(h.speed_of(AT), 12.0);
    assert_eq!(
        requests.schedules,
        vec![(GridPos::world(AT), 10)],
        "la roue regarde l'eau régulièrement"
    );
    h.place(AT + IVec3::X, "core:air");
    h.machines(MACHINES_NEIGHBOR, &[AT]).unwrap();
    assert_eq!(h.speed_of(AT), 0.0);
}

#[test]
fn the_wrench_reverses_the_water_wheel_and_turns_it_without_forgetting() {
    let mut h = placed("mecanique:water_wheel");
    h.place(AT + IVec3::X, "core:water");
    h.machines(MACHINES_TICK, &[AT]).unwrap();
    // Sur un bout de l'arbre : l'autre sens.
    aim_with_wrench(&mut h, Vec3::Y);
    let (taken, _) = h.use_block(AT).unwrap();
    assert!(taken);
    assert_eq!(h.speed_of(AT), -12.0);
    // Sur un côté : la roue se couche sur cet axe et garde son sens.
    aim_with_wrench(&mut h, Vec3::NEG_Z);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:water_wheel[axis=z]");
    assert_eq!(h.speed_of(AT), -12.0);
}

#[test]
fn the_wrench_turns_pieces_that_have_no_behaviour() {
    for key in [
        "mecanique:shaft",
        "mecanique:gear",
        "mecanique:large_gear",
        "mecanique:gearbox",
    ] {
        let mut h = placed(key);
        aim_with_wrench(&mut h, Vec3::NEG_Z);
        // Ces blocs ne prennent pas le clic : le jeu signale l'usage de l'objet.
        h.use_item("mecanique:wrench").unwrap();
        assert_eq!(h.block(AT), format!("{key}[axis=z]"));
        // Déjà sur l'axe visé : le suivant.
        h.use_item("mecanique:wrench").unwrap();
        assert_eq!(h.block(AT), key);
    }
}

#[test]
fn the_wrench_aims_the_crank_and_leaves_other_blocks_alone() {
    let mut h = placed("mecanique:crank");
    aim_with_wrench(&mut h, Vec3::NEG_Z);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:crank[facing=south]");
    assert_eq!(h.speed_of(AT), 0.0, "la clé ne lance pas la manivelle");
    aim_with_wrench(&mut h, Vec3::Y);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:crank[facing=up]");

    h.place(AT, "core:stone");
    h.use_item("mecanique:wrench").unwrap();
    assert_eq!(h.block(AT), "core:stone");
}

#[test]
fn power_disengages_the_clutch_and_flips_the_reverser_on_the_same_axis() {
    for (off, on) in [
        ("mecanique:clutch", "mecanique:clutch_off"),
        ("mecanique:reverser", "mecanique:reverser_on"),
    ] {
        let mut h = placed(&format!("{off}[axis=x]"));
        let lever = AT + IVec3::Y;
        h.place(lever, "core:stone");
        h.set_power(lever, 15);
        h.machines(MACHINES_NEIGHBOR, &[AT]).unwrap();
        assert_eq!(h.block(AT), format!("{on}[axis=x]"));
        h.set_power(lever, 0);
        h.machines(MACHINES_NEIGHBOR, &[AT]).unwrap();
        assert_eq!(h.block(AT), format!("{off}[axis=x]"));
    }
}

#[test]
fn the_pieces_declare_how_they_transmit() {
    let h = Harness::for_mod("mecanique").unwrap();
    let kinetic = |key: &str| {
        h.registry
            .def(h.block_id(key))
            .kinetic
            .clone()
            .unwrap_or_else(|| panic!("{key} sans description"))
    };
    for key in ["mecanique:shaft", "mecanique:gear", "mecanique:large_gear"] {
        assert_eq!(h.registry.def(h.block_id(key)).variants.len(), 3);
        assert!(!kinetic(key).links.is_empty());
    }
    assert!(kinetic("mecanique:clutch_off").links.is_empty());
    // Le script redit ces capacités quand il règle la vitesse d'une source.
    assert_eq!(kinetic("mecanique:crank").capacity, 6.0);
    assert_eq!(kinetic("mecanique:water_wheel").capacity, 24.0);
}

#[test]
fn one_crank_is_just_enough_for_one_press() {
    let h = press();
    let streamer = h.streamer.borrow();
    let entity = streamer.block_entity(AT).unwrap();
    let kinetic = entity.caps.as_ref().unwrap().kinetic.as_ref().unwrap();
    assert_eq!(kinetic.stress_impact, 24.0 * 6.0);
}

#[test]
fn the_press_menu_shows_slots_and_refreshes() {
    let mut h = press();
    let (taken, requests) = h.use_block(AT).unwrap();
    assert!(taken);
    assert!(
        requests
            .actions
            .iter()
            .any(|a| matches!(a, MachineAction::ShowMenu { mod_id, .. } if mod_id == "mecanique"))
    );
    let again = h.ui(AT, UI_REFRESH, 0, 0).unwrap();
    assert!(
        again
            .actions
            .iter()
            .any(|a| matches!(a, MachineAction::ShowMenu { .. }))
    );
}

/// Le minerai de rubis n'a qu'une définition, celle du jeu : des filons dans la roche des pays
/// chauds, comme les autres minerais (aucun mod n'en ajoute partout).
#[test]
fn the_ruby_ore_is_only_defined_by_the_core_game() {
    use engine_voxel::TerrainGenerator;
    let h = Harness::for_mod("mecanique").unwrap();
    let mods = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let dirs: Vec<(String, std::path::PathBuf)> = ["example", "mecanique"]
        .iter()
        .map(|m| (m.to_string(), mods.join(m)))
        .collect();
    let generator = TerrainGenerator::with_mods(7, h.registry.clone(), &dirs).unwrap();
    let ruby = h.block_id("core:ruby_ore");
    let rubies: Vec<_> = generator
        .biomes()
        .ores()
        .iter()
        .filter(|o| o.block == ruby)
        .collect();
    assert_eq!(rubies.len(), 1);
    assert!(rubies[0].v3_only && rubies[0].biomes.is_some());
}

#[test]
fn belts_are_item_conduits_and_the_press_declares_its_ports() {
    let h = Harness::for_mod("mecanique").unwrap();
    let belt = h.registry.def(h.block_id("mecanique:belt"));
    assert_eq!(belt.conduit, Some(engine_voxel::NetworkKind::Items));
    assert_eq!(belt.channel.as_deref(), Some("mecanique:belt"));
    let ports = h
        .registry
        .def(h.block_id("mecanique:press"))
        .ports
        .clone()
        .unwrap();
    assert_eq!((ports.inputs, ports.outputs), (vec![0], vec![1]));
    // Seuls les objets que ses recettes consomment entrent : le type de recette est le sien.
    assert_eq!(ports.accepts.as_deref(), Some("mecanique:press"));
}
