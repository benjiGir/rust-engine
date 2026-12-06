//! Tests du bac à sable, avec de petits modules écrits à la main en WAT (le format texte
//! de WebAssembly) : pas besoin de compiler un mod Rust pour tester l'hôte.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::{Duration, Instant};

use engine_voxel::{
    BlockId, ChunkStreamer, GridPos, MachineAction, Machines, StreamingConfig, TerrainGenerator,
};
use glam::{IVec3, Vec3};

use std::sync::Arc;

use engine_voxel::BlockRegistry;

use super::*;
use crate::menu as abi_ui;

fn loaded_streamer() -> Rc<RefCell<ChunkStreamer>> {
    streamer_with(TerrainGenerator::new(7))
}

fn streamer_with(generator: TerrainGenerator) -> Rc<RefCell<ChunkStreamer>> {
    let config = StreamingConfig {
        view_radius: 2,
        ..StreamingConfig::default()
    };
    let mut s = ChunkStreamer::new(generator, config);
    let deadline = Instant::now() + Duration::from_secs(60);
    loop {
        s.update(Vec3::new(5.0, 40.0, 5.0));
        while s.next_event().is_some() {}
        if s.is_idle() {
            break;
        }
        assert!(Instant::now() < deadline, "le chargement ne se termine pas");
        std::thread::sleep(Duration::from_millis(1));
    }
    Rc::new(RefCell::new(s))
}

/// Un module minimal : mémoire, `sdk_alloc` (toujours l'adresse 1024), et le corps donné.
fn module(body: &str) -> String {
    format!(
        r#"(module
            (import "voxel" "subscribe" (func $subscribe (param i32)))
            (import "voxel" "give_item" (func $give_item (param i32 i32)))
            (import "voxel" "schedule_tick" (func $schedule_tick (param i32 i32 i32 i32 i32)))
            (import "voxel" "set_block" (func $set_block (param i32 i32 i32 i32 i32) (result i32)))
            (memory (export "memory") 1)
            (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
            {body}
        )"#
    )
}

fn load(wat: &str, streamer: &Rc<RefCell<ChunkStreamer>>) -> Result<ScriptMod> {
    let registry = streamer.borrow().world().registry().clone();
    ScriptHost::new()?.load("test", wat.as_bytes(), streamer.clone(), registry)
}

fn broken() -> ModEvent {
    ModEvent::BlockBroken {
        at: GridPos::world(IVec3::new(1, 2, 3)),
        block: BlockId(1),
    }
}

#[test]
fn a_subscribed_handler_is_called_with_the_event() {
    let s = loaded_streamer();
    // À l'initialisation, le mod s'abonne à BlockBroken ; à chaque bloc cassé, il donne
    // `y` exemplaires de l'objet numéro `x` (lus dans les données de l'événement :
    // grille, x, y, z, bloc).
    let wat = module(
        r#"
        (func (export "mod_init") (call $subscribe (i32.const 1)))
        (func (export "on_event") (param $kind i32) (param $ptr i32) (param $len i32)
            (call $give_item (i32.load offset=4 (local.get $ptr)) (i32.load offset=8 (local.get $ptr))))
        "#,
    );
    let mut script = load(&wat, &s).unwrap();
    let requests = script.send_event(&broken()).unwrap();
    assert_eq!(
        requests.actions,
        vec![MachineAction::GiveItem {
            block: BlockId(1),
            count: 2
        }]
    );
    // Pas abonné aux ticks : rien.
    assert_eq!(
        script.send_event(&ModEvent::Tick(3)).unwrap(),
        Requests::default()
    );
}

#[test]
fn an_endless_loop_is_cut_off_and_the_mod_disabled() {
    let s = loaded_streamer();
    let wat = module(
        r#"
        (func (export "mod_init") (call $subscribe (i32.const 1)))
        (func (export "on_event") (param i32 i32 i32) (loop $forever (br $forever)))
        "#,
    );
    let mut script = load(&wat, &s).unwrap();
    let start = Instant::now();
    let err = script.send_event(&broken()).unwrap_err();
    assert!(
        start.elapsed() < Duration::from_secs(5),
        "l'appel aurait dû être interrompu"
    );
    assert!(err.to_string().contains("trop long"), "{err}");
    assert!(script.disabled().is_some());
    // Les appels suivants ne font plus rien : le jeu continue sans lui.
    assert_eq!(script.send_event(&broken()).unwrap(), Requests::default());
}

#[test]
fn a_crashing_mod_is_disabled() {
    let s = loaded_streamer();
    let wat = module(
        r#"
        (func (export "mod_init") (call $subscribe (i32.const 1)))
        (func (export "on_event") (param i32 i32 i32) unreachable)
        "#,
    );
    let mut script = load(&wat, &s).unwrap();
    let err = script.send_event(&broken()).unwrap_err();
    assert!(err.to_string().contains("plantage"), "{err}");
    let mut runtime = ModRuntime::default();
    runtime.add(script);
    assert_eq!(runtime.disabled().len(), 1);
    // Dispatcher à un mod désactivé ne plante pas le jeu.
    assert_eq!(runtime.dispatch(&broken()), Requests::default());
}

#[test]
fn the_sandbox_refuses_too_much_memory_and_unknown_imports() {
    let s = loaded_streamer();
    // 1000 pages de 64 Kio = 64 Mio : au-delà de la limite.
    let greedy = r#"(module (memory (export "memory") 1000) (func (export "sdk_alloc") (param i32) (result i32) i32.const 0))"#;
    assert!(load(greedy, &s).is_err());
    // Demander un accès aux fichiers (WASI) : refusé, le jeu ne le fournit pas.
    let wasi = r#"(module (import "wasi_snapshot_preview1" "fd_write" (func (param i32 i32 i32 i32) (result i32)))
        (memory (export "memory") 1) (func (export "sdk_alloc") (param i32) (result i32) i32.const 0))"#;
    let err = load(wasi, &s).err().unwrap();
    assert!(format!("{err:#}").contains("ne fournit pas"), "{err:#}");
}

