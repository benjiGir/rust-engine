//! Les passeurs d'objets sans rotation.
//!
//! - La **trémie** (`behavior: "core:funnel"`) a une bouche (son avant) contre une courroie, et
//!   son dos contre un inventaire. Si la courroie vient vers elle, elle range ce qu'elle apporte ;
//!   sinon elle prend dans l'inventaire et pose sur la courroie. Au bout d'une pente, la bouche
//!   est à la hauteur du tapis : une case plus bas que le segment qui y descend (ou en monte).
//! - La **goulotte** (`behavior: "core:chute"`) fait descendre une pile : elle prend dans ce qui
//!   est au-dessus et rend à ce qui est dessous (inventaire, courroie, autre goulotte).
//!
//! Le **tunnel de tri** a le même filtre ; c'est la courroie qu'il surplombe qui le fait agir
//! (`belt/tunnel.rs`).
//!
//! Les deux premières ont un **filtre** : un objet noté sur le bloc, le seul qu'elles laissent
//! passer, ou un motif d'adresse pour les colis (voir `parcels.rs`). Elles travaillent toutes les `period` ticks et dorment quand elles n'ont rien à côté
//! d'elles.

use std::collections::HashMap;

use glam::IVec3;
use serde::Deserialize;

use crate::block::BlockId;
use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::registry::{BlockRegistry, InventoryPorts, StateKind};
use crate::tech::belt::{BeltSlope, belt_arrived, belt_load, belt_put, belt_take};
use crate::tech::capabilities::{Inventory, ItemStack};
use crate::tech::machines::{BlockBehavior, MachineContext};
use crate::tech::parcels::filter_passes;

/// Les noms des comportements dans `blocks.ron`.
pub const FUNNEL: &str = "core:funnel";
pub const CHUTE: &str = "core:chute";
pub const TUNNEL: &str = "core:tunnel";

/// Le réglage facultatif d'une trémie ou d'une goulotte (`mover:`).
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields, default)]
pub struct MoverDef {
    /// Le plus d'objets pris en une fois.
    pub batch: u32,
    /// Les ticks entre deux passages.
    pub period: u32,
}

impl Default for MoverDef {
    fn default() -> Self {
        Self {
            batch: 16,
            period: 8,
        }
    }
}

/// Ce qui va avec une trémie ou une goulotte dans la définition d'un bloc.
pub(crate) fn check(
    behavior: Option<&str>,
    states: &[StateKind],
    mover: bool,
    ports: bool,
) -> Result<(), &'static str> {
    match behavior {
        Some(FUNNEL) if states != [StateKind::Facing4] => {
            Err("une trémie demande `states: [Facing4]` (sa bouche)")
        }
        Some(TUNNEL) if states != [StateKind::Facing4] => {
            Err("un tunnel de tri demande `states: [Facing4]` (le côté où il pousse)")
        }
        Some(FUNNEL | CHUTE | TUNNEL) if ports => {
            Err("une trémie, une goulotte ou un tunnel n'a pas de `ports`")
        }
        Some(FUNNEL | CHUTE) => Ok(()),
        Some(TUNNEL) if !mover => Ok(()),
        _ if mover => Err("`mover:` demande `behavior: \"core:funnel\"` ou `\"core:chute\"`"),
        _ => Ok(()),
    }
}

/// Ce que les tubes voient d'elles : rien dans une trémie, l'unique case d'une goulotte.
pub(crate) fn ports(behavior: Option<&str>) -> Option<InventoryPorts> {
    match behavior {
        Some(FUNNEL | TUNNEL) => Some(InventoryPorts::default()),
        Some(CHUTE) => Some(InventoryPorts {
            inputs: vec![0],
            outputs: vec![0],
            ..InventoryPorts::default()
        }),
        _ => None,
    }
}

/// Le filtre d'une trémie ou d'une goulotte : un objet ou `@motif` (`None` : tout passe).
pub fn mover_filter(entity: &BlockEntity) -> Option<&str> {
    std::str::from_utf8(&entity.data)
        .ok()
        .filter(|key| !key.is_empty())
}

