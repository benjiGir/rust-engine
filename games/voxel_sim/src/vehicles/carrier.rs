//! Les wagonnets porteurs : la structure d'un wagonnet le suit sur la voie, tourne avec lui dans
//! les virages et l'arrête quand elle bute contre un bloc. Le jeu la détache et la repose sur les
//! rails d'assemblage (`server/contraptions/carrier.rs`).

use std::collections::HashMap;
use std::f32::consts::{FRAC_PI_2, PI, TAU};

use engine_ecs::{Entity, World};
use engine_voxel::{GridId, RAIL_HEIGHT, SubGrid, passable, rotate_y};
use glam::Vec3;

use crate::components::{OnGrid, Transform};
use crate::mobs::{FixedDt, PlayerEntities};
use crate::shared::{SharedSubGrids, StreamerExt};
use crate::vehicles::carts::{self, Cart, Ride};
use crate::vehicles::ships::ShipEvents;

/// Le dernier endroit libre de chaque wagonnet chargé, où il revient s'il bute.
#[derive(Debug, Default)]
pub struct CarrierMemory(HashMap<u32, (Ride, Vec3)>);

/// La structure que porte le wagon de numéro `cart`.
pub fn carried_by(world: &World, cart: u32) -> Option<GridId> {
    let shared = world.get_resource::<SharedSubGrids>()?.0.clone();
    let subs = shared.borrow();
    subs.ids()
        .into_iter()
        .find(|&id| subs.get(id).and_then(|g| g.borrow().drive.as_ref()?.cart()) == Some(cart))
}

/// Ce wagon porte-t-il une structure ?
pub fn is_loaded(world: &World, entity: Entity) -> bool {
    world
        .get::<Cart>(entity)
        .map(|c| c.id)
        .is_some_and(|id| carried_by(world, id).is_some())
}

/// La rotation à ajouter à une structure quand son wagon passe de `from` à `to`. Un wagon qui
/// repart en arrière se retourne d'un coup : sa structure, elle, garde son orientation.
fn turn_between(from: f32, to: f32) -> f32 {
    let mut turn = (to - from + PI).rem_euclid(TAU) - PI;
    if turn.abs() > FRAC_PI_2 {
        turn -= PI.copysign(turn);
    }
    turn
}

/// La distance devant le centre d'un bloc porté à laquelle il sent un obstacle.
const FEELER: f32 = 0.45;

/// Un bloc de la structure buterait-il dans un bloc plein en amenant son pivot en `position` ? Seuls
/// comptent ceux qui bougent : leur centre et un point juste devant eux.
fn blocked(
    streamer: &engine_voxel::ChunkStreamer,
    grid: &SubGrid,
    position: Vec3,
    yaw: f32,
) -> bool {
    let world = streamer.world();
    let solid = |point: Vec3| {
        let block = world.block(point.floor().as_ivec3());
        let def = world.registry().def(block);
        def.rail.is_none() && !passable(def, block)
    };
    grid.cells().any(|cell| {
        let offset = cell.as_vec3() + Vec3::splat(0.5) - grid.pivot;
        let from = grid.position + rotate_y(offset, grid.yaw);
        let to = position + rotate_y(offset, yaw);
        // La marge ignore les cahots verticaux d'une voie en pente.
        let ahead = (to - from) * Vec3::new(1.0, 0.0, 1.0);
        ahead.length_squared() > 1e-10 && (solid(to) || solid(to + ahead.normalize() * FEELER))
    })
}

