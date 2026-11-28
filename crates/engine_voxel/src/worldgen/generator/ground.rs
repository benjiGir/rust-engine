//! Le sol d'un sous-bois (lots NM3 à NM7 de `docs/plan-nature-mods.md`), pour les mondes v3 et
//! suivants : litière sous les couronnes, brindilles, mousse, cailloux sur les pentes, souches et arbres
//! tombés. Tout est déterministe et **local à la case** : chaque case décide seule, à partir de sa
//! position et des arbres alentour, pour que deux chunks voisins s'accordent sans se parler.

use glam::IVec3;

use super::features::TreeSite;
use super::{Column, SEA_LEVEL, TerrainGenerator, hash3, value_noise};
use crate::block::BlockId;
use crate::chunk::{CHUNK_SIZE, Chunk};
use crate::registry::BlockRegistry;
use crate::world::World;
use crate::worldgen::biome::BiomeKind;
use crate::worldgen::trees::{TreeBlocks, TreeKind};

/// Les blocs du sol de sous-bois, retrouvés par leur nom.
#[derive(Debug, Clone, Copy)]
pub(super) struct GroundBlocks {
    oak_litter: BlockId,
    birch_litter: BlockId,
    maple_litter: BlockId,
    needles: BlockId,
    /// Les pétales tombés des jacarandas, s'ils sont dans le registre.
    petals: Option<BlockId>,
    pebbles: BlockId,
    twigs: BlockId,
    moss_carpet: BlockId,
    moss: BlockId,
    gravel: BlockId,
}

impl GroundBlocks {
    /// `None` si un de ces blocs manque (un registre réduit) : le sol reste alors tel quel.
    pub fn resolve(registry: &BlockRegistry) -> Option<Self> {
        Some(Self {
            oak_litter: registry.id("core:leaf_litter")?,
            birch_litter: registry.id("core:leaf_litter_birch")?,
            maple_litter: registry.id("core:leaf_litter_maple")?,
            needles: registry.id("core:needle_litter")?,
            petals: registry.id("core:jacaranda_petals"),
            pebbles: registry.id("core:pebbles")?,
            twigs: registry.id("core:twigs")?,
            moss_carpet: registry.id("core:moss_carpet")?,
            moss: registry.id("core:moss_block")?,
            gravel: registry.id("core:gravel")?,
        })
    }
}

/// Part du sol couverte de mousse dans un biome (les forêts humides et sombres), ou 0.
fn moss_share(key: &str) -> f32 {
    match key {
        "core:dark_forest" | "core:needle_forest" | "core:fallen_giants" => 0.2,
        "core:swamp" | "core:bayou" | "core:rainforest" | "core:redwood_forest" => 0.15,
        "core:old_taiga" | "core:jungle" => 0.12,
        "core:mixed_forest" | "core:sparse_jungle" => 0.07,
        "core:taiga" | "core:wooded_mountains" | "core:fjord" => 0.05,
        _ => 0.0,
    }
}

/// Quelle litière tombe sous une essence, et jusqu'où s'étend sa couronne (en blocs).
fn crown(kind: TreeKind) -> Option<(Litter, i32)> {
    use TreeKind::*;
    Some(match kind {
        Oak | YoungOak | Fruit | Olive | Swamp => (Litter::Oak, 3),
        BigOak | DarkOak | Jungle | Acacia => (Litter::Oak, 4),
        Birch | TallBirch => (Litter::Birch, 3),
        Maple | MapleYellow | MapleGold | MapleRed | MapleCrimson => (Litter::Maple, 4),
        Spruce | TallSpruce | Fir | GiantSpruce | Redwood | Cypress | Larch => (Litter::Needles, 3),
        BlackSpruce => (Litter::Needles, 1),
        UmbrellaPine => (Litter::Needles, 4),
        TwistedPine => (Litter::Needles, 2),
        // Les pétales du cerisier sont déjà posés par le biome ; pas de litière pour le reste.
        Willow => (Litter::Birch, 3),
        Jacaranda => (Litter::Petals, 5),
        Cherry | Bush | JungleBush | Boulder | Cactus | Bamboo | BambooStalk | Palm | Baobab
        | Mangrove => {
            return None;
        }
    })
}

#[derive(Clone, Copy)]
enum Litter {
    Oak,
    Birch,
    Maple,
    Needles,
    Petals,
}

/// Un nombre entre 0 et 1 pour une colonne et un sel.
fn roll(seed: u32, x: i32, z: i32, salt: u64) -> f32 {
    (hash3(seed, x, 0, z, salt) >> 40) as f32 / (1u64 << 24) as f32
}

