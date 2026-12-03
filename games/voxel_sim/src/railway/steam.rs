//! La **chaudière** et le **combustible** : un train qui porte une chaudière ne roule que tant
//! que celle-ci a de la vapeur. Un train sans chaudière roule comme avant.
//!
//! - Une chaudière garde en réserve des secondes de feu, dans l'entité de son bloc (donc dans la
//!   sauvegarde de la voiture). Une seule brûle à la fois par train, la plus petite case d'abord :
//!   les autres sont de rechange.
//! - Quand la réserve est vide, elle prend un combustible dans les coffres du train (ceux du
//!   fourneau : charbon, bois...) et ajoute ses secondes de feu. Plus de combustible, plus de
//!   vapeur : le train freine jusqu'à l'arrêt et ne repart pas.
//! - Elle brûle à plein régime quand le train roule, et à petit feu (veilleuse) quand il est arrêté.
//! - La **lave** des réservoirs du train sert de carburant liquide : elle passe avant les coffres.
//!   Un seau sur un réservoir à bord le remplit ou le vide.

use std::collections::HashSet;

use engine_voxel::{BlockAccess, GridId, SubGrids};
use glam::IVec3;

use super::{Railway, cargo, driving};
use crate::player::inventory;
use crate::server::VoxelServer;
use crate::world::sound_ids as audio;

/// Le comportement d'une chaudière.
pub const TRAIN_BOILER: &str = "core:train_boiler";
/// La part du feu qu'on brûle à l'arrêt.
const PILOT: f32 = 0.1;
/// Les ticks des machines par seconde (la durée d'un combustible est en ticks).
const TICKS_PER_SECOND: f32 = 20.0;
/// Tous les combien de pas le conducteur d'un train éteint est averti.
const REMINDER: u64 = 180;

/// Le comportement d'un réservoir.
const TANK: &str = "core:tank";
/// Les carburants liquides : le fluide et ses secondes de feu par millibucket.
const LIQUID_FUELS: [(&str, f32); 1] = [("core:lava", 1.0)];
/// Combien de millibuckets une chaudière puise d'un coup.
const DOSE: u32 = 100;
/// La contenance d'un seau.
const BUCKET_VOLUME: u32 = 1000;

/// Les secondes de feu qu'il reste dans la chaudière en `cell`.
fn reserve(grid: &engine_voxel::SubGrid, cell: IVec3) -> f32 {
    grid.block_entity(cell)
        .and_then(|e| e.data.get(..4)?.try_into().ok())
        .map_or(0.0, f32::from_le_bytes)
}

fn set_reserve(grid: &mut engine_voxel::SubGrid, cell: IVec3, seconds: f32) {
    if let Some(entity) = grid.ensure_block_entity(cell) {
        entity.data = seconds.max(0.0).to_le_bytes().to_vec();
    }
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
        for cell in cells_of(&grid, TRAIN_BOILER) {
            *left.get_or_insert(0.0) += reserve(&grid, cell);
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

impl VoxelServer {
    /// Un pas : les chaudières brûlent, se rechargent dans les coffres, et les trains qui n'ont
    /// plus de vapeur sont notés (`Railway::dry`).
    pub(crate) fn tend_boilers(&mut self, dt: f32) {
        let shared = self.mods.subgrids.clone();
        let grids = shared.borrow();
        let mut dry: HashSet<GridId> = HashSet::new();
        let mut seen: HashSet<GridId> = HashSet::new();
        for id in grids.ids() {
            if !seen.insert(id) {
                continue;
            }
            let train = driving::train_of(&grids, id);
            seen.extend(train.cars.iter().map(|c| c.0));
            let boilers: Vec<(GridId, IVec3)> = train
                .cars
                .iter()
                .filter_map(|&(car, _)| {
                    let grid = grids.get(car)?.borrow();
                    Some(
                        cells_of(&grid, TRAIN_BOILER)
                            .into_iter()
                            .map(move |cell| (car, cell)),
                    )
                })
                .flatten()
                .collect();
            if boilers.is_empty() {
                continue;
            }
            let rate = if driving::train_speed(&grids, &train) == 0.0 {
                PILOT
            } else {
                1.0
            };
            if !self.burn(&grids, &train, &boilers, dt * rate) {
                dry.extend(train.cars.iter().map(|c| c.0));
            }
        }
        drop(grids);
        {
            let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
                return;
            };
            railway.dry = dry;
        }
        if self.sim_step.is_multiple_of(REMINDER) {
            self.remind_drivers();
        }
    }

    /// Fait brûler `seconds` à la chaudière allumée du train, ou en allume une. `false` : aucune
    /// vapeur (pas de feu ni de combustible).
    fn burn(
        &self,
        grids: &SubGrids,
        train: &engine_voxel::Consist,
        boilers: &[(GridId, IVec3)],
        seconds: f32,
    ) -> bool {
        // La chaudière qui a encore du feu, sinon la première, allumée si on trouve du combustible.
        let lit = boilers.iter().find(|&&(car, cell)| {
            grids
                .get(car)
                .is_some_and(|g| reserve(&g.borrow(), cell) > 0.0)
        });
        let &(car, cell) = lit.unwrap_or(&boilers[0]);
        let Some(cell_grid) = grids.get(car) else {
            return false;
        };
        let mut left = reserve(&cell_grid.borrow(), cell) - seconds;
        if left <= 0.0
            && let Some(fuel) = take_liquid(grids, train).or_else(|| self.take_fuel(grids, train))
        {
            left += fuel;
        }
        set_reserve(&mut cell_grid.borrow_mut(), cell, left);
        left > 0.0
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
            if grid.registry().def(grid.block(pos)).behavior.as_deref() != Some(TANK) {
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
        let players: Vec<_> = {
            let Some(railway) = self.ecs.get_resource::<Railway>() else {
                return;
            };
            railway
                .drivers
                .iter()
                .filter(|(car, _)| railway.dry.contains(car))
                .map(|(_, driver)| driver.player)
                .collect()
        };
        for player in players {
            let acting = self.players.set_acting(Some(player));
            self.toast("Plus de vapeur : mets du charbon ou du bois dans un coffre, ou de la lave dans un réservoir");
            self.players.set_acting(acting);
        }
    }
}
