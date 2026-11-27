//! Les tests de Mécanique, sans fenêtre : le vrai script dans un petit monde.
//! Lancer : `cargo xtask test-mod mecanique`.

use engine_mods::player::PlayerSnapshot;
use engine_mods::testing::{
    Harness, MACHINES_LOADED, MACHINES_NEIGHBOR, MACHINES_PLACED, MACHINES_TICK,
};
use engine_voxel::GridPos;
use glam::{IVec3, Vec3};

const AT: IVec3 = IVec3::new(0, 100, 0);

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
fn the_wrench_slopes_an_empty_belt_up_then_down_then_flat() {
    let mut h = placed("mecanique:belt[facing=east]");
    aim_with_wrench(&mut h, Vec3::Y);
    for expected in ["belt_up", "belt_down", "belt"] {
        h.use_item("mecanique:wrench").unwrap();
        assert_eq!(h.block(AT), format!("mecanique:{expected}[facing=east]"));
    }
    // Chargée, elle garde sa forme et sa pile.
    h.put(AT, 0, "core:coal", 3);
    h.use_item("mecanique:wrench").unwrap();
    assert_eq!(h.block(AT), "mecanique:belt[facing=east]");
    assert_eq!(h.slot_of(AT, 0), Some(("core:coal".to_string(), 3)));
}

