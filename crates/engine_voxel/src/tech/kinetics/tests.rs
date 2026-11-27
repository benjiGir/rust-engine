use std::cell::RefCell;
use std::sync::Arc;

use glam::{IVec3, Vec3};

use super::*;
use crate::grid::BlockAccess;
use crate::streaming::{ChunkStreamer, StreamingConfig, tests::pump_until_idle};
use crate::tech::machines::Machines;
use crate::worldgen::generator::TerrainGenerator;

const PARTS: &str = r#"[
    (id: "test:source", name: "Source", color: (1,1,1),
        kinetic: (links: [ShaftOn([PosY, NegY])], capacity: 8.0)),
    (id: "test:weak", name: "Petite source", color: (1,1,1),
        kinetic: (links: [ShaftOn([PosY, NegY])], capacity: 2.0)),
    (id: "test:shaft", name: "Arbre", color: (1,1,1), states: [Axis], boxes: [(from: (6,0,6), to: (10,16,10))],
        kinetic: (links: [ShaftEnds])),
    (id: "test:gear", name: "Roue", color: (1,1,1), states: [Axis], boxes: [(from: (6,0,6), to: (10,16,10))],
        kinetic: (links: [ShaftEnds, SmallTeeth])),
    (id: "test:large", name: "Grande roue", color: (1,1,1), states: [Axis], boxes: [(from: (6,0,6), to: (10,16,10))],
        kinetic: (links: [ShaftEnds, LargeTeeth])),
    (id: "test:corner", name: "Renvoi", color: (1,1,1), states: [Axis], boxes: [(from: (6,0,6), to: (10,16,10))],
        kinetic: (links: [Gearbox])),
    (id: "test:reverser", name: "Inverseur", color: (1,1,1), states: [Axis], boxes: [(from: (6,0,6), to: (10,16,10))],
        kinetic: (links: [ReversedEnds])),
    (id: "test:machine", name: "Machine", color: (1,1,1),
        kinetic: (links: [ShaftOn([NegY])], impact: 3.0)),
    (id: "test:regulator", name: "Régulateur", color: (1,1,1), states: [Facing4], boxes: [(from: (6,6,0), to: (10,10,16))],
        kinetic: (links: [ShaftOn([PosZ])], regulator: (out: NegZ))),
]"#;

struct Rig {
    s: RefCell<ChunkStreamer>,
    machines: Machines,
}

impl Rig {
    fn new() -> Self {
        let mut registry = (*BlockRegistry::builtin()).clone();
        registry.add_source("test", PARTS, "test").unwrap();
        let config = StreamingConfig {
            view_radius: 2,
            ..StreamingConfig::default()
        };
        let generator = TerrainGenerator::with_registry(7, Arc::new(registry)).unwrap();
        let mut s = ChunkStreamer::new(generator, config);
        pump_until_idle(&mut s, Vec3::new(5.0, 40.0, 5.0));
        let machines = Machines::with_natives(s.world().registry());
        Self {
            s: RefCell::new(s),
            machines,
        }
    }

    /// Une position en l'air, loin du terrain.
    fn at(x: i32, y: i32, z: i32) -> IVec3 {
        IVec3::new(8 + x, 100 + y, 8 + z)
    }

    fn id(&self, key: &str) -> BlockId {
        self.s.borrow().world().registry().id(key).expect(key)
    }

    fn put(&mut self, pos: IVec3, block: BlockId) {
        assert!(self.s.borrow_mut().set_block(pos, block));
        self.machines.block_changed(&self.s, pos, &mut Vec::new());
    }

    fn place(&mut self, x: i32, y: i32, z: i32, key: &str) {
        let block = self.id(key);
        self.put(Self::at(x, y, z), block);
    }

    fn remove(&mut self, x: i32, y: i32, z: i32) {
        self.put(Self::at(x, y, z), BlockId::AIR);
    }

    /// Fait tourner une source, comme le ferait le script de son mod.
    fn drive(&mut self, x: i32, y: i32, z: i32, speed: f32) {
        // Un tick d'abord : c'est le réseau qui donne sa capacité à une source neuve.
        self.tick();
        Grids::new(&self.s)
            .write(GridPos::world(Self::at(x, y, z)), |e| {
                e.caps_mut().kinetic.as_mut().expect("capacité").speed = speed;
            })
            .expect("état");
    }

