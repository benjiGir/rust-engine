//! La **bande tendue** d'une courroie (`belt: (band: true)`) : au lieu de ses boîtes, le jeu dessine
//! un tapis sans support, un brin qui porte et un brin qui revient. Là où la courroie s'arrête, la
//! bande s'enroule sur une poulie ; les segments voisins se prolongent sans couture, pentes
//! comprises. La forme d'un segment dépend donc de ses voisins : c'est sa **variante**.
//!
//! Les calculs se font de profil, avec `p` (de 0 à l'arrière à 1 à l'avant) et la hauteur dans la
//! case ; la forme est ensuite tournée dans le sens de la courroie.

use std::f32::consts::{FRAC_PI_8, PI};

use glam::{IVec3, Vec2, Vec3};

use super::def::{Ports, Spin, face_toward, main_axis, normal};
use super::shape::{Group, SpinShape, SpinVertex, oriented, push_box};
use crate::NetworkKind;
use crate::block::BlockId;
use crate::registry::{BlockDef, BlockRegistry};
use crate::tech::belt::{BeltPath, BeltSlope};
use crate::tech::capabilities::Face;
use crate::tech::funnel::FUNNEL;

/// Les bits d'une variante : la bande s'arrête à l'arrière, à l'avant.
const REAR_END: u8 = 1;
const FRONT_END: u8 = 2;
/// Un arbre arrive sur le côté +X, sur le côté -X (dans le repère du modèle).
const SHAFT_POS: u8 = 4;
const SHAFT_NEG: u8 = 8;

/// La demi-hauteur de la bande autour de son axe, dehors et dedans : le dessus du brin porteur est
/// aux 13/16 d'un segment à plat, là où reposent les piles.
const OUTER: f32 = 5.0 / 16.0;
const INNER: f32 = 3.0 / 16.0;
/// Les deux bords de la bande, en travers.
const EDGES: [f32; 2] = [1.0 / 16.0, 15.0 / 16.0];
/// Les deux flancs d'une poulie, un peu en retrait des bords.
const FLANKS: [f32; 2] = [1.25 / 16.0, 14.75 / 16.0];
/// Les facettes d'un demi-tour de la bande.
const WRAP_STEPS: u32 = 6;

fn path(def: &BlockDef) -> Option<BeltPath> {
    def.belt
        .as_ref()
        .zip(def.flow)
        .map(|(belt, forward)| BeltPath {
            forward,
            slope: belt.slope,
        })
}

fn stretched(def: &BlockDef) -> bool {
    def.belt.as_ref().is_some_and(|belt| belt.band)
}

/// Le nombre de variantes d'un type de bloc qui tourne : 1, sauf pour une courroie tendue.
pub fn spin_variants(def: &BlockDef) -> u8 {
    match def.belt.as_ref().filter(|belt| belt.band) {
        Some(belt) if belt.slope == BeltSlope::Flat => 16,
        // Une pente n'a pas d'arbre visible : son axe passerait au-dessus de la bande.
        Some(_) => 4,
        None => 1,
    }
}

/// La variante du segment posé en `at`, d'après ses voisins.
pub(crate) fn band_variant(
    blocks: &BlockRegistry,
    def: &BlockDef,
    at: IVec3,
    get: impl Fn(IVec3) -> BlockId,
) -> u8 {
    let Some(own) = path(def).filter(|_| stretched(def)) else {
        return 0;
    };
    let block = |pos: IVec3| blocks.def(get(pos));
    let funnel = |pos: IVec3| block(pos).behavior.as_deref() == Some(FUNNEL);
    // Les cases au bout d'un côté : à la même hauteur, une au-dessus, une au-dessous.
    let beside = |toward: IVec3| (-1..=1).map(move |y| at + toward + IVec3::Y * y);
    // La bande continue en arrière si un segment droit lui donne ses piles (ou une trémie).
    let fed = beside(-own.forward).any(|from| {
        path(block(from)).is_some_and(|p| p.forward == own.forward && p.feeds(from, own, at))
    }) || funnel(at - own.forward + IVec3::Y * (own.slope.height(0.0) as i32));
    // Et en avant si elle donne les siennes, même par le côté.
    let feeds = beside(own.forward).any(|to| path(block(to)).is_some_and(|p| own.feeds(at, p, to)))
        || funnel(own.mouth(at));
    let mut variant = 0;
    if !fed {
        variant |= REAR_END;
    }
    if !feeds {
        variant |= FRONT_END;
    }
    if own.slope == BeltSlope::Flat {
        for (face, bit) in [(Face::PosX, SHAFT_POS), (Face::NegX, SHAFT_NEG)] {
            let side = oriented(def, normal(face).as_vec3()).round().as_ivec3();
            if has_shaft(block(at + side), -side) {
                variant |= bit;
            }
        }
    }
    variant
}

