//! Test de charge des machines : `cargo bench -p engine_voxel --bench machines`.
//!
//! N horloges qui travaillent **à chaque tick** (période 1) : le pire cas, toutes les
//! machines actives en même temps. Chacune bascule sa puissance et prévient ses voisins.
//! Le budget visé : moins de 10 ms par tick pour 50 000 machines.
//!
//! Deuxième scénario, « câbles et tuyaux » : 50 000 blocs passifs avec des capacités
//! (25 000 stocks d'énergie, 25 000 réservoirs d'eau). On mesure ce que coûte leur
//! **stockage** dans les chunks, en mémoire et au moment de la sauvegarde.
//!
//! Troisième scénario, « réseaux » (phase 9c) : un réseau de N câbles, des batteries et des
//! lampes ; le coût d'un tick de réseau en régime établi, puis la reconstruction après avoir
//! cassé un câble.
//!
//! Quatrième scénario, « machines à données » : N machines à recettes entraînées par des arbres,
//! toutes au travail à chaque tick.

use criterion::{BenchmarkId, Criterion, criterion_group, criterion_main};
use std::cell::RefCell;
use std::sync::Arc;

use engine_voxel::{
    BlockEntity, BlockRegistry, Capabilities, ChunkStreamer, ChunkToSave, EnergyStorage, FluidTank,
    GridPos, Grids, ItemRegistry, ItemStack, MachineRecipes, Machines, Recipes, SaveStore,
    Smelting, StreamingConfig, TerrainGenerator, UnknownBlocks, World, register_processors,
};
use glam::{IVec3, Vec3};

/// Un monde chargé autour de l'origine.
fn loaded_world() -> ChunkStreamer {
    loaded(TerrainGenerator::new(1))
}

fn loaded(generator: TerrainGenerator) -> ChunkStreamer {
    let config = StreamingConfig {
        view_radius: 3,
        ..StreamingConfig::default()
    };
    let mut streamer = ChunkStreamer::new(generator, config);
    loop {
        streamer.update(Vec3::new(5.0, 60.0, 5.0));
        while streamer.next_event().is_some() {}
        if streamer.is_idle() {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    streamer
}

/// Les positions d'une grille dans le ciel : une case sur deux, 48 × 48 par étage.
fn grid_positions(n: usize) -> Vec<IVec3> {
    let mut out = Vec::with_capacity(n);
    'fill: for y in (64..160).step_by(2) {
        for x in (-48..48).step_by(2) {
            for z in (-48..48).step_by(2) {
                if out.len() == n {
                    break 'fill;
                }
                out.push(IVec3::new(x, y, z));
            }
        }
    }
    assert_eq!(out.len(), n, "pas assez de place pour {n} blocs");
    out
}

fn factory(n: usize) -> (RefCell<ChunkStreamer>, Machines) {
    let streamer = loaded_world();
    let registry = streamer.world().registry().clone();
    let clock = registry.id("core:clock").unwrap();
    let mut machines = Machines::with_natives(&registry);
    let mut actions = Vec::new();
    let streamer = RefCell::new(streamer);
    for pos in grid_positions(n) {
        streamer.borrow_mut().set_block_raw(pos, clock);
        // Période 1 : l'horloge travaille à chaque tick.
        streamer.borrow_mut().set_block_entity(
            pos,
            Some(BlockEntity {
                data: vec![1],
                ..Default::default()
            }),
        );
        machines.block_changed(&streamer, pos, &mut actions);
    }
    (streamer, machines)
}

fn bench(c: &mut Criterion) {
    let mut group = c.benchmark_group("tick de machines");
    group.sample_size(20);
    for n in [10_000, 50_000, 100_000] {
        let (streamer, mut machines) = factory(n);
        let mut actions = Vec::new();
        // Un premier tick : toutes les horloges sont programmées pour le suivant.
        machines.run_tick(&streamer, &mut actions);
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            b.iter(|| {
                let report = machines.run_tick(&streamer, &mut actions);
                assert_eq!(report.scheduled, n);
            })
        });
    }
    group.finish();
}

