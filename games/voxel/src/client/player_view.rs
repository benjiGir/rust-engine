//! La part fenêtre de `net/player_view.rs` : ses méthodes sur `VoxelGame` (voir le lot 8 du plan
//! multijoueur ; la simulation reste dans `net/player_view.rs`).

use crate::VoxelGame;
use std::time::Instant;
#[allow(unused_imports)]
use voxel_sim::net::player_view::*;

impl VoxelGame {
    /// La fenêtre applique un retour du serveur.
    pub(crate) fn apply_feedback(&mut self, feedback: Feedback) {
        match feedback {
            Feedback::Sound(Sound::Key(key)) => {
                if let Some(audio) = &mut self.client.audio {
                    audio.play(&key);
                }
            }
            Feedback::Sound(Sound::Block { block, kind }) => {
                if let Some(audio) = &mut self.client.audio {
                    audio.play_block(&self.client.registry, engine_voxel::BlockId(block), kind);
                }
            }
            Feedback::Toast(text) => {
                self.client.ui.toast = Some((text, Instant::now()));
            }
            Feedback::Punch => self.client.hand.punch(),
            Feedback::Dust { from, to } => {
                let now = self.client.renderer.time;
                self.client.build_fx.dust(from.into(), to.into(), now);
            }
            Feedback::DockTransfer {
                arm,
                source,
                target,
                item,
            } => {
                self.client.machine_fx.dock_transfer(
                    arm,
                    source,
                    target,
                    item,
                    f64::from(self.client.renderer.time),
                );
            }
            Feedback::Workshop(effect) => self
                .client
                .machine_fx
                .workshop(effect, self.client.renderer.time),
            Feedback::RailMotion(motion) => {
                self.client
                    .grid_meshes
                    .rail_motion(motion, self.client.renderer.time);
            }
            Feedback::TierUnlocked(name) => {
                let key = self
                    .settings
                    .keys
                    .name(voxel_sim::settings::Action::Tiers)
                    .to_string();
                let text = format!("Palier débloqué : {name} (touche {key})");
                log::info!("{text}");
                self.client.ui.toast = Some((text, Instant::now()));
            }
        }
    }
}
