use std::cell::RefCell;

use glam::{IVec3, Vec3};

use super::veins::Veins;
use super::*;
use crate::block::BlockId;
use crate::grid::Grids;
use crate::streaming::{ChunkStreamer, StreamingConfig, tests::pump_until_idle};
use crate::tech::belt::belt_load;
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
    (id: "test:side", name: "Source", color: (1,1,1),
        kinetic: (links: [ShaftOn([PosX])], capacity: 8.0)),
    (id: "test:stamp", name: "Presse", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([NegX])], impact: 3.0),
        processor: (recipes: "flat", on_carrier: true)),
    (id: "test:band", name: "Courroie", color: (1,1,1), behavior: "core:belt",
        states: [Facing4], boxes: [(from: (0, 8, 0), to: (16, 12, 16))], belt: (),
        kinetic: (links: [ShaftOn([PosX, NegX, PosZ, NegZ])], impact: 0.25)),
    (id: "test:climb", name: "Montée", color: (1,1,1), behavior: "core:belt",
        states: [Facing4], boxes: [(from: (0, 0, 0), to: (16, 12, 16))], belt: (slope: Up),
        kinetic: (links: [ShaftOn([PosX, NegX])], impact: 0.25)),
    (id: "test:derrick", name: "Derrick", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([NegX])], impact: 3.0),
        processor: (recipes: "bore", fluid_output: 1000)),
    (id: "test:depot", name: "Établi", color: (1,1,1), behavior: "core:depot"),
    (id: "test:assembler", name: "Assembleur", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([NegY])], impact: 4.0),
        processor: (grid: true, inputs: 9)),
    (id: "test:applier", name: "Poseur", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([NegX])], impact: 2.0),
        processor: (recipes: "apply", on_carrier: true)),
    (id: "test:spout", name: "Verseur", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([NegX])], impact: 2.0),
        processor: (recipes: "pour", on_carrier: true, fluid_input: 4000)),
    (id: "test:grinder", name: "Broyeur", color: (1,1,1), behavior: "core:processor",
        kinetic: (links: [ShaftOn([NegX])], impact: 3.0), processor: (recipes: "flat")),
    (id: "test:drop", name: "Goulotte", color: (1,1,1), behavior: "core:chute"),
    (id: "test:fan", name: "Soufflerie", color: (1,1,1), behavior: "core:blower",
        states: [Facing4], boxes: [(from: (0, 0, 0), to: (16, 16, 12))],
        kinetic: (links: [ShaftOn([PosZ])], impact: 2.0),
        blower: (range: 3, winds: [
            (through: Fluid("core:water"), recipes: "flat"),
            (through: Fluid("core:lava")),
            (through: Heat, recipes: "flat"),
            (through: Block("test:source"), recipes: "flat"),
            (through: Sample, recipes: "tint"),
        ])),
    (id: "test:rose", name: "Arroseur", color: (1,1,1), behavior: "core:sprinkler"),
]"#;

const RECIPES: &str = r##"(machines: {
    "tint": [
        (inputs: [("#wools", 1)], outputs: [("core:wool_red", 1)], time: 0.5, sample: "core:poppy"),
    ],
    "flat": [
        (inputs: [("core:iron_ingot", 1)], outputs: [("core:gold_ingot", 1)], time: 0.5),
        (inputs: [("core:copper_ingot", 1)], outputs: [("core:tin_ingot", 1)], time: 0.5),
    ],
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
    "apply": [
        (inputs: [("core:iron_ingot", 1), ("core:stick", 2)], outputs: [("core:gold_ingot", 1)], time: 0.5),
        (inputs: [("core:iron_ingot", 1), ("core:coal", 1)], outputs: [("core:copper_ingot", 1)], time: 0.5),
    ],
    "pour": [
        (inputs: [("core:stick", 1)], fluid_inputs: [("core:water", 250)], outputs: [("core:coal", 1)], time: 0.25),
    ],
    "bore": [
        (inputs: [("core:stick", 1)], outputs: [("core:coal", 4)], time: 0.5, vein: "coal"),
        (inputs: [("core:stick", 1)], fluid_outputs: [("core:lava", 500)], time: 0.5, vein: "magma"),
    ],
    "mix": [
        (inputs: [("core:iron_ingot", 1)], outputs: [("core:coal", 1)], time: 1.0),
        (inputs: [("core:iron_ingot", 1), ("core:stick", 1)], outputs: [("core:gold_ingot", 1)], time: 1.0),
    ],
}, sequences: [
    (input: "core:leather", partial: "core:flint", output: ("core:feather", 1), loops: 2, steps: [
        (machine: "apply", add: [("core:stick", 1)], time: 0.5),
        (machine: "flat", time: 0.5),
    ]),
])"##;

