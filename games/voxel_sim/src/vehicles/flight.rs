//! Faire voler : le combustible du bord, l'air chaud, le moteur, les manettes du poste de
//! pilotage et l'altimètre (la physique est dans `engine_voxel/src/motion/air.rs`).
//!
//! Chaque vaisseau a **une réserve de combustible**. On la remplit d'un clic droit sur un brasero
//! ou un moteur avec un combustible en main ; vide, elle puise dans les coffres du bord.

use std::collections::HashMap;

use engine_voxel::{
    BlockAccess, ENGINE_BURN, FlightPart, GridId, GridPos, Grids, MAX_CRUISE, MAX_FLAME, RayHit,
    SubGrid, flight_parts, hot_pocket, received_power, rotor_at,
};
use glam::IVec3;

use crate::net::protocol::FlightGauge;
use crate::player::players::PlayerId;
use crate::server::VoxelServer;

/// La vitesse d'un moteur de bord, en tr/min.
const ENGINE_SPEED: f32 = 64.0;
/// En dessous de cette réserve, on va chercher dans les coffres.
const LOW_FUEL: f32 = 100.0;
/// La hauteur d'un cran de signal de l'altimètre.
const SIGNAL_STEP: f32 = 16.0;
const SEA: f32 = 64.0;

/// Ce qui, dans une structure, sert au vol : relu quand ses blocs changent.
#[derive(Debug, Clone, Default)]
pub struct FlightPlan {
    revision: u64,
    braziers: usize,
    engines: Vec<IVec3>,
    /// Un rotor couché répond à la flamme.
    lifting: bool,
    altimeters: Vec<IVec3>,
    aeroliths: Vec<IVec3>,
    elevators: bool,
    volume: usize,
    /// L'avant de l'appareil dans son repère : là où pousse son rotor debout, sinon le bord
    /// d'attaque d'une aile, sinon le sens d'une roue.
    forward: Option<IVec3>,
}

impl FlightPlan {
    fn idle(&self) -> bool {
        self.braziers == 0
            && self.engines.is_empty()
            && self.altimeters.is_empty()
            && self.aeroliths.is_empty()
            && !self.elevators
    }

    /// Saut et accroupi tiennent la manche : des gouvernes, et rien à quoi la flamme servirait.
    fn stick(&self) -> bool {
        self.elevators && self.braziers == 0 && !self.lifting
    }
}

pub type FlightPlans = HashMap<GridId, FlightPlan>;

/// L'avant d'une structure volante ou roulante, si quelque chose à bord le dit.
fn forward_of(grid: &SubGrid) -> Option<IVec3> {
    let rotor = flight_parts(grid, FlightPart::Rotor)
        .into_iter()
        .map(|c| rotor_at(grid, c))
        .find(|r| !r.lifting())
        .map(|r| r.thrust);
    rotor
        .or_else(|| {
            flight_parts(grid, FlightPart::Wing)
                .into_iter()
                .find_map(|c| engine_voxel::surface(grid, c).map(|s| s.forward))
        })
        .or_else(|| {
            flight_parts(grid, FlightPart::Wheel)
                .into_iter()
                .find_map(|c| engine_voxel::wheel_heading(grid, c))
        })
}

/// Le signal d'un altimètre à cette hauteur : un cran tous les 16 blocs au-dessus de la mer.
fn altitude_signal(height: f32) -> u8 {
    ((height - SEA) / SIGNAL_STEP).clamp(0.0, 15.0) as u8
}