/// Un câble (un stock d'énergie) ou un tuyau (un réservoir d'eau à moitié plein).
fn conduit(i: usize) -> BlockEntity {
    let mut caps = Capabilities::default();
    if i.is_multiple_of(2) {
        let mut energy = EnergyStorage::new(1000, 100);
        energy.amount = 500;
        caps.energy = Some(energy);
    } else {
        let mut tank = FluidTank::new(1000);
        tank.fill(None, "core:water", 500, false);
        caps.tanks.push(tank);
    }
    BlockEntity {
        caps: Some(Box::new(caps)),
        ..Default::default()
    }
}

fn conduits(c: &mut Criterion) {
    const N: usize = 50_000;
    let mut streamer = loaded_world();
    let glass = streamer.world().registry().id("core:glass").unwrap();
    let positions = grid_positions(N);
    for (i, &pos) in positions.iter().enumerate() {
        streamer.set_block_raw(pos, glass);
        streamer.set_block_entity(pos, Some(conduit(i)));
    }

    // La mémoire, estimée : l'entrée de la table du chunk (clé + état, plus ~1 octet de
    // contrôle), la boîte des capacités, et ce qu'elles allouent (réservoir, nom du fluide).
    let entry = size_of::<(u16, BlockEntity)>() + 1;
    let caps = size_of::<Capabilities>();
    let tank = size_of::<FluidTank>() + "core:water".len();
    let total = N * (entry + caps) + N / 2 * tank;
    eprintln!(
        "{N} câbles et tuyaux : ~{} Kio en mémoire ({} octets par bloc en moyenne : entrée {entry}, capacités {caps}, réservoir {tank})",
        total / 1024,
        total / N
    );

    let chunks: Vec<IVec3> = {
        let mut set: Vec<IVec3> = positions.iter().map(|&p| World::split(p).0).collect();
        set.sort_by_key(|p| p.to_array());
        set.dedup();
        set
    };
    let to_save: Vec<ChunkToSave> = chunks
        .iter()
        .map(|&pos| ChunkToSave {
            pos,
            chunk: streamer.world().chunk_arc(pos).unwrap(),
            unknown: UnknownBlocks::new(),
        })
        .collect();
    let registry = streamer.world().registry().clone();
    let dir = std::env::temp_dir().join(format!("voxel-bench-conduits-{}", std::process::id()));
    let store = SaveStore::open(&dir).unwrap();
    let report = store.save_chunks(&to_save, &registry).unwrap();
    eprintln!(
        "sauvegarde : {} chunks, {} régions, {} Kio sur disque",
        report.chunks,
        report.regions,
        report.bytes / 1024
    );

    let mut group = c.benchmark_group("câbles et tuyaux");
    group.sample_size(10);
    group.bench_function(BenchmarkId::new("sauvegarde", N), |b| {
        b.iter(|| store.save_chunks(&to_save, &registry).unwrap())
    });
    group.finish();
    let _ = std::fs::remove_dir_all(dir);
}

