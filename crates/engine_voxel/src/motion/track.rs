//! La **grande voie** des vrais trains, sans rapport avec les rails des wagonnets.
//!
//! - Un **tronçon** est un bloc : une case de voie droite, dans l'un des quatre axes (nord-sud,
//!   est-ouest et les deux diagonales).
//! - Une **liaison** tend une courbe, une droite ou une pente d'un tronçon à un autre. Les deux
//!   tronçons la notent chacun dans leur entité de bloc ([`TrackLink`]) : la géométrie
//!   ([`geometry`]) s'en déduit, identique des deux côtés, au serveur comme à la fenêtre.
//!
//! La hauteur d'une voie est le bas de la case de ses tronçons.

pub mod atlas;
pub mod cantons;
pub mod car;
pub mod consist;
pub mod geometry;
mod planning;
pub mod route;
pub mod routing;
#[cfg(test)]
mod tests;

use glam::{IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub use planning::{TrackError, TrackPlan, plan_track, track_target};

use crate::block::BlockId;
use crate::chunk::BlockEntity;
use crate::registry::{BlockRegistry, StateKind};
use geometry::TrackPath;

/// Le comportement d'un tronçon de grande voie.
pub const TRACK: &str = "core:track";
/// Le comportement d'un aiguilleur : un levier posé près de la voie.
pub const TRACK_SWITCH: &str = "core:track_switch";
/// La plus longue liaison, en blocs (à plat).
pub const TRACK_MAX_LENGTH: f32 = 64.0;
/// Le plus petit rayon d'une courbe.
pub const TRACK_MIN_RADIUS: f32 = 7.0;
/// La plus forte pente (hauteur par bloc parcouru), au plus raide de la liaison.
pub const TRACK_MAX_GRADE: f32 = 0.25;
/// Les liaisons d'un même tronçon : de quoi faire un aiguillage de chaque côté.
pub const TRACK_MAX_LINKS: usize = 6;

/// Une des huit directions à plat : 0 le nord (-Z), puis tous les 45° en tournant vers l'est.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Heading(u8);

/// La case voisine dans chaque direction.
const STEPS: [(i32, i32); 8] = [
    (0, -1),
    (1, -1),
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
];

impl Heading {
    /// Vers l'est, le long de l'axe x.
    pub const ALONG_X: Self = Self(2);

    pub fn new(index: u8) -> Self {
        Self(index % 8)
    }

    pub fn all() -> impl Iterator<Item = Self> {
        (0..8).map(Self)
    }

    pub fn index(self) -> u8 {
        self.0 % 8
    }

    /// La direction opposée.
    pub fn back(self) -> Self {
        Self::new(self.index() + 4)
    }

    /// Tourne de `eighths` huitièmes de tour (vers l'est en partant du nord).
    pub fn turned(self, eighths: i32) -> Self {
        Self((i32::from(self.index()) + eighths).rem_euclid(8) as u8)
    }

    /// L'axe d'un tronçon qui va dans ce sens : 0 nord-sud, 1 nord-est, 2 est-ouest, 3 sud-est.
    pub fn axis(self) -> u8 {
        self.index() % 4
    }

    pub fn step(self) -> IVec3 {
        let (x, z) = STEPS[usize::from(self.index())];
        IVec3::new(x, 0, z)
    }

    /// Le vecteur unité, dans le plan (x, z).
    pub fn unit(self) -> Vec2 {
        let step = self.step();
        Vec2::new(step.x as f32, step.z as f32).normalize()
    }

    /// La direction la plus proche d'un regard (nord s'il est à la verticale).
    pub fn nearest(look: Vec3) -> Self {
        let flat = Vec2::new(look.x, look.z);
        Self::all()
            .max_by(|a, b| a.unit().dot(flat).total_cmp(&b.unit().dot(flat)))
            .filter(|_| flat.length_squared() > 1e-6)
            .unwrap_or(Self(0))
    }
}

/// Le bout d'un tronçon du côté `heading` : le bord de sa case, ou son coin en diagonale.
pub fn track_end(cell: IVec3, heading: Heading) -> Vec3 {
    let step = heading.step().as_vec3();
    cell.as_vec3() + Vec3::new(0.5, 0.0, 0.5) + step * 0.5
}

/// Une liaison, vue d'un de ses deux tronçons.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct TrackLink {
    /// La case de l'autre tronçon, depuis celle-ci.
    pub offset: [i16; 3],
    /// Le côté de ce tronçon d'où part la liaison.
    pub leave: Heading,
    /// Le côté de l'autre tronçon d'où elle arrive.
    pub arrive: Heading,
}

impl TrackLink {
    pub fn other(&self) -> IVec3 {
        IVec3::from(self.offset.map(i32::from))
    }

    /// La même liaison, vue de l'autre tronçon.
    pub fn mirrored(&self) -> Self {
        Self {
            offset: self.offset.map(|v| -v),
            leave: self.arrive,
            arrive: self.leave,
        }
    }

    /// Le tracé de la liaison depuis le tronçon en `cell` (`None` : elle n'est pas faisable).
    pub fn path(&self, cell: IVec3) -> Option<TrackPath> {
        geometry::solve(
            track_end(cell, self.leave),
            self.leave.unit(),
            track_end(cell + self.other(), self.arrive),
            -self.arrive.unit(),
        )
        .ok()
    }

    /// Les rails que coûte la liaison, rendus quand on la défait.
    pub fn cost(&self, cell: IVec3) -> u32 {
        self.path(cell)
            .map_or(0, |path| (path.length() - 0.01).ceil().max(0.0) as u32)
    }
}

