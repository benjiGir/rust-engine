//! Les gabarits vus du joueur : désigner les deux coins, ranger un gabarit dans un bâtisseur,
//! les écrans du bâtisseur et de la table à dessin.

use engine_voxel::{
    BUILDER, CaptureError, DRAWING_TABLE, GridPos, TEMPLATE_SIDE, Template, clean_address,
};
use glam::IVec3;
use serde::{Deserialize, Serialize};

use super::{
    BuilderSettings, Builders, Design, MAX_OFFSET, NAME_MAX, Report, TemplateCard, card_of,
    design_of, seal,
};
use crate::player::inventory::ItemStack;
use crate::player::item_data;
use crate::server::VoxelServer;
use crate::server::screens::Screen;

/// Un geste dans l'écran d'un bâtisseur ou d'une table à dessin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TemplateAction {
    /// Bâtisseur : un quart de tour de plus.
    Turn,
    /// Bâtisseur : décaler la construction (0 : vers l'avant, 1 : en hauteur, 2 : à droite).
    Shift {
        axis: u8,
        by: i8,
    },
    Run(bool),
    Preview(bool),
    /// Table : le nom du gabarit tenu.
    Rename(String),
    /// Table : copier le gabarit tenu sur un gabarit vierge de l'inventaire.
    Duplicate,
    /// Table : rendre le gabarit tenu vierge.
    Erase,
}

/// Ce que montre l'écran d'un bâtisseur, à côté de sa case.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct BuilderView {
    pub template: Option<TemplateCard>,
    pub settings: BuilderSettings,
    pub preview: bool,
    pub report: Report,
    /// La rotation qui l'entraîne, en tours par minute.
    pub speed: f32,
}

/// Ce que montre une table à dessin.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TableView {
    /// Le gabarit tenu en main.
    pub held: Option<TemplateCard>,
    /// Les gabarits vierges de l'inventaire.
    pub blanks: u32,
}

/// Le résumé des blocs laissés de côté : « 3 blocs non copiés (Eau, Blé) ».
fn left_out(skipped: &std::collections::BTreeMap<String, u32>) -> String {
    let count: u32 = skipped.values().sum();
    if count == 0 {
        return String::new();
    }
    let names: Vec<&str> = skipped.keys().take(3).map(String::as_str).collect();
    let more = if skipped.len() > 3 { ", …" } else { "" };
    format!(" ; {count} non copié(s) : {}{more}", names.join(", "))
}

impl VoxelServer {
    /// La pile tenue, si c'est un gabarit.
    fn held_template(&self) -> Option<ItemStack> {
        let held = self.players.me().inventory.selected_stack()?;
        self.content.items.get(held.item).template.then_some(held)
    }

    /// Un clic droit sur un bâtisseur ou une table à dessin. Un gabarit rempli tenu en main se
    /// range dans un bâtisseur vide ; sinon l'écran s'ouvre.
    pub fn use_template_block(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let pos = hit.block_pos;
        let block = self.streamer().world().block(pos);
        match self.registry.def(block).behavior.as_deref() {
            Some(BUILDER) => {
                self.punch();
                if !self.load_builder(pos) {
                    let report = self.report(pos);
                    self.ecs
                        .resource_mut::<Builders>()
                        .reports
                        .insert(pos.to_array(), report);
                    self.open_screen(Screen::Builder(pos));
                }
                true
            }
            Some(DRAWING_TABLE) => {
                self.punch();
                self.open_screen(Screen::DrawingTable(pos));
                true
            }
            _ => false,
        }
    }

    /// Range le gabarit rempli tenu dans le bâtisseur vide `pos`.
    fn load_builder(&mut self, pos: IVec3) -> bool {
        let Some(held) = self.held_template() else {
            return false;
        };
        if card_of(held.damage).is_none() || self.builder_slot(pos).is_some() {
            return false;
        }
        let stack = engine_voxel::ItemStack {
            item: self.content.items.get(held.item).key.clone(),
            count: 1,
            damage: held.damage,
        };
        let stored = self
            .streamer_mut()
            .block_entity_mut(pos)
            .and_then(|e| e.caps.as_mut()?.inventory.as_mut())
            .and_then(|i| i.slots.first_mut())
            .map(|slot| *slot = Some(stack))
            .is_some();
        if stored {
            let slot = self.players.me().inventory.selected;
            self.players.me_mut().inventory.slots[slot] = None;
            self.mods.machines.wake(GridPos::world(pos));
            self.sound("core:place_hard");
            self.toast("Gabarit rangé dans le bâtisseur");
        }
        stored
    }

