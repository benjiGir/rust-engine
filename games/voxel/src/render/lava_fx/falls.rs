//! Le pied des chutes de lave : il bouillonne, jette des paquets incandescents et rougeoie.
//!
//! Comme pour les cascades d'eau, les pieds sont cherchés autour du joueur, quelques milliers de
//! cases par image : rien n'est à tenir à jour quand la lave change.

use engine_render::CubeInstance;
use engine_voxel::World;
use glam::{IVec3, Vec3};

use super::{Bubble, Drop, LavaFx, MAX_BUBBLES, MAX_DROPS, exposed, lava_at, surface};

const REACH: i32 = 20;
const RISE: i32 = 14;
const SIDE: i32 = 2 * REACH + 1;
const LEVELS: i32 = 2 * RISE + 1;
const CELLS_PER_FRAME: i32 = 2500;
/// Au-delà de cette hauteur, une chute n'éclabousse pas plus fort.
const FULL_HEIGHT: u8 = 6;
/// Une large chute ne multiplie pas les particules sans fin.
const BUSY_FEET: usize = 10;
/// Paquets projetés et bulles par seconde et par pied.
const SPARKS: f32 = 7.0;
const BOILS: f32 = 3.0;
const SIDES: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Foot {
    pub(super) cell: IVec3,
    height: u8,
}

#[derive(Default)]
pub(super) struct Falls {
    pub(super) feet: Vec<Foot>,
    found: Vec<Foot>,
    center: IVec3,
    cursor: i32,
    sparks: f32,
    boils: f32,
    time: f32,
}

/// Une lave qui tombe se voit de côté : de la lave avec de l'air à côté d'elle.
fn falling(world: &World, cell: IVec3) -> bool {
    lava_at(world, cell).is_some() && SIDES.iter().any(|&side| world.block(cell + side).is_air())
}

/// La chute qui finit en `cell` : au moins deux cases qui tombent l'une sur l'autre, posées sur
/// autre chose (un bassin, une nappe qui s'étale, la roche).
fn foot_at(world: &World, cell: IVec3) -> Option<Foot> {
    if !falling(world, cell) || !falling(world, cell + IVec3::Y) || falling(world, cell - IVec3::Y)
    {
        return None;
    }
    let height = (1..i32::from(FULL_HEIGHT))
        .take_while(|&up| falling(world, cell + IVec3::Y * up))
        .count() as u8
        + 1;
    Some(Foot { cell, height })
}

impl Falls {
    fn search(&mut self, world: &World, eye: Vec3) {
        if self.cursor == 0 {
            self.center = eye.floor().as_ivec3();
        }
        let end = (self.cursor + CELLS_PER_FRAME).min(SIDE * SIDE * LEVELS);
        for i in self.cursor..end {
            let offset = IVec3::new(i % SIDE, i / (SIDE * SIDE), (i / SIDE) % SIDE);
            let cell = self.center + offset - IVec3::new(REACH, RISE, REACH);
            self.found.extend(foot_at(world, cell));
        }
        self.cursor = end;
        if end == SIDE * SIDE * LEVELS {
            self.cursor = 0;
            self.feet = std::mem::take(&mut self.found);
        }
    }

    /// Le rougeoiement de l'air au pied de chaque chute.
    pub(super) fn instances(&self, camera: Vec3, out: &mut Vec<CubeInstance>) {
        for (i, foot) in self.feet.iter().take(32).enumerate() {
            let center = foot.cell.as_vec3() + Vec3::new(0.5, 0.2, 0.5);
            if center.distance_squared(camera) < 2.5 * 2.5 {
                continue;
            }
            let beat = 0.85 + 0.15 * (self.time * 3.1 + i as f32 * 1.7).sin();
            let mut glow = CubeInstance::new(center, Vec3::splat(2.2), Vec3::new(1.0, 0.36, 0.04))
                .with_soft_particle();
            glow.opacity = 0.16 * beat;
            out.push(glow);
        }
    }
}

