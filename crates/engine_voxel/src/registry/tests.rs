//! Les tests du registre des blocs.

use std::path::PathBuf;

use super::*;

#[test]
fn oriented_rotation_matches_the_transformed_model() {
    for state in [
        StateKind::Facing4,
        StateKind::Facing6,
        StateKind::Axis,
        StateKind::Half,
    ] {
        let mut registry = BlockRegistry::empty();
        registry
            .add_source(
                "test",
                &format!(
                    r#"[(
            id: "test:rotor", name: "Rotor", color: (1.0, 1.0, 1.0),
            boxes: [(from: (6, 0, 6), to: (10, 16, 10))], states: [{state:?}],
            rotation: (axis: Y, speed: 1.5),
        )]"#
                ),
                "test",
            )
            .unwrap();
        let rotor = registry.id("test:rotor").unwrap();
        for value in 0..state.values().len() {
            let variant = registry.variant(rotor, &[value as u8]);
            let rotation = registry.def(variant).rotation.as_ref().unwrap();
            let point = Vec3::new(0.2, 0.3, 0.4);
            let expected = state.apply(value as u8, glam::Quat::from_rotation_y(0.75) * point);
            let actual = glam::Quat::from_axis_angle(rotation.axis.vector(), rotation.speed * 0.5)
                * state.apply(value as u8, point);
            assert!(actual.distance(expected) < 1e-5, "{state:?} / {value}");
        }
    }
}

#[test]
fn invalid_rotations_are_rejected() {
    for fields in [
        "rotation: (axis: Y, speed: 1.0)",
        "boxes: [(from: (0, 0, 0), to: (16, 16, 16))], rotation: (axis: Y, speed: 16.0)",
        "boxes: [(from: (0, 0, 0), to: (16, 16, 16))], rotation: (axis: X, speed: 1.0, boxes: [1])",
        "boxes: [(from: (0, 0, 0), to: (16, 16, 16))], sway: true, rotation: (axis: Z, speed: 1.0)",
    ] {
        let mut registry = BlockRegistry::empty();
        assert!(
            registry
                .add_source(
                    "test",
                    &format!(
                        r#"[(id: "test:bad", name: "Bad", color: (1.0, 1.0, 1.0), {fields})]"#
                    ),
                    "test"
                )
                .is_err()
        );
    }
}

