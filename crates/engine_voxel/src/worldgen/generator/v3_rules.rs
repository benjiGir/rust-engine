//! Les données de choix de la génération v3 (lot 4 du plan) : les **biomes** par paramètres
//! (`assets/core/worldgen/biomes_v3.ron`) et les **règles de surface** (`surface_v3.ron`).
//!
//! - [`BiomeTable`] : chaque biome occupe une case dans l'espace (température, humidité,
//!   continentalité, érosion, pics et vallées, variété) ; une colonne prend le biome le plus proche (distance
//!   nulle dans la case, carré de l'écart dehors, plus un petit décalage propre au biome). C'est le
//!   choix « multi-bruits » de Minecraft moderne, avec nos cases.
//! - [`SurfaceRules`] : une liste ordonnée de règles (conditions, matériau) ; pour un bloc du sol du
//!   dessus, la première règle dont toutes les conditions tiennent donne le matériau.

use std::collections::BTreeMap;

use anyhow::{Context as _, Result, bail};
use serde::Deserialize;

use crate::block::BlockId;
use crate::registry::BlockRegistry;
use crate::worldgen::biome::{BiomeId, BiomeRegistry};
use crate::worldgen::density_graph::noise::{NoiseDef, NormalNoise};
use crate::worldgen::generation::fnv1a;

fn any() -> (f64, f64) {
    (-2.0, 2.0)
}

#[derive(Debug, Clone, Deserialize)]
struct BiomeEntry {
    /// Le biome de la case, ou, à la place, une famille et ses variantes (v5).
    #[serde(default)]
    biome: Option<String>,
    /// Le nom de la famille : il fixe le tirage de ses variantes dans chaque région.
    #[serde(default)]
    family: Option<String>,
    /// Les variantes de la famille et leur poids.
    #[serde(default)]
    variants: Vec<(String, u32)>,
    #[serde(default = "any")]
    temperature: (f64, f64),
    #[serde(default = "any")]
    humidity: (f64, f64),
    #[serde(default = "any")]
    continentalness: (f64, f64),
    #[serde(default = "any")]
    erosion: (f64, f64),
    #[serde(default = "any")]
    pv: (f64, f64),
    #[serde(default = "any")]
    variety: (f64, f64),
    #[serde(default)]
    offset: f64,
}

#[derive(Debug, Clone, Deserialize)]
struct BiomeFile {
    biomes: Vec<BiomeEntry>,
}

/// Les paramètres d'une colonne, dans l'ordre de la table.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub(super) struct Climate6 {
    pub temperature: f64,
    pub humidity: f64,
    pub continentalness: f64,
    pub erosion: f64,
    pub pv: f64,
    /// La variante d'un climat, à large échelle et indépendante du relief.
    pub variety: f64,
}

/// Le lecteur des tables de biomes : `biome: "core:plains"` plutôt que `biome: Some("core:plains")`.
fn read_table(text: &str) -> Result<BiomeFile> {
    ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(text)
        .context("table de biomes (biomes_v*.ron) illisible")
}

impl BiomeEntry {
    /// Les biomes que la case propose, avec leur poids : son biome seul, ou les variantes de sa
    /// famille.
    fn choices(&self) -> Result<Vec<(&str, u32)>> {
        let choices: Vec<(&str, u32)> = match (&self.biome, &self.family, self.variants.as_slice())
        {
            (Some(biome), None, []) => vec![(biome.as_str(), 1)],
            (None, Some(_), [_, ..]) => self
                .variants
                .iter()
                .map(|(biome, weight)| (biome.as_str(), *weight))
                .collect(),
            _ => bail!(
                "une case a soit « biome », soit « family » et des « variants » : {:?} / {:?}",
                self.biome,
                self.family
            ),
        };
        if choices.iter().any(|&(_, weight)| weight == 0) {
            bail!("poids nul dans la famille {:?}", self.family);
        }
        Ok(choices)
    }
}

/// Une case de la table.
#[derive(Debug, Clone)]
struct Cell {
    /// Les biomes possibles et leur poids (un seul hors des familles).
    choices: Vec<(BiomeId, u32)>,
    /// Ce qui distingue le tirage de cette famille de celui des autres.
    salt: u64,
    /// Les plages, dans l'ordre de [`Climate6`].
    ranges: [(f64, f64); 6],
    offset: f64,
}

