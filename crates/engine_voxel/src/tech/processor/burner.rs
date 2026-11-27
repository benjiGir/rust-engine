//! Le **foyer** (`behavior: "core:burner"`) : il brûle un combustible pour chauffer la machine ou
//! la cuve posée dessus. Ses combustibles et leurs durées sont ceux du four (`smelting.ron`).
//!
//! Il a deux apparences, donc deux blocs : l'éteint dit lequel est l'allumé (`burner: (lit:)`),
//! l'allumé dit lequel est l'éteint (`burner: (unlit:)`) et porte la chaleur (`heat:`). Le foyer
//! passe de l'un à l'autre en gardant son contenu.
//!
//! Il n'allume un nouveau combustible que si une recette qui demande de la chaleur attend
//! au-dessus ; une fois allumé, le combustible brûle jusqu'au bout.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use glam::IVec3;
use serde::Deserialize;

use super::Processor;
use super::boiler;
use super::carrier::Workers;
use crate::block::BlockId;
use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::items::ItemRegistry;
use crate::registry::{BlockRegistry, InventoryPorts};
use crate::tech::capabilities::Inventory;
use crate::tech::crafting::Smelting;
use crate::tech::machines::{BlockBehavior, MachineContext};

/// Le nom du comportement dans `blocks.ron`.
pub const BURNER: &str = "core:burner";
/// Le filtre de ses ports : les réseaux d'objets n'y apportent que des combustibles.
pub(crate) const FUEL_PORT: &str = "core:fuel";

/// Le réglage d'un foyer : l'autre de ses deux blocs.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BurnerDef {
    /// Sur le foyer éteint : le bloc qu'il devient allumé.
    #[serde(default)]
    pub lit: Option<String>,
    /// Sur le foyer allumé : le bloc qu'il redevient éteint.
    #[serde(default)]
    pub unlit: Option<String>,
}

impl BurnerDef {
    /// Ce qui va avec `burner:` dans la définition d'un bloc.
    pub(crate) fn check(&self, behavior: Option<&str>, heat: u8) -> Result<(), &'static str> {
        if behavior != Some(BURNER) {
            return Err("`burner:` demande `behavior: \"core:burner\"`");
        }
        match (&self.lit, &self.unlit) {
            (Some(_), None) if heat == 0 => Ok(()),
            (None, Some(_)) if heat > 0 => Ok(()),
            _ => Err(
                "`burner:` : le foyer éteint donne `lit` sans `heat`, l'allumé `unlit` avec `heat`",
            ),
        }
    }

    pub(crate) fn ports() -> InventoryPorts {
        InventoryPorts {
            inputs: vec![0],
            accepts: Some(FUEL_PORT.to_string()),
            ..InventoryPorts::default()
        }
    }
}

/// La combustion en cours, de 1 (juste allumé) à 0 (éteint), rangée dans les octets libres de
/// l'entité : les ticks restants puis la durée du combustible.
pub fn burner_progress(entity: &BlockEntity) -> f32 {
    let (left, total) = read_burn(entity);
    if total > 0 {
        (left as f32 / total as f32).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn read_burn(entity: &BlockEntity) -> (u32, u32) {
    let number = |i: usize| match entity.data.get(i * 4..i * 4 + 4) {
        Some(&[a, b, c, d]) => u32::from_le_bytes([a, b, c, d]),
        _ => 0,
    };
    (number(0), number(1))
}

fn write_burn(entity: &mut BlockEntity, left: u32, total: u32) {
    entity.data = [left, total].iter().flat_map(|v| v.to_le_bytes()).collect();
}

pub(super) struct Burner {
    /// Ce bloc est-il l'apparence allumée ?
    pub(super) lit: bool,
    /// L'autre apparence.
    pub(super) other: BlockId,
    /// La chaleur donnée une fois allumé.
    pub(super) heat: u8,
    pub(super) blocks: Arc<BlockRegistry>,
    pub(super) items: Arc<ItemRegistry>,
    pub(super) smelting: Arc<Smelting>,
    /// Les machines à données et les cuves, pour savoir si celle du dessus attend de la chaleur.
    pub(super) processors: Rc<HashMap<BlockId, Rc<Processor>>>,
    /// Les souffleries, pour savoir si l'une d'elles veut souffler à travers lui.
    pub(super) workers: Rc<Workers>,
}

impl Burner {
    /// Une recette qui demande de la chaleur ou une chaudière attend-elle au-dessus, ou une
    /// soufflerie à côté ?
    fn wanted(&self, ctx: &MachineContext, at: GridPos) -> bool {
        self.wanted_above(ctx, at) || self.boiler_above(ctx, at) || self.workers.wants_heat(ctx, at)
    }

    fn boiler_above(&self, ctx: &MachineContext, at: GridPos) -> bool {
        let above = at.offset(IVec3::Y);
        self.blocks
            .def(ctx.block(above))
            .boiler
            .as_ref()
            .is_some_and(|def| ctx.grids.read(above, |e| boiler::has_water(e, def)) == Some(true))
    }

    fn wanted_above(&self, ctx: &MachineContext, at: GridPos) -> bool {
        let above = at.offset(IVec3::Y);
        let Some(processor) = self.processors.get(&ctx.block(above)) else {
            return false;
        };
        let Some(mut drive) = processor.drive(ctx, above) else {
            return false;
        };
        // Une machine à l'arrêt n'a pas besoin de chaleur.
        if drive.rate == 0.0 {
            return false;
        }
        drive.heat = self.heat;
        ctx.grids
            .read(above, |e| {
                let job = processor.job(e.caps.as_deref()?, &drive)?;
                Some(job.recipe.heat > 0)
            })
            .flatten()
            .unwrap_or(false)
    }

    /// Un tick de combustion ; vrai si le foyer brûle pendant ce tick.
    fn step(&self, entity: &mut BlockEntity, wanted: bool) -> bool {
        let (mut left, mut total) = read_burn(entity);
        if left == 0
            && wanted
            && let Some(slot) = entity
                .caps
                .as_mut()
                .and_then(|c| c.inventory.as_mut())
                .and_then(|i| i.slots.first_mut())
            && let Some(stack) = slot
            && let Some(ticks) = self
                .items
                .id(&stack.item)
                .and_then(|i| self.smelting.burn_ticks(i))
        {
            stack.count = stack.count.saturating_sub(1);
            if stack.count == 0 {
                *slot = None;
            }
            (left, total) = (ticks, ticks);
        }
        let burning = left > 0;
        write_burn(entity, left.saturating_sub(1), total);
        burning
    }
}

impl BlockBehavior for Burner {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.grids.write_or_create(at, |e| {
                let inventory = e
                    .caps_mut()
                    .inventory
                    .get_or_insert_with(|| Inventory::new(1));
                if inventory.slots.is_empty() {
                    inventory.slots.resize(1, None);
                }
            });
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
            // Un tick demandé pour un foyer qui n'est plus là (remplacé entre-temps).
            if self.blocks.def(ctx.block(at)).burner.is_none() {
                continue;
            }
            let wanted = self.wanted(ctx, at);
            let burning = ctx
                .grids
                .write(at, |e| self.step(e, wanted))
                .unwrap_or(false);
            if burning != self.lit {
                // Remplacer un bloc efface son état : il est remis ensuite.
                let entity = ctx.block_entity(at);
                if ctx.set_block(at, self.other)
                    && let Some(entity) = entity
                {
                    ctx.grids.write_or_create(at, |e| *e = entity);
                }
            }
            if burning {
                ctx.schedule(at, 1);
            }
        }
    }
}
