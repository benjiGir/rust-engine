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
    (id: "test:basin", name: "Cuve", color: (1,1,1), behavior: "core:processor",
        processor: (inputs: 2, outputs: 2, fluid_input: 1000, fluid_output: 1000)),
    (id: "test:stirrer", name: "Pales", color: (1,1,1),
        kinetic: (links: [ShaftOn([PosY])], impact: 4.0), head: (recipes: "stir")),
    (id: "test:motor", name: "Moteur", color: (1,1,1),
        kinetic: (links: [ShaftOn([NegY])], capacity: 8.0)),
    (id: "test:hearth", name: "Foyer", color: (1,1,1), heat: 1),
    (id: "test:stove", name: "Poêle", color: (1,1,1), behavior: "core:burner",
        states: [Facing4], boxes: [(from: (0, 0, 0), to: (16, 12, 16))], burner: (lit: "stove_lit")),
    (id: "test:stove_lit", name: "Poêle", color: (1,1,1), behavior: "core:burner", heat: 1,
        states: [Facing4], boxes: [(from: (0, 0, 0), to: (16, 12, 16))], burner: (unlit: "stove"), placeable: false),
    (id: "test:pipe", name: "Tuyau", color: (1,1,1), conduit: Fluid),
    (id: "test:cask", name: "Tonneau", color: (1,1,1)),
]"#;

const RECIPES: &str = r#"(machines: {
    "mill": [
        (inputs: [("core:iron_ingot", 2)], outputs: [("core:gold_ingot", 1)], time: 1.0),
        (inputs: [("core:stick", 1)], extras: [("core:coal", 1, 0.5)], time: 0.05),
    ],
    "stir": [
        (inputs: [("core:iron_ingot", 1)], fluid_inputs: [("core:water", 250)],
            outputs: [("core:gold_ingot", 1)], time: 0.5),
        (inputs: [("core:iron_ingot", 1)], fluid_inputs: [("core:water", 250)], heat: 1,
            fluid_outputs: [("core:lava", 100)], time: 0.5),
    ],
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
        let smelting = Arc::new(Smelting::builtin(&items).unwrap());
        register(&mut machines, &registry, items, recipes, smelting);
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

/// Une cuve en `AT`, des pales et un moteur au-dessus, qui tournent à 16 tr/min.
fn basin() -> Rig {
    let mut rig = Rig::new();
    rig.place(AT, "test:basin");
    rig.place(AT + IVec3::Y, "test:stirrer");
    let motor = AT + IVec3::Y * 2;
    rig.place(motor, "test:motor");
    rig.tick(2);
    rig.write(motor, |e| {
        e.caps_mut().kinetic.as_mut().expect("capacité").speed = 16.0;
    });
    rig
}

impl Rig {
    fn tank(&self, pos: IVec3, tank: usize) -> Option<(String, u32)> {
        Grids::new(&self.s)
            .read(GridPos::world(pos), |e| {
                let tank = e.caps.as_ref()?.tanks.get(tank)?;
                Some((tank.fluid.clone()?, tank.amount))
            })
            .flatten()
    }

    fn block(&self, pos: IVec3) -> BlockId {
        self.s.borrow().world().block(pos)
    }

    fn pour(&mut self, pos: IVec3, fluid: &str, amount: u32) {
        self.write(pos, |e| {
            e.caps_mut().tanks[0].fill(None, fluid, amount, false);
        });
        self.machines.schedule(GridPos::world(pos), 1);
    }
}

#[test]
fn a_head_gives_a_basin_its_recipes_and_its_speed() {
    let mut rig = basin();
    rig.put(AT, 0, "core:iron_ingot", 3);
    rig.tick(30);
    assert_eq!(rig.slot(AT, 2), None, "sans eau");
    rig.pour(AT, "core:water", 600);
    rig.tick(60);
    // Deux fois 250 mB ; il reste 100 mB, pas assez pour une troisième.
    assert_eq!(rig.slot(AT, 2), stack("core:gold_ingot", 2));
    assert_eq!(rig.tank(AT, 0), Some(("core:water".into(), 100)));
    // Sans les pales, la cuve ne fait plus rien.
    rig.place(AT + IVec3::Y, "core:air");
    rig.pour(AT, "core:water", 500);
    rig.tick(60);
    assert_eq!(rig.slot(AT, 0), stack("core:iron_ingot", 1));
}

#[test]
fn heat_unlocks_the_more_demanding_recipe() {
    let mut rig = basin();
    rig.place(AT - IVec3::Y, "test:hearth");
    rig.put(AT, 0, "core:iron_ingot", 1);
    rig.pour(AT, "core:water", 250);
    rig.tick(30);
    assert_eq!(rig.slot(AT, 2), None);
    assert_eq!(rig.tank(AT, 1), Some(("core:lava".into(), 100)));
}

