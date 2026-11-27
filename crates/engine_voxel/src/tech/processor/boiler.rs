//! La **chaudière à piston** (`behavior: "core:boiler"`) : une source de rotation qui tourne tant
//! qu'un foyer brûle sous elle et que son réservoir a de l'eau, qu'elle consomme.
//!
//! Sa capacité par tour/minute vient de son `kinetic:`. L'octet 1 dans ses données l'inverse.

use std::sync::Arc;

use glam::IVec3;
use serde::Deserialize;

use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::registry::BlockRegistry;
use crate::tech::capabilities::{FluidTank, Io, Sides};
use crate::tech::kinetics::def::KineticDef;
use crate::tech::machines::{BlockBehavior, MachineContext};

/// Le nom du comportement dans `blocks.ron`.
pub const BOILER: &str = "core:boiler";
const WATER: &str = "core:water";
/// Les millibuckets que garde son réservoir.
const TANK: u32 = 4_000;
/// Le nombre de ticks entre deux gorgées.
const PERIOD: u32 = 10;

/// Le réglage d'une chaudière.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoilerDef {
    /// Sa vitesse quand elle tourne (tr/min).
    pub speed: f32,
    /// L'eau qu'elle boit toutes les demi-secondes, en millibuckets.
    pub water: u32,
}

impl BoilerDef {
    /// Ce qui va avec `boiler:` dans la définition d'un bloc.
    pub(crate) fn check(
        &self,
        behavior: Option<&str>,
        kinetic: Option<&KineticDef>,
    ) -> Result<(), &'static str> {
        if behavior != Some(BOILER) {
            return Err("`boiler:` demande `behavior: \"core:boiler\"`");
        }
        if kinetic.is_none_or(|k| k.capacity <= 0.0) {
            return Err("`boiler:` demande un `kinetic:` avec une `capacity`");
        }
        if self.speed <= 0.0 || self.water == 0 || self.water > TANK {
            return Err("`boiler:` : `speed` et `water` doivent être positifs");
        }
        Ok(())
    }
}

/// Cette chaudière a-t-elle de quoi boire ? Le foyer du dessous ne s'allume que pour elle.
pub(super) fn has_water(entity: &BlockEntity, def: &BoilerDef) -> bool {
    entity.caps.as_deref().is_some_and(|caps| {
        caps.tanks
            .iter()
            .any(|t| t.fluid.as_deref() == Some(WATER) && t.amount >= def.water)
    })
}

pub(super) struct Boiler {
    pub(super) blocks: Arc<BlockRegistry>,
}

impl Boiler {
    fn step(&self, ctx: &mut MachineContext, at: GridPos) {
        let Some(def) = self.blocks.def(ctx.block(at)).boiler.clone() else {
            return;
        };
        let below = at.offset(IVec3::NEG_Y);
        let heater = self.blocks.def(ctx.block(below));
        let (hot, burner) = (heater.heat > 0, heater.burner.is_some());
        ctx.grids.write(at, |e| {
            let reversed = e.data.first() == Some(&1);
            let Some(caps) = e.caps.as_mut() else {
                return;
            };
            // Une gorgée entière, ou rien.
            let drinks = hot
                && caps.drain(None, Some(WATER), def.water, true) == def.water
                && caps.drain(None, Some(WATER), def.water, false) == def.water;
            if let Some(kinetic) = caps.kinetic.as_mut() {
                kinetic.speed = match (drinks, reversed) {
                    (false, _) => 0.0,
                    (true, false) => def.speed,
                    (true, true) => -def.speed,
                };
            }
        });
        // Un foyer posé dessous regarde s'il doit s'allumer, ou se relancer.
        if burner {
            ctx.schedule(below, 1);
        }
    }
}

impl BlockBehavior for Boiler {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.grids.write_or_create(at, |e| {
                let caps = e.caps_mut();
                if caps.tanks.is_empty() {
                    let mut tank = FluidTank::new(TANK);
                    tank.sides = Sides::ALL.with_io(Io::In);
                    caps.tanks.push(tank);
                }
            });
            ctx.schedule(at, PERIOD);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            self.step(ctx, at);
            ctx.schedule(at, PERIOD);
        }
    }
}