    fn tick(&mut self) {
        for _ in 0..3 {
            self.machines.run_tick(&self.s, &mut Vec::new());
        }
    }

    fn speed(&self, x: i32, y: i32, z: i32) -> f32 {
        self.machines
            .kinetics()
            .speed_at(GridPos::world(Self::at(x, y, z)))
    }

    /// La vitesse écrite dans la capacité d'une machine.
    fn received(&self, x: i32, y: i32, z: i32) -> f32 {
        Grids::new(&self.s)
            .read(GridPos::world(Self::at(x, y, z)), |e| {
                e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed)
            })
            .flatten()
            .expect("capacité de rotation")
    }

    fn state(&self, x: i32, y: i32, z: i32) -> KineticState {
        self.machines
            .kinetics()
            .network_at(GridPos::world(Self::at(x, y, z)))
            .expect("réseau")
            .state
    }

    fn count(&self) -> usize {
        self.machines.kinetics().networks().count()
    }
}

#[test]
fn gears_change_direction_and_speed() {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    rig.place(0, 1, 0, "test:gear");
    rig.place(1, 1, 0, "test:gear");
    // En diagonale de la deuxième : une grande roue, puis un arbre au-dessus d'elle.
    rig.place(2, 1, 1, "test:large");
    rig.place(2, 2, 1, "test:shaft");
    // En diagonale de la grande : une petite, deux fois plus rapide qu'elle.
    rig.place(3, 1, 0, "test:gear");
    rig.drive(0, 0, 0, 24.0);
    rig.tick();
    assert_eq!(rig.count(), 1);
    assert_eq!(rig.speed(0, 1, 0), 24.0);
    assert_eq!(rig.speed(1, 1, 0), -24.0, "deux petites : sens inverse");
    assert_eq!(rig.speed(2, 1, 1), 12.0, "grande : moitié, inversée");
    assert_eq!(rig.speed(2, 2, 1), 12.0, "l'arbre suit");
    assert_eq!(rig.speed(3, 1, 0), -24.0, "petite derrière la grande");
}

#[test]
fn a_gearbox_turns_the_corner_and_a_reverser_reverses() {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    rig.place(0, 1, 0, "test:corner[axis=z]");
    rig.place(1, 1, 0, "test:shaft[axis=x]");
    rig.place(-1, 1, 0, "test:shaft[axis=x]");
    rig.place(0, 2, 0, "test:reverser");
    rig.place(0, 3, 0, "test:shaft");
    rig.drive(0, 0, 0, 16.0);
    rig.tick();
    // Vues de dehors, toutes les sorties du renvoi tournent comme son entrée (par dessous :
    // -16 autour de la normale), donc des deux côtés opposées l'une à l'autre.
    assert_eq!(rig.speed(1, 1, 0), -16.0);
    assert_eq!(rig.speed(-1, 1, 0), 16.0);
    assert_eq!(
        rig.speed(0, 3, 0).abs(),
        16.0,
        "l'arbre après l'inverseur tourne"
    );
    let before = rig.speed(0, 3, 0);
    // Le même montage avec un arbre ordinaire à la place de l'inverseur : sens opposé.
    rig.place(0, 2, 0, "test:shaft");
    rig.drive(0, 0, 0, 16.0);
    rig.tick();
    assert_eq!(rig.speed(0, 3, 0), -before);
}

#[test]
fn opposite_sources_block_the_network_without_breaking_anything() {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    rig.place(0, 1, 0, "test:shaft");
    rig.place(0, 2, 0, "test:source");
    rig.drive(0, 0, 0, 16.0);
    rig.drive(0, 2, 0, -16.0);
    rig.tick();
    assert_eq!(rig.state(0, 1, 0).status, KineticStatus::Conflict);
    assert_eq!(rig.speed(0, 1, 0), 0.0);
    // Dans le même sens, la plus rapide mène et les offres s'ajoutent.
    rig.drive(0, 2, 0, 32.0);
    rig.tick();
    let state = rig.state(0, 1, 0);
    assert_eq!(state.status, KineticStatus::Running);
    assert_eq!(rig.speed(0, 1, 0), 32.0);
    assert_eq!(state.supply, 8.0 * 16.0 + 8.0 * 32.0);
}