/// Du charbon sous une colonne sur deux, de la lave sous les autres : toute colonne a sa veine.
fn veins() -> Veins {
    let mut veins = Veins::default();
    veins
        .add_source(
            "test",
            r#"(veins: [(id: "coal", name: "Charbon", chance: 1000), (id: "magma", name: "Magma", chance: 1000)])"#,
            "test",
        )
        .unwrap();
    veins
}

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
        let crafting = Arc::new(Recipes::builtin(&items).unwrap());
        let veins = Arc::new(VeinField::new(7, veins()));
        register(
            &mut machines,
            &registry,
            items,
            recipes,
            smelting,
            crafting,
            veins,
        );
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
    assert_eq!(
        processor_cycles(rig.s.borrow().block_entity(AT).unwrap()),
        0
    );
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
    assert_eq!(
        processor_cycles(rig.s.borrow().block_entity(AT).unwrap()),
        2
    );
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
fn an_assembler_crafts_its_pattern_and_keeps_it() {
    let mut rig = Rig::new();
    rig.place(AT, "test:assembler");
    // Deux planches l'une au-dessus de l'autre : des bâtons.
    rig.put(AT, 1, "core:oak_planks", 3);
    rig.put(AT, 4, "core:oak_planks", 1);
    rig.drive(AT, 16.0);
    rig.tick(100);
    assert_eq!(rig.slot(AT, 9), None, "une case n'a qu'une planche");
    assert_eq!(rig.machines.scheduler().pending(), 0, "il dort");
    rig.put(AT, 4, "core:oak_planks", 3);
    rig.tick(30);
    assert!(rig.progress(AT) > 0.0 && rig.progress(AT) < 1.0);
    rig.tick(200);
    assert_eq!(rig.slot(AT, 9), stack("core:stick", 8));
    assert_eq!(rig.slot(AT, 1), stack("core:oak_planks", 1));
    assert_eq!(rig.slot(AT, 4), stack("core:oak_planks", 1));
    assert_eq!(rig.machines.scheduler().pending(), 0);
}

#[test]
fn an_assembler_waits_for_a_full_pattern_and_some_room() {
    let mut rig = Rig::new();
    rig.place(AT, "test:assembler");
    rig.drive(AT, 32.0);
    // Un motif qui ne fait rien.
    rig.put(AT, 0, "core:iron_ingot", 4);
    rig.tick(60);
    assert_eq!(rig.slot(AT, 9), None);
    // La sortie est prise par autre chose : rien n'est consommé.
    rig.write(AT, |e| {
        e.caps_mut().inventory.as_mut().unwrap().slots[0] = None;
    });
    rig.put(AT, 9, "core:coal", 1);
    rig.put(AT, 0, "core:oak_planks", 2);
    rig.put(AT, 3, "core:oak_planks", 2);
    rig.tick(60);
    assert_eq!(rig.slot(AT, 0), stack("core:oak_planks", 2));
    assert_eq!(rig.slot(AT, 9), stack("core:coal", 1));
}

#[test]
fn a_tube_only_tops_up_an_assembler_pattern_evenly() {
    let mut rig = Rig::new();
    rig.place(AT, "test:assembler");
    let feed = AT + IVec3::X * 2;
    rig.place(feed, "test:box");
    Grids::new(&rig.s).write_or_create(GridPos::world(feed), |e| {
        e.caps_mut().inventory = Some(Inventory::new(2));
    });
    rig.put(AT, 1, "core:oak_planks", 1);
    rig.put(AT, 4, "core:oak_planks", 5);
    rig.put(feed, 0, "core:oak_planks", 10);
    rig.put(feed, 1, "core:coal", 3);
    rig.place(AT + IVec3::X, "test:belt");
    rig.tick(400);
    assert_eq!(rig.slot(AT, 1), stack("core:oak_planks", 8));
    assert_eq!(rig.slot(AT, 4), stack("core:oak_planks", 8));
    for slot in [0, 2, 3, 5, 6, 7, 8] {
        assert_eq!(rig.slot(AT, slot), None, "case {slot}");
    }
    assert_eq!(
        rig.slot(feed, 1),
        stack("core:coal", 3),
        "pas dans le motif"
    );
}

