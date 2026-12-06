//! La **chaudière à piston** (`behavior: "core:boiler"`) : une source de rotation qui tourne tant
//! qu'un foyer brûle sous elle et que son réservoir a de l'eau, qu'elle consomme.
//!
//! Avec `fuel:`, c'est un **moteur à carburant** : sans foyer, il boit le carburant de son
//! réservoir (un des fluides de la liste) et tourne tant qu'il en reste.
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
/// Ceux que garde un moteur à carburant.
const FUEL_TANK: u32 = 16_000;
/// Le nombre de ticks entre deux gorgées.
const PERIOD: u32 = 10;

/// Le réglage d'une chaudière.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BoilerDef {
    /// Sa vitesse quand elle tourne (tr/min).
    pub speed: f32,
    /// Ce qu'elle boit toutes les demi-secondes, en millibuckets (de l'eau, ou du carburant).
    #[serde(alias = "water")]
    pub drink: u32,
    /// Un moteur à carburant : les fluides qu'il brûle, avec leur rendement en pour cent (à 200,
    /// il en boit moitié moins). Sans eau ni foyer.
    #[serde(default)]
    pub fuel: Vec<(String, u32)>,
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
        if self.speed <= 0.0 || self.drink == 0 || self.drink > TANK {
            return Err("`boiler:` : `speed` et `water` (ou `drink`) doivent être positifs");
        }
        if self.fuel.iter().any(|(_, percent)| *percent == 0) {
            return Err("`boiler:` : le rendement d'un carburant est de 1 pour cent au moins");
        }
        Ok(())
    }
}

/// Cette chaudière a-t-elle de quoi boire ? Le foyer du dessous ne s'allume que pour elle.
pub(super) fn has_water(entity: &BlockEntity, def: &BoilerDef) -> bool {
    entity.caps.as_deref().is_some_and(|caps| {
        caps.tanks
            .iter()
            .any(|t| t.fluid.as_deref() == Some(WATER) && t.amount >= def.drink)
    })
}

pub(super) struct Boiler {
    pub(super) blocks: Arc<BlockRegistry>,
}

impl BoilerDef {
    /// Le rendement du fluide, s'il se brûle ici.
    fn efficiency(&self, fluid: &str) -> Option<u32> {
        self.fuel.iter().find(|(f, _)| f == fluid).map(|(_, p)| *p)
    }
}

impl Boiler {
    /// Un moteur à carburant : il boit une gorgée du carburant du réservoir. Un autre fluide
    /// (de l'eau amenée par erreur) est rejeté pour ne pas le bloquer.
    fn burn(def: &BoilerDef, e: &mut BlockEntity) {
        let reversed = e.data.first() == Some(&1);
        let Some(caps) = e.caps.as_mut() else {
            return;
        };
        let mut burning = false;
        if let Some(tank) = caps.tanks.first_mut()
            && let Some(fluid) = tank.fluid.clone()
        {
            match def.efficiency(&fluid) {
                Some(percent) => {
                    let sip = (def.drink * 100 / percent).max(1);
                    burning = tank.drain(None, None, sip, false) == sip;
                }
                None => {
                    tank.amount = 0;
                    tank.fluid = None;
                }
            }
        }
        if let Some(kinetic) = caps.kinetic.as_mut() {
            kinetic.speed = match (burning, reversed) {
                (false, _) => 0.0,
                (true, false) => def.speed,
                (true, true) => -def.speed,
            };
        }
    }

    fn step(&self, ctx: &mut MachineContext, at: GridPos) {
        let Some(def) = self.blocks.def(ctx.block(at)).boiler.clone() else {
            return;
        };
        if !def.fuel.is_empty() {
            ctx.grids.write(at, |e| Self::burn(&def, e));
            return;
        }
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
                && caps.drain(None, Some(WATER), def.drink, true) == def.drink
                && caps.drain(None, Some(WATER), def.drink, false) == def.drink;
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
            let fuel = !self
                .blocks
                .def(ctx.block(at))
                .boiler
                .as_ref()
                .is_none_or(|b| b.fuel.is_empty());
            ctx.grids.write_or_create(at, |e| {
                let caps = e.caps_mut();
                if caps.tanks.is_empty() {
                    let mut tank = FluidTank::new(if fuel { FUEL_TANK } else { TANK });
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