#[test]
fn a_scripted_machine_receives_its_scheduled_tick() {
    let s = loaded_streamer();
    let glass = s.borrow().world().registry().id("core:glass").unwrap();
    let machine = s.borrow().world().registry().id("core:sand").unwrap();
    // Posée : programme un tick dans 3 ticks. Au tick : pose du verre au-dessus.
    let wat = module(&format!(
        r#"
        (func (export "on_machines") (param $kind i32) (param $ptr i32) (param $count i32)
            (if (i32.eq (local.get $kind) (i32.const 0))
                (then (call $schedule_tick (i32.load (local.get $ptr))
                    (i32.load offset=4 (local.get $ptr)) (i32.load offset=8 (local.get $ptr))
                    (i32.load offset=12 (local.get $ptr)) (i32.const 3))))
            (if (i32.eq (local.get $kind) (i32.const 3))
                (then (drop (call $set_block (i32.load (local.get $ptr))
                    (i32.load offset=4 (local.get $ptr))
                    (i32.add (i32.load offset=8 (local.get $ptr)) (i32.const 1))
                    (i32.load offset=12 (local.get $ptr)) (i32.const {})))))
        )
        "#,
        glass.0
    ));
    let script = Rc::new(RefCell::new(load(&wat, &s).unwrap()));
    let mut machines = Machines::new();
    machines.register(machine, Rc::new(ScriptBehavior::new(script)));
    let at = IVec3::new(8, 100, 8);
    assert!(s.borrow_mut().set_block(at, machine));
    machines.block_changed(&s, at, &mut Vec::new());
    let mut placed_at = None;
    for _ in 0..6 {
        let tick = machines.scheduler().tick();
        machines.run_tick(&s, &mut Vec::new());
        if placed_at.is_none() && s.borrow().world().block(at + IVec3::Y) == glass {
            placed_at = Some(tick);
        }
    }
    assert!(placed_at.is_some(), "le tick programmé n'est jamais arrivé");
}

#[test]
fn hot_reload_swaps_the_script_behind_existing_behaviors() {
    let s = loaded_streamer();
    let v1 = module(
        r#"(func (export "mod_init") (call $subscribe (i32.const 1)))
           (func (export "on_event") (param i32 i32 i32) (call $give_item (i32.const 1) (i32.const 1)))"#,
    );
    let v2 = v1.replace(
        "(i32.const 1) (i32.const 1))",
        "(i32.const 1) (i32.const 5))",
    );
    let mut runtime = ModRuntime::default();
    runtime.add(load(&v1, &s).unwrap());
    assert!(runtime.replace(load(&v2, &s).unwrap()));
    assert_eq!(
        runtime.dispatch(&broken()).actions,
        vec![MachineAction::GiveItem {
            block: BlockId(1),
            count: 5
        }]
    );
}

#[test]
fn capabilities_are_reachable_from_a_script() {
    let s = loaded_streamer();
    // Le mod donne un stock d'énergie au bloc (0, 100, 0) du monde, puis y insère 70
    // (débit maximal 50) ; dans une grille inconnue (7), rien ne se passe.
    let wat = r#"(module
        (import "voxel" "add_energy" (func $add_energy (param i32 i32 i32 i32 i64 i64 i32) (result i32)))
        (import "voxel" "energy_insert" (func $insert (param i32 i32 i32 i32 i32 i64 i32) (result i64)))
        (import "voxel" "give_item" (func $give_item (param i32 i32)))
        (memory (export "memory") 1)
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
        (func (export "mod_init")
            (drop (call $add_energy (i32.const 0) (i32.const 0) (i32.const 100) (i32.const 0) (i64.const 1000) (i64.const 50) (i32.const 63)))
            (drop (call $add_energy (i32.const 7) (i32.const 0) (i32.const 100) (i32.const 0) (i64.const 1000) (i64.const 50) (i32.const 63)))
            (call $give_item (i32.const 1)
                (i32.wrap_i64 (call $insert (i32.const 0) (i32.const 0) (i32.const 100) (i32.const 0) (i32.const -1) (i64.const 70) (i32.const 0)))))
    )"#;
    let registry = s.borrow().world().registry().clone();
    let mut script = ScriptHost::new()
        .unwrap()
        .load("caps", wat.as_bytes(), s.clone(), registry)
        .unwrap();
    assert!(script.disabled().is_none());
    let entity = s
        .borrow()
        .block_entity(IVec3::new(0, 100, 0))
        .cloned()
        .unwrap();
    assert_eq!(
        entity.caps.unwrap().energy.unwrap().amount,
        50,
        "débit limité à 50"
    );
    let _ = script.send_event(&broken());
}

