//! Ranger et prendre des objets dans un bloc, hors de tout réseau : les trémies et les goulottes
//! suivent ainsi les mêmes règles que les tubes (ports, recettes, combustibles, coffres à paliers).

use glam::IVec3;

use super::{ItemTables, Networks, item_port, put_at, room_at};
use crate::grid::BlockAccess;
use crate::tech::capabilities::ItemStack;

impl Networks {
    fn tables(&self) -> ItemTables<'_> {
        ItemTables {
            ports: &self.ports,
            layouts: &self.layouts,
            controllers: &self.controllers,
        }
    }

    /// Range au plus toute cette pile dans le bloc en `pos` ; renvoie le nombre d'objets pris.
    pub(crate) fn insert_item(
        &self,
        grid: &mut (impl BlockAccess + ?Sized),
        pos: IVec3,
        stack: &ItemStack,
    ) -> u32 {
        let rules = self.rules.as_ref();
        let Some(port) = item_port(&*grid, pos, self.tables()) else {
            return 0;
        };
        if port.take.is_empty() || !port.welcomes(&stack.item, rules, self.fuels.as_deref()) {
            return 0;
        }
        let room = room_at(&*grid, &port, rules, stack, stack.count);
        if room > 0 {
            put_at(grid, &port, rules, stack, room);
        }
        room
    }

    /// Combien d'objets de cette pile le bloc en `pos` prendrait, sans rien ranger.
    pub(crate) fn room_for(
        &self,
        grid: &(impl BlockAccess + ?Sized),
        pos: IVec3,
        stack: &ItemStack,
    ) -> u32 {
        let rules = self.rules.as_ref();
        item_port(grid, pos, self.tables())
            .filter(|port| {
                !port.take.is_empty() && port.welcomes(&stack.item, rules, self.fuels.as_deref())
            })
            .map_or(0, |port| room_at(grid, &port, rules, stack, stack.count))
    }

    /// Les piles que le bloc en `pos` donne, avec leur case.
    pub(crate) fn offered(
        &self,
        grid: &(impl BlockAccess + ?Sized),
        pos: IVec3,
    ) -> Vec<(usize, ItemStack)> {
        let Some(port) = item_port(grid, pos, self.tables()) else {
            return Vec::new();
        };
        let Some(inventory) = grid
            .block_entity(pos)
            .and_then(|b| b.caps.as_deref())
            .and_then(|c| c.inventory.as_ref())
        else {
            return Vec::new();
        };
        port.give
            .iter()
            .filter_map(|&i| Some((i, inventory.slots.get(i)?.clone()?)))
            .collect()
    }

    /// Prend au plus `max` objets d'une des piles que le bloc en `pos` donne, la première que
    /// `wanted` accepte.
    pub(crate) fn extract_item(
        &self,
        grid: &mut (impl BlockAccess + ?Sized),
        pos: IVec3,
        max: u32,
        wanted: impl Fn(&str) -> bool,
    ) -> Option<ItemStack> {
        let port = item_port(&*grid, pos, self.tables())?;
        // Lire d'abord : un accès en écriture ferait sauvegarder et renvoyer le chunk.
        let slot = {
            let slots = &grid
                .block_entity(pos)?
                .caps
                .as_ref()?
                .inventory
                .as_ref()?
                .slots;
            port.give.iter().copied().find(|&i| {
                slots
                    .get(i)
                    .and_then(Option::as_ref)
                    .is_some_and(|s| wanted(&s.item))
            })?
        };
        take_slot(grid, pos, slot, max)
    }
}

/// Prend au plus `max` objets de la case `slot` du bloc en `pos`.
pub(crate) fn take_slot(
    grid: &mut (impl BlockAccess + ?Sized),
    pos: IVec3,
    slot: usize,
    max: u32,
) -> Option<ItemStack> {
    let inventory = grid
        .block_entity_mut(pos)?
        .caps
        .as_mut()?
        .inventory
        .as_mut()?;
    let held = inventory.slots.get_mut(slot)?;
    let stack = held.as_mut()?;
    let count = stack.count.min(max);
    let taken = ItemStack {
        count,
        ..stack.clone()
    };
    stack.count -= count;
    if stack.count == 0 {
        *held = None;
    }
    (count > 0).then_some(taken)
}
