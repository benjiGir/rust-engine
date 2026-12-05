//! La description d'un bloc de rotation (`kinetic:` dans `blocks.ron`) et les liaisons que
//! chacune de ses variantes offre à ses voisins.

use glam::{IVec3, Vec3};
use serde::Deserialize;

use crate::registry::{BlockDef, StateKind};
use crate::tech::belt::BeltPath;
use crate::tech::capabilities::Face;

/// Ce qu'un bloc dit de sa place dans une transmission.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct KineticDef {
    /// Par où le mouvement passe.
    #[serde(default)]
    pub links: Vec<Link>,
    /// Ce qu'une source fournit **par tr/min** de sa propre vitesse (0 : ce n'est pas une source).
    #[serde(default)]
    pub capacity: f32,
    /// Ce qu'une machine demande **par tr/min** reçu (0 : elle ne coûte rien).
    #[serde(default)]
    pub impact: f32,
    /// Ce qui tourne à l'écran (voir [`super::shape`]). Vide : le bloc reste fixe.
    #[serde(default)]
    pub spin: Vec<Spin>,
    /// Pièces en translation : tête de presse, outil de pose ou piston entraîné.
    #[serde(default)]
    pub stroke: Vec<Stroke>,
    /// Un régulateur d'allure : par sa face de sortie, il entraîne un réseau à part à la
    /// vitesse choisie.
    #[serde(default)]
    pub regulator: Option<RegulatorDef>,
    /// Un frein serré : tout réseau qui le contient est arrêté.
    #[serde(default)]
    pub brake: bool,
    /// Une goupille de rupture : le bloc qu'elle devient (`mon_mod:cassee`) quand son réseau
    /// reste en surcharge.
    #[serde(default)]
    pub fuse: Option<String>,
}

/// La sortie d'un régulateur d'allure.
#[derive(Debug, Clone, Copy, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct RegulatorDef {
    /// La face de sortie, dans le repère du modèle ; elle ne fait pas partie des `links`.
    pub out: Face,
    /// La vitesse (tr/min) d'un régulateur qui n'a pas été réglé.
    #[serde(default = "regulator_speed")]
    pub speed: f32,
}

fn regulator_speed() -> f32 {
    16.0
}

/// Un groupe qui tourne autour de l'axe d'une face, à la vitesse du bout d'arbre de cette face.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Spin {
    /// Dans le repère du modèle (variante de base).
    pub face: Face,
    /// L'axe visuel, s'il diffère de la prise de force.
    #[serde(default)]
    pub around: Option<Face>,
    /// Le point de l'axe dans le modèle, en seizièmes de bloc (le centre par défaut).
    #[serde(default)]
    pub pivot: Option<(f32, f32, f32)>,
    /// La pièce tourne en sens inverse de la prise de force.
    #[serde(default)]
    pub reverse: bool,
    /// Les numéros des boîtes du bloc qui tournent (0 : la première). Absent : toutes.
    #[serde(default)]
    pub boxes: Vec<usize>,
    /// Des boîtes dessinées seulement en tournant, qui peuvent déborder de la case.
    #[serde(default)]
    pub extra: Vec<SpinBox>,
    /// Des boîtes du bloc que l'on ne voit pas en tournant : `extra` les remplace (les dents
    /// d'une roue ne sont régulières qu'en mouvement).
    #[serde(default)]
    pub hide: Vec<usize>,
    /// Rayon de projection de la texture sur le disque, en pixels du modèle.
    /// À zéro, chaque pièce garde ses coordonnées de texture habituelles.
    #[serde(default)]
    pub face_radius: f32,
}

/// Une course en seizièmes de bloc, dans le repère du modèle.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Stroke {
    pub boxes: Vec<usize>,
    pub offset: (f32, f32, f32),
    /// Ce vérin s'allonge, son extrémité opposée restant ancrée au bâti.
    #[serde(default)]
    pub stretch: Option<usize>,
    /// Le socle et l'enclume disparaissent au-dessus d'un support de travail.
    #[serde(default)]
    pub carrier_hide: Vec<usize>,
    /// Faux : avancement réel de recette. Vrai : mouvement alternatif de l'arbre.
    #[serde(default)]
    pub cycle: bool,
    #[serde(default)]
    pub phase: f32,
    /// Une main ne tend ses doigts que lorsqu'elle tient un objet.
    #[serde(default)]
    pub loaded: bool,
}