/// Un réseau de `n` câbles (des rangées reliées par une colonne), une batterie chargée et une
/// lampe électrique tous les 20 câbles.
fn grid_network(n: usize) -> (RefCell<ChunkStreamer>, Machines, Vec<IVec3>) {
    let streamer = loaded_world();
    let registry = streamer.world().registry().clone();
    let (cable, battery, lamp) = (
        registry.id("core:cable").unwrap(),
        registry.id("core:battery").unwrap(),
        registry.id("core:power_lamp").unwrap(),
    );
    let mut machines = Machines::with_natives(&registry);
    let mut actions = Vec::new();
    let streamer = RefCell::new(streamer);
    let mut cables = Vec::new();
    // Des étages de 40 rangées de 100 câbles, tous les 2 blocs, reliés par une colonne.
    let per_layer = 100 * 40;
    let y = 100;
    for i in 0..n {
        let (layer, row, x) = (i / per_layer, (i % per_layer) / 100, (i % 100) as i32);
        let pos = IVec3::new(x - 50, y + layer as i32 * 2, row as i32 * 2 - 40);
        assert!(
            streamer.borrow_mut().set_block_raw(pos, cable),
            "hors du monde chargé"
        );
        machines.block_changed(&streamer, pos, &mut actions);
        cables.push(pos);
        // Une colonne à x = -50 relie les rangées, puis les étages.
        let link = if x == 0 && row > 0 {
            Some(pos - IVec3::Z)
        } else if x == 0 && row == 0 && layer > 0 {
            Some(pos - IVec3::Y)
        } else {
            None
        };
        if let Some(link) = link {
            streamer.borrow_mut().set_block_raw(link, cable);
            machines.block_changed(&streamer, link, &mut actions);
        }
        if i % 250 == 5 {
            let up = pos + IVec3::Y;
            streamer.borrow_mut().set_block_raw(up, lamp);
            machines.block_changed(&streamer, up, &mut actions);
        }
    }
    let source = IVec3::new(-51, y, -40);
    streamer.borrow_mut().set_block_raw(source, battery);
    machines.block_changed(&streamer, source, &mut actions);
    streamer.borrow_mut().set_block_entity(
        source,
        Some(BlockEntity {
            caps: Some(Box::new(Capabilities {
                energy: Some(EnergyStorage {
                    amount: 90_000,
                    ..EnergyStorage::new(100_000, 2_000)
                }),
                ..Default::default()
            })),
            ..Default::default()
        }),
    );
    (streamer, machines, cables)
}

fn networks(c: &mut Criterion) {
    let mut group = c.benchmark_group("réseaux");
    group.sample_size(20);
    for n in [1_000, 10_000, 50_000] {
        let (streamer, mut machines, cables) = grid_network(n);
        let mut actions = Vec::new();
        // Le premier tick construit le réseau.
        let start = std::time::Instant::now();
        machines.run_tick(&streamer, &mut actions);
        eprintln!(
            "{n} câbles : construction du réseau en {:.1} ms ({:?})",
            start.elapsed().as_secs_f64() * 1000.0,
            machines.networks().stats()
        );
        group.bench_function(BenchmarkId::new("tick", n), |b| {
            b.iter(|| machines.run_tick(&streamer, &mut actions))
        });
        // Casser un câble au milieu : reconstruction des deux morceaux, puis le remettre.
        let middle = cables[n / 2];
        let cable = streamer
            .borrow()
            .world()
            .registry()
            .id("core:cable")
            .unwrap();
        group.bench_function(BenchmarkId::new("casser et remettre un câble", n), |b| {
            b.iter(|| {
                streamer
                    .borrow_mut()
                    .set_block_raw(middle, engine_voxel::BlockId::AIR);
                machines.block_changed(&streamer, middle, &mut actions);
                machines.run_tick(&streamer, &mut actions);
                streamer.borrow_mut().set_block_raw(middle, cable);
                machines.block_changed(&streamer, middle, &mut actions);
                machines.run_tick(&streamer, &mut actions);
            })
        });
    }
    group.finish();
}

const PROCESSOR_BLOCKS: &str = r#"[
    (id: "bench:motor", name: "Moteur", color: (1,1,1),
        kinetic: (links: [ShaftOn([PosX])], capacity: 1000.0)),
    (id: "bench:mill", name: "Meule", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([PosX, NegX])], impact: 3.0),
        processor: (recipes: "mill", outputs: 2)),
]"#;

/// Cinq recettes, comme la meule de Mécanique ; assez longues pour ne jamais finir pendant la
/// mesure, qui paie donc à chaque tick le choix de la recette et l'avancement.
const PROCESSOR_RECIPES: &str = r#"(machines: { "mill": [
    (inputs: [("core:raw_iron", 1)], outputs: [("core:iron_ingot", 1)], time: 100000.0),
    (inputs: [("core:raw_copper", 1)], outputs: [("core:copper_ingot", 1)], time: 100000.0),
    (inputs: [("core:raw_gold", 1)], outputs: [("core:gold_ingot", 1)], time: 100000.0),
    (inputs: [("core:cobblestone", 1)], outputs: [("core:gravel", 1)], time: 100000.0),
    (inputs: [("core:gravel", 1)], outputs: [("core:sand", 1)],
        extras: [("core:flint", 1, 0.25)], time: 100000.0),
] })"#;

