//! Les **chocs** entre trains, et l'**attelage automatique**.
//!
//! Un train qui en touche un autre lui rend son élan : la quantité de mouvement se conserve, et
//! les masses décident de qui repousse qui. Si les deux bouts qui se touchent portent un
//! attelage automatique et que le contact est doux, les voitures s'accrochent ; plus fort, elles
//! se renvoient. Des tampons à l'un des deux bouts amortissent : on peut accoster plus vite, et le
//! rebond écarte les voitures sans les cogner.
//!
//! Un clic droit sur un attelage fermé tire son levier : le train se coupe là (à l'arrêt, comme
//! avec la barre d'attelage ou le découpleur de voie).

use std::collections::HashSet;

use engine_voxel::{BlockAccess, CarEnd, GridId, SubGrid, SubGrids};
use glam::{IVec3, Vec3};

use super::super::Railway;
use super::derail::Spill;
use super::train_of;
use crate::net::player_view::{Feedback, RailMotion};
use crate::net::protocol::ServerMsg;
use crate::server::VoxelServer;
use crate::world::sound_ids::{TRAIN_BUFFER_HIT, TRAIN_CLANK, TRAIN_COUPLE, TRAIN_RELEASE};

/// Le comportement d'un attelage automatique (ouvert, ou fermé : `<id>_closed`).
pub const TRAIN_AUTO_COUPLER: &str = "core:train_auto_coupler";
/// Le comportement des tampons.
pub const TRAIN_BUFFER: &str = "core:train_buffer";
const CLOSED: &str = "_closed";

/// La plus grande vitesse d'accostage qui accroche, en blocs par seconde.
pub(crate) const COUPLE_SPEED: f32 = 2.0;
/// La même quand des tampons amortissent le choc.
pub(crate) const CUSHIONED_SPEED: f32 = 3.5;
/// La part de la vitesse de rapprochement rendue en rebond, sans tampons et avec.
const REBOUND: f32 = 0.15;
const SPRUNG: f32 = 0.5;
/// En dessous, un choc ne s'entend pas.
const AUDIBLE: f32 = 0.8;
/// En dessous de cet alignement, deux voitures se prennent de travers (un croisement).
const ALIGNED: f32 = 0.5;
/// Un demi-bloc, à peine moins : deux blocs voisins ne se touchent pas.
const HALF: f32 = 0.48;
/// Tous les combien de pas les attelages prennent l'air ouvert ou fermé.
const TEND: u64 = 10;

/// Ce que le mouvement des trains laisse à régler au serveur.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Knock {
    /// La voiture `car`, qui allait à `speed` (vers son avant), a touché quelque chose en `point`.
    Hit {
        car: GridId,
        speed: f32,
        point: Vec3,
    },
    /// Un attelage vient de finir son jeu.
    Clank(Vec3),
    /// La voie manque à la voiture `car`, qui allait vite.
    OffTrack { car: GridId, speed: f32 },
    /// La voiture `car` prend sa courbe trop vite.
    Lean {
        car: GridId,
        speed: f32,
        yaw_rate: f32,
    },
}

/// L'avant de la voiture, à plat, dans le monde.
pub(super) fn nose(grid: &SubGrid) -> Vec3 {
    let ahead = grid.direction_to_world(grid.nose);
    Vec3::new(ahead.x, 0.0, ahead.z).normalize_or_zero()
}

/// Une autre voiture occupe-t-elle ce point, qui est le milieu d'un bloc de celle qui avance ?
/// Comptée un demi-bloc plus longue à chaque bout : les voitures se touchent face contre face, sans
/// s'enfoncer l'une dans l'autre.
pub(crate) fn occupied(grid: &SubGrid, point: Vec3) -> bool {
    let reach = if grid.rail.is_some() { HALF } else { 0.0 };
    let local = grid.to_local(point);
    [0.0, reach, -reach].into_iter().any(|s| {
        grid.world()
            .is_solid((local + grid.nose * s).floor().as_ivec3())
    })
}

/// La voiture d'un autre train que celui de `car` qui occupe `point`.
fn struck(grids: &SubGrids, car: GridId, point: Vec3) -> Option<GridId> {
    let train = train_of(grids, car);
    grids.ids().into_iter().find(|&other| {
        train.place_of(other).is_none()
            && grids.get(other).is_some_and(|grid| {
                let grid = grid.borrow();
                grid.rail.is_some() && occupied(&grid, point)
            })
    })
}

/// Donne à tout le train de `car` la vitesse qui fait aller cette voiture à `speed` vers son avant.
pub(super) fn set_train_speed(grids: &SubGrids, car: GridId, speed: f32) {
    let train = train_of(grids, car);
    let Some((_, sense)) = train.place_of(car) else {
        return;
    };
    for &(id, flipped) in &train.cars {
        if let Some(grid) = grids.get(id)
            && let Some(rail) = grid.borrow_mut().rail.as_mut()
        {
            rail.speed = if flipped { -speed } else { speed } * sense;
        }
    }
}

