//! La **marmite** à la main : un clic droit avec un seau plein y verse son fluide, avec un seau
//! vide on en reprend. Les autres clics ouvrent son écran.

use crate::player::bucket;
use crate::server::VoxelServer;

impl VoxelServer {
    /// `false` : pas de fourneau visé, ou rien qu'un seau puisse y changer.
    pub fn use_stove_bucket(&mut self) -> bool {
        let Some(pos) = self.aim().hit.map(|h| h.block_pos) else {
            return false;
        };
        let block = self.streamer().world().block(pos);
        if !self
            .registry
            .def(block)
            .processor
            .as_ref()
            .is_some_and(|p| p.stove)
        {
            return false;
        }
        let Some(held) = self.players.me().inventory.selected_stack() else {
            return false;
        };
        let items = self.content.items.clone();
        let next = self
            .streamer_mut()
            .block_entity_mut(pos)
            .and_then(|e| e.caps.as_mut())
            .and_then(|caps| bucket::exchange(&items, held, caps));
        let Some(next) = next else {
            return false;
        };
        self.keep_bucket(next);
        self.mods.machines.wake(engine_voxel::GridPos::world(pos));
        self.punch();
        true
    }
}