#[test]
fn moving_items_by_hand_follows_the_rules_of_the_tubes() {
    fn carry(rig: &mut Rig, from: IVec3, to: IVec3, max: u32) -> u32 {
        let (from, to) = (GridPos::world(from), GridPos::world(to));
        let mut actions = Vec::new();
        rig.machines
            .context(Grids::new(&rig.s), &mut actions)
            .move_items(&[from], &[to], max)
    }
    let mut rig = Rig::new();
    let (store, mill, band) = (AT, AT + IVec3::X * 3, AT + IVec3::Z * 3);
    // Une réserve qui ne fait que donner.
    rig.place(store, "test:box");
    rig.place(mill, "test:mill");
    rig.place(band, "test:band");
    Grids::new(&rig.s).write_or_create(GridPos::world(store), |e| {
        e.caps_mut().inventory = Some(Inventory::new(2));
    });
    rig.put(store, 0, "core:coal", 5);
    rig.put(store, 1, "core:iron_ingot", 20);
    // La meule refuse le charbon : le fer passe devant.
    assert_eq!(carry(&mut rig, store, mill, 8), 8);
    assert_eq!(rig.slot(mill, 0), stack("core:iron_ingot", 8));
    assert_eq!(rig.slot(store, 0), stack("core:coal", 5));
    // On ne reprend pas ses entrées, et la réserve ne reçoit rien.
    assert_eq!(carry(&mut rig, mill, band, 8), 0);
    assert_eq!(carry(&mut rig, store, store, 8), 0);
    // Une courroie ne prend qu'une pile à la fois.
    assert_eq!(carry(&mut rig, store, band, 4), 4);
    assert_eq!(carry(&mut rig, store, band, 4), 0);
    assert_eq!(rig.slot(band, 0), stack("core:coal", 4));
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
        (
            r#"(id: "test:a", name: "A", color: (1,1,1), behavior: "core:processor", processor: (grid: true, inputs: 4), kinetic: (links: [ShaftOn([NegY])], impact: 1.0))"#,
            "grid",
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

/// Une source contre le côté ouest d'un bloc, mise à `speed`.
fn power(rig: &mut Rig, machine: IVec3, speed: f32) {
    let source = machine - IVec3::X;
    if rig.s.borrow().world().block(source) != rig.id("test:side") {
        rig.place(source, "test:side");
        rig.tick(2);
    }
    rig.write(source, |e| {
        e.caps_mut().kinetic.as_mut().expect("capacité").speed = speed;
    });
}

#[test]
fn a_machine_works_the_stack_of_the_depot_below_without_taking_it() {
    let mut rig = Rig::new();
    let press = AT + IVec3::Y;
    rig.place(AT, "test:depot");
    rig.place(press, "test:stamp");
    rig.put(AT, 0, "core:iron_ingot", 3);
    rig.tick(60);
    assert_eq!(
        rig.slot(AT, 0),
        stack("core:iron_ingot", 3),
        "sans rotation"
    );
    // 16 tr/min : une recette de 10 ticks par objet, la pile entière d'un coup.
    power(&mut rig, press, 16.0);
    rig.tick(25);
    assert_eq!(rig.slot(AT, 0), stack("core:iron_ingot", 3));
    assert!(rig.progress(press) > 0.5);
    rig.tick(12);
    assert_eq!(rig.slot(AT, 0), stack("core:gold_ingot", 3));
    assert_eq!(rig.slot(press, 0), None, "la presse n'a rien pris");
    assert_eq!(
        processor_cycles(rig.s.borrow().block_entity(press).unwrap()),
        1
    );
    // Ce qu'elle ne sait pas travailler reste tel quel.
    rig.put(AT, 0, "core:coal", 2);
    rig.tick(40);
    assert_eq!(rig.slot(AT, 0), stack("core:coal", 2));
    assert_eq!(
        processor_cycles(rig.s.borrow().block_entity(press).unwrap()),
        1
    );
}

#[test]
fn a_belt_holds_a_stack_under_a_running_machine_and_lets_the_others_pass() {
    // La machine collée à la courroie, puis une case plus haut.
    for height in [1, 2] {
        let mut rig = Rig::new();
        let press = AT + IVec3::new(1, height, 0);
        belt_line(&mut rig, press);
        let (under, arrived) = send(&mut rig, "core:iron_ingot");
        assert_eq!(under, stack("core:iron_ingot", 2), "hauteur {height}");
        assert_eq!(arrived, stack("core:gold_ingot", 2));
        let (under, arrived) = send(&mut rig, "core:coal");
        assert_eq!(under, None, "le charbon ne s'arrête pas");
        assert_eq!(arrived, stack("core:coal", 2));
        // La presse arrêtée, le fer passe aussi.
        power(&mut rig, press, 0.0);
        rig.tick(2);
        let (under, arrived) = send(&mut rig, "core:iron_ingot");
        assert_eq!(under, None);
        assert_eq!(arrived, stack("core:iron_ingot", 2));
    }
}

#[test]
fn a_machine_works_the_stack_stopped_half_way_up_a_slope() {
    let mut rig = Rig::new();
    let slope = AT + IVec3::new(1, 1, 0);
    let end = AT + IVec3::new(2, 1, 0);
    rig.place(AT, "test:band[facing=east]");
    rig.place(slope, "test:climb[facing=east]");
    rig.place(end, "test:band[facing=east]");
    let press = slope + IVec3::Y * 2;
    rig.place(press, "test:stamp");
    power(&mut rig, press, 16.0);
    power(&mut rig, AT, 16.0);
    rig.tick(2);
    put_on_belt(&mut rig, "core:iron_ingot");
    rig.tick(36);
    assert_eq!(rig.slot(slope, 0), stack("core:iron_ingot", 2));
    rig.tick(100);
    assert_eq!(rig.slot(end, 0), stack("core:gold_ingot", 2));
}

#[test]
fn an_assembly_adds_the_parts_of_the_machine_to_the_stack_below() {
    let mut rig = Rig::new();
    let applier = AT + IVec3::Y;
    rig.place(AT, "test:depot");
    rig.place(applier, "test:applier");
    power(&mut rig, applier, 16.0);
    rig.put(AT, 0, "core:iron_ingot", 3);
    // Il faut deux bâtons par lingot : cinq ne suffisent pas pour la pile.
    rig.put(applier, 0, "core:stick", 5);
    rig.tick(60);
    assert_eq!(rig.slot(AT, 0), stack("core:iron_ingot", 3));
    assert_eq!(rig.slot(applier, 0), stack("core:stick", 5));
    rig.put(applier, 0, "core:stick", 7);
    rig.tick(60);
    assert_eq!(rig.slot(AT, 0), stack("core:gold_ingot", 3));
    assert_eq!(rig.slot(applier, 0), stack("core:stick", 1));
    // La pièce chargée choisit l'assemblage.
    rig.put(AT, 0, "core:iron_ingot", 2);
    rig.put(applier, 0, "core:coal", 2);
    rig.tick(50);
    assert_eq!(rig.slot(AT, 0), stack("core:copper_ingot", 2));
    assert_eq!(rig.slot(applier, 0), None);
}

#[test]
fn a_belt_holds_a_stack_that_waits_for_its_parts() {
    let mut rig = Rig::new();
    let applier = AT + IVec3::new(1, 1, 0);
    for x in 0..4 {
        rig.place(AT + IVec3::X * x, "test:band[facing=east]");
    }
    rig.place(applier, "test:applier");
    power(&mut rig, applier, 16.0);
    power(&mut rig, AT, 16.0);
    rig.tick(2);
    put_on_belt(&mut rig, "core:iron_ingot");
    rig.tick(120);
    assert_eq!(rig.slot(AT + IVec3::X, 0), stack("core:iron_ingot", 2));
    rig.put(applier, 0, "core:coal", 2);
    rig.machines.wake(GridPos::world(applier));
    rig.tick(120);
    assert_eq!(
        rig.slot(AT + IVec3::X * 3, 0),
        stack("core:copper_ingot", 2)
    );
}

#[test]
fn an_assembly_line_passes_a_stack_from_machine_to_machine() {
    let mut rig = Rig::new();
    for x in 0..6 {
        rig.place(AT + IVec3::X * x, "test:band[facing=east]");
    }
    let applier = AT + IVec3::new(1, 2, 0);
    let press = AT + IVec3::new(3, 2, 0);
    rig.place(applier, "test:applier");
    rig.place(press, "test:stamp");
    power(&mut rig, applier, 12.0);
    power(&mut rig, press, 12.0);
    power(&mut rig, AT, 12.0);
    rig.tick(2);
    rig.put(applier, 0, "core:coal", 2);
    put_on_belt(&mut rig, "core:iron_ingot");
    rig.tick(600);
    assert_eq!(rig.slot(AT + IVec3::X * 5, 0), stack("core:tin_ingot", 2));
}

#[test]
fn a_sequence_keeps_its_count_in_the_unfinished_item_until_the_last_step() {
    let mut rig = Rig::new();
    let (applier, stamp) = (AT + IVec3::Y, AT + IVec3::Y);
    rig.place(AT, "test:depot");
    let held = |rig: &Rig| {
        let s = rig.s.borrow();
        let entity = s.block_entity(AT)?;
        let stack = belt_load(entity)?;
        Some((stack.item.clone(), stack.count, stack.damage))
    };
    let partial = |damage| Some(("core:flint".to_string(), 3, damage));
    rig.put(AT, 0, "core:leather", 3);
    // Deux tours : poseur, presse, poseur, presse.
    for round in 0..2 {
        rig.place(applier, "test:applier");
        rig.put(applier, 0, "core:stick", 3);
        power(&mut rig, applier, 16.0);
        rig.tick(60);
        assert_eq!(held(&rig), partial(2 * round + 1));
        // Le poseur ne refait pas son étape : ce n'est pas à lui.
        rig.put(applier, 0, "core:stick", 3);
        rig.tick(60);
        assert_eq!(held(&rig), partial(2 * round + 1));
        rig.place(applier, "core:air");
        rig.place(stamp, "test:stamp");
        power(&mut rig, stamp, 16.0);
        rig.tick(60);
        let expected = if round == 0 {
            partial(2)
        } else {
            Some(("core:feather".to_string(), 3, 0))
        };
        assert_eq!(held(&rig), expected);
        rig.place(stamp, "core:air");
    }
}

#[test]
fn a_spout_pours_its_tank_on_the_stack_below_and_fills_buckets() {
    let mut rig = Rig::new();
    let spout = AT + IVec3::Y;
    rig.place(AT, "test:depot");
    rig.place(spout, "test:spout");
    let tank = |rig: &mut Rig, fluid: &str, amount| {
        rig.write(spout, |e| {
            let tank = &mut e.caps_mut().tanks[0];
            tank.fluid = Some(fluid.to_string());
            tank.amount = amount;
        });
        rig.machines.wake(GridPos::world(spout));
    };
    let left = |rig: &Rig| {
        let s = rig.s.borrow();
        let tanks = &s.block_entity(spout)?.caps.as_ref()?.tanks;
        Some(tanks.first()?.amount)
    };
    power(&mut rig, spout, 16.0);
    // Réservoir vide : la pile attend.
    rig.put(AT, 0, "core:stick", 3);
    rig.tick(40);
    assert_eq!(rig.slot(AT, 0), stack("core:stick", 3));
    // De quoi en verser deux : ils vont dans la machine, le troisième attend.
    tank(&mut rig, "core:water", 600);
    rig.tick(60);
    assert_eq!(rig.slot(AT, 0), stack("core:stick", 1));
    assert_eq!(rig.slot(spout, 1), stack("core:coal", 2));
    assert_eq!(left(&rig), Some(100));
    // Le dernier remplace la pile sur place.
    tank(&mut rig, "core:water", 250);
    rig.tick(60);
    assert_eq!(rig.slot(AT, 0), stack("core:coal", 1));
    assert_eq!(left(&rig), Some(0));
    // Un seau vide en ressort plein, de n'importe quel liquide.
    rig.write(AT, |e| {
        e.caps_mut().inventory.as_mut().unwrap().slots[0] = None
    });
    rig.put(AT, 0, "core:bucket", 1);
    tank(&mut rig, "core:lava", 1500);
    rig.tick(60);
    assert_eq!(rig.slot(AT, 0), stack("core:lava_bucket", 1));
    assert_eq!(left(&rig), Some(500));
    let s = rig.s.borrow();
    let full = belt_load(s.block_entity(AT).unwrap()).unwrap();
    assert!(full.damage > 0, "le seau garde sa quantité");
}

#[test]
fn a_stack_goes_on_when_the_machine_above_it_is_removed() {
    let mut rig = Rig::new();
    let press = AT + IVec3::new(1, 2, 0);
    belt_line(&mut rig, press);
    put_on_belt(&mut rig, "core:iron_ingot");
    rig.tick(30);
    assert_eq!(rig.slot(AT + IVec3::X, 0), stack("core:iron_ingot", 2));
    // La courroie n'est pas voisine de la presse : elle s'en aperçoit seule.
    rig.place(press, "core:air");
    rig.tick(80);
    assert_eq!(rig.slot(AT + IVec3::X * 3, 0), stack("core:iron_ingot", 2));
}

/// Quatre courroies vers l'est et une presse en `press`, au-dessus de la deuxième, tout en
/// marche.
fn belt_line(rig: &mut Rig, press: IVec3) {
    for x in 0..4 {
        rig.place(AT + IVec3::X * x, "test:band[facing=east]");
    }
    rig.place(press, "test:stamp");
    power(rig, press, 16.0);
    power(rig, AT, 16.0);
    rig.tick(2);
}

fn put_on_belt(rig: &mut Rig, item: &str) {
    let stack = ItemStack {
        item: item.to_string(),
        count: 2,
        damage: 0,
    };
    rig.write(AT, |e| {
        crate::tech::belt::belt_put(e, stack).expect("place libre");
    });
    rig.machines.wake(GridPos::world(AT));
}

/// Le contenu d'une case.
type Seen = Option<(String, u32)>;

/// Pose deux objets au départ ; rend ce qui est sous la presse peu après, puis ce qui arrive au
/// bout (et l'en retire).
fn send(rig: &mut Rig, item: &str) -> (Seen, Seen) {
    put_on_belt(rig, item);
    // La pile entre sous la presse après une dizaine de ticks, en atteint le milieu dix ticks
    // plus tard, et y reste le temps d'être pressée (vingt ticks).
    rig.tick(36);
    let under = rig.slot(AT + IVec3::X, 0);
    rig.tick(100);
    let end = AT + IVec3::X * 3;
    let arrived = rig.slot(end, 0);
    rig.write(end, |e| {
        crate::tech::belt::belt_take(e);
    });
    rig.machines.wake(GridPos::world(end));
    rig.tick(2);
    (under, arrived)
}

/// Une soufflerie en [`AT`] qui souffle vers l'est à travers `passage`, en marche, et des
/// établis aux rangs demandés.
fn blowing(passage: &str, depots: &[i32]) -> Rig {
    let mut rig = Rig::new();
    rig.place(AT, "test:fan[facing=east]");
    rig.place(AT + IVec3::X, passage);
    for &x in depots {
        rig.place(AT + IVec3::X * x, "test:depot");
    }
    power(&mut rig, AT, 16.0);
    rig
}

#[test]
fn a_blower_works_every_depot_of_its_stream_by_the_batch() {
    let mut rig = blowing("core:water", &[2, 3, 4]);
    let at = |x: i32| AT + IVec3::X * x;
    rig.put(at(2), 0, "core:iron_ingot", 3);
    rig.put(at(3), 0, "core:iron_ingot", 20);
    rig.put(at(4), 0, "core:coal", 2);
    rig.tick(18);
    assert_eq!(rig.slot(at(2), 0), stack("core:gold_ingot", 3));
    // Vingt objets font deux lots de seize.
    assert_eq!(rig.slot(at(3), 0), stack("core:iron_ingot", 20));
    rig.tick(20);
    assert_eq!(rig.slot(at(3), 0), stack("core:gold_ingot", 20));
    assert_eq!(rig.slot(at(4), 0), stack("core:coal", 2));
    // Un mur arrête le souffle.
    rig.place(at(3), "core:stone");
    rig.put(at(4), 0, "core:iron_ingot", 1);
    rig.tick(60);
    assert_eq!(rig.slot(at(4), 0), stack("core:iron_ingot", 1));
}

#[test]
fn lava_cooks_like_a_furnace() {
    let mut rig = blowing("core:lava", &[2]);
    let depot = AT + IVec3::X * 2;
    rig.put(depot, 0, "core:sand", 4);
    rig.tick(150);
    assert_eq!(rig.slot(depot, 0), stack("core:sand", 4));
    rig.tick(70);
    assert_eq!(rig.slot(depot, 0), stack("core:glass", 4));
}

#[test]
fn a_hearth_lights_for_a_blower_only_when_a_stack_waits() {
    let mut rig = blowing("test:stove", &[2]);
    let (stove, depot) = (AT + IVec3::X, AT + IVec3::X * 2);
    rig.put(stove, 0, "core:coal", 2);
    rig.tick(40);
    assert_eq!(rig.slot(stove, 0), stack("core:coal", 2), "rien à fumer");
    rig.put(depot, 0, "core:iron_ingot", 1);
    rig.tick(40);
    assert_eq!(rig.slot(depot, 0), stack("core:gold_ingot", 1));
    assert_eq!(rig.slot(stove, 0), stack("core:coal", 1));
}

#[test]
fn a_belt_waits_in_the_stream_while_the_blower_works_its_stack() {
    let mut rig = Rig::new();
    rig.place(AT, "test:fan[facing=east]");
    rig.place(AT + IVec3::X, "core:water");
    // Une courroie vers le nord qui traverse le souffle à sa deuxième case.
    let crossing = AT + IVec3::X * 2;
    for z in -2..=2 {
        rig.place(crossing + IVec3::Z * z, "test:band[facing=north]");
    }
    let start = crossing + IVec3::Z * 2;
    power(&mut rig, start, 16.0);
    power(&mut rig, AT, 16.0);
    rig.tick(2);
    let stack_of = ItemStack {
        item: "core:iron_ingot".to_string(),
        count: 2,
        damage: 0,
    };
    rig.write(start, |e| {
        crate::tech::belt::belt_put(e, stack_of).expect("place libre");
    });
    rig.machines.wake(GridPos::world(start));
    // 10 ticks pour finir la première case, 20 pour la deuxième, 10 jusqu'au milieu.
    rig.tick(44);
    assert_eq!(rig.slot(crossing, 0), stack("core:iron_ingot", 2));
    rig.tick(120);
    assert_eq!(
        rig.slot(crossing - IVec3::Z * 2, 0),
        stack("core:gold_ingot", 2)
    );
}

#[test]
fn chutes_wake_the_machine_they_feed_and_the_one_they_empty() {
    let mut rig = Rig::new();
    let (grinder, top) = (AT + IVec3::Y, AT + IVec3::Y * 3);
    let (feeder, drain) = (AT + IVec3::Y * 2, AT);
    rig.place(drain - IVec3::Y, "core:stone");
    rig.place(grinder, "test:grinder");
    rig.place(top, "test:depot");
    power(&mut rig, grinder, 16.0);
    rig.tick(4);
    // La sortie est pleine, et la goulotte du bas déjà occupée au-dessus d'une pierre.
    rig.put(grinder, 1, "core:gold_ingot", 64);
    rig.place(drain, "test:drop");
    rig.write(drain, |e| {
        let inventory = e.caps_mut().inventory.as_mut().expect("inventaire");
        inventory.slots[0] = Some(ItemStack {
            item: "core:coal".to_string(),
            count: 1,
            damage: 0,
        });
    });
    rig.put(top, 0, "core:iron_ingot", 3);
    rig.place(feeder, "test:drop");
    rig.tick(60);
    assert_eq!(rig.slot(top, 0), None);
    assert_eq!(rig.slot(grinder, 0), stack("core:iron_ingot", 3));
    // La goulotte du bas se libère : elle prend dans la sortie, la machine repart.
    rig.write(drain, |e| {
        e.caps_mut().inventory.as_mut().expect("inventaire").slots[0] = None;
    });
    rig.machines.wake(GridPos::world(drain));
    rig.tick(60);
    assert_eq!(rig.slot(grinder, 0), None);
}

/// Une colonne de chunks qui porte la veine `key`, et un bloc à l'air libre dedans.
fn on_vein(key: &str) -> IVec3 {
    let field = VeinField::new(7, veins());
    (-2..=2)
        .flat_map(|x| (-2..=2).map(move |z| IVec3::new(x * 32 + 8, 100, z * 32 + 8)))
        .find(|&at| field.at(at).is_some_and(|v| v.key == key))
        .expect("une colonne de chaque sorte")
}

#[test]
fn a_derrick_pulls_what_the_vein_under_it_holds() {
    for (vein, coal, lava) in [("test:coal", Some(4), 0), ("test:magma", None, 500)] {
        let mut rig = Rig::new();
        let at = on_vein(vein);
        // Posé au sol : un bloc le porte, l'arbre arrive par le côté.
        rig.place(at - IVec3::Y, "test:hearth");
        rig.place(at, "test:derrick");
        let source = at - IVec3::X;
        rig.place(source, "test:side");
        rig.tick(2);
        rig.write(source, |e| {
            e.caps_mut().kinetic.as_mut().expect("capacité").speed = 16.0;
        });
        rig.put(at, 0, "core:stick", 1);
        rig.tick(30);
        assert_eq!(rig.slot(at, 1), coal.map(|n| ("core:coal".to_string(), n)));
        let held = rig
            .s
            .borrow()
            .block_entity(at)
            .unwrap()
            .caps
            .as_ref()
            .unwrap()
            .tanks[0]
            .amount;
        assert_eq!(held, lava, "{vein}");
        assert_eq!(rig.slot(at, 0), None, "le trépan est usé");
    }
}

#[test]
fn a_derrick_in_the_air_finds_nothing() {
    let mut rig = Rig::new();
    let at = on_vein("test:coal");
    rig.place(at, "test:derrick");
    let source = at - IVec3::X;
    rig.place(source, "test:side");
    rig.tick(2);
    rig.write(source, |e| {
        e.caps_mut().kinetic.as_mut().expect("capacité").speed = 16.0;
    });
    rig.put(at, 0, "core:stick", 1);
    rig.tick(30);
    assert_eq!(rig.slot(at, 0), stack("core:stick", 1));
    assert_eq!(rig.slot(at, 1), None);
}

#[test]
fn a_blower_dyes_wool_after_the_sample_held_in_its_passage() {
    let mut rig = blowing("test:depot", &[2, 3]);
    let sample = AT + IVec3::X;
    let (white, red) = (AT + IVec3::X * 2, AT + IVec3::X * 3);
    rig.put(white, 0, "core:wool", 4);
    rig.put(red, 0, "core:wool_red", 4);
    rig.tick(40);
    assert_eq!(
        rig.slot(white, 0),
        stack("core:wool", 4),
        "sans échantillon"
    );
    rig.put(sample, 0, "core:poppy", 1);
    rig.machines.schedule(GridPos::world(AT), 1);
    rig.tick(40);
    assert_eq!(rig.slot(white, 0), stack("core:wool_red", 4));
    assert_eq!(rig.slot(red, 0), stack("core:wool_red", 4), "déjà teinte");
    assert_eq!(
        rig.slot(sample, 0),
        stack("core:poppy", 1),
        "il ne s'use pas"
    );
}

#[test]
fn a_blower_works_through_a_named_block() {
    let mut rig = blowing("test:source", &[2]);
    let depot = AT + IVec3::X * 2;
    rig.put(depot, 0, "core:iron_ingot", 1);
    rig.tick(40);
    assert_eq!(rig.slot(depot, 0), stack("core:gold_ingot", 1));
}

#[test]
fn a_sprinkler_wets_the_farmland_under_it_and_spends_nothing_over_bare_ground() {
    let mut rig = Rig::new();
    rig.place(AT, "test:rose");
    rig.tick(2);
    rig.write(AT, |e| {
        let caps = e.caps_mut();
        assert_eq!(caps.fill(None, "core:water", 200, false), 200);
    });
    let water = |rig: &Rig| {
        Grids::new(&rig.s)
            .read(GridPos::world(AT), |e| {
                e.caps.as_ref().map(|c| c.fluid_amount("core:water"))
            })
            .flatten()
    };
    rig.tick(90);
    assert_eq!(water(&rig), Some(200), "rien à arroser");
    let field = AT + IVec3::new(2, -3, -2);
    rig.place(field, "core:farmland");
    rig.tick(45);
    assert_eq!(
        rig.s.borrow().world().block(field),
        rig.id("core:farmland_wet")
    );
    assert_eq!(water(&rig), Some(150));
}