impl VoxelServer {
    /// Relit le plan des vaisseaux qui ont changé.
    fn flight_plans(&mut self) -> Vec<(GridId, FlightPlan)> {
        let subs = self.mods.subgrids.borrow();
        let ids = subs.ids();
        self.flight_plans.retain(|id, _| ids.contains(id));
        let mut out = Vec::new();
        for id in ids {
            let grid = subs.get(id).expect("identifiant connu").borrow();
            if grid.drive.is_some() || grid.rail.is_some() {
                continue;
            }
            let plan = self.flight_plans.entry(id).or_insert_with(|| FlightPlan {
                revision: u64::MAX,
                ..FlightPlan::default()
            });
            if plan.revision != grid.revision() {
                *plan = FlightPlan {
                    revision: grid.revision(),
                    braziers: flight_parts(&grid, FlightPart::Brazier).len(),
                    engines: flight_parts(&grid, FlightPart::Engine),
                    lifting: flight_parts(&grid, FlightPart::Rotor)
                        .into_iter()
                        .any(|c| rotor_at(&grid, c).lifting()),
                    altimeters: flight_parts(&grid, FlightPart::Altimeter),
                    aeroliths: flight_parts(&grid, FlightPart::Aerolith),
                    elevators: !flight_parts(&grid, FlightPart::Elevator).is_empty(),
                    volume: hot_pocket(&grid).cells,
                    forward: forward_of(&grid),
                };
            }
            if !plan.idle() {
                out.push((id, plan.clone()));
            }
        }
        out
    }

    /// Chaque pas : le combustible, l'air chaud, les moteurs et les altimètres.
    pub fn update_flight(&mut self, dt: f32) {
        for (id, plan) in self.flight_plans() {
            let (fuel, wants) = {
                let subs = self.mods.subgrids.borrow();
                let flight = subs.get(id).expect("identifiant connu").borrow().flight;
                let wants = (plan.braziers > 0 && flight.flame > 0)
                    || engines_wanted(&plan, flight.power, flight.flame);
                (flight.fuel, wants)
            };
            if wants && fuel < LOW_FUEL {
                self.take_fuel_aboard(id);
            }
            let (running, height) = {
                let subs = self.mods.subgrids.borrow();
                let mut grid = subs.get(id).expect("identifiant connu").borrow_mut();
                let mut flight = grid.flight;
                flight.advance(plan.volume, plan.braziers, dt);
                let running =
                    engines_wanted(&plan, flight.power, flight.flame) && flight.fuel > 0.0;
                if running {
                    flight.fuel =
                        (flight.fuel - ENGINE_BURN * plan.engines.len() as f32 * dt).max(0.0);
                }
                flight.hold = held_height(&grid, &plan.aeroliths);
                grid.flight = flight;
                (running, grid.position.y)
            };
            self.drive_engines(id, &plan.engines, running);
            self.signal_altimeters(id, &plan.altimeters, altitude_signal(height));
        }
    }

    /// Met un combustible pris dans un coffre du bord dans la réserve.
    fn take_fuel_aboard(&mut self, id: GridId) {
        let found = {
            let subs = self.mods.subgrids.borrow();
            let mut grid = subs.get(id).expect("identifiant connu").borrow_mut();
            let mut cells: Vec<IVec3> = grid.cells().collect();
            cells.sort_by_key(|c| c.to_array());
            let smelting = &self.content.smelting;
            let items = &self.content.items;
            cells.into_iter().find_map(|cell| {
                let inventory = grid.block_entity(cell)?.caps.as_ref()?.inventory.as_ref()?;
                let (slot, ticks) = inventory.slots.iter().enumerate().find_map(|(i, s)| {
                    let item = items.id(&s.as_ref()?.item)?;
                    Some((i, smelting.burn_ticks(item)?))
                })?;
                let entity = grid.block_entity_mut(cell)?;
                let slots = &mut entity.caps.as_mut()?.inventory.as_mut()?.slots;
                let stack = slots[slot].as_mut()?;
                stack.count -= 1;
                if stack.count == 0 {
                    slots[slot] = None;
                }
                Some(ticks)
            })
        };
        if let Some(ticks) = found
            && let Some(grid) = self.mods.subgrids.borrow().get(id)
        {
            grid.borrow_mut().flight.fuel += ticks as f32;
        }
    }