#[test]
fn a_loop_asking_for_two_speeds_is_blocked() {
    let mut rig = Rig::new();
    // Un carré de quatre renvois reliés par des arbres : cohérent.
    for (x, z) in [(0, 0), (2, 0), (2, 2), (0, 2)] {
        rig.place(x, 1, z, "test:corner");
    }
    rig.place(1, 1, 0, "test:shaft[axis=x]");
    rig.place(1, 1, 2, "test:shaft[axis=x]");
    rig.place(0, 1, 1, "test:shaft[axis=z]");
    rig.place(2, 1, 1, "test:shaft[axis=z]");
    // Un renvoi d'axe Y laisse ses faces du dessus et du dessous fermées : la source entre
    // par un cinquième renvoi.
    rig.place(-1, 1, 0, "test:corner[axis=z]");
    rig.place(-1, 0, 0, "test:source");
    rig.drive(-1, 0, 0, 8.0);
    rig.tick();
    assert_eq!(rig.state(0, 1, 0).status, KineticStatus::Running);
    // Un inverseur dans la boucle : les deux chemins se contredisent.
    rig.place(1, 1, 0, "test:reverser[axis=x]");
    rig.drive(-1, 0, 0, 8.0);
    rig.tick();
    assert_eq!(rig.state(0, 1, 0).status, KineticStatus::Conflict);
}

#[test]
fn too_fast_or_overloaded_networks_stop_and_say_why() {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    rig.place(0, 1, 0, "test:large");
    rig.place(1, 1, 1, "test:gear");
    rig.drive(0, 0, 0, 100.0);
    rig.tick();
    assert_eq!(rig.state(0, 1, 0).status, KineticStatus::Overspeed);
    rig.drive(0, 0, 0, 90.0);
    rig.tick();
    assert_eq!(rig.speed(1, 1, 1), -180.0);

    // Une machine qui demande 3 par tr/min contre une source qui en donne 2.
    rig.place(5, 0, 0, "test:weak");
    rig.place(5, 1, 0, "test:shaft");
    rig.place(5, 2, 0, "test:machine");
    rig.drive(5, 0, 0, 10.0);
    rig.tick();
    let state = rig.state(5, 1, 0);
    assert_eq!(state.status, KineticStatus::Overload);
    assert_eq!((state.supply, state.demand), (20.0, 30.0));
    assert_eq!(rig.received(5, 2, 0), 0.0);
    // Une source plus forte : le réseau repart et la machine reçoit sa vitesse.
    rig.place(5, 0, 0, "test:source");
    rig.drive(5, 0, 0, 10.0);
    rig.tick();
    assert_eq!(rig.state(5, 1, 0).status, KineticStatus::Running);
    assert_eq!(rig.received(5, 2, 0), 10.0);
}

#[test]
fn breaking_a_diagonal_wheel_splits_the_train() {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    rig.place(0, 1, 0, "test:gear");
    rig.place(1, 1, 1, "test:large");
    rig.place(2, 1, 0, "test:gear");
    rig.drive(0, 0, 0, 32.0);
    rig.tick();
    assert_eq!(rig.count(), 1);
    assert_eq!(rig.speed(2, 1, 0), 32.0);
    // Aucun voisin direct : seul le bloc cassé prévient la rotation.
    rig.remove(1, 1, 1);
    rig.tick();
    assert_eq!(rig.count(), 2);
    assert_eq!(rig.speed(2, 1, 0), 0.0);
    assert_eq!(rig.speed(0, 1, 0), 32.0);
    rig.place(1, 1, 1, "test:large");
    rig.tick();
    assert_eq!(rig.count(), 1);
    assert_eq!(rig.speed(2, 1, 0), 32.0);
}