impl Spin {
    /// Les numéros des boîtes qui tournent, parmi les `count` boîtes du bloc.
    pub(super) fn turning(&self, count: usize) -> impl Iterator<Item = usize> + '_ {
        let all = if self.boxes.is_empty() { count } else { 0 };
        (0..all)
            .filter(|i| !self.hide.contains(i))
            .chain(self.boxes.iter().copied())
    }
}

/// Une boîte en plus d'un groupe tournant, en seizièmes de bloc, de -16 à 32.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpinBox {
    pub from: (f32, f32, f32),
    pub to: (f32, f32, f32),
    /// Le nombre d'exemplaires répartis autour de l'axe (les dents d'une roue).
    #[serde(default = "once")]
    pub repeat: u32,
    /// L'angle du premier exemplaire, en degrés.
    #[serde(default)]
    pub turn: f32,
}

fn once() -> u32 {
    1
}

/// Au plus ce nombre d'exemplaires d'une boîte (une sécurité).
const MAX_REPEAT: u32 = 64;

impl KineticDef {
    /// Ce qui est impossible dans la description d'un bloc de `boxes` boîtes.
    pub fn check(&self, boxes: usize) -> Result<(), String> {
        if !(self.capacity >= 0.0 && self.impact >= 0.0) {
            return Err("`capacity` et `impact` ne sont pas négatifs".into());
        }
        if let Some(regulator) = self.regulator {
            if self.capacity > 0.0 || self.impact > 0.0 {
                return Err("`regulator` : ni `capacity` ni `impact`".into());
            }
            if !(regulator.speed > 0.0 && regulator.speed <= super::MAX_SPEED) {
                return Err(format!(
                    "`regulator` : `speed` va de plus de 0 à {}",
                    super::MAX_SPEED
                ));
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for spin in &self.spin {
            if !(0.0..=24.0).contains(&spin.face_radius) {
                return Err("`spin.face_radius` va de 0 à 24".into());
            }
            if spin
                .pivot
                .is_some_and(|(x, y, z)| [x, y, z].iter().any(|v| !(0.0..=16.0).contains(v)))
            {
                return Err("`spin.pivot` va de 0 à 16".into());
            }
            for i in spin.turning(boxes).chain(spin.hide.iter().copied()) {
                if i >= boxes.min(64) {
                    return Err(format!("`spin` : la boîte {i} n'existe pas"));
                }
                if !seen.insert(i) {
                    return Err(format!("`spin` : la boîte {i} tourne deux fois"));
                }
            }
            for extra in &spin.extra {
                let (a, b) = (extra.from, extra.to);
                let inside = [a.0, a.1, a.2, b.0, b.1, b.2]
                    .iter()
                    .all(|v| (-16.0..=32.0).contains(v));
                if !inside || a.0 >= b.0 || a.1 >= b.1 || a.2 >= b.2 {
                    return Err(
                        "`spin` : une boîte en plus va de `from` à `to`, de -16 à 32".into(),
                    );
                }
                if !(1..=MAX_REPEAT).contains(&extra.repeat) {
                    return Err(format!("`spin` : `repeat` va de 1 à {MAX_REPEAT}"));
                }
            }
        }
        for stroke in &self.stroke {
            let offset = [stroke.offset.0, stroke.offset.1, stroke.offset.2];
            if stroke.boxes.is_empty()
                || !offset.iter().all(|v| v.is_finite() && v.abs() <= 32.0)
                || offset.iter().filter(|v| **v != 0.0).count() != 1
                || !stroke.phase.is_finite()
            {
                return Err(
                    "`stroke` : boîtes et déplacement fini sur un seul axe, de -32 à 32".into(),
                );
            }
            if stroke.stretch.is_some_and(|i| !stroke.boxes.contains(&i)) {
                return Err("`stroke.stretch` doit désigner une pièce de la course".into());
            }
            for &i in stroke.boxes.iter().chain(&stroke.carrier_hide) {
                if i >= boxes.min(64) || !seen.insert(i) {
                    return Err(format!("`stroke` : boîte {i} absente ou déjà animée"));
                }
            }
        }
        Ok(())
    }
}

/// Une façon de transmettre. Les faces sont écrites dans le repère du modèle (variante de base).
#[derive(Debug, Clone, PartialEq, Deserialize)]
pub enum Link {
    /// Un arbre traversant, aux deux bouts de l'axe du bloc.
    ShaftEnds,
    /// Un arbre dont le bout du côté négatif tourne à l'envers de l'autre.
    ReversedEnds,
    /// Un bout d'arbre sur ces faces seulement.
    ShaftOn(Vec<Face>),
    /// Un renvoi d'angle : un bout d'arbre sur les quatre faces autour de l'axe.
    Gearbox,
    /// Les dents d'une petite roue, dans le plan perpendiculaire à l'axe.
    SmallTeeth,
    /// Les dents d'une grande roue : elle engrène en diagonale avec une petite.
    LargeTeeth,
}

/// La taille d'une roue dentée.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Teeth {
    Small,
    Large,
}

/// Les liaisons d'une variante précise, dans le repère de la grille.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Ports {
    /// Par face (ordre de [`Face::ALL`]) : 0 sans arbre, sinon +1 ou -1, la vitesse du bout
    /// d'arbre, comptée autour de l'axe positif de la face, pour une unité de vitesse du bloc.
    pub shafts: [i8; 6],
    pub teeth: Option<Teeth>,
    /// Le trajet d'une courroie : elle se relie aussi aux segments qui la suivent ou la précèdent.
    pub(super) belt: Option<BeltPath>,
    /// L'axe du bloc : 0 = X, 1 = Y, 2 = Z.
    pub axis: usize,
    /// La face de sortie d'un régulateur d'allure : le réseau voisin ne se mêle pas au sien.
    pub(super) output: Option<Face>,
}