/// Le vrai mod d'exemple, compilé depuis Rust (`cargo xtask build-mods`) : une horloge
/// alimente le casseur, qui casse la pierre devant lui et la donne au joueur.
#[test]
fn the_example_mod_breaks_blocks_when_powered() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let wasm = root.join("mods/example/example.wasm");
    let Ok(bytes) = std::fs::read(&wasm) else {
        panic!(
            "{} manquant : lancer `cargo xtask build-mods`",
            wasm.display()
        );
    };
    let registry =
        Arc::new(BlockRegistry::load(&root.join("assets"), Some(&root.join("mods"))).unwrap());
    let s = streamer_with(TerrainGenerator::with_registry(7, registry.clone()).unwrap());
    let id = |key: &str| registry.id(key).unwrap();
    let (breaker, clock, stone) = (id("example:breaker"), id("core:clock"), id("core:stone"));

    let mut runtime = ModRuntime::default();
    runtime.add(
        ScriptHost::new()
            .unwrap()
            .load("example", &bytes, s.clone(), registry.clone())
            .unwrap(),
    );
    let mut machines = Machines::with_natives(&registry);
    runtime.register_behaviors(&mut machines, &registry);
    assert!(machines.has_behavior(breaker));

    // Casseur en (8, 100, 8) tourné vers +Z, pierre devant, horloge à côté.
    let at = IVec3::new(8, 100, 8);
    let mut actions = Vec::new();
    let mut place = |pos: IVec3, block: BlockId, machines: &mut Machines| {
        assert!(s.borrow_mut().set_block(pos, block));
        machines.block_changed(&s, pos, &mut actions);
    };
    place(at, breaker, &mut machines);
    let requests = runtime.dispatch(&ModEvent::BlockPlaced {
        at: GridPos::world(at),
        block: breaker,
        facing: IVec3::Z,
    });
    assert!(requests.actions.is_empty());
    place(at + IVec3::Z, stone, &mut machines);
    place(at + IVec3::NEG_X, clock, &mut machines);

    let mut actions = Vec::new();
    for _ in 0..120 {
        machines.run_tick(&s, &mut actions);
    }
    assert_eq!(
        s.borrow().world().block(at + IVec3::Z),
        BlockId::AIR,
        "la pierre aurait dû être cassée"
    );
    assert!(
        actions.contains(&MachineAction::GiveItem {
            block: stone,
            count: 1
        }),
        "{actions:?}"
    );
    assert!(runtime.disabled().is_empty());
}

/// Le catalogue `mod_sdk/hooks.ron`, réduit à ce que le test compare.
#[derive(serde::Deserialize)]
struct Catalog {
    module: String,
    functions: Vec<CatalogFunction>,
    events: Vec<CatalogEntry>,
    machine_calls: Vec<CatalogEntry>,
}

#[derive(serde::Deserialize)]
struct CatalogFunction {
    name: String,
    params: Vec<(String, CatalogType)>,
    #[serde(default)]
    ret: Option<CatalogType>,
}

#[derive(serde::Deserialize, Debug, Clone, Copy)]
enum CatalogType {
    I32,
    I64,
    F32,
    F64,
}

#[derive(serde::Deserialize)]
struct CatalogEntry {
    id: i32,
    name: String,
}

fn catalog() -> Catalog {
    let text = include_str!("../../../mod_sdk/hooks.ron");
    ron::from_str(text).expect("catalogue illisible")
}

fn wasm_type(ty: &wasmtime::ValType) -> String {
    use wasmtime::ValType;
    match ty {
        ValType::I32 => "I32",
        ValType::I64 => "I64",
        ValType::F32 => "F32",
        ValType::F64 => "F64",
        _ => "autre",
    }
    .to_string()
}

/// Le jeu définit exactement les fonctions du catalogue, avec les mêmes types : un mod
/// compilé avec le SDK (généré depuis le catalogue) se lie toujours.
#[test]
fn host_matches_the_catalog() {
    let catalog = catalog();
    let host = ScriptHost::new().unwrap();
    let streamer = Rc::new(RefCell::new(ChunkStreamer::new(
        TerrainGenerator::new(1),
        StreamingConfig::default(),
    )));
    let state = HostState {
        mod_id: "test".into(),
        streamer,
        registry: BlockRegistry::builtin(),
        content: Default::default(),
        settings: Default::default(),
        world_data: Default::default(),
        peers: Default::default(),
        player: Default::default(),
        quests_done: Default::default(),
        ground: Default::default(),
        commands: Vec::new(),
        requests: Requests::default(),
        subscriptions: Vec::new(),
        limits: wasmtime::StoreLimitsBuilder::new().build(),
        rng: 1,
    };
    let mut store = wasmtime::Store::new(&host.engine, state);
    let mut defined = std::collections::BTreeMap::new();
    let funcs: Vec<(String, wasmtime::Func)> = host
        .linker
        .iter(&mut store)
        .filter(|(module, _, _)| *module == catalog.module)
        .filter_map(|(_, name, ext)| Some((name.to_string(), ext.into_func()?)))
        .collect();
    for (name, func) in funcs {
        let ty = func.ty(&store);
        let params: Vec<String> = ty.params().map(|p| wasm_type(&p)).collect();
        let results: Vec<String> = ty.results().map(|r| wasm_type(&r)).collect();
        defined.insert(name, (params, results));
    }

    let mut errors = Vec::new();
    for f in &catalog.functions {
        let expected_params: Vec<String> = f.params.iter().map(|(_, t)| format!("{t:?}")).collect();
        let expected_results: Vec<String> = f.ret.iter().map(|t| format!("{t:?}")).collect();
        match defined.remove(&f.name) {
            None => errors.push(format!("« {} » est au catalogue, pas dans le jeu", f.name)),
            Some((params, results)) => {
                if params != expected_params || results != expected_results {
                    errors.push(format!(
                        "« {} » : le jeu prend {params:?} → {results:?}, le catalogue dit {expected_params:?} → {expected_results:?}",
                        f.name
                    ));
                }
            }
        }
    }
    for name in defined.keys() {
        errors.push(format!(
            "« {name} » est définie par le jeu mais absente du catalogue"
        ));
    }
    assert!(errors.is_empty(), "{}", errors.join("\n"));
}