/// La racine du dépôt, où sont `assets/` et `mods/`.
fn repo() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Un dossier temporaire neuf, propre à ce test.
fn temp_dir(name: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("voxel-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn write(path: PathBuf, content: &str) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, content).unwrap();
}

#[test]
fn builtin_has_the_core_blocks() {
    let registry = BlockRegistry::builtin();
    assert_eq!(registry.id("core:air"), Some(BlockId::AIR));
    let stone = registry.id("core:stone").unwrap();
    assert_eq!(registry.def(stone).name, "Pierre");
    assert!(registry.is_solid(stone) && !registry.is_transparent(stone));
    assert!(!registry.is_solid(BlockId::AIR) && registry.is_transparent(BlockId::AIR));
    assert_eq!(
        registry.placeable().count(),
        227,
        "quatre portes constructibles, les moitiés hautes et états ouverts restent internes ; huit minerais v3 ; l'établi de taille (la case de formes ne se pose pas) ; le cerisier et les pétales roses ; la grande herbe, le tournesol, la tulipe et l'ail des ours ; quatre teintes d'érable d'automne (les cultures, les buissons et les têtes des plantes hautes ne se posent pas seuls) ; le tapis et le bloc de mousse ; le tonnelet de poudre (inerte) et le coffre à déclencheur ; le mélèze et le pin ; le saule, ses rameaux, le bambou et le roseau ; le palmier, le baobab et l'herbe dorée ; la craie et le calcaire, bruts et en briques ; le basalte et ses briques ; le sel, le granit, ses briques et le bois pétrifié ; le jacaranda, le palétuvier, les pétales violets, les racines et la vase ; le tapis et la touffe de lichen ; le grès rose, ses briques, l’ardoise bleue et ses tuiles ; l'ancre"
    );
    let water = registry.id("core:water").unwrap();
    assert!(registry.def(water).liquid && registry.is_translucent(water));
    assert!(!registry.is_solid(water));
    let torch = registry.id("core:torch").unwrap();
    assert_eq!(registry.light_emission(torch), 14);
    assert_eq!(registry.light_opacity(stone), 15);
    assert_eq!(
        registry.light_opacity(registry.id("core:glass").unwrap()),
        0
    );
}

#[test]
fn loads_core_then_mods() {
    let registry = BlockRegistry::load(&repo().join("assets"), Some(&repo().join("mods"))).unwrap();
    let ruby = registry
        .id("example:ruby_slab")
        .expect("le bloc du mod est chargé");
    // Les variantes directionnelles ajoutées aux machines passent après les mods.
    // Les blocs et variantes déjà enregistrés conservent ainsi leur numéro.
    let builtin = BlockRegistry::builtin();
    let first_new = builtin.id("core:workbench[facing=east]").unwrap();
    assert!(ruby.0 >= first_new.0);
    for (id, def) in builtin.iter().take(first_new.0 as usize) {
        assert_eq!(registry.id(&def.key), Some(id));
    }
    assert!(registry.id("core:workbench[facing=east]").unwrap().0 > ruby.0);
    assert!(registry.def(ruby).placeable);
    assert!(registry.placeable().any(|id| id == ruby));
}

#[test]
fn same_files_give_the_same_ids() {
    let load = || BlockRegistry::load(&repo().join("assets"), Some(&repo().join("mods"))).unwrap();
    let (a, b) = (load(), load());
    let keys = |r: &BlockRegistry| {
        r.iter()
            .map(|(id, d)| (id, d.key.clone()))
            .collect::<Vec<_>>()
    };
    assert_eq!(keys(&a), keys(&b));
}

#[test]
fn mods_load_in_alphabetical_order() {
    let root = temp_dir("order");
    write(root.join("assets/core/blocks.ron"), "[]");
    write(
        root.join("mods/zeta/blocks.ron"),
        r#"[(id: "zeta:z", name: "Z", color: (1.0, 1.0, 1.0))]"#,
    );
    write(
        root.join("mods/alpha/blocks.ron"),
        r#"[(id: "alpha:a", name: "A", color: (1.0, 1.0, 1.0))]"#,
    );
    let registry = BlockRegistry::load(&root.join("assets"), Some(&root.join("mods"))).unwrap();
    assert_eq!(registry.id("alpha:a"), Some(BlockId(1)));
    assert_eq!(registry.id("zeta:z"), Some(BlockId(2)));
}

#[test]
fn duplicate_ids_are_refused() {
    let mut registry = BlockRegistry::builtin().as_ref().clone();
    let err = registry
        .add_source(
            CORE_NAMESPACE,
            r#"[(id: "core:stone", name: "Autre", color: (0.0, 0.0, 0.0))]"#,
            "doublon.ron",
        )
        .unwrap_err();
    let message = format!("{err:#}");
    assert!(
        message.contains("core:stone") && message.contains("doublon.ron"),
        "{message}"
    );
}

#[test]
fn wrong_namespace_and_bad_names_are_refused() {
    let mut registry = BlockRegistry::empty();
    let entry = |key: &str| format!(r#"[(id: "{key}", name: "X", color: (0.0, 0.0, 0.0))]"#);
    assert!(
        registry
            .add_source("mymod", &entry("core:hack"), "m")
            .is_err()
    );
    assert!(registry.add_source("mymod", &entry("ruby"), "m").is_err());
    assert!(
        registry
            .add_source("mymod", &entry("mymod:Ruby"), "m")
            .is_err()
    );
    assert!(
        registry
            .add_source("mymod", &entry("mymod:ruby_2"), "m")
            .is_ok()
    );
}

#[test]
fn textures_per_face_and_for_all_faces() {
    let mut registry = BlockRegistry::empty();
    let source = r#"[
        (id: "test:grass", name: "G", color: (0.0, 1.0, 0.0),
         textures: (top: "grass_top", side: "grass_side", bottom: "dirt"),
         sounds: (step: "step_soft", break: "core:break_soft")),
        (id: "test:dirt", name: "D", color: (0.5, 0.3, 0.1), texture: "dirt"),
        (id: "test:plain", name: "P", color: (1.0, 1.0, 1.0)),
    ]"#;
    registry.add_source("test", source, "t").unwrap();
    let grass = registry.def(registry.id("test:grass").unwrap());
    let dirt = registry.def(registry.id("test:dirt").unwrap());
    let plain = registry.def(registry.id("test:plain").unwrap());
    assert_eq!(
        registry.textures(),
        ["test:grass_top", "test:grass_side", "test:dirt"]
    );
    assert_eq!(grass.face_textures, [1, 2, 3]);
    // La même texture garde la même couche.
    assert_eq!(dirt.face_textures, [3, 3, 3]);
    assert_eq!(plain.face_textures, [0, 0, 0]);
    assert_eq!(grass.sounds.step.as_deref(), Some("test:step_soft"));
    assert_eq!(grass.sounds.break_.as_deref(), Some("core:break_soft"));
    assert_eq!(grass.sounds.place, None);
}

#[test]
fn texture_and_textures_together_are_refused() {
    let mut registry = BlockRegistry::empty();
    let source = r#"[(id: "test:x", name: "X", color: (0.0, 0.0, 0.0), texture: "a",
        textures: (top: "a", side: "a", bottom: "a"))]"#;
    assert!(registry.add_source("test", source, "t").is_err());
}

