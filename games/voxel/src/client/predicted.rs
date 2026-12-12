//! La part fenêtre de `net/predicted.rs` : ses méthodes sur `VoxelGame` (voir le lot 8 du plan
//! multijoueur ; la simulation reste dans `net/predicted.rs`).

use engine_voxel::PLAYER_EYE_HEIGHT;
use glam::Vec3;
#[allow(unused_imports)]
use voxel_sim::net::predicted::*;

impl crate::VoxelGame {
    /// La fenêtre place son joueur elle-même (vol automatique, démo, `ctl`) : son corps prédit, et
    /// le serveur, d'accord sur cette place (le prochain `Move` ne sera pas pris pour périmé).
    pub(crate) fn place_eye(&mut self, eye: Vec3) {
        let feet = eye - Vec3::Y * PLAYER_EYE_HEIGHT;
        self.client.body.place(feet);
        let entity = self.server.players.entity();
        voxel_sim::player::set_eye(&self.server.ecs, entity, eye);
        self.server
            .ecs
            .remove::<voxel_sim::components::OnGrid>(entity);
        let state = self.server.players.local_mut();
        state.synced = Some(feet);
        state.deck = None;
    }

    /// Marche ou vol, ici et au serveur.
    pub(crate) fn toggle_fly(&mut self) {
        self.client.body.toggle_mode();
        let entity = self.server.players.entity();
        voxel_sim::player::toggle_mode(&mut self.server.ecs, entity);
    }

    /// Un pas de la physique du joueur, chez la fenêtre, puis son envoi au serveur.
    pub(crate) fn predict_move(&mut self, walk: Vec3, jump: bool, sneak: bool, dt: f32) {
        // La gravité de la dimension (transitoire : lue au serveur, elle viendra d'une vue).
        let gravity = engine_voxel::GRAVITY
            * self
                .server
                .ecs
                .get_resource::<voxel_sim::components::GravityScale>()
                .map_or(1.0, |g| g.0);
        let ships = self.client.view.entities.ships();
        self.client.body.step(
            self.client.view.replica(),
            &ships,
            walk,
            jump,
            sneak,
            gravity,
            dt,
        );
        // En attente de sa structure, le serveur nous porte : un `Move` d'ici nous en ferait
        // descendre.
        if !self.client.body.awaiting_deck() {
            self.send_local_move(walk, jump);
        }
    }
}