impl Ports {
    /// Un conduit sans description (`core:shaft`) : il relie ses six faces, sans changer la vitesse.
    pub const ALL_SIDES: Ports = Ports {
        shafts: [1; 6],
        teeth: None,
        belt: None,
        axis: 1,
        output: None,
    };

    pub fn of(def: &KineticDef, block: &BlockDef) -> Self {
        let oriented = |model: Vec3| {
            block
                .states
                .iter()
                .zip(&block.state_values)
                .fold(model, |v, (state, &value)| state.apply(value, v))
        };
        let axis = block
            .states
            .iter()
            .zip(&block.state_values)
            .find_map(|(state, _)| match state {
                StateKind::Axis => Some(oriented(Vec3::Y)),
                StateKind::Facing4 | StateKind::Facing6 => Some(oriented(Vec3::NEG_Z)),
                _ => None,
            })
            .map_or(1, main_axis);
        let mut ports = Ports {
            shafts: [0; 6],
            teeth: None,
            belt: block
                .belt
                .as_ref()
                .zip(block.flow)
                .map(|(belt, forward)| BeltPath {
                    forward,
                    slope: belt.slope,
                }),
            axis,
            output: None,
        };
        for link in &def.links {
            match link {
                Link::ShaftEnds => {
                    ports.shafts[2 * axis] = 1;
                    ports.shafts[2 * axis + 1] = 1;
                }
                Link::ReversedEnds => {
                    ports.shafts[2 * axis] = 1;
                    ports.shafts[2 * axis + 1] = -1;
                }
                Link::ShaftOn(faces) => {
                    for &face in faces {
                        let v = oriented(normal(face).as_vec3());
                        ports.shafts[face_toward(v) as usize] = 1;
                    }
                }
                // Vues de dehors, toutes les sorties tournent pareil : la sortie opposée à
                // l'entrée est donc inversée.
                Link::Gearbox => {
                    for face in Face::ALL {
                        if face as usize / 2 != axis {
                            ports.shafts[face as usize] = if (face as usize).is_multiple_of(2) {
                                1
                            } else {
                                -1
                            };
                        }
                    }
                }
                Link::SmallTeeth => ports.teeth = Some(Teeth::Small),
                Link::LargeTeeth => ports.teeth = Some(Teeth::Large),
            }
        }
        if let Some(regulator) = def.regulator {
            let face = face_toward(oriented(normal(regulator.out).as_vec3()));
            ports.shafts[face as usize] = 0;
            ports.output = Some(face);
        }
        ports
    }
}

/// La direction d'une face.
pub fn normal(face: Face) -> IVec3 {
    match face {
        Face::PosX => IVec3::X,
        Face::NegX => IVec3::NEG_X,
        Face::PosY => IVec3::Y,
        Face::NegY => IVec3::NEG_Y,
        Face::PosZ => IVec3::Z,
        Face::NegZ => IVec3::NEG_Z,
    }
}

pub(super) fn main_axis(v: Vec3) -> usize {
    let a = v.abs();
    if a.x > a.y.max(a.z) {
        0
    } else if a.y > a.z {
        1
    } else {
        2
    }
}

pub(super) fn face_toward(v: Vec3) -> Face {
    let axis = main_axis(v);
    Face::ALL[2 * axis + usize::from(v[axis] < 0.0)]
}
