//! Le **déraillement** : un choc violent, un bout de voie (ou une voie cassée) pris trop vite, une
//! courbe serrée prise à fond. La voiture se détache de son train et devient une structure libre
//! (voir `engine_voxel` : `track/car/derail.rs`) ; le **cric de relevage** la repose sur une
//! ligne droite. L'hôte peut couper le déraillement pour son monde : les trains s'arrêtent alors
//! net, comme à petite allure.

use engine_voxel::{
    CarEnd, GridId, SubGrid, SubGrids, derail_car, is_wreck, rerail_car, section_at,
};
use glam::{IVec3, Vec2, Vec3};

use super::contact::{nose, occupied, set_train_speed};
use super::train_of;
use crate::net::player_view::RailMotion;
use crate::railway::Railway;
use crate::server::VoxelServer;
use crate::world::sound_ids::TRAIN_DERAIL;

/// L'objet qui remet une voiture sur sa voie.
const JACK: &str = "mecanique:rerail_jack";
/// La vitesse, en blocs par seconde, à partir de laquelle un bout de voie fait dérailler.
pub(crate) const END_SPEED: f32 = 4.0;
/// La même contre un mur ou une structure sans rails.
const WALL_SPEED: f32 = 5.0;
/// Le rapprochement à partir duquel deux trains qui se heurtent déraillent, sans tampons et avec.
const SHOCK: f32 = 5.5;
const CUSHIONED_SHOCK: f32 = 7.0;
/// Un train deux fois plus lourd que l'autre encaisse le choc sans quitter la voie.
const OUTWEIGHS: f32 = 2.0;
/// L'accélération de côté, en blocs par seconde², qu'une voiture tient dans une courbe : la
/// courbe la plus serrée (rayon 7) se passe jusqu'à environ 7 blocs par seconde.
pub(crate) const LATERAL: f32 = 7.5;
/// Combien de pas de suite il faut la dépasser.
const HELD: u32 = 9;
/// Le bond et le roulis d'une voiture qui sort de la voie.
const HOP: f32 = 4.5;
const FLING: f32 = 3.0;
const ROLL: f32 = 3.4;
/// La part de [`FLING`] et de [`ROLL`] que prend une voiture partie droit devant.
const SWERVE: f32 = 0.7;
/// Jusqu'où le cric va chercher une voiture, en blocs.
const JACK_REACH: f32 = 24.0;

/// De quel côté la voiture verse.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Spill {
    /// Droit devant, avec un peu de roulis.
    Ahead,
    /// Vers le dehors de sa courbe ; `yaw_rate` : sa rotation au moment de partir.
    Outward { yaw_rate: f32 },
}

impl VoxelServer {
    /// La voiture `car`, qui va à `speed` vers son avant, quitte la voie ; le reste de son train
    /// garde son élan. `false` : le monde ne laisse pas dérailler.
    pub(crate) fn derail(&mut self, car: GridId, speed: f32, spill: Spill) -> bool {
        if !self.derailment {
            return false;
        }
        let (at, contacts, travel) = {
            let shared = self.mods.subgrids.clone();
            let mut subs = shared.borrow_mut();
            if subs.get(car).is_none_or(|g| g.borrow().rail.is_none()) {
                return false;
            }
            set_train_speed(&subs, car, speed);
            for front in [false, true] {
                subs.couplings.uncouple(CarEnd { car, front });
            }
            let Some(cell) = subs.get(car) else {
                return false;
            };
            let mut grid = cell.borrow_mut();
            let forward = nose(&grid);
            let travel = forward * speed;
            let (velocity, axis) = match spill {
                Spill::Ahead => {
                    // Elle verse d'un côté, qui change d'une voiture à l'autre.
                    let side = if car.0.is_multiple_of(2) { 1.0 } else { -1.0 };
                    let outward = Vec3::new(-forward.z, 0.0, forward.x) * side * SWERVE;
                    (travel + outward * FLING, Vec3::Y.cross(outward) * ROLL)
                }
                Spill::Outward { yaw_rate } => {
                    // Le centre de la courbe est du côté de la rotation fois la vitesse.
                    let inward = Vec3::new(0.0, -yaw_rate, 0.0).cross(travel);
                    let outward = -inward.normalize_or_zero();
                    (travel + outward * FLING, Vec3::Y.cross(outward) * ROLL)
                }
            };
            let mut wheels: Vec<_> = grid
                .cells()
                .filter(|&cell| {
                    grid.world()
                        .registry()
                        .def(grid.world().block(cell))
                        .behavior
                        .as_deref()
                        == Some(engine_voxel::BOGIE)
                })
                .collect();
            wheels.sort_unstable_by(|a, b| {
                a.as_vec3()
                    .dot(grid.nose)
                    .total_cmp(&b.as_vec3().dot(grid.nose))
            });
            let contact = |cell: Option<&IVec3>| {
                cell.map_or(grid.position, |c| {
                    grid.to_world(c.as_vec3() + Vec3::new(0.5, -0.65, 0.5))
                })
            };
            let contacts = [contact(wheels.first()), contact(wheels.last())];
            derail_car(
                &mut grid,
                velocity + Vec3::Y * HOP,
                Vec2::new(axis.x, axis.z),
            );
            (grid.position, contacts, travel)
        };
        let driver = self
            .ecs
            .get_resource::<Railway>()
            .and_then(|r| r.drivers.get(&car).map(|d| d.player));
        if let Some(player) = driver {
            self.release_controls(player);
        }
        self.show_rail_motion(at, RailMotion::Derail { contacts, travel });
        self.sound_at(TRAIN_DERAIL, at);
        self.toast("Déraillement !");
        true
    }

