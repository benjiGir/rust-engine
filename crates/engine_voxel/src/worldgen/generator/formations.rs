//! Les **formations** (v5, lot L2 de `docs/plan-biomes-3.md`) : des repères trop fins pour le graphe de
//! densité, posés comme des arbres : aiguilles de pierre, troncs géants couchés, flèches de glace,
//! rochers, troncs morts, les oasis (lot L3) et les lames de pierre (lot L4). Leur liste est dans `assets/core/worldgen/formations_v5.ron`, leurs formes
//! dans [`shapes`].
//!
//! Comme les arbres, les formations d'une colonne de chunks ne dépendent que de la graine et de leur
//! position : chaque chunk recalcule celles des 9 colonnes autour et n'écrit que ses blocs. Le choix
//! des **sites** ne lit que la surface approchée (celle du terrain lointain), calculable partout sans
//! construire de colonne de chunks ; la hauteur exacte du pied n'est lue qu'au moment de poser.

mod shapes;

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use anyhow::{Context as _, Result};
use glam::{IVec2, IVec3};
use serde::Deserialize;

use super::{SEA_LEVEL, TerrainGenerator, hash3};
use crate::block::BlockId;
use crate::chunk::{CHUNK_SIZE, Chunk};
use crate::registry::{BlockRegistry, Shape as BlockShape};
use crate::world::World;
use crate::worldgen::biome::{BiomeId, BiomeRegistry};
use crate::worldgen::trees::{self, Part, Rng64, TreeKind};

use shapes::Layer;

/// La distance la plus grande entre le centre d'une formation et un de ses blocs, en blocs : moins
/// qu'un chunk, pour que les 9 colonnes autour suffisent.
pub(super) const REACH: i32 = 24;
/// La hauteur la plus grande d'une formation au-dessus de son pied.
pub(super) const HEIGHT: i32 = 32;
/// Au-delà, on vide le cache des sites.
const CACHE_LIMIT: usize = 8192;
const SIZE: i32 = CHUNK_SIZE as i32;

/// La forme d'une formation, telle qu'écrite dans le fichier (des intervalles à tirer).
#[derive(Debug, Clone, Deserialize)]
enum ShapeDef {
    /// Une colonne qui s'amincit (`taper` : la part du rayon qui reste en haut), un peu penchée
    /// (`lean`, en blocs par bloc de haut), avec jusqu'à `companions` petites colonnes autour.
    Spire {
        height: (i32, i32),
        radius: (f32, f32),
        taper: f32,
        lean: f32,
        companions: u32,
        rock: String,
        patch: String,
        patch_share: f32,
        cap: String,
    },
    /// Un rocher arrondi à demi enfoncé, avec jusqu'à `stack` rochers plus petits posés dessus.
    Boulder {
        radius: (f32, f32),
        #[serde(default)]
        stack: u32,
        rock: String,
        patch: String,
        patch_share: f32,
        cap: String,
    },
    /// Une lame de pierre mince et haute, à la crête découpée, de demi-longueur `length`, avec
    /// jusqu'à `companions` lames plus petites à côté d'elle. `lean` la penche (en blocs par bloc de
    /// haut) ; `heading` borne son orientation, en degrés (par défaut, au hasard).
    Blade {
        height: (i32, i32),
        length: (f32, f32),
        thickness: (f32, f32),
        companions: u32,
        #[serde(default)]
        lean: f32,
        #[serde(default)]
        heading: Option<(f32, f32)>,
        rock: String,
        patch: String,
        patch_share: f32,
        cap: String,
    },
    /// Un tronc énorme couché selon x ou z, creux s'il est assez gros, avec sa motte de racines.
    /// `woods` : les paires (bûche selon x, bûche selon z), une tirée par tronc.
    Trunk {
        length: (i32, i32),
        radius: (f32, f32),
        woods: Vec<(String, String)>,
        moss: String,
        carpet: String,
        roots: String,
        /// La part de la mousse habituelle sur le dos (0 : aucune).
        #[serde(default = "full")]
        mossy: f32,
        /// Au-dessus de zéro, le tronc est brisé en tronçons de cette longueur, un bloc entre eux.
        #[serde(default)]
        segments: i32,
    },
    /// Un tronc mort, debout, avec parfois un moignon de branche. `logs` : (debout, selon x, selon z).
    /// Avec un `girth` au-dessus de zéro (le rayon), une souche épaisse à la cassure déchiquetée.
    Snag {
        height: (i32, i32),
        #[serde(default)]
        girth: (f32, f32),
        logs: Vec<(String, String, String)>,
    },
    /// Une oasis : un bassin au ras du sol, une couronne d'herbe large de `rim`, des roseaux au bord
    /// et `palms` palmiers autour. `reed` : (pied, tête).
    Oasis {
        radius: (f32, f32),
        rim: f32,
        palms: (u32, u32),
        water: String,
        shore: String,
        soil: String,
        bed: String,
        reed: (String, String),
        tuft: String,
    },
    /// Une arche : une demi-ellipse de pierre de demi-ouverture `span` et de hauteur `height`,
    /// plus épaisse (`thickness`, le rayon à la clé) vers les pieds.
    Arch {
        span: (f32, f32),
        height: (i32, i32),
        thickness: (f32, f32),
        rock: String,
        patch: String,
        patch_share: f32,
        cap: String,
    },
}