#[test]
fn a_pipe_fills_the_input_tank_and_drains_the_output_one() {
    let mut rig = basin();
    let cask = AT + IVec3::X * 2;
    rig.place(cask, "test:cask");
    Grids::new(&rig.s).write_or_create(GridPos::world(cask), |e| {
        let mut tank = FluidTank::new(4000);
        tank.fill(None, "core:water", 4000, false);
        tank.sides = Sides::ALL.with_io(Io::Out);
        e.caps_mut().tanks.push(tank);
    });
    rig.place(AT + IVec3::X, "test:pipe");
    rig.tick(40);
    assert_eq!(rig.tank(AT, 0), Some(("core:water".into(), 1000)));
    assert_eq!(rig.tank(AT, 1), None, "rien n'entre par la sortie");
    // Un réservoir vide à la place du tonneau : il reçoit ce que la cuve a produit.
    rig.write(cask, |e| {
        let mut tank = FluidTank::new(4000);
        tank.sides = Sides::ALL.with_io(Io::In);
        e.caps_mut().tanks[0] = tank;
    });
    rig.write(AT, |e| {
        e.caps_mut().tanks[1].fill(None, "core:lava", 300, false);
    });
    rig.tick(40);
    assert_eq!(rig.tank(cask, 0), Some(("core:lava".into(), 300)));
    assert_eq!(rig.tank(AT, 1), None);
}

#[test]
fn a_chance_output_comes_some_of_the_time() {
    let mut rig = Rig::new();
    rig.place(AT, "test:mill");
    rig.drive(AT, 16.0);
    rig.put(AT, 0, "core:stick", 64);
    rig.tick(200);
    assert_eq!(rig.slot(AT, 0), None);
    let coal = rig.slot(AT, 1).map_or(0, |s| s.1);
    assert!(
        (16..=48).contains(&coal),
        "{coal} sur 64, à une chance sur deux"
    );
}

#[test]
fn a_hearth_burns_fuel_only_when_a_hot_recipe_waits() {
    let mut rig = basin();
    let (below, motor) = (AT - IVec3::Y, AT + IVec3::Y * 2);
    rig.write(motor, |e| {
        e.caps_mut().kinetic.as_mut().expect("capacité").speed = 0.0;
    });
    rig.place(below, "test:stove[facing=east]");
    rig.put(below, 0, "core:coal", 2);
    rig.tick(5);
    // Rien à chauffer : le charbon reste.
    assert_eq!(rig.slot(below, 0), stack("core:coal", 2));
    assert_eq!(rig.block(below), rig.id("test:stove[facing=east]"));
    // La recette chaude attend, mais l'outil ne tourne pas encore.
    rig.pour(AT, "core:water", 250);
    rig.put(AT, 0, "core:iron_ingot", 1);
    rig.tick(5);
    assert_eq!(rig.slot(below, 0), stack("core:coal", 2));
    rig.write(motor, |e| {
        e.caps_mut().kinetic.as_mut().expect("capacité").speed = 16.0;
    });
    rig.machines.schedule(GridPos::world(AT), 1);
    rig.tick(4);
    // Il s'allume en gardant son contenu, et un seul charbon part.
    assert_eq!(rig.block(below), rig.id("test:stove_lit[facing=east]"));
    assert_eq!(rig.slot(below, 0), stack("core:coal", 1));
    rig.tick(20);
    assert_eq!(rig.tank(AT, 1), Some(("core:lava".to_string(), 100)));
    // La recette faite, le charbon finit de brûler puis le foyer s'éteint sans en prendre un autre.
    rig.tick(1700);
    assert_eq!(rig.block(below), rig.id("test:stove[facing=east]"));
    assert_eq!(rig.slot(below, 0), stack("core:coal", 1));
}

#[test]
fn a_tube_only_brings_fuel_to_a_hearth() {
    let mut rig = Rig::new();
    rig.place(AT, "test:stove");
    let feed = AT + IVec3::X * 2;
    rig.place(feed, "test:box");
    Grids::new(&rig.s).write_or_create(GridPos::world(feed), |e| {
        e.caps_mut().inventory = Some(Inventory::new(2));
    });
    rig.put(feed, 0, "core:iron_ingot", 8);
    rig.put(feed, 1, "core:coal", 8);
    rig.place(AT + IVec3::X, "test:belt");
    rig.tick(100);
    assert_eq!(rig.slot(AT, 0), stack("core:coal", 8));
    assert_eq!(rig.slot(feed, 0), stack("core:iron_ingot", 8));
}