/// Change le filtre d'une trémie, d'une goulotte ou d'un tunnel.
pub fn set_mover_filter(entity: &mut BlockEntity, item: Option<&str>) {
    entity.data = item.map_or_else(Vec::new, |key| key.as_bytes().to_vec());
}

/// Le sens de l'avant d'un bloc à état `Facing4`.
pub(crate) fn front_of(turns: u8) -> IVec3 {
    [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X][usize::from(turns % 4)]
}

#[derive(Debug, Clone, Copy)]
enum Shape {
    /// Une trémie, avec le sens de sa bouche.
    Funnel(IVec3),
    Chute,
}

/// Le comportement commun aux trémies et aux goulottes.
pub(crate) struct Movers {
    movers: HashMap<BlockId, (Shape, MoverDef)>,
    /// Le sens et la pente de chaque variante de courroie.
    belts: HashMap<BlockId, (IVec3, BeltSlope)>,
}

impl Movers {
    pub(crate) fn new(blocks: &BlockRegistry) -> Self {
        let mut movers = HashMap::new();
        let mut belts = HashMap::new();
        for (id, def) in blocks.iter() {
            let shape = match def.behavior.as_deref() {
                Some(FUNNEL) => Shape::Funnel(front_of(def.facing_turns())),
                Some(CHUTE) => Shape::Chute,
                _ => {
                    if let (Some(belt), Some(forward)) = (&def.belt, def.flow) {
                        belts.insert(id, (forward, belt.slope));
                    }
                    continue;
                }
            };
            movers.insert(id, (shape, def.mover.unwrap_or_default()));
        }
        Self { movers, belts }
    }

    fn filter(ctx: &MachineContext, at: GridPos) -> Option<String> {
        ctx.grids
            .read(at, |e| mover_filter(e).map(str::to_string))
            .flatten()
    }

    /// Après un dépôt ou un retrait : une machine endormie a de nouveau de quoi faire (ou de la
    /// place). Les trémies et goulottes voisines gardent leur propre cadence.
    fn rouse(&self, ctx: &mut MachineContext, at: GridPos) {
        if !self.movers.contains_key(&ctx.block(at)) {
            ctx.schedule(at, 1);
        }
    }

    fn has_inventory(ctx: &MachineContext, at: GridPos) -> bool {
        ctx.grids.read(at, |e| {
            e.caps.as_ref().is_some_and(|c| c.inventory.is_some())
        }) == Some(true)
    }

    /// Pose une pile sur la courroie en `at` si elle est libre, et la met en route.
    fn load_belt(ctx: &mut MachineContext, at: GridPos, stack: ItemStack) -> bool {
        let put = ctx
            .grids
            .write_or_create(at, |e| belt_put(e, stack).is_ok())
            == Some(true);
        if put {
            ctx.reschedule(at, 1);
        }
        put
    }

    fn belt_free(ctx: &MachineContext, at: GridPos) -> bool {
        ctx.grids
            .read(at, |e| belt_load(e).is_none())
            .unwrap_or(true)
    }

    /// La courroie que sert la bouche d'une trémie, et son sens : devant elle, ou une case
    /// au-dessus quand c'est le bout bas d'une pente qui arrive à sa hauteur.
    fn served(&self, ctx: &MachineContext, at: GridPos, front: IVec3) -> Option<(GridPos, IVec3)> {
        let mouth = at.offset(front);
        if let Some(&(forward, _)) = self.belts.get(&ctx.block(mouth)) {
            return Some((mouth, forward));
        }
        let above = mouth.offset(IVec3::Y);
        let &(forward, slope) = self.belts.get(&ctx.block(above))?;
        // Une descente qui arrive sur la bouche, ou une montée qui en part.
        let toward = forward == -front && slope == BeltSlope::Down;
        let away = forward == front && slope == BeltSlope::Up;
        (toward || away).then_some((above, forward))
    }

