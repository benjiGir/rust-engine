//! Le moulin : un moyeu qui fait tourner tout seul la structure posée devant lui, tant qu'elle
//! porte assez de toiles, que rien ne la barre et qu'aucun courant ne l'arrête. Tant qu'elle
//! tourne, le moyeu est une source de rotation, d'autant plus forte qu'il y a de toiles.

use engine_voxel::{
    BlockAccess, BlockId, DrivenCell, GridId, MotionDef, StructureDrive, TurnAxis, received_power,
    turntable_cells,
};
use glam::IVec3;

use crate::server::VoxelServer;

/// Sous ce nombre de toiles, le vent ne suffit pas.
const SAILS_NEEDED: usize = 8;
/// Les toiles au-delà desquelles un moulin ne gagne plus en force.
const SAILS_COUNTED: usize = 64;
/// La vitesse d'un moulin couvert de toiles, en tours par minute.
const FASTEST: f32 = 16.0;

/// La vitesse d'un moulin de `sails` toiles ; `None` s'il en manque.
fn windmill_speed(sails: usize) -> Option<f32> {
    (sails >= SAILS_NEEDED).then(|| (6.0 + (sails / 4) as f32).min(FASTEST))
}

impl VoxelServer {
    /// La vitesse (signée) et la force par tr/min que le moulin en `anchor` tirerait des blocs
    /// `blocks` ; `None` s'il doit rester immobile.
    fn wind(&self, anchor: IVec3, blocks: impl Iterator<Item = BlockId>) -> Option<(f32, f32)> {
        let streamer = self.streamer();
        if received_power(&*streamer, anchor) > 0 {
            return None;
        }
        let sails = blocks
            .filter(|&b| self.registry.def(b).motion.as_deref() == Some(&MotionDef::Sail))
            .count();
        // La clé à molette inverse le sens d'un moulin : le premier octet de ses données.
        let reversed = streamer
            .block_entity(anchor)
            .is_some_and(|e| e.data.first() == Some(&1));
        let speed = windmill_speed(sails)?;
        let strength = sails.min(SAILS_COUNTED) as f32;
        Some((if reversed { -speed } else { speed }, strength))
    }

    /// Le premier quart de tour d'un moulin à l'arrêt.
    pub(super) fn windmill_start(
        &mut self,
        anchor: IVec3,
        facing: IVec3,
    ) -> Option<(Vec<DrivenCell>, StructureDrive)> {
        let cells = turntable_cells(&self.streamer(), &self.mods.pegs, anchor, facing).ok();
        let start = cells.and_then(|cells| {
            let (speed, strength) = self.wind(anchor, cells.iter().map(|c| c.block))?;
            let start = self.quarter_of(anchor, TurnAxis::along(facing), cells, speed)?;
            Some((start, speed, strength))
        });
        let Some((start, speed, strength)) = start else {
            self.set_source(anchor, 0.0, 0.0);
            return None;
        };
        self.set_source(anchor, speed, strength);
        Some(start)
    }

    /// Un moulin arrivé sur un quart de tour : il continue tant que le vent le pousse.
    pub(super) fn windmill_quarter(&mut self, id: GridId, drive: &StructureDrive) {
        let blocks: Vec<BlockId> = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id).map(|g| g.borrow()) else {
                return;
            };
            grid.cells().map(|c| grid.block(c)).collect()
        };
        let Some((speed, strength)) = self.wind(drive.anchor, blocks.into_iter()) else {
            self.rest(id, drive.goal);
            return;
        };
        self.set_source(drive.anchor, speed, strength);
        let next = drive.goal + drive.axis().sense(speed);
        self.turn_on(id, drive, speed, next);
    }

    /// La rotation qu'une source mue par le jeu donne à son réseau : sa vitesse, et sa force par
    /// tr/min.
    pub(super) fn set_source(&mut self, at: IVec3, speed: f32, strength: f32) {
        let mut streamer = self.world.borrow_mut();
        let current = streamer
            .block_entity(at)
            .and_then(|e| e.caps.as_ref()?.kinetic.as_ref())
            .map(|k| (k.speed, k.stress_capacity));
        // Ne pas écrire pour rien : le chunk serait noté à sauvegarder.
        if current.is_none_or(|current| current == (speed, strength)) {
            return;
        }
        if let Some(kinetic) = streamer
            .block_entity_mut(at)
            .and_then(|e| e.caps.as_mut()?.kinetic.as_mut())
        {
            kinetic.speed = speed;
            kinetic.stress_capacity = strength;
        }
    }
}
