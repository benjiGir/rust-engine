//! Les cascades vues du joueur : au pied d'une chute, des gouttes qui rejaillissent, une brume
//! et l'eau qui bouillonne.
//!
//! Les pieds de chute sont cherchés autour du joueur, quelques milliers de cases par image : une
//! passe complète prend moins d'une seconde, et rien n'est à tenir à jour quand l'eau change.

use engine_render::CubeInstance;
use engine_voxel::World;
use glam::{IVec3, Vec2, Vec3};

use super::{Particle, WaterFx, water_at};

/// Le côté de la zone cherchée : `2 * REACH + 1` cases à plat, `2 * RISE + 1` en hauteur.
const REACH: i32 = 24;
const RISE: i32 = 16;
const SIDE: i32 = 2 * REACH + 1;
const LEVELS: i32 = 2 * RISE + 1;
/// Cases regardées par image.
const CELLS_PER_FRAME: i32 = 4000;
/// Au-delà de cette hauteur, une chute n'éclabousse pas plus fort.
const FULL_HEIGHT: u8 = 8;
/// Une large cascade ne multiplie pas les particules sans fin.
const BUSY_FEET: f32 = 16.0;
/// Gouttes et nuages de brume par seconde, pour une haute chute d'un bloc de large.
const DROPS: f32 = 60.0;
const PUFFS: f32 = 9.0;
/// Gouttes qui se détachent le long de la chute, par seconde et par bloc de haut.
const SHED: f32 = 5.0;
const PUFF_LIFE: f32 = 1.6;
/// Délai entre deux secousses de la surface au pied des chutes.
const CHURN: f32 = 0.09;

/// Le pied d'une chute : sa case la plus basse et sa hauteur en blocs.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Foot {
    cell: IVec3,
    height: u8,
}

#[derive(Default)]
pub(super) struct Falls {
    feet: Vec<Foot>,
    found: Vec<Foot>,
    center: IVec3,
    cursor: i32,
    drops: f32,
    puffs: f32,
    shed: f32,
    churn: f32,
    mist: Vec<Particle>,
}