fn full() -> f32 {
    1.0
}

#[derive(Debug, Clone, Deserialize)]
struct FormationDef {
    name: String,
    biomes: Vec<String>,
    cell: i32,
    chance: f32,
    far: (f32, f32, f32),
    shape: ShapeDef,
}

#[derive(Debug, Clone, Deserialize)]
struct FormationFile {
    formations: Vec<FormationDef>,
}

/// Un bloc de couverture : plein, il remplace le dessus de la formation ; mince (tapis), il se pose
/// par-dessus.
#[derive(Debug, Clone, Copy)]
struct Cover {
    block: BlockId,
    thin: bool,
}

/// La forme avec ses blocs retrouvés dans le registre.
#[derive(Debug, Clone)]
enum Kind {
    Spire {
        height: (i32, i32),
        radius: (f32, f32),
        taper: f32,
        lean: f32,
        companions: u32,
        rock: BlockId,
        patch: BlockId,
        patch_share: f32,
        cap: Cover,
    },
    Boulder {
        radius: (f32, f32),
        stack: u32,
        rock: BlockId,
        patch: BlockId,
        patch_share: f32,
        cap: Cover,
    },
    Blade {
        height: (i32, i32),
        length: (f32, f32),
        thickness: (f32, f32),
        companions: u32,
        lean: f32,
        /// En radians.
        heading: (f32, f32),
        rock: BlockId,
        patch: BlockId,
        patch_share: f32,
        cap: Cover,
    },
    Trunk {
        length: (i32, i32),
        radius: (f32, f32),
        woods: Vec<(BlockId, BlockId)>,
        moss: BlockId,
        carpet: BlockId,
        roots: BlockId,
        mossy: f32,
        segments: i32,
    },
    Snag {
        height: (i32, i32),
        girth: (f32, f32),
        logs: Vec<(BlockId, BlockId, BlockId)>,
    },
    Oasis {
        radius: (f32, f32),
        rim: f32,
        palms: (u32, u32),
        water: BlockId,
        shore: BlockId,
        soil: BlockId,
        bed: BlockId,
        reed: (BlockId, BlockId),
        tuft: BlockId,
    },
    Arch {
        span: (f32, f32),
        height: (i32, i32),
        thickness: (f32, f32),
        rock: BlockId,
        patch: BlockId,
        patch_share: f32,
        cap: Cover,
    },
}

#[derive(Debug)]
struct Formation {
    biomes: Vec<BiomeId>,
    cell: i32,
    chance: f32,
    far: [f32; 3],
    salt: u64,
    kind: Kind,
}

/// Les dimensions tirées pour un site.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Body {
    Spire {
        height: i32,
        radius: f32,
    },
    Boulder {
        radius: f32,
    },
    Trunk {
        along_x: bool,
        length: i32,
        radius: f32,
        wood: usize,
    },
    Snag {
        height: i32,
        log: usize,
        /// Le rayon d'une souche épaisse (0 : un tronc d'un bloc).
        radius: f32,
    },
    Oasis {
        radius: f32,
    },
    Blade {
        height: i32,
        /// La demi-longueur et la demi-épaisseur au pied.
        length: f32,
        thickness: f32,
        /// La direction de la lame, en radians.
        angle: f32,
    },
    Arch {
        /// La demi-ouverture, d'un pied au centre.
        half: f32,
        height: i32,
        thickness: f32,
        /// La direction d'un pied à l'autre, en radians.
        angle: f32,
    },
}

/// Une formation à poser.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Site {
    formation: usize,
    /// La colonne du centre.
    center: IVec2,
    seed: u64,
    body: Body,
}

