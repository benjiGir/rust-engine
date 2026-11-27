use std::cell::RefCell;
use std::sync::Arc;

use glam::{IVec3, Vec3};
use rustc_hash::FxHashSet as HashSet;

use super::*;
use crate::chunk::BlockEntity;
use crate::motion::drive::{StructureDrive, detach, obstacles, settle_drive, step_drive};
use crate::motion::subgrid::{SubGrids, load_grids, save_grids};
use crate::streaming::{StreamingConfig, tests::pump_until_idle};
use crate::worldgen::generator::TerrainGenerator;

const PARTS: &str = r#"[
    (id: "test:piston", name: "Vérin", color: (1,1,1), states: [Facing6], boxes: [(from: (0,0,0), to: (16,16,16))],
        motion: Piston(rod: "test:rod", head: "test:head"),
        kinetic: (links: [ShaftOn([PosX, NegX])], impact: 4.0)),
    (id: "test:rod", name: "Rallonge", color: (1,1,1), states: [Axis], boxes: [(from: (6,0,6), to: (10,16,10))]),
    (id: "test:head", name: "Tête", color: (1,1,1), states: [Facing6], boxes: [(from: (0,0,0), to: (16,16,4))]),
]"#;

struct Rig {
    s: RefCell<ChunkStreamer>,
    grids: SubGrids,
    pegs: Pegs,
}

/// Le vérin des tests, en l'air, qui pousse vers l'est.
const AT: IVec3 = IVec3::new(8, 100, 8);

impl Rig {
    /// Un vérin avec `rods` rallonges derrière lui.
    fn new(rods: i32) -> Self {
        let mut registry = (*BlockRegistry::builtin()).clone();
        registry.add_source("test", PARTS, "test").unwrap();
        let config = StreamingConfig {
            view_radius: 2,
            ..StreamingConfig::default()
        };
        let generator = TerrainGenerator::with_registry(7, Arc::new(registry)).unwrap();
        let mut s = ChunkStreamer::new(generator, config);
        pump_until_idle(&mut s, Vec3::new(5.0, 40.0, 5.0));
        let grids = SubGrids::new(s.world().registry().clone());
        let mut rig = Self {
            s: RefCell::new(s),
            grids,
            pegs: Pegs::default(),
        };
        rig.put(AT, "test:piston[facing=east]");
        for i in 1..=rods {
            rig.put(AT - IVec3::X * i, "test:rod[axis=x]");
        }
        rig
    }

    fn id(&self, key: &str) -> BlockId {
        self.s.borrow().world().registry().id(key).expect(key)
    }

    fn put(&mut self, at: IVec3, key: &str) {
        let block = self.id(key);
        assert!(self.s.borrow_mut().set_block(at, block));
    }

    fn block(&self, at: IVec3) -> BlockId {
        self.s.borrow().world().block(at)
    }

    fn piston(&self) -> Piston {
        Piston::at(&self.s.borrow(), AT).expect("un vérin")
    }

    /// Avance le vérin jusqu'à la course `goal` (une case de plus ou de moins), comme le jeu.
    fn push(&mut self, goal: i32) -> Result<(), Vec<IVec3>> {
        let piston = self.piston();
        let (out, _) = piston.stroke(&self.s.borrow());
        let cells = piston
            .moving_cells(&self.s.borrow(), &self.pegs)
            .expect("structure");
        let drive = StructureDrive {
            anchor: piston.at,
            dir: piston.dir,
            travel: out as f32,
            goal,
            pace: 2.0,
            pegs: Vec::new(),
        };
        let vacated: HashSet<IVec3> = cells.iter().filter(|c| !c.hidden).map(|c| c.at).collect();
        let locals = cells.iter().map(|c| c.at - piston.at - piston.dir * out);
        let blocked = obstacles(
            &self.s.borrow(),
            &drive,
            locals,
            goal,
            piston.hidden_cell(goal),
            &vacated,
        )
        .expect("monde chargé");
        if !blocked.is_empty() {
            return Err(blocked.into_iter().map(|(_, at)| at).collect());
        }
        let (id, _) = detach(
            &mut self.s.borrow_mut(),
            &mut self.grids,
            &mut self.pegs,
            cells,
            drive,
        )
        .expect("détachée");
        for _ in 0..120 {
            step_drive(&mut self.grids.get(id).unwrap().borrow_mut(), 1.0 / 60.0);
        }
        let grid = self.grids.remove(id).unwrap();
        assert!(grid.drive.as_ref().unwrap().arrived());
        settle_drive(
            &mut self.s.borrow_mut(),
            &mut self.pegs,
            &grid,
            goal,
            piston.hidden_cell(goal),
        )
        .expect("reposée");
        Ok(())
    }

    /// Le bras, de la rallonge la plus en arrière à la tête.
    fn arm(&self) -> String {
        let (rod, head) = (
            self.id("test:rod[axis=x]"),
            self.id("test:head[facing=east]"),
        );
        (-4..=4)
            .map(|i| match self.block(AT + IVec3::X * i) {
                _ if i == 0 => 'V',
                b if b == rod => 'r',
                b if b == head => 'T',
                b if b.is_air() => '.',
                _ => 'x',
            })
            .collect()
    }
}