/// Les numéros envoyés par le jeu sont ceux du catalogue (abi.rs en est généré, mais
/// `ModEvent::kind` choisit encore la constante à la main).
#[test]
fn event_numbers_match_the_catalog() {
    let catalog = catalog();
    let id = |name: &str| {
        catalog
            .events
            .iter()
            .find(|e| e.name == name)
            .map(|e| e.id)
            .unwrap_or_else(|| panic!("{name} absent du catalogue"))
    };
    let at = GridPos::world(IVec3::ZERO);
    let events = [
        (
            "BlockBroken",
            ModEvent::BlockBroken {
                at,
                block: BlockId(1),
            },
        ),
        (
            "BlockPlaced",
            ModEvent::BlockPlaced {
                at,
                block: BlockId(1),
                facing: IVec3::X,
            },
        ),
        (
            "EntityDied",
            ModEvent::EntityDied {
                kind: "core:pig".into(),
                position: Vec3::ZERO,
            },
        ),
        ("Tick", ModEvent::Tick(1)),
        (
            "PlayerDamaged",
            ModEvent::PlayerDamaged {
                amount: 1.0,
                health_left: 19.0,
            },
        ),
        (
            "ItemUsed",
            ModEvent::ItemUsed {
                item: engine_voxel::ItemId(4),
            },
        ),
        (
            "QuestCompleted",
            ModEvent::QuestCompleted {
                quest: "example:chapter/quest".into(),
            },
        ),
        (
            "ChunkGenerated",
            ModEvent::ChunkGenerated {
                chunk: IVec3::new(1, 2, 3),
            },
        ),
    ];
    assert_eq!(events.len(), catalog.events.len(), "un événement sans test");
    for (name, event) in events {
        assert_eq!(event.kind(), id(name), "{name}");
    }
    let calls: Vec<(String, i32)> = catalog
        .machine_calls
        .iter()
        .map(|m| (m.name.clone(), m.id))
        .collect();
    assert_eq!(calls.len(), 4);
}

/// Un hôte qui connaît les objets du jeu et une recette `core:press` : 2 charbon → 1 charbon de bois.
fn content_host(streamer: &Rc<RefCell<ChunkStreamer>>) -> ScriptHost {
    let registry = streamer.borrow().world().registry().clone();
    let items = engine_voxel::ItemRegistry::builtin(&registry).unwrap();
    let mut recipes = engine_voxel::MachineRecipes::default();
    recipes
        .add_source(
            "core",
            r#"(machines: {"press": [(inputs: [("coal", 2)], outputs: [("charcoal", 1)], time: 1.0, energy: 40)]})"#,
            "test",
            &items,
        )
        .unwrap();
    let mut host = ScriptHost::new().unwrap();
    host.set_content(ModContent {
        items: Arc::new(items),
        machine_recipes: Arc::new(recipes),
        loot: Default::default(),
        mob_keys: Default::default(),
        dimension: "core:overworld".into(),
    });
    host
}

#[test]
fn a_script_finds_items_and_machine_recipes() {
    let s = loaded_streamer();
    // Les textes sont rangés en mémoire : « core:press » (0), « core:coal*2 » (16),
    // « core:coal*1 » (32), « core:charcoal » (48). À chaque événement, le mod donne un
    // charbon de bois, puis autant que la taille du texte de la recette trouvée (-1 si
    // l'entrée est insuffisante : rien n'est donné).
    let wat = r#"(module
        (import "voxel" "subscribe" (func $subscribe (param i32)))
        (import "voxel" "item_id" (func $item_id (param i32 i32) (result i32)))
        (import "voxel" "give_stack" (func $give (param i32 i32)))
        (import "voxel" "recipe_find" (func $find (param i32 i32 i32 i32 i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "core:press")
        (data (i32.const 16) "core:coal*2")
        (data (i32.const 32) "core:coal*1")
        (data (i32.const 48) "core:charcoal")
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
        (func (export "mod_init") (call $subscribe (i32.const 1)))
        (func (export "on_event") (param i32 i32 i32)
            (call $give (call $item_id (i32.const 48) (i32.const 13)) (i32.const 1))
            (call $give (call $item_id (i32.const 48) (i32.const 13))
                (call $find (i32.const 0) (i32.const 10) (i32.const 16) (i32.const 11) (i32.const 512) (i32.const 256)))
            (call $give (call $item_id (i32.const 48) (i32.const 13))
                (call $find (i32.const 0) (i32.const 10) (i32.const 32) (i32.const 11) (i32.const 512) (i32.const 256))))
    )"#;
    let registry = s.borrow().world().registry().clone();
    let mut script = content_host(&s)
        .load("recipes", wat.as_bytes(), s.clone(), registry)
        .unwrap();
    let requests = script.send_event(&broken()).unwrap();
    let charcoal = engine_voxel::ItemRegistry::builtin(&BlockRegistry::builtin())
        .unwrap()
        .id("core:charcoal")
        .unwrap();
    // « 20;40;core:coal*2;core:charcoal*1 » : 33 octets.
    assert_eq!(
        requests.actions,
        vec![
            MachineAction::GiveStack {
                item: charcoal,
                count: 1
            },
            MachineAction::GiveStack {
                item: charcoal,
                count: 33
            },
        ]
    );
}

#[test]
fn a_right_click_reaches_the_script_which_may_take_it() {
    let s = loaded_streamer();
    // `on_use` prend le clic (renvoie 1) seulement si x vaut 3, et donne alors un objet.
    let wat = module(
        r#"
        (func (export "on_use") (param $g i32) (param $x i32) (param $y i32) (param $z i32) (result i32)
            (if (result i32) (i32.eq (local.get $x) (i32.const 3))
                (then (call $give_item (i32.const 1) (i32.const 5)) (i32.const 1))
                (else (i32.const 0))))
        "#,
    );
    let mut script = load(&wat, &s).unwrap();
    let (handled, requests) = script.used(GridPos::world(IVec3::new(3, 0, 0))).unwrap();
    assert!(handled);
    assert_eq!(requests.actions.len(), 1);
    let (handled, requests) = script.used(GridPos::world(IVec3::new(4, 0, 0))).unwrap();
    assert!(!handled && requests.actions.is_empty());
    // Un mod sans `on_use` ne prend rien.
    let mut plain = load(&module(""), &s).unwrap();
    assert!(!plain.used(GridPos::world(IVec3::ZERO)).unwrap().0);
}

#[test]
fn a_script_shows_a_menu_and_hears_the_player() {
    let s = loaded_streamer();
    // À l'événement, le mod montre le menu « label hi » de la machine en (1,2,3) ; quand le
    // joueur presse un bouton (kind 1, id 7), il donne 7 objets.
    let wat = r#"(module
        (import "voxel" "subscribe" (func $subscribe (param i32)))
        (import "voxel" "give_item" (func $give (param i32 i32)))
        (import "voxel" "ui_show" (func $show (param i32 i32 i32 i32 i32 i32)))
        (import "voxel" "ui_close" (func $close))
        (memory (export "memory") 1)
        (data (i32.const 0) "\01\02\00hi")
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
        (func (export "mod_init") (call $subscribe (i32.const 1)))
        (func (export "on_event") (param i32 i32 i32)
            (call $show (i32.const 0) (i32.const 1) (i32.const 2) (i32.const 3) (i32.const 0) (i32.const 5))
            (call $close))
        (func (export "on_ui") (param $kind i32) (param $g i32) (param $x i32) (param $y i32) (param $z i32) (param $id i32) (param $v i32)
            (if (i32.eq (local.get $kind) (i32.const 1))
                (then (call $give (i32.const 1) (local.get $id)))))
    )"#;
    let mut script = load(wat, &s).unwrap();
    let requests = script.send_event(&broken()).unwrap();
    let at = GridPos::world(IVec3::new(1, 2, 3));
    assert_eq!(
        requests.actions,
        vec![
            MachineAction::ShowMenu {
                mod_id: "test".into(),
                at,
                data: vec![1, 2, 0, b'h', b'i']
            },
            MachineAction::CloseMenu {
                mod_id: "test".into()
            },
        ]
    );
    let heard = script.ui_event(abi_ui::UI_BUTTON, at, 7, 0).unwrap();
    assert_eq!(
        heard.actions,
        vec![MachineAction::GiveItem {
            block: BlockId(1),
            count: 7
        }]
    );
    // Un clic de menu pour un mod sans `on_ui` : rien.
    let mut plain = load(&module(""), &s).unwrap();
    assert_eq!(
        plain.ui_event(abi_ui::UI_BUTTON, at, 1, 0).unwrap(),
        Requests::default()
    );
}