    /// Un gabarit vierge en main sur un bloc : un coin, puis l'autre.
    pub fn use_template(&mut self, sneaking: bool) -> bool {
        let Some(held) = self.held_template() else {
            return false;
        };
        let player = self.players.current_id();
        if sneaking {
            let forgotten = self
                .ecs
                .resource_mut::<Builders>()
                .corners
                .remove(&player)
                .is_some();
            if forgotten {
                self.toast("Coin oublié");
            }
            return forgotten;
        }
        // Un gabarit rempli ne se remplace pas par mégarde : on l'efface à la table.
        if card_of(held.damage).is_some() {
            return false;
        }
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let pos = hit.block_pos;
        self.punch();
        let first = self
            .ecs
            .resource::<Builders>()
            .corners
            .get(&player)
            .copied();
        let Some(first) = first else {
            self.ecs
                .resource_mut::<Builders>()
                .corners
                .insert(player, pos);
            self.toast(&format!(
                "Premier coin noté ({}, {}, {}) : clic droit sur le coin opposé",
                pos.x, pos.y, pos.z
            ));
            return true;
        };
        let captured = Template::capture(&self.streamer(), &self.content.items, first, pos);
        let captured = match captured {
            Ok(captured) => captured,
            Err(error) => {
                self.toast(&match error {
                    CaptureError::TooLarge => format!(
                        "Trop grand : {TEMPLATE_SIDE} blocs au plus par côté (accroupi pour recommencer)"
                    ),
                    CaptureError::Empty => "Rien à copier entre ces deux coins".to_string(),
                    CaptureError::NotLoaded => "Cette zone n'est pas chargée".to_string(),
                });
                return true;
            }
        };
        let size = captured.template.extent();
        let blocks = captured.template.pieces();
        let design = Design {
            name: String::new(),
            template: captured.template,
        };
        let Some(damage) = seal(design) else {
            return true;
        };
        let slot = self.players.me().inventory.selected;
        if let Some(stack) = &mut self.players.me_mut().inventory.slots[slot] {
            stack.damage = damage;
        }
        self.ecs.resource_mut::<Builders>().corners.remove(&player);
        self.sound("core:place_soft");
        self.toast(&format!(
            "Gabarit : {blocks} blocs ({} × {} × {}){}",
            size.x,
            size.y,
            size.z,
            left_out(&captured.skipped)
        ));
        true
    }

    /// Les bâtisseurs dont un joueur a l'écran ouvert.
    pub(crate) fn watched_builders(&self) -> Vec<IVec3> {
        let mut watched: Vec<IVec3> = self
            .players
            .iter()
            .filter_map(|p| match p.screen {
                Some(Screen::Builder(pos)) => Some(pos),
                _ => None,
            })
            .collect();
        watched.sort_by_key(IVec3::to_array);
        watched.dedup();
        watched
    }

