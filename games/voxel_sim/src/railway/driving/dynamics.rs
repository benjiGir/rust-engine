//! Le **poids** des trains : ce que pèsent les blocs et le chargement, et ce que la masse et la
//! pente changent à la traction, au freinage et à l'élan.
//!
//! Un train léger (au plus [`FREE_MASS`]) sur du plat roule exactement aux valeurs de base. Plus
//! lourd, il démarre, freine et ralentit moins vite. Une rampe le retient en montant et le
//! pousse en descendant, d'autant plus que la voie est raide. Le moteur gagne toujours : à plein
//! régime un train monte toute rampe, et un frein ne cède jamais tout à fait à la pente.

use std::collections::HashMap;

use engine_voxel::{BlockAccess, Consist, GridId, ItemRegistry, SubGrid, SubGrids};

use super::{ACCELERATION, BRAKING, COASTING, TOP_SPEED};
use crate::railway::Railway;
use crate::server::VoxelServer;

/// La masse jusqu'à laquelle un train roule aux valeurs de base (1 : un bloc de bois).
pub const FREE_MASS: f32 = 48.0;
/// La part des valeurs de base que garde le plus lourd des trains.
const HEAVIEST: f32 = 0.35;
/// Ce que la pente ajoute ou retire, en blocs par seconde par seconde, par unité de sinus.
const GRADE: f32 = 6.0;
/// Ce que la pente laisse au moins au moteur, au frein et au roulement.
const LEFT: f32 = 0.2;
/// Ce que le roulement retire par seconde à une voiture au point mort. Une pente plus forte
/// que cela fait partir une voiture que rien ne retient.
const ROLLING: f32 = 0.4;
/// La part de la vitesse de pointe perdue en montée, par unité de sinus.
const CLIMB: f32 = 1.5;
/// Une pile pleine d'objets pèse comme ce nombre de blocs de bois.
const FULL_STACK: f32 = 1.0;
/// Les millibuckets de fluide qui pèsent comme un bloc de bois.
const FLUID_UNIT: f32 = 1000.0;
/// Tous les combien de pas on repèse les voitures.
const WEIGH: u64 = 30;

/// La masse d'une voiture : ses blocs, et ce que contiennent ses coffres et ses réservoirs
/// (`items` absent : les blocs seuls).
pub fn car_mass(grid: &SubGrid, items: Option<&ItemRegistry>) -> f32 {
    grid.cells()
        .map(|cell| {
            let mut mass = grid.registry().def(grid.block(cell)).mass;
            let caps = grid.block_entity(cell).and_then(|e| e.caps.as_ref());
            if let (Some(items), Some(caps)) = (items, caps) {
                if let Some(inventory) = &caps.inventory {
                    mass += inventory
                        .slots
                        .iter()
                        .flatten()
                        .map(|stack| {
                            let full = items
                                .id(&stack.item)
                                .map_or(engine_voxel::MAX_STACK, |id| items.get(id).max_stack);
                            FULL_STACK * stack.count as f32 / full.max(1) as f32
                        })
                        .sum::<f32>();
                }
                mass += caps
                    .tanks
                    .iter()
                    .map(|tank| tank.amount as f32 / FLUID_UNIT)
                    .sum::<f32>();
            }
            mass
        })
        .sum()
}

/// Ce que la masse et la pente font à un train, vu dans un sens donné (positif : vers sa tête,
/// ou vers l'avant d'une de ses voitures, voir [`Pull::seen`]).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Pull {
    pub mass: f32,
    /// La masse que le moteur tire aux valeurs de base : [`FREE_MASS`], ou plus avec une grande
    /// chaudière sous pression. Le frein et le roulement n'y gagnent rien.
    pub traction: f32,
    /// Ce que la pente ajoute à la vitesse chaque seconde, positive dans le sens choisi.
    pub grade: f32,
}

impl Pull {
    /// Un train léger sur du plat.
    pub const FLAT: Self = Self {
        mass: 0.0,
        traction: FREE_MASS,
        grade: 0.0,
    };

    /// La même chose comptée dans le sens `sense` (`1` ou `-1`).
    pub fn seen(self, sense: f32) -> Self {
        Self {
            grade: self.grade * sense,
            ..self
        }
    }

    /// La pente ne fait plus que retenir un train qui va dans le sens de `speed` : de quoi
    /// commander un arrêt sans qu'une descente le relance.
    pub fn without_push(self, speed: f32) -> Self {
        let pushing = self.grade * speed > 0.0;
        Self {
            grade: if pushing { 0.0 } else { self.grade },
            ..self
        }
    }

    /// La part des valeurs de base que permet la masse.
    pub fn lightness(self) -> f32 {
        (FREE_MASS / self.mass.max(FREE_MASS)).sqrt().max(HEAVIEST)
    }

    /// Une force de base `base`, allégée par la masse et aidée (`help` positive) ou contrariée
    /// par la pente.
    fn rate(self, base: f32, help: f32) -> f32 {
        let own = base * self.lightness();
        (own + help).max(own * LEFT)
    }

