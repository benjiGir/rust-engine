//! La **grande voie** des vrais trains (sans rapport avec les rails des wagonnets, voir
//! `vehicles/`). La géométrie est dans le moteur (`engine_voxel::plan_track`) ; ici, les gestes
//! des joueurs ([`placing`]) :
//!
//! - la voie en main, un clic ailleurs que sur une voie pose un tronçon, comme un bloc ;
//! - un clic droit sur un tronçon le choisit, un second clic droit tend la voie jusque-là ;
//! - casser un tronçon défait ses liaisons et rend leurs rails.
//!
//! Les liaisons sont dans les entités des tronçons : il n'y a rien d'autre à sauvegarder.

pub mod placing;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use glam::IVec3;

use crate::player::players::PlayerId;

/// L'état de la grande voie d'une dimension. Rien n'est sauvegardé.
#[derive(Default)]
pub struct Railway {
    /// Le tronçon que chaque joueur a choisi pour tirer une voie.
    pub(crate) anchors: HashMap<PlayerId, IVec3>,
}

/// La voie d'une dimension qu'on ouvre : aucun tronçon choisi.
pub fn setup(world: &mut engine_ecs::World) {
    world.insert_resource(Railway::default());
}
