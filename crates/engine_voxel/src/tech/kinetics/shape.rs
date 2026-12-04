//! La forme des pièces qui tournent à l'écran. Le maillage d'un chunk laisse de côté les boîtes
//! décrites par `spin:` et note seulement **où** est chaque pièce ([`Spinner`]) ; le jeu dessine
//! ensuite leur forme ([`SpinShape`], une par type de bloc) en autant d'exemplaires qu'il faut, et
//! la carte graphique la fait tourner à la vitesse de son réseau.

use glam::{IVec3, Vec3};

use super::band_shape::band_shape;
use super::def::{Ports, Spin, Teeth, face_toward, main_axis, normal};
use crate::block::BlockId;
use crate::registry::BlockDef;
use crate::tech::capabilities::Face;

/// Une pièce tournante posée dans le monde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Spinner {
    pub cell: IVec3,
    pub block: BlockId,
    /// La lumière du ciel et des blocs autour d'elle, de 0 à 15.
    pub light: [u8; 2],
    /// La forme à dessiner, d'après ses voisins (0 sauf pour une courroie tendue).
    pub variant: u8,
}

/// Un sommet d'une pièce tournante, au repos, dans le repère de la grille.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpinVertex {
    /// Relative au centre de la case.
    pub position: Vec3,
    pub normal: Vec3,
    /// D'où viennent les coordonnées de texture (en blocs depuis le coin de la case) et leur face :
    /// la texture tourne avec la pièce.
    pub uv_position: Vec3,
    pub uv_normal: Vec3,
    /// La couche de la texture (0 : aucune).
    pub texture: u32,
    /// L'axe de rotation : 0 = X, 1 = Y, 2 = Z.
    pub axis: u8,
    /// La vitesse de ce groupe pour une unité de vitesse du bloc : +1 ou -1. 0 pour le tapis.
    pub factor: i8,
    /// Le point de l'axe, relatif au centre de la case (nul pour un arbre).
    pub pivot: Vec3,
    /// Une poulie : elle tourne avec la bande qui avance, quel que soit le sens de l'arbre.
    pub rolling: bool,
}

/// Ce qu'un type de bloc dessine en tournant : quatre sommets et six indices par face.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct SpinShape {
    pub vertices: Vec<SpinVertex>,
    pub indices: Vec<u32>,
}

/// Un groupe qui tourne, dans le repère de la grille.
pub(super) struct Group<'a> {
    pub spin: &'a Spin,
    pub axis: usize,
    pub factor: i8,
}

/// Les groupes qui tournent vraiment pour cette variante (un bout d'arbre coupé ne tourne pas).
fn groups(def: &BlockDef) -> Vec<Group<'_>> {
    let Some(kinetic) = def.kinetic.as_deref().filter(|k| !k.spin.is_empty()) else {
        return Vec::new();
    };
    let ports = Ports::of(kinetic, def);
    kinetic
        .spin
        .iter()
        .filter_map(|spin| {
            let toward = oriented(def, normal(spin.face).as_vec3());
            let factor = ports.shafts[face_toward(toward) as usize];
            let axis = oriented(def, normal(spin.around.unwrap_or(spin.face)).as_vec3());
            (factor != 0).then_some(Group {
                spin,
                axis: main_axis(axis),
                factor: if spin.reverse { -factor } else { factor },
            })
        })
        .collect()
}

/// Un point ou une direction du repère du modèle (centré sur le bloc), dans celui de la variante.
pub(super) fn oriented(def: &BlockDef, model: Vec3) -> Vec3 {
    def.states
        .iter()
        .zip(&def.state_values)
        .fold(model, |v, (state, &value)| state.apply(value, v))
}

/// Les boîtes du bloc que le maillage du chunk doit laisser de côté : un bit par boîte (au-delà de
/// 64 boîtes, elles restent fixes).
pub(crate) fn spinning_boxes(def: &BlockDef) -> u64 {
    // Une courroie tendue est entièrement dessinée par le jeu : ses boîtes ne servent qu'aux
    // collisions, à l'icône et aux structures mobiles.
    if def.belt.as_ref().is_some_and(|belt| belt.band) {
        return u64::MAX;
    }
    let rotating = groups(def).iter().fold(0, |mask, group| {
        group
            .spin
            .turning(def.boxes.len())
            .chain(group.spin.hide.iter().copied())
            .filter(|&i| i < 64)
            .fold(mask, |mask, i| mask | 1 << i)
    });
    def.kinetic.as_ref().map_or(rotating, |kinetic| {
        kinetic.stroke.iter().fold(rotating, |mask, stroke| {
            stroke
                .boxes
                .iter()
                .chain(&stroke.carrier_hide)
                .fold(mask, |mask, &i| mask | (1u64 << i))
        })
    })
}