    /// Fait tourner ou arrête les moteurs.
    fn drive_engines(&mut self, id: GridId, engines: &[IVec3], running: bool) {
        let speed = if running { ENGINE_SPEED } else { 0.0 };
        let subs = self.mods.subgrids.borrow();
        let grids = Grids::with_subgrids(&self.world, &subs);
        for &cell in engines {
            grids.write(GridPos::new(id, cell), |entity| {
                if let Some(kinetic) = entity.caps.as_mut().and_then(|c| c.kinetic.as_mut())
                    && kinetic.speed != speed
                {
                    kinetic.speed = speed;
                }
            });
        }
    }

    /// Les altimètres émettent un signal qui monte avec la hauteur.
    fn signal_altimeters(&mut self, id: GridId, altimeters: &[IVec3], power: u8) {
        let mut changed = Vec::new();
        {
            let subs = self.mods.subgrids.borrow();
            let grids = Grids::with_subgrids(&self.world, &subs);
            for &cell in altimeters {
                let moved = grids.write_or_create(GridPos::new(id, cell), |entity| {
                    std::mem::replace(&mut entity.power, power) != power
                });
                if moved == Some(true) {
                    changed.push(cell);
                }
            }
        }
        for cell in changed {
            self.notify_aboard(id, cell);
        }
    }

    /// Un clic droit sur un bloc de vol d'un vaisseau. `false` : ce n'en est pas un.
    pub(crate) fn use_flight_part(&mut self, id: GridId, hit: RayHit, sneaking: bool) -> bool {
        if !self.is_ship(id) {
            return false;
        }
        let part = {
            let subs = self.mods.subgrids.borrow();
            let grid = subs.get(id).expect("identifiant connu").borrow();
            self.registry.def(grid.block(hit.block_pos)).flight
        };
        match part {
            Some(FlightPart::Brazier | FlightPart::Engine) => self.feed(id),
            Some(FlightPart::Deck) => self.take_deck(id),
            Some(FlightPart::Winch) => self.use_winch(id, hit.block_pos, sneaking),
            Some(FlightPart::Swivel) => self.use_swivel(id, hit.block_pos, sneaking),
            Some(FlightPart::MooringOut | FlightPart::MooringIn) => {
                self.use_mooring(id, hit.block_pos)
            }
            Some(FlightPart::Altimeter) => {
                let height = self
                    .mods
                    .subgrids
                    .borrow()
                    .get(id)
                    .map(|g| g.borrow().position.y);
                if let Some(height) = height {
                    self.toast(&format!("Hauteur {height:.0}"));
                }
            }
            _ => return false,
        }
        true
    }

    /// Un combustible en main va dans la réserve ; les mains vides, on la lit.
    fn feed(&mut self, id: GridId) {
        let selected = self.players.me().inventory.selected;
        let ticks = self.players.me().inventory.slots[selected]
            .as_ref()
            .and_then(|s| self.content.smelting.burn_ticks(s.item));
        if ticks.is_some() {
            self.players.me_mut().inventory.consume_selected();
        }
        let Some(fuel) = self.mods.subgrids.borrow().get(id).map(|g| {
            let mut grid = g.borrow_mut();
            grid.flight.fuel += ticks.unwrap_or(0) as f32;
            grid.flight.fuel
        }) else {
            return;
        };
        self.toast(&format!("Réserve : {:.0} s de feu", fuel / 10.0));
    }

    /// Prend ou lâche les commandes du poste de pilotage.
    fn take_deck(&mut self, id: GridId) {
        let me = self.players.me_mut();
        if me.helm == Some(id) && me.at_deck {
            me.helm = None;
            me.at_deck = false;
            self.toast("Commandes lâchées");
        } else {
            me.helm = Some(id);
            me.at_deck = true;
            self.toast("Aux commandes du vaisseau");
        }
    }

