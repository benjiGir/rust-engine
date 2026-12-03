//! Le **frein à main** : un levier bâti dans une voiture. Serré (un second bloc, `<id>_on`), il
//! retient tout le train, en pente comme sur le plat, et personne ne le fait avancer.

use engine_voxel::{BlockAccess, BlockRegistry, Consist, GridId, SubGrid, SubGrids};
use glam::{IVec3, Vec3};

use crate::server::VoxelServer;

/// Le comportement d'un frein à main.
pub const TRAIN_HANDBRAKE: &str = "core:train_handbrake";
/// Le suffixe du bloc d'un frein serré.
const ON: &str = "_on";

fn is_handbrake(registry: &BlockRegistry, grid: &SubGrid, cell: IVec3) -> bool {
    registry.def(grid.block(cell)).behavior.as_deref() == Some(TRAIN_HANDBRAKE)
}

fn is_set(registry: &BlockRegistry, grid: &SubGrid, cell: IVec3) -> bool {
    registry
        .def(registry.base(grid.block(cell)))
        .key
        .ends_with(ON)
}

/// Un frein à main du train est-il serré ?
pub(crate) fn engaged(grids: &SubGrids, train: &Consist) -> bool {
    train.cars.iter().any(|&(id, _)| {
        grids.get(id).is_some_and(|grid| {
            let grid = grid.borrow();
            let registry = grid.registry();
            grid.cells()
                .any(|c| is_handbrake(registry, &grid, c) && is_set(registry, &grid, c))
        })
    })
}

impl VoxelServer {
    /// Un clic droit sur le frein à main en `local` de la voiture `id` : le serrer ou le
    /// desserrer. `false` : ce n'en est pas un.
    pub(crate) fn use_car_handbrake(&mut self, id: GridId, local: IVec3) -> bool {
        let (set, at) = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id) else {
                return false;
            };
            let mut grid = grid.borrow_mut();
            if !is_handbrake(&self.registry, &grid, local) {
                return false;
            }
            let block = grid.block(local);
            let key = &self.registry.def(self.registry.base(block)).key;
            let set = !key.ends_with(ON);
            let wanted = if set {
                self.registry.id(&format!("{key}{ON}"))
            } else {
                key.strip_suffix(ON).and_then(|off| self.registry.id(off))
            };
            let Some(wanted) = wanted else {
                return false;
            };
            let next = self
                .registry
                .variant(wanted, &self.registry.def(block).state_values);
            grid.set_block(local, next);
            (set, grid.to_world(local.as_vec3() + Vec3::splat(0.5)))
        };
        self.punch();
        self.sound_at("core:place_metal", at);
        self.toast(if set {
            "Frein à main serré"
        } else {
            "Frein à main desserré"
        });
        true
    }
}
