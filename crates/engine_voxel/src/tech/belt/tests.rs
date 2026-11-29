use std::cell::RefCell;
use std::sync::Arc;

use glam::{IVec3, Vec3};

use super::*;
use crate::grid::Grids;
use crate::streaming::{ChunkStreamer, StreamingConfig, tests::pump_until_idle};
use crate::tech::machines::Machines;
use crate::worldgen::generator::TerrainGenerator;

const BLOCKS: &str = r#"[
    (id: "test:source", name: "Source", color: (1,1,1),
        kinetic: (links: [ShaftOn([PosX])], capacity: 8.0)),
    (id: "test:belt", name: "Courroie", color: (1,1,1), behavior: "core:belt",
        states: [Facing4], boxes: [(from: (0, 8, 0), to: (16, 12, 16))], belt: (),
        kinetic: (links: [ShaftOn([PosX, NegX, PosZ, NegZ])], impact: 0.25)),
    (id: "test:up", name: "Montée", color: (1,1,1), behavior: "core:belt",
        states: [Facing4], boxes: [(from: (0, 0, 0), to: (16, 12, 16))], belt: (slope: Up),
        kinetic: (links: [ShaftOn([PosX, NegX])], impact: 0.25)),
    (id: "test:down", name: "Descente", color: (1,1,1), behavior: "core:belt",
        states: [Facing4], boxes: [(from: (0, 0, 0), to: (16, 12, 16))], belt: (slope: Down),
        kinetic: (links: [ShaftOn([PosX, NegX])], impact: 0.25)),
    (id: "test:sorter", name: "Tunnel", color: (1,1,1), behavior: "core:tunnel",
        states: [Facing4], boxes: [(from: (0, 12, 0), to: (16, 16, 16))], solid: false),
    (id: "test:chute", name: "Tube", color: (1,1,1), conduit: Items),
    (id: "test:box", name: "Boîte", color: (1,1,1), ports: (inputs: [0], outputs: [0])),
]"#;

/// La source, à gauche de la première courroie.
const SOURCE: IVec3 = IVec3::new(7, 100, 8);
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

    fn belt(&mut self, pos: IVec3, facing: &str) {
        self.place(pos, &format!("test:belt[facing={facing}]"));
    }

    /// Une ligne vers l'est depuis [`AT`], et sa source.
    fn line(&mut self, length: i32) {
        for x in 0..length {
            self.belt(AT + IVec3::X * x, "east");
        }
        self.place(SOURCE, "test:source");
        self.tick(2);
    }

    fn tick(&mut self, n: usize) {
        for _ in 0..n {
            self.machines.run_tick(&self.s, &mut Vec::new());
        }
    }

    fn write(&self, pos: IVec3, change: impl FnOnce(&mut BlockEntity)) {
        Grids::new(&self.s)
            .write(GridPos::world(pos), change)
            .expect("état");
    }

    fn turn(&mut self, speed: f32) {
        self.write(SOURCE, |e| {
            e.caps_mut().kinetic.as_mut().expect("capacité").speed = speed;
        });
        self.tick(1);
    }

    /// Comme un joueur : pose une pile au milieu d'une courroie.
    fn put(&mut self, pos: IVec3, item: &str, count: u32) {
        let stack = ItemStack {
            item: item.to_string(),
            count,
            damage: 0,
        };
        self.write(pos, |e| belt_put(e, stack).expect("place libre"));
        self.machines.wake(GridPos::world(pos));
    }

    /// La pile d'une courroie (relative à [`AT`]).
    fn load(&self, x: i32) -> Option<(String, u32)> {
        self.load_at(AT + IVec3::X * x)
    }

    fn load_at(&self, pos: IVec3) -> Option<(String, u32)> {
        Grids::new(&self.s)
            .read(GridPos::world(pos), |e| {
                belt_load(e).map(|s| (s.item.clone(), s.count))
            })
            .flatten()
    }

    fn motion(&self, pos: IVec3) -> Option<BeltMotion> {
        Grids::new(&self.s)
            .read(GridPos::world(pos), belt_motion)
            .flatten()
    }
}

fn coal(count: u32) -> Option<(String, u32)> {
    Some(("core:coal".to_string(), count))
}