    /// Comme [`Pull::rate`], pour le moteur.
    fn drive(self, base: f32, help: f32) -> f32 {
        let engine = Self {
            mass: self.mass * FREE_MASS / self.traction.max(FREE_MASS),
            ..self
        };
        engine.rate(base, help)
    }

    /// Le sinus de la pente, positif quand on monte dans le sens choisi.
    pub fn rise(self) -> f32 {
        -self.grade / GRADE
    }

    /// La pente suffit-elle à faire partir un train arrêté que rien ne retient ?
    pub fn steep(self) -> bool {
        self.grade.abs() > ROLLING
    }

    /// La décélération qu'on peut tenir en freinant à la vitesse `speed`.
    pub fn braking(self, speed: f32) -> f32 {
        self.rate(BRAKING, -self.grade * speed.signum())
    }
}

/// La vitesse un pas plus tard, la commande à `throttle` (de -1, en arrière, à 1).
pub fn next_speed(speed: f32, throttle: f32, pull: Pull, dt: f32) -> f32 {
    if speed == 0.0 && throttle == 0.0 {
        return 0.0;
    }
    let against = speed != 0.0 && throttle * speed < 0.0;
    if against {
        // Il s'arrête avant de repartir dans l'autre sens.
        return toward(speed, 0.0, pull.braking(speed) * dt);
    }
    if throttle == 0.0 {
        let sense = speed.signum();
        let along = pull.grade * sense;
        let drag = COASTING * pull.lightness() - along;
        // En roue libre : une descente raide l'emporte sur le roulement.
        let next = (speed.abs() - drag * dt).clamp(0.0, TOP_SPEED);
        return sense * next;
    }
    let sense = throttle.signum();
    let along = pull.grade * sense;
    let climbing = (1.0 + CLIMB * (along / GRADE)).clamp(LEFT, 1.0);
    let target = throttle * TOP_SPEED * climbing;
    let rate = if speed.abs() < target.abs() {
        pull.drive(ACCELERATION, along)
    } else {
        pull.rate(ACCELERATION, -along)
    };
    toward(speed, target, rate * dt)
}

/// La vitesse un pas plus tard, le frein serré : à l'arrêt, il y reste, quelle que soit la
/// pente.
pub fn brake(speed: f32, pull: Pull, dt: f32) -> f32 {
    toward(speed, 0.0, pull.braking(speed) * dt)
}

/// La vitesse un pas plus tard au point mort : le train roule sur son élan, et une pente le fait
/// partir ou rebrousser chemin.
pub fn roll(speed: f32, pull: Pull, dt: f32) -> f32 {
    if speed == 0.0 && !pull.steep() {
        return 0.0;
    }
    let sense = if speed == 0.0 {
        pull.grade.signum()
    } else {
        speed.signum()
    };
    let next = speed + (pull.grade - sense * ROLLING) * dt;
    if speed != 0.0 && next * speed <= 0.0 && !pull.steep() {
        return 0.0;
    }
    next.clamp(-TOP_SPEED, TOP_SPEED)
}

/// La vitesse un pas plus tard d'un train que personne ne mène : sur le plat il s'arrête de
/// lui-même, dans une pente il part, faute de frein.
pub fn unattended(speed: f32, pull: Pull, dt: f32) -> f32 {
    if pull.steep() {
        roll(speed, pull, dt)
    } else {
        next_speed(speed, 0.0, pull, dt)
    }
}

fn toward(speed: f32, target: f32, step: f32) -> f32 {
    speed + (target - speed).clamp(-step, step)
}

impl Railway {
    /// La masse et la pente du train, comptées vers sa tête.
    pub(crate) fn pull(&self, grids: &SubGrids, train: &Consist) -> Pull {
        let power = train.cars.iter().find_map(|c| self.power.get(&c.0));
        Pull {
            traction: power.copied().unwrap_or(FREE_MASS),
            ..pull_of(grids, train, &self.weights)
        }
    }
}

/// Comme [`Railway::pull`] ; une voiture pas encore pesée compte pour ses blocs seuls.
pub(crate) fn pull_of(grids: &SubGrids, train: &Consist, weights: &HashMap<GridId, f32>) -> Pull {
    let (mut mass, mut grade) = (0.0, 0.0);
    for &(id, flipped) in &train.cars {
        let Some(grid) = grids.get(id).map(std::cell::RefCell::borrow) else {
            continue;
        };
        let own = weights
            .get(&id)
            .copied()
            .unwrap_or_else(|| car_mass(&grid, None));
        let sense = if flipped { -1.0 } else { 1.0 };
        mass += own;
        // L'avant qui monte retient la voiture quand elle avance.
        grade -= own * grid.pitch.sin() * sense * GRADE;
    }
    Pull {
        mass,
        traction: FREE_MASS,
        grade: if mass > 0.0 { grade / mass } else { 0.0 },
    }
}

