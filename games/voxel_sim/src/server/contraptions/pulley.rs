//! La poulie à corde : en tournant dans un sens elle descend la charge pendue sous elle, dans
//! l'autre elle la remonte. La corde sont des blocs que le jeu pose et reprend au fil de la course.

use engine_voxel::{BlockId, DrivenCell, MAX_ROPE, Pulley, StructureDrive};
use glam::IVec3;

use crate::server::VoxelServer;

impl VoxelServer {
    /// La corde de la poulie en `at`, si c'en est une.
    pub(crate) fn rope_of(&self, at: IVec3) -> Option<BlockId> {
        Pulley::at(&self.streamer(), at).map(|p| p.rope)
    }

    /// Tend la corde sur `length` cases sous la poulie, et reprend ce qui dépasse.
    pub(crate) fn reel(&mut self, anchor: IVec3, rope: BlockId, length: i32) {
        let mut changes = Vec::new();
        {
            let streamer = self.streamer();
            let world = streamer.world();
            for i in 1..=MAX_ROPE {
                let at = anchor - IVec3::Y * i;
                let block = world.block(at);
                if i <= length {
                    if block != rope && engine_voxel::passable(self.registry.def(block), block) {
                        changes.push((at, rope));
                    }
                } else if block == rope {
                    changes.push((at, BlockId::AIR));
                } else {
                    break;
                }
            }
        }
        for (at, block) in changes {
            if self.streamer_mut().set_block_quiet(at, block) {
                self.after_edit(at);
            }
        }
    }

    /// Ce qui partirait avec la poulie si sa corde variait d'une case ; `None` si elle ne le peut
    /// pas. Sans charge, elle ne fait que rentrer sa corde.
    pub(super) fn pulley_start(
        &mut self,
        anchor: IVec3,
        speed: f32,
    ) -> Option<(Vec<DrivenCell>, StructureDrive)> {
        let (pulley, length, cells) = {
            let streamer = self.streamer();
            let pulley = Pulley::at(&streamer, anchor)?;
            let length = pulley.length(&streamer);
            let cells = pulley.moving_cells(&streamer, &self.mods.pegs, length);
            (pulley, length, cells.ok()?)
        };
        let way = speed.signum() as i32;
        if !(0..=MAX_ROPE).contains(&(length + way)) {
            return None;
        }
        if cells.is_empty() {
            if way < 0 {
                self.reel(anchor, pulley.rope, length - 1);
            }
            return None;
        }
        let drive = StructureDrive {
            anchor,
            dir: IVec3::NEG_Y,
            travel: length as f32,
            goal: length + way,
            pace: super::pace(speed),
            pegs: Vec::new(),
        };
        let through = drive.hidden(drive.goal);
        self.depart(cells, drive, through)
    }
}
