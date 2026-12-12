//! Le vol des oiseaux (lot F2 du plan faune) : un corps qui se déplace en trois dimensions sans
//! gravité, des allées et venues à quelques blocs du sol, et de temps en temps un atterrissage :
//! l'oiseau se pose, reste immobile quelques secondes, puis repart. Effrayé, il décolle droit
//! devant lui, loin du joueur.
//!
//! L'oiseau ne traverse ni les blocs pleins ni l'eau (il se pose sur sa surface, comme une
//! mouette). Il n'a pas de chemin à calculer : il va tout droit et change d'avis devant un obstacle.

use crate::components::{Collider, Wander};
use crate::mobs::GameRng;
use engine_voxel::{PlayerBody, World};
use glam::{IVec3, Vec3};

/// Jusqu'où (blocs) on cherche le sol sous un oiseau.
const SEARCH_DEPTH: i32 = 24;
/// Sous cette hauteur (blocs), un oiseau est posé.
const PERCHED: f32 = 0.03;
/// Un oiseau reste entre ces altitudes (blocs au-dessus du sol) quand il vole.
const CRUISE: (f32, f32) = (3.0, 9.0);

/// Un bloc que l'oiseau ne traverse pas : plein, ou liquide.
fn blocks(world: &World, at: IVec3) -> bool {
    let def = world.registry().def(world.block(at));
    def.solid || def.fluid.is_some()
}

/// La boîte de l'oiseau ne touche aucun bloc plein ni liquide.
pub fn fits(world: &World, position: Vec3, width: f32, height: f32) -> bool {
    let min = position - Vec3::new(width * 0.5, 0.0, width * 0.5);
    let max = position + Vec3::new(width * 0.5, height, width * 0.5);
    let first = min.floor().as_ivec3();
    let last = (max - Vec3::splat(0.0001)).floor().as_ivec3();
    for x in first.x..=last.x {
        for y in first.y..=last.y {
            for z in first.z..=last.z {
                if blocks(world, IVec3::new(x, y, z)) {
                    return false;
                }
            }
        }
    }
    true
}

/// La hauteur (blocs) entre les pieds et le sol (ou l'eau) dessous ; `None` s'il n'y en a pas à
/// moins de [`SEARCH_DEPTH`] blocs.
pub fn ground_gap(world: &World, position: Vec3) -> Option<f32> {
    let top = position.floor().as_ivec3();
    (0..=SEARCH_DEPTH)
        .map(|dy| IVec3::new(top.x, top.y - dy, top.z))
        .find(|at| blocks(world, *at))
        .map(|at| (position.y - (at.y + 1) as f32).max(0.0))
}

/// Le déplacement d'un oiseau : la vitesse voulue (`desired`, avec sa composante verticale), par
/// petits pas qui gardent la boîte hors des blocs ; posé sur le sol, il s'y colle.
pub fn step(body: &mut PlayerBody, world: &World, desired: Vec3, dt: f32) {
    body.in_liquid = false;
    body.submersion = 0.0;
    body.exit_boost = false;
    body.splash = 0.0;
    body.velocity = desired + body.impulse;
    let steps = (body.velocity.length() * dt / 0.08).ceil().max(1.0) as u32;
    for _ in 0..steps {
        for axis in [1, 0, 2] {
            let mut next = body.position;
            next[axis] += body.velocity[axis] * dt / steps as f32;
            if fits(world, next, body.width, body.height) {
                body.position = next;
            } else {
                body.velocity[axis] = 0.0;
            }
        }
    }
    body.impulse *= (1.0 - dt * 3.0).max(0.0);
    // Tout près du sol et ne montant pas : il se pose.
    body.on_ground = false;
    if desired.y <= 0.0
        && let Some(gap) = ground_gap(world, body.position)
        && gap < 0.15
    {
        body.position.y -= gap;
        body.on_ground = true;
    }
}

