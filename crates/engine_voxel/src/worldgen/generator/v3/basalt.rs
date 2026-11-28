//! Les **orgues de basalte** (v5, lot L4) : le sol d'une côte découpé en colonnes à six pans, chacune
//! à sommet plat, qui descendent en marches jusque dans la mer.
//!
//! Le sommet d'une colonne ne dépend que de la graine et de son centre (la surface approchée à cet
//! endroit, plus un écart propre) : deux colonnes de chunks voisines la taillent à la même hauteur.

use rustc_hash::FxHashMap;

use super::{SIZE, V3Column};
use crate::chunk::CHUNK_SIZE;
use crate::worldgen::generator::{SEA_LEVEL, TerrainGenerator, hash3, value_noise};

/// La roche d'une colonne est pleine sur cette épaisseur sous le plus bas de son sommet et du sol.
const THICKNESS: i32 = 4;
/// Plus profond sous la mer, le fond reste tel quel.
const DEEPEST: i32 = SEA_LEVEL - 9;

/// L'hexagone (coordonnées axiales) du point (x, z), pour des hexagones de rayon `radius`.
fn hexagon(x: i32, z: i32, radius: f64) -> (i32, i32) {
    let (x, z) = (f64::from(x), f64::from(z));
    let q = (3f64.sqrt() / 3.0 * x - z / 3.0) / radius;
    let r = (2.0 / 3.0 * z) / radius;
    // L'arrondi des coordonnées de cube : la plus éloignée de son entier se déduit des deux autres.
    let s = -q - r;
    let (mut rq, mut rr, rs) = (q.round(), r.round(), s.round());
    let (dq, dr, ds) = ((rq - q).abs(), (rr - r).abs(), (rs - s).abs());
    if dq > dr && dq > ds {
        rq = -rr - rs;
    } else if dr > ds {
        rr = -rq - rs;
    }
    (rq as i32, rr as i32)
}

/// Le centre d'un hexagone, au bloc près.
fn center((q, r): (i32, i32), radius: f64) -> (i32, i32) {
    let x = radius * 3f64.sqrt() * (f64::from(q) + f64::from(r) / 2.0);
    let z = radius * 1.5 * f64::from(r);
    (x.round() as i32, z.round() as i32)
}

impl TerrainGenerator {
    pub(super) fn v3_basalt(&self, ctx: &mut V3Column, x0: i32, z0: i32) {
        let Some((biome, columns)) = self
            .v3_state()
            .landforms
            .as_ref()
            .and_then(|landforms| landforms.columns())
        else {
            return;
        };
        let mut tops = FxHashMap::<(i32, i32), i32>::default();
        for lz in 0..SIZE {
            for lx in 0..SIZE {
                let column = &mut ctx.columns[lx as usize][lz as usize];
                let ground = column.height;
                if column.biome != biome || ground < DEEPEST {
                    continue;
                }
                let cell = hexagon(x0 + lx, z0 + lz, columns.radius);
                let top = *tops.entry(cell).or_insert_with(|| {
                    let (x, z) = center(cell, columns.radius);
                    // De grandes ondulations d'une colonne à l'autre, et un écart propre à chacune.
                    let wave = f64::from(value_noise(self.seed, x, z, 17, 780)) - 0.5;
                    let own = (hash3(self.seed, x, 0, z, 781) % 3) as i32 - 1;
                    self.v3_surface_estimate(x, z)
                        + (wave * 2.0 * columns.relief).round() as i32
                        + own
                });
                // La terre reste au sec : une colonne n'ouvre pas de trou sous le niveau de la mer.
                let height = if ground >= SEA_LEVEL {
                    top.max(SEA_LEVEL)
                } else {
                    top.max(DEEPEST)
                };
                let i = lx as usize + lz as usize * CHUNK_SIZE;
                ctx.flat[i] = ground.min(height) - THICKNESS;
                column.height = height;
                ctx.max_y = ctx.max_y.max(height);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    #[test]
    fn hexagons_are_compact_and_hold_their_center() {
        let radius = 2.6;
        let mut cells = HashMap::<(i32, i32), Vec<(i32, i32)>>::new();
        for z in -60..60 {
            for x in -60..60 {
                cells.entry(hexagon(x, z, radius)).or_default().push((x, z));
            }
        }
        for (cell, blocks) in cells {
            let (cx, cz) = center(cell, radius);
            assert!(
                blocks
                    .iter()
                    .all(|&(x, z)| (x - cx).abs() <= 3 && (z - cz).abs() <= 3),
                "{cell:?} : {blocks:?}"
            );
            if (cx.abs() < 50) && (cz.abs() < 50) {
                assert!(blocks.len() >= 12, "{cell:?} : {} blocs", blocks.len());
            }
        }
    }
}