#[test]
fn segments_share_their_rotation_and_carry_a_stack_one_block_per_second_at_16() {
    let mut rig = Rig::new();
    rig.line(4);
    rig.turn(16.0);
    let state = rig
        .machines
        .kinetics()
        .network_at(GridPos::world(AT + IVec3::X * 3))
        .expect("réseau")
        .state;
    assert_eq!(state.demand, 4.0 * 0.25 * 16.0);
    rig.put(AT, "core:coal", 5);
    // Posée au milieu : elle atteint le bout après un demi-bloc, soit 10 ticks.
    rig.tick(9);
    assert_eq!(rig.load(0), coal(5));
    rig.tick(3);
    assert_eq!((rig.load(0), rig.load(1)), (None, coal(5)));
    // Puis un segment par seconde.
    rig.tick(20);
    assert_eq!(rig.load(2), coal(5));
    rig.tick(20);
    assert_eq!(rig.load(3), coal(5));
    // Au bout de la ligne, elle s'arrête au milieu, et la courroie ne demande plus rien.
    rig.tick(60);
    assert_eq!(rig.load(3), coal(5));
    let last = rig.motion(AT + IVec3::X * 3).unwrap();
    assert_eq!((last.progress, last.rate), (0.5, 0.0));
    assert_eq!(rig.machines.scheduler().pending(), 0);
    // La ligne prolongée, elle repart.
    rig.belt(AT + IVec3::X * 4, "east");
    rig.tick(25);
    assert_eq!(rig.load(4), coal(5));
}

#[test]
fn nothing_is_written_while_a_stack_travels() {
    let mut rig = Rig::new();
    rig.line(1);
    rig.turn(8.0);
    rig.put(AT, "core:coal", 1);
    rig.tick(2);
    let motion = rig.motion(AT).unwrap();
    rig.s.borrow_mut().take_changes();
    rig.tick(10);
    assert_eq!(rig.motion(AT), Some(motion));
    assert!(rig.s.borrow_mut().take_changes().is_empty());
}

#[test]
fn a_speed_change_keeps_the_distance_already_done() {
    let mut rig = Rig::new();
    rig.line(2);
    rig.turn(4.0);
    rig.put(AT, "core:coal", 1);
    // 4 tr/min : 1/80 de segment par tick ; en 20 ticks, un quart.
    rig.tick(21);
    rig.turn(0.0);
    rig.tick(2);
    let stopped = rig.motion(AT).unwrap();
    assert_eq!(stopped.rate, 0.0);
    assert!((stopped.progress - 0.75).abs() < 0.05, "{stopped:?}");
    rig.tick(200);
    assert_eq!(rig.load(0), coal(1), "arrêtée");
    // Le quart restant, quatre fois plus vite : 5 ticks.
    rig.turn(16.0);
    rig.tick(8);
    assert_eq!(rig.load(1), coal(1));
}

#[test]
fn a_queue_forms_behind_a_blocked_stack_and_moves_on_when_it_is_taken() {
    let mut rig = Rig::new();
    rig.line(3);
    rig.turn(16.0);
    rig.put(AT + IVec3::X * 2, "core:coal", 1);
    rig.put(AT + IVec3::X, "core:coal", 2);
    rig.put(AT, "core:coal", 3);
    rig.tick(60);
    assert_eq!(
        (rig.load(0), rig.load(1), rig.load(2)),
        (coal(3), coal(2), coal(1))
    );
    let last = AT + IVec3::X * 2;
    rig.write(last, |e| assert!(belt_take(e).is_some()));
    rig.machines.wake(GridPos::world(last));
    rig.tick(4);
    assert_eq!(
        (rig.load(0), rig.load(1), rig.load(2)),
        (None, coal(3), coal(2))
    );
}

