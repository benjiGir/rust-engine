//! Les **aiguilleurs** : un levier posé près de la voie, qu'on tourne d'un clic droit pour dire
//! aux trains où aller à l'embranchement du tronçon le plus proche.
//!
//! Le choix n'est pas dans le levier mais dans l'entité du tronçon (voir `track_entity_with`) : il
//! se sauvegarde avec le chunk, et la carte des voies le retient pour les trains lointains.

use engine_voxel::{Switch, TRACK_SWITCH, track_entity_with, track_links, track_switch};
use glam::IVec3;

use super::Railway;
use crate::server::VoxelServer;

impl VoxelServer {
    /// Un clic droit sur un aiguilleur : le choix du tronçon le plus proche passe au suivant.
    pub fn use_track_switch(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if self.registry.def(block).behavior.as_deref() != Some(TRACK_SWITCH) {
            return false;
        }
        self.punch();
        let track = {
            let streamer = self.streamer();
            self.ecs
                .get_resource::<Railway>()
                .and_then(|railway| railway.atlas.platform(&streamer, hit.block_pos))
        };
        let Some(track) = track else {
            self.toast("Aucune voie à portée de l'aiguilleur");
            return true;
        };
        match self.turn_switch(track) {
            Some(now) => {
                self.sound("core:place_soft");
                self.toast(&format!("Aiguillage {}", now.label()));
            }
            None => self.toast("Cette voie n'est pas chargée"),
        }
        true
    }

    /// Fait passer l'aiguilleur du tronçon `track` au choix suivant, et dit lequel.
    pub(crate) fn turn_switch(&mut self, track: IVec3) -> Option<Switch> {
        let now = {
            let streamer = self.streamer();
            let entity = streamer.block_entity(track);
            (track_links(entity), track_switch(entity).cycled())
        };
        let entity = track_entity_with(&now.0, now.1);
        if !self.streamer_mut().set_block_entity(track, Some(entity)) {
            return None;
        }
        self.observe_track(track);
        Some(now.1)
    }
}