/// Le choix des biomes par paramètres.
#[derive(Debug, Clone)]
pub(super) struct BiomeTable {
    entries: Vec<Cell>,
}

impl BiomeTable {
    pub(super) fn parse(text: &str, biomes: &BiomeRegistry) -> Result<Self> {
        let file = read_table(text)?;
        let mut entries = Vec::new();
        for e in file.biomes {
            let mut choices = Vec::new();
            for (key, weight) in e.choices()? {
                // Un biome d'un mod absent est ignoré (la table du jeu de base reste valable).
                match biomes.id(key) {
                    Some(id) => choices.push((id, weight)),
                    None => log::warn!("biomes v3 : biome « {key} » inconnu, ignoré"),
                }
            }
            if choices.is_empty() {
                continue;
            }
            entries.push(Cell {
                choices,
                salt: e.family.as_deref().map_or(0, |f| fnv1a(f.as_bytes())),
                ranges: [
                    e.temperature,
                    e.humidity,
                    e.continentalness,
                    e.erosion,
                    e.pv,
                    e.variety,
                ],
                offset: e.offset,
            });
        }
        if entries.is_empty() {
            bail!("biomes v3 : aucun biome connu");
        }
        Ok(Self { entries })
    }

    /// Le biome de la case la plus proche des paramètres. Pour une famille, `roll(salt)` donne le
    /// tirage de la région du point (il n'est demandé que s'il y a plusieurs variantes).
    pub(super) fn pick(&self, p: Climate6, roll: impl FnOnce(u64) -> u64) -> BiomeId {
        let values = p.values();
        let distance = |ranges: &[(f64, f64); 6], offset: f64| {
            let mut d = offset * offset;
            for (v, (lo, hi)) in values.iter().zip(ranges) {
                let gap = if v < lo {
                    lo - v
                } else if v > hi {
                    v - hi
                } else {
                    0.0
                };
                d += gap * gap;
            }
            d
        };
        let cell = self
            .entries
            .iter()
            .min_by(|a, b| distance(&a.ranges, a.offset).total_cmp(&distance(&b.ranges, b.offset)))
            .expect("table non vide");
        cell.choose(roll)
    }

    /// À quel point les paramètres sont **dans** les cases qui donnent `biome` (v5, pour son relief) :
    /// 1 au large, 0 hors de ces cases, avec un fondu entre les deux. `roll(salt)` donne le tirage
    /// d'une famille dans la région considérée.
    ///
    /// Le fondu s'étend sur [`FADE`] vers les bords de la case et vers les cases qui passent avant
    /// elle dans la table (la première de la liste l'emporte), sauf celles dont le biome est dans
    /// `ignore` : le relief s'en occupe lui-même (les rivières). Deux cases qui se suivent sur un seul
    /// paramètre n'ont pas de fondu entre elles. La table n'a alors aucun décalage.
    pub(super) fn presence(
        &self,
        p: Climate6,
        biome: BiomeId,
        ignore: &[BiomeId],
        roll: impl Fn(u64) -> u64,
    ) -> f64 {
        let values = p.values();
        let holds: Vec<usize> = (0..self.entries.len())
            .filter(|&i| {
                let cell = &self.entries[i];
                cell.choices.iter().any(|&(id, _)| id == biome) && cell.choose(&roll) == biome
            })
            .collect();
        let mut boxes: Vec<([(f64, f64); 6], usize)> =
            holds.iter().map(|&i| (self.entries[i].ranges, i)).collect();
        merge_boxes(&mut boxes);
        let mut best: f64 = 0.0;
        for (ranges, first) in boxes {
            // La marge à l'intérieur de la case, en largeurs de fondu.
            let mut margin = f64::INFINITY;
            for ((v, (lo, hi)), fade) in values.iter().zip(ranges).zip(FADE) {
                margin = margin.min((v - lo).min(hi - v) / fade);
            }
            // La distance aux cases qui passent avant.
            for (i, cell) in self.entries[..first].iter().enumerate() {
                if margin <= best || holds.contains(&i) {
                    continue;
                }
                if cell.choices.iter().all(|(id, _)| ignore.contains(id)) {
                    continue;
                }
                let mut squared = 0.0;
                for ((v, (lo, hi)), fade) in values.iter().zip(cell.ranges).zip(FADE) {
                    let gap = (lo - v).max(v - hi).max(0.0) / fade;
                    squared += gap * gap;
                }
                margin = margin.min(f64::sqrt(squared));
            }
            best = best.max(margin);
        }
        smooth(best)
    }

