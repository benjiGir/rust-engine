use std::cell::RefCell;
use std::sync::Arc;

use glam::{IVec3, Vec3};

use super::*;
use crate::grid::Grids;
use crate::streaming::{ChunkStreamer, StreamingConfig, tests::pump_until_idle};
use crate::tech::belt::belt_put;
use crate::tech::machines::Machines;
use crate::worldgen::generator::TerrainGenerator;

const BLOCKS: &str = r#"[
    (id: "test:source", name: "Source", color: (1,1,1),
        kinetic: (links: [ShaftOn([PosZ])], capacity: 8.0)),
    (id: "test:belt", name: "Courroie", color: (1,1,1), behavior: "core:belt",
        states: [Facing4], boxes: [(from: (0, 8, 0), to: (16, 12, 16))], belt: (),
        kinetic: (links: [ShaftOn([PosX, NegX, PosZ, NegZ])], impact: 0.25)),
    (id: "test:up", name: "Montée", color: (1,1,1), behavior: "core:belt",
        states: [Facing4], boxes: [(from: (0, 0, 0), to: (16, 12, 16))], belt: (slope: Up),
        kinetic: (links: [ShaftOn([PosX, NegX])], impact: 0.25)),
    (id: "test:down", name: "Descente", color: (1,1,1), behavior: "core:belt",
        states: [Facing4], boxes: [(from: (0, 0, 0), to: (16, 12, 16))], belt: (slope: Down),
        kinetic: (links: [ShaftOn([PosX, NegX])], impact: 0.25)),
    (id: "test:funnel", name: "Trémie", color: (1,1,1), behavior: "core:funnel",
        states: [Facing4], boxes: [(from: (0, 8, 0), to: (16, 12, 16))], mover: (batch: 5)),
    (id: "test:chute", name: "Goulotte", color: (1,1,1), behavior: "core:chute"),
    (id: "test:box", name: "Coffre", color: (1,1,1)),
]"#;

/// La courroie du milieu ; la ligne va vers l'est.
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
        let config = StreamingConfig {
            view_radius: 2,
            ..StreamingConfig::default()
        };
        let generator = TerrainGenerator::with_registry(7, registry.clone()).unwrap();
        let mut s = ChunkStreamer::new(generator, config);
        pump_until_idle(&mut s, Vec3::new(5.0, 40.0, 5.0));
        let machines = Machines::with_natives(&registry);
        Self {
            s: RefCell::new(s),
            machines,
        }
    }

    fn place(&mut self, pos: IVec3, key: &str) {
        let block = self.s.borrow().world().registry().id(key).expect(key);
        assert!(self.s.borrow_mut().set_block(pos, block));
        self.machines.block_changed(&self.s, pos, &mut Vec::new());
    }

    /// Un coffre de trois cases, avec `held` dans la première.
    fn chest(&mut self, pos: IVec3, held: Option<(&str, u32)>) {
        self.place(pos, "test:box");
        Grids::new(&self.s)
            .write_or_create(GridPos::world(pos), |e| {
                let mut inventory = Inventory::new(3);
                inventory.slots[0] = held.map(|(item, count)| ItemStack {
                    item: item.to_string(),
                    count,
                    damage: 0,
                });
                e.caps_mut().inventory = Some(inventory);
            })
            .expect("état");
        self.machines.wake(GridPos::world(pos));
    }

    /// Une ligne vers l'est, de `from` à `to` (relatifs à [`AT`]), en marche.
    fn line(&mut self, from: i32, to: i32) {
        for x in from..=to {
            self.place(AT + IVec3::X * x, "test:belt[facing=east]");
        }
        let source = AT + IVec3::new(from, 0, -1);
        self.place(source, "test:source");
        self.tick(2);
        Grids::new(&self.s)
            .write(GridPos::world(source), |e| {
                e.caps_mut().kinetic.as_mut().expect("capacité").speed = 16.0;
            })
            .expect("état");
        self.tick(1);
    }

    fn tick(&mut self, n: usize) {
        for _ in 0..n {
            self.machines.run_tick(&self.s, &mut Vec::new());
        }
    }

    /// Tout ce que contient un inventaire (ou une courroie) : (objet, total).
    fn held(&self, pos: IVec3) -> Vec<(String, u32)> {
        Grids::new(&self.s)
            .read(GridPos::world(pos), |e| {
                let slots = &e.caps.as_ref()?.inventory.as_ref()?.slots;
                let mut held: Vec<(String, u32)> = Vec::new();
                for stack in slots.iter().flatten() {
                    match held.iter_mut().find(|h| h.0 == stack.item) {
                        Some(h) => h.1 += stack.count,
                        None => held.push((stack.item.clone(), stack.count)),
                    }
                }
                Some(held)
            })
            .flatten()
            .unwrap_or_default()
    }

    fn filter(&mut self, pos: IVec3, item: &str) {
        Grids::new(&self.s)
            .write_or_create(GridPos::world(pos), |e| set_mover_filter(e, Some(item)))
            .expect("état");
    }
}

