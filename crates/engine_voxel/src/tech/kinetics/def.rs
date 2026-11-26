//! La description d'un bloc de rotation (`kinetic:` dans `blocks.ron`) et les liaisons que
//! chacune de ses variantes offre à ses voisins.

use glam::{IVec3, Vec3};
use serde::Deserialize;

use crate::registry::{BlockDef, StateKind};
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
    /// L'axe du bloc : 0 = X, 1 = Y, 2 = Z.
    pub axis: usize,
}

impl Ports {
    /// Un conduit sans description (`core:shaft`) : il relie ses six faces, sans changer la vitesse.
    pub const ALL_SIDES: Ports = Ports {
        shafts: [1; 6],
        teeth: None,
        axis: 1,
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
            axis,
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

fn main_axis(v: Vec3) -> usize {
    let a = v.abs();
    if a.x > a.y.max(a.z) {
        0
    } else if a.y > a.z {
        1
    } else {
        2
    }
}

fn face_toward(v: Vec3) -> Face {
    let axis = main_axis(v);
    Face::ALL[2 * axis + usize::from(v[axis] < 0.0)]
}
