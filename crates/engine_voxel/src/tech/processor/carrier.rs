//! Les machines qui travaillent sur la pile d'un **support** (une courroie ou un établi de
//! pose) sans la prendre : les machines à données posées au-dessus
//! (`processor: (recipes: "press", on_carrier: true)`) et les souffleries (`blower.rs`).
//!
//! La machine est posée juste au-dessus du support, ou à deux cases avec le vide entre eux.
//! Elle ne prend rien : la pile reste sur le support et s'y transforme sur place, en un
//! temps proportionnel à son nombre. Une courroie arrête au milieu une pile que la machine du
//! dessus sait travailler, tant que celle-ci tourne ; les autres passent. Seules les recettes
//! d'un objet pour un objet, sans fluide, chaleur ni hasard, se font ainsi.
//!
//! Une recette à plusieurs ingrédients est un **assemblage** : le premier est sur le support, la
//! machine fournit les autres depuis ses cases d'entrée, un jeu par objet de la pile. La pile
//! attend sous la machine tant qu'il en manque.
//!
//! Les **étapes** d'un assemblage (`crafting/sequence.rs`) passent par les mêmes machines : la
//! pile en cours retient dans son `damage` le nombre d'étapes faites.
//!
//! Une machine à réservoir d'entrée est un **verseur** (`pourer.rs`) : elle seule y fait les
//! recettes à fluide.

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use glam::IVec3;

use super::blower::BlowerDef;
use super::coil;
use super::lore::LoreDef;
use super::lore::LoreWork;
use super::{Processor, complete_progress, read_progress, write_progress};
use crate::block::BlockId;
use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::items::{ItemId, ItemRegistry};
use crate::registry::BlockRegistry;
use crate::tech::belt::{belt_load, belt_motion};
use crate::tech::capabilities::ItemStack;
use crate::tech::crafting::sequence::Stage;
use crate::tech::crafting::{MachineRecipe, MachineRecipes, Smelting, take_ingredients};
use crate::tech::machines::MachineContext;

/// Les ticks entre deux regards sur un support vide, ou chargé d'autre chose.
pub(super) const IDLE: u32 = 8;
pub(super) const FLAT_SIDES: [IVec3; 4] = [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X];
/// La hauteur d'une machine au-dessus de son support : collée, ou avec une case d'air entre eux.
pub(super) const HEIGHTS: [i32; 2] = [1, 2];

/// Rien ne sépare-t-il un support en `at` d'une machine à `height` cases au-dessus ?
pub(super) fn clear(ctx: &MachineContext, at: GridPos, height: i32) -> bool {
    (1..height).all(|y| ctx.block(at.offset(IVec3::Y * y)) == BlockId::AIR)
}

/// La recette peut-elle se faire sur un support ?
fn fits(recipe: &MachineRecipe) -> bool {
    !recipe.needs_processor()
        && matches!(recipe.inputs[..], [(_, 1)])
        && matches!(recipe.outputs[..], [(_, 1)])
}

/// La recette est-elle un assemblage : un objet du support et des pièces de la machine ?
fn assembles(recipe: &MachineRecipe) -> bool {
    !recipe.needs_processor()
        && recipe.inputs.len() > 1
        && recipe.inputs[0].1 == 1
        && matches!(recipe.outputs[..], [(_, 1)])
}

/// Les machines qui travaillent sur un support, et ce qu'elles savent y faire.
pub(crate) struct Workers {
    /// Chaque bloc `on_carrier`, avec son type de recette et son réservoir d'entrée (le verseur).
    kinds: HashMap<BlockId, (String, bool)>,
    /// Chaque variante de soufflerie : son orientation et ses réglages.
    pub(super) blowers: HashMap<BlockId, (u8, Arc<BlowerDef>)>,
    /// Les bobines, qui rechargent les outils.
    pub(super) coils: HashSet<BlockId>,
    /// Les machines à inscrire (`lore: Inscribe`).
    pub(super) inscribers: HashMap<BlockId, LoreDef>,
    pub(super) blocks: Arc<BlockRegistry>,
    pub(super) items: Arc<ItemRegistry>,
    recipes: Arc<MachineRecipes>,
    pub(super) smelting: Arc<Smelting>,
}

