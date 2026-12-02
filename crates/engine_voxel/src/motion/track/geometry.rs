//! Le tracé d'une voie : à plat, des droites et des arcs de cercle ; en hauteur, une rampe qui
//! commence et finit à l'horizontale. La longueur parcourue donne directement le point et le sens,
//! ce dont le dessin se sert, et les bogies ensuite.

use glam::{Vec2, Vec3};

use super::{Gauge, TRACK_MAX_GRADE, TRACK_MAX_LENGTH, TRACK_MIN_RADIUS};

/// En deçà, une longueur est nulle.
const EPSILON: f32 = 1e-3;

/// Un morceau du tracé, à plat dans le plan (x, z).
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Piece {
    Line {
        from: Vec2,
        direction: Vec2,
        length: f32,
    },
    Arc {
        center: Vec2,
        radius: f32,
        /// L'angle du point de départ vu du centre.
        start: f32,
        /// L'angle parcouru, signé.
        sweep: f32,
    },
}

impl Piece {
    pub fn length(&self) -> f32 {
        match *self {
            Self::Line { length, .. } => length,
            Self::Arc { radius, sweep, .. } => radius * sweep.abs(),
        }
    }

    /// Le point et le sens à `s` blocs du début du morceau.
    fn at(&self, s: f32) -> (Vec2, Vec2) {
        match *self {
            Self::Line {
                from, direction, ..
            } => (from + direction * s, direction),
            Self::Arc {
                center,
                radius,
                start,
                sweep,
            } => {
                let angle = start + sweep.signum() * s / radius;
                let out = Vec2::new(angle.cos(), angle.sin());
                (center + out * radius, out.perp() * sweep.signum())
            }
        }
    }
}

/// Un tracé complet.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackPath {
    pub pieces: Vec<Piece>,
    pub from_y: f32,
    pub to_y: f32,
}

impl TrackPath {
    /// La longueur à plat.
    pub fn length(&self) -> f32 {
        self.pieces.iter().map(Piece::length).sum()
    }

    /// Le plus petit rayon des courbes (`None` : tout droit).
    pub fn radius(&self) -> Option<f32> {
        self.pieces
            .iter()
            .filter_map(|p| match p {
                Piece::Arc { radius, .. } => Some(*radius),
                Piece::Line { .. } => None,
            })
            .min_by(f32::total_cmp)
    }

    /// Le point à `s` blocs du début, et le vecteur unité qui avance le long de la voie.
    pub fn point(&self, s: f32) -> (Vec3, Vec3) {
        let length = self.length();
        let s = s.clamp(0.0, length);
        let mut left = s;
        let mut found = (Vec2::ZERO, Vec2::X);
        for (index, piece) in self.pieces.iter().enumerate() {
            let own = piece.length();
            if left <= own || index + 1 == self.pieces.len() {
                found = piece.at(left.min(own));
                break;
            }
            left -= own;
        }
        let t = if length > EPSILON { s / length } else { 0.0 };
        let rise = self.to_y - self.from_y;
        let y = self.from_y + rise * t * t * (3.0 - 2.0 * t);
        let slope = if length > EPSILON {
            rise * 6.0 * t * (1.0 - t) / length
        } else {
            0.0
        };
        let (flat, ahead) = found;
        (
            Vec3::new(flat.x, y, flat.y),
            Vec3::new(ahead.x, slope, ahead.y).normalize(),
        )
    }
}

/// Pourquoi deux bouts ne peuvent pas être reliés.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unfit {
    /// L'arrivée est derrière le départ, ou hors d'atteinte sans rebrousser chemin.
    Behind,
    /// Plus d'un quart de tour.
    TooSharp,
    /// Le rayon serait trop petit.
    TooTight,
    TooSteep,
    TooLong,
    TooShort,
}

