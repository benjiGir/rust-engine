//! Les tests de Mécanique, sans fenêtre : le vrai script dans un petit monde.
//! Lancer : `cargo xtask test-mod mecanique`.

use engine_mods::ItemMove;
use engine_mods::menu::{UI_BUTTON, UI_SLIDER};
use engine_mods::player::PlayerSnapshot;
use engine_mods::testing::{
    Harness, MACHINES_LOADED, MACHINES_NEIGHBOR, MACHINES_PLACED, MACHINES_TICK,
};
use engine_voxel::{BlockAccess, GridPos, MachineAction};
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
    aim_at(h, AT, from);
}

/// Le même regard, sur le bloc en `pos`.
fn aim_at(h: &mut Harness, pos: IVec3, from: Vec3) {
    // Un peu à côté du centre exact, où passent les arêtes de certaines boîtes.
    let centre = pos.as_vec3() + Vec3::splat(0.52);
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
fn the_slopes_are_belts_that_machines_serve_too() {
    let h = Harness::for_mod("mecanique").unwrap();
    for (key, slope) in [
        ("mecanique:belt_up", engine_voxel::BeltSlope::Up),
        ("mecanique:belt_down", engine_voxel::BeltSlope::Down),
    ] {
        let def = h.registry.def(h.block_id(key));
        assert_eq!(def.belt.as_ref().map(|b| b.slope), Some(slope));
        assert!(def.is_carrier() && !def.placeable);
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
fn the_menu_sets_the_speed_of_a_regulator_and_the_wrench_keeps_it() {
    let mut h = placed("mecanique:speed_controller");
    let (taken, _) = h.use_block(AT).unwrap();
    assert!(taken, "un clic ouvre le menu");
    let slider = |value: f32| value.to_bits() as i32;
    h.ui(AT, UI_SLIDER, 3, slider(47.6)).unwrap();
    assert_eq!(h.speed_of(AT), 48.0);
    // Le quatrième réglage tout prêt : 64 tr/min.
    h.ui(AT, UI_BUTTON, 103, 0).unwrap();
    assert_eq!(h.speed_of(AT), 64.0);
    aim_with_wrench(&mut h, Vec3::X);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:speed_controller[facing=east]");
    assert_eq!(h.speed_of(AT), 64.0);
}

#[test]
fn a_signal_runs_the_programmer_through_its_steps() {
    let mut h = placed("mecanique:programmer");
    let lever = AT + IVec3::Y;
    h.place(lever, "core:stone");
    h.set_power(lever, 15);
    h.machines(MACHINES_NEIGHBOR, &[AT]).unwrap();
    assert_eq!(h.block(AT), "mecanique:programmer_forward");
    // Le programme d'origine : quatre cases, une pause, quatre cases en arrière. À 32 tr/min,
    // une case par seconde.
    let mut seen = vec![h.block(AT)];
    for _ in 0..240 {
        h.set_speed(AT, 32.0);
        h.machines(MACHINES_TICK, &[AT]).unwrap();
        if seen.last() != Some(&h.block(AT)) {
            seen.push(h.block(AT));
        }
    }
    assert_eq!(
        seen,
        [
            "mecanique:programmer_forward",
            "mecanique:programmer",
            "mecanique:programmer_backward",
            "mecanique:programmer",
        ]
    );
    // Le signal toujours là ne le relance pas ; un nouveau signal, si.
    h.machines(MACHINES_NEIGHBOR, &[AT]).unwrap();
    assert_eq!(h.block(AT), "mecanique:programmer");
    for power in [0, 15] {
        h.set_power(lever, power);
        h.machines(MACHINES_NEIGHBOR, &[AT]).unwrap();
    }
    assert_eq!(h.block(AT), "mecanique:programmer_forward");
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
fn the_wheels_keep_their_distinct_diameters_on_every_axis() {
    let h = Harness::for_mod("mecanique").unwrap();
    for (suffix, axis) in [("", 1), ("[axis=x]", 0), ("[axis=z]", 2)] {
        let diameters = ["gear", "large_gear", "water_wheel"].map(|name| {
            let id = h.block_id(&format!("mecanique:{name}{suffix}"));
            let def = h.registry.def(id);
            let model = engine_voxel::spin_shape(def, 0).unwrap();
            let radius = model.vertices.iter().fold(0.0f32, |radius, v| {
                let mut radial = v.position;
                radial[axis] = 0.;
                radius.max(radial.length())
            });
            radius * 2.
        });
        let [small, large, water] = diameters;
        assert!(small < 1.2 && large > 1.9 && large < 2.05);
        assert!((2.95..=3.0).contains(&water), "{diameters:?} {suffix}");
    }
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
fn the_fan_has_six_winds_and_the_crusher_doubles_the_ore() {
    let h = Harness::for_mod("mecanique").unwrap();
    let def = |key: &str| h.registry.def(h.block_id(key));
    let blower = def("mecanique:fan").blower.as_ref().unwrap();
    let recipes: Vec<_> = blower.winds.iter().map(|w| w.recipes.as_deref()).collect();
    // L'eau lave, la lave prend les recettes du four, la chaleur fume, la neige gèle, le sable
    // ponce et un échantillon teint.
    assert_eq!(
        recipes,
        [
            Some("mecanique:wash"),
            None,
            Some("mecanique:smoke"),
            Some("mecanique:freeze"),
            Some("mecanique:sand"),
            Some("mecanique:dye"),
        ]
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

/// Fait tourner la pièce en `pos` à cette vitesse, comme le ferait son réseau.
fn spin(h: &mut Harness, pos: IVec3, speed: f32) {
    let mut streamer = h.streamer.borrow_mut();
    let entity = streamer.ensure_block_entity(pos).unwrap();
    entity.caps_mut().kinetic = Some(engine_voxel::Kinetic {
        speed,
        stress_capacity: 0.0,
        stress_impact: 0.0,
        sides: engine_voxel::Sides::ALL,
    });
}

/// Les demandes de `count` coups de la machine `AT`.
fn work(h: &mut Harness, count: u32) -> Vec<MachineAction> {
    (0..count)
        .flat_map(|_| h.machines(MACHINES_TICK, &[AT]).unwrap().actions)
        .collect()
}

fn mined(actions: &[MachineAction]) -> Vec<(IVec3, IVec3)> {
    actions
        .iter()
        .filter_map(|a| match a {
            MachineAction::MineBlock { pos, drops_at, .. } => Some((*pos, *drops_at)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_drill_takes_one_second_per_stone_and_drops_behind() {
    // Sans état, la foreuse regarde le nord (−Z).
    let mut h = placed("mecanique:drill");
    let (front, back) = (AT + IVec3::NEG_Z, AT + IVec3::Z);
    h.place(front, "core:stone");
    assert!(work(&mut h, 10).is_empty(), "à l'arrêt");
    spin(&mut h, AT, -24.0);
    // 1,5 de dureté × 320 = 480, à 24 tr/min × 4 ticks par coup : au cinquième coup.
    assert!(work(&mut h, 4).is_empty());
    assert_eq!(mined(&work(&mut h, 1)), [(front, back)]);
    // Le socle ne cède pas.
    h.place(front, "core:bedrock");
    assert!(work(&mut h, 40).is_empty());
    let requests = h.machines(MACHINES_TICK, &[AT]).unwrap();
    assert_eq!(requests.schedules, vec![(GridPos::world(AT), 4)]);
}

#[test]
fn a_drill_facing_down_digs_its_shaft_to_the_bottom() {
    let mut h = placed("mecanique:drill[facing=down]");
    spin(&mut h, AT, 96.0);
    for y in 1..=130 {
        h.place(AT - IVec3::Y * y, "core:air");
    }
    h.place(AT - IVec3::Y * 7, "core:stone");
    let found = mined(&work(&mut h, 3));
    // Le butin sort par l'arrière : au-dessus.
    assert_eq!(found.first(), Some(&(AT - IVec3::Y * 7, AT + IVec3::Y)));
    h.place(AT - IVec3::Y * 7, "core:air");
    h.place(AT - IVec3::Y * 129, "core:stone");
    assert!(work(&mut h, 10).is_empty(), "trop profond");
}

#[test]
fn the_tree_saw_fells_the_whole_tree_and_nothing_below() {
    let mut h = placed("mecanique:tree_saw");
    let foot = AT + IVec3::NEG_Z;
    let trunk = [foot, foot + IVec3::Y, foot + IVec3::new(1, 2, 0)];
    for log in trunk {
        h.place(log, "core:oak_log");
    }
    h.place(foot - IVec3::Y, "core:oak_log");
    h.place(foot + IVec3::new(0, 3, 0), "core:oak_leaves");
    spin(&mut h, AT, 24.0);
    // Trois troncs de dureté 2 : 720 de travail, soit huit coups.
    assert!(work(&mut h, 7).is_empty());
    let mut cut: Vec<IVec3> = mined(&work(&mut h, 1)).iter().map(|m| m.0).collect();
    cut.sort_by_key(|p| p.to_array());
    let mut expected = trunk.to_vec();
    expected.sort_by_key(|p| p.to_array());
    assert_eq!(cut, expected);
    h.place(foot, "core:stone");
    assert!(work(&mut h, 40).is_empty(), "la pierre n'est pas un arbre");
}

#[test]
fn the_harvester_cuts_the_first_ripe_crop_within_four_blocks() {
    let mut h = placed("mecanique:harvester");
    let at = |n: i32| AT + IVec3::NEG_Z * n;
    h.place(at(1), "core:wheat_1");
    h.place(at(3), "core:wheat_3");
    h.place(at(5), "core:wheat_3");
    spin(&mut h, AT, 24.0);
    let harvested: Vec<(IVec3, IVec3)> = work(&mut h, 2)
        .into_iter()
        .filter_map(|a| match a {
            MachineAction::Harvest { pos, drops_at, .. } => Some((pos, drops_at)),
            _ => None,
        })
        .collect();
    assert_eq!(harvested, [(at(3), AT + IVec3::Z)]);
}

#[test]
fn the_wrench_aims_the_gathering_machines() {
    let mut h = placed("mecanique:drill");
    aim_with_wrench(&mut h, Vec3::NEG_Y);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:drill[facing=down]");
    let mut h = placed("mecanique:harvester");
    // Sur le dessus, un quart de tour : la faucheuse reste à plat.
    aim_with_wrench(&mut h, Vec3::Y);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:harvester[facing=east]");
}

fn used_by(actions: &[MachineAction]) -> Vec<(usize, IVec3, IVec3)> {
    actions
        .iter()
        .filter_map(|a| match a {
            MachineAction::UseFrom {
                slot, pos, look, ..
            } => Some((*slot, *pos, *look)),
            _ => None,
        })
        .collect()
}

#[test]
fn the_hand_plants_what_it_holds_once_the_place_is_free() {
    let mut h = placed("mecanique:hand");
    let front = AT + IVec3::NEG_Z;
    h.place(front, "core:stone");
    h.place(front - IVec3::Y, "core:dirt");
    h.put(AT, 0, "core:oak_sapling", 3);
    spin(&mut h, AT, 24.0);
    assert!(work(&mut h, 10).is_empty(), "la case est prise");
    h.place(front, "core:air");
    assert_eq!(used_by(&work(&mut h, 1)), [(0, front, IVec3::NEG_Z)]);
}

#[test]
fn the_hand_takes_a_players_time_to_break_with_a_tool() {
    let mut h = placed("mecanique:hand");
    let front = AT + IVec3::NEG_Z;
    h.place(front, "core:stone");
    h.put(AT, 0, "core:iron_pickaxe", 1);
    spin(&mut h, AT, 24.0);
    // La pierre à la pioche en fer : moins d'une demi-seconde, donc le geste le plus court (240,
    // soit trois coups).
    assert!(used_by(&work(&mut h, 2)).is_empty());
    assert_eq!(used_by(&work(&mut h, 1)), [(0, front, IVec3::NEG_Z)]);
    // Le socle ne cède à rien : la main attend.
    h.place(front, "core:bedrock");
    assert!(used_by(&work(&mut h, 40)).is_empty());
}

#[test]
fn a_click_hands_over_one_item_and_an_empty_hand_takes_all_back() {
    let mut h = placed("mecanique:hand");
    let sapling = h.item_id("core:oak_sapling");
    let holding = |held| PlayerSnapshot {
        held,
        ..PlayerSnapshot::default()
    };
    h.set_player(holding(Some(sapling)));
    h.use_block(AT).unwrap();
    let (taken, requests) = h.use_block(AT).unwrap();
    assert!(taken);
    assert_eq!(requests.actions, [MachineAction::ConsumeHeld { count: 1 }]);
    h.set_player(holding(None));
    let (_, requests) = h.use_block(AT).unwrap();
    // La pile entière passe au joueur.
    assert_eq!(
        requests.actions,
        [MachineAction::ExchangeHeld { pos: AT, slot: 0 }]
    );
    // Un outil entre en entier, avec son usure.
    h.set_player(holding(Some(h.item_id("core:iron_pickaxe"))));
    let (taken, requests) = h.use_block(AT).unwrap();
    assert!(taken);
    assert_eq!(
        requests.actions,
        [MachineAction::ExchangeHeld { pos: AT, slot: 0 }]
    );
    // Au rechargement, la main garde ce qu'elle tient.
    h.put(AT, 0, "core:stone", 5);
    h.machines(MACHINES_LOADED, &[AT]).unwrap();
    let (_, requests) = h.use_block(AT).unwrap();
    assert_eq!(requests.actions.len(), 1);
}

#[test]
fn the_driven_pump_is_the_core_pump_with_a_shaft() {
    let h = Harness::for_mod("mecanique").unwrap();
    let pump = h.registry.def(h.block_id("mecanique:pump"));
    assert_eq!(pump.behavior.as_deref(), Some("core:pump"));
    assert_eq!(pump.kinetic.as_ref().map(|k| k.impact), Some(3.0));
}

#[test]
fn the_steam_engine_is_a_strong_boiler_that_the_wrench_reverses() {
    let mut h = placed("mecanique:steam_engine");
    let engine = h.registry.def(h.block_id("mecanique:steam_engine"));
    let boiler = engine.boiler.as_ref().unwrap();
    assert_eq!((boiler.speed, boiler.water), (48.0, 50));
    // 48 tr/min × 128 : l'offre du plan.
    assert_eq!(engine.kinetic.as_ref().unwrap().capacity, 128.0);
    aim_with_wrench(&mut h, Vec3::Y);
    h.use_block(AT).unwrap();
    let data = |h: &Harness| h.streamer.borrow().block_entity(AT).map(|e| e.data.clone());
    assert_eq!(data(&h), Some(vec![1]));
    // Sur un côté, elle se couche et garde son sens.
    aim_with_wrench(&mut h, Vec3::NEG_Z);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:steam_engine[axis=z]");
    assert_eq!(data(&h), Some(vec![1]));
}

/// Le joueur tient `item` et regarde le dessus du bloc `at`.
fn look_down_at(h: &mut Harness, at: IVec3, item: &str) {
    let held = Some(h.item_id(item));
    h.set_player(PlayerSnapshot {
        eye: at.as_vec3() + Vec3::new(0.52, 3.0, 0.52),
        look: Vec3::NEG_Y,
        held,
        ..PlayerSnapshot::default()
    });
}

#[test]
fn two_clicks_with_a_peg_pin_the_box_between_them() {
    let mut h = placed("mecanique:gearbox");
    let far = AT + IVec3::new(2, 0, 0);
    h.place(far, "core:stone");
    let boxes = |actions: Vec<MachineAction>| -> Vec<(IVec3, IVec3)> {
        actions
            .into_iter()
            .filter_map(|action| match action {
                MachineAction::PegBox { a, b } => Some((a, b)),
                _ => None,
            })
            .collect()
    };
    look_down_at(&mut h, AT, "mecanique:peg");
    assert!(boxes(h.use_item("mecanique:peg").unwrap().actions).is_empty());
    look_down_at(&mut h, far, "mecanique:peg");
    assert_eq!(
        boxes(h.use_item("mecanique:peg").unwrap().actions),
        [(AT, far)]
    );
    // Deux fois le même bloc : le choix est annulé.
    assert!(boxes(h.use_item("mecanique:peg").unwrap().actions).is_empty());
    assert!(boxes(h.use_item("mecanique:peg").unwrap().actions).is_empty());
}

#[test]
fn the_wrench_aims_a_piston_only_while_it_is_retracted() {
    let mut h = placed("mecanique:piston");
    aim_with_wrench(&mut h, Vec3::X);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:piston[facing=east]");
    h.place(AT + IVec3::X, "mecanique:piston_head[facing=east]");
    aim_with_wrench(&mut h, Vec3::Y);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:piston[facing=east]");
}

#[test]
fn the_wrench_switches_a_pivot_into_a_hinge_and_back() {
    let mut h = placed("mecanique:bearing");
    aim_with_wrench(&mut h, Vec3::NEG_Z);
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:hinge");
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:bearing");
    // L'orientation reste celle de la pose.
    h.place(AT, "mecanique:hinge_open[facing=up]");
    h.use_block(AT).unwrap();
    assert_eq!(h.block(AT), "mecanique:bearing[facing=up]");
}

#[test]
fn the_wrench_reverses_a_windmill() {
    let mut h = placed("mecanique:windmill[facing=east]");
    aim_with_wrench(&mut h, Vec3::NEG_Z);
    let data = |h: &Harness| h.streamer.borrow().block_entity(AT).map(|e| e.data.clone());
    h.use_block(AT).unwrap();
    assert_eq!(data(&h), Some(vec![1]));
    h.use_block(AT).unwrap();
    assert_eq!(data(&h), Some(vec![0]));
    assert_eq!(h.block(AT), "mecanique:windmill[facing=east]");
}

#[test]
fn the_wrench_teaches_the_arm_where_to_take_and_where_to_put() {
    let mut h = placed("mecanique:arm");
    let (source, target) = (AT + IVec3::X * 3, AT + IVec3::Z * 2);
    h.place(source, "core:chest");
    h.place(target, "core:chest");
    spin(&mut h, AT, 16.0);
    let trip = |h: &mut Harness| {
        h.set_speed(AT, 16.0);
        h.machines(MACHINES_TICK, &[AT]).unwrap()
    };
    assert!(trip(&mut h).moves.is_empty(), "pas encore réglé");
    // Un coup sur le bras, un sur la source, deux sur la destination, un sur le bras.
    aim_with_wrench(&mut h, Vec3::Y);
    assert!(h.use_block(AT).unwrap().0);
    for (pos, clicks) in [(source, 1), (target, 2)] {
        aim_at(&mut h, pos, Vec3::Y);
        for _ in 0..clicks {
            h.use_item("mecanique:wrench").unwrap();
        }
    }
    aim_with_wrench(&mut h, Vec3::Y);
    h.use_block(AT).unwrap();
    let requests = trip(&mut h);
    assert_eq!(
        requests.moves,
        [ItemMove {
            from: vec![GridPos::world(source)],
            to: vec![GridPos::world(target)],
            max: 8,
        }]
    );
    assert_eq!(requests.schedules, [(GridPos::world(AT), 20)]);
    // Sans rotation, il attend.
    h.set_speed(AT, 0.0);
    assert!(h.machines(MACHINES_TICK, &[AT]).unwrap().moves.is_empty());
}
