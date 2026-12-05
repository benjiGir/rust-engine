//! Les machines du **savoir** (`processor: (lore: ...)`) : elles lisent et récrivent les données
//! d'un objet, contre une expérience devenue fluide.
//!
//! Le moteur ne sait rien des enchantements, des horaires ni des gabarits : il tient les cases,
//! le fluide et la rotation, et demande au jeu ([`Scribe`]) le prix d'un travail puis son
//! résultat. Le prix et le résultat sont pris dans le même tick : rien ne se perd ni ne se
//! double.
//!
//! - **désenchanter** ([`LoreWork::Strip`]) : l'objet de la case 0 passe en case 1 sans ses
//!   enchantements, et le fluide rendu coule dans le réservoir ;
//! - **inscrire** ([`LoreWork::Inscribe`], posée sur une courroie) : la pile du support reçoit
//!   ce que porte le modèle de la case 0 ;
//! - **copier** ([`LoreWork::Copy`]) : un vierge de la case 1 devient, en case 2, une copie du
//!   modèle de la case 0, qui reste.
//!
//! Le fluide payé s'accumule dans un **compte** noté sur la machine, ce qui permet des prix plus
//! grands que le réservoir. Le **siphon** ([`SIPHON`]) n'est qu'un réservoir : le jeu y verse
//! l'expérience des joueurs.

use std::sync::Arc;

use serde::Deserialize;

use super::carrier::{self, IDLE, Workers};
use super::{Processor, complete_progress, read_progress, write_progress};
use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::tech::belt::belt_load;
use crate::tech::capabilities::{FluidTank, Io, ItemStack, Sides};
use crate::tech::machines::{BlockBehavior, MachineContext};

/// Le nom du comportement du siphon dans `blocks.ron`.
pub const SIPHON: &str = "core:siphon";
/// La contenance du réservoir d'un siphon (mB).
const SIPHON_TANK: u32 = 16_000;
/// La durée d'un travail, en ticks de recette.
const WORK: f32 = 80.0;
/// Le fluide qu'une machine verse à son compte par tick de recette (mB).
const FLOW: f32 = 100.0;

/// Ce qu'une machine du savoir fait.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum LoreWork {
    Strip,
    Inscribe,
    Copy,
}

/// Le réglage `lore:` d'une machine à données.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LoreDef {
    pub work: LoreWork,
    /// Le fluide rendu (désenchanter) ou payé (inscrire, copier).
    pub fluid: String,
}

/// Ce que le jeu sait lire et écrire sur un objet. `target` est toujours un seul exemplaire.
pub trait Scribe: Send + Sync {
    /// Le fluide (mB) que ce travail coûte, ou rend ; `None` : rien à faire. Ne change rien.
    fn price(&self, work: LoreWork, target: &ItemStack, pattern: Option<&ItemStack>)
    -> Option<u32>;
    /// Fait le travail et rend l'objet obtenu ; `None` : impossible, rien n'a changé.
    fn write(
        &self,
        work: LoreWork,
        target: &ItemStack,
        pattern: Option<&ItemStack>,
    ) -> Option<ItemStack>;
}

pub type ScribeRef = Arc<dyn Scribe>;