    /// Les paramètres sont-ils dans une case qui peut donner `biome` ? (Un test rapide avant
    /// [`Self::presence`].)
    pub(super) fn may_hold(&self, p: Climate6, biome: BiomeId) -> bool {
        let values = p.values();
        self.entries.iter().any(|cell| {
            cell.choices.iter().any(|&(id, _)| id == biome)
                && values
                    .iter()
                    .zip(cell.ranges)
                    .all(|(v, (lo, hi))| *v > lo && *v < hi)
        })
    }
}

/// La largeur du fondu d'un relief aux bords de sa case, paramètre par paramètre (dans l'ordre de
/// [`Climate6`]) : ceux qui varient lentement en blocs ont un fondu étroit.
const FADE: [f64; 6] = [0.025, 0.05, 0.05, 0.07, 0.08, 0.05];

/// La courbe douce de 0 (t ≤ 0) à 1 (t ≥ 1).
pub(super) fn smooth(t: f64) -> f64 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Réunit les cases qui ne diffèrent que sur un paramètre, où leurs plages se touchent. Chaque case
/// réunie garde le plus petit rang de celles qui la composent.
fn merge_boxes(boxes: &mut Vec<([(f64, f64); 6], usize)>) {
    let mut i = 0;
    while i < boxes.len() {
        let mut j = i + 1;
        while j < boxes.len() {
            let (a, b) = (boxes[i].0, boxes[j].0);
            let differ: Vec<usize> = (0..6).filter(|&k| a[k] != b[k]).collect();
            match differ[..] {
                [k] if a[k].0 <= b[k].1 && b[k].0 <= a[k].1 => {
                    boxes[i].0[k] = (a[k].0.min(b[k].0), a[k].1.max(b[k].1));
                    boxes[i].1 = boxes[i].1.min(boxes[j].1);
                    boxes.remove(j);
                    // La case réunie peut en toucher d'autres.
                    j = i + 1;
                }
                _ => j += 1,
            }
        }
        i += 1;
    }
}

impl Climate6 {
    /// Les paramètres dans l'ordre de la table.
    fn values(self) -> [f64; 6] {
        [
            self.temperature,
            self.humidity,
            self.continentalness,
            self.erosion,
            self.pv,
            self.variety,
        ]
    }
}

impl Cell {
    /// Le biome de la case ; pour une famille, celui que désigne le tirage.
    fn choose(&self, roll: impl FnOnce(u64) -> u64) -> BiomeId {
        if let [(only, _)] = self.choices[..] {
            return only;
        }
        let total: u64 = self.choices.iter().map(|&(_, w)| u64::from(w)).sum();
        let mut target = roll(self.salt) % total;
        for &(id, weight) in &self.choices {
            match target.checked_sub(u64::from(weight)) {
                Some(rest) => target = rest,
                None => return id,
            }
        }
        unreachable!("le tirage est inférieur à la somme des poids")
    }
}

#[derive(Debug, Clone, Deserialize)]
enum Condition {
    Depth { max: i32 },
    Subsurface,
    Biomes(Vec<String>),
    Underwater,
    Cold,
    Steep,
    AboveY(i32),
    BelowY(i32),
    Noise { noise: String, min: f64, max: f64 },
    Not(Box<Condition>),
}

#[derive(Debug, Clone, Deserialize)]
enum MaterialDef {
    Block(String),
    BiomeSurface,
    BiomeSubsurface,
    BiomeUnderwater,
    Band,
}

#[derive(Debug, Clone, Deserialize)]
struct RuleDef {
    when: Vec<Condition>,
    then: MaterialDef,
}

#[derive(Debug, Clone, Deserialize)]
struct SurfaceFile {
    /// Jusqu'à quelle profondeur sous le sommet les règles voient un bloc d'un chunk plus bas que le
    /// sommet (v5 : les falaises hautes gardent leur roche d'un chunk à l'autre).
    #[serde(default = "default_depth_limit")]
    depth_limit: i32,
    #[serde(default)]
    noises: BTreeMap<String, NoiseDef>,
    rules: Vec<RuleDef>,
}

#[derive(Debug, Clone)]
enum Test {
    Depth(i32),
    Subsurface,
    Biomes(Vec<bool>),
    Underwater,
    Cold,
    Steep,
    AboveY(i32),
    BelowY(i32),
    Noise(usize, f64, f64),
    Not(Box<Test>),
}

