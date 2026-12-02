//! Rouler : la vitesse des trains, leur conducteur, leurs arrêts. Une voiture seule est un train
//! d'une voiture.

use std::cell::RefMut;
use std::collections::HashMap;

use engine_voxel::{
    ChunkStreamer, Consist, GridId, Steering, SubGrid, SubGrids, TRAIN_CONTROLS, TrainMember,
    drive_train,
};

use super::{Driver, Railway};
use crate::components::{Driving, OnGrid};
use crate::player::players::PlayerId;
use crate::server::VoxelServer;
use crate::server::screens::Screen;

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

/// Les voitures du train de `car` qui roulent encore sur la voie.
pub(crate) fn train_of(grids: &SubGrids, car: GridId) -> Consist {
    let mut train = grids.couplings.train(car);
    let whole = train
        .cars
        .iter()
        .all(|c| grids.get(c.0).is_some_and(|g| g.borrow().rail.is_some()));
    if !whole {
        train = Consist {
            cars: vec![(car, false)],
            reaches: Vec::new(),
        };
    }
    train
}

/// La vitesse du train, en blocs par seconde, positive vers sa tête.
pub(crate) fn train_speed(grids: &SubGrids, train: &Consist) -> f32 {
    train
        .cars
        .iter()
        .filter_map(|&(id, flipped)| {
            let speed = grids.get(id)?.borrow().rail.as_ref()?.speed;
            Some(if flipped { -speed } else { speed })
        })
        .fold(0.0, |best: f32, speed| {
            if speed.abs() > best.abs() {
                speed
            } else {
                best
            }
        })
}

/// Un pas du train de la voiture `car`. Renvoie l'angle dont chacune de ses voitures a tourné.
pub(crate) fn step(
    streamer: &ChunkStreamer,
    grids: &SubGrids,
    railway: Option<&Railway>,
    car: GridId,
    dt: f32,
) -> Vec<(GridId, f32)> {
    let train = train_of(grids, car);
    // Un train en horaire obéit au pilote, les autres à leur conducteur.
    let order = railway.and_then(|r| {
        train
            .cars
            .iter()
            .find_map(|&(id, flipped)| Some((r.orders.get(&id)?, flipped)))
    });
    let (speed, steering) = match order {
        Some((order, flipped)) => {
            let sense = if flipped { -1.0 } else { 1.0 };
            (order.speed * sense, order.steering())
        }
        None => {
            let (throttle, steer) = railway.map_or((0.0, 0.0), |r| r.commands(&train));
            let speed = next_speed(train_speed(grids, &train), throttle, dt);
            // La gauche et la droite du conducteur s'inversent quand il roule à reculons.
            let facing = railway.map_or(1.0, |r| r.facing(&train));
            (speed, Steering::Turn(steer * (speed * facing).signum()))
        }
    };
    // Un train dont les chaudières sont éteintes ne fait que freiner.
    let speed = if railway.is_some_and(|r| train.cars.iter().any(|c| r.dry.contains(&c.0))) {
        next_speed(train_speed(grids, &train), 0.0, dt)
    } else {
        speed
    };
    // Une draisine ne va qu'à la force des jambes.
    let speed = super::handcar::pedalled(grids, &train, speed);
    // Un heurtoir devant : il ralentit avant le contact.
    let speed = super::buffers::approach(streamer, grids, &train, speed);
    let mut guards: Vec<RefMut<SubGrid>> = train
        .cars
        .iter()
        .filter_map(|c| Some(grids.get(c.0)?.borrow_mut()))
        .collect();
    let mut members: Vec<TrainMember> = guards
        .iter_mut()
        .zip(&train.cars)
        .map(|(grid, &(_, flipped))| TrainMember { grid, flipped })
        .collect();
    let others: Vec<GridId> = grids
        .ids()
        .into_iter()
        .filter(|&other| train.place_of(other).is_none())
        .collect();
    let solid = |point: glam::Vec3| {
        let cell = point.floor().as_ivec3();
        streamer.world().is_solid(cell)
            || others.iter().any(|&other| {
                let other = grids.get(other).expect("identifiant connu").borrow();
                let local = other.to_local(point).floor().as_ivec3();
                other.world().is_solid(local)
            })
    };
    let sections = |cell| engine_voxel::section_at(streamer, cell);
    let done = drive_train(
        &mut members,
        &train.reaches,
        speed,
        steering,
        &sections,
        &solid,
        dt,
    );
    train.cars.iter().map(|c| c.0).zip(done.turned).collect()
}