#[test]
fn asset_paths_follow_the_namespace() {
    let registry = BlockRegistry::load(&repo().join("assets"), Some(&repo().join("mods"))).unwrap();
    let path = registry
        .asset_path("example:ruby", "textures", "png")
        .unwrap();
    assert!(path.ends_with("mods/example/textures/ruby.png"));
    assert!(path.exists(), "{}", path.display());
    let sound = registry
        .asset_path("core:step_soft", "sounds", "wav")
        .unwrap();
    assert!(sound.exists(), "{}", sound.display());
    // Chaque texture déclarée par core et le mod existe sur le disque.
    for key in registry.textures() {
        let path = registry.asset_path(key, "textures", "png").unwrap();
        assert!(path.exists(), "texture manquante : {}", path.display());
    }
}

#[test]
fn mod_named_core_is_refused() {
    let root = temp_dir("core-mod");
    write(root.join("assets/core/blocks.ron"), "[]");
    write(root.join("mods/core/blocks.ron"), "[]");
    assert!(BlockRegistry::load(&root.join("assets"), Some(&root.join("mods"))).is_err());
}

#[test]
fn new_machine_facings_leave_existing_core_and_mod_ids_in_place() {
    let root = temp_dir("directional-machines");
    write(
        root.join("mods/check/blocks.ron"),
        r#"[(id: "check:marker", name: "M", color: (0.0, 0.0, 0.0))]"#,
    );
    let core = root.join("assets/core/blocks.ron");
    let front = r#"(id: "core:machine", name: "M", color: (0.0, 0.0, 0.0),
        boxes: [(from: (1, 1, 1), to: (15, 12, 15))],
        textures: (top: "top", side: "side", bottom: "base", front: "front", back: "back")"#;
    let rotator = r#"(id: "core:slab", name: "S", color: (0.0, 0.0, 0.0),
        boxes: [(from: (0, 0, 0), to: (16, 8, 16))], states: [Half])"#;
    let load = |states| {
        write(core.clone(), &format!("[{front}{states}), {rotator}]"));
        BlockRegistry::load(&root.join("assets"), Some(&root.join("mods"))).unwrap()
    };
    let old = load("");
    let new = load(", states: [Facing4]");
    for (id, def) in old.iter() {
        assert_eq!(new.id(&def.key), Some(id));
    }
    let base = new.id("core:machine").unwrap();
    let east = new.placement_variant(base, Vec3::NEG_X, IVec3::Y, 0.5);
    assert_eq!(new.def(east).facing_turns(), 1);
    assert_eq!(
        new.def(east).face_texture(0, true),
        new.def(base).face_texture(2, false)
    );
    assert_eq!(
        new.def(east).face_texture(0, false),
        new.def(base).face_texture(2, true)
    );
    assert_ne!(
        new.def(east).face_texture(0, false),
        new.def(east).face_texture(2, true)
    );
}

#[test]
fn unknown_fields_are_refused() {
    let mut registry = BlockRegistry::empty();
    let source = r#"[(id: "core:x", name: "X", color: (0.0, 0.0, 0.0), solide: false)]"#;
    assert!(
        registry
            .add_source(CORE_NAMESPACE, source, "faute.ron")
            .is_err()
    );
}

/// Un registre de base avec des dalles, des escaliers et des poteaux.
pub(crate) fn with_shapes() -> BlockRegistry {
    let mut registry = (*BlockRegistry::builtin()).clone();
    registry.add_source("test", SHAPES, "test").unwrap();
    registry
}

