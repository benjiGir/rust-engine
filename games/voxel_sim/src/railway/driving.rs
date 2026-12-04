//! Rouler : la vitesse des trains, leur conducteur, leurs arrêts. Une voiture seule est un train
//! d'une voiture.

pub mod cab;
pub(crate) mod contact;
pub(crate) mod derail;
pub(crate) mod dials;
pub mod dynamics;
pub(crate) mod handbrake;
mod run_over;

use std::cell::RefMut;
use std::collections::HashMap;

use engine_voxel::{
    ChunkStreamer, Consist, GridId, Steering, SubGrid, SubGrids, TRAIN_CONTROLS, TrainMember,
    drive_train,
};

use contact::Knock;
pub use dynamics::{Pull, next_speed};

use super::{Driver, Railway};
use crate::components::{Driving, OnGrid};
use crate::player::players::PlayerId;
use crate::server::VoxelServer;
use crate::server::screens::Screen;

/// La plus grande vitesse d'une voiture, en blocs par seconde.
pub const TOP_SPEED: f32 = 8.0;
/// Ce qu'un train léger gagne par seconde quand on le pousse.
const ACCELERATION: f32 = 2.0;
/// Ce qu'il perd par seconde quand on freine (la commande à contresens).
const BRAKING: f32 = 5.0;
/// Ce qu'il perd par seconde quand on lâche la commande.
const COASTING: f32 = 3.0;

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

/// Un pas du train de la voiture `car`. Renvoie l'angle dont chacune de ses voitures a tourné ;
/// ses chocs et ses attelages qui claquent vont dans `knocks`.
pub(crate) fn step(
    streamer: &ChunkStreamer,
    grids: &SubGrids,
    railway: Option<&Railway>,
    car: GridId,
    dt: f32,
    knocks: &mut Vec<Knock>,
) -> Vec<(GridId, f32)> {
    let train = train_of(grids, car);
    // Un train en horaire obéit au pilote, les autres à leur conducteur.
    let order = railway.and_then(|r| {
        train
            .cars
            .iter()
            .find_map(|&(id, flipped)| Some((r.orders.get(&id)?, flipped)))
    });
    // Sa masse et la pente, comptées vers sa tête.
    let pull = railway.map_or_else(
        || dynamics::pull_of(grids, &train, &Default::default()),
        |r| r.pull(grids, &train),
    );
    // Un train dont les chaudières sont éteintes ne tire plus.
    let dry = railway.is_some_and(|r| train.cars.iter().any(|c| r.dry.contains_key(&c.0)));
    let current = train_speed(grids, &train);
    let (speed, steering) = match order {
        Some((order, flipped)) => {
            let sense = if flipped { -1.0 } else { 1.0 };
            let speed = if dry {
                dynamics::unattended(current, pull, dt)
            } else {
                order.speed * sense
            };
            (speed, order.steering())
        }
        None => {
            let command = railway.and_then(|r| r.command_of(&train));
            let (speed, steer) = match command {
                Some(c) => (
                    cab::driven(current, c.lever, c.braking, dry, pull, dt),
                    c.steer,
                ),
                None => (dynamics::unattended(current, pull, dt), 0.0),
            };
            // La gauche et la droite du conducteur s'inversent quand il roule à reculons.
            let facing = railway.map_or(1.0, |r| r.facing(&train));
            (speed, Steering::Turn(steer * (speed * facing).signum()))
        }
    };
    // Un frein à main serré retient tout le train.
    let speed = if handbrake::engaged(grids, &train) {
        dynamics::brake(current, pull, dt)
    } else {
        speed
    };
    // Une draisine ne va qu'à la force des jambes.
    let speed = super::handcar::pedalled(grids, &train, speed);
    // Un heurtoir devant : il ralentit avant le contact.
    let speed = super::buffers::approach(streamer, grids, &train, pull, speed);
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
                contact::occupied(&other, point)
            })
    };
    let sections = |cell| engine_voxel::section_at(streamer, cell);
    let mut play = grids.couplings.play(&train);
    let done = drive_train(
        &mut members,
        &train.reaches,
        &mut play,
        speed,
        steering,
        &sections,
        &solid,
        dt,
    );
    grids.couplings.set_play(&train, &play);
    let own = |index: usize| {
        let (car, flipped) = train.cars[index];
        (car, if flipped { -speed } else { speed })
    };
    // La voie qui manque sous un bogie, ou devant le train.
    let fast = speed.abs() >= derail::END_SPEED;
    let ran_out = done.stopped && done.hit.is_none();
    let broken = members.iter().position(|m| {
        m.grid.rail.as_ref().is_some_and(|rail| {
            [false, true].into_iter().any(|front| {
                rail.head(front)
                    .is_some_and(|(run, _)| run.link.is_none() && sections(run.cell).is_none())
            })
        })
    });
    let leader = if speed > 0.0 {
        0
    } else {
        members.len().saturating_sub(1)
    };
    if fast
        && !members.is_empty()
        && let Some(index) = broken.or(ran_out.then_some(leader))
    {
        let (car, speed) = own(index);
        knocks.push(Knock::OffTrack { car, speed });
    }
    // Un train en horaire connaît sa ligne : il ne verse pas dans les courbes.
    if !done.stopped && order.is_none() {
        for (index, member) in members.iter().enumerate() {
            let yaw_rate = member.grid.yaw_rate;
            if (yaw_rate * speed).abs() > derail::LATERAL {
                let (car, speed) = own(index);
                knocks.push(Knock::Lean {
                    car,
                    speed,
                    yaw_rate,
                });
            }
        }
    }
    if let Some((index, point)) = done.hit {
        let (car, flipped) = train.cars[index];
        knocks.push(Knock::Hit {
            car,
            speed: if flipped { -speed } else { speed },
            point,
        });
    }
    knocks.extend(
        done.clanks
            .iter()
            .filter_map(|&index| Some(Knock::Clank(members.get(index)?.grid.position))),
    );
    train.cars.iter().map(|c| c.0).zip(done.turned).collect()
}

