//! La **vapeur** : un train qui porte une chaudière ne roule que tant que celle-ci en fait. Un
//! train sans chaudière roule comme avant.
//!
//! - Une chaudière (la petite d'un bloc, ou la grande bâtie en blocs, voir `steam/plant.rs`) garde
//!   en réserve des secondes de feu et sa pression dans l'entité de son bloc (donc dans la
//!   sauvegarde de la voiture). Une seule brûle à la fois par train, la plus grosse qui le peut :
//!   les autres sont de rechange.
//! - Quand la réserve est vide, elle prend un combustible dans les coffres du train (ceux du
//!   fourneau : charbon, bois...) et ajoute ses secondes de feu.
//! - La grande boit aussi de l'eau (`steam/water.rs`) : à sec, son foyer s'éteint, sans casse.
//! - Elle brûle à plein régime quand le train roule, et à petit feu (veilleuse) quand il est arrêté.
//! - La **lave** des réservoirs du train sert de carburant liquide : elle passe avant les coffres.
//!   Un seau sur un réservoir ou un corps à bord le remplit ou le vide.

use std::collections::{HashMap, HashSet};

use engine_voxel::{BlockAccess, GridId, SubGrids};
use glam::IVec3;

use super::driving::dynamics::FREE_MASS;
use super::{Railway, cargo, driving};
use crate::player::inventory;
use crate::server::VoxelServer;
use crate::world::sound_ids as audio;

mod plant;
mod water;

use plant::Plant;
pub use plant::{TRAIN_DRUM, TRAIN_FIREBOX};

/// Le comportement d'une petite chaudière.
pub const TRAIN_BOILER: &str = "core:train_boiler";
/// La part du feu qu'on brûle à l'arrêt.
const PILOT: f32 = 0.1;
/// Les ticks des machines par seconde (la durée d'un combustible est en ticks).
const TICKS_PER_SECOND: f32 = 20.0;
/// Les secondes que met la pression à monter, et à retomber.
const WARM_UP: f32 = 12.0;
const COOL_DOWN: f32 = 30.0;
/// Tous les combien de pas le conducteur d'un train éteint est averti.
const REMINDER: u64 = 180;

/// À partir de combien de millibuckets dus une grande chaudière boit.
const GULP: f32 = 20.0;

/// Le comportement d'un réservoir.
const TANK: &str = "core:tank";
/// Les carburants liquides : le fluide et ses secondes de feu par millibucket.
const LIQUID_FUELS: [(&str, f32); 1] = [("core:lava", 1.0)];
/// Combien de millibuckets une chaudière puise d'un coup.
const DOSE: u32 = 100;
/// La contenance d'un seau.
const BUCKET_VOLUME: u32 = 1000;

/// Ce que garde l'entité d'une chaudière.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
struct Fire {
    /// Les secondes de feu en réserve.
    seconds: f32,
    /// De 0 (froide) à 1.
    pressure: f32,
    /// L'eau due et pas encore bue, en millibuckets.
    owed: f32,
}

fn fire(grid: &engine_voxel::SubGrid, cell: IVec3) -> Fire {
    let data = grid.block_entity(cell).map(|e| e.data.as_slice());
    let value = |at: usize| {
        data.and_then(|d| d.get(at..at + 4)?.try_into().ok())
            .map_or(0.0, f32::from_le_bytes)
    };
    Fire {
        seconds: value(0),
        pressure: value(4),
        owed: value(8),
    }
}

fn set_fire(grid: &mut engine_voxel::SubGrid, cell: IVec3, state: Fire) {
    if state == fire(grid, cell) {
        return;
    }
    if let Some(entity) = grid.ensure_block_entity(cell) {
        entity.data = [state.seconds.max(0.0), state.pressure, state.owed]
            .into_iter()
            .flat_map(f32::to_le_bytes)
            .collect();
    }
}

/// Pourquoi un train n'a plus de vapeur.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Lack {
    Fuel,
    Water,
    /// Un foyer sans chaudière complète.
    Parts,
}

