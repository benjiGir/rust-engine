//! Le **tunnel de tri** (`behavior: "core:tunnel"`) : posé juste au-dessus d'une courroie, il pousse
//! sur le côté, vers son avant, les piles que son filtre désigne (sans filtre : toutes). La courroie
//! voisine, l'établi ou l'inventaire qui s'y trouve les reçoit ; les autres piles passent.

use glam::IVec3;

use super::{Belt, Segment, belt_load, belt_put, belt_take};
use crate::grid::GridPos;
use crate::tech::funnel::mover_filter;
use crate::tech::machines::MachineContext;
use crate::tech::parcels::filter_passes;

impl Belt {
    /// Le côté vers lequel un tunnel veut pousser la pile du segment `at` : `None` sans tunnel,
    /// s'il est dans l'axe de la courroie ou si son filtre ne désigne pas cette pile.
    pub(super) fn diverting(
        &self,
        ctx: &MachineContext,
        at: GridPos,
        segment: Segment,
    ) -> Option<IVec3> {
        let above = at.offset(IVec3::Y);
        let side = *self.tunnels.get(&ctx.block(above))?;
        let forward = segment.path.forward;
        if side == forward || side == -forward {
            return None;
        }
        let filter = ctx
            .grids
            .read(above, |e| mover_filter(e).map(str::to_string))
            .flatten();
        let addresses = ctx.addresses();
        let passes = ctx.grids.read(at, |e| {
            belt_load(e).is_some_and(|s| filter_passes(filter.as_deref(), s, addresses.as_ref()))
        });
        (passes == Some(true)).then_some(side)
    }

    /// Pousse la pile du segment `at` vers `side` ; vrai si elle est partie en entier.
    pub(super) fn divert(&self, ctx: &mut MachineContext, at: GridPos, side: IVec3) -> bool {
        let target = at.offset(side);
        let Some(stack) = ctx.grids.read(at, |e| belt_load(e).cloned()).flatten() else {
            return false;
        };
        if self.segment(ctx, target).is_some() {
            if ctx.grids.read(target, |e| belt_load(e).is_none()) == Some(false) {
                return false;
            }
            let put = ctx
                .grids
                .write_or_create(target, |e| belt_put(e, stack).is_ok())
                == Some(true);
            if put {
                ctx.grids.write(at, belt_take);
                ctx.reschedule(target, 1);
            }
            return put;
        }
        let stored = ctx.insert_item(target, &stack);
        if stored == 0 {
            return false;
        }
        ctx.schedule(target, 1);
        let all = stored >= stack.count;
        ctx.grids.write(at, |e| {
            if all {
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
        all
    }
}
