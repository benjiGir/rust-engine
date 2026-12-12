//! Les volatiles aquatiques (canards, oies ; lot F2 du plan faune) : elles marchent comme les
//! autres animaux, mais vont d'elles-mêmes à l'eau voisine, y flottent et la parcourent, puis
//! regagnent parfois la rive.
//!
//! Le chemin ordinaire (`mobs/navigation.rs`) ne traverse pas l'eau : sur l'eau comme dans la marche
//! vers elle, on va donc tout droit, en changeant d'avis devant un obstacle. Le corps flotte sans
//! rien faire (la poussée de l'eau de `PlayerBody` le porte).

use crate::components::{Collider, Wander};
use crate::mobs::GameRng;
use engine_voxel::World;
use glam::{IVec3, Vec3};

/// À quelle distance (blocs) une volatile à terre repère l'eau.
const WATER_SIGHT: i32 = 9;
/// À quelle distance (blocs) une volatile sur l'eau repère la rive.
const SHORE_SIGHT: i32 = 12;
/// Chance par seconde, à terre, de partir vers l'eau proche.
const URGE: f32 = 0.18;
/// Durée (secondes) d'une marche vers l'eau.
const JOURNEY: f32 = 5.0;

fn is_water(world: &World, at: IVec3) -> bool {
    world.registry().def(world.block(at)).fluid.as_deref() == Some("core:water")
}

/// Le point d'eau à la surface (de l'eau, sans eau au-dessus) sous les pieds ou juste en dessous.
fn surface_water(world: &World, point: Vec3) -> bool {
    let cell = point.floor().as_ivec3();
    [0, -1].into_iter().any(|dy| {
        let at = cell + IVec3::Y * dy;
        is_water(world, at) && !is_water(world, at + IVec3::Y)
    })
}

/// Un sol où se tenir : un bloc plein avec de l'air au-dessus.
fn shore(world: &World, point: Vec3) -> bool {
    let cell = point.floor().as_ivec3();
    (-1..=1).any(|dy| {
        let at = cell + IVec3::Y * dy;
        world.is_solid(at) && !world.is_solid(at + IVec3::Y) && !is_water(world, at + IVec3::Y)
    })
}

/// La direction horizontale du plus proche point qui répond à `wanted`, parmi 16 directions.
fn nearest(
    world: &World,
    position: Vec3,
    reach: i32,
    wanted: impl Fn(&World, Vec3) -> bool,
) -> Option<Vec3> {
    for distance in 2..=reach {
        for step in 0..16 {
            let angle = step as f32 / 16.0 * std::f32::consts::TAU;
            let direction = Vec3::new(angle.cos(), 0.0, angle.sin());
            if wanted(world, position + direction * distance as f32) {
                return Some(direction);
            }
        }
    }
    None
}

/// La direction voulue (horizontale) d'une volatile aquatique, ou `None` : à terre et sans envie
/// d'eau, elle suit son errance ordinaire.
pub fn steer(
    world: &World,
    position: Vec3,
    collider: &Collider,
    wander: &mut Wander,
    rng: &mut GameRng,
    dt: f32,
) -> Option<Vec3> {
    wander.journey = (wander.journey - dt).max(0.0);
    if collider.in_liquid {
        // Sur l'eau : une nouvelle idée de temps en temps, ou devant la berge.
        let ahead = position + wander.direction * 0.9;
        let blocked = wander.direction != Vec3::ZERO && !surface_water(world, ahead);
        // Retourner à terre n'est pas un obstacle : on y va exprès.
        if wander.timer <= 0.0 || (blocked && wander.journey <= 0.0) {
            wander.timer = 2.0 + rng.next_f32() * 5.0;
            if rng.next_f32() < 0.25
                && let Some(to_shore) = nearest(world, position, SHORE_SIGHT, shore)
            {
                // Vers la rive, jusqu'à poser les pattes.
                wander.direction = to_shore;
                wander.journey = 6.0;
            } else {
                wander.journey = 0.0;
                let angle = rng.next_f32() * std::f32::consts::TAU;
                let direction = Vec3::new(angle.cos(), 0.0, angle.sin());
                wander.direction = if rng.next_f32() < 0.2 {
                    Vec3::ZERO
                } else if surface_water(world, position + direction * 0.9) {
                    direction
                } else {
                    Vec3::ZERO
                };
            }
        }
        return Some(wander.direction);
    }
    // À terre : parfois l'envie d'aller nager.
    if wander.journey > 0.0 {
        return Some(wander.direction);
    }
    if rng.next_f32() < URGE * dt
        && let Some(to_water) = nearest(world, position, WATER_SIGHT, surface_water)
    {
        wander.direction = to_water;
        wander.journey = JOURNEY;
        wander.timer = 0.0;
        return Some(wander.direction);
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::tests::{blocks, sim};

    /// Un bassin d'eau de 6 × 6 dans une dalle de pierre.
    fn pond(world: &mut engine_ecs::World) {
        let stone = blocks().id("core:stone").unwrap();
        let water = blocks().id("core:water").unwrap();
        let shared = crate::shared::StreamerExt::streamer(world);
        let mut streamer = shared.borrow_mut();
        for x in -12..12 {
            for z in -12..12 {
                streamer.set_block_raw(IVec3::new(x, 150, z), stone);
                if (3..9).contains(&x) && (-3..3).contains(&z) {
                    streamer.set_block_raw(IVec3::new(x, 150, z), water);
                }
            }
        }
    }

    #[test]
    fn a_duck_on_the_bank_sees_the_pond_and_walks_to_it() {
        let mut world = sim();
        pond(&mut world);
        let shared = crate::shared::StreamerExt::streamer(&world);
        let streamer = shared.borrow();
        let voxels = streamer.world();
        assert!(surface_water(voxels, Vec3::new(5.5, 151.0, 0.5)));
        assert!(!surface_water(voxels, Vec3::new(-5.5, 151.0, 0.5)));
        let toward = nearest(
            voxels,
            Vec3::new(0.5, 151.0, 0.5),
            WATER_SIGHT,
            surface_water,
        )
        .expect("l'eau est à 3 blocs");
        assert!(toward.x > 0.5);
        // De la rive de l'autre côté : trop loin pour la voir.
        assert!(
            nearest(
                voxels,
                Vec3::new(-8.5, 151.0, 0.5),
                WATER_SIGHT,
                surface_water
            )
            .is_none()
        );
        // Sur l'eau, la rive existe.
        assert!(shore(voxels, Vec3::new(2.5, 151.0, 0.5)));
    }
}
