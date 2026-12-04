//! Le **ballant** des voitures à l'écran : la caisse penche vers le dehors dans les courbes,
//! revient en se balançant, et tressaute sur les joints des rails. Ce n'est que du dessin : la
//! simulation, la visée et les bogies, qui restent sur la voie, ne bougent pas.

use std::collections::HashMap;

use engine_voxel::{GridId, SubGrid};
use glam::{Quat, Vec3};

/// Le roulis, en radians, par bloc par seconde² d'accélération de côté, et son plafond.
const LEAN: f32 = 0.009;
const MAX_LEAN: f32 = 0.08;
/// La suspension : sa pulsation, et son amortissement (1 : sans aucun balancement).
const STIFFNESS: f32 = 7.0;
const DAMPING: f32 = 0.35;
/// La distance entre deux joints de rail, et celle entre les deux secousses de chacun, en blocs.
const JOINT: f32 = 4.0;
const SECOND: f32 = 1.3;
/// Le saut d'un joint et le dodelinement, à pleine allure.
const BUMP: f32 = 0.03;
const ROCK: f32 = 0.008;
const FULL_SPEED: f32 = 8.0;
/// Au-delà, la voiture n'a pas roulé : on l'a déplacée.
const JUMP_SPEED: f32 = 24.0;

#[derive(Default)]
struct Car {
    lean: f32,
    rate: f32,
    travelled: f32,
    bob: f32,
}

impl Car {
    /// Avance de `dt` secondes à `speed`, poussée de côté par `lateral`. Rend le roulis et la
    /// hauteur dont la caisse s'écarte de la voie.
    fn step(&mut self, speed: f32, lateral: f32, offset: f32, dt: f32) -> (f32, f32) {
        let target = (lateral * LEAN).clamp(-MAX_LEAN, MAX_LEAN);
        let slices = (dt * 120.0).ceil().max(1.0);
        let slice = dt / slices;
        for _ in 0..slices as u32 {
            let pull = STIFFNESS * STIFFNESS * (target - self.lean);
            self.rate += (pull - 2.0 * DAMPING * STIFFNESS * self.rate) * slice;
            self.lean += self.rate * slice;
        }
        self.travelled = (self.travelled + speed * dt) % 1024.0;
        let strength = (speed / FULL_SPEED).min(1.0);
        let at = self.travelled + offset;
        let knock = |at: f32| {
            let near = (at + JOINT / 2.0).rem_euclid(JOINT) - JOINT / 2.0;
            (-(near / 0.22).powi(2)).exp()
        };
        self.bob = BUMP * strength * (knock(at) + 0.7 * knock(at - SECOND));
        let rock = ROCK * strength * (0.6 * (at * 2.1).sin() + 0.4 * (at * 3.7 + 1.0).sin());
        (self.lean + rock, self.bob)
    }
}

#[derive(Default)]
pub struct Sway {
    cars: HashMap<GridId, Car>,
    last: f32,
    dt: f32,
}

impl Sway {
    /// Début d'image, à l'instant `now` en secondes.
    pub fn begin(&mut self, now: f32) {
        self.dt = (now - self.last).clamp(0.0, 0.1);
        self.last = now;
    }

    /// Balance la voiture `grid`, qui tourne de `yaw_rate` radians par seconde. Une voiture
    /// couchée ne bouge pas.
    pub fn apply(&mut self, grid: &mut SubGrid, yaw_rate: f32) {
        if grid.nose == Vec3::ZERO || grid.tilt_angle() > 0.01 {
            self.cars.remove(&grid.id);
            return;
        }
        let travel = Vec3::new(grid.velocity.x, 0.0, grid.velocity.z);
        let speed = travel.length();
        if speed > JUMP_SPEED {
            return;
        }
        let side = Vec3::Y.cross(grid.nose);
        // La force qui jette vers le dehors de la courbe.
        let outward = -Vec3::new(0.0, -yaw_rate, 0.0).cross(travel);
        let lateral = outward.dot(grid.direction_to_world(side));
        let offset = grid.id.0 as f32 * 1.73;
        let car = self.cars.entry(grid.id).or_default();
        let (roll, bob) = car.step(speed, lateral, offset, self.dt);
        // Le haut de la caisse part vers `side` quand le roulis est positif.
        grid.tilt *= Quat::from_axis_angle(Vec3::Y.cross(side), roll);
        grid.position.y += bob;
    }

    /// De combien la voiture est soulevée à cette image.
    pub fn bob(&self, id: GridId) -> f32 {
        self.cars.get(&id).map_or(0.0, |car| car.bob)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(car: &mut Car, speed: f32, lateral: f32, seconds: f32) -> Vec<(f32, f32)> {
        (0..(seconds * 60.0) as u32)
            .map(|_| car.step(speed, lateral, 0.0, 1.0 / 60.0))
            .collect()
    }

    #[test]
    fn a_curve_leans_the_body_out_then_it_swings_back_to_rest() {
        let mut car = Car::default();
        run(&mut car, 7.0, 7.0, 3.0);
        assert!((car.lean - 7.0 * LEAN).abs() < 0.002, "{}", car.lean);
        let after = run(&mut car, 0.0, 0.0, 3.0);
        assert!(
            after.iter().any(|&(roll, _)| roll < -0.005),
            "elle revient en se balançant"
        );
        assert!(car.lean.abs() < 0.001, "{}", car.lean);
    }

    #[test]
    fn a_car_at_rest_does_not_move_and_a_rolling_one_knocks() {
        let mut car = Car::default();
        assert!(
            run(&mut car, 0.0, 0.0, 1.0)
                .iter()
                .all(|&m| m == (0.0, 0.0))
        );
        let moving = run(&mut car, 8.0, 0.0, 2.0);
        let highest = moving.iter().map(|m| m.1).fold(0.0, f32::max);
        assert!((0.02..=0.06).contains(&highest), "{highest}");
        assert!(moving.iter().all(|m| m.0.abs() <= ROCK));
    }
}