/// La forme tournante de ce type de bloc, `None` s'il ne tourne pas. `variant` compte pour une
/// courroie tendue (voir [`super::band_shape`]).
pub fn spin_shape(def: &BlockDef, variant: u8) -> Option<SpinShape> {
    if def.belt.as_ref().is_some_and(|belt| belt.band) {
        return Some(band_shape(def, variant));
    }
    let groups = groups(def);
    let mut shape = SpinShape::default();
    for group in groups {
        for i in group.spin.turning(def.boxes.len()) {
            if let Some(b) = def.boxes.get(i) {
                let half = Vec3::splat(0.5);
                push_box(&mut shape, def, &group, b.min - half, b.max - half, 0.0);
            }
        }
        for extra in &group.spin.extra {
            let corner = |(x, y, z): (f32, f32, f32)| {
                oriented(def, Vec3::new(x, y, z) / 16.0 - Vec3::splat(0.5))
            };
            let (a, b) = (corner(extra.from), corner(extra.to));
            let step = std::f32::consts::TAU / extra.repeat.max(1) as f32;
            for n in 0..extra.repeat.max(1) {
                let angle = extra.turn.to_radians() + step * n as f32;
                push_box(&mut shape, def, &group, a.min(b), a.max(b), angle);
            }
        }
    }
    if let Some(belt) = &def.belt {
        // Les UV suivent la longueur du tapis dans le repère du modèle, même en pente.
        let across = oriented(def, Vec3::X);
        let along = oriented(def, Vec3::Z);
        let half = Vec3::splat(0.5);
        for &i in &belt.surface {
            let b = def.boxes[i];
            let a = Vec3::new(b.min.x, b.max.y, b.min.z);
            let d = Vec3::new(b.max.x, b.max.y, b.max.z);
            let start = shape.vertices.len() as u32;
            shape.vertices.extend(
                [a, Vec3::new(a.x, a.y, d.z), d, Vec3::new(d.x, d.y, a.z)].map(|corner| {
                    SpinVertex {
                        position: corner - half,
                        normal: Vec3::Y,
                        uv_position: Vec3::new(
                            (corner - half).dot(across) + 0.5,
                            0.,
                            (corner - half).dot(along) + 0.5,
                        ),
                        uv_normal: Vec3::Y,
                        texture: def.face_texture(1, true),
                        axis: 1,
                        factor: 0,
                        pivot: Vec3::ZERO,
                        rolling: false,
                    }
                }),
            );
            shape.indices.extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
        }
    }
    (!shape.indices.is_empty()).then_some(shape)
}

/// Les six faces d'une boîte (coins relatifs au centre du bloc), tournées de `angle` autour de
/// l'axe du groupe.
pub(super) fn push_box(
    shape: &mut SpinShape,
    def: &BlockDef,
    group: &Group<'_>,
    min: Vec3,
    max: Vec3,
    angle: f32,
) {
    let turn = glam::Quat::from_axis_angle(Vec3::AXES[group.axis], angle);
    let pivot = group.spin.pivot.map_or(Vec3::ZERO, |(x, y, z)| {
        oriented(def, Vec3::new(x, y, z) / 16.0 - Vec3::splat(0.5))
    });
    let projection_axes = Vec3::AXES.map(|v| oriented(def, v));
    let to_model = |v: Vec3| Vec3::from_array(projection_axes.map(|axis| v.dot(axis)));
    for face in Face::ALL {
        let n = normal(face);
        let axis = face as usize / 2;
        let positive = n[axis] > 0;
        // Les deux axes de la face, dans l'ordre qui la tourne vers l'extérieur.
        let u = Vec3::AXES[(axis + 1) % 3];
        let v = Vec3::AXES[(axis + 2) % 3];
        let mut origin = min;
        if positive {
            origin[axis] = max[axis];
        }
        let du = u * (max - min).dot(u);
        let dv = v * (max - min).dot(v);
        let corners = if positive {
            [origin, origin + du, origin + du + dv, origin + dv]
        } else {
            [origin, origin + dv, origin + du + dv, origin + du]
        };
        let start = shape.vertices.len() as u32;
        let projected = group.spin.face_radius > 0.0;
        let uv_normal = if projected {
            to_model(n.as_vec3())
        } else {
            n.as_vec3()
        };
        let uv_axis = main_axis(uv_normal);
        shape.vertices.extend(corners.map(|corner| {
            let position = pivot + turn * (corner - pivot);
            let uv = if projected && axis == group.axis {
                to_model(position) * (8.0 / group.spin.face_radius)
            } else if projected {
                to_model(corner)
            } else {
                corner
            };
            SpinVertex {
                position,
                normal: turn * n.as_vec3(),
                uv_position: uv + Vec3::splat(0.5),
                uv_normal,
                texture: def.face_texture(uv_axis, uv_normal[uv_axis] > 0.0),
                axis: group.axis as u8,
                factor: group.factor,
                pivot,
                rolling: false,
            }
        }));
        shape.indices.extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
    }
}

