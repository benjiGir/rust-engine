//! La **plaque tournante** (voir `engine_voxel` : `track/car/turntable.rs`) : un palier sous le
//! milieu d'une ligne droite de tronçons, le plateau. Il pivote d'un cran de 45° :
//!
//! - au clic droit, mains vides, sur le palier ou un rail du plateau (accroupi : dans l'autre sens) ;
//! - par un aiguilleur posé près du plateau, au clic ou au signal ;
//! - à chaque signal reçu par le palier.
//!
//! Il ne tourne que si la voiture qui s'y trouve y tient tout entière, arrêtée et détachée, et si
//! rien ne gêne son débattement. Les tronçons et la place de la voiture sur la voie changent
//! aussitôt (une sauvegarde en pleine rotation reste juste) ; la caisse, elle, met deux secondes
//! à les rejoindre, avec ses passagers.

use std::f32::consts::{FRAC_PI_4, PI, TAU};

use engine_voxel::{
    BlockAccess, BlockId, CarEnd, GridId, Heading, SubGrid, TURNTABLE, TrainCar, passable,
    plate_cells, plate_reach, received_power, track_axis, track_entity, track_links,
};
use glam::{IVec3, Vec2, Vec3};

use super::Railway;
use super::driving::contact::occupied;
use crate::server::VoxelServer;

/// Le drapeau du signal, dans le premier octet de l'entité du palier ; viennent ensuite l'axe
/// quitté, l'axe pris et un compteur de crans, que la fenêtre anime.
const POWERED: u8 = 2;
/// La durée d'un cran, en secondes.
pub const TURN_SECONDS: f32 = 2.0;
/// Jusqu'où les blocs d'une voiture peuvent s'écarter du milieu, le long du plateau.
const HALF_LENGTH: f32 = 4.1;
/// En combien de poses on vérifie le débattement d'un cran.
const SAMPLES: u32 = 9;
const SOUND: &str = "core:place_metal";

/// Un plateau en train de tourner.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Turning {
    pivot: IVec3,
    middle: Vec3,
    /// La voiture emportée, avec sa place d'arrivée.
    car: Option<(GridId, Vec3, f32)>,
    /// Ce qu'il reste à tourner, en radians, positif dans le sens des crans.
    left: f32,
}

/// Fait tourner `point` autour de la verticale de `middle`.
fn swung(point: Vec3, middle: Vec3, angle: f32) -> Vec3 {
    let turned = Vec2::from_angle(angle).rotate(Vec2::new(point.x - middle.x, point.z - middle.z));
    Vec3::new(middle.x + turned.x, point.y, middle.z + turned.y)
}

fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

impl Railway {
    /// Pose la voiture `id` là où son plateau l'a amenée. `None` : aucun plateau ne l'emporte ;
    /// sinon l'angle dont elle vient de tourner.
    pub(crate) fn swing(&self, id: GridId, grid: &mut SubGrid, dt: f32) -> Option<f32> {
        let turning = self
            .turning
            .iter()
            .find(|t| t.car.is_some_and(|c| c.0 == id))?;
        let (_, position, yaw) = turning.car?;
        let before = (grid.position, grid.yaw);
        grid.position = swung(position, turning.middle, -turning.left);
        grid.yaw = wrap(yaw - turning.left);
        let turned = wrap(grid.yaw - before.1);
        let dt = dt.max(1e-6);
        grid.velocity = (grid.position - before.0) / dt;
        grid.yaw_rate = turned / dt;
        Some(turned)
    }
}

impl VoxelServer {
    fn is_turntable(&self, pos: IVec3) -> bool {
        let block = self.streamer().world().block(pos);
        self.registry.def(block).behavior.as_deref() == Some(TURNTABLE)
    }

    /// Le palier du plateau dont `track` est un tronçon.
    pub(crate) fn turntable_under(&self, track: IVec3) -> Option<IVec3> {
        let axis = {
            let streamer = self.streamer();
            track_axis(&self.registry, streamer.world().block(track))?
        };
        plate_cells(track, axis)
            .map(|cell| cell - IVec3::Y)
            .find(|&pivot| self.is_turntable(pivot))
    }

