//! La fumée des cheminées à bord des voitures : des bouffées qui montent, grossissent, dérivent
//! au vent et s'effacent. Elle fume doucement à l'arrêt, dru quand la voiture roule.
//!
//! Tout est décoratif et propre à la fenêtre : la vitesse d'une structure se lit dans le
//! déplacement de sa pose d'une image à l'autre.

use std::collections::HashMap;

use engine_render::{CubeInstance, Wind};
use engine_voxel::{GridId, SubGrid, TRAIN_CHIMNEY, World};
use glam::{IVec3, Vec2, Vec3};

use crate::VoxelGame;

/// Au-delà, une cheminée ne fume plus.
const REACH: f32 = 96.0;
/// Pas plus de flocons à la fois, et combien en fait une bouffée.
const LIMIT: usize = 900;
const FLAKES: usize = 4;
/// Rien à moins de `CLEAR` blocs de la caméra ; l'effacement s'étale sur `FADE` blocs au-delà.
const CLEAR: f32 = 1.5;
const FADE: f32 = 3.0;
/// Combien de temps vit une bouffée, en secondes.
const LIFE: f32 = 3.2;
/// Bouffées par seconde à l'arrêt, ce que chaque bloc par seconde y ajoute, et le plus qu'il y en
/// ait.
const IDLE_RATE: f32 = 1.2;
const SPEED_RATE: f32 = 1.6;
const TOP_RATE: f32 = 12.0;
/// Au-delà, la structure a sauté d'un endroit à l'autre : ce n'est pas une vitesse.
const JUMP: f32 = 40.0;

struct Puff {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    /// De 0 à 1 : sa nuance de gris et sa taille.
    grain: f32,
}

/// Une structure qui porte des cheminées.
#[derive(Default)]
struct Source {
    /// La version de ses blocs, et les cases de ses cheminées.
    revision: Option<u64>,
    chimneys: Vec<IVec3>,
    /// Sa place à l'image d'avant, et sa vitesse lissée.
    last: Option<Vec3>,
    speed: f32,
    /// La part de bouffée déjà due.
    due: f32,
}

#[derive(Default)]
pub struct SmokeFx {
    sources: HashMap<GridId, Source>,
    puffs: Vec<Puff>,
    seed: u32,
}

impl SmokeFx {
    /// Un nombre de 0 à 1, différent à chaque appel.
    fn random(&mut self) -> f32 {
        self.seed = self
            .seed
            .wrapping_mul(1_664_525)
            .wrapping_add(1_013_904_223);
        (self.seed >> 8) as f32 / (1 << 24) as f32
    }

    pub fn update(&mut self, dt: f32, grids: &[&SubGrid], eye: Vec3, wind: Wind) {
        if dt <= 0.0 {
            return;
        }
        self.sources
            .retain(|id, _| grids.iter().any(|grid| grid.id == *id));
        for grid in grids {
            let tops = self.chimney_tops(grid);
            if !tops.is_empty() {
                self.feed(dt, grid.id, grid.position, &tops, eye);
            }
        }
        self.drift(dt, wind);
    }

    /// Le haut de chaque cheminée d'une structure, dans le monde.
    fn chimney_tops(&mut self, grid: &SubGrid) -> Vec<Vec3> {
        let source = self.sources.entry(grid.id).or_default();
        if source.revision != Some(grid.revision()) {
            let registry = grid.world().registry();
            source.revision = Some(grid.revision());
            source.chimneys = grid
                .cells()
                .filter(|&cell| {
                    let def = registry.def(grid.world().block(cell));
                    def.behavior.as_deref() == Some(TRAIN_CHIMNEY)
                })
                .collect();
        }
        source
            .chimneys
            .iter()
            .map(|c| grid.to_world(c.as_vec3() + Vec3::new(0.5, 1.05, 0.5)))
            .collect()
    }

    /// Les bouffées montent, prennent le vent et s'effacent.
    fn drift(&mut self, dt: f32, wind: Wind) {
        for puff in &mut self.puffs {
            puff.age += dt;
            // Elle ralentit sa montée et prend le vent.
            let carry = wind.velocity(Vec2::new(puff.position.x, puff.position.z));
            let target = Vec3::new(carry.x, 0.9, carry.y);
            puff.velocity += (target - puff.velocity) * (1.2 * dt).min(1.0);
            puff.position += puff.velocity * dt;
        }
        self.puffs.retain(|puff| puff.age < LIFE);
    }