impl LavaFx {
    pub(super) fn lavafalls(&mut self, world: &World, eye: Vec3, dt: f32) {
        self.falls.time += dt;
        self.falls.search(world, eye);
        let count = self.falls.feet.len();
        if count == 0 {
            return;
        }
        let share = count.min(BUSY_FEET) as f32;
        self.falls.sparks += SPARKS * share * dt;
        self.falls.boils += BOILS * share * dt;
        while self.falls.sparks >= 1.0 {
            self.falls.sparks -= 1.0;
            self.spark(world);
        }
        while self.falls.boils >= 1.0 {
            self.falls.boils -= 1.0;
            self.boil(world);
        }
    }

    fn pick_foot(&mut self) -> Foot {
        let count = self.falls.feet.len();
        let index = (self.random() * count as f32) as usize % count;
        self.falls.feet[index]
    }

    /// Un paquet de lave arraché au pied, du côté libre.
    fn spark(&mut self, world: &World) {
        let foot = self.pick_foot();
        let side = SIDES[(self.random() * 4.0) as usize % 4];
        let beside = foot.cell + side;
        if self.drops.len() >= MAX_DROPS || world.is_solid(beside) {
            return;
        }
        let strength = f32::from(foot.height) / f32::from(FULL_HEIGHT);
        let away = side.as_vec3();
        let across = Vec3::new(away.z, 0.0, away.x) * (self.random() - 0.5);
        let mut position = foot.cell.as_vec3() + Vec3::new(0.5, 0.15, 0.5) + away * 0.62 + across;
        if lava_at(world, beside).is_some() {
            position.y = surface(world, beside, position.x, position.z) + 0.05;
        }
        let speed = 0.5 + self.random() * 1.6 * strength;
        let up = 1.4 + self.random() * 2.8 * strength;
        let radius = 0.022 + self.random() * self.random() * 0.05;
        self.drops.push(Drop {
            position,
            velocity: away * speed + across + Vec3::Y * up,
            radius,
            age: 0.0,
        });
    }

    /// Une grosse bulle à la surface, tout près de l'impact.
    fn boil(&mut self, world: &World) {
        let foot = self.pick_foot();
        let reach = IVec3::new(
            (self.random() * 5.0) as i32 - 2,
            -(self.random() * 2.0) as i32,
            (self.random() * 5.0) as i32 - 2,
        );
        let cell = foot.cell + reach;
        if self.bubbles.len() >= MAX_BUBBLES || !exposed(world, cell) {
            return;
        }
        let x = cell.x as f32 + 0.2 + self.random() * 0.6;
        let z = cell.z as f32 + 0.2 + self.random() * 0.6;
        let radius = 0.08 + self.random() * 0.11;
        let life = 0.25 + self.random() * 0.45;
        self.bubbles.push(Bubble {
            cell,
            center: Vec3::new(x, surface(world, cell, x, z), z),
            radius,
            age: 0.0,
            life,
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_lava_fall_has_one_foot_and_sprays_around_it() {
        let mut world = World::new();
        let lava = world.registry().id("core:lava").unwrap();
        let stone = world.registry().id("core:stone").unwrap();
        for x in -4..=4 {
            for z in -4..=4 {
                world.set_block(IVec3::new(x, 0, z), stone);
            }
        }
        for y in 1..6 {
            world.set_block(IVec3::new(0, y, 0), lava);
        }
        let mut fx = LavaFx::default();
        let eye = Vec3::new(0.5, 4.0, -5.0);
        let mut sprayed = false;
        for _ in 0..120 {
            fx.update(1.0 / 30.0, &world, eye);
            sprayed |= !fx.drops.is_empty();
        }
        assert_eq!(
            fx.falls.feet,
            [Foot {
                cell: IVec3::new(0, 1, 0),
                height: 5
            }]
        );
        assert!(sprayed);
    }
}
