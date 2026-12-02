//! Le **sifflet d'appel** : un clic droit avec lui sur un panneau de gare fait venir le train en
//! horaire le plus proche, sans conducteur. Il y reste le temps d'embarquer, puis reprend son
//! horaire là où il en était. Un clic en l'air annule les appels.
//!
//! Seul un train en horaire vient : c'est lui qui sait se conduire. L'appel n'est pas
//! sauvegardé.

use engine_voxel::{GridId, HALT, station_name};
use glam::{IVec3, Vec3};

use super::Railway;
use crate::server::VoxelServer;

impl VoxelServer {
    /// Un clic droit, le sifflet d'appel en main.
    pub fn use_call_whistle(&mut self) -> bool {
        let held = self.players.me().inventory.selected_item();
        if !held.is_some_and(|item| self.content.items.get(item).train_call) {
            return false;
        }
        self.punch();
        let halt = self.aim().hit.map(|hit| hit.block_pos).filter(|&pos| {
            let block = self.streamer().world().block(pos);
            self.registry.def(block).behavior.as_deref() == Some(HALT)
        });
        let Some(halt) = halt else {
            self.cancel_calls();
            return true;
        };
        self.observe_track(halt);
        let name = station_name(&*self.streamer(), halt);
        let Some(car) = self.nearest_scheduled(halt.as_vec3() + Vec3::splat(0.5)) else {
            self.toast("Aucun train en horaire à appeler");
            return true;
        };
        self.call_train(car, &name);
        self.sound("core:train_whistle");
        self.toast(&format!("Train n° {} appelé à {name}", car.0));
        true
    }

    /// La voiture qui porte l'horaire du train le plus proche de `at` qui n'a pas déjà été appelé.
    fn nearest_scheduled(&self, at: Vec3) -> Option<GridId> {
        let subs = self.mods.subgrids.borrow();
        let railway = self.ecs.get_resource::<Railway>()?;
        railway
            .timetables
            .iter()
            .filter(|(_, timetable)| timetable.call.is_none())
            .filter_map(|(&car, _)| {
                let grid = subs.get(GridId(car))?.borrow();
                grid.rail.as_ref()?;
                Some((grid.position.distance_squared(at), car))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0).then(a.1.cmp(&b.1)))
            .map(|(_, car)| GridId(car))
    }

    /// Fait venir le train qui porte l'horaire de `car` à la gare `station`.
    pub(crate) fn call_train(&mut self, car: GridId, station: &str) {
        self.interrupt(car, Some(station.to_string()));
    }

    /// Annule tous les appels : les trains reprennent leur horaire.
    fn cancel_calls(&mut self) {
        let called: Vec<GridId> = match self.ecs.get_resource::<Railway>() {
            Some(railway) => railway
                .timetables
                .iter()
                .filter(|(_, timetable)| timetable.call.is_some())
                .map(|(&car, _)| GridId(car))
                .collect(),
            None => Vec::new(),
        };
        if called.is_empty() {
            self.toast("Aucun appel en cours");
            return;
        }
        for car in called {
            self.interrupt(car, None);
        }
        self.toast("Appels annulés");
    }

    /// Change l'appel d'un train : il quitte son quai (portes fermées) ou son chemin, et cherche
    /// le suivant.
    fn interrupt(&mut self, car: GridId, call: Option<String>) {
        let was_waiting = {
            let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
                return;
            };
            let Some(timetable) = railway.timetables.get_mut(&car.0) else {
                return;
            };
            timetable.call = call;
            timetable.plan = None;
            timetable.retry = 0.0;
            timetable.halt = None::<IVec3>;
            timetable.waited.take().is_some()
        };
        if was_waiting {
            self.set_train_doors(car, false);
        }
    }
}