impl VoxelServer {
    /// Le poids du train de la voiture `car`, chargement compris.
    pub(crate) fn train_weight(&self, car: GridId) -> f32 {
        let grids = self.mods.subgrids.borrow();
        super::train_of(&grids, car)
            .cars
            .iter()
            .filter_map(|&(id, _)| {
                Some(car_mass(
                    &grids.get(id)?.borrow(),
                    Some(&self.content.items),
                ))
            })
            .sum()
    }

    /// Pèse de temps en temps les voitures sur la voie (`Railway::weights`) : leur chargement
    /// change.
    pub(crate) fn weigh_cars(&mut self) {
        let due = self.sim_step.is_multiple_of(WEIGH);
        let shared = self.mods.subgrids.clone();
        let grids = shared.borrow();
        let items = self.content.items.clone();
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        if due {
            railway.weights.clear();
        }
        for id in grids.ids() {
            if railway.weights.contains_key(&id) {
                continue;
            }
            let Some(grid) = grids.get(id).map(std::cell::RefCell::borrow) else {
                continue;
            };
            if grid.rail.is_some() {
                railway.weights.insert(id, car_mass(&grid, Some(&items)));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const DT: f32 = 0.5;

    fn heavy(mass: f32, grade: f32) -> Pull {
        Pull {
            mass,
            traction: FREE_MASS,
            grade,
        }
    }

    #[test]
    fn a_light_train_on_the_flat_keeps_the_base_figures() {
        let light = heavy(FREE_MASS, 0.0);
        assert_eq!(next_speed(0.0, 1.0, light, DT), ACCELERATION * DT);
        assert_eq!(next_speed(6.0, -1.0, light, DT), 6.0 - BRAKING * DT);
        assert_eq!(next_speed(-6.0, 0.0, light, DT), -6.0 + COASTING * DT);
        assert_eq!(next_speed(0.0, 0.0, light, DT), 0.0);
    }

    #[test]
    fn mass_slows_every_change_of_speed() {
        let load = heavy(FREE_MASS * 4.0, 0.0);
        assert_eq!(next_speed(0.0, 1.0, load, DT), ACCELERATION * 0.5 * DT);
        assert_eq!(next_speed(6.0, -1.0, load, DT), 6.0 - BRAKING * 0.5 * DT);
        assert_eq!(next_speed(6.0, 0.0, load, DT), 6.0 - COASTING * 0.5 * DT);
        assert_eq!(heavy(1e6, 0.0).lightness(), HEAVIEST);
    }

    #[test]
    fn a_stronger_engine_starts_a_heavy_train_faster_but_brakes_it_no_better() {
        let load = heavy(FREE_MASS * 4.0, 0.0);
        let strong = Pull {
            traction: FREE_MASS * 4.0,
            ..load
        };
        assert_eq!(next_speed(0.0, 1.0, strong, DT), ACCELERATION * DT);
        assert_eq!(
            next_speed(6.0, -1.0, strong, DT),
            next_speed(6.0, -1.0, load, DT)
        );
    }

    #[test]
    fn a_slope_holds_back_uphill_and_pushes_downhill() {
        // Vers la tête, ça monte.
        let up = heavy(FREE_MASS * 8.0, -1.5);
        let climbing = next_speed(0.0, 1.0, up, DT);
        assert!(climbing > 0.0, "un train lourd monte quand même");
        assert!(climbing < next_speed(0.0, 1.0, up.seen(-1.0), DT));
        // Il y va moins vite.
        let mut speed = TOP_SPEED;
        for _ in 0..100 {
            speed = next_speed(speed, 1.0, up, DT);
        }
        assert!(speed < TOP_SPEED * 0.7, "{speed}");
        // En roue libre dans la descente, il prend de la vitesse ; à l'arrêt, il y reste.
        assert!(next_speed(-2.0, 0.0, up, DT) < -2.0);
        assert_eq!(next_speed(0.0, 0.0, up, DT), 0.0);
        assert!(next_speed(-2.0, 0.0, up.without_push(-2.0), DT) > -2.0);
        // Le frein retient toujours.
        assert!(next_speed(-2.0, 1.0, up, DT) > -2.0);
        assert!(brake(-2.0, up, DT) > -2.0);
    }

    #[test]
    fn only_a_brake_holds_a_car_on_a_slope() {
        let up = heavy(10.0, -1.0);
        assert!(roll(0.0, up, DT) < 0.0, "elle part vers le bas");
        assert!(unattended(0.0, up, DT) < 0.0);
        assert_eq!(brake(0.0, up, DT), 0.0);
        // Au point mort, lancée en montée, elle ralentit puis rebrousse chemin.
        let mut speed = 1.0;
        for _ in 0..4 {
            speed = roll(speed, up, DT);
        }
        assert!(speed < 0.0, "{speed}");
        // Sur le plat, le point mort roule longtemps, un train abandonné s'arrête vite.
        let flat = heavy(10.0, 0.0);
        assert_eq!(roll(4.0, flat, DT), 4.0 - ROLLING * DT);
        assert_eq!(unattended(4.0, flat, DT), 4.0 - COASTING * DT);
        assert_eq!(roll(0.1, flat, DT), 0.0);
        assert_eq!(roll(0.0, heavy(10.0, 0.2), DT), 0.0);
    }
}