/// `n` machines en rangées le long d'un arbre, chaque rangée avec son moteur.
fn mills(n: usize) -> (RefCell<ChunkStreamer>, Machines) {
    const ROW: usize = 95;
    let mut registry = (*BlockRegistry::builtin()).clone();
    registry
        .add_source("bench", PROCESSOR_BLOCKS, "bench")
        .unwrap();
    let registry = Arc::new(registry);
    let items = Arc::new(ItemRegistry::builtin(&registry).unwrap());
    let mut recipes = MachineRecipes::default();
    recipes
        .add_source("bench", PROCESSOR_RECIPES, "bench", &items)
        .unwrap();
    let recipes = Arc::new(recipes);
    let smelting = Arc::new(Smelting::builtin(&items).unwrap());
    let generator = TerrainGenerator::with_registry(1, registry.clone()).unwrap();
    let streamer = RefCell::new(loaded(generator));
    let mut machines = Machines::with_natives(&registry);
    machines.set_item_rules(items.clone(), recipes.clone());
    let crafting = Arc::new(Recipes::default());
    register_processors(
        &mut machines,
        &registry,
        items,
        recipes,
        smelting,
        crafting,
        Arc::default(),
    );
    let (motor, mill) = (
        registry.id("bench:motor").unwrap(),
        registry.id("bench:mill").unwrap(),
    );
    let mut actions = Vec::new();
    let mut placed = Vec::new();
    let mut motors = Vec::new();
    let rows = (64..160)
        .step_by(2)
        .flat_map(|y| (-48..48).step_by(2).map(move |z| IVec3::new(-48, y, z)))
        .take(n.div_ceil(ROW));
    for start in rows {
        streamer.borrow_mut().set_block_raw(start, motor);
        machines.block_changed(&streamer, start, &mut actions);
        motors.push(start);
        for x in 1..=ROW.min(n - placed.len()) {
            let pos = start + IVec3::X * x as i32;
            streamer.borrow_mut().set_block_raw(pos, mill);
            machines.block_changed(&streamer, pos, &mut actions);
            placed.push(pos);
        }
    }
    assert_eq!(placed.len(), n);
    for _ in 0..3 {
        machines.run_tick(&streamer, &mut actions);
    }
    let grids = Grids::new(&streamer);
    for &pos in &motors {
        grids.write(GridPos::world(pos), |e| {
            e.caps_mut().kinetic.as_mut().unwrap().speed = 16.0;
        });
    }
    for &pos in &placed {
        grids.write(GridPos::world(pos), |e| {
            let inventory = e.caps_mut().inventory.as_mut().unwrap();
            inventory.slots[0] = Some(ItemStack {
                item: "core:gravel".to_string(),
                count: 64,
                damage: 0,
            });
        });
        machines.schedule(GridPos::world(pos), 1);
    }
    for _ in 0..3 {
        machines.run_tick(&streamer, &mut actions);
    }
    (streamer, machines)
}

fn processors(c: &mut Criterion) {
    let mut group = c.benchmark_group("tick de machines à données");
    group.sample_size(20);
    for n in [1_000, 10_000] {
        let (streamer, mut machines) = mills(n);
        let mut actions = Vec::new();
        group.bench_function(BenchmarkId::from_parameter(n), |b| {
            b.iter(|| {
                let report = machines.run_tick(&streamer, &mut actions);
                assert_eq!(report.scheduled, n);
            })
        });
    }
    group.finish();
}

criterion_group!(benches, bench, conduits, networks, processors);
criterion_main!(benches);
