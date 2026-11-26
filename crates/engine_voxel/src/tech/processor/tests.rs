use std::cell::RefCell;

use glam::{IVec3, Vec3};

use super::*;
use crate::block::BlockId;
use crate::grid::Grids;
use crate::streaming::{ChunkStreamer, StreamingConfig, tests::pump_until_idle};
use crate::worldgen::generator::TerrainGenerator;

const BLOCKS: &str = r#"[
    (id: "test:source", name: "Source", color: (1,1,1),
        kinetic: (links: [ShaftOn([PosY])], capacity: 8.0)),
    (id: "test:mill", name: "Meule", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([NegY])], impact: 3.0), processor: (recipes: "mill")),
    (id: "test:mixer", name: "Cuve", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([NegY])], impact: 3.0),
        processor: (recipes: "mix", inputs: 2)),
    (id: "test:belt", name: "Tube", color: (1,1,1), conduit: Items),
    (id: "test:box", name: "Boîte", color: (1,1,1), ports: (outputs: [0, 1])),
]"#;

const RECIPES: &str = r#"(machines: {
    "mill": [(inputs: [("core:iron_ingot", 2)], outputs: [("core:gold_ingot", 1)], time: 1.0)],
    "mix": [
        (inputs: [("core:iron_ingot", 1)], outputs: [("core:coal", 1)], time: 1.0),
        (inputs: [("core:iron_ingot", 1), ("core:stick", 1)], outputs: [("core:gold_ingot", 1)], time: 1.0),
    ],
})"#;

const AT: IVec3 = IVec3::new(8, 100, 8);

struct Rig {
    s: RefCell<ChunkStreamer>,
    machines: Machines,
}

impl Rig {
    fn new() -> Self {
        let mut registry = (*BlockRegistry::builtin()).clone();
        registry.add_source("test", BLOCKS, "test").unwrap();
        let registry = Arc::new(registry);
        let items = Arc::new(ItemRegistry::builtin(&registry).unwrap());
        let mut recipes = MachineRecipes::default();
        recipes.add_source("test", RECIPES, "test", &items).unwrap();
        let recipes = Arc::new(recipes);
        let config = StreamingConfig {
            view_radius: 2,
            ..StreamingConfig::default()
        };
        let generator = TerrainGenerator::with_registry(7, registry.clone()).unwrap();
        let mut s = ChunkStreamer::new(generator, config);
        pump_until_idle(&mut s, Vec3::new(5.0, 40.0, 5.0));
        let mut machines = Machines::with_natives(&registry);
        machines.set_item_rules(items.clone(), recipes.clone());
        register(&mut machines, &registry, items, recipes);
        Self {
            s: RefCell::new(s),
            machines,
        }
    }

    fn id(&self, key: &str) -> BlockId {
        self.s.borrow().world().registry().id(key).expect(key)
    }

    fn place(&mut self, pos: IVec3, key: &str) {
        let block = self.id(key);
        assert!(self.s.borrow_mut().set_block(pos, block));
        self.machines.block_changed(&self.s, pos, &mut Vec::new());
    }

    fn tick(&mut self, n: usize) {
        for _ in 0..n {
            self.machines.run_tick(&self.s, &mut Vec::new());
        }
    }

    /// Une source sous la machine, qui tourne à `speed`.
    fn drive(&mut self, machine: IVec3, speed: f32) {
        let source = machine - IVec3::Y;
        if self.s.borrow().world().block(source) != self.id("test:source") {
            self.place(source, "test:source");
        }
        self.tick(2);
        self.write(source, |e| {
            e.caps_mut().kinetic.as_mut().expect("capacité").speed = speed;
        });
    }

    fn write(&self, pos: IVec3, change: impl FnOnce(&mut BlockEntity)) {
        Grids::new(&self.s)
            .write(GridPos::world(pos), change)
            .expect("état");
    }

    /// Comme un joueur : remplit une case puis réveille la machine.
    fn put(&mut self, pos: IVec3, slot: usize, item: &str, count: u32) {
        self.write(pos, |e| {
            let inventory = e.caps_mut().inventory.as_mut().expect("inventaire");
            inventory.slots[slot] = Some(ItemStack {
                item: item.to_string(),
                count,
                damage: 0,
            });
        });
        self.machines.schedule(GridPos::world(pos), 1);
    }

    fn slot(&self, pos: IVec3, slot: usize) -> Option<(String, u32)> {
        Grids::new(&self.s)
            .read(GridPos::world(pos), |e| {
                let stack = e.caps.as_ref()?.inventory.as_ref()?.slots.get(slot)?;
                stack.as_ref().map(|s| (s.item.clone(), s.count))
            })
            .flatten()
    }