/// Ce que tient un conducteur.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Command {
    pub lever: f32,
    pub steer: f32,
    pub braking: bool,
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

    /// La commande du conducteur du train, s'il en a un : la manette comptée vers la tête.
    pub(crate) fn command_of(&self, train: &Consist) -> Option<Command> {
        let (driver, facing) = self.driver_of(train)?;
        let of = |held: &HashMap<PlayerId, f32>| held.get(&driver.player).copied().unwrap_or(0.0);
        Some(Command {
            lever: facing * of(&self.inputs),
            steer: of(&self.turns),
            braking: self.braking.contains(&driver.player),
        })
    }

    /// La manette du train, comptée vers sa tête, et le côté que demande son conducteur.
    pub(crate) fn commands(&self, train: &Consist) -> (f32, f32) {
        self.command_of(train)
            .map_or((0.0, 0.0), |c| (c.lever, c.steer))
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
    /// Le joueur lâche les commandes qu'il tient.
    pub(crate) fn release_controls(&mut self, player: PlayerId) {
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        let Some(id) = railway.driven_by(player) else {
            return;
        };
        railway.drivers.remove(&id);
        railway.braking.remove(&player);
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
        let weight = self.train_weight(id);
        self.release_controls(player);
        let mut railway = self.ecs.resource_mut::<Railway>();
        railway.drivers.insert(
            id,
            Driver {
                player,
                sign,
                controls: local,
            },
        );
        railway.inputs.remove(&player);
        railway.turns.remove(&player);
        railway.braking.remove(&player);
        drop(railway);
        self.ecs.insert(entity, Driving);
        self.toast(&format!(
            "Aux commandes (train de {weight:.0} de poids) : avancer et reculer poussent la \
             manette d'un cran, accroupi freine ; clic droit sur le poste pour lâcher",
        ));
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