/// Ce que montrent les cadrans d'un train à vapeur : la pression de sa chaudière la plus montée
/// et son eau, en pour cent. `None` : il n'a pas de grande chaudière.
pub(crate) fn boiler_gauges(grids: &SubGrids, train: &engine_voxel::Consist) -> Option<(u8, u8)> {
    let mut pressure: Option<f32> = None;
    for &(car, _) in &train.cars {
        let Some(grid) = grids.get(car).map(std::cell::RefCell::borrow) else {
            continue;
        };
        for plant in plant::plants(&grid, car).0 {
            if plant.large() {
                let own = fire(&grid, plant.cell).pressure;
                pressure = Some(pressure.map_or(own, |p| p.max(own)));
            }
        }
    }
    let pressure = pressure?;
    let (held, room) = water::stock(grids, train);
    let water = held as f32 / room.max(1) as f32;
    Some((
        (pressure * 100.0).round() as u8,
        (water * 100.0).ceil() as u8,
    ))
}

/// Les blocs d'une voiture qui ont ce comportement, par ordre de case.
fn cells_of(grid: &engine_voxel::SubGrid, behavior: &str) -> Vec<IVec3> {
    let mut found: Vec<IVec3> = grid
        .cells()
        .filter(|&cell| grid.registry().def(grid.block(cell)).behavior.as_deref() == Some(behavior))
        .collect();
    found.sort_unstable_by_key(IVec3::to_array);
    found
}

/// Les secondes de feu que gardent les chaudières du train (`None` : il n'en a pas).
pub(crate) fn fire_left(grids: &SubGrids, train: &engine_voxel::Consist) -> Option<f32> {
    let mut left = None;
    for &(car, _) in &train.cars {
        let Some(grid) = grids.get(car).map(std::cell::RefCell::borrow) else {
            continue;
        };
        for behavior in [TRAIN_BOILER, TRAIN_FIREBOX] {
            for cell in cells_of(&grid, behavior) {
                *left.get_or_insert(0.0) += fire(&grid, cell).seconds;
            }
        }
    }
    left
}

/// Puise une dose de carburant liquide dans un réservoir du train et renvoie ses secondes de feu.
fn take_liquid(grids: &SubGrids, train: &engine_voxel::Consist) -> Option<f32> {
    for &(car, _) in &train.cars {
        let Some(mut grid) = grids.get(car).map(std::cell::RefCell::borrow_mut) else {
            continue;
        };
        for cell in cells_of(&grid, TANK) {
            let Some(caps) = grid.block_entity_mut(cell).and_then(|e| e.caps.as_mut()) else {
                continue;
            };
            for (fluid, seconds) in LIQUID_FUELS {
                let taken = caps.drain(None, Some(fluid), DOSE, false);
                if taken > 0 {
                    return Some(taken as f32 * seconds);
                }
            }
        }
    }
    None
}

struct Firing {
    pull: f32,
    car: GridId,
    cell: IVec3,
    heat: u8,
    vent: Option<(IVec3, glam::Vec3)>,
}

