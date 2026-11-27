//! L'**assembleur en grille** : ses neuf cases d'entrée forment une grille d'artisanat, et il
//! fabrique la recette que le motif dessine. Chaque case occupée garde au moins un objet, qui tient
//! le motif : il ne travaille que si toutes en ont deux. Les réseaux d'objets ne remplissent que
//! les cases déjà garnies, à parts égales.

use std::iter::once;

use super::{Processor, complete_progress, read_progress, write_progress};
use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::items::ItemId;
use crate::tech::capabilities::{Inventory, ItemStack};
use crate::tech::machines::MachineContext;

/// La durée d'une fabrication à la vitesse de référence, en ticks.
const CRAFT_TICKS: f32 = 60.0;
/// Les cases de la grille ; la sortie vient après elles.
const CELLS: usize = 9;

impl Processor {
    /// De combien de ticks de travail l'assembleur avance par tick de jeu.
    pub(super) fn rate_at(&self, ctx: &MachineContext, at: GridPos) -> f32 {
        let rpm = ctx
            .grids
            .read(at, |e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
            .flatten()
            .unwrap_or(0.0);
        rpm.abs() / self.def.speed
    }

    /// Ce que le motif fabrique maintenant, s'il reste de la place pour le ranger.
    fn pattern_result(&self, slots: &[Option<ItemStack>]) -> Option<(ItemId, u32)> {
        let held = self.usable(slots);
        // Une case qui tient un objet usé ou inconnu fausserait le motif : rien ne se fait.
        let complete =
            slots
                .iter()
                .take(CELLS)
                .zip(&held)
                .all(|(slot, usable)| match (slot, usable) {
                    (None, _) => true,
                    (Some(_), Some((_, count))) => *count >= 2,
                    (Some(_), None) => false,
                });
        if !complete {
            return None;
        }
        let cells: Vec<Option<ItemId>> = held.iter().map(|s| s.map(|s| s.0)).collect();
        if cells.len() != CELLS {
            return None;
        }
        let result = self.crafting.find(&cells, 3)?.result();
        self.stow(slots, once(result))?;
        Some(result)
    }

    /// Un tick de fabrication ; vrai si l'assembleur doit continuer au tick suivant.
    pub(super) fn assemble(&self, entity: &mut BlockEntity, rate: f32) -> bool {
        let result = entity
            .caps
            .as_ref()
            .and_then(|c| c.inventory.as_ref())
            .and_then(|i| self.pattern_result(&i.slots));
        let Some(result) = result else {
            write_progress(entity, 0.0, 0.0);
            return false;
        };
        if rate == 0.0 {
            return false;
        }
        let done = read_progress(entity).0 + rate;
        if done < CRAFT_TICKS {
            write_progress(entity, done, CRAFT_TICKS);
            return true;
        }
        complete_progress(entity);
        if let Some(inventory) = entity.caps.as_mut().and_then(|c| c.inventory.as_mut()) {
            self.take_pattern(inventory, result);
        }
        true
    }

    /// La fabrication est faite : un objet part de chaque case, le produit arrive.
    fn take_pattern(&self, inventory: &mut Inventory, result: (ItemId, u32)) {
        for stack in inventory.slots.iter_mut().take(CELLS).flatten() {
            stack.count = stack.count.saturating_sub(1);
        }
        for (index, item, count) in self
            .stow(&inventory.slots, once(result))
            .unwrap_or_default()
        {
            if let Some(slot) = inventory.slots.get_mut(index) {
                *slot = Some(ItemStack {
                    item: self.items.get(item).key.clone(),
                    count,
                    damage: 0,
                });
            }
        }
    }
}