/// Le tracé qui part de `from` dans la direction `out` et arrive en `to` en allant vers `into`
/// (deux vecteurs unité à plat) : tout droit, un seul arc entre deux droites, ou un « S » de deux
/// arcs pour rejoindre une voie parallèle. Le rayon est le plus grand possible.
pub fn solve(from: Vec3, out: Vec2, to: Vec3, into: Vec2) -> Result<TrackPath, Unfit> {
    let start = Vec2::new(from.x, from.z);
    let end = Vec2::new(to.x, to.z);
    let delta = end - start;
    let cos = out.dot(into);
    let mut pieces = Vec::with_capacity(3);
    let straight = |pieces: &mut Vec<Piece>, from, direction, length: f32| {
        if length > EPSILON {
            pieces.push(Piece::Line {
                from,
                direction,
                length,
            });
        }
    };
    if cos > 0.999 {
        let along = out.dot(delta);
        let aside = out.perp_dot(delta);
        if along < -EPSILON {
            return Err(Unfit::Behind);
        }
        if aside.abs() < EPSILON {
            straight(&mut pieces, start, out, along);
        } else {
            if along < aside.abs() {
                return Err(Unfit::TooSharp);
            }
            let radius = (along * along + aside * aside) / (4.0 * aside.abs());
            if radius < TRACK_MIN_RADIUS {
                return Err(Unfit::TooTight);
            }
            let side = aside.signum();
            let sweep = 2.0 * (aside.abs() / along).atan();
            let normal = out.perp() * side;
            let angle = |v: Vec2| v.y.atan2(v.x);
            let first = Piece::Arc {
                center: start + normal * radius,
                radius,
                start: angle(-normal),
                sweep: side * sweep,
            };
            let middle = first.at(first.length()).0;
            let center = end - normal * radius;
            pieces.push(first);
            pieces.push(Piece::Arc {
                center,
                radius,
                start: angle(middle - center),
                sweep: -side * sweep,
            });
        }
    } else {
        if cos < -1e-3 {
            return Err(Unfit::TooSharp);
        }
        // Les deux droites prolongées se coupent à `before` du départ et `after` de l'arrivée.
        let cross = out.perp_dot(into);
        let before = delta.perp_dot(into) / cross;
        let after = out.perp_dot(delta) / cross;
        if before <= EPSILON || after <= EPSILON {
            return Err(Unfit::Behind);
        }
        let turn = cross.atan2(cos);
        let tangent = before.min(after);
        let radius = tangent / (turn.abs() / 2.0).tan();
        if radius < TRACK_MIN_RADIUS {
            return Err(Unfit::TooTight);
        }
        straight(&mut pieces, start, out, before - tangent);
        let entry = start + out * (before - tangent);
        let normal = out.perp() * turn.signum();
        pieces.push(Piece::Arc {
            center: entry + normal * radius,
            radius,
            start: (-normal).y.atan2((-normal).x),
            sweep: turn,
        });
        let exit = end - into * (after - tangent);
        straight(&mut pieces, exit, into, after - tangent);
    }
    let path = TrackPath {
        pieces,
        from_y: from.y,
        to_y: to.y,
    };
    let length = path.length();
    if length < 0.5 {
        return Err(Unfit::TooShort);
    }
    if length > TRACK_MAX_LENGTH {
        return Err(Unfit::TooLong);
    }
    // Au milieu, la rampe est une fois et demie plus raide que sa moyenne.
    if (to.y - from.y).abs() * 1.5 / length > TRACK_MAX_GRADE {
        return Err(Unfit::TooSteep);
    }
    Ok(path)
}

/// Une boîte à dessiner le long d'une voie.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TrackBox {
    pub center: Vec3,
    /// Longueur (le long de la voie), hauteur, largeur.
    pub size: Vec3,
    /// La direction à plat de sa longueur : angle depuis +X vers +Z.
    pub yaw: f32,
    /// Son inclinaison : positive, l'avant monte.
    pub pitch: f32,
    /// Un rail (sinon une traverse).
    pub rail: bool,
}