    /// Les nouvelles bouffées des cheminées `tops` d'une structure à la place `position`.
    fn feed(&mut self, dt: f32, id: GridId, position: Vec3, tops: &[Vec3], eye: Vec3) {
        let source = self.sources.entry(id).or_default();
        let moved = source.last.map_or(0.0, |last| position.distance(last));
        source.last = Some(position);
        let speed = Some(moved / dt).filter(|&s| s < JUMP).unwrap_or(0.0);
        source.speed += (speed - source.speed) * (4.0 * dt).min(1.0);
        if position.distance(eye) > REACH {
            return;
        }
        source.due += (IDLE_RATE + SPEED_RATE * source.speed).min(TOP_RATE) * dt;
        if source.due < 1.0 {
            return;
        }
        source.due = source.due.fract();
        // Une bouffée est un petit tas de flocons.
        for &top in tops.iter().cycle().take(tops.len() * FLAKES) {
            if self.puffs.len() >= LIMIT {
                break;
            }
            let drift = Vec3::new(self.random() - 0.5, 0.0, self.random() - 0.5);
            let grain = self.random();
            let rise = self.random();
            self.puffs.push(Puff {
                position: top + drift * 0.3 + Vec3::Y * 0.2 * rise,
                velocity: drift * 0.6 + Vec3::Y * (2.4 + 1.2 * rise),
                age: 0.0,
                grain,
            });
        }
    }

    pub fn instances(&self, world: &World, eye: Vec3, out: &mut Vec<CubeInstance>) {
        for puff in &self.puffs {
            // Près de la caméra, elle s'efface : le conducteur doit voir devant lui.
            let near = ((puff.position.distance(eye) - CLEAR) / FADE).clamp(0.0, 1.0);
            if near == 0.0 {
                continue;
            }
            let life = puff.age / LIFE;
            let size = 0.1 + 0.26 * life.sqrt() + 0.1 * puff.grain;
            let shade = 0.16 + 0.18 * puff.grain + 0.3 * life;
            let (sky, block) = world.light(puff.position.floor().as_ivec3());
            let mut cube = CubeInstance::new(puff.position, Vec3::splat(size), Vec3::splat(shade))
                .with_yaw(puff.grain * 6.0 + puff.age * (puff.grain - 0.5))
                .with_light(f32::from(sky) / 15.0, f32::from(block) / 15.0);
            cube.opacity = 0.85 * (1.0 - life * life) * near;
            out.push(cube);
        }
    }
}

impl VoxelGame {
    /// Fait fumer les cheminées autour de la caméra, au vent du moment.
    pub(crate) fn update_smoke(&mut self, dt: f32) {
        let wind = self.wind();
        let eye = self.client.camera.position;
        let grids: Vec<_> = self
            .client
            .view
            .entities
            .instrument_models()
            .filter_map(|(grid, state)| state.heat.is_some().then_some(grid))
            .collect();
        self.client.smoke_fx.update(dt, &grids, eye, wind);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn puffs_after(speed: f32) -> (usize, f32) {
        let mut fx = SmokeFx::default();
        let calm = Wind {
            strength: 0.0,
            ..Wind::default()
        };
        let mut position = Vec3::ZERO;
        for _ in 0..180 {
            position.x += speed / 60.0;
            fx.feed(
                1.0 / 60.0,
                GridId(1),
                position,
                &[position + Vec3::Y],
                position,
            );
            fx.drift(1.0 / 60.0, calm);
        }
        let highest = fx.puffs.iter().fold(0.0f32, |m, p| m.max(p.position.y));
        (fx.puffs.len(), highest)
    }

    #[test]
    fn a_chimney_smokes_more_when_its_car_rolls() {
        let (idle, height) = puffs_after(0.0);
        let (rolling, _) = puffs_after(4.0);
        assert!(idle >= 1 && rolling > 3 * idle, "{idle} puis {rolling}");
        assert!(height > 2.0, "la fumée monte : {height}");
    }
}