    /// Un passage d'une trémie ; vrai s'il faut revenir.
    fn funnel(&self, ctx: &mut MachineContext, at: GridPos, front: IVec3, batch: u32) -> bool {
        let back = at.offset(-front);
        let Some((mouth, forward)) = self.served(ctx, at, front) else {
            return false;
        };
        let (filter, addresses) = (Self::filter(ctx, at), ctx.addresses());
        let passes = |s: &ItemStack| filter_passes(filter.as_deref(), s, addresses.as_ref());
        if forward == -front {
            // La courroie apporte : on range la pile arrivée à la bouche.
            let arrived = ctx
                .grids
                .read(mouth, |e| belt_arrived(e).then(|| belt_load(e).cloned()))
                .flatten()
                .flatten();
            if let Some(stack) = arrived.filter(passes) {
                let stored = ctx.insert_item(back, &stack);
                if stored > 0 {
                    self.rouse(ctx, back);
                    ctx.grids.write(mouth, |e| {
                        if stored >= stack.count {
                            belt_take(e);
                        } else if let Some(Some(rest)) = e
                            .caps
                            .as_mut()
                            .and_then(|c| c.inventory.as_mut())
                            .and_then(|i| i.slots.first_mut())
                        {
                            rest.count -= stored;
                        }
                    });
                    ctx.reschedule(mouth, 1);
                }
            }
        } else if Self::belt_free(ctx, mouth)
            && let Some(stack) = ctx.extract_item(back, batch, passes)
        {
            self.rouse(ctx, back);
            Self::load_belt(ctx, mouth, stack);
        }
        Self::has_inventory(ctx, back)
    }

    /// Un passage d'une goulotte ; vrai s'il faut revenir.
    fn chute(&self, ctx: &mut MachineContext, at: GridPos, batch: u32) -> bool {
        let (above, below) = (at.offset(IVec3::Y), at.offset(IVec3::NEG_Y));
        let held = ctx.grids.read(at, |e| belt_load(e).cloned()).flatten();
        let Some(stack) = held else {
            let (filter, addresses) = (Self::filter(ctx, at), ctx.addresses());
            let passes = |s: &ItemStack| filter_passes(filter.as_deref(), s, addresses.as_ref());
            if let Some(stack) = ctx.extract_item(above, batch, passes) {
                self.rouse(ctx, above);
                ctx.grids.write(at, |e| {
                    if let Some(slot) = e
                        .caps
                        .as_mut()
                        .and_then(|c| c.inventory.as_mut())
                        .and_then(|i| i.slots.first_mut())
                    {
                        *slot = Some(stack);
                    }
                });
                return true;
            }
            return Self::has_inventory(ctx, above);
        };
        let gone = if self.belts.contains_key(&ctx.block(below)) {
            let count = stack.count;
            if Self::belt_free(ctx, below) && Self::load_belt(ctx, below, stack) {
                count
            } else {
                0
            }
        } else {
            let stored = ctx.insert_item(below, &stack);
            if stored > 0 {
                // Aussi une goulotte : elle fait suivre ce qu'elle vient de recevoir.
                ctx.schedule(below, 1);
            }
            stored
        };
        if gone > 0 {
            ctx.grids.write(at, |e| {
                if let Some(slot) = e
                    .caps
                    .as_mut()
                    .and_then(|c| c.inventory.as_mut())
                    .and_then(|i| i.slots.first_mut())
                    && let Some(rest) = slot
                {
                    rest.count = rest.count.saturating_sub(gone);
                    if rest.count == 0 {
                        *slot = None;
                    }
                }
            });
        }
        true
    }
}

impl BlockBehavior for Movers {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            if matches!(self.movers.get(&ctx.block(at)), Some((Shape::Chute, _))) {
                ctx.grids.write_or_create(at, |e| {
                    let inventory = e
                        .caps_mut()
                        .inventory
                        .get_or_insert_with(|| Inventory::new(1));
                    if inventory.slots.is_empty() {
                        inventory.slots.resize(1, None);
                    }
                });
            }
            ctx.schedule(at, 1);
        }
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, 1);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            let Some(&(shape, def)) = self.movers.get(&ctx.block(at)) else {
                continue;
            };
            let again = match shape {
                Shape::Funnel(front) => self.funnel(ctx, at, front, def.batch),
                Shape::Chute => self.chute(ctx, at, def.batch),
            };
            if again {
                ctx.schedule(at, def.period.max(1));
            }
        }
    }
}

#[cfg(test)]
mod tests;