#[test]
fn the_arm_slides_out_of_the_piston_and_back_without_losing_a_rod() {
    let mut rig = Rig::new(3);
    assert_eq!(rig.piston().stroke(&rig.s.borrow()), (0, 3));
    assert_eq!(rig.arm(), ".rrrV....");
    rig.push(1).unwrap();
    assert_eq!(rig.arm(), "..rrVT...");
    assert_eq!(rig.piston().stroke(&rig.s.borrow()), (1, 3));
    rig.push(2).unwrap();
    rig.push(3).unwrap();
    assert_eq!(rig.arm(), "....VrrT.");
    assert_eq!(rig.piston().stroke(&rig.s.borrow()), (3, 3));
    rig.push(2).unwrap();
    rig.push(1).unwrap();
    rig.push(0).unwrap();
    assert_eq!(rig.arm(), ".rrrV....");
}

#[test]
fn the_load_follows_the_head_with_its_pegged_blocks_and_their_state() {
    let mut rig = Rig::new(2);
    let root = AT + IVec3::X;
    let chest = root + IVec3::Y;
    let stranger = root - IVec3::Y;
    rig.put(root, "core:oak_planks");
    rig.put(chest, "core:chest");
    rig.put(stranger, "core:oak_planks");
    rig.s.borrow_mut().set_block_entity(
        chest,
        Some(BlockEntity {
            data: vec![42],
            ..BlockEntity::default()
        }),
    );
    rig.pegs
        .insert(crate::motion::pegs::between(root, chest).unwrap());
    rig.push(1).unwrap();
    let moved = chest + IVec3::X;
    assert_eq!(rig.block(root + IVec3::X), rig.id("core:oak_planks"));
    assert_eq!(rig.block(moved), rig.id("core:chest"));
    assert_eq!(rig.s.borrow().block_entity(moved).unwrap().data, vec![42]);
    assert!(rig.block(chest).is_air());
    assert!(
        !rig.block(stranger).is_air(),
        "le bloc non chevillé reste en place"
    );
    assert!(rig.pegs.linked(root + IVec3::X, moved), "la cheville suit");
    // Rentré, tout revient : la tête tire sa charge.
    rig.push(0).unwrap();
    assert_eq!(rig.block(root), rig.id("core:oak_planks"));
    assert_eq!(rig.block(chest), rig.id("core:chest"));
    assert_eq!(rig.pegs.len(), 1);
}

#[test]
fn a_block_in_the_way_stops_the_piston_and_nothing_changes() {
    let mut rig = Rig::new(2);
    rig.put(AT + IVec3::X, "core:oak_planks");
    rig.put(AT + IVec3::X * 2, "core:stone");
    assert_eq!(rig.push(1), Err(vec![AT + IVec3::X * 2]));
    assert_eq!(rig.arm(), "..rrVxx..");
    // L'herbe ou l'eau ne gênent pas.
    rig.put(AT + IVec3::X * 2, "core:water");
    rig.push(1).unwrap();
    assert_eq!(rig.block(AT + IVec3::X * 2), rig.id("core:oak_planks"));
}

#[test]
fn a_structure_saved_in_motion_comes_back_with_its_movement_and_pegs() {
    let mut rig = Rig::new(2);
    let root = AT + IVec3::X;
    rig.put(root, "core:oak_planks");
    rig.put(root + IVec3::Y, "core:oak_planks");
    rig.pegs
        .insert(crate::motion::pegs::between(root, root + IVec3::Y).unwrap());
    let piston = rig.piston();
    let cells = piston.moving_cells(&rig.s.borrow(), &rig.pegs).unwrap();
    let drive = StructureDrive {
        anchor: AT,
        dir: IVec3::X,
        travel: 0.0,
        goal: 1,
        pace: 1.0,
        pegs: Vec::new(),
    };
    let (id, _) = detach(
        &mut rig.s.borrow_mut(),
        &mut rig.grids,
        &mut rig.pegs,
        cells,
        drive,
    )
    .unwrap();
    step_drive(&mut rig.grids.get(id).unwrap().borrow_mut(), 0.4);
    let dir = std::env::temp_dir().join(format!("voxel-driven-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    save_grids(&dir, &rig.grids).unwrap();
    let registry = rig.s.borrow().world().registry().clone();
    let loaded = load_grids(&dir, &registry).unwrap();
    let before = rig.grids.get(id).unwrap().borrow();
    let after = loaded.get(id).unwrap().borrow();
    assert_eq!(after.drive, before.drive);
    assert_eq!(after.drive.as_ref().unwrap().travel, 0.4);
    assert_eq!(after.drive.as_ref().unwrap().pegs.len(), 1);
    assert_eq!(after.position, before.position);
    let _ = std::fs::remove_dir_all(dir);
}