impl Workers {
    pub(crate) fn new(
        blocks: &Arc<BlockRegistry>,
        items: Arc<ItemRegistry>,
        recipes: Arc<MachineRecipes>,
        smelting: Arc<Smelting>,
    ) -> Self {
        let kinds = blocks
            .iter()
            .filter_map(|(id, def)| {
                let processor = def.processor.as_ref().filter(|p| p.on_carrier)?;
                let recipes = processor.recipes.clone()?;
                Some((id, (recipes, processor.fluid_input > 0)))
            })
            .collect();
        let blowers = blocks
            .iter()
            .filter_map(|(id, def)| Some((id, (def.facing_turns(), def.blower.clone()?))))
            .collect();
        let coils = blocks
            .iter()
            .filter(|(_, def)| def.behavior.as_deref() == Some(coil::COIL))
            .map(|(id, _)| id)
            .collect();
        let inscribers = blocks
            .iter()
            .filter_map(|(id, def)| {
                let lore = def.processor.as_ref()?.lore.as_ref()?;
                (lore.work == LoreWork::Inscribe).then(|| (id, lore.clone()))
            })
            .collect();
        Self {
            kinds,
            blowers,
            coils,
            inscribers,
            blocks: blocks.clone(),
            items,
            recipes,
            smelting,
        }
    }

    /// La demande de rotation d'un bloc.
    pub(super) fn impact(&self, block: BlockId) -> Option<f32> {
        self.blocks.def(block).kinetic.as_ref().map(|k| k.impact)
    }

    /// La recette de ce type qui transforme cette pile sur un support.
    pub(super) fn recipe(&self, kind: &str, stack: &ItemStack) -> Option<&MachineRecipe> {
        self.on_load(kind, stack).find(|r| fits(r))
    }

    /// Les assemblages de ce type qui partent de cette pile.
    fn assemblies<'a>(
        &'a self,
        kind: &str,
        stack: &ItemStack,
    ) -> impl Iterator<Item = &'a MachineRecipe> {
        self.on_load(kind, stack).filter(|r| assembles(r))
    }

    /// Les recettes de ce type dont le premier ingrédient est cette pile, à cette étape.
    pub(super) fn on_load<'a>(
        &'a self,
        kind: &str,
        stack: &ItemStack,
    ) -> impl Iterator<Item = &'a MachineRecipe> {
        let (item, damage) = (self.items.id(&stack.item), stack.damage);
        self.recipes.recipes(kind).iter().filter(move |r| {
            // Un objet usé ne sert d'ingrédient à rien, sauf à l'étape qui l'attend.
            r.stage.map_or(0, |s| s.done) == damage
                && item.is_some_and(|item| r.inputs.first().is_some_and(|i| i.0.matches(item)))
        })
    }

    /// La machine (au-dessus, ou une soufflerie à côté) qui tourne et sait travailler la pile du
    /// support `at`.
    pub(crate) fn wanting(&self, ctx: &MachineContext, at: GridPos) -> Option<GridPos> {
        if !self.blocks.def(ctx.block(at)).is_carrier() {
            return None;
        }
        self.above(ctx, at)
            .or_else(|| self.charging(ctx, at))
            .or_else(|| self.inscribing(ctx, at))
            .or_else(|| self.blowing_on(ctx, at))
    }

    fn above(&self, ctx: &MachineContext, at: GridPos) -> Option<GridPos> {
        HEIGHTS.into_iter().find_map(|height| {
            let above = at.offset(IVec3::Y * height);
            let (kind, pourer) = self.kinds.get(&ctx.block(above))?;
            // Le fluide d'un verseur : son premier réservoir.
            let fluid = ctx
                .grids
                .read(above, |e| e.caps.as_ref()?.tanks.first()?.fluid.clone())
                .flatten();
            let wants = clear(ctx, at, height)
                && speed(ctx, above) != 0.0
                && ctx.grids.read(at, |e| {
                    belt_load(e).is_some_and(|s| {
                        self.recipe(kind, s).is_some()
                            || self.assemblies(kind, s).next().is_some()
                            || (*pourer && self.pourable(kind, s, fluid.as_deref()))
                    })
                }) == Some(true);
            wants.then_some(above)
        })
    }
}