impl TerrainGenerator {
    /// Les taches de mousse, posées sur l'herbe et la terre avant les plantes (une fougère peut
    /// pousser dessus, comme sur un sol ordinaire).
    pub(super) fn place_moss_patches(
        &self,
        chunk: &mut Chunk,
        chunk_pos: IVec3,
        columns: &[[Column; CHUNK_SIZE]; CHUNK_SIZE],
    ) {
        let Some(ground) = self.ground_blocks else {
            return;
        };
        let origin = World::chunk_origin(chunk_pos);
        for (lx, row) in columns.iter().enumerate() {
            for (lz, &column) in row.iter().enumerate() {
                let y = column.height - origin.y;
                if column.height < SEA_LEVEL || !(0..CHUNK_SIZE as i32).contains(&y) {
                    continue;
                }
                let share = moss_share(&self.biomes.get(column.biome).key);
                if share <= 0.0 {
                    continue;
                }
                let (x, z) = (origin.x + lx as i32, origin.z + lz as i32);
                // Des taches de 4 à 10 blocs, bords irréguliers.
                let n = 0.65 * value_noise(self.seed, x, z, 9, 730)
                    + 0.35 * value_noise(self.seed, x, z, 3, 731);
                if n > 0.76 - 0.67 * share {
                    let at = (lx, y as usize, lz);
                    let block = chunk.get(at.0, at.1, at.2);
                    if self.plant_blocks.is_soil(block) {
                        chunk.set(at.0, at.1, at.2, ground.moss);
                    }
                }
            }
        }
    }

    /// Le sol vivant : litière sous les couronnes, brindilles, souches, arbres tombés, cailloux.
    /// Passe après les arbres et les plantes : ne remplace que l'air posé sur un sol qui convient.
    pub(super) fn place_forest_floor(
        &self,
        chunk: &mut Chunk,
        chunk_pos: IVec3,
        columns: &[[Column; CHUNK_SIZE]; CHUNK_SIZE],
    ) {
        let (Some(ground), Some(trees)) = (self.ground_blocks, &self.tree_blocks) else {
            return;
        };
        let origin = World::chunk_origin(chunk_pos);
        let size = CHUNK_SIZE as i32;
        let floor = |block: BlockId| {
            self.plant_blocks.is_soil(block) || block == ground.moss || block == ground.gravel
        };
        // Pose `block` sur la colonne (x, z) si elle est dans ce chunk, au sol et à l'air libre.
        // Renvoie `true` si c'est fait.
        let put = |chunk: &mut Chunk, x: i32, z: i32, block: BlockId| -> bool {
            let (lx, lz) = (x - origin.x, z - origin.z);
            if !(0..size).contains(&lx) || !(0..size).contains(&lz) {
                return false;
            }
            let column = columns[lx as usize][lz as usize];
            let y = column.height + 1 - origin.y;
            if column.height < SEA_LEVEL || !(1..size).contains(&y) {
                return false;
            }
            let (lx, y, lz) = (lx as usize, y as usize, lz as usize);
            if !chunk.get(lx, y, lz).is_air() || !floor(chunk.get(lx, y - 1, lz)) {
                return false;
            }
            chunk.set(lx, y, lz, block);
            true
        };
        let on_top = |chunk: &mut Chunk, x: i32, z: i32, block: BlockId| {
            let (lx, lz) = (x - origin.x, z - origin.z);
            if (0..size).contains(&lx) && (0..size).contains(&lz) {
                let column = columns[lx as usize][lz as usize];
                let y = column.height + 2 - origin.y;
                if (0..size).contains(&y)
                    && chunk.get(lx as usize, y as usize, lz as usize).is_air()
                {
                    chunk.set(lx as usize, y as usize, lz as usize, block);
                }
            }
        };

        for cx in chunk_pos.x - 1..=chunk_pos.x + 1 {
            for cz in chunk_pos.z - 1..=chunk_pos.z + 1 {
                for &site in self.tree_sites(cx, cz).iter() {
                    let Some((litter, radius)) = crown(site.kind) else {
                        continue;
                    };
                    let reach = radius + 6;
                    if site.base.x + reach < origin.x
                        || site.base.x - reach >= origin.x + size
                        || site.base.z + reach < origin.z
                        || site.base.z - reach >= origin.z + size
                    {
                        continue;
                    }
                    self.litter_under(chunk, site, litter, radius, ground, &put);
                    self.fallen_wood(chunk, site, radius, trees, ground, &put, &on_top);
                }
            }
        }
        self.place_pebbles(chunk, origin, columns, ground, &put);
    }

