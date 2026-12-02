//! Ce que ferait un clic : la liaison à tendre d'un tronçon choisi jusqu'à l'endroit visé. La
//! fenêtre s'en sert pour l'aperçu, le serveur pour poser : les deux disent la même chose.

use glam::{IVec3, Vec3};

use super::geometry::{TrackPath, Unfit, solve};
use super::{Heading, TRACK_MAX_LINKS, TrackLink, track_axis, track_end, track_gauge, track_links};
use crate::registry::BlockRegistry;
use crate::streaming::ChunkStreamer;
use crate::world::World;

/// Pourquoi une voie ne peut pas être tendue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrackError {
    /// Le tronçon choisi n'est plus là.
    Gone,
    Unfit(Unfit),
    /// La case visée est prise par autre chose.
    Occupied,
    /// Un bloc se trouve sur le chemin.
    Blocked(IVec3),
    /// Ces deux tronçons sont déjà reliés.
    Linked,
    /// Un tronçon a déjà trop de liaisons.
    Full,
    /// Une voie étroite ne se joint pas à une voie large.
    Gauge,
}

impl TrackError {
    pub fn message(self) -> &'static str {
        match self {
            Self::Gone => "Le tronçon choisi n'est plus là",
            Self::Unfit(Unfit::Behind) => "Hors d'atteinte sans rebrousser chemin",
            Self::Unfit(Unfit::TooSharp) => "Virage de plus d'un quart de tour : en deux fois",
            Self::Unfit(Unfit::TooTight) => "Virage trop serré : vise plus loin",
            Self::Unfit(Unfit::TooSteep) => "Pente trop forte : vise plus loin ou moins haut",
            Self::Unfit(Unfit::TooLong) => "Trop loin : 64 blocs au plus",
            Self::Unfit(Unfit::TooShort) => "Trop près du tronçon",
            Self::Occupied => "La place est prise",
            Self::Blocked(_) => "Un bloc barre le chemin",
            Self::Linked => "Déjà reliés",
            Self::Full => "Ce tronçon a déjà trop de liaisons",
            Self::Gauge => {
                "Ces deux voies ne sont pas du même écartement : elles ne se joignent pas"
            }
        }
    }
}

/// Une liaison faisable.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackPlan {
    /// La liaison vue du tronçon de départ.
    pub link: TrackLink,
    /// L'axe du tronçon à poser à l'arrivée (`None` : il y est déjà).
    pub new_end: Option<u8>,
    pub path: TrackPath,
    /// Les rails à payer, tronçon d'arrivée compris.
    pub cost: u32,
}

/// Le tracé de `anchor` vers `target`, ou pourquoi il ne tient pas.
fn between(
    anchor: IVec3,
    leave: Heading,
    target: IVec3,
    arrive: Heading,
) -> Result<TrackPath, Unfit> {
    solve(
        track_end(anchor, leave),
        leave.unit(),
        track_end(target, arrive),
        -arrive.unit(),
    )
}

/// La plus courte liaison parmi les côtés possibles des deux tronçons, ou l'empêchement du côté
/// tourné vers l'arrivée.
fn shortest(
    anchor: IVec3,
    axis: u8,
    target: IVec3,
    arrivals: &[Heading],
) -> Result<(TrackLink, TrackPath), Unfit> {
    let toward = (target - anchor).as_vec3();
    let ahead = Heading::new(axis);
    // Le côté tourné vers l'arrivée d'abord : c'est son empêchement qu'on rapporte.
    let sides = if ahead.step().as_vec3().dot(toward) >= 0.0 {
        [ahead, ahead.back()]
    } else {
        [ahead.back(), ahead]
    };
    let mut best: Option<(TrackLink, TrackPath)> = None;
    let mut refused = None;
    for leave in sides {
        for &arrive in arrivals {
            match between(anchor, leave, target, arrive) {
                Ok(path) => {
                    if best.as_ref().is_none_or(|b| path.length() < b.1.length()) {
                        let offset = (target - anchor).to_array().map(|v| v as i16);
                        let link = TrackLink {
                            offset,
                            leave,
                            arrive,
                        };
                        best = Some((link, path));
                    }
                }
                Err(unfit) => {
                    refused.get_or_insert(unfit);
                }
            }
        }
    }
    best.ok_or(refused.unwrap_or(Unfit::Behind))
}