pub(super) fn speed(ctx: &MachineContext, at: GridPos) -> f32 {
    ctx.grids
        .read(at, |e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
        .flatten()
        .unwrap_or(0.0)
}

fn is_belt(workers: &Workers, ctx: &MachineContext, at: GridPos) -> bool {
    workers.blocks.def(ctx.block(at)).belt.is_some()
}

/// Une courroie chargée : elle doit regarder à nouveau si on la retient.
pub(super) fn belt_loaded(workers: &Workers, ctx: &MachineContext, at: GridPos) -> bool {
    is_belt(workers, ctx, at) && ctx.grids.read(at, |e| belt_load(e).is_some()) == Some(true)
}

/// La pile du support est-elle en place ? Sur une courroie, elle doit être arrêtée au milieu.
pub(super) fn settled(workers: &Workers, ctx: &MachineContext, at: GridPos) -> bool {
    !is_belt(workers, ctx, at)
        || ctx
            .grids
            .read(at, belt_motion)
            .flatten()
            .is_some_and(|m| m.centered())
}

/// La pile du support devient un autre objet (`damage` : les étapes faites d'un assemblage) ;
/// une courroie repart.
pub(super) fn replace_load(
    workers: &Workers,
    ctx: &mut MachineContext,
    at: GridPos,
    (made, damage): (String, u32),
) {
    ctx.grids.write(at, |e| {
        if let Some(Some(slot)) = e
            .caps
            .as_mut()
            .and_then(|c| c.inventory.as_mut())
            .and_then(|i| i.slots.first_mut())
        {
            slot.item = made;
            slot.damage = damage;
        }
    });
    if is_belt(workers, ctx, at) {
        ctx.reschedule(at, 1);
    }
}

/// Retire des cases ce qu'un assemblage a pris : (case, nombre).
fn use_parts(entity: &mut BlockEntity, takes: &[(usize, u32)]) {
    let Some(inventory) = entity
        .caps
        .as_deref_mut()
        .and_then(|c| c.inventory.as_mut())
    else {
        return;
    };
    for &(index, count) in takes {
        if let Some(slot) = inventory.slots.get_mut(index)
            && let Some(stack) = slot
        {
            stack.count = stack.count.saturating_sub(count);
            if stack.count == 0 {
                *slot = None;
            }
        }
    }
}

impl Processor {
    /// Ce que les cases d'entrée tiennent, pour y prendre des pièces.
    fn parts(&self, entity: &BlockEntity) -> Vec<Option<(ItemId, u32)>> {
        let slots = entity.caps.as_ref().and_then(|c| c.inventory.as_ref());
        slots.map_or_else(Vec::new, |inventory| self.usable(&inventory.slots))
    }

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
        let workers = &self.workers;
        let stack = ctx.grids.read(below, |e| belt_load(e).cloned()).flatten();
        let drive = self.drive(ctx, at).filter(|d| d.rate > 0.0);
        let Some(drive) = drive else {
            ctx.grids.write(at, |e| write_progress(e, 0.0, 0.0));
            // La courroie n'a plus à retenir sa pile.
            if belt_loaded(workers, ctx, below) {
                ctx.reschedule(below, 1);
            }
            return None;
        };
        let job = stack.as_ref().and_then(|s| {
            if let Some(recipe) = workers.recipe(drive.recipes, s) {
                return Some((recipe, Vec::new(), s.clone()));
            }
            // Un assemblage dont la machine a toutes les pièces.
            let held = ctx.grids.read(at, |e| self.parts(e)).unwrap_or_default();
            workers.assemblies(drive.recipes, s).find_map(|recipe| {
                let parts = recipe.inputs[1..].iter().map(|(i, n)| (i, n * s.count));
                Some((recipe, take_ingredients(parts, &held)?, s.clone()))
            })
        });
        let Some((recipe, takes, stack)) = job else {
            let pouring = (drive.recipes, drive.rate);
            if let Some(stack) = &stack
                && let Some(delay) = self.pour_below(ctx, at, below, pouring, stack)
            {
                return Some(delay);
            }
            ctx.grids.write(at, |e| write_progress(e, 0.0, 0.0));
            return Some(IDLE);
        };
        if !settled(workers, ctx, below) {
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
        ctx.grids.write(at, |e| {
            complete_progress(e);
            use_parts(e, &takes);
        });
        let made = workers.items.get(recipe.outputs[0].0).key.clone();
        let damage = recipe.stage.map_or(0, Stage::made);
        replace_load(workers, ctx, below, (made, damage));
        Some(IDLE)
    }
}