/// Après les wagons (pas fixe) : chaque structure portée rejoint le sien.
pub fn update(world: &mut World) {
    let Some(shared) = world.get_resource::<SharedSubGrids>().map(|s| s.0.clone()) else {
        return;
    };
    let subs = shared.borrow();
    let carried: Vec<(GridId, u32)> = subs
        .ids()
        .into_iter()
        .filter_map(|id| Some((id, subs.get(id)?.borrow().drive.as_ref()?.cart()?)))
        .collect();
    if carried.is_empty() {
        return;
    }
    if world.get_resource::<CarrierMemory>().is_none() {
        world.insert_resource(CarrierMemory::default());
    }
    let dt = world.resource::<FixedDt>().0;
    let player = world.resource::<PlayerEntities>().local();
    let streamer = world.streamer();
    let carts = carts::all(world);
    for (id, number) in carried {
        let Some(entity) = carts
            .iter()
            .copied()
            .find(|&e| world.get::<Cart>(e).is_some_and(|c| c.id == number))
        else {
            continue;
        };
        let Some(cell) = subs.get(id) else { continue };
        let Some(wheels) = world.get::<Transform>(entity).map(|t| t.position) else {
            continue;
        };
        let (ride, turn) = {
            let cart = world.get::<Cart>(entity).expect("un wagon");
            (cart.ride, turn_between(cart.previous_yaw, cart.yaw))
        };
        let (position, yaw) = {
            let grid = cell.borrow();
            // Le centre de la case du pivot est au milieu de la case du rail.
            let position = wheels + Vec3::Y * (0.5 - RAIL_HEIGHT);
            (position, grid.yaw + turn)
        };
        let moved = {
            let grid = cell.borrow();
            position.distance_squared(grid.position) > 1e-8 || turn != 0.0
        };
        if moved && blocked(&streamer.borrow(), &cell.borrow(), position, yaw) {
            // Il revient là où la voie était libre, et s'arrête.
            let back = world.resource::<CarrierMemory>().0.get(&number).copied();
            if let Some((ride, wheels)) = back {
                if let Some(mut cart) = world.get_mut::<Cart>(entity) {
                    cart.ride = match ride {
                        Ride::Rail(motion) => Ride::Rail(engine_voxel::RailMotion {
                            speed: 0.0,
                            ..motion
                        }),
                        Ride::Free { .. } => Ride::Free {
                            velocity: Vec3::ZERO,
                        },
                    };
                    cart.yaw = cart.previous_yaw;
                }
                if let Some(mut transform) = world.get_mut::<Transform>(entity) {
                    transform.position = wheels;
                }
            }
            let mut grid = cell.borrow_mut();
            grid.velocity = Vec3::ZERO;
            grid.yaw_rate = 0.0;
            continue;
        }
        world
            .resource_mut::<CarrierMemory>()
            .0
            .insert(number, (ride, wheels));
        // Les passagers du pont, repérés avant que la structure ne bouge.
        let mut riders: Vec<(Entity, Vec3)> = Vec::new();
        {
            let grid = cell.borrow();
            world
                .query::<(&OnGrid, &Transform)>()
                .for_each(|e, (on, t)| {
                    if on.0 == id {
                        riders.push((e, grid.to_local(t.position)));
                    }
                });
        }
        {
            let mut grid = cell.borrow_mut();
            grid.velocity = (position - grid.position) / dt.max(1e-6);
            grid.yaw_rate = turn / dt.max(1e-6);
            grid.position = position;
            grid.yaw = yaw;
        }
        let grid = cell.borrow();
        for (rider, local) in riders {
            if let Some(mut transform) = world.get_mut::<Transform>(rider) {
                transform.position = grid.to_world(local);
                transform.yaw += turn;
            }
            if Some(rider) == player
                && let Some(mut events) = world.get_resource_mut::<ShipEvents>()
            {
                events.player_turn += turn;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cart_that_turns_back_keeps_its_load_facing_the_same_way() {
        assert!(turn_between(0.0, 0.1) - 0.1 < 1e-6);
        assert!(turn_between(0.0, PI).abs() < 1e-6);
        assert!(turn_between(FRAC_PI_2, -FRAC_PI_2).abs() < 1e-6);
        // Le passage de -π à π n'est pas un demi-tour.
        assert!((turn_between(PI - 0.05, -PI + 0.05) - 0.1).abs() < 1e-5);
    }
}