#[test]
fn the_slopes_are_belts_that_machines_leave_alone() {
    let h = Harness::for_mod("mecanique").unwrap();
    for (key, slope) in [
        ("mecanique:belt_up", engine_voxel::BeltSlope::Up),
        ("mecanique:belt_down", engine_voxel::BeltSlope::Down),
    ] {
        let def = h.registry.def(h.block_id(key));
        assert_eq!(def.belt.as_ref().map(|b| b.slope), Some(slope));
        assert!(def.is_carrier() && !def.is_work_surface() && !def.placeable);
        assert_eq!(def.variants.len(), 4);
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

/// Une manivelle fournit exactement ce que demande une presse à sa vitesse.
#[test]
fn one_crank_is_just_enough_for_one_press() {
    let h = Harness::for_mod("mecanique").unwrap();
    let kinetic = |key: &str| h.registry.def(h.block_id(key)).kinetic.clone().unwrap();
    let crank = kinetic("mecanique:crank").capacity;
    assert_eq!(kinetic("mecanique:press").impact, crank);
}

#[test]
fn the_press_is_a_data_machine_with_its_recipes() {
    let h = Harness::for_mod("mecanique").unwrap();
    let press = h.registry.def(h.block_id("mecanique:press"));
    assert_eq!(press.behavior.as_deref(), Some(engine_voxel::PROCESSOR));
    let processor = press.processor.as_ref().unwrap();
    assert_eq!(processor.recipes.as_deref(), Some("mecanique:press"));
    assert_eq!((processor.inputs, processor.outputs), (1, 1));
    // L'arbre la traverse : les deux bouts tournent ensemble.
    assert_eq!(
        press.kinetic.as_ref().unwrap().links,
        [engine_voxel::KineticLink::ShaftOn(vec![
            engine_voxel::Face::PosX,
            engine_voxel::Face::NegX
        ])]
    );
}

#[test]
fn tubes_are_item_conduits_and_the_press_declares_its_ports() {
    let h = Harness::for_mod("mecanique").unwrap();
    let tube = h.registry.def(h.block_id("mecanique:tube"));
    assert_eq!(tube.conduit, Some(engine_voxel::NetworkKind::Items));
    assert_eq!(tube.channel.as_deref(), Some("mecanique:tube"));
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

#[test]
fn belts_are_native_segments_that_pass_the_rotation_on_all_sides() {
    let h = Harness::for_mod("mecanique").unwrap();
    let belt = h.registry.def(h.block_id("mecanique:belt"));
    assert_eq!(belt.behavior.as_deref(), Some("core:belt"));
    assert_eq!(belt.conduit, None);
    assert_eq!(belt.variants.len(), 4);
    let kinetic = belt.kinetic.as_ref().unwrap();
    // Une roue à eau entraîne une centaine de segments.
    assert_eq!(kinetic.impact, 0.25);
    assert!(matches!(
        &kinetic.links[..],
        [engine_voxel::KineticLink::ShaftOn(faces)] if faces.len() == 4
    ));
}

#[test]
fn funnels_and_chutes_are_native_movers() {
    let h = Harness::for_mod("mecanique").unwrap();
    let def = |key: &str| h.registry.def(h.block_id(key));
    let funnel = def("mecanique:funnel");
    assert_eq!(funnel.behavior.as_deref(), Some(engine_voxel::FUNNEL));
    assert_eq!(funnel.variants.len(), 4);
    // Aucun tube n'entre dans une trémie ; une goulotte garde une pile en passage.
    let ports = funnel.ports.clone().unwrap();
    assert!(ports.inputs.is_empty() && ports.outputs.is_empty());
    let chute = def("mecanique:chute");
    assert_eq!(chute.behavior.as_deref(), Some(engine_voxel::CHUTE));
    assert_eq!(chute.ports.clone().unwrap().inputs, vec![0]);
}

#[test]
fn the_press_works_over_the_depot_and_the_belts() {
    let h = Harness::for_mod("mecanique").unwrap();
    let def = |key: &str| h.registry.def(h.block_id(key));
    assert!(def("mecanique:depot").is_carrier() && def("mecanique:belt").is_carrier());
    let press = def("mecanique:press").processor.as_ref().unwrap();
    assert!(press.on_carrier);
    let ports = def("mecanique:depot").ports.clone().unwrap();
    assert_eq!((ports.inputs, ports.outputs), (vec![0], vec![0]));
}

#[test]
fn the_fan_has_three_winds_and_the_crusher_doubles_the_ore() {
    let h = Harness::for_mod("mecanique").unwrap();
    let def = |key: &str| h.registry.def(h.block_id(key));
    let blower = def("mecanique:fan").blower.as_ref().unwrap();
    let recipes: Vec<_> = blower.winds.iter().map(|w| w.recipes.as_deref()).collect();
    // L'eau lave, la lave prend les recettes du four, la chaleur fume.
    assert_eq!(
        recipes,
        [Some("mecanique:wash"), None, Some("mecanique:smoke")]
    );
    let crusher = def("mecanique:crusher").processor.as_ref().unwrap();
    assert_eq!(crusher.recipes.as_deref(), Some("mecanique:crush"));
    // Les limailles se fondent aussi au four.
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("..");
    let assets = dir.join("../../assets");
    let mods = [("mecanique".to_string(), dir)];
    let items = engine_voxel::ItemRegistry::load_mods(&h.registry, &assets, &mods).unwrap();
    let mut smelting = engine_voxel::Smelting::default();
    smelting
        .add_source(
            "mecanique",
            include_str!("../../smelting.ron"),
            "smelting.ron",
            &items,
        )
        .unwrap();
    let grit = items.id("mecanique:iron_grit").unwrap();
    assert!(smelting.recipe(grit).is_some());
}

#[test]
fn the_transforming_machines_are_declared_in_data() {
    let h = Harness::for_mod("mecanique").unwrap();
    let def = |key: &str| h.registry.def(h.block_id(key));
    for (block, kind) in [
        ("mecanique:millstone", "mecanique:mill"),
        ("mecanique:saw", "mecanique:saw"),
    ] {
        let processor = def(block).processor.as_ref().unwrap();
        assert_eq!(processor.recipes.as_deref(), Some(kind));
    }
    // La cuve n'a pas de recettes à elle : le malaxeur posé dessus les lui donne.
    assert_eq!(
        def("mecanique:basin").processor.as_ref().unwrap().recipes,
        None
    );
    let mixer = def("mecanique:mixer").head.as_ref().unwrap();
    assert_eq!(mixer.recipes, "mecanique:mix");
    // Le foyer allumé chauffe, dans la même orientation que l'éteint.
    for facing in ["", "[facing=east]", "[facing=south]", "[facing=west]"] {
        let off = def(&format!("mecanique:hearth{facing}"));
        let lit = def(&format!("mecanique:hearth_lit{facing}"));
        assert_eq!((off.heat, lit.heat), (0, 1));
        assert!(off.burner.is_some() && lit.burner.is_some());
    }
}
