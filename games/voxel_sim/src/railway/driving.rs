//! Rouler : la vitesse des voitures, leur conducteur, leurs arrêts.

use engine_voxel::{ChunkStreamer, GridId, SubGrid, SubGrids, TRAIN_CONTROLS, drive_car};

use super::{Driver, Railway};
use crate::components::{Driving, OnGrid};
use crate::player::players::PlayerId;
use crate::server::VoxelServer;

/// La plus grande vitesse d'une voiture, en blocs par seconde.
pub const TOP_SPEED: f32 = 8.0;
/// Ce qu'elle gagne par seconde quand on la pousse.
const ACCELERATION: f32 = 2.0;
/// Ce qu'elle perd par seconde quand on freine (la commande à contresens).
const BRAKING: f32 = 5.0;
/// Ce qu'elle perd par seconde quand on lâche la commande.
const COASTING: f32 = 3.0;

/// La vitesse un pas plus tard, la commande à `throttle` (de -1, en arrière, à 1).
pub fn next_speed(speed: f32, throttle: f32, dt: f32) -> f32 {
    let against = speed != 0.0 && throttle * speed < 0.0;
    let (target, rate) = if throttle == 0.0 {
        (0.0, COASTING)
    } else if against {
        // Elle s'arrête avant de repartir dans l'autre sens.
        (0.0, BRAKING)
    } else {
        (throttle * TOP_SPEED, ACCELERATION)
    };
    speed + (target - speed).clamp(-rate * dt, rate * dt)
}

/// Un pas de la voiture `grid`. Renvoie l'angle dont elle a tourné.
pub(crate) fn step(
    streamer: &ChunkStreamer,
    grids: &SubGrids,
    grid: &mut SubGrid,
    throttle: f32,
    dt: f32,
) -> (f32, bool) {
    let id = grid.id;
    let Some(car) = grid.rail.as_mut() else {
        return (0.0, false);
    };
    car.speed = next_speed(car.speed, throttle, dt);
    let solid = |point: glam::Vec3| {
        let cell = point.floor().as_ivec3();
        streamer.world().is_solid(cell)
            || grids.ids().into_iter().filter(|&o| o != id).any(|other| {
                let other = grids.get(other).expect("identifiant connu").borrow();
                let local = other.to_local(point).floor().as_ivec3();
                other.world().is_solid(local)
            })
    };
    let sections = |cell| engine_voxel::section_at(streamer, cell);
    let done = drive_car(grid, &sections, &solid, dt);
    (done.turned, done.stopped)
}

impl Railway {
    /// La commande de la voiture `id` : celle de son conducteur.
    pub(crate) fn throttle_of(&self, id: GridId) -> f32 {
        self.drivers.get(&id).map_or(0.0, |driver| {
            driver.sign * self.inputs.get(&driver.player).copied().unwrap_or(0.0)
        })
    }

    /// La voiture que conduit le joueur.
    pub fn driven_by(&self, player: PlayerId) -> Option<GridId> {
        self.drivers
            .iter()
            .find_map(|(&id, driver)| (driver.player == player).then_some(id))
    }
}

impl VoxelServer {
    /// La vitesse de la voiture que conduit `player`, en km/h, pour son affichage.
    pub(crate) fn driving_speed(&self, player: PlayerId) -> Option<u8> {
        let id = self.ecs.get_resource::<Railway>()?.driven_by(player)?;
        let subs = self.mods.subgrids.borrow();
        let speed = subs.get(id)?.borrow().rail.as_ref()?.speed;
        Some((speed.abs() * 3.6).round().min(255.0) as u8)
    }

    /// Le joueur lâche les commandes qu'il tient.
    pub(crate) fn release_controls(&mut self, player: PlayerId) {
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        let Some(id) = railway.driven_by(player) else {
            return;
        };
        railway.drivers.remove(&id);
        railway.inputs.remove(&player);
        drop(railway);
        if let Some(entity) = self.players.get(player).map(|p| p.entity) {
            self.ecs.remove::<Driving>(entity);
        }
    }

    /// Un clic droit sur le poste de conduite `local` de la voiture `id` : le prendre ou le
    /// lâcher.
    pub(crate) fn use_controls(&mut self, id: GridId, local: glam::IVec3) {
        let player = self.players.current_id();
        let held = self
            .ecs
            .get_resource::<Railway>()
            .and_then(|r| r.drivers.get(&id).map(|d| d.player));
        if held == Some(player) {
            self.release_controls(player);
            self.toast("Commandes lâchées");
            return;
        }
        if held.is_some() {
            self.toast("Quelqu'un conduit déjà cette voiture");
            return;
        }
        let entity = self.players.me().entity;
        if self.ecs.get::<OnGrid>(entity).is_none_or(|on| on.0 != id) {
            self.toast("Monte à bord pour conduire");
            return;
        }
        let sign = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id).map(std::cell::RefCell::borrow) else {
                return;
            };
            let def = self.registry.def(grid.world().block(local));
            if def.behavior.as_deref() != Some(TRAIN_CONTROLS) {
                return;
            }
            // En avant : dos à la face du poste, vers où regarde celui qui s'y tient.
            let forward = engine_voxel::block_facing(def).map_or(grid.nose, |f| -f.as_vec3());
            if forward.dot(grid.nose) < -0.1 {
                -1.0
            } else {
                1.0
            }
        };
        self.release_controls(player);
        let mut railway = self.ecs.resource_mut::<Railway>();
        railway.drivers.insert(id, Driver { player, sign });
        railway.inputs.remove(&player);
        drop(railway);
        self.ecs.insert(entity, Driving);
        self.toast("Aux commandes : avancer et reculer ; clic droit sur le poste pour lâcher");
    }

    /// Chaque image : les conducteurs partis lâchent leurs commandes.
    pub(crate) fn update_trains(&mut self) {
        let Some(railway) = self.ecs.get_resource::<Railway>() else {
            return;
        };
        let gone: Vec<PlayerId> = railway
            .drivers
            .iter()
            .filter(|&(&id, driver)| {
                let aboard = self.players.get(driver.player).is_some_and(|p| {
                    self.ecs
                        .get::<OnGrid>(p.entity)
                        .is_some_and(|on| on.0 == id)
                });
                !aboard
            })
            .map(|(_, driver)| driver.player)
            .collect();
        drop(railway);
        for player in gone {
            self.release_controls(player);
        }
    }
}