fn some(item: &str, count: u32) -> Vec<(String, u32)> {
    vec![(item.to_string(), count)]
}

#[test]
fn a_chain_goes_from_a_chest_to_another_by_two_funnels_and_a_belt() {
    let mut rig = Rig::new();
    rig.line(0, 3);
    // Au sud de la première courroie : le coffre de départ et sa trémie, bouche au nord.
    let source = AT + IVec3::Z * 2;
    rig.chest(source, Some(("core:coal", 12)));
    rig.place(AT + IVec3::Z, "test:funnel[facing=north]");
    // Au bout : la trémie face à la courroie, puis le coffre d'arrivée.
    let end = AT + IVec3::X * 5;
    rig.place(AT + IVec3::X * 4, "test:funnel[facing=west]");
    rig.chest(end, None);
    rig.tick(400);
    assert_eq!(rig.held(end), some("core:coal", 12));
    assert_eq!(rig.held(source), vec![]);
    for x in 0..=3 {
        assert_eq!(rig.held(AT + IVec3::X * x), vec![]);
    }
}

#[test]
fn funnels_serve_both_ends_of_a_belt_that_climbs() {
    let mut rig = Rig::new();
    // La ligne : à plat en AT, puis deux montées ; la dernière finit en pente.
    rig.line(0, 0);
    rig.place(AT + IVec3::new(1, 1, 0), "test:up[facing=east]");
    rig.place(AT + IVec3::new(2, 2, 0), "test:up[facing=east]");
    let source = AT + IVec3::Z * 2;
    rig.chest(source, Some(("core:coal", 8)));
    rig.place(AT + IVec3::Z, "test:funnel[facing=north]");
    // Au bout haut : la trémie au niveau de la sortie.
    let end = AT + IVec3::new(4, 2, 0);
    rig.place(AT + IVec3::new(3, 2, 0), "test:funnel[facing=west]");
    rig.chest(end, None);
    rig.tick(400);
    assert_eq!(rig.held(end), some("core:coal", 8));
}

#[test]
fn a_funnel_at_the_foot_of_a_slope_takes_what_comes_down() {
    let mut rig = Rig::new();
    rig.line(0, 0);
    // La ligne descend : le dernier segment est posé à la hauteur du départ de sa descente.
    rig.place(AT + IVec3::X, "test:down[facing=east]");
    // La bouche est une case plus bas que ce segment.
    let funnel = AT + IVec3::new(2, -1, 0);
    rig.place(funnel, "test:funnel[facing=west]");
    let end = funnel + IVec3::X;
    rig.chest(end, None);
    Grids::new(&rig.s)
        .write(GridPos::world(AT), |e| {
            let stack = ItemStack {
                item: "core:coal".to_string(),
                count: 3,
                damage: 0,
            };
            belt_put(e, stack).expect("libre");
        })
        .expect("état");
    rig.machines.wake(GridPos::world(AT));
    rig.tick(100);
    assert_eq!(rig.held(end), some("core:coal", 3));
}

