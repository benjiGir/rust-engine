//! Le ciseau côté fenêtre : son écran, le clic gauche et la ligne de la fiche de visée. (La
//! simulation est dans `voxel_sim::chisel`.)
//!
//! L'écran : une case d'entrée (la première de la grille d'artisanat, rendue à la fermeture comme à
//! l'établi de taille) et la grille des variantes de sa famille. Case vide, il montre la famille du
//! bloc visé à l'ouverture ; les autres familles se choisissent dans la liste déroulante.

use engine_render::egui;
use engine_voxel::{ChiselMode, RayHit};

use crate::VoxelGame;
use crate::ui::info::Card;
use voxel_sim::net::protocol::{ClientMsg, ScreenAction};
use voxel_sim::player::inventory::{ItemStack, Slot};
use voxel_sim::server::screen_actions::ScreenView;
use voxel_sim::shaping;

impl VoxelGame {
    /// Le joueur tient-il un ciseau ?
    fn holds_chisel(&self) -> bool {
        self.client
            .view
            .me
            .inventory
            .selected_stack()
            .is_some_and(|s| self.client.content.items.get(s.item).chisel.is_some())
    }

    /// Le clic gauche doit-il tailler : un ciseau en main, un bloc d'une famille visé, et aucune
    /// créature ni wagon devant.
    pub(crate) fn chisel_target(&self) -> bool {
        self.holds_chisel()
            && self.window_entity().is_none()
            && self.client.target.is_some_and(|hit| {
                let block = self.view_world().block(hit.block_pos);
                self.client.content.chisel.group_of(block).is_some()
            })
    }

    /// La ligne de la fiche de visée quand on tient un ciseau.
    pub(crate) fn describe_chisel(&self, card: &mut Card, hit: &RayHit) {
        if !self.holds_chisel() {
            return;
        }
        let block = self.view_world().block(hit.block_pos);
        if let Some(group) = self.client.content.chisel.group_of(block) {
            card.lines.insert(
                0,
                (
                    format!(
                        "Ciseau : {} variantes ({})",
                        group.blocks.len(),
                        group.name.to_lowercase()
                    ),
                    crate::ui::skin::TEXT,
                ),
            );
        }
    }

    /// La famille de ce que contient la case d'entrée (un bloc, ou des pièces taillées), et la
    /// matière en question.
    fn chisel_input(&self) -> Option<Result<(String, String), String>> {
        let stack = self.client.view.me.inventory.craft[0]?;
        let def = self.client.content.items.get(stack.item);
        let block = if shaping::materials::kind_of(def).is_some() {
            shaping::materials::key_of(stack.damage)
                .and_then(|material| self.client.registry.id(&material))
        } else {
            def.block
        };
        Some(
            block
                .and_then(|block| {
                    let group = self.client.content.chisel.group_of(block)?;
                    Some((
                        group.id.clone(),
                        self.client.registry.def(block).key.clone(),
                    ))
                })
                .ok_or_else(|| def.name.clone()),
        )
    }

    /// L'écran du ciseau.
    pub(crate) fn chisel_panel(&mut self, ui: &mut egui::Ui) {
        let Some(ScreenView::Chisel {
            mode,
            chosen,
            shown,
        }) = self.shown_screen().cloned()
        else {
            return;
        };
        ui.label("Clic : choisir le modèle et tailler la pile posée.");
        ui.add_space(4.0);
        let input = self.chisel_input();
        let families = self.client.content.chisel.clone();
        // La famille montrée : celle de la case, sinon celle que le joueur a choisie dans la
        // liste, sinon celle du bloc visé à l'ouverture.
        let family = match &input {
            Some(Ok((group, _))) => Some(group.clone()),
            Some(Err(_)) => None,
            None => self.client.ui.chisel_family.clone().or(shown),
        };
        let current = match &input {
            Some(Ok((_, block))) => Some(block.clone()),
            _ => None,
        };
        let group = family.as_deref().and_then(|id| families.get(id));
        ui.horizontal(|ui| {
            self.slot_widget(ui, Slot::Craft(0), false);
            ui.vertical(|ui| {
                match (&input, group) {
                    (Some(Err(name)), _) => {
                        ui.strong(name);
                        ui.label(
                            egui::RichText::new("Le ciseau ne sait rien en faire.")
                                .color(crate::ui::skin::RED),
                        );
                        return;
                    }
                    // Case occupée : sa famille s'impose.
                    (Some(_), Some(group)) => {
                        ui.strong(&group.name);
                    }
                    // Case vide : la famille se choisit dans la liste.
                    _ => {
                        let title = group.map_or("Choisir une famille", |g| g.name.as_str());
                        egui::ComboBox::from_id_salt("chisel_family")
                            .selected_text(title)
                            .height(260.0)
                            .show_ui(ui, |ui| {
                                for entry in families.iter() {
                                    let selected = family.as_deref() == Some(entry.id.as_str());
                                    if ui.selectable_label(selected, &entry.name).clicked() {
                                        self.client.ui.chisel_family = Some(entry.id.clone());
                                    }
                                }
                            });
                    }
                }
                let Some(group) = group else {
                    return;
                };
                let model = chosen
                    .iter()
                    .find(|(g, _)| *g == group.id)
                    .and_then(|(_, key)| self.client.registry.id(key));
                match model {
                    Some(model) => {
                        let name = self.client.registry.def(model).name.clone();
                        ui.horizontal_wrapped(|ui| {
                            ui.label(format!("Modèle : {name}"));
                            if ui.small_button("Oublier").clicked() {
                                self.send_now(ClientMsg::Screen(ScreenAction::ChiselForget(
                                    group.id.clone(),
                                )));
                            }
                        });
                    }
                    None => {
                        ui.label("Sans modèle : le clic gauche fait défiler.");
                    }
                }
            });
        });
        ui.add_space(6.0);
        if let Some(group) = group {
            let model = chosen.iter().find(|(g, _)| *g == group.id).map(|(_, k)| k);
            let mut clicked = None;
            ui.horizontal_wrapped(|ui| {
                for &block in &group.blocks {
                    let Some(item) = self.client.content.items.of_block(block) else {
                        continue;
                    };
                    let key = self.client.registry.def(block).key.clone();
                    let highlighted = model == Some(&key) || current.as_ref() == Some(&key);
                    let preview = ItemStack::new(item, 1);
                    if self.stack_widget(ui, Some(preview), highlighted).is_some() {
                        clicked = Some(key);
                    }
                }
            });
            if let Some(key) = clicked {
                self.send_now(ClientMsg::Screen(ScreenAction::ChiselPick(key)));
            }
        }
        ui.add_space(6.0);
        // Les cinq modes sur une ligne : des marges plus serrées qu'ailleurs.
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            ui.spacing_mut().button_padding.x = 4.0;
            ui.label("Mode :");
            for entry in ChiselMode::ALL {
                if ui.selectable_label(entry == mode, entry.name()).clicked() {
                    self.send_now(ClientMsg::Screen(ScreenAction::ChiselMode(entry)));
                }
            }
        });
    }
}