/// Ce bloc a-t-il un bout d'arbre du côté `toward` ?
fn has_shaft(def: &BlockDef, toward: IVec3) -> bool {
    match &def.kinetic {
        Some(kinetic) => {
            Ports::of(kinetic, def).shafts[face_toward(toward.as_vec3()) as usize] != 0
        }
        None => {
            def.conduit
                .or_else(|| def.behavior.as_deref().and_then(NetworkKind::of_behavior))
                == Some(NetworkKind::Kinetic)
        }
    }
}

/// Le profil d'un segment.
#[derive(Debug, Clone, Copy)]
struct Profile {
    slope: BeltSlope,
    /// La normale du brin porteur et le sens de la bande, de profil (`x` : p, `y` : hauteur).
    up: Vec2,
    along: Vec2,
    /// Les rayons de la bande sur une poulie, dehors et dedans.
    radius: [f32; 2],
    /// Par bout (arrière puis avant) : l'axe de sa poulie, s'il y en a une.
    pulleys: [Option<Vec2>; 2],
}

impl Profile {
    fn new(slope: BeltSlope, variant: u8) -> Self {
        let rise = slope.height(1.0) - slope.height(0.0);
        let cos = 1.0 / (1.0 + rise * rise).sqrt();
        let along = Vec2::new(cos, rise * cos);
        let mut profile = Self {
            slope,
            up: along.perp(),
            along,
            radius: [OUTER * cos, INNER * cos],
            pulleys: [None; 2],
        };
        let ends = [variant & REAR_END != 0, variant & FRONT_END != 0];
        // À plat, une poulie seule est au milieu, dans l'axe des arbres de côté. Sinon la bande
        // s'enroule au ras du bout de la case.
        let centred = slope == BeltSlope::Flat && ends[0] != ends[1];
        let inset = profile.radius[0];
        for (end, p) in [inset, 1.0 - inset].into_iter().enumerate() {
            if ends[end] {
                let p = if centred { 0.5 } else { p };
                profile.pulleys[end] = Some(Vec2::new(p, profile.axis(p)));
            }
        }
        profile
    }

    /// La hauteur de l'axe de la bande à cette progression.
    fn axis(&self, p: f32) -> f32 {
        0.5 + self.slope.height(p)
    }

    /// Un point du demi-tour d'une poulie : `angle` va de 0 (brin porteur) à π (brin de retour).
    fn rim(&self, end: usize, pivot: Vec2, radius: f32, angle: f32) -> Vec2 {
        let out = if end == 0 { -self.along } else { self.along };
        pivot + (self.up * angle.cos() + out * angle.sin()) * radius
    }

    /// Les points dehors et dedans où un brin (`side` : +1 porteur, -1 retour) atteint un bout.
    fn tip(&self, end: usize, side: f32) -> [Vec2; 2] {
        match self.pulleys[end] {
            Some(pivot) => {
                let angle = if side > 0.0 { 0.0 } else { PI };
                self.radius.map(|r| self.rim(end, pivot, r, angle))
            }
            None => {
                let p = end as f32;
                [OUTER, INNER].map(|half| Vec2::new(p, self.axis(p) + side * half))
            }
        }
    }
}

/// Un point du modèle, relatif au centre de la case, depuis sa place en travers et de profil.
fn model(x: f32, at: Vec2) -> Vec3 {
    Vec3::new(x - 0.5, at.y - 0.5, 0.5 - at.x)
}

/// Une direction de profil dans le repère du modèle.
fn model_normal(v: Vec2) -> Vec3 {
    Vec3::new(0.0, v.y, -v.x)
}

struct Builder<'a> {
    shape: SpinShape,
    def: &'a BlockDef,
}

/// Une face : ses quatre coins (point du modèle et coordonnées de texture), sa normale.
type Corners = [(Vec3, Vec2); 4];

