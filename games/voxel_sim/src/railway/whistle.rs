//! Le **sifflet** des grands trains : au clic, à la touche de saut du conducteur, et au départ
//! d'un train en horaire.

use std::collections::{HashMap, HashSet};

use engine_voxel::{GridId, TRAIN_WHISTLE};
use glam::{IVec3, Vec3};

use super::{Railway, driving};
use crate::components::MoveIntent;
use crate::player::players::PlayerId;
use crate::server::VoxelServer;
use crate::world::sound_ids::TRAIN_WHISTLE as SOUND;

/// Jusqu'où il s'entend, en blocs.
const REACH: f32 = 80.0;
/// Pas de simulation avant qu'un même sifflet puisse siffler de nouveau : le temps de son son.
const BREATH: u64 = 90;

/// Ce que la voie retient des sifflets.
#[derive(Debug, Default)]
pub(crate) struct Whistles {
    /// Quand chaque sifflet a sifflé : sa voiture (`None` : posé au sol) et sa case.
    blown: HashMap<(Option<u32>, [i32; 3]), u64>,
    /// Les conducteurs qui tiennent la touche : un appui ne siffle qu'une fois.
    held: HashSet<PlayerId>,
}

impl VoxelServer {
    /// Fait siffler le sifflet en `cell`, de la voiture `car` ou du sol, entendu de `at`.
    fn blow(&mut self, car: Option<GridId>, cell: IVec3, at: Vec3) {
        let now = self.sim_step;
        let key = (car.map(|c| c.0), cell.to_array());
        let mut railway = self.ecs.resource_mut::<Railway>();
        let last = railway.whistles.blown.get(&key);
        if last.is_some_and(|&last| now < last + BREATH) {
            return;
        }
        railway.whistles.blown.insert(key, now);
        drop(railway);
        self.sound_within(SOUND, at, REACH);
    }

    /// La case est-elle un sifflet dans la voiture (ou la structure) `id` ? Il siffle.
    pub(crate) fn use_car_whistle(&mut self, id: GridId, local: IVec3) -> bool {
        let at = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id).map(std::cell::RefCell::borrow) else {
                return false;
            };
            let def = self.registry.def(grid.world().block(local));
            if def.behavior.as_deref() != Some(TRAIN_WHISTLE) {
                return false;
            }
            grid.to_world(local.as_vec3() + Vec3::splat(0.5))
        };
        self.blow(Some(id), local, at);
        true
    }

    /// Un clic droit sur un sifflet posé au sol.
    pub fn use_whistle(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if self.registry.def(block).behavior.as_deref() != Some(TRAIN_WHISTLE) {
            return false;
        }
        self.punch();
        self.blow(
            None,
            hit.block_pos,
            hit.block_pos.as_vec3() + Vec3::splat(0.5),
        );
        true
    }

    /// Fait siffler le train de la voiture `car`, d'un seul sifflet : le premier trouvé depuis sa
    /// tête. Renvoie faux s'il n'en a pas.
    pub(crate) fn whistle_train(&mut self, car: GridId) -> bool {
        let found = {
            let subs = self.mods.subgrids.borrow();
            driving::train_of(&subs, car)
                .cars
                .iter()
                .find_map(|&(id, _)| {
                    let grid = subs.get(id)?.borrow();
                    let cell = grid
                        .cells()
                        .filter(|&cell| {
                            let def = self.registry.def(grid.world().block(cell));
                            def.behavior.as_deref() == Some(TRAIN_WHISTLE)
                        })
                        .min_by_key(IVec3::to_array)?;
                    Some((id, cell))
                })
        };
        found.is_some_and(|(id, cell)| self.use_car_whistle(id, cell))
    }

    /// Chaque image : un conducteur qui appuie sur la touche de saut fait siffler son train.
    pub(crate) fn update_whistles(&mut self) {
        let Some(railway) = self.ecs.get_resource::<Railway>() else {
            return;
        };
        let drivers: Vec<(GridId, PlayerId)> = railway
            .drivers
            .iter()
            .map(|(&car, driver)| (car, driver.player))
            .collect();
        drop(railway);
        let mut held = HashSet::new();
        let mut pressed = Vec::new();
        for (car, player) in drivers {
            let jumping = self.players.get(player).is_some_and(|p| {
                self.ecs
                    .get::<MoveIntent>(p.entity)
                    .is_some_and(|intent| intent.jump)
            });
            if jumping {
                held.insert(player);
                pressed.push((car, player));
            }
        }
        let before = std::mem::replace(&mut self.ecs.resource_mut::<Railway>().whistles.held, held);
        for (car, player) in pressed {
            if before.contains(&player) {
                continue;
            }
            let acting = self.players.set_acting(Some(player));
            if !self.whistle_train(car) {
                self.toast("Pose un sifflet sur le train pour siffler");
            }
            self.players.set_acting(acting);
        }
    }
}
