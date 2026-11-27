//! Le portique : un chariot part avec sa charge le long de ses poutres, case par case, tant que
//! celle qu'il longe tourne. Il se repose quand elle s'arrête, au bout de la file ou devant un
//! obstacle, et repart de là.

use engine_voxel::{
    BlockAccess, BlockRegistry, DrivenCell, Gantry, GridId, GridPos, MotionDef, StructureDrive,
    SubGrid, beam_along, block_facing,
};
use glam::IVec3;

use crate::server::VoxelServer;

/// Une case locale qu'aucune structure n'occupe : un portique ne cache rien dans son ancre.
const NOWHERE: IVec3 = IVec3::MAX;

/// La structure est-elle un chariot parti avec sa charge ? Son ancre est la poutre de départ :
/// rien n'occupe la case locale zéro (un vérin y a toujours sa tête), et le chariot est du côté
/// qu'il regarde.
pub(super) fn carriage_in(
    registry: &BlockRegistry,
    grid: &SubGrid,
    drive: &StructureDrive,
) -> bool {
    !drive.rotary()
        && grid.block(IVec3::ZERO).is_air()
        && engine_voxel::FACINGS.iter().any(|&facing| {
            let def = registry.def(grid.block(facing));
            def.motion.as_deref() == Some(&MotionDef::Gantry) && block_facing(def) == Some(facing)
        })
}

impl VoxelServer {
    pub(super) fn is_carriage(&self, id: GridId) -> bool {
        let subs = self.mods.subgrids.borrow();
        subs.get(id).is_some_and(|cell| {
            let grid = cell.borrow();
            grid.drive
                .as_ref()
                .is_some_and(|drive| carriage_in(&self.registry, &grid, drive))
        })
    }

    /// La case locale qui reste dans l'actionneur à la course `travel`.
    pub(super) fn hidden_of(&self, grid: &SubGrid, drive: &StructureDrive, travel: i32) -> IVec3 {
        if carriage_in(&self.registry, grid, drive) {
            NOWHERE
        } else {
            drive.hidden(travel)
        }
    }

    /// La rotation de la poutre en `at` couchée selon `along` ; zéro s'il n'y en a pas, `None` si
    /// son chunk n'est pas chargé.
    pub(super) fn beam_speed(&self, at: IVec3, along: IVec3) -> Option<f32> {
        self.rotation_at(at)?;
        if beam_along(&self.streamer(), at) != Some(along) {
            return Some(0.0);
        }
        Some(self.mods.machines.kinetics().speed_at(GridPos::world(at)))
    }

    /// Ce qui partirait avec le chariot s'il avançait d'une case ; `None` s'il ne le peut pas.
    pub(super) fn gantry_start(&self, gantry: Gantry) -> Option<(Vec<DrivenCell>, StructureDrive)> {
        let speed = self.beam_speed(gantry.beam, gantry.along)?;
        if speed == 0.0 {
            return None;
        }
        let way = speed.signum() as i32;
        let next = gantry.beam + gantry.along * way;
        if beam_along(&self.streamer(), next) != Some(gantry.along) {
            return None;
        }
        let cells = gantry
            .moving_cells(&self.streamer(), &self.mods.pegs)
            .ok()?;
        let drive = StructureDrive {
            anchor: gantry.beam,
            dir: gantry.along,
            travel: 0.0,
            goal: way,
            pace: super::pace(speed),
            pegs: Vec::new(),
        };
        self.depart(cells, drive, NOWHERE)
    }
}