pub(crate) const SHAPES: &str = r#"[
(id: "test:slab", name: "Dalle", color: (0.5, 0.5, 0.5), texture: "stone",
 boxes: [(from: (0, 0, 0), to: (16, 8, 16))], states: [Half]),
(id: "test:stairs", name: "Escalier", color: (0.5, 0.5, 0.5),
 boxes: [(from: (0, 0, 0), to: (16, 8, 16)), (from: (0, 8, 0), to: (16, 16, 8))],
 states: [Facing4, Half]),
(id: "test:post", name: "Poteau", color: (0.5, 0.5, 0.5),
 boxes: [(from: (6, 0, 6), to: (10, 16, 10))], states: [Axis]),
]"#;

#[test]
fn a_block_with_boxes_is_a_model_that_does_not_fill_its_cube() {
    let r = with_shapes();
    let slab = r.def(r.id("test:slab").unwrap());
    assert_eq!(slab.shape, Shape::Model);
    assert_eq!(slab.boxes.len(), 1);
    assert_eq!(slab.boxes[0].max, Vec3::new(1.0, 0.5, 1.0));
    assert!(slab.transparent, "les voisins gardent leurs faces");
    assert!(slab.solid);
    assert_eq!(slab.light_opacity, 15, "une dalle pleine arrête la lumière");
}

#[test]
fn states_make_one_variant_per_combination() {
    let r = with_shapes();
    let stairs = r.id("test:stairs").unwrap();
    assert_eq!(
        r.def(stairs).variants.len(),
        8,
        "4 orientations x 2 moitiés"
    );
    // La base est sa première variante, et se retrouve par son nom complet.
    assert_eq!(r.id("test:stairs[facing=north,half=bottom]"), Some(stairs));
    let east_top = r.id("test:stairs[facing=east,half=top]").unwrap();
    assert_eq!(r.base(east_top), stairs);
    assert!(!r.def(east_top).placeable && r.def(stairs).placeable);
    // `variant` suit l'ordre déclaré : facing (indice 1 = east), half (1 = top).
    assert_eq!(r.variant(stairs, &[1, 1]), east_top);
    assert_eq!(
        r.variant(stairs, &[9, 0]),
        stairs,
        "valeur invalide : inchangé"
    );
}

#[test]
fn variants_rotate_and_flip_their_boxes() {
    let r = with_shapes();
    let boxes = |key: &str| r.def(r.id(key).unwrap()).boxes.clone();
    // Dalle en haut : la moitié haute.
    let top = boxes("test:slab[half=top]");
    assert_eq!((top[0].min.y, top[0].max.y), (0.5, 1.0));
    // Escalier : la marche haute est au nord (z de 0 à 0.5) ; à l'est elle est à l'est.
    let east = boxes("test:stairs[facing=east,half=bottom]");
    assert_eq!((east[1].min.x, east[1].max.x), (0.5, 1.0));
    let south = boxes("test:stairs[facing=south,half=bottom]");
    assert_eq!((south[1].min.z, south[1].max.z), (0.5, 1.0));
    // Poteau couché sur X : long sur X, mince sur Y.
    let x = boxes("test:post[axis=x]");
    assert_eq!((x[0].min.x, x[0].max.x), (0.0, 1.0));
    assert!((x[0].max.y - x[0].min.y - 0.25).abs() < 1e-6);
}

#[test]
fn placement_picks_the_variant_from_the_look_and_the_face() {
    let r = with_shapes();
    let stairs = r.id("test:stairs").unwrap();
    let name = |id: BlockId| r.def(id).key.clone();
    // Le joueur regarde vers -Z (le nord) : l'avant lui fait face, donc vers le sud.
    let v = r.placement_variant(stairs, Vec3::NEG_Z, IVec3::Y, 0.0);
    assert_eq!(name(v), "test:stairs[facing=south,half=bottom]");
    // Visé sous un bloc : moitié haute. Sur le côté, selon la hauteur visée.
    assert!(name(r.placement_variant(stairs, Vec3::X, IVec3::NEG_Y, 0.0)).ends_with("half=top]"));
    assert!(name(r.placement_variant(stairs, Vec3::X, IVec3::X, 0.8)).ends_with("half=top]"));
    assert!(name(r.placement_variant(stairs, Vec3::X, IVec3::X, 0.2)).ends_with("half=bottom]"));
    // Le poteau suit la face visée.
    let post = r.id("test:post").unwrap();
    assert_eq!(
        name(r.placement_variant(post, Vec3::X, IVec3::Z, 0.0)),
        "test:post[axis=z]"
    );
}