/// La demi-distance entre les deux rails, et celles des voies étroite et large.
pub const HALF_GAUGE: f32 = 0.75;
pub const NARROW_HALF_GAUGE: f32 = 0.45;
pub const WIDE_HALF_GAUGE: f32 = 1.05;
/// Sur le monorail, les deux roues d'un essieu se serrent sur la même poutre.
pub const MONO_HALF_GAUGE: f32 = 0.12;

/// La demi-distance entre les rails d'une voie.
pub fn half_gauge(gauge: Gauge) -> f32 {
    match gauge {
        Gauge::Narrow => NARROW_HALF_GAUGE,
        Gauge::Standard => HALF_GAUGE,
        Gauge::Wide => WIDE_HALF_GAUGE,
        Gauge::Mono => MONO_HALF_GAUGE,
    }
}
/// La hauteur du dessus des rails au-dessus de la case : là où rouleront les bogies.
pub const RAIL_TOP: f32 = 0.24;
const TIE_SIZE: Vec3 = Vec3::new(0.28, 0.1, 2.3);
/// Ce que la traverse dépasse des rails, de chaque côté.
const TIE_OVERHANG: f32 = 0.4;
/// La hauteur et la largeur d'un rail : il repose sur les traverses.
const RAIL_SIZE: Vec2 = Vec2::new(0.15, 0.12);
/// La largeur de la poutre du monorail, et la taille de ses patins, deux fois plus espacés.
const BEAM_WIDTH: f32 = 0.42;
const PAD_SIZE: Vec3 = Vec3::new(0.34, 0.1, 0.9);

fn oriented(center: Vec3, along: Vec3, size: Vec3, rail: bool) -> TrackBox {
    TrackBox {
        center,
        size,
        yaw: along.z.atan2(along.x),
        pitch: along.y.atan2(Vec2::new(along.x, along.z).length()),
        rail,
    }
}

/// Les traverses et les rails d'un tracé : deux files, ou la seule poutre du monorail.
pub fn boxes(path: &TrackPath, gauge: Gauge, out: &mut Vec<TrackBox>) {
    let mono = gauge == Gauge::Mono;
    let half = if mono { 0.0 } else { half_gauge(gauge) };
    let (tie_size, spacing) = if mono {
        (PAD_SIZE, 1.24)
    } else {
        let width = 2.0 * (half + TIE_OVERHANG);
        (Vec3::new(TIE_SIZE.x, TIE_SIZE.y, width), 0.62)
    };
    let rail_width = if mono { BEAM_WIDTH } else { RAIL_SIZE.y };
    let length = path.length();
    let ties = (length / spacing).round().max(1.0) as u32;
    for tie in 0..ties {
        let (at, along) = path.point(length * (tie as f32 + 0.5) / ties as f32);
        out.push(oriented(
            at + Vec3::Y * tie_size.y / 2.0,
            along,
            tie_size,
            false,
        ));
    }
    // Les courbes sont faites de cordes d'un bloc au plus ; les droites aussi, pour leur lumière.
    let parts = length.ceil().max(1.0) as u32;
    let rails = |s: f32| {
        let (at, along) = path.point(s);
        let aside = Vec3::new(-along.z, 0.0, along.x).normalize_or_zero() * half;
        let at = at + Vec3::Y * (RAIL_TOP - RAIL_SIZE.x / 2.0);
        [at - aside, at + aside]
    };
    for part in 0..parts {
        let from = rails(length * part as f32 / parts as f32);
        let to = rails(length * (part + 1) as f32 / parts as f32);
        // La poutre du monorail n'est dessinée qu'une fois.
        let files = if mono { 1 } else { 2 };
        for (a, b) in from.into_iter().zip(to).take(files) {
            let along = b - a;
            // Un peu plus long que sa corde : pas de jour entre deux morceaux d'une courbe.
            let size = Vec3::new(along.length() + 0.03, RAIL_SIZE.x, rail_width);
            out.push(oriented((a + b) / 2.0, along.normalize(), size, true));
        }
    }
}