#[test]
fn a_script_has_an_options_page_and_persistent_settings() {
    let s = loaded_streamer();
    // À l'ouverture (kind 6) le mod montre sa page ; sur un curseur (kind 3) il enregistre le
    // réglage « k » = « v1 », puis relit sa taille (2) pour la donner en objets.
    let wat = r#"(module
        (import "voxel" "give_item" (func $give (param i32 i32)))
        (import "voxel" "options_show" (func $show (param i32 i32)))
        (import "voxel" "setting_set" (func $set (param i32 i32 i32 i32) (result i32)))
        (import "voxel" "setting_get" (func $get (param i32 i32 i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "\01\02\00hi")
        (data (i32.const 16) "kv1")
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
        (func (export "on_options") (param $kind i32) (param $id i32) (param $v i32)
            (if (i32.eq (local.get $kind) (i32.const 6))
                (then (call $show (i32.const 0) (i32.const 5))))
            (if (i32.eq (local.get $kind) (i32.const 3))
                (then
                    (drop (call $set (i32.const 16) (i32.const 1) (i32.const 17) (i32.const 2)))
                    (call $give (i32.const 1)
                        (call $get (i32.const 16) (i32.const 1) (i32.const 512) (i32.const 8))))))
    )"#;
    let settings = Rc::new(RefCell::new(crate::ModSettings::default()));
    let mut host = ScriptHost::new().unwrap();
    host.set_settings(settings.clone());
    let registry = s.borrow().world().registry().clone();
    let mut script = host
        .load("opt", wat.as_bytes(), s.clone(), registry)
        .unwrap();
    let opened = script.options_event(abi_ui::UI_OPEN, 0, 0).unwrap();
    assert_eq!(
        opened.actions,
        vec![MachineAction::ShowOptions {
            mod_id: "opt".into(),
            data: vec![1, 2, 0, b'h', b'i']
        }]
    );
    let moved = script.options_event(abi_ui::UI_SLIDER, 1, 0).unwrap();
    assert_eq!(settings.borrow().get("opt", "k"), Some("v1"));
    assert!(settings.borrow().is_dirty());
    assert_eq!(
        moved.actions,
        vec![MachineAction::GiveItem {
            block: BlockId(1),
            count: 2
        }]
    );
    // Les réglages sont par mod : un autre mod ne voit pas « k ».
    assert_eq!(settings.borrow().get("autre", "k"), None);
}

/// Un mod qui, à chaque événement, brûle environ 2 millions d'instructions.
fn burner() -> String {
    r#"(module
        (import "voxel" "subscribe" (func $subscribe (param i32)))
        (memory (export "memory") 1)
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
        (func (export "mod_init") (call $subscribe (i32.const 1)))
        (func (export "on_event") (param i32 i32 i32) (local $i i32)
            (loop $l
                (br_if $l (i32.lt_u (local.tee $i (i32.add (local.get $i) (i32.const 1))) (i32.const 400000))))))
    "#
    .to_string()
}

#[test]
fn a_mod_over_its_tick_budget_waits_for_the_next_tick() {
    let s = loaded_streamer();
    let mut script = load(&burner(), &s).unwrap();
    script.set_tick_budget(1_000_000);
    script.send_event(&broken()).unwrap();
    assert!(
        script.over_budget(),
        "~2 M d'instructions pour 1 M de budget"
    );
    // Dans le même tick, l'événement suivant n'est pas traité (et compté).
    let before = script.stats().calls;
    script.send_event(&broken()).unwrap();
    assert_eq!(script.stats().calls, before);
    assert_eq!(script.stats().skipped_calls, 1);
    // Au tick suivant, le budget est rendu.
    script.begin_tick();
    assert!(!script.over_budget());
    assert!(script.stats().fuel_last_tick >= 1_000_000);
    assert_eq!(script.stats().overrun_ticks, 1);
    script.send_event(&broken()).unwrap();
    assert!(script.stats().calls > before, "le script est rappelé");
}