/// Le matériau d'une règle.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Material {
    Block(BlockId),
    BiomeSurface,
    BiomeSubsurface,
    BiomeUnderwater,
    Band,
}

/// Ce qu'on sait d'un bloc du sol du dessus.
#[derive(Debug, Clone, Copy)]
pub(super) struct SurfaceSpot {
    pub x: i32,
    pub y: i32,
    pub z: i32,
    /// Blocs sous le sommet de la colonne (0 : le bloc du dessus).
    pub depth: i32,
    pub subsurface_depth: i32,
    pub biome: BiomeId,
    pub underwater: bool,
    pub cold: bool,
    pub steep: bool,
}

fn default_depth_limit() -> i32 {
    8
}

/// Les règles de surface compilées.
#[derive(Debug, Clone)]
pub(super) struct SurfaceRules {
    depth_limit: i32,
    rules: Vec<(Vec<Test>, Material)>,
    noises: Vec<NormalNoise>,
}

impl SurfaceRules {
    pub(super) fn parse(
        text: &str,
        seed: u64,
        blocks: &BlockRegistry,
        biomes: &BiomeRegistry,
    ) -> Result<Self> {
        let file: SurfaceFile = ron::from_str(text).context("surface_v3.ron illisible")?;
        let names: Vec<String> = file.noises.keys().cloned().collect();
        let noises = file
            .noises
            .iter()
            .map(|(name, def)| NormalNoise::new(seed, &format!("surface/{name}"), def))
            .collect();
        fn test(c: &Condition, names: &[String], biomes: &BiomeRegistry) -> Result<Test> {
            Ok(match c {
                Condition::Depth { max } => Test::Depth(*max),
                Condition::Subsurface => Test::Subsurface,
                Condition::Biomes(keys) => {
                    let mut set = vec![false; 256];
                    for key in keys {
                        match biomes.id(key) {
                            Some(id) => set[id.0 as usize] = true,
                            None => log::warn!("surface v3 : biome « {key} » inconnu"),
                        }
                    }
                    Test::Biomes(set)
                }
                Condition::Underwater => Test::Underwater,
                Condition::Cold => Test::Cold,
                Condition::Steep => Test::Steep,
                Condition::AboveY(y) => Test::AboveY(*y),
                Condition::BelowY(y) => Test::BelowY(*y),
                Condition::Noise { noise, min, max } => Test::Noise(
                    names
                        .iter()
                        .position(|n| n == noise)
                        .with_context(|| format!("surface v3 : bruit « {noise} » inconnu"))?,
                    *min,
                    *max,
                ),
                Condition::Not(inner) => Test::Not(Box::new(test(inner, names, biomes)?)),
            })
        }
        let mut rules = Vec::new();
        for rule in &file.rules {
            let tests = rule
                .when
                .iter()
                .map(|c| test(c, &names, biomes))
                .collect::<Result<Vec<_>>>()?;
            let material = match &rule.then {
                MaterialDef::Block(key) => Material::Block(
                    blocks
                        .id(key)
                        .with_context(|| format!("surface v3 : bloc « {key} » inconnu"))?,
                ),
                MaterialDef::BiomeSurface => Material::BiomeSurface,
                MaterialDef::BiomeSubsurface => Material::BiomeSubsurface,
                MaterialDef::BiomeUnderwater => Material::BiomeUnderwater,
                MaterialDef::Band => Material::Band,
            };
            rules.push((tests, material));
        }
        Ok(Self {
            depth_limit: file.depth_limit,
            rules,
            noises,
        })
    }

    /// Voir `depth_limit` du fichier.
    pub(super) fn depth_limit(&self) -> i32 {
        self.depth_limit
    }

    fn holds(&self, test: &Test, s: &SurfaceSpot) -> bool {
        match test {
            Test::Depth(max) => s.depth <= *max,
            Test::Subsurface => s.depth <= s.subsurface_depth,
            Test::Biomes(set) => set[s.biome.0 as usize],
            Test::Underwater => s.underwater,
            Test::Cold => s.cold,
            Test::Steep => s.steep,
            Test::AboveY(y) => s.y >= *y,
            Test::BelowY(y) => s.y < *y,
            Test::Noise(i, min, max) => {
                let v = self.noises[*i].sample(f64::from(s.x), 0.0, f64::from(s.z));
                v >= *min && v < *max
            }
            Test::Not(inner) => !self.holds(inner, s),
        }
    }

