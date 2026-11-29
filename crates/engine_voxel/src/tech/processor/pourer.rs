//! Le **verseur** : une machine sur support (`on_carrier`) qui a un réservoir d'entrée. Elle verse
//! son fluide sur la pile qu'elle surplombe : un seau vide en ressort plein, et les recettes d'un
//! objet et d'un fluide (`fluid_inputs`) transforment les autres.
//!
//! Un versement prend autant d'objets que le réservoir et la taille d'une pile du produit le
//! permettent. S'il en reste sur le support, les produits vont dans la case de sortie de la
//! machine (un tuyau ou une trémie les y prend) ; sinon ils remplacent la pile.

use super::Processor;
use super::carrier::{self, IDLE, Workers};
use super::{complete_progress, read_progress, write_progress};
use crate::blocks::machine_use::BUCKET;
use crate::chunk::BlockEntity;
use crate::fluids::sim::FULL;
use crate::grid::GridPos;
use crate::items::ItemId;
use crate::tech::capabilities::ItemStack;
use crate::tech::crafting::MachineRecipe;
use crate::tech::machines::MachineContext;

/// Les millibuckets d'un seau, et les ticks pour l'emplir.
const BUCKET_AMOUNT: u32 = 1000;
const BUCKET_TICKS: u32 = 20;

/// Ce qu'un versement fait d'un objet.
struct Pour {
    /// Les millibuckets par objet.
    amount: u32,
    output: ItemId,
    /// Le `damage` de ce qui sort (un seau plein garde sa quantité).
    damage: u32,
    ticks: u32,
}

/// La recette se verse-t-elle : un objet et un fluide donnent un objet ?
fn pours(recipe: &MachineRecipe) -> bool {
    recipe.heat == 0
        && recipe.stage.is_none()
        && recipe.extras.is_empty()
        && recipe.fluid_outputs.is_empty()
        && recipe.fluid_inputs.len() == 1
        && matches!(recipe.inputs[..], [(_, 1)])
        && matches!(recipe.outputs[..], [(_, 1)])
}

impl Workers {
    /// Le versement du fluide `fluid` sur cette pile.
    fn pour(&self, kind: &str, stack: &ItemStack, fluid: &str) -> Option<Pour> {
        if stack.item == BUCKET && stack.damage == 0 {
            return Some(Pour {
                amount: BUCKET_AMOUNT,
                output: self.items.id(&format!("{fluid}_bucket"))?,
                damage: FULL as u32,
                ticks: BUCKET_TICKS,
            });
        }
        self.on_load(kind, stack)
            .filter(|r| pours(r))
            .find(|r| r.fluid_inputs[0].0 == fluid)
            .map(|r| Pour {
                amount: r.fluid_inputs[0].1,
                output: r.outputs[0].0,
                damage: 0,
                ticks: r.ticks,
            })
    }

    /// Le support doit-il retenir cette pile sous un verseur dont le réservoir contient `fluid` ?
    /// Vide, il attend pour tout ce qui se verse.
    pub(super) fn pourable(&self, kind: &str, stack: &ItemStack, fluid: Option<&str>) -> bool {
        match fluid {
            Some(fluid) => self.pour(kind, stack, fluid).is_some(),
            None => {
                (stack.item == BUCKET && stack.damage == 0) || self.on_load(kind, stack).any(pours)
            }
        }
    }
}

/// La pile du support perd `count` objets.
fn take_from_support(entity: &mut BlockEntity, count: u32) {
    if let Some(Some(stack)) = entity
        .caps
        .as_deref_mut()
        .and_then(|c| c.inventory.as_mut())
        .and_then(|i| i.slots.first_mut())
    {
        stack.count = stack.count.saturating_sub(count);
    }
}

impl Processor {
    /// La case de sortie qui peut recevoir ces objets.
    fn pour_slot(
        &self,
        entity: &BlockEntity,
        item: &str,
        damage: u32,
        count: u32,
        limit: u32,
    ) -> Option<usize> {
        let slots = &entity.caps.as_ref()?.inventory.as_ref()?.slots;
        (self.def.inputs..self.def.slots()).find(|&i| match slots.get(i) {
            Some(Some(s)) => s.item == item && s.damage == damage && s.count + count <= limit,
            Some(None) => count <= limit,
            None => false,
        })
    }

    /// Un tick de versement sur la pile `stack` du support ; `None` : rien à verser.
    pub(super) fn pour_below(
        &self,
        ctx: &mut MachineContext,
        at: GridPos,
        below: GridPos,
        (kind, rate): (&str, f32),
        stack: &ItemStack,
    ) -> Option<u32> {
        let tank = self.def.input_tank()?;
        let (fluid, held) = ctx
            .grids
            .read(at, |e| {
                let tank = e.caps.as_ref()?.tanks.get(tank)?;
                Some((tank.fluid.clone()?, tank.amount))
            })
            .flatten()?;
        let workers = &self.workers;
        let pour = workers.pour(kind, stack, &fluid)?;
        let made = workers.items.get(pour.output);
        let (key, limit) = (made.key.clone(), made.max_stack.max(1));
        let count = stack.count.min(held / pour.amount.max(1)).min(limit);
        if count == 0 {
            return None;
        }
        let aside = if count < stack.count {
            Some(
                ctx.grids
                    .read(at, |e| self.pour_slot(e, &key, pour.damage, count, limit))
                    .flatten()?,
            )
        } else {
            None
        };
        if !carrier::settled(workers, ctx, below) {
            ctx.reschedule(below, 1);
            return Some(IDLE);
        }
        let total = (pour.ticks.max(1) * count) as f32;
        let (done, before) = ctx.grids.read(at, read_progress).unwrap_or_default();
        let done = if before == total { done } else { 0.0 } + rate;
        if done < total {
            ctx.grids.write(at, |e| write_progress(e, done, total));
            return Some(1);
        }
        ctx.grids.write(at, |e| {
            complete_progress(e);
            let Some(caps) = e.caps.as_deref_mut() else {
                return;
            };
            if let Some(tank) = caps.tanks.get_mut(tank) {
                tank.amount = tank.amount.saturating_sub(pour.amount * count);
                if tank.amount == 0 {
                    tank.fluid = None;
                }
            }
            if let Some(index) = aside
                && let Some(slot) = caps.inventory.as_mut().and_then(|i| i.slots.get_mut(index))
            {
                let have = slot.as_ref().map_or(0, |s| s.count);
                *slot = Some(ItemStack {
                    item: key.clone(),
                    count: have + count,
                    damage: pour.damage,
                });
            }
        });
        if aside.is_some() {
            ctx.grids.write(below, |e| take_from_support(e, count));
        } else {
            carrier::replace_load(workers, ctx, below, (key, pour.damage));
        }
        Some(IDLE)
    }
}