impl Builder<'_> {
    /// Ajoute une face, tournée vers `facing`. `rolling` : l'axe d'une poulie (dans le repère du
    /// modèle) ; sans lui, la face est un morceau de la bande, dont la texture défile.
    fn face(&mut self, mut corners: Corners, facing: Vec3, texture: u32, rolling: Option<Vec3>) {
        let [a, b, c, d] = corners.map(|corner| corner.0);
        if ((b - a).cross(c - a) + (c - a).cross(d - a)).dot(facing) < 0.0 {
            corners.swap(1, 3);
        }
        let (axis, factor, pivot) = rolling.map_or((1, 0, Vec3::ZERO), |pivot| {
            let turn = oriented(self.def, Vec3::NEG_X);
            let axis = main_axis(turn);
            (
                axis as u8,
                turn[axis].signum() as i8,
                oriented(self.def, pivot),
            )
        });
        let start = self.shape.vertices.len() as u32;
        for (position, uv) in corners {
            self.shape.vertices.push(SpinVertex {
                position: oriented(self.def, position),
                normal: oriented(self.def, facing).normalize(),
                uv_position: Vec3::new(uv.x, 0.0, uv.y),
                uv_normal: Vec3::Y,
                texture,
                axis,
                factor,
                pivot,
                rolling: rolling.is_some(),
            });
        }
        self.shape
            .indices
            .extend([0, 1, 2, 0, 2, 3].map(|i| start + i));
    }

    /// Un tronçon de bande entre deux coupes (points dehors et dedans), avec l'abscisse de texture
    /// de chacune. `facing` : la normale de sa face extérieure.
    fn ribbon(&mut self, cuts: [[Vec2; 2]; 2], lengths: [f32; 2], facing: Vec2) {
        let [flat, edge] = [1, 0].map(|axis| self.def.face_texture(axis, true));
        let [from, to] = cuts;
        let [w0, w1] = lengths;
        for (layer, sign) in [(0, 1.0), (1, -1.0)] {
            let corner = |x: f32, cut: [Vec2; 2], w: f32| (model(x, cut[layer]), Vec2::new(x, w));
            let face = [
                corner(EDGES[0], from, w0),
                corner(EDGES[1], from, w0),
                corner(EDGES[1], to, w1),
                corner(EDGES[0], to, w1),
            ];
            self.face(face, model_normal(facing) * sign, flat, None);
        }
        // Les deux tranches : l'épaisseur se lit sur les deux premiers pixels de la texture.
        for (x, facing) in [(EDGES[0], Vec3::NEG_X), (EDGES[1], Vec3::X)] {
            let corner = |at: Vec2, depth: f32, w: f32| (model(x, at), Vec2::new(depth, w));
            let face = [
                corner(from[0], 0.0, w0),
                corner(to[0], 0.0, w1),
                corner(to[1], 2.0 / 16.0, w1),
                corner(from[1], 2.0 / 16.0, w0),
            ];
            self.face(face, facing, edge, None);
        }
    }

    /// La poulie d'axe `pivot` : un tambour à huit pans.
    fn drum(&mut self, pivot: Vec2, radius: f32) {
        let texture = self.def.face_texture(0, true);
        let axis = Some(model(0.5, pivot));
        let rim: [Vec2; 8] = std::array::from_fn(|i| {
            pivot + Vec2::from_angle(FRAC_PI_8 * (2 * i + 1) as f32) * radius
        });
        for (x, facing) in [(FLANKS[0], Vec3::NEG_X), (FLANKS[1], Vec3::X)] {
            // Le disque est dessiné au milieu de la texture.
            let corner = |i: usize| (model(x, rim[i]), rim[i] - pivot + Vec2::splat(0.5));
            for quad in [[0, 1, 2, 3], [0, 3, 4, 7], [4, 5, 6, 7]] {
                self.face(quad.map(corner), facing, texture, axis);
            }
        }
        for i in 0..8 {
            let j = (i + 1) % 8;
            let corner =
                |x: f32, k: usize, v: f32| (model(x, rim[k]), Vec2::new(0.375 + x * 0.25, v));
            let face = [
                corner(FLANKS[0], i, 0.375),
                corner(FLANKS[1], i, 0.375),
                corner(FLANKS[1], j, 0.5),
                corner(FLANKS[0], j, 0.5),
            ];
            let outward = (rim[i] + rim[j]) / 2.0 - pivot;
            self.face(face, model_normal(outward), texture, axis);
        }
    }
}