#[test]
fn a_block_swapped_by_a_script_rebuilds_the_network() {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    for y in 1..=3 {
        rig.place(0, y, 0, "test:shaft");
    }
    rig.drive(0, 0, 0, 16.0);
    rig.tick();
    assert_eq!(rig.speed(0, 3, 0), 16.0);
    // Comme le `set_block` d'un script : le bloc change, puis le jeu le signale.
    let at = GridPos::world(Rig::at(0, 2, 0));
    for (key, speed, networks) in [("test:shaft[axis=x]", 0.0, 3), ("test:shaft", 16.0, 1)] {
        let block = rig.id(key);
        assert!(rig.s.borrow_mut().set_block_quiet(at.pos, block));
        rig.machines.block_replaced(Grids::new(&rig.s), at);
        rig.tick();
        assert_eq!(rig.speed(0, 3, 0), speed, "{key}");
        assert_eq!(rig.count(), networks, "{key}");
    }
}

#[test]
fn the_old_blocks_of_the_game_connect_to_the_new_parts() {
    let mut rig = Rig::new();
    // Moteur du jeu, vieil arbre, puis une roue prise par un bout de son arbre.
    rig.place(0, 0, 0, "core:motor");
    rig.place(1, 0, 0, "core:shaft");
    rig.place(2, 0, 0, "test:gear[axis=x]");
    rig.place(3, 0, 0, "core:shaft");
    rig.place(4, 0, 0, "core:fan");
    Grids::new(&rig.s)
        .write(GridPos::world(Rig::at(0, 0, 0)), |e| {
            e.caps_mut().energy.as_mut().expect("énergie").amount = 400;
        })
        .expect("moteur");
    rig.tick();
    let speed = crate::tech::MOTOR_SPEED;
    assert_eq!(rig.state(2, 0, 0).status, KineticStatus::Running);
    assert_eq!(rig.speed(2, 0, 0), speed);
    assert_eq!(rig.received(4, 0, 0), speed);
    // Le même vieil arbre contre le flanc de la roue ne s'y relie pas.
    rig.place(2, 1, 0, "core:shaft");
    rig.tick();
    assert_eq!(rig.speed(2, 1, 0), 0.0);
    assert_eq!(rig.count(), 2);
}

#[test]
fn a_reloaded_line_of_shafts_finds_its_network_again() {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    for y in 1..=3 {
        rig.place(0, y, 0, "test:shaft");
    }
    rig.drive(0, 0, 0, 16.0);
    rig.tick();
    // Comme à la relecture d'un chunk : des machines neuves, prévenues des seuls blocs qui ont
    // un état.
    rig.machines = Machines::with_natives(rig.s.borrow().world().registry());
    let loaded: Vec<IVec3> = (0..=3)
        .map(|y| Rig::at(0, y, 0))
        .filter(|&p| BlockAccess::block_entity(&*rig.s.borrow(), p).is_some())
        .collect();
    assert_eq!(loaded.len(), 4, "chaque pièce garde un état");
    rig.machines.blocks_loaded(&rig.s, &loaded, &mut Vec::new());
    rig.tick();
    assert_eq!(rig.count(), 1);
    assert_eq!(rig.speed(0, 3, 0), 16.0);
}

/// Une source, un renvoi, un régulateur vers l'est, un arbre, un renvoi et sa machine.
fn regulated_line() -> Rig {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    rig.place(0, 1, 0, "test:corner[axis=z]");
    rig.place(1, 1, 0, "test:regulator[facing=east]");
    rig.place(2, 1, 0, "test:shaft[axis=x]");
    rig.place(3, 1, 0, "test:corner[axis=z]");
    rig.place(3, 2, 0, "test:machine");
    rig.drive(0, 0, 0, 24.0);
    rig.tick();
    rig
}