#[test]
fn a_one_way_conduit_points_where_the_player_looks() {
    let mut r = BlockRegistry::empty();
    r.add_source(
        "test",
        r#"[(id: "test:belt", name: "B", color: (1,1,1), boxes: [(from: (0,0,0), to: (16,4,16))],
              states: [Facing6], conduit: Items, flow: true)]"#,
        "test",
    )
    .unwrap();
    let belt = r.id("test:belt").unwrap();
    let flow = |key: &str| r.def(r.id(key).unwrap()).flow;
    assert_eq!(flow("test:belt"), Some(IVec3::NEG_Z), "la base : le nord");
    assert_eq!(flow("test:belt[facing=east]"), Some(IVec3::X));
    assert_eq!(flow("test:belt[facing=south]"), Some(IVec3::Z));
    assert_eq!(flow("test:belt[facing=up]"), Some(IVec3::Y));
    // Posée en regardant vers +X, elle mène vers +X (un bloc ordinaire ferait face au joueur).
    let placed = r.placement_variant(belt, Vec3::X, IVec3::Y, 0.0);
    assert_eq!(r.def(placed).flow, Some(IVec3::X));
    let up = r.placement_variant(belt, Vec3::Y, IVec3::Y, 0.0);
    assert_eq!(r.def(up).flow, Some(IVec3::Y));
}

