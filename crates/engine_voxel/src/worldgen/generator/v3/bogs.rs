//! Les **sols plats à mares** : les tourbières (v5, lot L2) et le désert de sel (lot L4). Au cœur du
//! biome, un sol parfaitement plat, creusé de mares d'un ou deux blocs dont l'eau affleure.
//!
//! Tout se décide par cellules de 4 blocs (celles du climat des colonnes) : une cellule « au cœur » est
//! aplanie au niveau du sol plat, et seule une cellule entourée de cellules au cœur peut recevoir de
//! l'eau. Une mare a donc toujours un bord, même à la limite de deux colonnes de chunks, sans que l'une
//! ait à construire l'autre.

use super::{SIZE, V3Column};
use crate::chunk::CHUNK_SIZE;
use crate::worldgen::biome::BiomeId;
use crate::worldgen::generator::landforms::{Landforms, Pools};
use crate::worldgen::generator::{SEA_LEVEL, TerrainGenerator, value_noise};

const CELL: i32 = 4;
/// Les cellules d'une colonne de chunks par axe.
const CELLS: i32 = SIZE / CELL;
/// Le sol d'une tourbière est plein sur cette épaisseur sous son niveau, même au-dessus d'une grotte.
const THICKNESS: i32 = 4;

impl TerrainGenerator {
    pub(super) fn v3_bogs(&self, ctx: &mut V3Column, x0: i32, z0: i32) {
        let Some(landforms) = &self.v3_state().landforms else {
            return;
        };
        for (biome, level, pools) in landforms.bogs() {
            if ctx.columns.iter().flatten().any(|c| c.biome == biome) {
                self.v3_flat(ctx, (x0, z0), landforms, (biome, level, pools));
            }
        }
    }

    fn v3_flat(
        &self,
        ctx: &mut V3Column,
        (x0, z0): (i32, i32),
        landforms: &Landforms,
        (bog, level, pools): (BiomeId, i32, Pools),
    ) {
        let state = self.v3_state();
        // Les cellules de la colonne et leur couronne.
        let side = CELLS + 2;
        let core: Vec<bool> = (0..side * side)
            .map(|i| {
                let x = x0 + (i % side - 1) * CELL;
                let z = z0 + (i / side - 1) * CELL;
                landforms.bog_core(bog, state.parameters(x, z).climate(), x, z)
            })
            .collect();
        let is_core = |cx: i32, cz: i32| core[((cx + 1) + (cz + 1) * side) as usize];
        for lz in 0..SIZE {
            for lx in 0..SIZE {
                let (cx, cz) = (lx / CELL, lz / CELL);
                if !is_core(cx, cz) {
                    continue;
                }
                let i = lx as usize + lz as usize * CHUNK_SIZE;
                // Le cœur est tout entier tourbière : la frange des biomes n'y laisse pas une colonne
                // voisine, plus basse, par où l'eau s'échapperait.
                let column = &mut ctx.columns[lx as usize][lz as usize];
                if column.biome != bog {
                    let altitude = (column.height - (SEA_LEVEL + 40)).max(0) as f32;
                    column.biome = bog;
                    column.temperature = self.biomes.get(bog).temperature - altitude * 0.012;
                    ctx.biomes[i] = bog.0;
                }
                column.height = level;
                ctx.flat[i] = level - THICKNESS;
                ctx.max_y = ctx.max_y.max(level);
                let inside = (-1..=1).all(|dz| (-1..=1).all(|dx| is_core(cx + dx, cz + dz)));
                if !inside {
                    continue;
                }
                let (x, z) = (x0 + lx, z0 + lz);
                let n = 0.7 * value_noise(self.seed, x, z, pools.size, 770)
                    + 0.3 * value_noise(self.seed, x, z, 4, 771);
                if n > pools.wet {
                    column.height = level - if n > pools.deep { 2 } else { 1 };
                    ctx.pool[i] = level;
                }
            }
        }
    }
}
