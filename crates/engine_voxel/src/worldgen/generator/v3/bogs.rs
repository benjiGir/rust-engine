//! Les **tourbières** (v5, lot L2) : au cœur du biome, un sol parfaitement plat, creusé de mares d'un
//! ou deux blocs dont l'eau affleure.
//!
//! Tout se décide par cellules de 4 blocs (celles du climat des colonnes) : une cellule « au cœur » est
//! aplanie au niveau de la tourbière, et seule une cellule entourée de cellules au cœur peut recevoir
//! de l'eau. Une mare a donc toujours un bord, même à la limite de deux colonnes de chunks, sans que
//! l'une ait à construire l'autre.

use super::{SIZE, V3Column};
use crate::chunk::CHUNK_SIZE;
use crate::worldgen::generator::{TerrainGenerator, value_noise};

const CELL: i32 = 4;
/// Les cellules d'une colonne de chunks par axe.
const CELLS: i32 = SIZE / CELL;
/// Le sol d'une tourbière est plein sur cette épaisseur sous son niveau, même au-dessus d'une grotte.
const THICKNESS: i32 = 4;

impl TerrainGenerator {
    pub(super) fn v3_bogs(&self, ctx: &mut V3Column, x0: i32, z0: i32) {
        let state = self.v3_state();
        let Some(landforms) = &state.landforms else {
            return;
        };
        let Some((bog, level)) = landforms.bog() else {
            return;
        };
        if !ctx.columns.iter().flatten().any(|c| c.biome == bog) {
            return;
        }
        // Les cellules de la colonne et leur couronne.
        let side = CELLS + 2;
        let core: Vec<bool> = (0..side * side)
            .map(|i| {
                let x = x0 + (i % side - 1) * CELL;
                let z = z0 + (i / side - 1) * CELL;
                landforms.bog_core(state.parameters(x, z).climate(), x, z)
            })
            .collect();
        let is_core = |cx: i32, cz: i32| core[((cx + 1) + (cz + 1) * side) as usize];
        for lz in 0..SIZE {
            for lx in 0..SIZE {
                let (cx, cz) = (lx / CELL, lz / CELL);
                let column = &mut ctx.columns[lx as usize][lz as usize];
                if column.biome != bog || !is_core(cx, cz) {
                    continue;
                }
                let i = lx as usize + lz as usize * CHUNK_SIZE;
                column.height = level;
                ctx.flat[i] = level - THICKNESS;
                ctx.max_y = ctx.max_y.max(level);
                let inside = (-1..=1).all(|dz| (-1..=1).all(|dx| is_core(cx + dx, cz + dz)));
                if !inside {
                    continue;
                }
                let (x, z) = (x0 + lx, z0 + lz);
                let n = 0.7 * value_noise(self.seed, x, z, 11, 770)
                    + 0.3 * value_noise(self.seed, x, z, 4, 771);
                if n > 0.58 {
                    column.height = level - if n > 0.7 { 2 } else { 1 };
                    ctx.pool[i] = level;
                }
            }
        }
    }
}