impl Kind {
    /// La distance gardée entre le centre et le bord de sa case de tirage. Deux oasis voisines ne
    /// doivent pas se chevaucher : le déblai de l'une viderait l'eau ou les palmes de l'autre.
    fn margin(&self, cell: i32) -> i32 {
        match *self {
            Kind::Oasis { radius, rim, .. } => {
                (shapes::oasis_reach(radius.1, rim) + 1).min((cell - 1) / 2)
            }
            _ => 0,
        }
    }
}

impl Site {
    /// La demi-emprise au sol selon x et z : là, ni arbre ni plante.
    fn half(&self, kind: &Kind) -> IVec2 {
        match self.body {
            Body::Spire { radius, .. } => {
                let companions = matches!(kind, Kind::Spire { companions, .. } if *companions > 0);
                IVec2::splat((radius * 1.25).ceil() as i32 + if companions { 5 } else { 1 })
            }
            Body::Boulder { radius } => IVec2::splat((radius * 1.25).ceil() as i32),
            Body::Trunk {
                along_x,
                length,
                radius,
                ..
            } => {
                let (along, across) = (length / 2 + 2, radius.ceil() as i32 + 1);
                if along_x {
                    IVec2::new(along, across)
                } else {
                    IVec2::new(across, along)
                }
            }
            Body::Snag { radius, .. } => IVec2::splat((radius.ceil() as i32).max(1)),
            // La boîte de la lame principale : les petites, à côté, laissent pousser entre elles.
            Body::Blade {
                height,
                length,
                thickness,
                angle,
            } => {
                // Penchée, elle déborde de côté.
                let lean = match kind {
                    Kind::Blade { lean, .. } => lean * height as f32,
                    _ => 0.0,
                };
                box_around(angle, length, thickness + lean)
            }
            Body::Arch {
                half,
                thickness,
                angle,
                ..
            } => box_around(
                angle,
                half + thickness * shapes::ARCH_FOOT,
                thickness * shapes::ARCH_FOOT,
            ),
            Body::Oasis { radius } => {
                let rim = match kind {
                    Kind::Oasis { rim, .. } => *rim,
                    _ => 0.0,
                };
                IVec2::splat(shapes::oasis_reach(radius, rim))
            }
        }
    }

    /// Les points où lire le sol : le centre et le tour de l'emprise.
    fn ground_points(&self, kind: &Kind) -> Vec<IVec2> {
        let c = self.center;
        match self.body {
            Body::Snag { radius, .. } => {
                let r = radius.round() as i32;
                [IVec2::ZERO, IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                    .map(|d| c + d * r)
                    .to_vec()
            }
            // Le tour de la couronne, dans huit directions : le bassin se creuse au plus bas.
            Body::Oasis { radius } => {
                let rim = match kind {
                    Kind::Oasis { rim, .. } => *rim,
                    _ => 0.0,
                };
                let r = (radius + rim).round() as i32;
                let d = (r * 7 + 5) / 10;
                [
                    (0, 0),
                    (r, 0),
                    (-r, 0),
                    (0, r),
                    (0, -r),
                    (d, d),
                    (-d, d),
                    (d, -d),
                    (-d, -d),
                ]
                .map(|(x, z)| c + IVec2::new(x, z))
                .to_vec()
            }
            Body::Trunk {
                along_x, length, ..
            } => {
                let axis = if along_x { IVec2::X } else { IVec2::Y };
                (0..=4)
                    .map(|k| c + axis * (k * length / 4 - length / 2))
                    .collect()
            }
            // Le centre et les deux pieds.
            Body::Arch { half, angle, .. } => {
                let along = IVec2::new(
                    (angle.cos() * half).round() as i32,
                    (angle.sin() * half).round() as i32,
                );
                vec![c, c + along, c - along]
            }
            Body::Blade { length, angle, .. } => {
                let along = IVec2::new(
                    (angle.cos() * length).round() as i32,
                    (angle.sin() * length).round() as i32,
                );
                vec![c, c + along, c - along]
            }
            Body::Spire { radius, .. } | Body::Boulder { radius } => {
                let r = match kind {
                    Kind::Spire { companions, .. } if *companions > 0 => radius + 3.0,
                    _ => radius,
                }
                .round() as i32;
                [IVec2::ZERO, IVec2::X, -IVec2::X, IVec2::Y, -IVec2::Y]
                    .map(|d| c + d * r)
                    .to_vec()
            }
        }
    }

    /// Le dénivelé accepté sous la formation.
    fn max_slope(&self) -> i32 {
        match self.body {
            Body::Spire { .. } => 5,
            Body::Boulder { .. } => 4,
            Body::Trunk { .. } => 3,
            // Un tronc fin se pose n'importe où.
            Body::Snag { radius, .. } => {
                if radius > 0.0 {
                    3
                } else {
                    0
                }
            }
            Body::Oasis { .. } => 3,
            Body::Blade { .. } => 6,
            Body::Arch { .. } => 5,
        }
    }
}

/// Une formation vue de loin.
#[derive(Debug, Clone, Copy)]
pub(crate) enum Silhouette {
    /// Une colonne (demi-largeur, hauteur), coiffée d'une pointe.
    Column {
        x: f32,
        z: f32,
        ground: f32,
        half: f32,
        height: f32,
        tip: f32,
        color: [f32; 3],
    },
    /// Un volume bas et long.
    Block {
        x: f32,
        z: f32,
        ground: f32,
        half_x: f32,
        half_z: f32,
        height: f32,
        color: [f32; 3],
    },
}

/// Les sites d'une colonne de chunks, partagés sans copie.
type Sites = Arc<[Site]>;

/// Les formations d'un monde.
#[derive(Debug)]
pub(super) struct Formations {
    list: Vec<Formation>,
    cache: Mutex<HashMap<(i32, i32), Sites>>,
}

impl Formations {
    pub(super) fn parse(
        text: &str,
        blocks: &BlockRegistry,
        biomes: &BiomeRegistry,
    ) -> Result<Self> {
        let file: FormationFile = ron::from_str(text).context("formations_v5.ron illisible")?;
        let mut list = Vec::new();
        for (index, def) in file.formations.into_iter().enumerate() {
            let known: Vec<BiomeId> = def.biomes.iter().filter_map(|k| biomes.id(k)).collect();
            if known.is_empty() {
                log::warn!("formation « {} » : aucun de ses biomes, ignorée", def.name);
                continue;
            }
            // Un registre réduit (des tests) peut ne pas avoir tous les blocs.
            let Some(kind) = resolve(def.shape, blocks) else {
                log::warn!("formation « {} » : bloc inconnu, ignorée", def.name);
                continue;
            };
            list.push(Formation {
                biomes: known,
                cell: def.cell.max(8),
                chance: def.chance,
                far: [def.far.0, def.far.1, def.far.2],
                salt: 900 + index as u64 * 4,
                kind,
            });
        }
        Ok(Self {
            list,
            cache: Mutex::default(),
        })
    }