/// Le compte noté après l'avancement : le fluide déjà payé, ou celui qui reste à rendre.
pub fn lore_account(entity: &BlockEntity) -> u32 {
    entity
        .data
        .get(12..16)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn record(entity: &mut BlockEntity, done: f32, account: u32) {
    write_progress(entity, done, if done > 0.0 { WORK } else { 0.0 });
    entity.data.resize(12, 0);
    entity.data.extend(account.to_le_bytes());
}

/// Le travail est fait : un cycle de plus, et le compte devient `account`.
fn close(entity: &mut BlockEntity, account: u32) {
    complete_progress(entity);
    entity.data.resize(12, 0);
    entity.data.extend(account.to_le_bytes());
}

fn slot(entity: &BlockEntity, index: usize) -> Option<ItemStack> {
    entity
        .caps
        .as_ref()?
        .inventory
        .as_ref()?
        .slots
        .get(index)?
        .clone()
}

fn set_slot(entity: &mut BlockEntity, index: usize, stack: Option<ItemStack>) {
    if let Some(cell) = entity
        .caps
        .as_mut()
        .and_then(|c| c.inventory.as_mut())
        .and_then(|i| i.slots.get_mut(index))
    {
        *cell = stack;
    }
}

fn single(stack: &ItemStack) -> ItemStack {
    ItemStack {
        count: 1,
        ..stack.clone()
    }
}

/// Le fluide de la machine disponible dans son (seul) réservoir.
fn available(entity: &BlockEntity, fluid: &str) -> u32 {
    entity
        .caps
        .as_ref()
        .and_then(|c| c.tanks.first())
        .filter(|t| t.fluid.as_deref() == Some(fluid))
        .map_or(0, |t| t.amount)
}

enum Fed {
    Working,
    /// Le travail attend du fluide.
    Starved,
    /// Payé et fini : il ne reste qu'à écrire.
    Ready,
}

/// Un tick de travail payant : verse au compte, avance.
fn feed(entity: &mut BlockEntity, fluid: &str, price: u32, rate: f32) -> Fed {
    let account = lore_account(entity);
    let flow = (FLOW * rate).ceil() as u32;
    let drawn = price
        .saturating_sub(account)
        .min(flow)
        .min(available(entity, fluid));
    if drawn > 0
        && let Some(tank) = entity.caps.as_mut().and_then(|c| c.tanks.first_mut())
    {
        tank.amount -= drawn;
        if tank.amount == 0 {
            tank.fluid = None;
        }
    }
    let account = account + drawn;
    let done = (read_progress(entity).0 + rate).min(WORK);
    record(entity, done, account);
    if account >= price {
        if done >= WORK {
            Fed::Ready
        } else {
            Fed::Working
        }
    } else if drawn > 0 {
        Fed::Working
    } else {
        Fed::Starved
    }
}

/// Rend au réservoir ce que le compte doit ; vrai s'il en est parti.
fn pour_out(entity: &mut BlockEntity, fluid: &str) -> bool {
    let owed = lore_account(entity);
    let Some(tank) = entity.caps.as_mut().and_then(|c| c.tanks.first_mut()) else {
        return false;
    };
    if tank.fluid.as_deref().is_some_and(|f| f != fluid) {
        return false;
    }
    let moved = owed.min(tank.capacity.saturating_sub(tank.amount));
    if moved == 0 {
        return false;
    }
    tank.fluid = Some(fluid.to_string());
    tank.amount += moved;
    record(entity, 0.0, owed - moved);
    true
}

/// Désenchanter, dans les cases de la machine ; rend dans combien de ticks revenir.
fn strip(entity: &mut BlockEntity, def: &LoreDef, scribe: &ScribeRef, rate: f32) -> Option<u32> {
    if lore_account(entity) > 0 {
        let moved = pour_out(entity, &def.fluid);
        return Some(if moved { 1 } else { IDLE });
    }
    let target = slot(entity, 0).filter(|s| s.count == 1);
    let job = target
        .filter(|_| slot(entity, 1).is_none())
        .and_then(|t| Some((scribe.price(def.work, &t, None)?, t)));
    let Some((price, target)) = job else {
        record(entity, 0.0, 0);
        return None;
    };
    if rate == 0.0 {
        return None;
    }
    let done = read_progress(entity).0 + rate;
    if done < WORK {
        record(entity, done, 0);
        return Some(1);
    }
    let made = scribe.write(def.work, &target, None)?;
    set_slot(entity, 0, None);
    set_slot(entity, 1, Some(made));
    close(entity, price);
    Some(1)
}

/// Copier, dans les cases de la machine.
fn copy(entity: &mut BlockEntity, def: &LoreDef, scribe: &ScribeRef, rate: f32) -> Option<u32> {
    let (pattern, blanks) = (slot(entity, 0), slot(entity, 1));
    let job = match (&pattern, &blanks) {
        (Some(pattern), Some(blanks)) if slot(entity, 2).is_none() => {
            let blank = single(blanks);
            scribe
                .price(def.work, &blank, Some(pattern))
                .map(|price| (price, blank, blanks.count))
        }
        _ => None,
    };
    let Some((price, blank, count)) = job else {
        record(entity, 0.0, lore_account(entity));
        return None;
    };
    if rate == 0.0 {
        return None;
    }
    match feed(entity, &def.fluid, price, rate) {
        Fed::Working => Some(1),
        Fed::Starved => Some(IDLE),
        Fed::Ready => {
            let made = scribe.write(def.work, &blank, pattern.as_ref())?;
            let left = (count > 1).then(|| ItemStack {
                count: count - 1,
                ..blank
            });
            set_slot(entity, 1, left);
            set_slot(entity, 2, Some(made));
            close(entity, lore_account(entity) - price);
            Some(1)
        }
    }
}

impl Processor {
    /// Un tick d'une machine du savoir ; rend dans combien de ticks revenir (`None` : elle dort).
    pub(super) fn lore_tick(
        &self,
        ctx: &mut MachineContext,
        at: GridPos,
        def: &LoreDef,
    ) -> Option<u32> {
        let scribe = ctx.scribe()?;
        let rate = carrier::speed(ctx, at).abs() / self.def.speed;
        match def.work {
            LoreWork::Strip => ctx
                .grids
                .write(at, |e| strip(e, def, &scribe, rate))
                .flatten(),
            LoreWork::Copy => ctx
                .grids
                .write(at, |e| copy(e, def, &scribe, rate))
                .flatten(),
            LoreWork::Inscribe => self.inscribe(ctx, at, def, &scribe, rate),
        }
    }

    fn inscribe(
        &self,
        ctx: &mut MachineContext,
        at: GridPos,
        def: &LoreDef,
        scribe: &ScribeRef,
        rate: f32,
    ) -> Option<u32> {
        let below = self.support(ctx, at);
        let Some(below) = below else {
            return Some(IDLE);
        };
        if rate == 0.0 {
            ctx.grids.write(at, |e| record(e, 0.0, lore_account(e)));
            // La courroie n'a plus à retenir sa pile.
            if carrier::belt_loaded(&self.workers, ctx, below) {
                ctx.reschedule(below, 1);
            }
            return None;
        }
        let target = ctx
            .grids
            .read(below, |e| belt_load(e).cloned())
            .flatten()
            .filter(|s| s.count == 1);
        let pattern = ctx.grids.read(at, |e| slot(e, 0)).flatten();
        let job = target.zip(pattern).and_then(|(target, pattern)| {
            let price = scribe.price(def.work, &target, Some(&pattern))?;
            Some((price, target, pattern))
        });
        let Some((price, target, pattern)) = job else {
            ctx.grids.write(at, |e| record(e, 0.0, lore_account(e)));
            return Some(IDLE);
        };
        if !carrier::settled(&self.workers, ctx, below) {
            ctx.reschedule(below, 1);
            return Some(IDLE);
        }
        match ctx.grids.write(at, |e| feed(e, &def.fluid, price, rate))? {
            Fed::Working => Some(1),
            Fed::Starved => Some(IDLE),
            Fed::Ready => {
                let Some(made) = scribe.write(def.work, &target, Some(&pattern)) else {
                    return Some(IDLE);
                };
                ctx.grids
                    .write(at, |e| close(e, lore_account(e).saturating_sub(price)));
                carrier::replace_load(&self.workers, ctx, below, (made.item, made.damage));
                Some(IDLE)
            }
        }
    }
}

impl Workers {
    /// La machine à inscrire, au-dessus du support `at`, qui a un travail pour sa pile.
    pub(super) fn inscribing(&self, ctx: &MachineContext, at: GridPos) -> Option<GridPos> {
        let scribe = ctx.scribe()?;
        carrier::HEIGHTS.into_iter().find_map(|height| {
            let above = at.offset(glam::IVec3::Y * height);
            let def = self.inscribers.get(&ctx.block(above))?;
            if !carrier::clear(ctx, at, height) || carrier::speed(ctx, above) == 0.0 {
                return None;
            }
            let target = ctx
                .grids
                .read(at, |e| belt_load(e).cloned())
                .flatten()
                .filter(|s| s.count == 1)?;
            let pattern = ctx
                .grids
                .read(above, |e| {
                    let fed = lore_account(e) > 0 || available(e, &def.fluid) > 0;
                    slot(e, 0).filter(|_| fed)
                })
                .flatten()?;
            scribe.price(def.work, &target, Some(&pattern))?;
            Some(above)
        })
    }
}

/// Le siphon : un réservoir ouvert aux tuyaux dans les deux sens.
pub(super) struct Siphon;

impl BlockBehavior for Siphon {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.grids.write_or_create(at, |e| {
                let caps = e.caps_mut();
                if caps.tanks.is_empty() {
                    let mut tank = FluidTank::new(SIPHON_TANK);
                    tank.sides = Sides::ALL.with_io(Io::Both);
                    caps.tanks.push(tank);
                }
            });
        }
    }
}
