//! Les machines à données qui travaillent sur la pile d'un **support** posé sous elles : une
//! courroie ou un établi de pose (`processor: (recipes: "press", on_carrier: true)`).
//!
//! La machine est posée juste au-dessus du support, ou à deux cases avec le vide entre eux.
//! Elle ne prend rien : la pile reste sur le support et s'y transforme sur place, en un
//! temps proportionnel à son nombre. Une courroie arrête au milieu une pile que la machine du
//! dessus sait travailler, tant que celle-ci tourne ; les autres passent. Seules les recettes
//! d'un objet pour un objet, sans fluide, chaleur ni hasard, se font ainsi.

use std::collections::HashMap;
use std::sync::Arc;

use glam::IVec3;

use super::{Processor, read_progress, write_progress};
use crate::block::BlockId;
use crate::grid::GridPos;
use crate::items::ItemRegistry;
use crate::registry::BlockRegistry;
use crate::tech::belt::{belt_load, belt_motion};
use crate::tech::capabilities::ItemStack;
use crate::tech::crafting::{MachineRecipe, MachineRecipes};
use crate::tech::machines::MachineContext;

/// Les ticks entre deux regards sur un support vide, ou chargé d'autre chose.
const IDLE: u32 = 8;
/// La hauteur d'une machine au-dessus de son support : collée, ou avec une case d'air entre eux.
const HEIGHTS: [i32; 2] = [1, 2];

/// Rien ne sépare-t-il un support en `at` d'une machine à `height` cases au-dessus ?
fn clear(ctx: &MachineContext, at: GridPos, height: i32) -> bool {
    (1..height).all(|y| ctx.block(at.offset(IVec3::Y * y)) == BlockId::AIR)
}

/// La recette peut-elle se faire sur un support ?
fn fits(recipe: &MachineRecipe) -> bool {
    !recipe.needs_processor()
        && matches!(recipe.inputs[..], [(_, 1)])
        && matches!(recipe.outputs[..], [(_, 1)])
}

/// Les machines qui travaillent sur un support, et ce qu'elles savent y faire.
pub(crate) struct Workers {
    /// Chaque bloc `on_carrier`, avec son type de recette.
    kinds: HashMap<BlockId, String>,
    items: Arc<ItemRegistry>,
    recipes: Arc<MachineRecipes>,
}

impl Workers {
    pub(crate) fn new(
        blocks: &BlockRegistry,
        items: Arc<ItemRegistry>,
        recipes: Arc<MachineRecipes>,
    ) -> Self {
        let kinds = blocks
            .iter()
            .filter_map(|(id, def)| {
                let processor = def.processor.as_ref().filter(|p| p.on_carrier)?;
                Some((id, processor.recipes.clone()?))
            })
            .collect();
        Self {
            kinds,
            items,
            recipes,
        }
    }

    /// La recette de ce type qui transforme cette pile sur un support.
    fn recipe(&self, kind: &str, stack: &ItemStack) -> Option<&MachineRecipe> {
        // Un objet usé ne sert d'ingrédient à rien.
        let item = self.items.id(&stack.item).filter(|_| stack.damage == 0)?;
        self.recipes
            .recipes(kind)
            .iter()
            .find(|r| fits(r) && r.inputs[0].0.matches(item))
    }

    /// La machine au-dessus du support `at` qui tourne et sait travailler sa pile.
    pub(crate) fn wanting(&self, ctx: &MachineContext, at: GridPos) -> Option<GridPos> {
        HEIGHTS.into_iter().find_map(|height| {
            let above = at.offset(IVec3::Y * height);
            let kind = self.kinds.get(&ctx.block(above))?;
            let wants = clear(ctx, at, height)
                && speed(ctx, above) != 0.0
                && ctx.grids.read(at, |e| {
                    belt_load(e).is_some_and(|s| self.recipe(kind, s).is_some())
                }) == Some(true);
            wants.then_some(above)
        })
    }
}

fn speed(ctx: &MachineContext, at: GridPos) -> f32 {
    ctx.grids
        .read(at, |e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
        .flatten()
        .unwrap_or(0.0)
}

impl Processor {
    /// Le support sous la machine, si elle sait y travailler.
    pub(super) fn support(&self, ctx: &MachineContext, at: GridPos) -> Option<GridPos> {
        if !self.def.on_carrier {
            return None;
        }
        HEIGHTS.into_iter().find_map(|height| {
            let below = at.offset(IVec3::NEG_Y * height);
            let carrier = self.blocks.def(ctx.block(below)).is_carrier();
            (carrier && clear(ctx, below, height)).then_some(below)
        })
    }

    /// Un tick de travail sur le support ; rend dans combien de ticks revenir (`None` : sans
    /// rotation, la machine dort).
    pub(super) fn work_below(
        &self,
        ctx: &mut MachineContext,
        at: GridPos,
        below: GridPos,
    ) -> Option<u32> {
        let belt = self.blocks.def(ctx.block(below)).belt.is_some();
        let (stack, motion) = ctx
            .grids
            .read(below, |e| (belt_load(e).cloned(), belt_motion(e)))
            .unwrap_or_default();
        let drive = self.drive(ctx, at).filter(|d| d.rate > 0.0);
        let Some(drive) = drive else {
            ctx.grids.write(at, |e| write_progress(e, 0.0, 0.0));
            // La courroie n'a plus à retenir sa pile.
            if belt && stack.is_some() {
                ctx.reschedule(below, 1);
            }
            return None;
        };
        let job = stack.and_then(|s| Some((self.workers.recipe(drive.recipes, &s)?, s)));
        let Some((recipe, stack)) = job else {
            ctx.grids.write(at, |e| write_progress(e, 0.0, 0.0));
            return Some(IDLE);
        };
        // Sur une courroie, la pile ne se travaille qu'arrêtée au milieu.
        let settled = !belt || motion.is_some_and(|m| m.centered());
        if !settled {
            ctx.reschedule(below, 1);
            return Some(IDLE);
        }
        let total = (recipe.ticks * stack.count) as f32;
        let (done, before) = ctx.grids.read(at, read_progress).unwrap_or_default();
        let done = if before == total { done } else { 0.0 } + drive.rate;
        if done < total {
            ctx.grids.write(at, |e| write_progress(e, done, total));
            return Some(1);
        }
        ctx.grids.write(at, |e| write_progress(e, 0.0, 0.0));
        let made = self.workers.items.get(recipe.outputs[0].0).key.clone();
        ctx.grids.write(below, |e| {
            if let Some(Some(slot)) = e
                .caps
                .as_mut()
                .and_then(|c| c.inventory.as_mut())
                .and_then(|i| i.slots.first_mut())
            {
                slot.item = made;
            }
        });
        if belt {
            ctx.reschedule(below, 1);
        }
        Some(IDLE)
    }
}