    /// Un clic droit sur un palier, ou mains vides sur un rail de son plateau : un cran, dans
    /// l'autre sens accroupi.
    pub(crate) fn use_turntable(&mut self, sneaking: bool) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let pivot = if self.is_turntable(hit.block_pos) {
            Some(hit.block_pos)
        } else if self.players.me().inventory.selected_item().is_none() {
            self.turntable_under(hit.block_pos)
        } else {
            None
        };
        let Some(pivot) = pivot else {
            return false;
        };
        self.punch();
        self.turn_and_tell(pivot, if sneaking { -1 } else { 1 });
        true
    }

    /// Le palier en `pos` a été posé ou un de ses voisins a changé : un signal qui arrive le fait
    /// tourner d'un cran.
    pub(crate) fn watch_turntable(&mut self, pos: IVec3) {
        if !self.is_turntable(pos) {
            return;
        }
        let powered = received_power(&*self.streamer(), pos) > 0;
        let mut data = self.pivot_data(pos);
        if powered == (data[0] & POWERED != 0) {
            return;
        }
        data[0] ^= POWERED;
        self.set_pivot_data(pos, data);
        if powered {
            self.turn_and_tell(pos, 1);
        }
    }

    pub(crate) fn turn_and_tell(&mut self, pivot: IVec3, way: i32) {
        match self.turn_table(pivot, way) {
            Ok(()) => {
                self.sound_at(SOUND, pivot.as_vec3() + Vec3::new(0.5, 1.5, 0.5));
                self.toast("La plaque tourne");
            }
            Err(why) => self.toast(&why),
        }
    }

    fn pivot_data(&self, pos: IVec3) -> [u8; 4] {
        let streamer = self.streamer();
        let mut data = [0; 4];
        if let Some(entity) = streamer.block_entity(pos) {
            for (slot, &byte) in data.iter_mut().zip(&entity.data) {
                *slot = byte;
            }
        }
        data
    }

    fn set_pivot_data(&mut self, pos: IVec3, data: [u8; 4]) {
        if let Some(entity) = self.streamer_mut().ensure_block_entity(pos) {
            entity.data = data.to_vec();
        }
    }

    /// Fait tourner le plateau du palier `pivot` d'un cran : `way` vaut 1 ou -1.
    pub(crate) fn turn_table(&mut self, pivot: IVec3, way: i32) -> Result<(), String> {
        let busy = self
            .ecs
            .get_resource::<Railway>()
            .is_some_and(|r| r.turning.iter().any(|t| t.pivot == pivot));
        if busy {
            return Err("La plaque tourne déjà".to_string());
        }
        let center = pivot + IVec3::Y;
        let middle = center.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
        let (track, axis) = {
            let streamer = self.streamer();
            let block = streamer.world().block(center);
            let axis =
                track_axis(&self.registry, block).ok_or("Pose une voie droite sur le palier")?;
            (self.registry.base(block), axis)
        };
        let next = (i32::from(axis) + way).rem_euclid(4) as u8;
        let old: Vec<IVec3> = plate_cells(center, axis).collect();
        let new: Vec<IVec3> = plate_cells(center, next).collect();
        {
            let streamer = self.streamer();
            let whole = old.iter().all(|&cell| {
                let block = streamer.world().block(cell);
                self.registry.base(block) == track
                    && track_axis(&self.registry, block) == Some(axis)
                    && track_links(streamer.block_entity(cell)).is_empty()
            });
            if !whole {
                return Err(format!(
                    "Plateau incomplet : {} voies droites alignées, le palier sous celle du milieu",
                    2 * plate_reach(axis) + 1
                ));
            }
            let free = new
                .iter()
                .filter(|&&cell| cell != center)
                .all(|&cell| streamer.world().block(cell).is_air());
            if !free {
                return Err("Quelque chose occupe la place du plateau tourné".to_string());
            }
        }
        let carried = self.car_on_plate(middle, &old)?;
        let angle = way as f32 * FRAC_PI_4;
        let car = match carried {
            Some(id) => Some(self.carry(id, center, middle, way, &old, &new)?),
            None => None,
        };
        // Les tronçons d'abord retirés, puis reposés dans le nouvel axe.
        for &cell in old.iter().filter(|&&cell| cell != center) {
            self.lay_plate(cell, BlockId::AIR);
        }
        let laid = self.registry.variant(track, &[next]);
        for &cell in &new {
            self.lay_plate(cell, laid);
        }
        let mut data = self.pivot_data(pivot);
        data = [data[0], axis, next, data[3].wrapping_add(1)];
        self.set_pivot_data(pivot, data);
        let mut railway = self.ecs.resource_mut::<Railway>();
        // La manette revient au point mort : la locomotive ne repart pas d'elle-même.
        let driver = car
            .and_then(|(id, ..): (GridId, Vec3, f32)| railway.drivers.get(&id))
            .map(|d| d.player);
        if let Some(player) = driver {
            railway.inputs.remove(&player);
        }
        railway.turning.push(Turning {
            pivot,
            middle,
            car,
            left: angle,
        });
        Ok(())
    }

    fn lay_plate(&mut self, cell: IVec3, block: BlockId) {
        {
            let mut streamer = self.streamer_mut();
            streamer.set_block(cell, block);
            if !block.is_air() {
                streamer.set_block_entity(cell, Some(track_entity(&[])));
            }
        }
        self.after_edit(cell);
        self.observe_track(cell);
    }

    /// La voiture qui roule sur le plateau, si elle y est seule, entière, arrêtée et détachée.
    fn car_on_plate(&self, middle: Vec3, plate: &[IVec3]) -> Result<Option<GridId>, String> {
        let subs = self.mods.subgrids.borrow();
        let mut found = None;
        for id in subs.ids() {
            let Some(grid) = subs.get(id).map(std::cell::RefCell::borrow) else {
                continue;
            };
            let Some(rail) = grid.rail.as_ref() else {
                continue;
            };
            let runs: Vec<_> = rail.covered(0.0, 0.0).collect();
            let on = |cell| plate.contains(&cell);
            if !runs.iter().any(|run| on(run.cell)) {
                continue;
            }
            let (_, toward) = rail.offsets_from(middle);
            let along = toward.unit();
            let inside = runs.iter().all(|run| run.link.is_none() && on(run.cell))
                && grid.cells().all(|cell| {
                    let at = grid.to_world(cell.as_vec3() + Vec3::splat(0.5));
                    Vec2::new(at.x - middle.x, at.z - middle.z).dot(along).abs() <= HALF_LENGTH
                });
            if !inside {
                return Err("La voiture ne tient pas tout entière sur le plateau".to_string());
            }
            if rail.speed.abs() > 0.01 {
                return Err("La voiture doit être arrêtée".to_string());
            }
            let coupled = [false, true]
                .into_iter()
                .any(|front| subs.couplings.at(CarEnd { car: id, front }).is_some());
            if coupled {
                return Err("Détache la voiture : le plateau n'en tourne qu'une".to_string());
            }
            if found.replace(id).is_some() {
                return Err("Une seule voiture à la fois sur le plateau".to_string());
            }
        }
        Ok(found)
    }

    /// Passe la voiture `id` sur la ligne du plateau tourné, après avoir vérifié que rien ne gêne
    /// son débattement. Sa caisse ne bouge pas encore.
    fn carry(
        &mut self,
        id: GridId,
        center: IVec3,
        middle: Vec3,
        way: i32,
        old: &[IVec3],
        new: &[IVec3],
    ) -> Result<(GridId, Vec3, f32), String> {
        let shared = self.mods.subgrids.clone();
        let subs = shared.borrow();
        let cell = subs.get(id).ok_or("voiture disparue")?;
        let turned = {
            let grid = cell.borrow();
            let streamer = self.streamer();
            let blocked = (1..=SAMPLES).any(|sample| {
                let angle = way as f32 * FRAC_PI_4 * sample as f32 / SAMPLES as f32;
                grid.cells().any(|local| {
                    [
                        (0.5, 0.5),
                        (0.15, 0.15),
                        (0.85, 0.15),
                        (0.15, 0.85),
                        (0.85, 0.85),
                    ]
                    .into_iter()
                    .any(|(x, z)| {
                        let at = grid.to_world(local.as_vec3() + Vec3::new(x, 0.5, z));
                        let at = swung(at, middle, angle);
                        let block = at.floor().as_ivec3();
                        let found = streamer.world().block(block);
                        let wall = !old.contains(&block)
                            && !new.contains(&block)
                            && !passable(self.registry.def(found), found);
                        wall || subs.ids().into_iter().any(|other| {
                            other != id
                                && subs.get(other).is_some_and(|g| occupied(&g.borrow(), at))
                        })
                    })
                })
            });
            if blocked {
                return Err("Quelque chose gêne : la voiture ne peut pas tourner".to_string());
            }
            let rail = grid.rail.as_ref().ok_or("voiture sortie de la voie")?;
            let (offsets, toward) = rail.offsets_from(middle);
            let toward = Heading::new((i32::from(toward.index()) + way).rem_euclid(8) as u8);
            TrainCar::on_plate(center, toward, offsets)
                .ok_or("Les bogies ne tiennent pas sur le plateau tourné")?
        };
        let mut grid = cell.borrow_mut();
        let place = turned.place(grid.nose);
        grid.swivel = place.swivel;
        grid.rail = Some(Box::new(turned));
        Ok((id, place.position, place.yaw))
    }

    /// À chaque pas : les plateaux avancent dans leur cran.
    pub(crate) fn run_turntables(&mut self, dt: f32) {
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        // Un cran fini a eu un pas entier pour poser sa voiture.
        railway.turning.retain(|t| t.left != 0.0);
        let most = FRAC_PI_4 / TURN_SECONDS * dt;
        for turning in &mut railway.turning {
            turning.left -= turning.left.clamp(-most, most);
            if turning.left.abs() < 1e-4 {
                turning.left = 0.0;
            }
        }
    }
}