    fn progress(&self, pos: IVec3) -> f32 {
        Grids::new(&self.s)
            .read(GridPos::world(pos), processor_progress)
            .expect("état")
    }
}

fn stack(item: &str, count: u32) -> Option<(String, u32)> {
    Some((item.to_string(), count))
}

#[test]
fn a_processor_works_as_fast_as_it_turns_and_sleeps_without_rotation() {
    let mut rig = Rig::new();
    rig.place(AT, "test:mill");
    rig.put(AT, 0, "core:iron_ingot", 5);
    rig.tick(40);
    assert_eq!(rig.slot(AT, 1), None, "sans rotation");
    // 32 tr/min : deux ticks de recette par tick, la recette (20 ticks) en dure 10.
    rig.drive(AT, 32.0);
    rig.tick(6);
    assert!(rig.progress(AT) > 0.0 && rig.progress(AT) < 1.0);
    rig.tick(8);
    assert_eq!(rig.slot(AT, 1), stack("core:gold_ingot", 1));
    assert_eq!(rig.slot(AT, 0), stack("core:iron_ingot", 3));
    // Un lingot seul ne suffit pas : il reste.
    rig.tick(60);
    assert_eq!(rig.slot(AT, 1), stack("core:gold_ingot", 2));
    assert_eq!(rig.slot(AT, 0), stack("core:iron_ingot", 1));
    assert_eq!(rig.machines.scheduler().pending(), 0, "plus rien à faire");
}

#[test]
fn a_full_output_stops_it_and_the_demand_follows_the_data() {
    let mut rig = Rig::new();
    rig.place(AT, "test:mill");
    rig.drive(AT, 16.0);
    rig.put(AT, 1, "core:coal", 1);
    rig.put(AT, 0, "core:iron_ingot", 2);
    rig.tick(40);
    assert_eq!(rig.slot(AT, 0), stack("core:iron_ingot", 2));
    let state = rig
        .machines
        .kinetics()
        .network_at(GridPos::world(AT))
        .expect("réseau")
        .state;
    assert_eq!(state.demand, 3.0 * 16.0);
    // Une presse sauvegardée avec une ancienne demande reprend celle des données.
    rig.write(AT, |e| {
        e.caps_mut().kinetic.as_mut().unwrap().stress_impact = 144.0;
    });
    rig.machines.blocks_loaded(&rig.s, &[AT], &mut Vec::new());
    rig.tick(3);
    let state = rig
        .machines
        .kinetics()
        .network_at(GridPos::world(AT))
        .expect("réseau")
        .state;
    assert_eq!(state.demand, 3.0 * 16.0);
}

#[test]
fn the_most_demanding_recipe_wins() {
    let mut rig = Rig::new();
    rig.place(AT, "test:mixer");
    rig.drive(AT, 16.0);
    rig.put(AT, 0, "core:stick", 1);
    rig.put(AT, 1, "core:iron_ingot", 1);
    rig.tick(30);
    assert_eq!(rig.slot(AT, 2), stack("core:gold_ingot", 1));
    assert_eq!((rig.slot(AT, 0), rig.slot(AT, 1)), (None, None));
}

#[test]
fn a_tube_never_fills_every_input_with_the_same_item() {
    let mut rig = Rig::new();
    rig.place(AT, "test:mixer");
    let feed = AT + IVec3::X * 2;
    rig.place(feed, "test:box");
    Grids::new(&rig.s).write_or_create(GridPos::world(feed), |e| {
        e.caps_mut().inventory = Some(Inventory::new(2));
    });
    // Plus d'une pile de fer : sans règle, la seconde case en prendrait.
    rig.put(feed, 0, "core:iron_ingot", 64);
    rig.put(feed, 1, "core:iron_ingot", 64);
    rig.place(AT + IVec3::X, "test:belt");
    rig.tick(400);
    assert_eq!(rig.slot(AT, 0), stack("core:iron_ingot", 64));
    assert_eq!(rig.slot(AT, 1), None);
}

#[test]
fn the_data_must_be_complete() {
    for (block, why) in [
        (
            r#"(id: "test:a", name: "A", color: (1,1,1), behavior: "core:processor")"#,
            "processor:",
        ),
        (
            r#"(id: "test:a", name: "A", color: (1,1,1), processor: (recipes: "x"))"#,
            "core:processor",
        ),
        (
            r#"(id: "test:a", name: "A", color: (1,1,1), behavior: "core:processor", processor: (recipes: "x"))"#,
            "impact",
        ),
    ] {
        let mut registry = (*BlockRegistry::builtin()).clone();
        let err = registry
            .add_source("test", &format!("[{block}]"), "test")
            .unwrap_err();
        assert!(format!("{err:#}").contains(why), "{err:#}");
    }
}