/// Le bout de la voiture du côté du point `local` (en coordonnées de la structure).
pub(crate) fn end_of(grid: &SubGrid, car: GridId, local: Vec3) -> CarEnd {
    CarEnd {
        car,
        front: (local - grid.pivot).dot(grid.nose) >= 0.0,
    }
}

/// Ce bout de voiture porte-t-il un bloc de ce comportement ?
fn carries(grid: &SubGrid, end: CarEnd, behavior: &str) -> bool {
    let registry = grid.registry();
    grid.cells().any(|cell| {
        registry.def(grid.block(cell)).behavior.as_deref() == Some(behavior)
            && end_of(grid, end.car, cell.as_vec3() + Vec3::splat(0.5)) == end
    })
}

/// Deux voitures qui se touchent, vues le long de l'axe `axis`, de la première vers la seconde.
struct Meeting {
    ends: [CarEnd; 2],
    /// La vitesse de chacune le long de l'axe.
    speeds: [f32; 2],
    /// Le sens de l'avant de chacune sur l'axe.
    senses: [f32; 2],
    automatic: bool,
    cushioned: bool,
}

/// `None` : elles se prennent de travers.
fn meeting(grids: &SubGrids, cars: [GridId; 2], point: Vec3) -> Option<Meeting> {
    let first = grids.get(cars[0])?.borrow();
    let second = grids.get(cars[1])?.borrow();
    let along = nose(&first);
    let axis = if (point - first.position).dot(along) < 0.0 {
        -along
    } else {
        along
    };
    let facing = nose(&second).dot(axis);
    if facing.abs() < ALIGNED {
        return None;
    }
    let senses = [along.dot(axis).signum(), facing.signum()];
    let speeds = [
        first.rail.as_ref()?.speed * senses[0],
        second.rail.as_ref()?.speed * senses[1],
    ];
    let ends = [
        end_of(&first, cars[0], first.to_local(point)),
        end_of(&second, cars[1], second.to_local(point)),
    ];
    let free = ends.iter().all(|&end| grids.couplings.at(end).is_none());
    let automatic = free
        && carries(&first, ends[0], TRAIN_AUTO_COUPLER)
        && carries(&second, ends[1], TRAIN_AUTO_COUPLER);
    let cushioned =
        carries(&first, ends[0], TRAIN_BUFFER) || carries(&second, ends[1], TRAIN_BUFFER);
    Some(Meeting {
        ends,
        speeds,
        senses,
        automatic,
        cushioned,
    })
}

/// Les vitesses après un rebond qui rend la part `rebound` du rapprochement, l'élan conservé.
fn bounce(masses: [f32; 2], speeds: [f32; 2], rebound: f32) -> [f32; 2] {
    let total = masses[0] + masses[1];
    let momentum = masses[0] * speeds[0] + masses[1] * speeds[1];
    let given = rebound * (speeds[0] - speeds[1]);
    [
        (momentum - masses[1] * given) / total,
        (momentum + masses[0] * given) / total,
    ]
}

impl VoxelServer {
    /// Un pas : les chocs que le mouvement a relevés, puis l'air des attelages.
    pub(crate) fn resolve_knocks(&mut self) {
        let knocks = self
            .ecs
            .get_resource_mut::<Railway>()
            .map(|mut r| std::mem::take(&mut r.knocks))
            .unwrap_or_default();
        let mut hits = Vec::new();
        for knock in knocks {
            match knock {
                Knock::Clank(at) => self.sound_at(TRAIN_CLANK, at),
                Knock::Hit { car, speed, point } => {
                    // Contre le décor, le train reste arrêté net, ou déraille. Contre un autre,
                    // il reprend son élan le temps de le partager.
                    let other = {
                        let subs = self.mods.subgrids.borrow();
                        let other = struck(&subs, car, point);
                        if other.is_some() {
                            set_train_speed(&subs, car, speed);
                        }
                        other
                    };
                    match other {
                        Some(other) => hits.push((car, other, point)),
                        None => self.hit_scenery(car, speed),
                    }
                }
                Knock::OffTrack { car, speed } => {
                    self.derail(car, speed, Spill::Ahead);
                }
                Knock::Lean {
                    car,
                    speed,
                    yaw_rate,
                } => self.lean_over(car, speed, yaw_rate),
            }
        }
        let mut met = HashSet::new();
        for (car, other, point) in hits {
            if met.insert((car.0.min(other.0), car.0.max(other.0))) {
                self.collide(car, other, point);
            }
        }
        if self.sim_step.is_multiple_of(TEND) {
            self.tend_auto_couplers();
        }
    }

