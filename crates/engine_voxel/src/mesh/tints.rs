//! Les **teintes** de l'herbe, du feuillage et de l'eau d'un chunk : un multiplicateur de couleur
//! par colonne. La couleur d'une colonne est la moyenne de celles des biomes à [`RADIUS`] blocs
//! autour, chunks voisins compris : d'un biome à l'autre, la teinte passe en dégradé, sans couture
//! entre deux chunks.

use std::sync::Arc;

use glam::IVec3;

use super::{SIZE, index_of};
use crate::chunk::{CHUNK_SIZE, Chunk};
use crate::worldgen::biome::{BiomeId, BiomeRegistry};

/// Le rayon du fondu, en blocs : la teinte change sur deux fois cette largeur.
const RADIUS: i32 = 12;
/// Le côté de la fenêtre lue : le chunk et sa marge.
const SIDE: i32 = SIZE + 2 * RADIUS;
/// Le nombre de colonnes dont chaque teinte fait la moyenne.
const SAMPLES: f32 = ((2 * RADIUS + 1) * (2 * RADIUS + 1)) as f32;

/// Les trois teintes (herbe, feuillage, eau) de chaque colonne (x + 32 z).
pub(super) type Tints = [Vec<[f32; 3]>; 3];

/// Les trois couleurs d'un biome, à la suite : herbe, feuillage, eau.
type Colors = [f32; 9];

fn colors(biomes: &BiomeRegistry, id: u8) -> Colors {
    let b = biomes.get(BiomeId(id));
    std::array::from_fn(|i| [b.grass_color, b.foliage_color, b.water_color][i / 3][i % 3])
}

/// Les teintes du chunk central de `chunks` (3 × 3 × 3, indices de [`index_of`]). Vides si ses
/// biomes sont inconnus (teinte neutre).
pub(super) fn tints(biomes: &BiomeRegistry, chunks: &[Option<Arc<Chunk>>; 27]) -> Tints {
    let count = biomes.len() as u8;
    // Le biome d'une colonne de la fenêtre, cherché dans le chunk à la même hauteur puis dans ceux
    // du dessous et du dessus (un chunk d'air n'existe pas).
    let known = |x: i32, z: i32| {
        let (cx, cz) = (x.div_euclid(SIZE), z.div_euclid(SIZE));
        let (lx, lz) = (x.rem_euclid(SIZE) as usize, z.rem_euclid(SIZE) as usize);
        [0, -1, 1].into_iter().find_map(|cy| {
            chunks[index_of(IVec3::new(cx, cy, cz))]
                .as_ref()?
                .biome(lx, lz)
                .filter(|&id| id < count)
        })
    };
    let mut ids = Vec::with_capacity((SIDE * SIDE) as usize);
    for z in -RADIUS..SIZE + RADIUS {
        for x in -RADIUS..SIZE + RADIUS {
            // Une colonne inconnue prend le biome du bord du chunk central le plus proche.
            let Some(id) =
                known(x, z).or_else(|| known(x.clamp(0, SIZE - 1), z.clamp(0, SIZE - 1)))
            else {
                return Default::default();
            };
            ids.push(id);
        }
    }

    let reference = biomes.tint_reference();
    let n = CHUNK_SIZE * CHUNK_SIZE;
    let mut out: Tints = std::array::from_fn(|_| Vec::with_capacity(n));
    let references = [reference.0, reference.1, reference.2];
    let mut push = |c: Colors| {
        for (k, (table, reference)) in out.iter_mut().zip(references).enumerate() {
            let color = [c[3 * k], c[3 * k + 1], c[3 * k + 2]];
            table.push(BiomeRegistry::tint_factor(color, reference));
        }
    };
    // Le cas le plus fréquent : un seul biome dans toute la fenêtre.
    if ids.iter().all(|&id| id == ids[0]) {
        let c = colors(biomes, ids[0]);
        (0..n).for_each(|_| push(c));
        return out;
    }

    // Deux passes de sommes glissantes : le long de x, puis le long de z.
    let (side, size, reach) = (SIDE as usize, CHUNK_SIZE, 2 * RADIUS as usize + 1);
    let add = |a: &mut Colors, b: &Colors, sign: f32| {
        for (a, b) in a.iter_mut().zip(b) {
            *a += sign * b;
        }
    };
    let table: Vec<Colors> = (0..count).map(|id| colors(biomes, id)).collect();
    let mut rows = vec![[0.0; 9]; size * side];
    for z in 0..side {
        let line = &ids[z * side..(z + 1) * side];
        let mut sum = [0.0; 9];
        for &id in &line[..reach] {
            add(&mut sum, &table[usize::from(id)], 1.0);
        }
        for x in 0..size {
            rows[x + z * size] = sum;
            if x + 1 < size {
                add(&mut sum, &table[usize::from(line[x + reach])], 1.0);
                add(&mut sum, &table[usize::from(line[x])], -1.0);
            }
        }
    }
    let mut sums = [[0.0; 9]; CHUNK_SIZE];
    for z in 0..reach {
        for (x, sum) in sums.iter_mut().enumerate() {
            add(sum, &rows[x + z * size], 1.0);
        }
    }
    for z in 0..size {
        for sum in &sums {
            push(sum.map(|c| c / SAMPLES));
        }
        if z + 1 < size {
            for (x, sum) in sums.iter_mut().enumerate() {
                add(sum, &rows[x + (z + reach) * size], 1.0);
                add(sum, &rows[x + z * size], -1.0);
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::world::World;

    /// Deux chunks côte à côte, de biomes différents : la teinte passe de l'un à l'autre par petits
    /// pas, et la même colonne vue de chaque côté de la couture continue la pente.
    #[test]
    fn a_biome_border_between_chunks_fades_without_a_seam() {
        let world = World::new();
        let biomes = BiomeRegistry::builtin(world.registry()).unwrap();
        let (savanna, jungle) = (
            biomes.id("core:savanna").unwrap(),
            biomes.id("core:jungle").unwrap(),
        );
        let chunk = |id: BiomeId| {
            let mut chunk = Chunk::new();
            chunk.set_biomes(vec![id.0; CHUNK_SIZE * CHUNK_SIZE]);
            Arc::new(chunk)
        };
        // La savane à l'ouest de x = 32, la jungle à l'est.
        let around = |center: i32| -> [Option<Arc<Chunk>>; 27] {
            std::array::from_fn(|i| {
                let offset = super::super::offset_of(i);
                let id = if center + offset.x <= 0 {
                    savanna
                } else {
                    jungle
                };
                (offset.y == 0).then(|| chunk(id))
            })
        };
        let west = tints(&biomes, &around(0));
        let east = tints(&biomes, &around(1));
        let far = tints(&biomes, &around(-1));
        let grass: Vec<f32> = (0..CHUNK_SIZE)
            .map(|x| west[0][x][0])
            .chain((0..CHUNK_SIZE).map(|x| east[0][x][0]))
            .collect();
        let steps: Vec<f32> = grass.windows(2).map(|w| w[1] - w[0]).collect();
        let total = grass[63] - grass[0];
        assert!(total.abs() > 0.05, "les deux biomes ont la même herbe");
        assert!(
            steps.iter().all(|s| s.abs() <= total.abs() / 20.0 + 1e-4),
            "pas trop grands : {steps:?}"
        );
        assert!(steps.iter().all(|s| s * total.signum() >= -1e-4));
        // Loin de la frontière, la couleur du biome seul.
        assert!((far[0][0][0] - grass[0]).abs() < 1e-4);
    }
}