/// Le décalage (en radians) qui fait s'emboîter les dents de deux roues voisines : une case sur
/// deux est avancée d'une demi-dent. Les petites roues ont 8 dents, les grandes 16.
pub fn tooth_offset(def: &BlockDef, cell: IVec3) -> f32 {
    let Some(ports) = def.kinetic.as_deref().map(|k| Ports::of(k, def)) else {
        return 0.0;
    };
    let Some(teeth) = ports.teeth else {
        return 0.0;
    };
    let across = cell[(ports.axis + 1) % 3] + cell[(ports.axis + 2) % 3];
    let odd = across.rem_euclid(2) == 1;
    match (teeth, odd) {
        (Teeth::Small, false) => 0.0,
        (Teeth::Small, true) => std::f32::consts::PI / 8.0,
        (Teeth::Large, false) => std::f32::consts::PI / 16.0,
        (Teeth::Large, true) => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use std::f32::consts::{PI, TAU};

    use super::*;
    use crate::mesh::Neighbourhood;
    use crate::{BlockRegistry, World};

    const PARTS: &str = r#"[
        (id: "test:gear", name: "Roue", color: (1,1,1), states: [Axis],
            boxes: [(from: (6,0,6), to: (10,16,10)), (from: (0,6,0), to: (3,10,3))],
            kinetic: (links: [ShaftEnds, SmallTeeth], spin: [(face: PosY, hide: [1],
                extra: [(from: (13,6,7), to: (17,10,9), repeat: 8)])])),
        (id: "test:large", name: "Grande roue", color: (1,1,1), states: [Axis],
            boxes: [(from: (6,0,6), to: (10,16,10))],
            kinetic: (links: [ShaftEnds, LargeTeeth])),
        (id: "test:reverser", name: "Inverseur", color: (1,1,1), states: [Axis],
            boxes: [(from: (6,0,6), to: (10,8,10)), (from: (6,8,6), to: (10,16,10))],
            kinetic: (links: [ReversedEnds], spin: [(face: NegY, boxes: [0]), (face: PosY, boxes: [1])])),
        (id: "test:open", name: "Coupé", color: (1,1,1), states: [Axis],
            boxes: [(from: (6,0,6), to: (10,16,10))],
            kinetic: (links: [], spin: [(face: PosY)])),
        (id: "test:slope", name: "Montée", color: (1,1,1), states: [Facing4],
            boxes: [(from: (1,0,8), to: (15,5,16)), (from: (1,4,0), to: (15,13,8))],
            kinetic: (links: [ShaftOn([PosX, NegX])], impact: 0.25),
            behavior: "core:belt", belt: (slope: Up, surface: [0, 1])),
    ]"#;

    fn registry() -> BlockRegistry {
        let mut registry = (*BlockRegistry::builtin()).clone();
        registry.add_source("test", PARTS, "test").unwrap();
        registry
    }

    fn def<'a>(registry: &'a BlockRegistry, key: &str) -> &'a BlockDef {
        registry.def(registry.id(key).expect(key))
    }

    #[test]
    fn a_shape_turns_with_its_block_and_hides_what_it_replaces() {
        let registry = registry();
        // L'arbre et huit dents, six faces de quatre sommets chacun.
        let upright = spin_shape(def(&registry, "test:gear"), 0).unwrap();
        assert_eq!(upright.vertices.len(), 9 * 6 * 4);
        assert_eq!(upright.indices.len(), 9 * 6 * 6);
        assert!(
            upright
                .vertices
                .iter()
                .all(|v| v.axis == 1 && v.factor == 1)
        );
        assert_eq!(spinning_boxes(def(&registry, "test:gear")), 0b11);
        let lying = spin_shape(def(&registry, "test:gear[axis=x]"), 0).unwrap();
        assert!(lying.vertices.iter().all(|v| v.axis == 0));
        // L'arbre couché va d'un bout à l'autre de X.
        let reach = lying.vertices[..24]
            .iter()
            .fold(0.0f32, |m, v| m.max(v.position.x));
        assert_eq!(reach, 0.5);
        // La dernière dent fait presque un tour : elle reste dans le plan de la roue.
        assert!(lying.vertices.iter().all(|v| v.position.x.abs() <= 0.5));
    }

    #[test]
    fn a_reversed_end_turns_backwards_and_a_cut_shaft_does_not_turn() {
        let registry = registry();
        for key in ["test:reverser", "test:reverser[axis=z]"] {
            let shape = spin_shape(def(&registry, key), 0).unwrap();
            let factors: Vec<i8> = shape.vertices.chunks(24).map(|b| b[0].factor).collect();
            assert_eq!(factors, [-1, 1], "{key}");
        }
        assert!(spin_shape(def(&registry, "test:open"), 0).is_none());
        assert_eq!(spinning_boxes(def(&registry, "test:open")), 0);
    }

    #[test]
    fn belt_uvs_follow_the_direction_across_both_steps() {
        let registry = registry();
        for key in [
            "test:slope",
            "test:slope[facing=east]",
            "test:slope[facing=south]",
            "test:slope[facing=west]",
        ] {
            let def = def(&registry, key);
            let shape = spin_shape(def, 0).unwrap();
            assert_eq!(shape.vertices.len(), 8);
            let forward = def.flow.unwrap().as_vec3();
            for v in shape.vertices {
                assert_eq!(v.factor, 0);
                assert_eq!(v.uv_position.z, 0.5 - v.position.dot(forward));
            }
        }
    }

    /// Au point de contact, une dent d'une roue fait toujours face à un creux de l'autre.
    #[test]
    fn the_teeth_of_neighbouring_gears_interlock() {
        let registry = registry();
        let (small, large) = (def(&registry, "test:gear"), def(&registry, "test:large"));
        // La place d'une dent, en part de pas (0 : une dent pile sur la direction `toward`).
        let phase =
            |angle: f32, toward: f32, teeth: f32| ((angle - toward) * teeth / TAU).rem_euclid(1.0);
        let gap = |a: f32, b: f32| (a - b).rem_euclid(1.0);
        for cell in [IVec3::ZERO, IVec3::new(1, 5, 0), IVec3::new(-3, 2, -4)] {
            for turned in [0.0, 0.3, 2.5] {
                // Deux petites côte à côte, en sens contraires.
                let a = turned + tooth_offset(small, cell);
                let b = -turned + tooth_offset(small, cell + IVec3::X);
                let sum = phase(a, 0.0, 8.0) + phase(b, PI, 8.0);
                assert!((gap(sum, 0.5) - 0.0).abs() < 1e-3 || (gap(sum, 0.5) - 1.0).abs() < 1e-3);
                // Une grande et une petite en diagonale, deux fois plus vite à l'envers.
                let a = turned + tooth_offset(large, cell);
                let b = -2.0 * turned + tooth_offset(small, cell + IVec3::new(1, 0, 1));
                let sum = phase(a, PI / 4.0, 16.0) * 1.0 + phase(b, 5.0 * PI / 4.0, 8.0);
                assert!(gap(sum, 0.5) < 1e-3 || gap(sum, 0.5) > 1.0 - 1e-3, "{sum}");
            }
        }
    }

    #[test]
    fn the_chunk_mesh_leaves_spinning_pieces_to_the_game_only_when_asked() {
        let mut world = World::new();
        world.set_registry(std::sync::Arc::new(registry()));
        let gear = world.registry().id("test:gear").unwrap();
        let cell = IVec3::new(4, 4, 4);
        world.set_block(cell, gear);
        let mesh = |spinning| {
            let hood = Neighbourhood::from_world(&world, IVec3::ZERO)
                .unwrap()
                .with_spinning(spinning);
            crate::Mesher::Binary.mesh(&hood)
        };
        let (fixed, animated) = (mesh(false), mesh(true));
        assert_eq!(fixed.quad_count(), 12);
        assert!(fixed.spinners.is_empty());
        assert_eq!(animated.quad_count(), 0);
        assert_eq!(animated.spinners.len(), 1);
        assert_eq!(animated.spinners[0].cell, cell);
    }
}
