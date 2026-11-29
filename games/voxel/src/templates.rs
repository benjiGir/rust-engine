//! Les écrans des gabarits : le bâtisseur et la table à dessin. Tout vient des vues du serveur, et
//! chaque geste lui est envoyé (`voxel_sim::templates::play`).

use engine_render::egui;
use voxel_sim::net::protocol::{ClientMsg, ScreenAction};
use voxel_sim::server::screen_actions::ScreenView;
use voxel_sim::templates::Material;
use voxel_sim::templates::play::{BuilderView, TableView, TemplateAction};

use crate::ui::info::{template_size, template_title};
use crate::ui::skin;

/// Les décalages réglables d'un bâtisseur : leur nom, dans l'ordre de `BuilderSettings::offset`.
const AXES: [&str; 3] = ["Avant", "Hauteur", "Droite"];

impl crate::VoxelGame {
    fn template_gesture(&mut self, action: TemplateAction) {
        self.send_now(ClientMsg::Screen(ScreenAction::Template(action)));
    }

    /// Le nom d'un matériau manquant (une pièce taillée dit sa matière).
    fn material_label(&self, material: &Material) -> String {
        let items = &self.client.content.items;
        let Some(id) = items.id(&material.item) else {
            return material.item.clone();
        };
        let def = items.get(id);
        voxel_sim::shaping::materials::piece_name(&self.client.registry, def, material.damage)
            .unwrap_or_else(|| def.name.clone())
    }

    /// Le bâtisseur : sa case à gabarit, la place du chantier et où il en est.
    pub(crate) fn builder_panel(&mut self, ui: &mut egui::Ui) {
        let Some(ScreenView::Builder(view)) = self.shown_screen().cloned() else {
            ui.label("...");
            return;
        };
        ui.horizontal(|ui| {
            self.container_slot(ui, 0);
            ui.vertical(|ui| match &view.template {
                Some(card) => {
                    ui.strong(template_title(card));
                    ui.label(template_size(card));
                }
                None => {
                    ui.label("Pose un gabarit rempli dans la case.");
                }
            });
        });
        if view.speed == 0.0 {
            ui.label(
                egui::RichText::new("Pas de rotation : le bâtisseur attend un arbre sous lui.")
                    .color(skin::RED),
            );
        } else {
            ui.label(format!(
                "Entraîné à {:.0} tr/min : plus vite il tourne, plus vite il bâtit.",
                view.speed.abs()
            ));
        }
        ui.add_space(4.0);
        let mut action = None;
        if view.template.is_some() {
            ui.horizontal(|ui| {
                let preview = if view.preview {
                    "Cacher l'aperçu"
                } else {
                    "Montrer l'aperçu"
                };
                if ui.button(preview).clicked() {
                    action = Some(TemplateAction::Preview(!view.preview));
                }
                let run = if view.settings.running {
                    "Arrêter"
                } else {
                    "Lancer"
                };
                if ui.button(run).clicked() {
                    action = Some(TemplateAction::Run(!view.settings.running));
                }
            });
        }
        // La place du chantier à gauche, son avancement à droite.
        ui.columns(2, |columns| {
            if let Some(moved) = self.site_controls(&mut columns[0], &view) {
                action = Some(moved);
            }
            if view.template.is_some() {
                self.progress(&mut columns[1], &view);
            }
        });
        if let Some(action) = action {
            self.template_gesture(action);
        }
    }

    /// Les décalages et le quart de tour.
    fn site_controls(&mut self, ui: &mut egui::Ui, view: &BuilderView) -> Option<TemplateAction> {
        let mut action = None;
        for (axis, name) in AXES.iter().enumerate() {
            ui.horizontal(|ui| {
                for (sign, by) in [(" − ", -1), (" + ", 1)] {
                    if ui.button(sign).clicked() {
                        action = Some(TemplateAction::Shift {
                            axis: axis as u8,
                            by,
                        });
                    }
                }
                ui.label(format!("{name} {:+}", view.settings.offset[axis]));
            });
        }
        ui.horizontal(|ui| {
            if ui.button("Tourner").clicked() {
                action = Some(TemplateAction::Turn);
            }
            ui.label(format!("{}°", u32::from(view.settings.turns) * 90));
        });
        action
    }

    /// Les blocs posés, sautés, et les matériaux qui manquent.
    fn progress(&mut self, ui: &mut egui::Ui, view: &BuilderView) {
        let report = &view.report;
        ui.strong(format!("Posés : {} sur {}", report.placed, report.total));
        if report.occupied > 0 {
            ui.label(
                egui::RichText::new(format!("Places prises, sautées : {}", report.occupied))
                    .color(skin::GOLD),
            );
        }
        if report.total > 0 && report.placed + report.occupied == report.total {
            ui.label("Le chantier est terminé.");
            return;
        }
        if report.missing.is_empty() {
            ui.label("Rien ne manque.");
            return;
        }
        ui.label(egui::RichText::new("Il manque :").color(skin::RED));
        let height = (ui.ctx().content_rect().height() * 0.15).max(60.0);
        egui::ScrollArea::vertical()
            .id_salt("builder_missing")
            .max_height(height)
            .show(ui, |ui| {
                for material in &report.missing {
                    ui.label(format!(
                        "{} × {}",
                        material.count,
                        self.material_label(material)
                    ));
                }
            });
    }

    /// La table à dessin : nommer, dupliquer ou effacer le gabarit tenu.
    pub(crate) fn drawing_table_panel(&mut self, ui: &mut egui::Ui) {
        let Some(ScreenView::Table(TableView { held, blanks })) = self.shown_screen().cloned()
        else {
            ui.label("...");
            return;
        };
        let Some(card) = held else {
            ui.label(
                "Mets un gabarit rempli dans la case choisie de la barre (en main) pour le \
                 travailler.",
            );
            return;
        };
        ui.strong(template_title(&card));
        ui.label(template_size(&card));
        // La saisie repart du gabarit montré dès qu'il change.
        let mut field = match self.client.ui.template_name.take() {
            Some((shown, text)) if shown == card => text,
            _ => card.name.clone(),
        };
        let mut action = crate::logistics::named_field(ui, "Nom", &mut field, "Noter")
            .map(TemplateAction::Rename);
        self.client.ui.template_name = Some((card, field));
        ui.horizontal(|ui| {
            let label = format!("Dupliquer ({blanks} vierge(s))");
            if ui
                .add_enabled(blanks > 0, egui::Button::new(label))
                .clicked()
            {
                action = Some(TemplateAction::Duplicate);
            }
            if ui.button("Effacer").clicked() {
                action = Some(TemplateAction::Erase);
            }
        });
        ui.label("Une copie prend un gabarit vierge ; effacer rend celui-ci vierge.");
        if let Some(action) = action {
            self.template_gesture(action);
        }
    }
}