    /// Pousse les manettes d'un cran (`ClientMsg::Lever`).
    pub(crate) fn push_levers(&mut self, flame: i8, power: i8) {
        let me = self.players.me();
        let (Some(id), true) = (me.helm, me.at_deck) else {
            return;
        };
        if let Some(grid) = self.mods.subgrids.borrow().get(id) {
            let flight = &mut grid.borrow_mut().flight;
            flight.flame = (i16::from(flight.flame) + i16::from(flame.signum()))
                .clamp(0, i16::from(MAX_FLAME)) as u8;
            flight.power = (flight.power + power.signum()).clamp(-MAX_CRUISE, MAX_CRUISE);
        }
    }

    /// Les instruments du poste de pilotage que tient `player`.
    pub(crate) fn flight_gauge(&self, player: PlayerId) -> Option<FlightGauge> {
        let state = self.players.get(player)?;
        let id = state.helm.filter(|_| state.at_deck)?;
        let subs = self.mods.subgrids.borrow();
        let grid = subs.get(id)?.borrow();
        let plan = self.flight_plans.get(&id);
        let volume = plan.map_or(0, |p| p.volume);
        let flight = grid.flight;
        let burn = plan.map_or(0.0, |p| {
            let flame = f32::from(flight.flame) / f32::from(MAX_FLAME);
            let engines = if engines_wanted(p, flight.power, flight.flame) {
                ENGINE_BURN * p.engines.len() as f32
            } else {
                0.0
            };
            engine_voxel::BRAZIER_BURN * flame * p.braziers as f32 + engines
        });
        let heat = if volume == 0 {
            0.0
        } else {
            flight.heat / volume as f32
        };
        Some(FlightGauge {
            altitude: grid.position.y.round() as i16,
            climb: (grid.velocity.y * 10.0).round().clamp(-127.0, 127.0) as i8,
            speed: (glam::Vec2::new(grid.velocity.x, grid.velocity.z).length() * 10.0)
                .round()
                .min(255.0) as u8,
            flame: flight.flame,
            power: flight.power,
            heat: (heat * 100.0).round().clamp(0.0, 100.0) as u8,
            volume: volume.min(usize::from(u16::MAX)) as u16,
            // Sans rien qui brûle, la durée d'un brasero à fond.
            stick: plan.is_some_and(FlightPlan::stick),
            braziers: plan.is_some_and(|p| p.braziers > 0),
            lever: plan.is_some_and(|p| p.braziers > 0 || p.lifting),
            heading: plan.and_then(|p| p.forward).map(|forward| {
                let ahead = grid.direction_to_world(forward.as_vec3());
                // Le nord est vers -Z, l'est vers +X.
                let degrees = ahead.x.atan2(-ahead.z).to_degrees();
                (degrees.round() as i32).rem_euclid(360) as u16
            }),
            hold: flight.hold.map(|h| h.round() as i16),
            fuel: (flight.fuel
                / if burn > 0.0 {
                    burn
                } else {
                    engine_voxel::BRAZIER_BURN
                })
            .min(f32::from(u16::MAX)) as u16,
        })
    }
}

/// La hauteur que doivent tenir les aérolithes d'une structure : celle qu'annonce le signal le plus
/// fort qu'ils reçoivent, sinon la dernière tenue (au premier pas, la hauteur du moment).
fn held_height(grid: &SubGrid, aeroliths: &[IVec3]) -> Option<f32> {
    if aeroliths.is_empty() {
        return None;
    }
    let signal = aeroliths
        .iter()
        .map(|&c| received_power(grid, c))
        .max()
        .unwrap_or(0);
    Some(if signal > 0 {
        SEA + SIGNAL_STEP * f32::from(signal)
    } else {
        grid.flight.hold.unwrap_or(grid.position.y)
    })
}

/// Les moteurs ont-ils quelque chose à entraîner : l'allure, ou la flamme pour un rotor couché ?
fn engines_wanted(plan: &FlightPlan, power: i8, flame: u8) -> bool {
    !plan.engines.is_empty() && (power != 0 || (plan.lifting && flame > 0))
}

#[cfg(test)]
pub(crate) mod tests;