    pub(super) fn clear(&self) {
        self.cache.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

fn resolve(shape: ShapeDef, blocks: &BlockRegistry) -> Option<Kind> {
    let id = |key: &str| blocks.id(key);
    let cover = |key: &str| {
        let block = blocks.id(key)?;
        let def = blocks.def(block);
        Some(Cover {
            block,
            thin: !(def.solid && def.shape == BlockShape::Cube),
        })
    };
    Some(match shape {
        ShapeDef::Spire {
            height,
            radius,
            taper,
            lean,
            companions,
            rock,
            patch,
            patch_share,
            cap,
        } => Kind::Spire {
            height,
            radius,
            taper,
            lean,
            companions,
            rock: id(&rock)?,
            patch: id(&patch)?,
            patch_share,
            cap: cover(&cap)?,
        },
        ShapeDef::Boulder {
            radius,
            stack,
            rock,
            patch,
            patch_share,
            cap,
        } => Kind::Boulder {
            radius,
            stack,
            rock: id(&rock)?,
            patch: id(&patch)?,
            patch_share,
            cap: cover(&cap)?,
        },
        ShapeDef::Blade {
            height,
            length,
            thickness,
            companions,
            lean,
            heading,
            rock,
            patch,
            patch_share,
            cap,
        } => Kind::Blade {
            height,
            length,
            thickness,
            companions,
            lean,
            heading: heading.map_or((0.0, std::f32::consts::PI), |(a, b)| {
                (a.to_radians(), b.to_radians())
            }),
            rock: id(&rock)?,
            patch: id(&patch)?,
            patch_share,
            cap: cover(&cap)?,
        },
        ShapeDef::Trunk {
            length,
            radius,
            woods,
            moss,
            carpet,
            roots,
            mossy,
            segments,
        } => Kind::Trunk {
            length,
            radius,
            woods: woods
                .iter()
                .map(|(x, z)| Some((id(x)?, id(z)?)))
                .collect::<Option<Vec<_>>>()
                .filter(|w| !w.is_empty())?,
            moss: id(&moss)?,
            carpet: id(&carpet)?,
            roots: id(&roots)?,
            mossy,
            segments,
        },
        ShapeDef::Snag {
            height,
            girth,
            logs,
        } => Kind::Snag {
            height,
            girth,
            logs: logs
                .iter()
                .map(|(up, x, z)| Some((id(up)?, id(x)?, id(z)?)))
                .collect::<Option<Vec<_>>>()
                .filter(|l| !l.is_empty())?,
        },
        ShapeDef::Oasis {
            radius,
            rim,
            palms,
            water,
            shore,
            soil,
            bed,
            reed,
            tuft,
        } => Kind::Oasis {
            radius,
            // Une couronne plus étroite ne retiendrait pas l'eau.
            rim: rim.max(2.0),
            palms,
            water: id(&water)?,
            shore: id(&shore)?,
            soil: id(&soil)?,
            bed: id(&bed)?,
            reed: (id(&reed.0)?, id(&reed.1)?),
            tuft: id(&tuft)?,
        },
        ShapeDef::Arch {
            span,
            height,
            thickness,
            rock,
            patch,
            patch_share,
            cap,
        } => Kind::Arch {
            span,
            height,
            thickness,
            rock: id(&rock)?,
            patch: id(&patch)?,
            patch_share,
            cap: cover(&cap)?,
        },
    })
}

/// La demi-boîte au sol d'une forme allongée, de demi-longueur `along` et de demi-largeur `across`,
/// tournée de `angle`.
fn box_around(angle: f32, along: f32, across: f32) -> IVec2 {
    let (cos, sin) = (angle.cos().abs(), angle.sin().abs());
    IVec2::new(
        (cos * along + sin * across).ceil() as i32,
        (sin * along + cos * across).ceil() as i32,
    )
}

/// Les dimensions d'un site.
fn draw(kind: &Kind, rng: &mut Rng64) -> Body {
    let between = |rng: &mut Rng64, (low, high): (f32, f32)| low + (high - low) * rng.next_f32();
    match kind {
        Kind::Spire { height, radius, .. } => {
            // Les plus hautes sont aussi les plus larges.
            let size = rng.next_f32();
            Body::Spire {
                height: height.0 + ((height.1 - height.0) as f32 * size).round() as i32,
                radius: radius.0 + (radius.1 - radius.0) * (0.7 * size + 0.3 * rng.next_f32()),
            }
        }
        Kind::Boulder { radius, .. } => Body::Boulder {
            radius: between(rng, *radius),
        },
        Kind::Trunk {
            length,
            radius,
            woods,
            ..
        } => {
            let size = rng.next_f32();
            Body::Trunk {
                along_x: rng.below(2) == 0,
                length: length.0 + ((length.1 - length.0) as f32 * size).round() as i32,
                radius: radius.0 + (radius.1 - radius.0) * (0.6 * size + 0.4 * rng.next_f32()),
                wood: rng.below(woods.len() as u32) as usize,
            }
        }
        Kind::Snag {
            height,
            girth,
            logs,
        } => Body::Snag {
            height: rng.range(height.0, height.1),
            log: rng.below(logs.len() as u32) as usize,
            // Rien n'est tiré pour un tronc fin : les troncs morts d'avant ne changent pas.
            radius: if girth.1 > 0.0 {
                between(rng, *girth)
            } else {
                0.0
            },
        },
        Kind::Oasis { radius, .. } => Body::Oasis {
            radius: between(rng, *radius),
        },
        Kind::Blade {
            height,
            length,
            thickness,
            heading,
            ..
        } => {
            // Les plus hautes sont aussi les plus longues.
            let size = rng.next_f32();
            Body::Blade {
                height: height.0 + ((height.1 - height.0) as f32 * size).round() as i32,
                length: length.0 + (length.1 - length.0) * (0.6 * size + 0.4 * rng.next_f32()),
                thickness: between(rng, *thickness),
                angle: between(rng, *heading),
            }
        }
        Kind::Arch {
            span,
            height,
            thickness,
            ..
        } => {
            // Les plus larges sont aussi les plus hautes et les plus épaisses.
            let size = rng.next_f32();
            Body::Arch {
                half: span.0 + (span.1 - span.0) * (0.7 * size + 0.3 * rng.next_f32()),
                height: height.0 + ((height.1 - height.0) as f32 * size).round() as i32,
                thickness: thickness.0
                    + (thickness.1 - thickness.0) * (0.6 * size + 0.4 * rng.next_f32()),
                angle: rng.next_f32() * std::f32::consts::PI,
            }
        }
    }
}

impl TerrainGenerator {
    fn formations(&self) -> Option<&Formations> {
        self.v3.as_ref()?.formations()
    }

    /// Les formations dont le centre est dans la colonne de chunks (cx, cz), depuis le cache si
    /// possible.
    pub(super) fn formation_sites(&self, cx: i32, cz: i32) -> Arc<[Site]> {
        let Some(formations) = self.formations() else {
            return Arc::new([]);
        };
        let lock = || formations.cache.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(sites) = lock().get(&(cx, cz)) {
            return sites.clone();
        }
        let sites: Arc<[Site]> = self.compute_formation_sites(formations, cx, cz).into();
        let mut cache = lock();
        if cache.len() >= CACHE_LIMIT {
            cache.clear();
        }
        cache.insert((cx, cz), sites.clone());
        sites
    }

    fn compute_formation_sites(&self, formations: &Formations, cx: i32, cz: i32) -> Vec<Site> {
        let (x0, z0) = (cx * SIZE, cz * SIZE);
        let clearings = self.tree_clearings(cx, cz);
        let mut sites: Vec<Site> = Vec::new();
        for (index, formation) in formations.list.iter().enumerate() {
            let cell = formation.cell;
            for gz in z0.div_euclid(cell)..=(z0 + SIZE - 1).div_euclid(cell) {
                for gx in x0.div_euclid(cell)..=(x0 + SIZE - 1).div_euclid(cell) {
                    let mut rng = Rng64::new(hash3(self.seed, gx, 0, gz, formation.salt));
                    let margin = formation.kind.margin(cell);
                    let span = (cell - 2 * margin) as u32;
                    let x = gx * cell + margin + rng.below(span) as i32;
                    let z = gz * cell + margin + rng.below(span) as i32;
                    // La cellule appartient à la colonne qui contient son centre.
                    if x.div_euclid(SIZE) != cx || z.div_euclid(SIZE) != cz {
                        continue;
                    }
                    if rng.next_f32() >= formation.chance {
                        continue;
                    }
                    let seed = rng.next_u64();
                    let site = Site {
                        formation: index,
                        center: IVec2::new(x, z),
                        seed,
                        body: draw(&formation.kind, &mut rng),
                    };
                    let half = site.half(&formation.kind);
                    // Ni dans un village ni contre une tour.
                    if clearings.iter().any(|&(sx, sz, clear)| {
                        (x - sx).abs() <= clear + half.x && (z - sz).abs() <= clear + half.y
                    }) {
                        continue;
                    }
                    // Deux formations d'une même colonne ne se traversent pas.
                    if sites.iter().any(|s| {
                        let gap = half + s.half(&formations.list[s.formation].kind);
                        let d = (s.center - site.center).abs();
                        d.x < gap.x && d.y < gap.y
                    }) {
                        continue;
                    }
                    // Le biome d'abord : la hauteur coûte bien plus cher.
                    if !formation.biomes.contains(&self.biome_far_v3(x, z).0) {
                        continue;
                    }
                    let here = self.v3_surface_estimate(x, z);
                    if here < SEA_LEVEL {
                        continue;
                    }
                    if site.max_slope() > 0 {
                        let (low, high) = site
                            .ground_points(&formation.kind)
                            .iter()
                            .map(|p| self.column_far_v3(p.x, p.y).height)
                            .fold((here, here), |(low, high), h| (low.min(h), high.max(h)));
                        if high - low > site.max_slope() || low < SEA_LEVEL {
                            continue;
                        }
                    }
                    sites.push(site);
                }
            }
        }
        sites
    }

    /// Les emprises au sol (coin bas, coin haut, inclus) des formations qui touchent la colonne de
    /// chunks (cx, cz).
    pub(super) fn formation_footprints(&self, cx: i32, cz: i32) -> Vec<(IVec2, IVec2)> {
        let Some(formations) = self.formations() else {
            return Vec::new();
        };
        let low = IVec2::new(cx * SIZE, cz * SIZE);
        let high = low + IVec2::splat(SIZE - 1);
        let mut found = Vec::new();
        for z in cz - 1..=cz + 1 {
            for x in cx - 1..=cx + 1 {
                for site in self.formation_sites(x, z).iter() {
                    let half = site.half(&formations.list[site.formation].kind);
                    let (a, b) = (site.center - half, site.center + half);
                    if a.cmple(high).all() && b.cmpge(low).all() {
                        found.push((a, b));
                    }
                }
            }
        }
        found
    }

    /// Une formation occupe-t-elle la colonne (x, z) ?
    pub(super) fn formation_covers(&self, x: i32, z: i32) -> bool {
        let Some(formations) = self.formations() else {
            return false;
        };
        let at = IVec2::new(x, z);
        // Seules les colonnes de chunks à portée de (x, z).
        for cz in (z - REACH).div_euclid(SIZE)..=(z + REACH).div_euclid(SIZE) {
            for cx in (x - REACH).div_euclid(SIZE)..=(x + REACH).div_euclid(SIZE) {
                let covered = self.formation_sites(cx, cz).iter().any(|site| {
                    let half = site.half(&formations.list[site.formation].kind);
                    (at - site.center).abs().cmple(half).all()
                });
                if covered {
                    return true;
                }
            }
        }
        false
    }

    /// Les blocs d'un site, son pied posé sur le sol le plus bas sous lui.
    fn formation_blocks(
        &self,
        formations: &Formations,
        site: &Site,
        put: &mut impl FnMut(IVec3, BlockId, Layer),
    ) {
        let kind = &formations.list[site.formation].kind;
        let ground = site
            .ground_points(kind)
            .iter()
            .map(|p| self.column(p.x, p.y).height)
            .min()
            .unwrap_or(SEA_LEVEL);
        let base = IVec3::new(site.center.x, ground + 1, site.center.y);
        shapes::build(kind, site.body, base, site.seed, put);
        // Les palmiers d'une oasis : de vrais arbres, plantés sur sa couronne.
        if let (&Kind::Oasis { rim, palms, .. }, Body::Oasis { radius }, Some(blocks)) =
            (kind, site.body, &self.tree_blocks)
        {
            for (at, seed) in shapes::oasis_palms(base, radius, rim, palms, site.seed) {
                let mut rng = Rng64::new(seed);
                trees::grow(
                    TreeKind::Palm,
                    at,
                    &mut rng,
                    blocks,
                    &mut |p, block, part| {
                        let layer = match part {
                            Part::Log => Layer::Solid,
                            Part::Leaves | Part::Foot | Part::Root => Layer::Decor,
                        };
                        put(p, block, layer);
                    },
                );
            }
        }
    }

    /// Écrit dans ce chunk les formations des 9 colonnes autour.
    pub(super) fn place_formations(&self, chunk: &mut Chunk, chunk_pos: IVec3) {
        let Some(formations) = self.formations() else {
            return;
        };
        let origin = World::chunk_origin(chunk_pos);
        for cz in chunk_pos.z - 1..=chunk_pos.z + 1 {
            for cx in chunk_pos.x - 1..=chunk_pos.x + 1 {
                for site in self.formation_sites(cx, cz).iter() {
                    let half = IVec2::splat(REACH);
                    let (a, b) = (site.center - half, site.center + half);
                    if b.x < origin.x
                        || a.x >= origin.x + SIZE
                        || b.y < origin.z
                        || a.y >= origin.z + SIZE
                    {
                        continue;
                    }
                    // La hauteur du pied, sans quoi on ne sait pas si le chunk est touché.
                    let ground = self.column(site.center.x, site.center.y).height;
                    if ground + HEIGHT < origin.y || ground - 12 >= origin.y + SIZE {
                        continue;
                    }
                    self.formation_blocks(formations, site, &mut |p, block, layer| {
                        let local = p - origin;
                        if local.cmplt(IVec3::ZERO).any() || local.cmpge(IVec3::splat(SIZE)).any() {
                            return;
                        }
                        let (x, y, z) = (local.x as usize, local.y as usize, local.z as usize);
                        match layer {
                            Layer::Solid => chunk.set(x, y, z, block),
                            Layer::Air => chunk.set(x, y, z, BlockId::AIR),
                            Layer::Decor => {
                                if chunk.get(x, y, z).is_air() {
                                    chunk.set(x, y, z, block);
                                }
                            }
                        }
                    });
                }
            }
        }
    }

    /// Les formations de la colonne de chunks (cx, cz) vues de loin.
    pub(crate) fn formation_silhouettes(&self, cx: i32, cz: i32) -> Vec<Silhouette> {
        let Some(formations) = self.formations() else {
            return Vec::new();
        };
        let mut found = Vec::new();
        for site in self.formation_sites(cx, cz).iter() {
            let formation = &formations.list[site.formation];
            let (x, z) = (site.center.x as f32 + 0.5, site.center.y as f32 + 0.5);
            let ground = self.column_far_v3(site.center.x, site.center.y).height as f32 + 1.0;
            let color = formation.far;
            found.push(match (site.body, &formation.kind) {
                (Body::Spire { height, radius }, Kind::Spire { taper, .. }) => {
                    let height = height as f32;
                    // Une aiguille garde sa largeur, une flèche finit en pointe.
                    let body = height * taper;
                    Silhouette::Column {
                        x,
                        z,
                        ground,
                        half: radius * 0.75,
                        height: body,
                        tip: height - body,
                        color,
                    }
                }
                (Body::Boulder { radius }, _) => Silhouette::Block {
                    x,
                    z,
                    ground,
                    half_x: radius * 0.8,
                    half_z: radius * 0.8,
                    height: radius,
                    color,
                },
                (
                    Body::Trunk {
                        along_x,
                        length,
                        radius,
                        ..
                    },
                    _,
                ) => {
                    let (along, across) = (length as f32 / 2.0, radius * 0.85);
                    let (half_x, half_z) = if along_x {
                        (along, across)
                    } else {
                        (across, along)
                    };
                    Silhouette::Block {
                        x,
                        z,
                        ground,
                        half_x,
                        half_z,
                        height: radius * 1.6,
                        color,
                    }
                }
                // Une arche : une suite de blocs le long de sa courbe, du vide dessous.
                (
                    Body::Arch {
                        half,
                        height,
                        thickness,
                        angle,
                    },
                    _,
                ) => {
                    for (along, y, radius) in shapes::arch_curve(half, height, thickness, 7) {
                        let foot = y < thickness;
                        found.push(Silhouette::Block {
                            x: x + angle.cos() * along,
                            z: z + angle.sin() * along,
                            ground: if foot { ground } else { ground + y - radius },
                            half_x: radius,
                            half_z: radius,
                            height: if foot { y + radius } else { radius * 2.0 },
                            color,
                        });
                    }
                    continue;
                }
                (
                    Body::Blade {
                        height,
                        thickness,
                        angle,
                        ..
                    },
                    kind,
                ) => {
                    let height = height as f32;
                    // Penchée : posée à mi-hauteur de sa pente.
                    let lean = match kind {
                        Kind::Blade { lean, .. } => lean * height * 0.4,
                        _ => 0.0,
                    };
                    Silhouette::Column {
                        x: x - angle.sin() * lean,
                        z: z + angle.cos() * lean,
                        ground,
                        half: thickness + 0.8,
                        height: height * 0.65,
                        tip: height * 0.3,
                        color,
                    }
                }
                (Body::Snag { height, radius, .. }, _) if radius > 0.0 => Silhouette::Column {
                    x,
                    z,
                    ground,
                    half: radius,
                    height: height as f32 - 1.0,
                    tip: 0.0,
                    color,
                },
                // Les troncs morts sont trop fins pour se voir de loin.
                _ => continue,
            });
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::worldgen::generation::GenerationVersion;

    fn formations() -> (TerrainGenerator, usize) {
        let g = TerrainGenerator::new(42)
            .with_version(GenerationVersion::V5)
            .expect("la génération s'initialise");
        let n = g.formations().expect("la v5 a des formations").list.len();
        (g, n)
    }

    #[test]
    fn every_formation_of_the_file_is_used_and_older_versions_have_none() {
        let (_, n) = formations();
        let file: FormationFile = ron::from_str(include_str!(
            "../../../../../assets/core/worldgen/formations_v5.ron"
        ))
        .expect("fichier lisible");
        assert_eq!(n, file.formations.len(), "un bloc ou un biome inconnu");
        let v4 = TerrainGenerator::new(42)
            .with_version(GenerationVersion::V4)
            .expect("la génération s'initialise");
        assert!(v4.formations().is_none());
        assert!(!v4.formation_covers(0, 0));
    }

    /// La génération par chunk ne regarde que les 9 colonnes autour : aucune forme ne doit aller plus
    /// loin que sa portée, ni sortir de son emprise là où les arbres l'évitent.
    #[test]
    fn shapes_stay_within_their_reach_and_height() {
        let (g, _) = formations();
        let list = &g.formations().expect("des formations").list;
        let base = IVec3::new(0, 100, 0);
        for (index, formation) in list.iter().enumerate() {
            for seed in 0..300_u64 {
                let mut rng = Rng64::new(seed * 7 + 1);
                let site = Site {
                    formation: index,
                    center: IVec2::ZERO,
                    seed: rng.next_u64(),
                    body: draw(&formation.kind, &mut rng),
                };
                let half = site.half(&formation.kind);
                assert!(half.max_element() <= REACH, "{index} : emprise {half}");
                let mut count = 0;
                shapes::build(
                    &formation.kind,
                    site.body,
                    base,
                    site.seed,
                    &mut |p, _, _| {
                        count += 1;
                        let d = p - base;
                        assert!(
                            d.x.abs() <= REACH && d.z.abs() <= REACH,
                            "{index}, graine {seed} : {d} hors de portée"
                        );
                        assert!(
                            (-12..HEIGHT).contains(&d.y),
                            "{index}, graine {seed} : hauteur {d}"
                        );
                    },
                );
                assert!(count > 0, "{index} : forme vide");
            }
        }
    }
}