/// Une eau qui tombe se voit de côté : de l'eau avec de l'air à côté d'elle.
fn exposed(world: &World, cell: IVec3) -> bool {
    water_at(world, cell)
        && [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
            .into_iter()
            .any(|side| world.block(cell + side).is_air())
}

/// La chute qui finit en `cell`, s'il y en a une : au moins deux cases d'eau exposée l'une sur
/// l'autre, posées sur autre chose (un bassin, une nappe qui s'étale, la roche).
fn foot_at(world: &World, cell: IVec3) -> Option<Foot> {
    if !exposed(world, cell) || !exposed(world, cell + IVec3::Y) || exposed(world, cell - IVec3::Y)
    {
        return None;
    }
    let height = (1..i32::from(FULL_HEIGHT))
        .take_while(|&up| exposed(world, cell + IVec3::Y * up))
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

    pub(super) fn instances(&self, camera: Vec3, out: &mut Vec<CubeInstance>) {
        for puff in &self.mist {
            if puff.position.distance_squared(camera) < 2.5 * 2.5 {
                continue;
            }
            let life = puff.age / PUFF_LIFE;
            let mut cube = CubeInstance::new(
                puff.position,
                Vec3::splat(puff.size * (1.0 + 1.6 * life)),
                Vec3::new(0.86, 0.92, 0.95),
            )
            .with_soft_particle();
            cube.opacity = 0.3 * (life * 6.0).min(1.0) * (1.0 - life);
            out.push(cube);
        }
    }
}

impl WaterFx {
    /// Anime les pieds de chute autour du joueur.
    pub(super) fn waterfalls(&mut self, world: &World, eye: Vec3, dt: f32) {
        self.falls.search(world, eye);
        for puff in &mut self.falls.mist {
            puff.age += dt;
            puff.position += puff.velocity * dt;
            puff.velocity *= 1.0 - 0.9 * dt.min(1.0);
        }
        self.falls.mist.retain(|p| p.age < PUFF_LIFE);
        let count = self.falls.feet.len();
        if count == 0 {
            return;
        }
        let share = (count as f32).min(BUSY_FEET);
        self.falls.drops += DROPS * share * dt;
        self.falls.puffs += PUFFS * share * dt;
        while self.falls.drops >= 1.0 {
            self.falls.drops -= 1.0;
            let (center, strength) = self.pick_foot();
            let angle = self.random() * std::f32::consts::TAU;
            let up = 1.2 + self.random() * 4.2 * strength;
            let speed = 0.6 + self.random() * 2.0;
            let size = 0.025 + self.random() * self.random() * 0.07;
            self.drop_from(center - Vec3::Y * 0.15, angle, 0.45, speed, up, size);
        }
        while self.falls.puffs >= 1.0 {
            self.falls.puffs -= 1.0;
            let (center, strength) = self.pick_foot();
            let drift = Vec3::new(self.random() - 0.5, 0.0, self.random() - 0.5);
            let rise = 0.3 + self.random() * 1.2 * strength;
            self.puff(
                center + drift * 1.2 + Vec3::Y * 0.3,
                drift * 1.1 + Vec3::Y * rise,
                0.7,
                0.0,
            );
        }
        // La chute s'effiloche : des gouttes s'en détachent sur toute sa hauteur.
        self.falls.shed += SHED * share * dt * 3.0;
        while self.falls.shed >= 1.0 {
            self.falls.shed -= 1.0;
            let (center, strength) = self.pick_foot();
            let height = self.random() * strength * f32::from(FULL_HEIGHT);
            let angle = self.random() * std::f32::consts::TAU;
            let side = Vec3::new(angle.cos(), 0.0, angle.sin());
            let speed = 0.2 + self.random() * 0.7;
            let fall = 1.0 + self.random() * 3.0;
            let size = 0.025 + self.random() * 0.03;
            self.drops.push(Particle {
                position: center + side * 0.55 + Vec3::Y * height,
                velocity: side * speed - Vec3::Y * fall,
                surface: center.y - 0.15,
                age: 0.0,
                size,
            });
        }
        // Le bassin bouillonne : des bosses et des creux au hasard autour de chaque pied.
        self.falls.churn += dt;
        if self.falls.churn >= CHURN {
            self.falls.churn = 0.0;
            for i in 0..count.min(32) {
                let foot = self.falls.feet[i];
                let angle = self.random() * std::f32::consts::TAU;
                let around = Vec2::new(angle.cos(), angle.sin()) * 0.9;
                let at = foot.cell.as_vec3() + Vec3::new(0.5 + around.x, 0.0, 0.5 + around.y);
                let strength = f32::from(foot.height) / f32::from(FULL_HEIGHT);
                let sign = if self.random() < 0.5 { -1.0 } else { 1.0 };
                self.disturb(at, 0.55, sign * (0.05 + 0.08 * strength));
                let middle = foot.cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
                self.froth(middle, 1.5 + strength, 0.08 + 0.12 * strength);
                self.froth(at, 0.7, 0.2 * strength);
            }
        }
    }

    /// Un nuage d'eau pulvérisée, déjà vieux de `age` (0 : il vivra [`PUFF_LIFE`]).
    pub(super) fn puff(&mut self, position: Vec3, velocity: Vec3, size: f32, age: f32) {
        self.falls.mist.push(Particle {
            position,
            velocity,
            surface: position.y,
            age: age * PUFF_LIFE,
            size,
        });
    }

    /// Un pied de chute au hasard : le point de l'impact et la force, de 0 à 1.
    fn pick_foot(&mut self) -> (Vec3, f32) {
        let count = self.falls.feet.len();
        let index = (self.random() * count as f32) as usize % count;
        let foot = self.falls.feet[index];
        (
            foot.cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5),
            f32::from(foot.height) / f32::from(FULL_HEIGHT),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fall_has_one_foot_and_a_lake_has_none() {
        let mut world = World::new();
        let water = world.registry().id("core:water").unwrap();
        // Un lac de 5 × 5, puis une colonne qui tombe en son milieu.
        for x in 0..5 {
            for z in 0..5 {
                world.set_block(IVec3::new(x, 0, z), water);
            }
        }
        let feet = |world: &World| -> Vec<Foot> {
            (-1..9)
                .flat_map(|y| (-1..6).flat_map(move |x| (-1..6).map(move |z| IVec3::new(x, y, z))))
                .filter_map(|cell| foot_at(world, cell))
                .collect()
        };
        assert_eq!(feet(&world), []);
        for y in 1..6 {
            world.set_block(IVec3::new(2, y, 2), water);
        }
        assert_eq!(
            feet(&world),
            [Foot {
                cell: IVec3::new(2, 1, 2),
                height: 5
            }]
        );
    }
}
