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

/// La frange des frontières de biome : chaque colonne lit son climat et sa région un peu à côté, pour
/// que deux biomes s'interpénètrent au lieu de se couper au cordeau. Deux bruits, (maille,
/// amplitude) en blocs, font des langues puis des dentelures ; un grain tiré bloc par bloc finit de
/// mêler les sols.
const FRINGE: [(i32, f32); 2] = [(36, 24.0), (10, 8.0)];
const GRAIN: i32 = 2;
/// Le plus grand écart de la frange sur un axe, en blocs.
pub(super) const FRINGE_REACH: i32 = 24;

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
        self.nearest(self.warped(x, z))
    }

    /// Le point où la colonne (x, z) lit son biome (voir [`FRINGE`]), à [`FRINGE_REACH`] blocs au
    /// plus sur chaque axe.
    pub(super) fn fringe(&self, x: i32, z: i32) -> (i32, i32) {
        let shift = |salt: u64| {
            let waves: f32 = FRINGE
                .into_iter()
                .zip(salt..)
                .map(|((cell, amplitude), salt)| {
                    (value_noise(self.seed, x, z, cell, salt) - 0.5) * 2.0 * amplitude
                })
                .sum();
            let span = 2 * GRAIN as u64 + 1;
            let grain = (hash3(self.seed, x, 0, z, salt + 4) % span) as i32 - GRAIN;
            (waves.round() as i32 + grain).clamp(-FRINGE_REACH, FRINGE_REACH)
        };
        (x + shift(9_100), z + shift(9_110))
    }

    /// La position lue : (x, z) déformé par les bruits.
    fn warped(&self, x: i32, z: i32) -> (f64, f64) {
        let mut warped = (f64::from(x), f64::from(z));
        for (i, (cell, amplitude)) in WARPS.into_iter().enumerate() {
            let salt = 600 + 2 * i as u64;
            let shift = |salt| (f64::from(value_noise(self.seed, x, z, cell, salt)) - 0.5) * 2.0;
            warped.0 += shift(salt) * amplitude;
            warped.1 += shift(salt + 1) * amplitude;
        }
        warped
    }

    /// La maille de la grille d'une position déformée.
    fn grid(&self, warped: (f64, f64)) -> (i32, i32) {
        let size = f64::from(REGION_SIZE);
        (
            (warped.0 / size).floor() as i32,
            (warped.1 / size).floor() as i32,
        )
    }

    /// La région dont le centre est le plus proche de la position déformée.
    fn nearest(&self, warped: (f64, f64)) -> Region {
        let (gx, gz) = self.grid(warped);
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

    /// La région du bloc, puis ses voisines avec la distance (en blocs, approchée) qui sépare le bloc
    /// de leur frontière : nulle sur la frontière, la même vue des deux côtés.
    pub(super) fn around(&self, x: i32, z: i32) -> (Region, [(Region, f64); 8]) {
        let warped = self.warped(x, z);
        let home = self.nearest(warped);
        let distance = |region: Region| {
            let (cx, cz) = self.center(region);
            (cx - warped.0).hypot(cz - warped.1)
        };
        let own = distance(home);
        let mut others = [(home, 0.0); 8];
        let around = (-1..=1).flat_map(|dz| (-1..=1).map(move |dx| (dx, dz)));
        for (slot, (dx, dz)) in others.iter_mut().zip(around.filter(|&d| d != (0, 0))) {
            // Les huit voisines de la maille du bloc, la région elle-même remplacée par la maille.
            let (gx, gz) = self.grid(warped);
            let mut region = Region(gx + dx, gz + dz);
            if region == home {
                region = Region(gx, gz);
            }
            *slot = (region, (distance(region) - own).max(0.0) / 2.0);
        }
        (home, others)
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
    fn the_fringe_stays_close_and_goes_both_ways() {
        let regions = Regions::new(42);
        let shifts: Vec<(i32, i32)> = (-2_000..2_000)
            .map(|i| {
                let (x, z) = (i * 7, i * -3);
                let (qx, qz) = regions.fringe(x, z);
                (qx - x, qz - z)
            })
            .collect();
        let near = |d: i32| d.abs() <= FRINGE_REACH;
        assert!(shifts.iter().all(|&(dx, dz)| near(dx) && near(dz)));
        assert!(shifts.iter().any(|&(dx, _)| dx <= -12));
        assert!(shifts.iter().any(|&(dx, _)| dx >= 12));
        assert!(shifts.iter().any(|&(_, dz)| dz <= -12));
        assert!(shifts.iter().any(|&(_, dz)| dz >= 12));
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