impl Railway {
    /// Le conducteur du train : le premier de ses voitures, avec sa place et le sens de son poste
    /// par rapport à la tête.
    fn driver_of(&self, train: &Consist) -> Option<(Driver, f32)> {
        train.cars.iter().find_map(|&(id, flipped)| {
            let driver = *self.drivers.get(&id)?;
            let facing = if flipped { -driver.sign } else { driver.sign };
            Some((driver, facing))
        })
    }

    /// La commande du train, comptée vers sa tête, et le côté que demande son conducteur.
    pub(crate) fn commands(&self, train: &Consist) -> (f32, f32) {
        self.driver_of(train)
            .map_or((0.0, 0.0), |(driver, facing)| {
                let of = |held: &HashMap<PlayerId, f32>| {
                    held.get(&driver.player).copied().unwrap_or(0.0)
                };
                (facing * of(&self.inputs), of(&self.turns))
            })
    }

    /// `1` quand le conducteur regarde vers la tête du train, `-1` vers sa queue.
    pub(crate) fn facing(&self, train: &Consist) -> f32 {
        self.driver_of(train).map_or(1.0, |d| d.1)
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
        railway.turns.remove(&player);
        drop(railway);
        if let Some(entity) = self.players.get(player).map(|p| p.entity) {
            self.ecs.remove::<Driving>(entity);
        }
    }

    /// Un clic droit sur le poste de conduite `local` de la voiture `id` : le prendre ou le
    /// lâcher.
    pub(crate) fn use_controls(&mut self, id: GridId, local: glam::IVec3) {
        let player = self.players.current_id();
        // Prendre le poste congédie le contrôleur qui menait le train.
        self.dismiss_conductor(id);
        if self.held_timetable().is_some() {
            if let Some(sign) = self.post_sign(id, local) {
                self.install_timetable(id, sign);
            }
            return;
        }
        if let Some(car) = self.timetable_of(id) {
            self.open_screen(Screen::ScheduledTrain(car.0));
            return;
        }
        let cars = train_of(&self.mods.subgrids.borrow(), id).cars;
        let held = self.ecs.get_resource::<Railway>().and_then(|r| {
            cars.iter()
                .find_map(|c| r.drivers.get(&c.0).map(|d| (c.0, d.player)))
        });
        if held == Some((id, player)) {
            self.release_controls(player);
            self.toast("Commandes lâchées");
            return;
        }
        if held.is_some_and(|(_, other)| other != player) {
            self.toast("Quelqu'un conduit déjà ce train");
            return;
        }
        let entity = self.players.me().entity;
        if self.ecs.get::<OnGrid>(entity).is_none_or(|on| on.0 != id) {
            self.toast("Monte à bord pour conduire");
            return;
        }
        let Some(sign) = self.post_sign(id, local) else {
            return;
        };
        self.release_controls(player);
        let mut railway = self.ecs.resource_mut::<Railway>();
        railway.drivers.insert(id, Driver { player, sign });
        railway.inputs.remove(&player);
        railway.turns.remove(&player);
        drop(railway);
        self.ecs.insert(entity, Driving);
        self.toast(
            "Aux commandes : avancer et reculer, gauche et droite aux aiguillages ; \
             clic droit sur le poste pour lâcher",
        );
    }

    /// De quel côté de la voiture `id` regarde le poste de conduite en `local` : `1` vers son
    /// avant, `-1` vers son arrière (`None` : ce n'est pas un poste).
    pub(super) fn post_sign(&self, id: GridId, local: glam::IVec3) -> Option<f32> {
        let subs = self.mods.subgrids.borrow();
        let grid = subs.get(id)?.borrow();
        let def = self.registry.def(grid.world().block(local));
        if def.behavior.as_deref() != Some(TRAIN_CONTROLS) {
            return None;
        }
        // En avant : dos à la face du poste, vers où regarde celui qui s'y tient.
        let forward = engine_voxel::block_facing(def).map_or(grid.nose, |f| -f.as_vec3());
        Some(if forward.dot(grid.nose) < -0.1 {
            -1.0
        } else {
            1.0
        })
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