/// Les liaisons notées dans l'entité d'un tronçon.
pub fn track_links(entity: Option<&BlockEntity>) -> Vec<TrackLink> {
    entity
        .and_then(|e| postcard::from_bytes(&e.data).ok())
        .unwrap_or_default()
}

/// L'entité d'un tronçon qui porte ces liaisons. Un tronçon en a toujours une, même vide : c'est
/// elle qui le signale à la fenêtre pour le dessin.
pub fn track_entity(links: &[TrackLink]) -> BlockEntity {
    track_entity_with(links, Switch::Straight)
}

/// Comme [`track_entity`], avec le choix d'un aiguilleur. Il est noté après les liaisons : un
/// octet de plus que [`track_links`] n'a pas besoin de lire, donc les anciens mondes se relisent.
pub fn track_entity_with(links: &[TrackLink], switch: Switch) -> BlockEntity {
    let mut data = Vec::new();
    if !links.is_empty() || switch != Switch::Straight {
        data = postcard::to_allocvec(links).unwrap_or_default();
        if switch != Switch::Straight {
            data.push(switch.code());
        }
    }
    BlockEntity {
        data,
        ..BlockEntity::default()
    }
}

/// Ce qu'un aiguilleur demande aux trains qui n'ont pas d'autre consigne, à un embranchement.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Switch {
    /// Le chemin le plus droit.
    #[default]
    Straight,
    Left,
    Right,
}

impl Switch {
    fn code(self) -> u8 {
        match self {
            Self::Straight => 0,
            Self::Left => 1,
            Self::Right => 2,
        }
    }

    fn from_code(code: u8) -> Self {
        match code {
            1 => Self::Left,
            2 => Self::Right,
            _ => Self::Straight,
        }
    }

    /// Le côté que `Run::next` attend : négatif à gauche, positif à droite, nul tout droit.
    pub fn turn(self) -> f32 {
        match self {
            Self::Straight => 0.0,
            Self::Left => -1.0,
            Self::Right => 1.0,
        }
    }

    /// Le choix suivant quand on clique l'aiguilleur : tout droit, gauche, droite, tout droit...
    pub fn cycled(self) -> Self {
        match self {
            Self::Straight => Self::Left,
            Self::Left => Self::Right,
            Self::Right => Self::Straight,
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Straight => "au plus droit",
            Self::Left => "à gauche",
            Self::Right => "à droite",
        }
    }
}

/// Le choix de l'aiguilleur noté dans l'entité d'un tronçon.
pub fn track_switch(entity: Option<&BlockEntity>) -> Switch {
    entity
        .and_then(|e| postcard::take_from_bytes::<Vec<TrackLink>>(&e.data).ok())
        .and_then(|(_, rest)| rest.first().copied())
        .map_or(Switch::Straight, Switch::from_code)
}

/// Le suffixe de la clé d'un tronçon de voie étroite : même comportement, rails plus rapprochés.
pub const NARROW_SUFFIX: &str = "_narrow";
/// Le suffixe de la clé d'un tronçon de voie large : rails plus écartés.
pub const WIDE_SUFFIX: &str = "_wide";

/// Le suffixe de la clé d'un tronçon de monorail : un seul rail, au milieu.
pub const MONO_SUFFIX: &str = "_mono";

/// L'écartement d'une voie. Deux voies d'écartements différents ne se joignent pas.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Hash)]
pub enum Gauge {
    Narrow,
    #[default]
    Standard,
    Wide,
    /// Le monorail : pas deux rails écartés, un seul au milieu.
    Mono,
}

/// L'écartement du tronçon `block` (la grande voie ordinaire pour tout autre bloc).
pub fn track_gauge(registry: &BlockRegistry, block: BlockId) -> Gauge {
    let def = registry.def(registry.base(block));
    if def.behavior.as_deref() != Some(TRACK) {
        Gauge::Standard
    } else if def.key.ends_with(NARROW_SUFFIX) {
        Gauge::Narrow
    } else if def.key.ends_with(WIDE_SUFFIX) {
        Gauge::Wide
    } else if def.key.ends_with(MONO_SUFFIX) {
        Gauge::Mono
    } else {
        Gauge::Standard
    }
}

/// Le suffixe de la clé d'un tronçon de voie fantôme : la fenêtre ne la montre qu'au joueur qui
/// tient une voie. Pour le reste, c'est une voie ordinaire.
pub const PHANTOM_SUFFIX: &str = "_phantom";

/// Le tronçon `block` est-il de la voie fantôme ?
pub fn track_phantom(registry: &BlockRegistry, block: BlockId) -> bool {
    let def = registry.def(registry.base(block));
    def.behavior.as_deref() == Some(TRACK) && def.key.ends_with(PHANTOM_SUFFIX)
}

/// L'axe du tronçon `block` (`None` : ce n'est pas un tronçon de grande voie).
pub fn track_axis(registry: &BlockRegistry, block: BlockId) -> Option<u8> {
    let def = registry.def(block);
    if def.behavior.as_deref() != Some(TRACK) {
        return None;
    }
    def.states
        .iter()
        .zip(&def.state_values)
        .find_map(|(state, &value)| (*state == StateKind::TrackAxis).then_some(value % 4))
}

/// Le tracé de la case de voie droite d'un tronçon, d'un bout à l'autre.
pub fn segment_path(cell: IVec3, axis: u8) -> Option<TrackPath> {
    let ahead = Heading::new(axis);
    geometry::solve(
        track_end(cell, ahead.back()),
        ahead.unit(),
        track_end(cell, ahead),
        ahead.unit(),
    )
    .ok()
}
