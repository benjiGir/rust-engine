//! Les **reliefs propres à un biome** (v5, lots L1 et L2 de `docs/plan-biomes-3.md`) : les mesas, les
//! gorges, les dunes, les hauts plateaux et les tourbières. Leur dessin est dans `assets/core/worldgen/landforms_v5.ron`.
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
    /// Une tourbière : un sol plat à `level`. Les mares sont creusées par le générateur (voir
    /// `bogs.rs`).
    Bog { level: f64, river: (f64, f64) },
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
            height += weight * (form.target(x, z, base, pv) - base);
            calm = calm.max(weight * form.calm);
        }
        (height.clamp(-REACH, REACH), calm)
    }

    /// Le poids d'une forme en (x, z) : la présence de son biome, effacée près des rivières pour les
    /// formes qui ne les traitent pas elles-mêmes.
    fn weight(&self, form: &Form, climate: Climate6, x: i32, z: i32) -> f64 {
        let river = match form.shape {
            Shape::Mesa { river, .. } | Shape::Dunes { river, .. } | Shape::Bog { river, .. } => {
                ramp(climate.pv, river)
            }
            Shape::Gorge { .. } => 1.0,
        };
        if river <= 0.0 {
            return 0.0;
        }
        river * self.presence(climate, form.biome, x, z)
    }

    /// La tourbière : son biome et la hauteur de son sol (`None` : aucune).
    pub(super) fn bog(&self) -> Option<(BiomeId, i32)> {
        self.forms.iter().find_map(|form| match form.shape {
            Shape::Bog { level, .. } => Some((form.biome, level as i32)),
            _ => None,
        })
    }

    /// Le cœur d'une tourbière : là où sa forme s'applique entièrement.
    pub(super) fn bog_core(&self, climate: Climate6, x: i32, z: i32) -> bool {
        self.forms.iter().any(|form| {
            matches!(form.shape, Shape::Bog { .. })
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
    fn target(&self, x: i32, z: i32, base: f64, pv: f64) -> f64 {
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