#[test]
fn skipped_machines_are_woken_again_next_tick() {
    let s = loaded_streamer();
    // Un mod qui exporte `on_machines` et brûle ~2 M d'instructions à chaque appel.
    let wat = r#"(module
        (memory (export "memory") 1)
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
        (func (export "on_machines") (param i32 i32 i32) (local $i i32)
            (loop $l
                (br_if $l (i32.lt_u (local.tee $i (i32.add (local.get $i) (i32.const 1))) (i32.const 400000))))))"#;
    let mut machines = load(wat, &s).unwrap();
    machines.set_tick_budget(1_000_000);
    let at = [GridPos::world(IVec3::new(1, 2, 3))];
    machines.machines(3, &at).unwrap();
    assert!(machines.over_budget());
    let late = machines.machines(3, &at).unwrap();
    assert_eq!(late.schedules, vec![(at[0], 1)]);
}

#[test]
fn a_mod_over_budget_for_five_seconds_is_disabled() {
    let s = loaded_streamer();
    let mut script = load(&burner(), &s).unwrap();
    script.set_tick_budget(1_000_000);
    for _ in 0..crate::MAX_OVERRUN_TICKS {
        script.send_event(&broken()).unwrap();
        script.begin_tick();
    }
    let reason = script.disabled().expect("désactivé");
    assert!(reason.contains("budget"), "{reason}");
    // Un mod qui reste dans son budget n'est jamais inquiété.
    let mut calm = load(&burner(), &s).unwrap();
    for _ in 0..crate::MAX_OVERRUN_TICKS * 2 {
        calm.send_event(&broken()).unwrap();
        calm.begin_tick();
    }
    assert!(calm.disabled().is_none());
    assert_eq!(calm.stats().overrun_ticks, 0);
}

/// Deux mods qui s'appellent : `a` appelle `b.ping("x")` à chaque événement et donne autant
/// d'objets que la réponse a d'octets ; `b` répond « ok » (2 octets), donne 5 objets, puis
/// tente de rappeler `a` (un cycle, refusé) et donne 100 + le code reçu.
fn calling_pair(s: &Rc<RefCell<ChunkStreamer>>) -> ModRuntime {
    let a = r#"(module
        (import "voxel" "subscribe" (func $subscribe (param i32)))
        (import "voxel" "give_item" (func $give (param i32 i32)))
        (import "voxel" "call_mod" (func $call (param i32 i32 i32 i32 i32 i32 i32 i32) (result i32)))
        (import "voxel" "mod_loaded" (func $loaded (param i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "b")
        (data (i32.const 8) "ping")
        (data (i32.const 16) "x")
        (data (i32.const 24) "zz")
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 4096)
        (func (export "mod_init") (call $subscribe (i32.const 1)))
        (func (export "on_event") (param i32 i32 i32)
            ;; b est chargé : 1 objet ; un mod absent : 0 (donc rien)
            (call $give (i32.const 1) (call $loaded (i32.const 0) (i32.const 1)))
            (call $give (i32.const 1) (call $loaded (i32.const 24) (i32.const 2)))
            (call $give (i32.const 2)
                (call $call (i32.const 0) (i32.const 1) (i32.const 8) (i32.const 4) (i32.const 16) (i32.const 1) (i32.const 512) (i32.const 64))))
        (func (export "on_call") (param i32 i32) (result i32) i32.const -1)
        (func (export "call_reply") (result i32) i32.const 0)
    )"#;
    let b = r#"(module
        (import "voxel" "give_item" (func $give (param i32 i32)))
        (import "voxel" "call_mod" (func $call (param i32 i32 i32 i32 i32 i32 i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "a")
        (data (i32.const 8) "x")
        (data (i32.const 2048) "ok")
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 4096)
        (func (export "on_call") (param i32 i32) (result i32)
            (call $give (i32.const 3) (i32.const 5))
            ;; un cycle : a est en cours d'appel
            (call $give (i32.const 4)
                (i32.add (i32.const 100)
                    (call $call (i32.const 0) (i32.const 1) (i32.const 8) (i32.const 1) (i32.const 8) (i32.const 1) (i32.const 512) (i32.const 8))))
            i32.const 2)
        (func (export "call_reply") (result i32) i32.const 2048)
    )"#;
    let mut runtime = ModRuntime::default();
    let mut host = ScriptHost::new().unwrap();
    host.set_peers(runtime.peers());
    let registry = s.borrow().world().registry().clone();
    for (id, wat) in [("a", a), ("b", b)] {
        let script = host
            .load(id, wat.as_bytes(), s.clone(), registry.clone())
            .unwrap();
        runtime.add(script);
    }
    runtime
}

#[test]
fn a_mod_calls_another_and_gets_its_reply_and_its_requests() {
    let s = loaded_streamer();
    let runtime = calling_pair(&s);
    let requests = runtime.dispatch(&broken());
    let counts: Vec<(u16, u32)> = requests
        .actions
        .iter()
        .map(|a| match a {
            MachineAction::GiveItem { block, count } => (block.0, *count),
            other => panic!("{other:?}"),
        })
        .collect();
    assert_eq!(
        counts,
        vec![
            (1, 1), // `b` est chargé
            // (rien pour le mod absent « zz »)
            (3, 5),  // demandé par `b` pendant l'appel, fait comme si `a` l'avait demandé
            (4, 99), // le cycle b -> a est refusé (-1), donc 100 - 1
            (2, 2),  // la réponse « ok » : 2 octets
        ]
    );
}

#[test]
fn calls_to_missing_or_self_or_silent_mods_fail_cleanly() {
    let s = loaded_streamer();
    let runtime = calling_pair(&s);
    // `a` n'a pas de réponse à donner (son `on_call` renvoie -1).
    let (reply, requests) = runtime.call("a", "n'importe quoi", b"");
    assert_eq!(reply, None);
    assert!(requests.actions.is_empty());
    assert_eq!(runtime.call("absent", "x", b"").0, None);
    let (reply, _) = runtime.call("b", "ping", b"");
    assert_eq!(reply, Some(b"ok".to_vec()));
}