    pub fn builder_view(&self, pos: IVec3) -> Option<BuilderView> {
        if !self.is_builder(pos) {
            return None;
        }
        let builders = self.ecs.get_resource::<Builders>()?;
        let speed = self
            .streamer()
            .block_entity(pos)
            .and_then(|e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
            .unwrap_or(0.0);
        Some(BuilderView {
            template: self.builder_slot(pos).and_then(|s| card_of(s.damage)),
            settings: self.builder_settings(pos),
            preview: builders.previewed.contains(&pos.to_array()),
            report: builders
                .reports
                .get(&pos.to_array())
                .cloned()
                .unwrap_or_default(),
            speed,
        })
    }

    pub fn table_view(&self) -> TableView {
        let inventory = &self.players.me().inventory;
        let blanks = inventory
            .slots
            .iter()
            .flatten()
            .filter(|s| self.content.items.get(s.item).template && card_of(s.damage).is_none())
            .count() as u32;
        TableView {
            held: self.held_template().and_then(|s| card_of(s.damage)),
            blanks,
        }
    }

    /// Applique un geste des écrans des gabarits, si l'écran qu'il vise est ouvert.
    pub fn template_action(&mut self, action: TemplateAction) {
        match (action, self.players.me().screen) {
            (TemplateAction::Rename(name), Some(Screen::DrawingTable(_))) => {
                self.rename_template(&name);
            }
            (TemplateAction::Duplicate, Some(Screen::DrawingTable(_))) => self.duplicate_template(),
            (TemplateAction::Erase, Some(Screen::DrawingTable(_))) => self.erase_template(),
            (action, Some(Screen::Builder(pos))) if self.is_builder(pos) => {
                self.builder_action(pos, action);
            }
            (action, screen) => {
                log::warn!("geste de gabarit refusé : {action:?} (écran ouvert : {screen:?})");
            }
        }
    }

    fn builder_action(&mut self, pos: IVec3, action: TemplateAction) {
        let mut settings = self.builder_settings(pos);
        match action {
            TemplateAction::Turn => settings.turns = (settings.turns + 1) % 4,
            TemplateAction::Shift { axis, by } => {
                let Some(offset) = settings.offset.get_mut(usize::from(axis)) else {
                    return;
                };
                *offset = offset.saturating_add(by).clamp(-MAX_OFFSET, MAX_OFFSET);
            }
            TemplateAction::Run(running) => {
                if running && self.builder_slot(pos).is_none() {
                    self.toast("Pose d'abord un gabarit dans sa case");
                    return;
                }
                settings.running = running;
            }
            TemplateAction::Preview(shown) => {
                let mut builders = self.ecs.resource_mut::<Builders>();
                if shown {
                    builders.previewed.insert(pos.to_array());
                } else {
                    builders.previewed.remove(&pos.to_array());
                }
            }
            TemplateAction::Rename(_) | TemplateAction::Duplicate | TemplateAction::Erase => return,
        }
        // Déplacer un chantier en route l'arrête : on relance après avoir vérifié l'aperçu.
        if matches!(action, TemplateAction::Turn | TemplateAction::Shift { .. }) {
            settings.running = false;
        }
        self.store_settings(pos, settings);
        self.mods.machines.wake(GridPos::world(pos));
        let report = self.report(pos);
        self.ecs
            .resource_mut::<Builders>()
            .reports
            .insert(pos.to_array(), report);
    }

    fn rename_template(&mut self, name: &str) {
        let Some(held) = self.held_template().filter(|s| card_of(s.damage).is_some()) else {
            return;
        };
        let name: String = clean_address(name).chars().take(NAME_MAX).collect();
        item_data::write(|s| {
            if let Some(design) = s
                .edit(item_data::number(held.damage), false)
                .and_then(|sheet| sheet.design.as_mut())
            {
                design.name = name;
            }
        });
    }

    fn duplicate_template(&mut self) {
        let Some(design) = self.held_template().and_then(|s| design_of(s.damage)) else {
            self.toast("Prends en main le gabarit à copier");
            return;
        };
        let blank = self.players.me().inventory.slots.iter().position(|slot| {
            slot.is_some_and(|s| {
                self.content.items.get(s.item).template && card_of(s.damage).is_none()
            })
        });
        let Some(blank) = blank else {
            self.toast("Il faut un gabarit vierge dans l'inventaire");
            return;
        };
        let Some(damage) = seal(design) else {
            return;
        };
        if let Some(stack) = &mut self.players.me_mut().inventory.slots[blank] {
            stack.damage = damage;
        }
        self.sound("core:place_soft");
        self.toast("Gabarit copié");
    }

    fn erase_template(&mut self) {
        let Some(held) = self.held_template().filter(|s| card_of(s.damage).is_some()) else {
            return;
        };
        let slot = self.players.me().inventory.selected;
        if let Some(stack) = &mut self.players.me_mut().inventory.slots[slot] {
            stack.damage = 0;
        }
        item_data::write(|s| s.remove(item_data::number(held.damage)));
        // Le numéro pourra servir à un autre gabarit.
        self.ecs.resource_mut::<Builders>().plans.clear();
        self.toast("Gabarit effacé");
    }
}
