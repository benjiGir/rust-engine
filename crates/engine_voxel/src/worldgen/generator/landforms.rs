//! Les **reliefs propres à un biome** (v5, lots L1 et L2 de `docs/plan-biomes-3.md`) : les mesas, les
//! gorges, les dunes, les hauts plateaux, les tourbières, les mangroves et les côtes à falaises. Leur dessin est dans
//! `assets/core/worldgen/landforms_v5.ron`.
//!
//! La densité du relief lit deux champs en (x, z) (voir `terrain_v5.ron`) :
//!
//! - la **hauteur** ajoutée au sol, en blocs : l'écart entre la forme du biome et le relief ordinaire,
//!   pondéré par la présence du biome ;
//! - le **calme** (de 0 à 1) : à quel point les dentelures et le bruit 3D s'effacent, pour des
//!   plateaux nets.
//!
//! La **présence** d'un biome vaut 1 au large et 0 hors de ses cases : elle s'efface vers les bords de
//! ses cases climatiques (voir [`BiomeTable::presence`]) et vers les régions voisines qui tirent un
//! autre biome. Deux reliefs ne font donc jamais de mur entre eux.

use std::collections::BTreeMap;
use std::sync::Arc;

use anyhow::{Context as _, Result};
use serde::Deserialize;

use super::regions::Regions;
use super::v3_rules::{BiomeTable, Climate6, smooth};
use crate::worldgen::biome::{BiomeId, BiomeRegistry};
use crate::worldgen::density_graph::Field;
use crate::worldgen::density_graph::noise::{NoiseDef, NormalNoise};

/// La largeur du fondu d'un relief vers une région qui tire un autre biome, en blocs.
const REGION_FADE: f64 = 96.0;
/// La plus grande hauteur qu'un relief ajoute ou retire.
const REACH: f64 = 256.0;

/// Une marche de mesa : au-delà du seuil `at` du bruit, le sol monte de `rise` blocs.
#[derive(Debug, Clone, Copy, Deserialize)]
struct Step {
    at: f64,
    rise: f64,
}

/// Le dessin d'un relief. Les noms de bruits sont ceux du fichier.
#[derive(Debug, Clone, Deserialize)]
enum Shape {
    /// Des plateaux à paliers : un fond à `floor` (qui garde la part `keep` du relief), puis des
    /// marches à falaises là où le bruit passe leurs seuils, et des buttes isolées. Près des rivières
    /// (pv sous `river`), le relief ordinaire revient.
    Mesa {
        floor: f64,
        keep: f64,
        noise: String,
        steps: Vec<Step>,
        butte_noise: String,
        butte: Step,
        /// La demi-largeur d'une falaise, en valeur de bruit.
        edge: f64,
        river: (f64, f64),
    },
    /// Des gorges : le terrain monte jusqu'au plateau (`top`) dès qu'on quitte le fond des vallées
    /// (`walls` : des parois (pv bas, pv haut, part de la montée)), et des gorges sèches le recoupent
    /// là où `side_noise` passe près de zéro.
    Gorge {
        top: f64,
        walls: Vec<(f64, f64, f64)>,
        wobble_noise: String,
        wobble: f64,
        side_noise: String,
        /// La demi-largeur du fond puis du haut d'une gorge sèche, en valeur de bruit.
        side_width: (f64, f64),
        /// La part de la hauteur qu'une gorge sèche enlève.
        side_depth: f64,
    },
    /// Des dunes parallèles : une crête tous les `wavelength` blocs en travers de la direction `angle`
    /// (en degrés), un versant long au vent et un versant court sous le vent.
    Dunes {
        floor: f64,
        keep: f64,
        angle: f64,
        wavelength: f64,
        /// La place de la crête dans la longueur d'onde (0,5 : symétrique).
        crest: f64,
        height: f64,
        warp_noise: String,
        warp: f64,
        size_noise: String,
        river: (f64, f64),
    },
    /// Un sol plat à `level` : les tourbières et le désert de sel. Les mares sont creusées par le
    /// générateur (voir `bogs.rs`).
    Bog {
        level: f64,
        #[serde(default)]
        pools: Pools,
        river: (f64, f64),
    },
    /// Une côte noyée (la mangrove) : un sol au ras de l’eau (`level`), un peu bosselé, et un réseau
    /// de chenaux là où `channel_noise` passe près de zéro.
    Marsh {
        level: f64,
        channel_noise: String,
        /// La demi-largeur du fond puis des bords d’un chenal, en valeur de bruit.
        width: (f64, f64),
        depth: f64,
        bump_noise: String,
        bump: f64,
        river: (f64, f64),
    },
    /// Une côte à falaises : là où la continentalité passe `line` (décalée par `wobble_noise`, pour
    /// un trait de côte festonné), le sol monte d'un coup jusqu'à un plateau à `top`. La mer devant
    /// ne bouge pas.
    Coast {
        top: f64,
        line: f64,
        /// La demi-largeur de la falaise, en continentalité.
        edge: f64,
        wobble_noise: String,
        wobble: f64,
        /// Les bras de mer qui entaillent le plateau (les calanques).
        inlets: Option<Inlets>,
        /// Le sol découpé en colonnes à six pans (les orgues de basalte).
        #[serde(default)]
        columns: Option<Columns>,
        river: (f64, f64),
    },
}