#[test]
fn only_valid_command_names_are_registered() {
    let s = loaded_streamer();
    // Dans `init` : « bon_nom » est accepté, « Mauvais » (majuscule), « a b » (espace),
    // « 1x » (chiffre en tête) et un doublon sont refusés.
    let wat = r#"(module
        (import "voxel" "register_command" (func $reg (param i32 i32 i32 i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "bon_nom")
        (data (i32.const 16) "Mauvais")
        (data (i32.const 32) "a b")
        (data (i32.const 48) "1x")
        (data (i32.const 64) "aide")
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 4096)
        (func (export "mod_init")
            (call $reg (i32.const 0) (i32.const 7) (i32.const 64) (i32.const 4))
            (call $reg (i32.const 16) (i32.const 7) (i32.const 64) (i32.const 4))
            (call $reg (i32.const 32) (i32.const 3) (i32.const 64) (i32.const 4))
            (call $reg (i32.const 48) (i32.const 2) (i32.const 64) (i32.const 4))
            (call $reg (i32.const 0) (i32.const 7) (i32.const 64) (i32.const 4)))
    )"#;
    let script = load(wat, &s).unwrap();
    assert_eq!(
        script.commands(),
        [("bon_nom".to_string(), "aide".to_string())]
    );
}

#[test]
fn quest_signals_belong_to_the_calling_mod_and_quest_done_reads_the_book() {
    let s = loaded_streamer();
    let registry = s.borrow().world().registry().clone();
    // À `QuestCompleted` (événement 8, dont les données sont l'identifiant de la quête) : le mod
    // envoie « ok_name » (accepté), « Bad:Name » (refusé) puis donne `1` objet en nombre
    // 5 + `quest_done(quête de l'événement)`.
    let wat = r#"(module
        (import "voxel" "subscribe" (func $subscribe (param i32)))
        (import "voxel" "give_item" (func $give (param i32 i32)))
        (import "voxel" "quest_signal" (func $signal (param i32 i32) (result i32)))
        (import "voxel" "quest_done" (func $done (param i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "ok_name")
        (data (i32.const 16) "Bad:Name")
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
        (func (export "mod_init") (call $subscribe (i32.const 8)))
        (func (export "on_event") (param $kind i32) (param $ptr i32) (param $len i32)
            (call $give
                (call $signal (i32.const 0) (i32.const 7))
                (i32.add
                    (call $done (local.get $ptr) (local.get $len))
                    (i32.add (call $signal (i32.const 16) (i32.const 8)) (i32.const 5)))))
    )"#;
    let event = ModEvent::QuestCompleted {
        quest: "test:chapter/quest".into(),
    };
    for (done, count) in [(false, 5), (true, 6)] {
        let mut host = ScriptHost::new().unwrap();
        let shared = crate::player::SharedQuests::default();
        if done {
            shared.borrow_mut().insert("test:chapter/quest".into());
        }
        host.set_quests_done(shared);
        let mut script = host
            .load("test", wat.as_bytes(), s.clone(), registry.clone())
            .unwrap();
        let requests = script.send_event(&event).unwrap();
        assert_eq!(
            requests.actions,
            vec![
                // L'espace de noms est celui du mod, jamais celui que le script voudrait.
                MachineAction::QuestSignal {
                    id: "test:ok_name".into()
                },
                MachineAction::GiveItem {
                    block: BlockId(1),
                    count
                },
            ]
        );
    }
    assert!(super::host::valid_signal_name("a-b.c/d_1"));
    assert!(!super::host::valid_signal_name(""));
    assert!(!super::host::valid_signal_name("A"));
    assert!(!super::host::valid_signal_name("a:b"));
    assert!(!super::host::valid_signal_name(&"a".repeat(65)));
}

/// Les scripts compilés avant les appels de quêtes (`quest_signal`, `quest_done`) n'importent
/// pas ces fonctions : ils se chargent toujours (l'hôte en définit plus qu'ils n'en demandent).
#[test]
fn scripts_compiled_before_the_quest_calls_still_load() {
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry =
        Arc::new(BlockRegistry::load(&root.join("assets"), Some(&root.join("mods"))).unwrap());
    let s = streamer_with(TerrainGenerator::with_registry(7, registry.clone()).unwrap());
    let mut loaded = 0;
    for id in ["example", "forge", "mecanique", "entrepot", "donjons"] {
        let bytes = std::fs::read(root.join(format!("mods/{id}/{id}.wasm"))).unwrap();
        // Ces scripts ont été compilés avec un SDK qui ne connaissait pas ces appels.
        assert!(
            !String::from_utf8_lossy(&bytes).contains("quest_signal"),
            "{id} : doit rester un ancien script pour ce test"
        );
        ScriptHost::new()
            .unwrap()
            .load(id, &bytes, s.clone(), registry.clone())
            .unwrap_or_else(|e| panic!("{id} : {e:#}"));
        loaded += 1;
    }
    assert_eq!(loaded, 5);
}

#[test]
fn a_script_breaks_blocks_and_handles_items_on_the_ground() {
    use crate::ground::{GroundItem, SharedGround};
    let s = loaded_streamer();
    let registry = s.borrow().world().registry().clone();
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let items = Arc::new(
        engine_voxel::ItemRegistry::load_mods(&registry, &root.join("assets"), &[]).unwrap(),
    );
    let stone = registry.id("core:stone").unwrap();
    let bedrock = registry.id("core:bedrock").unwrap();
    let wheat = registry.id("core:wheat_3").unwrap();
    for (x, block) in [
        (0, stone),
        (1, bedrock),
        (2, BlockId::AIR),
        (3, stone),
        (4, wheat),
    ] {
        assert!(s.borrow_mut().set_block(IVec3::new(x, 100, 0), block));
    }
    // Chaque résultat revient comme un nombre d'objets donnés (plus un : zéro ne donne rien).
    let report =
        |call: String| format!("(call $give_item (i32.const 1) (i32.add (i32.const 1) {call}))");
    let broke = |grid: i32, x: i32, tier: i32| {
        report(format!(
            "(call $break (i32.const {grid}) (i32.const {x}) (i32.const 100) (i32.const 0) (i32.const {tier}) (i32.const 0) (i32.const 99) (i32.const 0))"
        ))
    };
    let take = |count: i32| {
        report(format!(
            "(call $take (i32.const 0) (i32.const 100) (i32.const 0) (f32.const 2) (i32.const 0) (i32.const 9) (i32.const {count}))"
        ))
    };
    let harvest = |x: i32| {
        report(format!(
            "(call $harvest (i32.const 0) (i32.const {x}) (i32.const 100) (i32.const 0) (i32.const 0) (i32.const 99) (i32.const 0))"
        ))
    };
    let calls = [
        broke(0, 3, 0),  // la pioche demandée est trop faible
        broke(0, 0, 3),  // la pierre
        broke(0, 0, 3),  // déjà demandée
        broke(0, 1, 9),  // le socle
        broke(0, 2, 9),  // de l'air
        broke(7, 0, 9),  // une grille inconnue
        report("(call $drop (i32.const 0) (i32.const 0) (i32.const 100) (i32.const 0) (i32.const 0) (i32.const 9) (i32.const 150))".into()),
        take(7),
        take(10),
        report("(call $list (i32.const 0) (i32.const 100) (i32.const 0) (f32.const 2) (i32.const 64) (i32.const 64))".into()),
        // La dureté de la pierre (1,5) en dixièmes, puis celle d'un bloc qui n'existe pas (−1).
        report(format!(
            "(i32.trunc_f32_s (f32.mul (call $hardness (i32.const {})) (f32.const 10)))",
            stone.0
        )),
        report("(i32.trunc_f32_s (f32.neg (call $hardness (i32.const 60000))))".into()),
        harvest(4), // le blé mûr
        harvest(4), // déjà demandé
        harvest(0), // la pierre n'a rien à récolter
    ];
    let wat = format!(
        r#"(module
        (import "voxel" "subscribe" (func $subscribe (param i32)))
        (import "voxel" "give_item" (func $give_item (param i32 i32)))
        (import "voxel" "break_block" (func $break (param i32 i32 i32 i32 i32 i32 i32 i32) (result i32)))
        (import "voxel" "harvest_block" (func $harvest (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
        (import "voxel" "block_hardness" (func $hardness (param i32) (result f32)))
        (import "voxel" "drop_item" (func $drop (param i32 i32 i32 i32 i32 i32 i32) (result i32)))
        (import "voxel" "ground_items" (func $list (param i32 i32 i32 f32 i32 i32) (result i32)))
        (import "voxel" "take_ground_items" (func $take (param i32 i32 i32 f32 i32 i32 i32) (result i32)))
        (memory (export "memory") 1)
        (data (i32.const 0) "core:coal")
        (func (export "sdk_alloc") (param i32) (result i32) i32.const 1024)
        (func (export "mod_init") (call $subscribe (i32.const 1)))
        (func (export "on_event") (param i32 i32 i32) {})
    )"#,
        calls.join("\n")
    );
    let mut host = ScriptHost::new().unwrap();
    host.set_content(ModContent {
        items,
        ..Default::default()
    });
    let ground = SharedGround::default();
    let pile = |id, x: f32| GroundItem {
        id,
        position: Vec3::new(x, 100.5, 0.5),
        item: "core:coal".into(),
        count: 5,
    };
    *ground.borrow_mut() = vec![pile(1, 0.5), pile(2, 1.5), pile(3, 30.5)];
    host.set_ground(ground.clone());
    let mut script = host
        .load("sol", wat.as_bytes(), s.clone(), registry)
        .unwrap();
    let actions = script.send_event(&broken()).unwrap().actions;

    let reports: Vec<u32> = actions
        .iter()
        .filter_map(|a| match a {
            MachineAction::GiveItem { count, .. } => Some(count - 1),
            _ => None,
        })
        .collect();
    // 150 charbons lâchés, 7 puis 3 ramassés ; plus rien à portée à lister.
    assert_eq!(reports, [0, 1, 0, 0, 0, 0, 150, 7, 3, 0, 15, 1, 1, 0, 0]);
    let mined: Vec<IVec3> = actions
        .iter()
        .filter_map(|a| match a {
            MachineAction::MineBlock { pos, .. } => Some(*pos),
            _ => None,
        })
        .collect();
    assert_eq!(mined, [IVec3::new(0, 100, 0)]);
    let harvested = MachineAction::Harvest {
        pos: IVec3::new(4, 100, 0),
        block: wheat,
        drops_at: IVec3::new(0, 99, 0),
    };
    assert_eq!(actions.iter().filter(|a| **a == harvested).count(), 1);
    let dropped: Vec<u32> = actions
        .iter()
        .filter_map(|a| match a {
            MachineAction::DropStack { count, .. } => Some(*count),
            _ => None,
        })
        .collect();
    assert_eq!(dropped, [64, 64, 22]);
    let taken: Vec<(u64, u32)> = actions
        .iter()
        .filter_map(|a| match a {
            MachineAction::TakeDrop { drop, count } => Some((*drop, *count)),
            _ => None,
        })
        .collect();
    assert_eq!(taken, [(1, 5), (2, 2), (2, 3)]);
}

/// Fermer un monde libère ses scripts, donc le monde qu'ils tiennent (pas de cycle de `Rc`).
#[test]
fn dropping_the_runtime_releases_the_world() {
    let streamer = loaded_streamer();
    let runtime = calling_pair(&streamer);
    assert!(
        Rc::strong_count(&streamer) > 1,
        "les scripts tiennent le monde"
    );
    drop(runtime);
    assert_eq!(Rc::strong_count(&streamer), 1, "le monde doit être libéré");
}