    /// Un train a heurté le décor, ou une structure sans rails.
    pub(super) fn hit_scenery(&mut self, car: GridId, speed: f32) {
        if speed.abs() >= WALL_SPEED {
            self.derail(car, speed, Spill::Ahead);
        }
    }

    /// Deux trains viennent de se heurter à `closing` : le choc les sort-il de la voie ?
    /// `speeds` : la vitesse de chacune vers son avant, après le rebond.
    pub(super) fn shock(&mut self, cars: [GridId; 2], speeds: [f32; 2], closing: f32, soft: bool) {
        let limit = if soft { CUSHIONED_SHOCK } else { SHOCK };
        if closing < limit {
            return;
        }
        let masses = cars.map(|car| self.train_weight(car));
        for i in 0..2 {
            if masses[i] <= OUTWEIGHS * masses[1 - i] {
                self.derail(cars[i], speeds[i], Spill::Ahead);
            }
        }
    }

    /// La voiture penche trop dans sa courbe à ce pas.
    pub(super) fn lean_over(&mut self, car: GridId, speed: f32, yaw_rate: f32) {
        let now = self.sim_step;
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        let held = railway.leaning.entry(car).or_insert((now, 0));
        *held = if now <= held.0 + 1 {
            (now, held.1 + 1)
        } else {
            (now, 1)
        };
        let over = held.1 >= HELD;
        if over {
            railway.leaning.remove(&car);
        }
        drop(railway);
        if over {
            self.derail(car, speed, Spill::Outward { yaw_rate });
        }
    }

    /// Un clic droit, le cric en main : reposer la voiture déraillée la plus proche sur le tronçon
    /// visé. `false` si ce n'est pas un cric qu'on tient.
    pub fn use_rerail_jack(&mut self) -> bool {
        let held = self.players.me().inventory.selected_item();
        if held.is_none() || held != self.content.items.id(JACK) {
            return false;
        }
        self.punch();
        match self.aim().hit {
            Some(hit) => match self.rerail_at(hit.block_pos) {
                Ok(()) => {
                    self.sound("core:place_metal");
                    self.toast("Voiture remise sur la voie");
                }
                Err(why) => self.toast(&why),
            },
            None => self.toast("Vise le tronçon où la reposer"),
        }
        true
    }

    /// Repose sur le tronçon `track` la voiture déraillée la plus proche.
    pub fn rerail_at(&mut self, track: IVec3) -> Result<(), String> {
        let shared = self.mods.subgrids.clone();
        let subs = shared.borrow();
        let streamer = self.streamer();
        let sections = |cell| section_at(&streamer, cell);
        if sections(track).is_none() {
            return Err("Vise un tronçon de voie".to_string());
        }
        let near = track.as_vec3() + Vec3::new(0.5, 1.0, 0.5);
        let wreck = subs
            .ids()
            .into_iter()
            .filter_map(|id| {
                let grid = subs.get(id)?.borrow();
                let far = grid.position.distance(near);
                (far <= JACK_REACH && is_wreck(&grid)).then_some((far, id))
            })
            .min_by(|a, b| a.0.total_cmp(&b.0))
            .map(|found| found.1)
            .ok_or("Aucune voiture déraillée à portée du cric")?;
        let cell = subs.get(wreck).ok_or("voiture disparue")?;
        let mut raised: SubGrid = cell.borrow().clone();
        rerail_car(&mut raised, track, &sections)
            .map_err(|_| "Il faut une ligne droite nord-sud ou est-ouest assez longue")?;
        let taken = raised
            .cells()
            .filter(|&c| raised.world().is_solid(c))
            .any(|c| {
                let point = raised.to_world(c.as_vec3() + Vec3::splat(0.5));
                let block = point.floor().as_ivec3();
                (streamer.world().is_solid(block) && sections(block).is_none())
                    || in_another(&subs, wreck, point)
            });
        if taken {
            return Err("Pas la place : quelque chose gêne sur la voie".to_string());
        }
        let nose = raised.direction_to_world(raised.nose);
        let side = Vec3::new(nose.z, 0.0, -nose.x).normalize_or_zero();
        *cell.borrow_mut() = raised;
        drop(streamer);
        drop(subs);
        let base = track.as_vec3() + Vec3::new(0.5, engine_voxel::RAIL_TOP, 0.5) + side * 0.54;
        self.show_rail_motion(base, RailMotion::Jack { base });
        Ok(())
    }
}

fn in_another(subs: &SubGrids, car: GridId, point: Vec3) -> bool {
    let train = train_of(subs, car);
    subs.ids().into_iter().any(|other| {
        train.place_of(other).is_none()
            && subs
                .get(other)
                .is_some_and(|g| occupied(&g.borrow(), point))
    })
}
