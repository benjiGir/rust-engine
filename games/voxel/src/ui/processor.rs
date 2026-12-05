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
        if self.client.registry.def(block).burner.is_some() {
            self.burner_panel(ui, pos);
            return;
        }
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
        let basin = !def.own_motor();
        let above = self.view_world().block(pos + IVec3::Y);
        let mut status = if def.stove {
            if view.heat > 0 {
                "Au feu".to_string()
            } else {
                "Froide : pose un foyer dessous, avec du combustible".to_string()
            }
        } else if view.speed > 0.0 {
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
            if def.grid {
                ui.label(
                    "Posez le motif avec deux objets par case : il en reste un pour le garder.",
                );
            }
            if !def.stove
                && let Some(heat) = crate::ui::recipe_browser::heat_name(view.heat)
            {
                status = format!("{status} · {heat}");
            }
            ui.label(status);
        });
    }

    /// Un foyer : sa case à combustible et ce qui lui reste à brûler.
    fn burner_panel(&mut self, ui: &mut egui::Ui, pos: IVec3) {
        let view = self
            .shown_container()
            .map_or_else(Default::default, |c| c.processor.clone());
        let above = self.view_world().block(pos + IVec3::Y);
        let basin = self.client.registry.def(above).processor.is_some();
        ui.vertical_centered(|ui| {
            ui.label("Combustible");
            self.container_slot(ui, 0);
            ui.add(egui::ProgressBar::new(view.progress).desired_width(120.0));
            ui.label(if view.heat > 0 {
                "Allumé"
            } else if basin {
                "Éteint : il s'allume quand une recette à chaud attend au-dessus"
            } else {
                "Pose une cuve au-dessus du foyer"
            });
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
