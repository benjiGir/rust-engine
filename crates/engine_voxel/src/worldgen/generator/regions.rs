//! Les **régions de variantes** (v5, `docs/plan-biomes-3.md`) : le monde est découpé en grandes
//! cellules aux bords ondulés ; quand une case climatique propose plusieurs biomes, la cellule en
//! choisit un.
//!
//! Les cellules sont celles d'un diagramme de Voronoï sur une grille de [`REGION_SIZE`] blocs, chaque
//! centre déplacé au hasard dans sa maille ; la position lue est d'abord déformée par deux bruits,
//! pour que les frontières serpentent. Tout ne dépend que de la graine et de (x, z).

use super::{hash3, value_noise};

/// La maille des régions, en blocs. Les frontières de climat et de relief en coupent : les plaques de
/// biome qu'on traverse font environ 700 blocs (médiane mesurée).
pub(super) const REGION_SIZE: i32 = 820;
/// La part de la maille dans laquelle le centre d'une région peut tomber (autour de son milieu).
const JITTER: f64 = 0.8;
/// La déformation des frontières : (maille du bruit, amplitude), en blocs. De grandes ondulations,
/// puis un grain plus fin.
const WARPS: [(i32, f64); 2] = [(256, 110.0), (48, 20.0)];

/// Une région : sa maille sur la grille.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub(super) struct Region(i32, i32);

/// Le découpage en régions d'une graine.
#[derive(Debug, Clone, Copy)]
pub(super) struct Regions {
    seed: u32,
}

impl Regions {
    pub(super) fn new(seed: u32) -> Self {
        Self { seed }
    }

    /// La région du bloc (x, z).
    pub(super) fn at(&self, x: i32, z: i32) -> Region {
        let mut warped = (f64::from(x), f64::from(z));
        for (i, (cell, amplitude)) in WARPS.into_iter().enumerate() {
            let salt = 600 + 2 * i as u64;
            let shift = |salt| (f64::from(value_noise(self.seed, x, z, cell, salt)) - 0.5) * 2.0;
            warped.0 += shift(salt) * amplitude;
            warped.1 += shift(salt + 1) * amplitude;
        }
        let size = f64::from(REGION_SIZE);
        let (gx, gz) = (
            (warped.0 / size).floor() as i32,
            (warped.1 / size).floor() as i32,
        );
        // Le centre le plus proche est dans la maille du point ou une de ses voisines.
        let mut best = (f64::INFINITY, Region(gx, gz));
        for dz in -1..=1 {
            for dx in -1..=1 {
                let region = Region(gx + dx, gz + dz);
                let (cx, cz) = self.center(region);
                let distance = (cx - warped.0).powi(2) + (cz - warped.1).powi(2);
                if distance < best.0 {
                    best = (distance, region);
                }
            }
        }
        best.1
    }

    /// Un tirage propre à la région et à `salt` (une famille de biomes) : le même dans toute la
    /// région.
    pub(super) fn roll(&self, region: Region, salt: u64) -> u64 {
        hash3(self.seed, region.0, 0, region.1, salt)
    }

    fn center(&self, region: Region) -> (f64, f64) {
        let place = |cell: i32, salt: u64| {
            let r = (self.roll(region, salt) >> 40) as f64 / (1u64 << 24) as f64;
            (f64::from(cell) + 0.5 + (r - 0.5) * JITTER) * f64::from(REGION_SIZE)
        };
        (place(region.0, 610), place(region.1, 611))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn regions_depend_only_on_the_seed_and_the_position() {
        let (a, b, other) = (Regions::new(7), Regions::new(7), Regions::new(8));
        let points: Vec<(i32, i32)> = (-40..40).map(|i| (i * 173, i * -311)).collect();
        assert!(points.iter().all(|&(x, z)| a.at(x, z) == b.at(x, z)));
        assert!(points.iter().any(|&(x, z)| a.at(x, z) != other.at(x, z)));
    }

    #[test]
    fn regions_are_about_the_requested_size() {
        let regions = Regions::new(42);
        let step = 20;
        let half = 6_000;
        let mut areas = HashMap::<Region, u32>::new();
        for z in (-half..half).step_by(step) {
            for x in (-half..half).step_by(step) {
                *areas.entry(regions.at(x, z)).or_default() += 1;
            }
        }
        // La surface totale divisée par le nombre de régions entières : le côté moyen au carré. Les
        // régions coupées par le bord gonflent un peu le compte.
        let mean = f64::from(2 * half).powi(2) / areas.len() as f64;
        let side = mean.sqrt();
        let size = f64::from(REGION_SIZE);
        assert!(
            (0.7 * size..1.05 * size).contains(&side),
            "côté moyen {side:.0}"
        );
    }
}
