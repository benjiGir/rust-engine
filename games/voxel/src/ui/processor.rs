//! L'écran d'une machine à données (`core:processor`) : ses cases, l'avancement et sa rotation.

use engine_render::egui;
use glam::IVec3;

use crate::VoxelGame;

impl VoxelGame {
    /// Le nom du bloc ouvert.
    pub(crate) fn processor_title(&self, pos: IVec3) -> String {
        let block = self.view_world().block(pos);
        self.client.registry.def(block).name.clone()
    }

    pub(crate) fn processor_panel(&mut self, ui: &mut egui::Ui, pos: IVec3) {
        let block = self.view_world().block(pos);
        // Le bloc a disparu pendant que l'écran était ouvert : rien à montrer.
        let Some(def) = self.client.registry.def(block).processor.clone() else {
            return;
        };
        let [progress, speed] = self.shown_container().map_or([0.0; 2], |c| c.processor);
        crate::ui::layout::processor(ui, def.inputs, def.outputs, progress, |ui, index| {
            self.container_slot(ui, index);
        });
        ui.vertical_centered(|ui| {
            ui.label(if speed > 0.0 {
                format!("Rotation : {speed:.0} tr/min")
            } else {
                "À l'arrêt : amène un arbre qui tourne, avec assez de force".to_string()
            });
        });
    }
}