impl VoxelServer {
    /// Un pas : les chaudières brûlent, boivent, montent en pression ; ce que chaque train peut
    /// tirer est noté (`Railway::power`), comme ceux qui n'ont plus de vapeur (`Railway::dry`).
    pub(crate) fn tend_boilers(&mut self, dt: f32) {
        let shared = self.mods.subgrids.clone();
        let grids = shared.borrow();
        let mut dry: HashMap<GridId, Lack> = HashMap::new();
        let mut power: HashMap<GridId, f32> = HashMap::new();
        let mut seen: HashSet<GridId> = HashSet::new();
        let mut heat = HashMap::new();
        let mut vents = Vec::new();
        for id in grids.ids() {
            if !seen.insert(id) {
                continue;
            }
            let train = driving::train_of(&grids, id);
            seen.extend(train.cars.iter().map(|c| c.0));
            let (mut plants, mut unfinished) = (Vec::new(), 0);
            for &(car, _) in &train.cars {
                if let Some(grid) = grids.get(car) {
                    let (own, missing) = plant::plants(&grid.borrow(), car);
                    plants.extend(own);
                    unfinished += missing;
                }
            }
            if plants.is_empty() && unfinished == 0 {
                continue;
            }
            let rate = if driving::train_speed(&grids, &train) == 0.0 {
                PILOT
            } else {
                1.0
            };
            match self.steam(&grids, &train, plants, dt, rate) {
                Ok(firing) => {
                    power.extend(train.cars.iter().map(|c| (c.0, firing.pull)));
                    heat.insert(firing.car, (firing.cell, firing.heat));
                    if let Some((cell, at)) = firing.vent {
                        vents.push((firing.car, cell, at));
                    }
                }
                Err(lack) => {
                    let lack = lack.unwrap_or(Lack::Parts);
                    dry.extend(train.cars.iter().map(|c| (c.0, lack)));
                }
            }
        }
        drop(grids);
        {
            let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
                return;
            };
            railway.dry = dry;
            railway.power = power;
            railway.boiler_heat = heat;
        }
        for (car, cell, at) in vents {
            self.show_rail_motion(
                at,
                crate::net::player_view::RailMotion::SteamJet { car, cell },
            );
            self.sound_at(audio::TRAIN_VALVE_HISS, at);
        }
        if self.sim_step.is_multiple_of(REMINDER) {
            self.remind_drivers();
        }
    }

    /// Fait travailler la chaudière du train : la plus grosse qui a de quoi, celle qui brûle
    /// déjà d'abord à taille égale. Les autres refroidissent. Rend la masse qu'elle tire, ou ce
    /// qui manque (`None` : aucune n'est complète).
    fn steam(
        &self,
        grids: &SubGrids,
        train: &engine_voxel::Consist,
        mut plants: Vec<Plant>,
        dt: f32,
        rate: f32,
    ) -> Result<Firing, Option<Lack>> {
        let state = |p: &Plant| {
            grids
                .get(p.car)
                .map_or_else(Fire::default, |g| fire(&g.borrow(), p.cell))
        };
        plants.sort_by_key(|p| (std::cmp::Reverse(p.drums.len()), state(p).seconds <= 0.0));
        let mut working = None;
        let mut lack = None;
        for plant in &plants {
            let Some(grid) = grids.get(plant.car) else {
                continue;
            };
            let mut next = state(plant);
            if working.is_none() {
                match self.stoke(grids, train, plant, &mut next, dt, rate) {
                    Ok(()) => {
                        next.pressure = (next.pressure + dt / WARM_UP).min(1.0);
                        let vent = if next.pressure >= 0.96
                            && (self.sim_step + u64::from(plant.car.0) * 17).is_multiple_of(180)
                        {
                            let grid = grid.borrow();
                            plant.valve(&grid).map(|cell| {
                                let at =
                                    grid.to_world(cell.as_vec3() + glam::Vec3::new(0.5, 0.72, 0.5));
                                (cell, at)
                            })
                        } else {
                            None
                        };
                        working = Some(Firing {
                            car: plant.car,
                            cell: plant.cell,
                            pull: if plant.large() {
                                plant.power(next.pressure)
                            } else {
                                FREE_MASS
                            },
                            heat: (9.0 + next.pressure * 6.0).round() as u8,
                            vent,
                        });
                    }
                    Err(why) => {
                        // La soif se dit avant la faim : c'est elle qui arrête la grande.
                        if lack != Some(Lack::Water) {
                            lack = Some(why);
                        }
                        next.pressure = (next.pressure - dt / COOL_DOWN).max(0.0);
                    }
                }
            } else {
                next.pressure = (next.pressure - dt / COOL_DOWN).max(0.0);
            }
            set_fire(&mut grid.borrow_mut(), plant.cell, next);
        }
        working.ok_or(lack)
    }

    /// Brûle et boit pour un pas : `state` en garde le résultat.
    fn stoke(
        &self,
        grids: &SubGrids,
        train: &engine_voxel::Consist,
        plant: &Plant,
        state: &mut Fire,
        dt: f32,
        rate: f32,
    ) -> Result<(), Lack> {
        if plant.large() {
            state.owed += plant.thirst() * dt * rate;
            // Par gorgées, pour ne pas écrire dans les réservoirs à chaque pas.
            let due = state.owed.floor().max(1.0) as u32;
            if water::stock(grids, train).0 < due {
                return Err(Lack::Water);
            }
            if state.owed >= GULP {
                let drunk = water::drink(grids, train, plant.car, &plant.drums, due);
                state.owed -= drunk as f32;
            }
        }
        let appetite = if plant.large() { plant.appetite() } else { 1.0 };
        let mut left = state.seconds - dt * rate * appetite;
        if left <= 0.0
            && let Some(fuel) = take_liquid(grids, train).or_else(|| self.take_fuel(grids, train))
        {
            left += fuel;
        }
        state.seconds = left.max(0.0);
        if left > 0.0 { Ok(()) } else { Err(Lack::Fuel) }
    }

    /// Un clic droit sur le foyer d'une voiture : l'état de sa chaudière. `false` : le bloc visé
    /// n'est pas un foyer.
    pub(crate) fn use_car_firebox(&mut self, car: GridId, pos: IVec3) -> bool {
        let (line, at) = {
            let grids = self.mods.subgrids.borrow();
            let Some(grid) = grids.get(car).map(std::cell::RefCell::borrow) else {
                return false;
            };
            if grid.registry().def(grid.block(pos)).behavior.as_deref() != Some(TRAIN_FIREBOX) {
                return false;
            }
            let at = grid.to_world(pos.as_vec3() + glam::Vec3::splat(0.5));
            let line = match plant::inspect(&grid, car, pos) {
                Err(missing) => format!("Chaudière à finir : il manque {missing}"),
                Ok(plant) => {
                    let state = fire(&grid, pos);
                    drop(grid);
                    let train = driving::train_of(&grids, car);
                    let (held, room) = water::stock(&grids, &train);
                    format!(
                        "Chaudière de {} corps · pression {} % · tire {} · feu {} s · eau {held}/{room} mB",
                        plant.drums.len().min(plant::MOST_DRUMS),
                        (state.pressure * 100.0).round(),
                        plant.power(state.pressure).round(),
                        state.seconds.ceil(),
                    )
                }
            };
            (line, at)
        };
        self.show_rail_motion(
            at,
            crate::net::player_view::RailMotion::FireDoor { car, cell: pos },
        );
        self.toast(&line);
        self.punch();
        true
    }

    /// Un clic droit sur un réservoir d'une voiture arrêtée : un seau plein s'y verse, un seau
    /// vide y puise, la main dit son contenu. `false` si le bloc visé n'est pas un réservoir.
    pub(crate) fn use_car_tank(&mut self, car: GridId, pos: IVec3) -> bool {
        let shared = self.mods.subgrids.clone();
        let content = {
            let grids = shared.borrow();
            let Some(grid) = grids.get(car).map(std::cell::RefCell::borrow) else {
                return false;
            };
            let behavior = grid.registry().def(grid.block(pos)).behavior.as_deref();
            if ![Some(TANK), Some(TRAIN_DRUM)].contains(&behavior) {
                return false;
            }
            let tank = grid
                .block_entity(pos)
                .and_then(|e| e.caps.as_ref()?.tanks.first());
            tank.map(|t| (t.fluid.clone(), t.amount, t.capacity))
        };
        let Some((fluid, amount, capacity)) = content else {
            return false;
        };
        let items = self.content.items.clone();
        let held = self.players.me().inventory.selected_stack();
        let key = held.map(|s| items.get(s.item).key.clone());
        let grids = shared.borrow();
        let Some(grid) = grids.get(car) else {
            return false;
        };
        let change = match (held, key.as_deref()) {
            // Seau vide : on puise jusqu'à un seau.
            (Some(_), Some(engine_voxel::BUCKET)) => fluid.as_deref().and_then(|fluid| {
                let full = items.id(&format!("{fluid}_bucket"))?;
                let taken = grid
                    .borrow_mut()
                    .block_entity_mut(pos)
                    .and_then(|e| e.caps.as_mut())
                    .map_or(0, |c| c.drain(None, Some(fluid), BUCKET_VOLUME, false));
                (taken > 0).then_some(inventory::ItemStack {
                    item: full,
                    count: 1,
                    damage: taken,
                })
            }),
            // Seau plein : on verse ce qui rentre ; le reste reste dans le seau.
            (Some(stack), Some(key)) if key.ends_with("_bucket") => {
                let fluid = key.trim_end_matches("_bucket");
                let poured = grid
                    .borrow_mut()
                    .block_entity_mut(pos)
                    .and_then(|e| e.caps.as_mut())
                    .map_or(0, |c| c.fill(None, fluid, stack.damage, false));
                let left = stack.damage.saturating_sub(poured);
                match (poured, left) {
                    (0, _) => None,
                    (_, 0) => items
                        .id(engine_voxel::BUCKET)
                        .map(|empty| inventory::ItemStack::new(empty, 1)),
                    _ => Some(inventory::ItemStack {
                        damage: left,
                        ..stack
                    }),
                }
            }
            _ => None,
        };
        drop(grids);
        match change {
            Some(next) => {
                let slot = self.players.me().inventory.selected;
                let several = held.is_some_and(|s| s.count > 1);
                if several {
                    // Une pile de seaux vides : on en use un, le plein va ailleurs.
                    self.players.me_mut().inventory.consume_selected();
                    self.players.me_mut().inventory.add_stack(next, &items);
                } else {
                    self.players.me_mut().inventory.slots[slot] = Some(next);
                }
                self.sound(audio::SPLASH);
            }
            None => {
                let name = fluid
                    .as_deref()
                    .map_or("vide", |f| if f == "core:lava" { "lave" } else { f });
                self.toast(&format!("Réservoir : {name}, {amount}/{capacity} mB"));
            }
        }
        self.punch();
        true
    }

    /// Retire un combustible des coffres du train et renvoie ses secondes de feu.
    fn take_fuel(&self, grids: &SubGrids, train: &engine_voxel::Consist) -> Option<f32> {
        for &(car, _) in &train.cars {
            let Some(mut grid) = grids.get(car).map(std::cell::RefCell::borrow_mut) else {
                continue;
            };
            for chest in cargo::car_chests(&grid) {
                let Some(inventory) = grid
                    .block_entity_mut(chest)
                    .and_then(|e| e.caps.as_mut()?.inventory.as_mut())
                else {
                    continue;
                };
                for slot in &mut inventory.slots {
                    let Some(stack) = slot.as_mut() else {
                        continue;
                    };
                    let Some(ticks) = self
                        .content
                        .items
                        .id(&stack.item)
                        .and_then(|item| self.content.smelting.burn_ticks(item))
                    else {
                        continue;
                    };
                    stack.count -= 1;
                    if stack.count == 0 {
                        *slot = None;
                    }
                    return Some(ticks as f32 / TICKS_PER_SECOND);
                }
            }
        }
        None
    }

    /// Les conducteurs d'un train sans vapeur apprennent pourquoi il ne roule pas.
    fn remind_drivers(&mut self) {
        let players: Vec<(_, Lack)> = {
            let Some(railway) = self.ecs.get_resource::<Railway>() else {
                return;
            };
            railway
                .drivers
                .iter()
                .filter_map(|(car, driver)| Some((driver.player, *railway.dry.get(car)?)))
                .collect()
        };
        for (player, lack) in players {
            let acting = self.players.set_acting(Some(player));
            self.toast(match lack {
                Lack::Fuel => "Plus de vapeur : mets du charbon ou du bois dans un coffre, ou de la lave dans un réservoir",
                Lack::Water => "Chaudière à sec : arrête-toi près d'une colonne d'eau, ou verse un seau dans un corps",
                Lack::Parts => "Chaudière à finir : clic droit sur son foyer",
            });
            self.players.set_acting(acting);
        }
    }
}
