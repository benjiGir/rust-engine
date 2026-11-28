//! L'**ambiance** par biome (v5, lot L5 de `docs/plan-biomes-3.md`) : la teinte de l'horizon (donc
//! du brouillard), celle du haut du ciel et la portée de la vue, mélangées aux frontières. La liste
//! est dans `assets/core/worldgen/atmosphere_v5.ron`. Rien ici ne change le monde : c'est la fenêtre
//! qui s'en sert pour dessiner.

use std::collections::HashMap;
use std::sync::Mutex;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use crate::worldgen::biome::{BiomeId, BiomeRegistry};

/// L'écart entre deux points où l'on regarde le biome, en blocs.
const SPACING: i32 = 32;
/// Jusqu'où un biome colore l'air autour de lui, en blocs.
const RADIUS: f32 = 128.0;
/// Au-delà, on vide le cache des biomes déjà lus.
const CACHE_LIMIT: usize = 4096;
/// La portée de vue la plus courte qu'un biome puisse imposer (une part de la portée normale).
const MIN_FOG: f32 = 0.5;

/// L'air autour d'un point. Les couleurs sont linéaires, celles voulues à midi par beau temps ;
/// leur force va de 0 (le ciel habituel) à 1.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Air {
    /// La brume de l'horizon.
    pub haze: [f32; 3],
    pub haze_amount: f32,
    /// Le haut du ciel.
    pub zenith: [f32; 3],
    pub zenith_amount: f32,
    /// La portée de la vue : 1 (normale), moins dans la brume.
    pub fog: f32,
}

impl Default for Air {
    fn default() -> Self {
        Self::CLEAR
    }
}

impl Air {
    /// Le ciel habituel.
    pub const CLEAR: Self = Self {
        haze: [0.0; 3],
        haze_amount: 0.0,
        zenith: [0.0; 3],
        zenith_amount: 0.0,
        fog: 1.0,
    };

    /// La moyenne de plusieurs airs, chacun avec son poids. Une couleur ne compte qu'à hauteur de
    /// sa force : un air clair affaiblit la teinte voisine sans la noircir.
    pub fn blend(parts: impl IntoIterator<Item = (f32, Air)>) -> Air {
        let (mut haze, mut zenith) = ([0.0; 3], [0.0; 3]);
        let (mut haze_sum, mut zenith_sum, mut fog, mut total) = (0.0, 0.0, 0.0, 0.0);
        for (weight, air) in parts {
            for c in 0..3 {
                haze[c] += air.haze[c] * air.haze_amount * weight;
                zenith[c] += air.zenith[c] * air.zenith_amount * weight;
            }
            haze_sum += air.haze_amount * weight;
            zenith_sum += air.zenith_amount * weight;
            fog += air.fog * weight;
            total += weight;
        }
        if total <= 0.0 {
            return Air::CLEAR;
        }
        let colour = |sum: [f32; 3], amount: f32| {
            if amount > 0.0 {
                sum.map(|c| c / amount)
            } else {
                [0.0; 3]
            }
        };
        Air {
            haze: colour(haze, haze_sum),
            haze_amount: haze_sum / total,
            zenith: colour(zenith, zenith_sum),
            zenith_amount: zenith_sum / total,
            fog: fog / total,
        }
    }

    /// L'air à la part `t` du chemin de `self` à `other`.
    pub fn lerp(self, other: Air, t: f32) -> Air {
        let t = t.clamp(0.0, 1.0);
        Air::blend([(1.0 - t, self), (t, other)])
    }
}

#[derive(Debug, Deserialize)]
struct AirDef {
    biomes: Vec<String>,
    /// (rouge, vert, bleu, force).
    #[serde(default)]
    haze: (f32, f32, f32, f32),
    #[serde(default)]
    zenith: (f32, f32, f32, f32),
    #[serde(default = "full")]
    fog: f32,
}

fn full() -> f32 {
    1.0
}

#[derive(Debug, Deserialize)]
struct AirFile {
    air: Vec<AirDef>,
}

/// L'ambiance des biomes d'un monde.
#[derive(Debug)]
pub(crate) struct Atmosphere {
    by_biome: HashMap<BiomeId, Air>,
    /// Le biome de chaque point de la grille déjà lu.
    cache: Mutex<HashMap<(i32, i32), BiomeId>>,
}

impl Atmosphere {
    pub(crate) fn parse(text: &str, biomes: &BiomeRegistry) -> Result<Self> {
        let file: AirFile = ron::from_str(text).context("atmosphere_v5.ron illisible")?;
        let mut by_biome = HashMap::new();
        for def in file.air {
            let air = Air {
                haze: [def.haze.0, def.haze.1, def.haze.2],
                haze_amount: def.haze.3.clamp(0.0, 1.0),
                zenith: [def.zenith.0, def.zenith.1, def.zenith.2],
                zenith_amount: def.zenith.3.clamp(0.0, 1.0),
                fog: def.fog.clamp(MIN_FOG, 1.0),
            };
            // Un registre réduit (des tests) peut ne pas avoir tous les biomes.
            for id in def.biomes.iter().filter_map(|key| biomes.id(key)) {
                if by_biome.insert(id, air).is_some() {
                    bail!(
                        "atmosphere_v5.ron : « {} » a deux ambiances",
                        biomes.get(id).key
                    );
                }
            }
        }
        Ok(Self {
            by_biome,
            cache: Mutex::default(),
        })
    }

    /// L'air en (x, z) : la moyenne des biomes des points de la grille à moins de [`RADIUS`], les
    /// plus proches comptant le plus. Le poids d'un point s'annule au bord : l'air change sans
    /// à-coup quand on avance. `biome` donne le biome d'une colonne.
    pub(crate) fn sample(&self, x: f32, z: f32, biome: impl Fn(i32, i32) -> BiomeId) -> Air {
        let span = |at: f32| {
            let low = ((at - RADIUS) / SPACING as f32).ceil() as i32;
            let high = ((at + RADIUS) / SPACING as f32).floor() as i32;
            low..=high
        };
        let mut cache = self.cache.lock().unwrap_or_else(|e| e.into_inner());
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        let mut parts = Vec::new();
        for gz in span(z) {
            for gx in span(x) {
                let (px, pz) = (gx * SPACING, gz * SPACING);
                let near = 1.0 - (px as f32 - x).hypot(pz as f32 - z).powi(2) / (RADIUS * RADIUS);
                if near <= 0.0 {
                    continue;
                }
                let id = *cache.entry((gx, gz)).or_insert_with(|| biome(px, pz));
                let air = self.by_biome.get(&id).copied().unwrap_or(Air::CLEAR);
                parts.push((near * near, air));
            }
        }
        Air::blend(parts)
    }
}

#[cfg(test)]
mod tests;
