//! Le **contrôleur** : un personnage posé dans une voiture. Ce n'est pas un habitant qui marche,
//! c'est un bloc, mais le train qui l'emporte y gagne deux choses :
//!
//! - un train en horaire annonce à qui est près de lui la gare où il arrive, puis la suivante ;
//! - un train sans horaire ni conducteur répond au sifflet d'appel : le contrôleur le mène à la
//!   gare, l'y garde le temps d'embarquer, puis le rend. Cet horaire de passage ne se sauvegarde
//!   pas, et quiconque prend le poste de conduite le congédie.

use engine_voxel::{BlockAccess, GridId, ItemStack, SubGrids, TRAIN_CONTROLS};
use glam::IVec3;

use super::schedule::{Timetable, status_line};
use super::{Railway, driving};
use crate::server::VoxelServer;
use crate::vehicles::trains::route_of;

/// Le comportement d'un contrôleur.
pub const TRAIN_CONDUCTOR: &str = "core:train_conductor";
/// Jusqu'où ses annonces portent, depuis une voiture de son train.
const EARSHOT: f32 = 24.0;

/// La première case d'une voiture qui a ce comportement.
fn cell_of(grids: &SubGrids, car: GridId, behavior: &str) -> Option<IVec3> {
    let grid = grids.get(car)?.borrow();
    grid.cells()
        .filter(|&cell| grid.registry().def(grid.block(cell)).behavior.as_deref() == Some(behavior))
        .min_by_key(IVec3::to_array)
}

/// Le train de `car` emporte-t-il un contrôleur ?
fn has_conductor(grids: &SubGrids, car: GridId) -> bool {
    driving::train_of(grids, car)
        .cars
        .iter()
        .any(|&(id, _)| cell_of(grids, id, TRAIN_CONDUCTOR).is_some())
}

impl VoxelServer {
    /// Les trains sans horaire ni conducteur qu'un contrôleur peut mener : pour chacun, la
    /// voiture de son poste de conduite et le côté où ce poste regarde.
    pub(super) fn idle_conducted_trains(&self) -> Vec<(GridId, f32)> {
        let subs = self.mods.subgrids.borrow();
        let Some(railway) = self.ecs.get_resource::<Railway>() else {
            return Vec::new();
        };
        let mut seen = std::collections::HashSet::new();
        let mut found = Vec::new();
        for id in subs.ids() {
            if seen.contains(&id) || cell_of(&subs, id, TRAIN_CONDUCTOR).is_none() {
                continue;
            }
            let train = driving::train_of(&subs, id);
            seen.extend(train.cars.iter().map(|c| c.0));
            let busy = train.cars.iter().any(|c| {
                railway.timetables.contains_key(&c.0.0) || railway.drivers.contains_key(&c.0)
            });
            if busy {
                continue;
            }
            let post = train.cars.iter().find_map(|&(car, _)| {
                let cell = cell_of(&subs, car, TRAIN_CONTROLS)?;
                Some((car, self.post_sign(car, cell)?))
            });
            found.extend(post);
        }
        found
    }

    /// Confie le train de `car` à son contrôleur, le temps d'un appel.
    pub(super) fn hire_conductor(&mut self, car: GridId, sign: f32) {
        let sheet = ItemStack {
            item: String::new(),
            count: 0,
            damage: 0,
        };
        let timetable = Timetable {
            guest: true,
            ..Timetable::new(sheet, sign)
        };
        self.ecs
            .resource_mut::<Railway>()
            .timetables
            .insert(car.0, timetable);
    }

    /// Congédie le contrôleur qui menait le train de `car`, s'il y en avait un à la manœuvre.
    pub(crate) fn dismiss_conductor(&mut self, car: GridId) {
        let Some(held) = self.timetable_of(car) else {
            return;
        };
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        if railway.timetables.get(&held.0).is_some_and(|t| t.guest) {
            railway.timetables.remove(&held.0);
            railway.orders.remove(&held);
        }
    }

    /// Les contrôleurs dont la course est finie rendent leur train.
    pub(super) fn retire_conductors(&mut self) {
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        let railway = &mut *railway;
        let orders = &mut railway.orders;
        railway.timetables.retain(|&car, t| {
            let done = t.guest && t.call.is_none();
            if done {
                orders.remove(&GridId(car));
            }
            !done
        });
    }

    /// Un train en horaire vient d'arriver à quai (`arrived`) ou d'en partir : son contrôleur
    /// le dit à qui est près.
    pub(super) fn announce_halt(&mut self, car: GridId, arrived: bool) {
        let message = {
            let subs = self.mods.subgrids.borrow();
            if !has_conductor(&subs, car) {
                return;
            }
            let Some(railway) = self.ecs.get_resource::<Railway>() else {
                return;
            };
            let Some(timetable) = railway.timetables.get(&car.0) else {
                return;
            };
            let stops = route_of(timetable.sheet.damage).stops;
            let planned = stops.get(timetable.stop % stops.len().max(1));
            let name = timetable
                .call
                .as_deref()
                .or_else(|| planned.map(|s| s.station.as_str()));
            match name {
                Some(name) if arrived => format!("Contrôleur : {name}, tout le monde peut monter"),
                Some(name) => format!("Contrôleur : attention au départ, prochain arrêt {name}"),
                None => "Contrôleur : terminus".to_string(),
            }
        };
        let positions: Vec<_> = {
            let subs = self.mods.subgrids.borrow();
            driving::train_of(&subs, car)
                .cars
                .iter()
                .filter_map(|&(id, _)| Some(subs.get(id)?.borrow().position))
                .collect()
        };
        let near: Vec<_> = self
            .players
            .iter()
            .filter(|p| {
                let eye = crate::player::eye(&self.ecs, p.entity, 1.0);
                positions.iter().any(|at| at.distance(eye) < EARSHOT)
            })
            .map(|p| p.id)
            .collect();
        for player in near {
            let acting = self.players.set_acting(Some(player));
            self.toast(&message);
            self.players.set_acting(acting);
        }
    }

    /// Un clic droit sur le contrôleur d'une voiture : il dit où va le train.
    pub(crate) fn use_car_conductor(&mut self, car: GridId, pos: IVec3) -> bool {
        {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(car).map(std::cell::RefCell::borrow) else {
                return false;
            };
            if grid.registry().def(grid.block(pos)).behavior.as_deref() != Some(TRAIN_CONDUCTOR) {
                return false;
            }
        }
        let status = self.timetable_of(car).and_then(|held| {
            let railway = self.ecs.get_resource::<Railway>()?;
            railway.timetables.get(&held.0).map(status_line)
        });
        self.punch();
        self.toast(&match status {
            Some(status) => format!("Contrôleur : {status}"),
            None => "Contrôleur : à votre service, sifflez-moi depuis une gare".to_string(),
        });
        true
    }
}
