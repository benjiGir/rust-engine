//! Les **portes coulissantes** : un clic les ouvre ou les ferme, et celles d'un train en horaire
//! s'ouvrent à quai et se ferment au départ.
//!
//! Une porte ouverte est un second bloc, `<id>_open`, tourné comme elle : ses battants sont
//! rentrés dans les montants. Les portes du même côté qui se touchent bougent ensemble.

use std::collections::BTreeSet;

use engine_voxel::{
    BlockAccess, BlockId, BlockRegistry, GridId, SLIDING_DOOR, SubGrid, block_facing,
};
use glam::{IVec3, Vec3};

use super::driving;
use crate::server::VoxelServer;
use crate::world::sound_ids::{DOOR_CLOSE, DOOR_OPEN};

/// Le suffixe du bloc d'une porte ouverte.
const OPEN: &str = "_open";
/// Pas plus de blocs de porte qui bougent d'un clic.
const GROUP: usize = 64;

fn is_sliding_door(registry: &BlockRegistry, block: BlockId) -> bool {
    registry.def(block).behavior.as_deref() == Some(SLIDING_DOOR)
}

fn is_open(registry: &BlockRegistry, block: BlockId) -> bool {
    registry.def(registry.base(block)).key.ends_with(OPEN)
}

/// La même porte, ouverte ou fermée (`None` : elle l'est déjà, ou son bloc jumeau manque).
fn moved(registry: &BlockRegistry, block: BlockId, open: bool) -> Option<BlockId> {
    if !is_sliding_door(registry, block) || is_open(registry, block) == open {
        return None;
    }
    let key = &registry.def(registry.base(block)).key;
    let closed = key.strip_suffix(OPEN).unwrap_or(key);
    let wanted = if open {
        registry.id(&format!("{closed}{OPEN}"))
    } else {
        registry.id(closed)
    }?;
    Some(registry.variant(wanted, &registry.def(block).state_values))
}

/// Les cases des portes qui bougent avec celle en `start` : celles tournées comme elle qui la
/// touchent, au-dessus, en dessous et à côté, de proche en proche.
fn group(registry: &BlockRegistry, block: &dyn Fn(IVec3) -> BlockId, start: IVec3) -> Vec<IVec3> {
    let facing = |cell| block_facing(registry.def(block(cell)));
    let front = facing(start);
    let along = front.map_or(IVec3::X, |f| IVec3::new(f.z.abs(), 0, f.x.abs()));
    let mut found = BTreeSet::from([start.to_array()]);
    let mut open = vec![start];
    while let Some(cell) = open.pop() {
        for next in [IVec3::Y, IVec3::NEG_Y, along, -along].map(|step| cell + step) {
            if found.len() < GROUP
                && is_sliding_door(registry, block(next))
                && facing(next) == front
                && found.insert(next.to_array())
            {
                open.push(next);
            }
        }
    }
    found.into_iter().map(IVec3::from_array).collect()
}

impl VoxelServer {
    /// Un clic droit sur la porte coulissante en `local` de la structure `id`.
    pub(crate) fn use_car_door(&mut self, id: GridId, local: IVec3) -> bool {
        let (open, at) = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id) else {
                return false;
            };
            let mut grid = grid.borrow_mut();
            let block = grid.world().block(local);
            if !is_sliding_door(&self.registry, block) {
                return false;
            }
            let open = !is_open(&self.registry, block);
            let cells = group(&self.registry, &|c| grid.world().block(c), local);
            self.move_grid_doors(&mut grid, &cells, open);
            (open, grid.to_world(local.as_vec3() + Vec3::splat(0.5)))
        };
        self.door_sound(open, at);
        true
    }

    /// Un clic droit sur une porte coulissante posée au sol.
    pub fn use_sliding_door(&mut self, pos: IVec3) -> bool {
        let block = self.streamer().world().block(pos);
        if !is_sliding_door(&self.registry, block) {
            return false;
        }
        let open = !is_open(&self.registry, block);
        let cells = {
            let streamer = self.streamer();
            group(&self.registry, &|c| streamer.world().block(c), pos)
        };
        for cell in cells {
            let block = self.streamer().world().block(cell);
            if let Some(next) = moved(&self.registry, block, open) {
                self.edit(cell, next);
            }
        }
        self.punch();
        self.door_sound(open, pos.as_vec3() + Vec3::splat(0.5));
        true
    }

    /// Ouvre ou ferme toutes les portes du train de la voiture `car`.
    pub(crate) fn set_train_doors(&mut self, car: GridId, open: bool) {
        let mut heard = None;
        {
            let subs = self.mods.subgrids.borrow();
            for (id, _) in driving::train_of(&subs, car).cars {
                let Some(grid) = subs.get(id) else {
                    continue;
                };
                let mut grid = grid.borrow_mut();
                let cells: Vec<IVec3> = grid
                    .cells()
                    .filter(|&c| {
                        let block = grid.world().block(c);
                        moved(&self.registry, block, open).is_some()
                    })
                    .collect();
                if let Some(&first) = cells.iter().min_by_key(|c| c.to_array()) {
                    heard = Some(grid.to_world(first.as_vec3() + Vec3::splat(0.5)));
                }
                self.move_grid_doors(&mut grid, &cells, open);
            }
        }
        if let Some(at) = heard {
            self.door_sound(open, at);
        }
    }

    fn move_grid_doors(&self, grid: &mut SubGrid, cells: &[IVec3], open: bool) {
        for &cell in cells {
            if let Some(next) = moved(&self.registry, grid.world().block(cell), open) {
                grid.set_block(cell, next);
            }
        }
    }

    fn door_sound(&mut self, open: bool, at: Vec3) {
        let key = if open { DOOR_OPEN } else { DOOR_CLOSE };
        self.sound_at(key, at);
    }
}