#[test]
fn a_belt_turns_a_corner_and_refuses_what_comes_the_other_way() {
    let mut rig = Rig::new();
    rig.line(1);
    // Au bout de la ligne, une courroie qui part vers le sud, puis une qui lui fait face.
    let corner = AT + IVec3::X;
    rig.belt(corner, "south");
    rig.belt(corner + IVec3::Z, "north");
    rig.tick(2);
    rig.turn(16.0);
    rig.put(AT, "core:coal", 1);
    rig.tick(13);
    assert_eq!(rig.load_at(corner), coal(1));
    assert!(
        rig.motion(corner).unwrap().progress >= 0.5,
        "entrée par le côté"
    );
    rig.tick(40);
    assert_eq!(rig.load_at(corner), coal(1), "face à face : elle attend");
    assert_eq!(rig.load_at(corner + IVec3::Z), None);
}

#[test]
fn a_loop_keeps_turning_and_an_empty_belt_sleeps() {
    let mut rig = Rig::new();
    rig.line(1);
    let square = [
        (AT, "east"),
        (AT + IVec3::X, "south"),
        (AT + IVec3::X + IVec3::Z, "west"),
        (AT + IVec3::Z, "north"),
    ];
    for (pos, facing) in square {
        rig.belt(pos, facing);
    }
    rig.tick(3);
    rig.turn(16.0);
    rig.tick(5);
    assert_eq!(
        rig.machines.scheduler().pending(),
        0,
        "rien ne tourne à vide"
    );
    rig.put(AT, "core:coal", 1);
    rig.tick(300);
    let carried = square.iter().filter(|(p, _)| rig.load_at(*p).is_some());
    assert_eq!(carried.count(), 1);
    assert_eq!(rig.machines.scheduler().pending(), 1);
}

#[test]
fn a_reloaded_belt_starts_again_from_its_saved_place() {
    let mut rig = Rig::new();
    rig.line(2);
    rig.turn(16.0);
    rig.put(AT, "core:coal", 1);
    rig.tick(2);
    // La date d'une session précédente est dans le futur de la nouvelle.
    let saved = rig.motion(AT).unwrap();
    rig.write(AT, |e| {
        write_motion(
            e,
            BeltMotion {
                since: 1_000_000,
                ..saved
            },
        );
    });
    rig.machines = {
        let registry = rig.s.borrow().world().registry().clone();
        Machines::with_natives(&registry)
    };
    rig.machines
        .blocks_loaded(&rig.s, &[SOURCE, AT, AT + IVec3::X], &mut Vec::new());
    rig.tick(14);
    assert_eq!(rig.load(1), coal(1));
}

#[test]
fn item_tubes_leave_what_a_belt_carries() {
    let mut rig = Rig::new();
    rig.line(1);
    rig.put(AT, "core:coal", 4);
    rig.place(AT + IVec3::Y, "test:chute");
    let chest = AT + IVec3::Y * 2;
    rig.place(chest, "test:box");
    Grids::new(&rig.s)
        .write_or_create(GridPos::world(chest), |e| {
            e.caps_mut().inventory = Some(Inventory::new(1));
        })
        .expect("état");
    rig.machines.wake(GridPos::world(chest));
    rig.tick(40);
    assert_eq!(rig.load(0), coal(4));
    assert_eq!(rig.load_at(chest), None);
}

#[test]
fn a_stack_climbs_and_comes_down_while_the_rotation_follows_the_slopes() {
    let mut rig = Rig::new();
    rig.line(1);
    let east = IVec3::X;
    // À plat, deux montées, à plat, deux descentes, à plat : un dos d'âne de deux étages.
    let track = [
        (AT + east + IVec3::Y, "up"),
        (AT + east * 2 + IVec3::Y * 2, "up"),
        (AT + east * 3 + IVec3::Y * 2, "belt"),
        (AT + east * 4 + IVec3::Y * 2, "down"),
        (AT + east * 5 + IVec3::Y, "down"),
        (AT + east * 6, "belt"),
    ];
    for (pos, kind) in track {
        rig.place(pos, &format!("test:{kind}[facing=east]"));
    }
    rig.tick(3);
    rig.turn(16.0);
    let end = AT + east * 6;
    let state = rig
        .machines
        .kinetics()
        .network_at(GridPos::world(end))
        .expect("réseau")
        .state;
    assert_eq!(state.demand, 7.0 * 0.25 * 16.0, "sept segments reliés");
    rig.put(AT, "core:coal", 3);
    // Un demi-bloc, puis six segments d'une seconde, jusqu'au milieu du dernier.
    for (n, (pos, _)) in track.iter().enumerate() {
        rig.tick(if n == 0 { 13 } else { 20 });
        assert_eq!(rig.load_at(*pos), coal(3), "segment {n}");
    }
    rig.tick(40);
    assert_eq!(rig.load_at(end), coal(3));
    assert_eq!(rig.machines.scheduler().pending(), 0);
}