#[test]
fn a_funnel_loads_the_foot_of_a_climbing_belt() {
    let mut rig = Rig::new();
    // La montée dont le bas est à la hauteur de la trémie : sa bouche vise sous elle.
    let slope = AT + IVec3::new(1, 1, 0);
    rig.place(slope, "test:up[facing=east]");
    rig.place(AT, "test:funnel[facing=east]");
    let source = AT - IVec3::X;
    rig.chest(source, Some(("core:coal", 4)));
    rig.tick(40);
    assert_eq!(rig.held(slope), some("core:coal", 4));
    assert_eq!(rig.held(source), vec![]);
}

#[test]
fn a_funnel_takes_one_batch_at_a_time_and_only_what_its_filter_names() {
    let mut rig = Rig::new();
    rig.line(0, 0);
    let source = AT + IVec3::Z * 2;
    rig.chest(source, Some(("core:coal", 12)));
    let funnel = AT + IVec3::Z;
    rig.place(funnel, "test:funnel[facing=north]");
    rig.filter(funnel, "core:stick");
    rig.tick(40);
    assert_eq!(rig.held(AT), vec![], "le charbon ne passe pas");
    rig.filter(funnel, "core:coal");
    rig.tick(20);
    // La ligne s'arrête là : la première poignée attend, rien d'autre ne sort.
    assert_eq!(rig.held(AT), some("core:coal", 5));
    assert_eq!(rig.held(source), some("core:coal", 7));
}

#[test]
fn a_full_destination_leaves_the_stack_waiting_at_the_mouth() {
    let mut rig = Rig::new();
    rig.line(0, 1);
    rig.place(AT + IVec3::X * 2, "test:funnel[facing=west]");
    let end = AT + IVec3::X * 3;
    rig.chest(end, None);
    Grids::new(&rig.s)
        .write(GridPos::world(end), |e| {
            let inventory = e.caps_mut().inventory.as_mut().expect("inventaire");
            for slot in &mut inventory.slots {
                *slot = Some(ItemStack {
                    item: "core:stick".to_string(),
                    count: 64,
                    damage: 0,
                });
            }
        })
        .expect("état");
    Grids::new(&rig.s)
        .write(GridPos::world(AT), |e| {
            let stack = ItemStack {
                item: "core:coal".to_string(),
                count: 3,
                damage: 0,
            };
            belt_put(e, stack).expect("libre");
        })
        .expect("état");
    rig.machines.wake(GridPos::world(AT));
    rig.tick(100);
    assert_eq!(rig.held(AT + IVec3::X), some("core:coal", 3));
    Grids::new(&rig.s)
        .write(GridPos::world(end), |e| {
            e.caps_mut().inventory.as_mut().expect("inventaire").slots[1] = None;
        })
        .expect("état");
    rig.tick(20);
    assert_eq!(rig.held(AT + IVec3::X), vec![]);
    assert_eq!(rig.held(end)[1], ("core:coal".to_string(), 3));
}

#[test]
fn chutes_bring_items_down_from_a_chest_to_a_belt() {
    let mut rig = Rig::new();
    rig.line(0, 0);
    rig.place(AT + IVec3::Y, "test:chute");
    rig.place(AT + IVec3::Y * 2, "test:chute");
    let top = AT + IVec3::Y * 3;
    rig.chest(top, Some(("core:coal", 20)));
    rig.tick(80);
    assert_eq!(rig.held(AT), some("core:coal", 16));
    // Le reste attend dans les goulottes, sans se perdre.
    let waiting: u32 = [1, 2, 3]
        .iter()
        .flat_map(|&y| rig.held(AT + IVec3::Y * y))
        .map(|h| h.1)
        .sum();
    assert_eq!(waiting, 4);
}

#[test]
fn movers_sleep_with_nothing_beside_them() {
    let mut rig = Rig::new();
    rig.place(AT, "test:funnel[facing=north]");
    rig.place(AT + IVec3::X * 3, "test:chute");
    rig.tick(40);
    assert_eq!(rig.machines.scheduler().pending(), 0);
}
