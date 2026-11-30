//! La **grande voie** des vrais trains (sans rapport avec les rails des wagonnets, voir
//! `vehicles/`). La géométrie est dans le moteur (`engine_voxel::plan_track`) ; ici, les gestes
//! des joueurs ([`placing`]) :
//!
//! - la voie en main, un clic ailleurs que sur une voie pose un tronçon, comme un bloc ;
//! - un clic droit sur un tronçon le choisit, un second clic droit tend la voie jusque-là ;
//! - casser un tronçon défait ses liaisons et rend leurs rails.
//!
//! Les liaisons sont dans les entités des tronçons : il n'y a rien d'autre à sauvegarder.
//!
//! Les **voitures** sont des structures mobiles posées sur des bogies (`engine_voxel`,
//! `motion/track/car.rs`), sauvegardées avec les autres structures :
//!
//! - [`yard`] : poser un bogie, assembler et démonter au poste de montage ;
//! - [`hitching`] : atteler et détacher les voitures ;
//! - [`driving`] : rouler, prendre et lâcher les commandes.

pub mod driving;
pub mod hitching;
pub mod placing;
#[cfg(test)]
mod tests;
pub mod yard;

use std::collections::HashMap;

use engine_voxel::GridId;
use glam::IVec3;

use crate::player::players::PlayerId;

/// L'état de la grande voie d'une dimension. Rien n'est sauvegardé.
#[derive(Default)]
pub struct Railway {
    /// Le tronçon que chaque joueur a choisi pour tirer une voie.
    pub(crate) anchors: HashMap<PlayerId, IVec3>,
    /// Qui conduit quelle voiture.
    pub(crate) drivers: HashMap<GridId, Driver>,
    /// La commande que tient chaque conducteur (`ClientMsg::Throttle`).
    pub(crate) inputs: HashMap<PlayerId, f32>,
    /// Le côté qu'il demande aux aiguillages (`ClientMsg::Steer`).
    pub(crate) turns: HashMap<PlayerId, f32>,
}

/// Le conducteur d'une voiture.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Driver {
    pub player: PlayerId,
    /// `-1` quand son poste regarde vers l'arrière de la voiture.
    pub sign: f32,
}

/// La voie d'une dimension qu'on ouvre : aucun tronçon choisi.
pub fn setup(world: &mut engine_ecs::World) {
    world.insert_resource(Railway::default());
}