    /// Le matériau du bloc, ou `None` : la roche.
    pub(super) fn material(&self, s: &SurfaceSpot) -> Option<Material> {
        self.rules
            .iter()
            .find(|(tests, _)| tests.iter().all(|t| self.holds(t, s)))
            .map(|(_, m)| *m)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn registries() -> (std::sync::Arc<BlockRegistry>, BiomeRegistry) {
        let blocks = BlockRegistry::builtin();
        let biomes = BiomeRegistry::builtin(&blocks).unwrap();
        (blocks, biomes)
    }

    /// Les clés de biomes qu'une table nomme, familles comprises.
    fn named(text: &str) -> Vec<String> {
        let file = read_table(text).unwrap();
        file.biomes
            .iter()
            .flat_map(|e| e.choices().unwrap())
            .map(|(key, _)| key.to_string())
            .collect()
    }

    #[test]
    fn the_core_tables_only_name_known_biomes_and_blocks() {
        let (blocks, biomes) = registries();
        let v3 = named(include_str!(
            "../../../../../assets/core/worldgen/biomes_v3.ron"
        ));
        // La v4 (climat par latitude) et la v5 (familles) : mêmes vérifications, avec leurs biomes de
        // plus.
        let v4 = named(include_str!(
            "../../../../../assets/core/worldgen/biomes_v4.ron"
        ));
        let v5 = named(include_str!(
            "../../../../../assets/core/worldgen/biomes_v5.ron"
        ));
        for key in v3.iter().chain(&v4).chain(&v5) {
            assert!(biomes.id(key).is_some(), "biome inconnu : {key}");
        }
        // La v5 ne garde pas les deux anciennes versions que de meilleures ont remplacées.
        const REPLACED_IN_V5: [&str; 2] = ["core:prairie", "core:maple_woods"];
        // Les biomes apparus avec la v5 : les tables d'avant ne changent jamais.
        const V5_ONLY: [&str; 25] = [
            "core:sandstone_gorges",
            "core:dune_sea",
            "core:needle_forest",
            "core:fallen_giants",
            "core:ice_field",
            "core:high_plateau",
            "core:peat_bog",
            "core:golden_larch",
            "core:pine_barrens",
            "core:willow_grove",
            "core:bamboo_forest",
            "core:palm_grove",
            "core:baobab_savanna",
            "core:chalk_cliffs",
            "core:calanques",
            "core:basalt_columns",
            "core:limestone_pinnacles",
            "core:salt_flats",
            "core:petrified_forest",
            "core:granite_chaos",
            "core:jacaranda_grove",
            "core:mangrove",
            "core:lichen_taiga",
            "core:rose_arches",
            "core:slate_ridges",
        ];
        for (_, def) in biomes
            .iter()
            .filter(|(_, d)| d.key != "core:volcano" && !d.underground)
        {
            assert!(
                v4.contains(&def.key) != V5_ONLY.contains(&def.key.as_str()),
                "{} : mauvaise présence dans biomes_v4.ron",
                def.key
            );
            assert!(
                v5.contains(&def.key) != REPLACED_IN_V5.contains(&def.key.as_str()),
                "{} : mauvaise présence dans biomes_v5.ron",
                def.key
            );
        }
        // Les biomes de la v4 seulement n'existent pas dans la table v3, qui ne change jamais.
        const V4_ONLY: [&str; 6] = [
            "core:great_prairie",
            "core:autumn_maples",
            "core:snowy_plains",
            "core:fjord",
            "core:rainforest",
            "core:arid_desert",
        ];
        // Chaque biome du jeu de base a au moins une case : aucun n'est oublié (sauf le volcan, qui suit
        // les cônes du relief et non le climat, et les biomes souterrains).
        for (_, def) in biomes.iter().filter(|(_, d)| {
            d.key != "core:volcano"
                && !d.underground
                && !V4_ONLY.contains(&d.key.as_str())
                && !V5_ONLY.contains(&d.key.as_str())
        }) {
            assert!(
                v3.contains(&def.key),
                "{} n'a pas de case dans biomes_v3.ron",
                def.key
            );
        }
        for surface in [
            include_str!("../../../../../assets/core/worldgen/surface_v3.ron"),
            include_str!("../../../../../assets/core/worldgen/surface_v4.ron"),
            include_str!("../../../../../assets/core/worldgen/surface_v5.ron"),
        ] {
            SurfaceRules::parse(surface, 1, &blocks, &biomes).unwrap();
        }
    }

    #[test]
    fn the_nearest_case_wins_and_offsets_break_ties() {
        let (_, biomes) = registries();
        let table = BiomeTable::parse(
            r#"(biomes: [
                (biome: "core:plains", temperature: (-0.2, 0.2)),
                (biome: "core:desert", temperature: (0.6, 2.0)),
                (biome: "core:flower_meadow", temperature: (-0.2, 0.2), offset: 0.1),
            ])"#,
            &biomes,
        )
        .unwrap();
        let at = |t: f64| {
            table.pick(
                Climate6 {
                    temperature: t,
                    ..Climate6::default()
                },
                |_| unreachable!("aucune famille ici"),
            )
        };
        assert_eq!(
            at(0.0),
            biomes.id("core:plains").unwrap(),
            "à égalité, le plus petit décalage"
        );
        assert_eq!(at(0.9), biomes.id("core:desert").unwrap());
        // Entre les deux cases, la plus proche.
        assert_eq!(at(0.35), biomes.id("core:plains").unwrap());
        assert_eq!(at(0.45), biomes.id("core:desert").unwrap());
    }

    #[test]
    fn a_family_shares_its_regions_between_variants_by_weight() {
        let (_, biomes) = registries();
        let table = BiomeTable::parse(
            r#"(biomes: [
                (family: "essai", variants: [("core:plains", 3), ("mod_absent:biome", 5), ("core:desert", 1)]),
            ])"#,
            &biomes,
        )
        .unwrap();
        let picks: Vec<_> = (0..8)
            .map(|roll| table.pick(Climate6::default(), |_| roll))
            .collect();
        let plains = biomes.id("core:plains").unwrap();
        // Le biome du mod absent est ignoré : trois régions sur quatre en plaine.
        assert_eq!(picks.iter().filter(|&&id| id == plains).count(), 6);
        // Une case dit un biome ou une famille, pas les deux, ni aucun.
        for bad in [
            r#"(biomes: [(biome: "core:plains", family: "x", variants: [("core:desert", 1)])])"#,
            r#"(biomes: [(temperature: (0.0, 1.0))])"#,
            r#"(biomes: [(family: "x", variants: [("core:desert", 0)])])"#,
        ] {
            assert!(BiomeTable::parse(bad, &biomes).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_first_matching_rule_gives_the_material() {
        let (blocks, biomes) = registries();
        let rules = SurfaceRules::parse(
            r#"(rules: [
                (when: [Steep, Depth(max: 1)], then: Block("core:stone")),
                (when: [Depth(max: 0), Cold], then: Block("core:snow")),
                (when: [Not(Underwater), Depth(max: 0)], then: BiomeSurface),
                (when: [Subsurface], then: BiomeSubsurface),
            ])"#,
            1,
            &blocks,
            &biomes,
        )
        .unwrap();
        let spot = SurfaceSpot {
            x: 0,
            y: 80,
            z: 0,
            depth: 0,
            subsurface_depth: 3,
            biome: biomes.id("core:plains").unwrap(),
            underwater: false,
            cold: false,
            steep: false,
        };
        let stone = blocks.id("core:stone").unwrap();
        let snow = blocks.id("core:snow").unwrap();
        assert_eq!(rules.material(&spot), Some(Material::BiomeSurface));
        assert_eq!(
            rules.material(&SurfaceSpot {
                steep: true,
                ..spot
            }),
            Some(Material::Block(stone))
        );
        assert_eq!(
            rules.material(&SurfaceSpot { cold: true, ..spot }),
            Some(Material::Block(snow))
        );
        assert_eq!(
            rules.material(&SurfaceSpot { depth: 2, ..spot }),
            Some(Material::BiomeSubsurface)
        );
        assert_eq!(
            rules.material(&SurfaceSpot { depth: 5, ..spot }),
            None,
            "plus bas : la roche"
        );
        assert_eq!(
            rules.material(&SurfaceSpot {
                underwater: true,
                ..spot
            }),
            Some(Material::BiomeSubsurface),
            "sous l'eau, la règle du dessus ne tient plus : la suivante s'applique"
        );
    }
}