    /// La litière autour d'un arbre : dense près du tronc, de plus en plus rare vers le bord de la
    /// couronne ; quelques brindilles dans le tas.
    fn litter_under(
        &self,
        chunk: &mut Chunk,
        site: TreeSite,
        litter: Litter,
        radius: i32,
        ground: GroundBlocks,
        put: &impl Fn(&mut Chunk, i32, i32, BlockId) -> bool,
    ) {
        let block = match litter {
            Litter::Oak => ground.oak_litter,
            Litter::Birch => ground.birch_litter,
            Litter::Maple => ground.maple_litter,
            Litter::Needles => ground.needles,
            Litter::Petals => ground.petals.unwrap_or(ground.oak_litter),
        };
        // Les couronnes plus hautes (bosquets) jettent plus loin leurs feuilles.
        let radius = radius + site.boost / 2;
        for dx in -radius..=radius {
            for dz in -radius..=radius {
                let d2 = (dx * dx + dz * dz) as f32;
                let fall = 1.0 - d2 / ((radius + 1) * (radius + 1)) as f32;
                if fall <= 0.0 {
                    continue;
                }
                let (x, z) = (site.base.x + dx, site.base.z + dz);
                let r = roll(self.seed, x, z, 740);
                let chance = 0.7 * fall;
                if r < chance * 0.84 {
                    put(chunk, x, z, block);
                } else if r < chance * 0.84 + 0.05 * fall {
                    put(chunk, x, z, ground.twigs);
                }
            }
        }
    }

    /// Une souche, ou un tronc couché à côté de l'arbre : rare (un arbre sur quinze).
    #[allow(clippy::too_many_arguments)]
    fn fallen_wood(
        &self,
        chunk: &mut Chunk,
        site: TreeSite,
        radius: i32,
        trees: &TreeBlocks,
        ground: GroundBlocks,
        put: &impl Fn(&mut Chunk, i32, i32, BlockId) -> bool,
        on_top: &impl Fn(&mut Chunk, i32, i32, BlockId),
    ) {
        let h = hash3(self.seed, site.base.x, 0, site.base.z, 750);
        let log = trees.wood(site.kind).log;
        let Some((along_x, along_z)) = trees.lying(log) else {
            return;
        };
        let sign = |bit: u64| if (h >> bit) & 1 == 0 { -1 } else { 1 };
        match h % 15 {
            // Un arbre tombé : de 4 à 6 bûches couchées, à deux ou trois blocs du tronc.
            0 => {
                let length = 4 + ((h >> 8) % 3) as i32;
                let side = sign(12) * (radius.min(2) + 1 + ((h >> 14) % 2) as i32);
                let start = -(length / 2) + ((h >> 16) % 3) as i32 - 1;
                let x_axis = (h >> 20) & 1 == 0;
                for i in 0..length {
                    let (x, z) = if x_axis {
                        (site.base.x + start + i, site.base.z + side)
                    } else {
                        (site.base.x + side, site.base.z + start + i)
                    };
                    if put(chunk, x, z, if x_axis { along_x } else { along_z })
                        && roll(self.seed, x, z, 751) < 0.4
                    {
                        on_top(chunk, x, z, ground.moss_carpet);
                    }
                }
            }
            // Une souche : une bûche debout, parfois moussue.
            1 | 2 => {
                let (dx, dz) = (
                    sign(8) * (2 + ((h >> 10) % 3) as i32),
                    sign(9) * (1 + ((h >> 13) % 3) as i32),
                );
                let (x, z) = (site.base.x + dx, site.base.z + dz);
                if put(chunk, x, z, log) && (h >> 24) & 1 == 0 {
                    on_top(chunk, x, z, ground.moss_carpet);
                }
            }
            _ => {}
        }
    }

    /// Des cailloux : rares partout, fréquents sur les pentes et en montagne.
    fn place_pebbles(
        &self,
        chunk: &mut Chunk,
        origin: IVec3,
        columns: &[[Column; CHUNK_SIZE]; CHUNK_SIZE],
        ground: GroundBlocks,
        put: &impl Fn(&mut Chunk, i32, i32, BlockId) -> bool,
    ) {
        let last = CHUNK_SIZE - 1;
        for (lx, row) in columns.iter().enumerate() {
            for (lz, &column) in row.iter().enumerate() {
                if column.height < SEA_LEVEL {
                    continue;
                }
                // La pente, mesurée dans le chunk (un bord n'a qu'un voisin de ce côté).
                let neighbours = [
                    (lx > 0).then(|| columns[lx - 1][lz]),
                    (lx < last).then(|| columns[lx + 1][lz]),
                    (lz > 0).then(|| columns[lx][lz - 1]),
                    (lz < last).then(|| columns[lx][lz + 1]),
                ];
                let slope = neighbours
                    .iter()
                    .flatten()
                    .map(|n| (n.height - column.height).abs())
                    .max()
                    .unwrap_or(0);
                let rocky = matches!(
                    self.biomes.get(column.biome).kind,
                    BiomeKind::Mountains | BiomeKind::Peaks | BiomeKind::Beach
                );
                let chance = if slope >= 2 {
                    0.07
                } else if rocky {
                    0.04
                } else {
                    0.008
                };
                let (x, z) = (origin.x + lx as i32, origin.z + lz as i32);
                if roll(self.seed, x, z, 760) < chance {
                    put(chunk, x, z, ground.pebbles);
                }
            }
        }
    }
}