#[test]
fn a_regulator_drives_its_output_at_the_chosen_speed() {
    let mut rig = regulated_line();
    assert_eq!(rig.count(), 2, "le régulateur sépare deux réseaux");
    assert_eq!(rig.speed(1, 1, 0).abs(), 24.0, "il tourne avec son entrée");
    // La vitesse par défaut, quelle que soit celle de l'entrée.
    let forward = rig.speed(2, 1, 0);
    assert_eq!(forward.abs(), 16.0);
    assert_eq!(rig.received(3, 2, 0).abs(), 16.0);
    assert_eq!(rig.state(3, 2, 0).demand, 48.0);
    assert_eq!(
        rig.state(0, 0, 0).demand,
        48.0,
        "la demande retombe sur l'entrée"
    );
    // L'entrée change de sens : la sortie aussi, à la même vitesse.
    rig.drive(0, 0, 0, -8.0);
    rig.tick();
    assert_eq!(rig.state(0, 0, 0).status, KineticStatus::Running);
    assert_eq!(rig.speed(2, 1, 0), -forward);
    // Réglé à 8 tr/min.
    rig.drive(1, 1, 0, 8.0);
    rig.tick();
    assert_eq!(rig.speed(2, 1, 0), -forward / 2.0);
}

#[test]
fn a_regulator_loads_its_input_and_stops_with_it() {
    let mut rig = regulated_line();
    // 3 × 96 dépasse les 8 × 24 de la source.
    rig.drive(1, 1, 0, 96.0);
    rig.tick();
    assert_eq!(rig.state(0, 0, 0).status, KineticStatus::Overload);
    assert_eq!(rig.state(0, 0, 0).demand, 288.0);
    assert_eq!(rig.state(2, 1, 0).status, KineticStatus::Idle);
    assert_eq!(rig.received(3, 2, 0), 0.0);
    // Vitesse nulle : la sortie est à l'arrêt et ne coûte rien.
    rig.drive(1, 1, 0, 0.0);
    rig.tick();
    assert_eq!(rig.state(0, 0, 0).status, KineticStatus::Running);
    assert_eq!(rig.state(0, 0, 0).demand, 0.0);
    assert_eq!(rig.state(2, 1, 0).status, KineticStatus::Idle);
    // Sans source, tout s'arrête.
    rig.drive(1, 1, 0, 16.0);
    rig.remove(0, 0, 0);
    rig.tick();
    assert_eq!(rig.state(2, 1, 0).status, KineticStatus::Idle);
    assert_eq!(rig.received(3, 2, 0), 0.0);
}

#[test]
fn a_regulator_refuses_a_second_source_and_a_loop() {
    // Une source du côté de la sortie.
    let mut rig = regulated_line();
    rig.place(3, 0, 0, "test:source");
    rig.drive(3, 0, 0, 16.0);
    rig.tick();
    assert_eq!(rig.state(3, 2, 0).status, KineticStatus::Conflict);
    assert_eq!(rig.state(0, 0, 0).status, KineticStatus::Running);
    assert_eq!(rig.state(0, 0, 0).demand, 0.0);

    // La sortie revient sur l'entrée.
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    rig.place(0, 1, 0, "test:corner[axis=z]");
    rig.place(1, 1, 0, "test:regulator[facing=east]");
    rig.place(2, 1, 0, "test:corner[axis=z]");
    rig.place(2, 2, 0, "test:corner[axis=z]");
    rig.place(1, 2, 0, "test:shaft[axis=x]");
    rig.place(0, 2, 0, "test:corner[axis=z]");
    rig.drive(0, 0, 0, 24.0);
    rig.tick();
    assert_eq!(rig.count(), 1);
    assert_eq!(rig.state(0, 0, 0).status, KineticStatus::Conflict);
}

#[test]
fn regulators_chain_from_source_to_machine() {
    let mut rig = Rig::new();
    rig.place(0, 0, 0, "test:source");
    rig.place(0, 1, 0, "test:corner[axis=z]");
    rig.place(1, 1, 0, "test:regulator[facing=east]");
    rig.place(2, 1, 0, "test:shaft[axis=x]");
    rig.place(3, 1, 0, "test:regulator[facing=east]");
    rig.place(4, 1, 0, "test:corner[axis=z]");
    rig.place(4, 2, 0, "test:machine");
    rig.drive(0, 0, 0, 24.0);
    rig.drive(3, 1, 0, 48.0);
    rig.tick();
    assert_eq!(rig.count(), 3);
    assert_eq!(rig.speed(2, 1, 0).abs(), 16.0);
    assert_eq!(rig.received(4, 2, 0).abs(), 48.0);
    assert_eq!(rig.state(2, 1, 0).demand, 144.0);
    assert_eq!(rig.state(0, 0, 0).demand, 144.0);
}