#[test]
fn a_slope_added_later_takes_the_waiting_stack_and_refuses_one_from_the_side() {
    let mut rig = Rig::new();
    rig.line(1);
    rig.turn(16.0);
    rig.put(AT, "core:coal", 1);
    rig.tick(20);
    // En bout de ligne, la pile attend au milieu.
    assert_eq!(rig.load(0), coal(1));
    let slope = AT + IVec3::X + IVec3::Y;
    rig.place(slope, "test:up[facing=east]");
    rig.tick(30);
    assert_eq!(rig.load_at(slope), coal(1));
    // Une courroie qui arrive de côté, à l'étage d'où la pente reçoit, ne lui donne rien.
    let side = AT + IVec3::X + IVec3::Z;
    rig.belt(side, "north");
    rig.write(slope, |e| assert!(belt_take(e).is_some()));
    rig.machines.wake(GridPos::world(slope));
    rig.tick(3);
    rig.put(side, "core:coal", 2);
    rig.tick(40);
    assert_eq!(rig.load_at(side), coal(2));
    assert_eq!(rig.load_at(slope), None);
}

#[test]
fn a_belt_at_the_same_floor_feeds_a_slope_from_the_side() {
    let mut rig = Rig::new();
    rig.line(1);
    let slope = AT + IVec3::X + IVec3::Y;
    rig.place(slope, "test:up[facing=east]");
    let landing = AT + IVec3::new(2, 1, 0);
    rig.belt(landing, "east");
    let side = slope + IVec3::Z;
    rig.belt(side, "north");
    rig.tick(3);
    rig.turn(16.0);
    rig.put(side, "core:coal", 2);
    // Un demi-segment pour sortir, un demi pour finir la pente.
    rig.tick(30);
    assert_eq!(rig.load_at(side), None);
    rig.tick(40);
    assert_eq!(rig.load_at(landing), coal(2));
}

#[test]
fn the_motion_survives_its_bytes() {
    let mut entity = BlockEntity::default();
    let motion = BeltMotion {
        progress: 0.25,
        rate: 0.05,
        since: (7 << 32) | 9,
    };
    write_motion(&mut entity, motion);
    assert_eq!(belt_motion(&entity), Some(motion));
}

#[test]
fn a_sorting_tunnel_pushes_aside_what_its_filter_names_and_lets_the_rest_pass() {
    let mut rig = Rig::new();
    rig.line(4);
    // Au-dessus de la deuxième courroie, un tunnel qui pousse le charbon vers le sud, sur une
    // courroie qui s'en va.
    let sorter = AT + IVec3::new(1, 1, 0);
    let side = AT + IVec3::new(1, 0, 1);
    rig.belt(side, "south");
    rig.place(sorter, "test:sorter[facing=south]");
    Grids::new(&rig.s).write_or_create(GridPos::world(sorter), |e| {
        crate::tech::funnel::set_mover_filter(e, Some("core:coal"));
    });
    rig.turn(16.0);
    rig.put(AT, "core:coal", 3);
    rig.tick(60);
    assert_eq!(rig.load_at(side), coal(3));
    assert_eq!(rig.load(3), None);
    // Un autre objet passe tout droit.
    rig.put(AT, "core:stick", 2);
    rig.tick(100);
    assert_eq!(rig.load(3), Some(("core:stick".to_string(), 2)));
    // La sortie de côté prise : la pile attend au milieu, puis part dès qu'elle se libère.
    rig.put(AT, "core:coal", 1);
    rig.tick(60);
    assert_eq!(rig.load(1), coal(1));
    rig.write(side, |e| {
        belt_take(e);
    });
    rig.tick(20);
    assert_eq!(rig.load_at(side), coal(1));
    assert_eq!(rig.load(1), None);
}
