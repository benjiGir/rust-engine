//! La **bobine** (`behavior: "core:coil"`) : posée au-dessus d'une courroie ou d'un établi de
//! pose (collée, ou à une case), elle retient l'outil rechargeable qui passe et lui rend sa
//! charge contre de l'énergie. Chargée, elle foudroie aussi les créatures qui l'approchent : le
//! jeu s'en occupe ([`MachineAction::Arc`]).

use std::rc::Rc;

use glam::{IVec3, Vec3};

use super::carrier::{self, Workers};
use crate::grid::{GridId, GridPos};
use crate::tech::belt::belt_load;
use crate::tech::capabilities::{Io, ItemStack};
use crate::tech::machines::{BlockBehavior, MachineAction, MachineContext, WorkshopEffect};
use crate::tech::power::ITEM_WEAR_MASK;

/// Le nom du comportement dans `blocks.ron`.
pub const COIL: &str = "core:coil";
/// L'énergie d'un point de charge rendu à un outil.
const POINT_COST: u64 = 10;
/// Les points rendus à chaque tick de la bobine.
const POINTS: u32 = 4;
/// L'énergie d'un arc : il en faut autant en réserve pour qu'elle en cherche une cible.
pub const ARC_COST: u64 = 200;
const PERIOD: u32 = 2;
const ARC_PERIOD: u64 = 20;
const BUFFER: u64 = 4_000;

pub(super) struct Coil {
    pub(super) workers: Rc<Workers>,
}

fn stored(ctx: &MachineContext, at: GridPos) -> u64 {
    ctx.grids
        .read(at, |e| e.caps.as_ref()?.energy.as_ref().map(|s| s.amount))
        .flatten()
        .unwrap_or(0)
}

impl Workers {
    /// L'usure à rendre à cette pile, si c'est un outil rechargeable entamé.
    fn flat(&self, stack: &ItemStack) -> u32 {
        let known = self.items.id(&stack.item);
        if known.is_some_and(|item| self.items.get(item).rechargeable) {
            stack.damage & ITEM_WEAR_MASK
        } else {
            0
        }
    }

    /// La bobine, au-dessus du support `at`, qui a de quoi recharger sa pile.
    pub(super) fn charging(&self, ctx: &MachineContext, at: GridPos) -> Option<GridPos> {
        carrier::HEIGHTS.into_iter().find_map(|height| {
            let above = at.offset(IVec3::Y * height);
            let coil = self.coils.contains(&ctx.block(above))
                && carrier::clear(ctx, at, height)
                && stored(ctx, above) >= POINT_COST
                && ctx
                    .grids
                    .read(at, |e| belt_load(e).is_some_and(|s| self.flat(s) > 0))
                    == Some(true);
            coil.then_some(above)
        })
    }
}

impl Coil {
    fn charge(&self, ctx: &mut MachineContext, at: GridPos) {
        let Some(below) = carrier::HEIGHTS.into_iter().find_map(|height| {
            let below = at.offset(IVec3::NEG_Y * height);
            let carrier = self.workers.blocks.def(ctx.block(below)).is_carrier();
            (carrier && carrier::clear(ctx, below, height)).then_some(below)
        }) else {
            return;
        };
        if !carrier::settled(&self.workers, ctx, below) {
            return;
        }
        let Some(load) = ctx.grids.read(below, |e| belt_load(e).cloned()).flatten() else {
            return;
        };
        let affordable = u32::try_from(stored(ctx, at) / POINT_COST).unwrap_or(u32::MAX);
        let wear = self.workers.flat(&load);
        let points = wear.min(POINTS).min(affordable);
        if points == 0 {
            return;
        }
        ctx.grids.write(at, |e| {
            if let Some(store) = e.caps.as_mut().and_then(|c| c.energy.as_mut()) {
                store.amount -= u64::from(points) * POINT_COST;
            }
        });
        carrier::replace_load(&self.workers, ctx, below, (load.item, load.damage - points));
        if (ctx.tick() % 8 < u64::from(PERIOD) || wear == points || affordable == points)
            && let (Some(from), Some(to)) = (
                ctx.grids.point_in_world(at, Vec3::new(0.5, 0.015, 0.5)),
                ctx.grids.point_in_world(below, Vec3::new(0.5, 0.85, 0.5)),
            )
        {
            ctx.act(MachineAction::Workshop(WorkshopEffect::Charge { from, to }));
        }
    }
}

impl BlockBehavior for Coil {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.grids.write_or_create(at, |e| {
                e.caps_mut()
                    .energy
                    .get_or_insert_with(|| crate::tech::energy(BUFFER, 400, Io::In));
            });
            ctx.schedule(at, PERIOD);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, PERIOD);
            self.charge(ctx, at);
            // Les arcs ne partent que dans le monde, à intervalles réguliers.
            if at.grid == GridId::WORLD
                && ctx.tick() % ARC_PERIOD < u64::from(PERIOD)
                && stored(ctx, at) >= ARC_COST
            {
                ctx.act(MachineAction::Arc { pos: at.pos });
            }
        }
    }
}