/// La direction voulue (3D, unitaire) ou `Vec3::ZERO` quand l'oiseau reste posé.
pub fn wander(
    world: &World,
    position: Vec3,
    collider: &Collider,
    wander: &mut Wander,
    rng: &mut GameRng,
    player: Option<Vec3>,
) -> Vec3 {
    let gap = ground_gap(world, position).unwrap_or(f32::MAX);
    let free = |direction: Vec3| {
        fits(
            world,
            position + direction * 0.7,
            collider.width,
            collider.height,
        )
    };
    // La peur : il décolle droit devant lui, loin du joueur.
    if wander.panic > 0.0
        && let Some(from) = player
    {
        let flat = Vec3::new(position.x - from.x, 0.0, position.z - from.z).normalize_or_zero();
        let direction = (flat + Vec3::Y * 0.6).normalize_or_zero();
        wander.landing = false;
        wander.direction = if free(direction) { direction } else { Vec3::Y };
        wander.timer = 1.0;
        return wander.direction;
    }
    if gap < PERCHED {
        // Il vient de se poser : il se repose un moment.
        if wander.landing {
            wander.landing = false;
            wander.timer = 5.0 + rng.next_f32() * 10.0;
            wander.direction = Vec3::ZERO;
        }
        if wander.timer > 0.0 {
            return Vec3::ZERO;
        }
        // Il repart, en montant.
        let angle = rng.next_f32() * std::f32::consts::TAU;
        wander.timer = 3.0 + rng.next_f32() * 5.0;
        let direction = Vec3::new(angle.cos(), 0.9, angle.sin()).normalize();
        wander.direction = if free(direction) { direction } else { Vec3::Y };
        return wander.direction;
    }
    // La dernière ligne droite d'un atterrissage : tout droit vers le bas, doucement.
    if wander.landing && gap < 1.5 {
        let flat = Vec3::new(wander.direction.x, 0.0, wander.direction.z) * 0.3;
        let direction = (flat - Vec3::Y).normalize();
        wander.direction = if fits(
            world,
            position + Vec3::new(flat.x, 0.0, flat.z) * 0.7,
            collider.width,
            collider.height,
        ) {
            direction
        } else {
            -Vec3::Y
        };
        return wander.direction;
    }
    // En vol : de temps en temps une nouvelle idée, ou devant un obstacle.
    if wander.timer <= 0.0 || wander.direction == Vec3::ZERO || !free(wander.direction) {
        let angle = rng.next_f32() * std::f32::consts::TAU;
        if !wander.landing && gap < CRUISE.1 + 3.0 && rng.next_f32() < 0.3 {
            wander.landing = true;
        }
        wander.timer = if wander.landing {
            12.0
        } else {
            2.0 + rng.next_f32() * 3.0
        };
        let climb = if wander.landing {
            -0.8
        } else if gap < CRUISE.0 {
            0.7
        } else if gap > CRUISE.1 {
            -0.5
        } else {
            (rng.next_f32() - 0.5) * 0.5
        };
        let direction = Vec3::new(angle.cos(), climb, angle.sin()).normalize();
        wander.direction = if free(direction) {
            direction
        } else if free(Vec3::Y) {
            Vec3::Y
        } else {
            Vec3::ZERO
        };
    }
    wander.direction
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mobs::tests::{blocks as registry_blocks, sim};
    use engine_voxel::PlayerBody;

    fn platform(world: &mut engine_ecs::World, y: i32) {
        let stone = registry_blocks().id("core:stone").unwrap();
        let shared = crate::shared::StreamerExt::streamer(world);
        let mut streamer = shared.borrow_mut();
        for x in -10..10 {
            for z in -10..10 {
                streamer.set_block_raw(IVec3::new(x, y, z), stone);
            }
        }
    }

    #[test]
    fn a_bird_stays_out_of_blocks_lands_and_takes_off_again() {
        let mut world = sim();
        platform(&mut world, 150);
        let shared = crate::shared::StreamerExt::streamer(&world);
        let streamer = shared.borrow();
        let voxels = streamer.world();
        // Du plafond de pierre : rien ne passe, et le sol se mesure bien.
        assert!(!fits(voxels, Vec3::new(0.5, 150.0, 0.5), 0.3, 0.3));
        assert!(fits(voxels, Vec3::new(0.5, 151.0, 0.5), 0.3, 0.3));
        assert_eq!(ground_gap(voxels, Vec3::new(0.5, 151.0, 0.5)), Some(0.0));
        assert!((ground_gap(voxels, Vec3::new(0.5, 155.5, 0.5)).unwrap() - 4.5).abs() < 1e-4);
        // Une descente tout droit : l'oiseau se pose sur la pierre, sans la traverser.
        let mut body = PlayerBody::with_size(Vec3::new(0.5, 156.0, 0.5), 0.3, 0.3);
        for _ in 0..600 {
            step(&mut body, voxels, Vec3::new(0.0, -2.0, 0.0), 1.0 / 60.0);
        }
        assert!(body.on_ground);
        assert!(
            (body.position.y - 151.0).abs() < 1e-3,
            "y = {}",
            body.position.y
        );
        // Posé, il reste en place jusqu'à la fin de son repos, puis repart vers le haut.
        let collider = Collider {
            width: 0.3,
            height: 0.3,
            ..Collider::default()
        };
        let mut idea = Wander::default();
        let mut rng = GameRng(3);
        idea.timer = 2.0;
        let at = body.position;
        assert_eq!(
            wander(voxels, at, &collider, &mut idea, &mut rng, None),
            Vec3::ZERO
        );
        idea.timer = 0.0;
        let up = wander(voxels, at, &collider, &mut idea, &mut rng, None);
        assert!(up.y > 0.5, "il décolle : {up}");
    }

    #[test]
    fn a_frightened_bird_flies_away_from_the_player() {
        let mut world = sim();
        platform(&mut world, 150);
        let shared = crate::shared::StreamerExt::streamer(&world);
        let streamer = shared.borrow();
        let collider = Collider {
            width: 0.3,
            height: 0.3,
            ..Collider::default()
        };
        let mut idea = Wander {
            panic: 3.0,
            ..Wander::default()
        };
        let mut rng = GameRng(9);
        let direction = wander(
            streamer.world(),
            Vec3::new(2.5, 155.0, 0.5),
            &collider,
            &mut idea,
            &mut rng,
            Some(Vec3::new(0.5, 151.0, 0.5)),
        );
        assert!(direction.x > 0.5 && direction.y > 0.3, "{direction}");
    }
}