#[test]
fn a_one_way_conduit_needs_a_network_it_can_direct_and_a_facing() {
    let bad = |src: &str| {
        BlockRegistry::empty()
            .add_source("test", src, "test")
            .unwrap_err()
            .to_string()
    };
    assert!(bad(r#"[(id: "test:a", name: "A", color: (1,1,1), boxes: [(from: (0,0,0), to: (16,4,16))], states: [Facing4], conduit: Kinetic, flow: true)]"#).contains("pas `Kinetic`"));
    assert!(bad(r#"[(id: "test:a", name: "A", color: (1,1,1), boxes: [(from: (0,0,0), to: (16,4,16))], states: [Half], conduit: Items, flow: true)]"#).contains("Facing"));
    assert!(
        bad(r#"[(id: "test:a", name: "A", color: (1,1,1), conduit: Items, flow: true)]"#)
            .contains("Facing")
    );
}

#[test]
fn bad_boxes_and_states_are_refused() {
    let mut r = BlockRegistry::empty();
    let bad = |src: &str| {
        BlockRegistry::empty()
            .add_source("test", src, "test")
            .unwrap_err()
            .to_string()
    };
    assert!(bad(r#"[(id: "test:a", name: "A", color: (1,1,1), boxes: [(from: (0,0,0), to: (17,8,16))])]"#).contains("0 à 16"));
    assert!(
        bad(
            r#"[(id: "test:a", name: "A", color: (1,1,1), boxes: [(from: (8,0,0), to: (8,8,16))])]"#
        )
        .contains("0 à 16")
    );
    assert!(
        bad(r#"[(id: "test:a", name: "A", color: (1,1,1), states: [Half])]"#)
            .contains("pas de boîtes")
    );
    assert!(bad(r#"[(id: "test:a", name: "A", color: (1,1,1), boxes: [(from: (0,0,0), to: (8,8,8))], states: [Facing6, Facing6, Half])]"#).contains("variantes"));
    let _ = &mut r;
}

#[test]
fn a_block_can_declare_itself_a_conduit_but_not_with_a_behavior() {
    let mut r = BlockRegistry::empty();
    r.add_source(
        "test",
        r#"[(id: "test:rod", name: "Tige", color: (1,1,1), boxes: [(from: (6,0,6), to: (10,16,10))],
            states: [Axis], conduit: Kinetic)]"#,
        "test",
    )
    .unwrap();
    let rod = r.id("test:rod").unwrap();
    let along_x = r.id("test:rod[axis=x]").unwrap();
    // Les variantes sont aussi des conduits.
    for id in [rod, along_x] {
        assert_eq!(
            r.def(id).conduit,
            Some(crate::tech::networks::NetworkKind::Kinetic)
        );
    }
    let machines = crate::tech::machines::Machines::with_natives(&r);
    assert!(machines.has_behavior(rod) && machines.has_behavior(along_x));
    let err = BlockRegistry::empty()
        .add_source(
            "test",
            r#"[(id: "test:bad", name: "B", color: (1,1,1), conduit: Energy, behavior: "x")]"#,
            "test",
        )
        .unwrap_err();
    assert!(err.to_string().contains("conduit"), "{err}");
}

#[test]
fn enchanting_stats_are_optional_and_checked() {
    let mut r = BlockRegistry::empty();
    r.add_source(
        "test",
        r#"[
            (id: "test:shelf", name: "S", color: (1,1,1), enchanting: (eterna: 2.0, max_eterna: 40.0, arcana: 3.0, treasure: true)),
            (id: "test:plain", name: "P", color: (1,1,1)),
            (id: "test:library", name: "L", color: (1,1,1), enchanting: (library_level: 12)),
        ]"#,
        "test",
    )
    .unwrap();
    let shelf = r
        .def(r.id("test:shelf").unwrap())
        .enchanting
        .clone()
        .unwrap();
    assert_eq!(
        (shelf.eterna, shelf.max_eterna, shelf.arcana),
        (2.0, 40.0, 3.0)
    );
    assert!(shelf.treasure);
    // Ce qui n'est pas dit vaut zéro.
    assert_eq!(
        (shelf.quanta, shelf.stability, shelf.clues),
        (0.0, 0.0, 0.0)
    );
    assert_eq!(shelf.library_level, 0);
    assert!(r.def(r.id("test:plain").unwrap()).enchanting.is_none());
    assert_eq!(
        r.def(r.id("test:library").unwrap())
            .enchanting
            .as_ref()
            .unwrap()
            .library_level,
        12
    );
    // Un champ mal orthographié est refusé, comme dans le reste du fichier.
    let bad = BlockRegistry::empty().add_source(
        "test",
        r#"[(id: "test:a", name: "A", color: (1,1,1), enchanting: (eterne: 1.0))]"#,
        "test",
    );
    assert!(bad.is_err());
    // Les étagères du jeu de base montent en échelle : plafond et Eterna croissants.
    let core = BlockRegistry::builtin();
    let caps: Vec<f32> = ["oak", "sapphire", "amethyst", "jade", "volcanic"]
        .iter()
        .map(|m| {
            core.def(core.id(&format!("core:shelf_{m}")).unwrap())
                .enchanting
                .clone()
                .unwrap()
                .max_eterna
        })
        .collect();
    assert_eq!(caps, vec![15.0, 40.0, 50.0, 65.0, 100.0]);
    let table = core.def(core.id("core:enchanting_table").unwrap());
    assert_eq!(table.enchanting.as_ref().unwrap().quanta, 15.0);
}

#[test]
fn channels_throughput_and_ports_are_read_and_checked() {
    let mut r = BlockRegistry::empty();
    r.add_source(
        "test",
        r#"[
            (id: "test:belt", name: "B", color: (1,1,1), conduit: Items, channel: "belts", throughput: 4),
            (id: "test:press", name: "P", color: (1,1,1), ports: (inputs: [0], outputs: [1], accepts: "press")),
        ]"#,
        "test",
    )
    .unwrap();
    let belt = r.def(r.id("test:belt").unwrap());
    assert_eq!(
        belt.conduit,
        Some(crate::tech::networks::NetworkKind::Items)
    );
    assert_eq!(
        (belt.channel.as_deref(), belt.throughput),
        (Some("test:belts"), Some(4))
    );
    let ports = r.def(r.id("test:press").unwrap()).ports.clone().unwrap();
    assert_eq!((ports.inputs, ports.outputs), (vec![0], vec![1]));
    assert_eq!(ports.accepts.as_deref(), Some("test:press"));
    let bad = |src: &str| {
        BlockRegistry::empty()
            .add_source("test", src, "test")
            .unwrap_err()
            .to_string()
    };
    assert!(
        bad(r#"[(id: "test:a", name: "A", color: (1,1,1), channel: "x")]"#).contains("conduit")
    );
    assert!(
        bad(r#"[(id: "test:a", name: "A", color: (1,1,1), conduit: Items, throughput: 0)]"#)
            .contains("au moins 1")
    );
}