/// Des colonnes à six pans de `radius` blocs, dont les sommets s'écartent du sol d'au plus `relief`
/// blocs. Elles sont taillées par le générateur (voir `basalt.rs`).
#[derive(Debug, Clone, Copy, Deserialize)]
pub(super) struct Columns {
    pub radius: f64,
    pub relief: f64,
}

/// Les mares d'un sol plat : des taches d'environ `size` blocs là où leur bruit passe `wet`, deux
/// fois plus profondes au-delà de `deep`.
#[derive(Debug, Clone, Copy, Deserialize)]
pub(super) struct Pools {
    pub size: i32,
    pub wet: f32,
    pub deep: f32,
}

impl Default for Pools {
    /// Les mares des tourbières.
    fn default() -> Self {
        Self {
            size: 11,
            wet: 0.58,
            deep: 0.7,
        }
    }
}

/// Des bras de mer étroits : là où le bruit `noise` passe près de zéro, le sol descend à `floor`.
#[derive(Debug, Clone, Deserialize)]
struct Inlets {
    noise: String,
    /// La demi-largeur du fond puis du haut, en valeur de bruit.
    width: (f64, f64),
    floor: f64,
}

impl Shape {
    fn noises(&self) -> Vec<&str> {
        match self {
            Self::Mesa {
                noise, butte_noise, ..
            } => vec![noise, butte_noise],
            Self::Gorge {
                wobble_noise,
                side_noise,
                ..
            } => vec![wobble_noise, side_noise],
            Self::Dunes {
                warp_noise,
                size_noise,
                ..
            } => vec![warp_noise, size_noise],
            Self::Bog { .. } => Vec::new(),
            Self::Marsh {
                channel_noise,
                bump_noise,
                ..
            } => vec![channel_noise, bump_noise],
            Self::Coast {
                wobble_noise,
                inlets,
                ..
            } => std::iter::once(wobble_noise.as_str())
                .chain(inlets.iter().map(|i| i.noise.as_str()))
                .collect(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
struct FormDef {
    biome: String,
    /// À quel point les dentelures et le bruit 3D s'effacent (de 0 à 1).
    calm: f64,
    shape: Shape,
}

#[derive(Debug, Clone, Deserialize)]
struct LandformFile {
    noises: BTreeMap<String, NoiseDef>,
    forms: Vec<FormDef>,
}

#[derive(Debug)]
struct Form {
    biome: BiomeId,
    calm: f64,
    shape: Shape,
    /// Les bruits de la forme, dans l'ordre de [`Shape::noises`].
    noises: Vec<NormalNoise>,
}

/// Les reliefs d'un monde.
#[derive(Debug)]
pub(super) struct Landforms {
    forms: Vec<Form>,
    table: Arc<BiomeTable>,
    regions: Regions,
    /// Les biomes que les formes ignorent dans le calcul de présence : elles traitent les rivières
    /// elles-mêmes.
    rivers: Vec<BiomeId>,
}

impl Landforms {
    pub(super) fn parse(
        text: &str,
        seed: u32,
        biomes: &BiomeRegistry,
        table: Arc<BiomeTable>,
    ) -> Result<Self> {
        let file: LandformFile = ron::from_str(text).context("landforms_v5.ron illisible")?;
        let mut forms = Vec::new();
        for def in file.forms {
            let Some(biome) = biomes.id(&def.biome) else {
                log::warn!("reliefs : biome « {} » inconnu, ignoré", def.biome);
                continue;
            };
            let noise = |name: &str| {
                let noise_def = file
                    .noises
                    .get(name)
                    .with_context(|| format!("reliefs : bruit « {name} » inconnu"))?;
                Ok::<_, anyhow::Error>(NormalNoise::new(
                    u64::from(seed),
                    &format!("landform/{name}"),
                    noise_def,
                ))
            };
            let noises = def
                .shape
                .noises()
                .into_iter()
                .map(noise)
                .collect::<Result<_>>()?;
            forms.push(Form {
                biome,
                calm: def.calm.clamp(0.0, 1.0),
                shape: def.shape,
                noises,
            });
        }
        Ok(Self {
            forms,
            table,
            regions: Regions::new(seed),
            rivers: biomes.id("core:river").into_iter().collect(),
        })
    }

    /// La hauteur ajoutée et le calme en (x, z). `inputs` : température, humidité, continentalité,
    /// érosion, pics et vallées, variété, puis le décalage du relief.
    fn evaluate(&self, x: i32, z: i32, inputs: &[f64]) -> (f64, f64) {
        let &[
            temperature,
            humidity,
            continentalness,
            erosion,
            pv,
            variety,
            offset,
        ] = inputs
        else {
            return (0.0, 0.0);
        };
        let climate = Climate6 {
            temperature,
            humidity,
            continentalness,
            erosion,
            pv,
            variety,
        };
        // Le sol sans le bruit 3D ni les dentelures.
        let base = 64.0 + 128.0 * offset;
        let (mut height, mut calm) = (0.0, 0.0f64);
        for form in &self.forms {
            if !self.table.may_hold(climate, form.biome) {
                continue;
            }
            let weight = self.weight(form, climate, x, z);
            if weight <= 0.0 {
                continue;
            }
            height += weight * (form.target(x, z, base, climate) - base);
            calm = calm.max(weight * form.calm);
        }
        (height.clamp(-REACH, REACH), calm)
    }

    /// Le poids d'une forme en (x, z) : la présence de son biome, effacée près des rivières pour les
    /// formes qui ne les traitent pas elles-mêmes.
    fn weight(&self, form: &Form, climate: Climate6, x: i32, z: i32) -> f64 {
        let river = match form.shape {
            Shape::Mesa { river, .. }
            | Shape::Dunes { river, .. }
            | Shape::Bog { river, .. }
            | Shape::Marsh { river, .. }
            | Shape::Coast { river, .. } => ramp(climate.pv, river),
            Shape::Gorge { .. } => 1.0,
        };
        if river <= 0.0 {
            return 0.0;
        }
        let presence = self.presence(climate, form.biome, x, z);
        match form.shape {
            // Une falaise à demi effacée n'est qu'une pente : elle garde sa hauteur presque jusqu'au
            // bord de ses cases.
            Shape::Coast { .. } => river * ramp(presence, (0.0, 0.4)),
            _ => river * presence,
        }
    }

    /// La côte en colonnes : son biome et ses colonnes (`None` : aucune).
    pub(super) fn columns(&self) -> Option<(BiomeId, Columns)> {
        self.forms.iter().find_map(|form| match form.shape {
            Shape::Coast {
                columns: Some(columns),
                ..
            } => Some((form.biome, columns)),
            _ => None,
        })
    }

    /// Les sols plats à mares : leur biome, la hauteur de leur sol et leurs mares.
    pub(super) fn bogs(&self) -> impl Iterator<Item = (BiomeId, i32, Pools)> + '_ {
        self.forms.iter().filter_map(|form| match form.shape {
            Shape::Bog { level, pools, .. } => Some((form.biome, level as i32, pools)),
            _ => None,
        })
    }

    /// Le cœur d'un sol plat : là où la forme de ce biome s'applique entièrement.
    pub(super) fn bog_core(&self, biome: BiomeId, climate: Climate6, x: i32, z: i32) -> bool {
        self.forms.iter().any(|form| {
            form.biome == biome
                && matches!(form.shape, Shape::Bog { .. })
                && self.table.may_hold(climate, form.biome)
                && self.weight(form, climate, x, z) >= 0.98
        })
    }

    /// La présence du biome en (x, z), régions comprises.
    fn presence(&self, climate: Climate6, biome: BiomeId, x: i32, z: i32) -> f64 {
        let (home, others) = self.regions.around(x, z);
        let in_region = |region| {
            self.table.presence(climate, biome, &self.rivers, |salt| {
                self.regions.roll(region, salt)
            })
        };
        let mut presence = in_region(home);
        for (region, distance) in others {
            if presence <= 0.0 {
                break;
            }
            if distance < REGION_FADE {
                // Sur la frontière, la plus faible des deux ; le fondu s'efface en s'éloignant.
                let there = in_region(region);
                let near = smooth(distance / REGION_FADE);
                presence = presence.min(there + (1.0 - there) * near);
            }
        }
        presence
    }
}

/// De 0 à `from` jusqu'à 1 à `to`, en douceur.
fn ramp(v: f64, (from, to): (f64, f64)) -> f64 {
    smooth((v - from) / (to - from))
}

impl Form {
    /// La hauteur que la forme veut au sol en (x, z), là où le relief ordinaire serait à `base`.
    fn target(&self, x: i32, z: i32, base: f64, climate: Climate6) -> f64 {
        let pv = climate.pv;
        let (x, z) = (f64::from(x), f64::from(z));
        let at = |i: usize| self.noises[i].sample(x, 0.0, z);
        match &self.shape {
            Shape::Mesa {
                floor,
                keep,
                steps,
                butte,
                edge,
                ..
            } => {
                let cliff =
                    |n: f64, step: &Step| step.rise * ramp(n, (step.at - edge, step.at + edge));
                let n = at(0);
                let plateaus: f64 = steps.iter().map(|step| cliff(n, step)).sum();
                floor + (base - floor).max(0.0) * keep + plateaus + cliff(at(1), butte)
            }
            Shape::Gorge {
                top,
                walls,
                wobble,
                side_width,
                side_depth,
                ..
            } => {
                let pv = pv + wobble * at(0);
                let climb: f64 = walls
                    .iter()
                    .map(|&(low, high, share)| share * ramp(pv, (low, high)))
                    .sum();
                let cut = 1.0 - ramp(at(1).abs(), *side_width);
                base + (top.max(base) - base) * climb.min(1.0) * (1.0 - side_depth * cut)
            }
            Shape::Dunes {
                floor,
                keep,
                angle,
                wavelength,
                crest,
                height,
                warp,
                ..
            } => {
                let (sin, cos) = angle.to_radians().sin_cos();
                let bend = warp * at(0);
                let across = x * cos + z * sin + bend;
                let t = (across / wavelength).rem_euclid(1.0);
                // Le long versant au vent se redresse vers la crête, le versant sous le vent tombe.
                let dune = if t < *crest {
                    (t / crest).powf(1.5)
                } else {
                    ((1.0 - t) / (1.0 - crest)).powf(1.2)
                };
                let size = (0.8 + at(1)).clamp(0.55, 1.0);
                floor + (base - floor).max(0.0) * keep + height * size * dune
            }
            Shape::Bog { level, .. } => *level,
            Shape::Marsh {
                level,
                width,
                depth,
                bump,
                ..
            } => {
                let channel = 1.0 - ramp(at(0).abs(), *width);
                level + bump * at(1) - depth * channel
            }
            Shape::Coast {
                top,
                line,
                edge,
                wobble,
                inlets,
                ..
            } => {
                let bend = at(0);
                let line = line + wobble * bend;
                let wall = ramp(climate.continentalness, (line - edge, line + edge));
                // Le plateau ondule un peu ; un relief ordinaire plus haut le reste.
                let plateau = base.max(top + 3.0 * bend);
                let mut ground = base + (plateau - base) * wall;
                if let Some(inlets) = inlets {
                    let cut = 1.0 - ramp(at(1).abs(), inlets.width);
                    ground += (inlets.floor - ground).min(0.0) * cut;
                }
                ground
            }
        }
    }
}

/// La hauteur des reliefs, vue du graphe de densité.
#[derive(Debug)]
pub(super) struct LandformHeight(pub(super) Arc<Landforms>);

impl Field for LandformHeight {
    fn value(&self, x: i32, z: i32, inputs: &[f64]) -> f64 {
        self.0.evaluate(x, z, inputs).0
    }

    fn bounds(&self) -> (f64, f64) {
        (-REACH, REACH)
    }
}

/// Le calme des reliefs, vu du graphe de densité.
#[derive(Debug)]
pub(super) struct LandformCalm(pub(super) Arc<Landforms>);

impl Field for LandformCalm {
    fn value(&self, x: i32, z: i32, inputs: &[f64]) -> f64 {
        self.0.evaluate(x, z, inputs).1
    }

    fn bounds(&self) -> (f64, f64) {
        (0.0, 1.0)
    }
}