/// Le chemin est-il libre ? On regarde la voie tous les demi-blocs, sur sa largeur.
fn obstacle(world: &ChunkStreamer, path: &TrackPath, ends: [IVec3; 2]) -> Option<IVec3> {
    let registry = world.world().registry();
    let length = path.length();
    let steps = (length * 2.0).ceil() as u32;
    for step in 0..=steps {
        let (at, along) = path.point(length * step as f32 / steps.max(1) as f32);
        let aside = Vec3::new(-along.z, 0.0, along.x).normalize_or_zero();
        for side in [-1.0, 0.0, 1.0] {
            let cell = (at + aside * side + Vec3::Y * 0.5).floor().as_ivec3();
            if ends.contains(&cell) {
                continue;
            }
            let block = world.world().block(cell);
            if registry.def(block).solid {
                return Some(cell);
            }
        }
    }
    None
}

/// La case où tirer la voie quand on vise la face de normale `normal` du bloc `hit` : le tronçon
/// visé, sinon la case devant la face.
pub fn track_target(
    registry: &BlockRegistry,
    world: &World,
    hit: IVec3,
    normal: IVec3,
) -> Option<IVec3> {
    if track_axis(registry, world.block(hit)).is_some() {
        Some(hit)
    } else {
        (normal != IVec3::ZERO).then(|| hit + normal)
    }
}

/// La liaison du tronçon `anchor` vers la case `target` pour un joueur qui regarde `look`.
///
/// Si `target` est un tronçon, on le rejoint. Sinon on y posera un tronçon neuf, dans le sens du
/// regard quand c'est possible, et sinon dans le sens le plus proche qui tienne.
pub fn plan_track(
    world: &ChunkStreamer,
    anchor: IVec3,
    target: IVec3,
    look: Vec3,
) -> Result<TrackPlan, TrackError> {
    let registry = world.world().registry();
    let axis = track_axis(registry, world.world().block(anchor)).ok_or(TrackError::Gone)?;
    if target == anchor {
        return Err(TrackError::Unfit(Unfit::TooShort));
    }
    if (target - anchor).abs().max_element() > i32::from(i16::MAX) {
        return Err(TrackError::Unfit(Unfit::TooLong));
    }
    let own = track_links(world.block_entity(anchor));
    if own.len() >= TRACK_MAX_LINKS {
        return Err(TrackError::Full);
    }
    let there = world.world().block(target);
    let (link, path, new_end) = match track_axis(registry, there) {
        Some(other) => {
            if own.iter().any(|l| l.other() == target - anchor) {
                return Err(TrackError::Linked);
            }
            if track_gauge(registry, there) != track_gauge(registry, world.world().block(anchor)) {
                return Err(TrackError::Gauge);
            }
            if track_links(world.block_entity(target)).len() >= TRACK_MAX_LINKS {
                return Err(TrackError::Full);
            }
            let sides = [Heading::new(other), Heading::new(other).back()];
            let (link, path) = shortest(anchor, axis, target, &sides).map_err(TrackError::Unfit)?;
            (link, path, None)
        }
        None => {
            if !there.is_air() {
                return Err(TrackError::Occupied);
            }
            let wanted = Heading::nearest(look);
            let mut found = None;
            let mut refused = None;
            for turn in [0, 1, -1, 2, -2, 3, -3, 4] {
                let onward = wanted.turned(turn);
                match shortest(anchor, axis, target, &[onward.back()]) {
                    Ok(fit) => {
                        found = Some(fit);
                        break;
                    }
                    Err(unfit) => {
                        refused.get_or_insert(unfit);
                    }
                }
            }
            let Some((link, path)) = found else {
                return Err(TrackError::Unfit(refused.unwrap_or(Unfit::Behind)));
            };
            (link, path, Some(link.arrive.axis()))
        }
    };
    if let Some(cell) = obstacle(world, &path, [anchor, target]) {
        return Err(TrackError::Blocked(cell));
    }
    let cost = link.cost(anchor) + u32::from(new_end.is_some());
    Ok(TrackPlan {
        link,
        new_end,
        path,
        cost,
    })
}
