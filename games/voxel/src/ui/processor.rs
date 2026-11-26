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
        let view = self
            .shown_container()
            .map_or_else(Default::default, |c| c.processor.clone());
        crate::ui::layout::processor(ui, def.inputs, def.outputs, view.progress, |ui, index| {
            self.container_slot(ui, index);
        });
        let basin = def.recipes.is_none();
        let above = self.view_world().block(pos + IVec3::Y);
        let status = if view.speed > 0.0 {
            format!("Rotation : {:.0} tr/min", view.speed)
        } else if basin && self.client.registry.def(above).head.is_none() {
            "Pose un outil au-dessus de la cuve".to_string()
        } else {
            "À l'arrêt : amène un arbre qui tourne, avec assez de force".to_string()
        };
        ui.vertical_centered(|ui| {
            for (index, (fluid, amount, capacity)) in view.tanks.iter().enumerate() {
                let side = if index == 0 && def.fluid_input > 0 {
                    "Entrée"
                } else {
                    "Sortie"
                };
                let name = fluid
                    .as_deref()
                    .map_or_else(|| "vide".to_string(), |f| self.fluid_name(f));
                ui.label(format!("{side} : {name}, {amount} / {capacity} mB"));
            }
            ui.label(status);
            if let Some(heat) = crate::ui::recipe_browser::heat_name(view.heat) {
                ui.label(heat);
            }
        });
    }

    /// Le nom d'un fluide (`core:water` donne « Eau »).
    pub(crate) fn fluid_name(&self, id: &str) -> String {
        self.view_world()
            .fluids()
            .and_then(|f| f.get(id))
            .map_or_else(|| id.to_string(), |f| f.name.clone())
    }
}
