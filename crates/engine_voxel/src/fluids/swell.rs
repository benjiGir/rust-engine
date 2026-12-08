//! La houle côté processeur : la même que celle du shader (`engine_render/src/water.wgsl`), pour
//! que ce qui flotte suive la surface qu'on voit.
//!
//! Elle ne dépend que du lieu, de l'heure du serveur et de la couverture du ciel : le serveur, qui
//! porte les vaisseaux, et les fenêtres, qui la dessinent, trouvent la même sans rien s'envoyer.

use std::f64::consts::PI;

use glam::{IVec3, Vec3};

use crate::world::World;

/// Les trois trains de vagues : vecteur d'onde, pulsation (rad/s), part de la hauteur.
const WAVES: [([f32; 2], f32, f32); 3] = [
    ([0.62, 0.33], 1.35, 0.52),
    ([-0.41, 0.94], 1.75, 0.31),
    ([1.18, -0.76], 2.25, 0.17),
];
/// La durée au bout de laquelle les trois pulsations se retrouvent (leur diviseur commun est
/// 0,05 rad/s) : l'heure y est ramenée, sans saut, pour que les sinus restent précis.
const PERIOD: f64 = 40.0 * PI;

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Swell {
    /// Secondes, ramenées à une période.
    pub time: f32,
    /// De 0 (calme plat) à 1 (tempête).
    pub strength: f32,
}

impl Swell {
    /// `seconds` : l'heure du serveur ; `overcast` : la couverture du ciel, de 0 à 1.
    pub fn new(seconds: f64, overcast: f32) -> Self {
        Self {
            time: seconds.rem_euclid(PERIOD) as f32,
            strength: 0.25 + 0.75 * overcast.clamp(0.0, 1.0),
        }
    }

    /// La hauteur de la vague au point (x, z), autour de la surface au repos.
    pub fn height(&self, x: f32, z: f32) -> f32 {
        let waves: f32 = WAVES
            .iter()
            .map(|&([kx, kz], pulse, share)| share * (x * kx + z * kz - self.time * pulse).sin())
            .sum();
        waves * (0.04 + 0.065 * self.strength)
    }

    /// De combien la houle soulève la surface près de `at`. Comme au dessin, seuls les coins de
    /// pleine eau bougent : une rive, une chute ou une eau qui coule les retiennent.
    pub fn lift(&self, world: &World, at: Vec3) -> f32 {
        let (x, z) = (at.x.floor() as i32, at.z.floor() as i32);
        let top = (at.y + 0.5).floor() as i32;
        let Some(y) = (top - 2..=top).rev().find(|&y| {
            let cell = IVec3::new(x, y, z);
            is_water(world, cell) && world.block(cell + IVec3::Y).is_air()
        }) else {
            return 0.0;
        };
        let corner = |dx: i32, dz: i32| {
            let c = IVec3::new(x + dx, y, z + dz);
            if open_corner(world, c) {
                self.height(c.x as f32, c.z as f32)
            } else {
                0.0
            }
        };
        let (fx, fz) = (at.x - x as f32, at.z - z as f32);
        let near = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * fx;
        let far = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * fx;
        near + (far - near) * fz
    }
}

fn is_water(world: &World, cell: IVec3) -> bool {
    world.registry().def(world.block(cell)).fluid.as_deref() == Some("core:water")
}

/// Quatre cellules d'eau pleine à l'air libre autour du coin.
fn open_corner(world: &World, corner: IVec3) -> bool {
    [(-1, -1), (0, -1), (-1, 0), (0, 0)]
        .into_iter()
        .all(|(dx, dz)| {
            let cell = corner + IVec3::new(dx, 0, dz);
            is_water(world, cell)
                && world.block(cell + IVec3::Y).is_air()
                && world
                    .fluid_amount(cell)
                    .is_none_or(|a| i32::from(a) >= crate::fluids::sim::FULL)
        })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_shader_draws_the_same_waves() {
        let shader = include_str!("../../../engine_render/src/water.wgsl");
        for (name, ([kx, kz], pulse, share)) in ["a", "b", "c"].into_iter().zip(WAVES) {
            for line in [
                format!("let {name} = vec2<f32>({kx:.2}, {kz:.2});"),
                format!("let p{name} = dot(p, {name}) - t * {pulse:.2};"),
                format!("{share:.2} * sin(p{name})"),
            ] {
                assert!(shader.contains(&line), "{line}");
            }
        }
        assert!(shader.contains("let amplitude = 0.04 + 0.065 * strength;"));
    }

    #[test]
    fn the_swell_lifts_a_lake_but_not_its_bank() {
        let mut world = World::new();
        let water = world.registry().id("core:water").unwrap();
        for x in 0..12 {
            for z in 0..12 {
                world.set_block(IVec3::new(x, 4, z), water);
            }
        }
        let swell = Swell::new(2.0, 1.0);
        let open = swell.lift(&world, Vec3::new(6.0, 4.875, 6.0));
        assert!((open - swell.height(6.0, 6.0)).abs() < 1e-6 && open.abs() > 1e-3);
        assert_eq!(swell.lift(&world, Vec3::new(0.0, 4.875, 6.0)), 0.0);
        assert_eq!(swell.lift(&world, Vec3::new(6.0, 20.0, 6.0)), 0.0);
        // La même vague une période plus tard.
        let later = Swell::new(2.0 + PERIOD, 1.0);
        assert!((later.height(6.0, 6.0) - swell.height(6.0, 6.0)).abs() < 1e-4);
    }
}
