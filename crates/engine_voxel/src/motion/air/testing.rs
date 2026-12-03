//! Les blocs d'essai des ailes, des roues et des amarres.

use std::sync::Arc;

use glam::IVec3;

use crate::grid::BlockAccess as _;
use crate::motion::subgrid::SubGrid;
use crate::registry::BlockRegistry;

pub(crate) fn registry() -> Arc<BlockRegistry> {
    let mut registry = (*BlockRegistry::builtin()).clone();
    registry
        .add_source(
            "test",
            r#"[
                (id: "test:wing", name: "Aile", color: (1,1,1), boxes: [(from: (0, 6, 0), to: (16, 9, 16))], states: [Facing4], flight: Wing, mass: 0.2),
                (id: "test:fin", name: "Dérive", color: (1,1,0), boxes: [(from: (7, 0, 0), to: (9, 16, 16))], states: [Facing4], flight: Fin, mass: 0.2),
                (id: "test:elevator", name: "Gouverne", color: (1,0,1), boxes: [(from: (0, 6, 0), to: (16, 9, 16))], states: [Facing4], flight: Elevator, mass: 0.2),
                (id: "test:rotor", name: "Rotor", color: (0,0,1), boxes: [(from: (2, 2, 0), to: (14, 14, 12))], states: [Facing6], flight: Rotor),
                (id: "test:blade", name: "Pale", color: (0,1,1), mass: 0.2, flight: Blade),
                (id: "test:slab", name: "Dalle", color: (1,1,1), boxes: [(from: (0,0,0), to: (16,8,16))]),
                (id: "test:mooring_out", name: "Départ", color: (1,0,0), boxes: [(from: (0, 0, 0), to: (16, 16, 16))], states: [Facing6], flight: MooringOut),
                (id: "test:mooring_in", name: "Arrivée", color: (0,0,1), boxes: [(from: (0, 0, 0), to: (16, 16, 16))], states: [Facing6], flight: MooringIn),
                (id: "test:crystal", name: "Cristal", color: (0,1,1), flight: Aerolith),
                (id: "test:wheel", name: "Roue", color: (0,0,0), solid: false, boxes: [(from: (3, 0, 0), to: (13, 16, 16))], states: [Facing4], flight: Wheel, kinetic: (links: [ShaftOn([PosX, NegX])], impact: 2.0)),
            ]"#,
            "test",
        )
        .unwrap();
    Arc::new(registry)
}

pub(crate) fn put(grid: &mut SubGrid, key: &str, cell: IVec3) {
    let block = grid.registry().id(key).unwrap();
    grid.set_block(cell, block);
}
