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

use std::collections::HashSet;

use engine_voxel::{BlockAccess, GridId, SubGrids};
use glam::IVec3;

use super::{Railway, cargo, driving};
use crate::server::VoxelServer;

/// Le comportement d'une chaudière.
pub const TRAIN_BOILER: &str = "core:train_boiler";
/// La part du feu qu'on brûle à l'arrêt.
const PILOT: f32 = 0.1;
/// Les ticks des machines par seconde (la durée d'un combustible est en ticks).
const TICKS_PER_SECOND: f32 = 20.0;
/// Tous les combien de pas le conducteur d'un train éteint est averti.
const REMINDER: u64 = 180;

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

/// Les chaudières d'une voiture, par ordre de case.
fn boilers_of(grid: &engine_voxel::SubGrid) -> Vec<IVec3> {
    let mut found: Vec<IVec3> = grid
        .cells()
        .filter(|&cell| {
            grid.registry().def(grid.block(cell)).behavior.as_deref() == Some(TRAIN_BOILER)
        })
        .collect();
    found.sort_unstable_by_key(IVec3::to_array);
    found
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
                    Some(boilers_of(&grid).into_iter().map(move |cell| (car, cell)))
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
            && let Some(fuel) = self.take_fuel(grids, train)
        {
            left += fuel;
        }
        set_reserve(&mut cell_grid.borrow_mut(), cell, left);
        left > 0.0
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
            self.toast("Plus de vapeur : mets du combustible dans un coffre du train");
            self.players.set_acting(acting);
        }
    }
}