/// La forme d'une courroie tendue dans cette variante.
pub(crate) fn band_shape(def: &BlockDef, variant: u8) -> SpinShape {
    let slope = def.belt.as_ref().map_or(BeltSlope::Flat, |belt| belt.slope);
    let profile = Profile::new(slope, variant);
    let mut builder = Builder {
        shape: SpinShape::default(),
        def,
    };
    // La texture avance avec la bande : son abscisse recule dans le sens de la marche.
    for (side, length) in [(1.0, (|p| 1.0 - p) as fn(f32) -> f32), (-1.0, |p| p)] {
        let cuts = [profile.tip(0, side), profile.tip(1, side)];
        let lengths = cuts.map(|cut| length(cut[0].x));
        builder.ribbon(cuts, lengths, profile.up * side);
    }
    for end in 0..2 {
        let Some(pivot) = profile.pulleys[end] else {
            // La coupe d'un bout ouvert, visible quand le voisin n'est pas dans le prolongement.
            let texture = def.face_texture(0, true);
            let facing = model_normal(Vec2::new(end as f32 * 2.0 - 1.0, 0.0));
            for side in [1.0, -1.0] {
                let [outer, inner] = profile.tip(end, side);
                let face = [
                    (model(EDGES[0], outer), Vec2::new(0.0, EDGES[0])),
                    (model(EDGES[1], outer), Vec2::new(0.0, EDGES[1])),
                    (model(EDGES[1], inner), Vec2::new(2.0 / 16.0, EDGES[1])),
                    (model(EDGES[0], inner), Vec2::new(2.0 / 16.0, EDGES[0])),
                ];
                builder.face(face, facing, texture, None);
            }
            continue;
        };
        let top = 1.0 - profile.tip(end, 1.0)[0].x;
        // En avant, la bande descend et son abscisse recule ; en arrière, c'est l'inverse.
        let direction = if end == 0 { 1.0 } else { -1.0 };
        let middle = (profile.radius[0] + profile.radius[1]) / 2.0;
        for step in 0..WRAP_STEPS {
            let angles = [step, step + 1].map(|i| PI * i as f32 / WRAP_STEPS as f32);
            let cuts = angles.map(|a| profile.radius.map(|r| profile.rim(end, pivot, r, a)));
            let lengths = angles.map(|a| top + direction * a * middle);
            let half = (angles[0] + angles[1]) / 2.0;
            let facing = profile.rim(end, pivot, 1.0, half) - pivot;
            builder.ribbon(cuts, lengths, facing);
        }
        builder.drum(pivot, profile.radius[1]);
    }
    if slope == BeltSlope::Flat {
        shafts(&mut builder, def, variant);
    }
    builder.shape
}

/// Les bouts d'arbre : des deux côtés d'une poulie, et là où un arbre arrive sur le côté.
fn shafts(builder: &mut Builder<'_>, def: &BlockDef, variant: u8) {
    let Some(kinetic) = def.kinetic.as_deref() else {
        return;
    };
    let ports = Ports::of(kinetic, def);
    let ends = variant & (REAR_END | FRONT_END) != 0;
    for (face, bit) in [(Face::PosX, SHAFT_POS), (Face::NegX, SHAFT_NEG)] {
        let side = normal(face).as_vec3();
        let toward = oriented(def, side);
        let factor = ports.shafts[face_toward(toward) as usize];
        if factor == 0 || !(ends || variant & bit != 0) {
            continue;
        }
        // L'axe se compte toujours autour de +X, comme le groupe d'un `spin:`.
        let spin = Spin {
            face: Face::PosX,
            around: None,
            pivot: None,
            reverse: false,
            boxes: Vec::new(),
            extra: Vec::new(),
            hide: Vec::new(),
            face_radius: 0.0,
        };
        let group = Group {
            spin: &spin,
            axis: main_axis(toward),
            factor,
        };
        let (a, b) = (
            side * 0.5 + Vec3::new(0.0, -2.0, -2.0) / 16.0,
            side * (7.0 / 16.0) + Vec3::new(0.0, 2.0, 2.0) / 16.0,
        );
        let (a, b) = (oriented(def, a), oriented(def, b));
        push_box(&mut builder.shape, def, &group, a.min(b), a.max(b), 0.0);
    }
}

#[cfg(test)]
mod tests;
