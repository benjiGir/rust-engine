//! Où une structure peut se poser sans abîmer le paysage ni ses voisines.
//!
//! Ces règles ne valent que pour les mondes v4 : les mondes plus anciens gardent leurs
//! structures telles qu'elles étaient.

use super::{StructureKind, TerrainGenerator};
use crate::chunk::CHUNK_SIZE;
use crate::worldgen::generation::GenerationVersion;

impl TerrainGenerator {
    /// Les structures « à la v4 » : mieux posées, et à l'écart des villages.
    pub(super) fn modern_structures(&self) -> bool {
        self.version >= GenerationVersion::V4
    }

    /// Un de ces points (x, z) tombe-t-il dans un village, `margin` blocs de marge compris ?
    ///
    /// Ne pas appeler depuis le test d'un village lui-même : il se chercherait sans fin.
    pub(super) fn near_village(&self, points: &[(i32, i32)], margin: i32) -> bool {
        let Some(set) = &self.structures else {
            return false;
        };
        set.defs
            .iter()
            .enumerate()
            .filter(|(_, def)| def.kind == StructureKind::Village)
            .any(|(d, def)| {
                let cell = def.spacing * CHUNK_SIZE as i32;
                let reach = def.radius + margin;
                points.iter().any(|&(x, z)| {
                    ((z - reach).div_euclid(cell)..=(z + reach).div_euclid(cell)).any(|cz| {
                        ((x - reach).div_euclid(cell)..=(x + reach).div_euclid(cell)).any(|cx| {
                            self.site_in_cell(d, cx, cz).is_some_and(|site| {
                                (site.x - x).abs() <= reach && (site.z - z).abs() <= reach
                            })
                        })
                    })
                })
            })
    }
}