    fn collide(&mut self, car: GridId, other: GridId, point: Vec3) {
        let found = meeting(&self.mods.subgrids.borrow(), [car, other], point);
        let Some(met) = found else {
            let subs = self.mods.subgrids.borrow();
            set_train_speed(&subs, car, 0.0);
            set_train_speed(&subs, other, 0.0);
            return;
        };
        let closing = met.speeds[0] - met.speeds[1];
        // Elles s'écartent déjà.
        if closing <= 0.02 {
            return;
        }
        if met.cushioned {
            let force = ((closing / CUSHIONED_SPEED).clamp(0.0, 1.0).sqrt() * 255.0).round() as u8;
            self.show_rail_motion(
                point,
                RailMotion::Impact {
                    ends: met.ends.map(|end| (end.car, end.front)),
                    force,
                },
            );
        }
        let masses = [self.train_weight(car), self.train_weight(other)];
        let limit = if met.cushioned {
            CUSHIONED_SPEED
        } else {
            COUPLE_SPEED
        };
        if met.automatic && closing <= limit && self.join(met.ends[0], other).is_ok() {
            let together = bounce(masses, met.speeds, 0.0)[0];
            let subs = self.mods.subgrids.borrow();
            set_train_speed(&subs, car, together * met.senses[0]);
            drop(subs);
            self.sound_at(TRAIN_COUPLE, point);
            self.tend_auto_couplers();
            return;
        }
        let rebound = if met.cushioned { SPRUNG } else { REBOUND };
        let after = bounce(masses, met.speeds, rebound);
        let speeds = [after[0] * met.senses[0], after[1] * met.senses[1]];
        {
            let subs = self.mods.subgrids.borrow();
            set_train_speed(&subs, car, speeds[0]);
            set_train_speed(&subs, other, speeds[1]);
        }
        if closing > AUDIBLE {
            let sound = if met.cushioned {
                TRAIN_BUFFER_HIT
            } else {
                "core:break_metal"
            };
            self.sound_at(sound, point);
        }
        self.shock([car, other], speeds, closing, met.cushioned);
    }

    pub(crate) fn show_rail_motion(&mut self, point: Vec3, motion: RailMotion) {
        const REACH: f32 = 96.0;
        self.replies.extend(
            self.players
                .iter()
                .filter(|player| {
                    crate::player::body(&self.ecs, player.entity)
                        .position
                        .distance_squared(point)
                        <= REACH * REACH
                })
                .map(|player| (player.id, ServerMsg::Feedback(Feedback::RailMotion(motion)))),
        );
    }

    /// Un clic droit sur l'attelage automatique en `local` de la voiture `id` : tirer son levier.
    /// `false` : ce n'en est pas un.
    pub(crate) fn use_car_auto_coupler(&mut self, id: GridId, local: IVec3) -> bool {
        let (end, point) = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id) else {
                return false;
            };
            let grid = grid.borrow();
            if self.registry.def(grid.block(local)).behavior.as_deref() != Some(TRAIN_AUTO_COUPLER)
            {
                return false;
            }
            let end = end_of(&grid, id, local.as_vec3() + Vec3::splat(0.5));
            let point = grid.to_world(local.as_vec3() + Vec3::splat(0.5));
            (subs.couplings.at(end).map(|_| end), point)
        };
        self.punch();
        let Some(end) = end else {
            self.toast("Attelage libre : il s'accrochera au contact d'un autre");
            return true;
        };
        match self.hitch(end) {
            Ok(message) => {
                self.show_rail_motion(
                    point,
                    RailMotion::Release {
                        car: id,
                        cell: local,
                    },
                );
                self.sound_at(TRAIN_RELEASE, point);
                self.toast(&message);
                self.tend_auto_couplers();
            }
            Err(message) => self.toast(&message),
        }
        true
    }

    /// Chaque attelage automatique montre s'il tient quelque chose.
    fn tend_auto_couplers(&mut self) {
        let subs = self.mods.subgrids.borrow();
        for id in subs.ids() {
            let Some(cell) = subs.get(id) else {
                continue;
            };
            let changes: Vec<_> = {
                let grid = cell.borrow();
                if grid.rail.is_none() {
                    continue;
                }
                grid.cells()
                    .filter_map(|c| {
                        let block = grid.block(c);
                        let def = self.registry.def(block);
                        if def.behavior.as_deref() != Some(TRAIN_AUTO_COUPLER) {
                            return None;
                        }
                        let end = end_of(&grid, id, c.as_vec3() + Vec3::splat(0.5));
                        let closed = subs.couplings.at(end).is_some();
                        let key = &self.registry.def(self.registry.base(block)).key;
                        if key.ends_with(CLOSED) == closed {
                            return None;
                        }
                        let wanted = if closed {
                            self.registry.id(&format!("{key}{CLOSED}"))
                        } else {
                            key.strip_suffix(CLOSED).and_then(|k| self.registry.id(k))
                        }?;
                        Some((c, self.registry.variant(wanted, &def.state_values)))
                    })
                    .collect()
            };
            let mut grid = cell.borrow_mut();
            for (c, block) in changes {
                grid.set_block(c, block);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_bounce_keeps_the_momentum() {
        let masses = [100.0, 300.0];
        let after = bounce(masses, [4.0, 0.0], 0.5);
        let momentum = masses[0] * after[0] + masses[1] * after[1];
        assert!((momentum - 400.0).abs() < 1e-3);
        assert!((after[1] - after[0] - 2.0).abs() < 1e-5, "{after:?}");
        // La voiture légère repart en arrière, la lourde avance doucement.
        assert!(after[0] < 0.0 && after[1] > 0.0);
        // Accrochées, elles vont du même pas.
        assert_eq!(bounce(masses, [4.0, 0.0], 0.0), [1.0, 1.0]);
    }
}
