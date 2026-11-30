//! La route d'une voiture le long de la grande voie : la suite des morceaux de voie compris entre
//! ses bogies, parcourus dans le sens de la marche.
//!
//! Un **morceau** ([`Run`]) est la case droite d'un tronçon, ou une liaison. On passe de l'un au
//! suivant par un bout de tronçon : la liaison qui en part, ou le tronçon posé juste à côté. À un
//! aiguillage, la route prend le chemin le plus droit.

use glam::{IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::geometry::TrackPath;
use super::{Heading, TrackLink, segment_path, track_axis, track_end, track_links};
use crate::streaming::ChunkStreamer;

/// Ce qu'on regarde au-delà d'un aiguillage pour dire quel chemin est le plus droit.
const SIGHT: f32 = 6.0;

/// Un tronçon tel que la route le lit : son axe et ses liaisons.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub axis: u8,
    pub links: Vec<TrackLink>,
}

/// Le tronçon en `cell` (`None` : pas de voie là, ou pas chargée).
pub fn section_at(streamer: &ChunkStreamer, cell: IVec3) -> Option<Section> {
    let world = streamer.world();
    let axis = track_axis(world.registry(), world.block(cell))?;
    Some(Section {
        axis,
        links: track_links(streamer.block_entity(cell)),
    })
}

/// Comment la route lit la voie du monde.
pub type Sections<'a> = &'a dyn Fn(IVec3) -> Option<Section>;

/// Un morceau de la route. Il porte tout ce qu'il faut pour son tracé : il reste valable même si
/// la voie sous lui disparaît.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Run {
    /// Le tronçon (pour une liaison, le bout d'où elle est notée).
    pub cell: IVec3,
    /// L'axe du tronçon (sans objet pour une liaison).
    pub axis: u8,
    /// `None` : la case droite du tronçon.
    pub link: Option<TrackLink>,
    /// Parcouru du début à la fin du tracé : d'un bout du tronçon vers le côté de son axe, ou de
    /// `cell` vers l'autre tronçon.
    pub forward: bool,
}

impl Run {
    /// La case droite du tronçon `cell`, en allant vers `toward`.
    pub fn segment(cell: IVec3, axis: u8, toward: Heading) -> Self {
        Self {
            cell,
            axis,
            link: None,
            forward: toward == Heading::new(axis),
        }
    }

    pub fn reversed(self) -> Self {
        Self {
            forward: !self.forward,
            ..self
        }
    }

    pub fn path(&self) -> Option<TrackPath> {
        match self.link {
            Some(link) => link.path(self.cell),
            None => segment_path(self.cell, self.axis),
        }
    }

    pub fn length(&self) -> f32 {
        self.path().map_or(0.0, |path| path.length())
    }

    /// Le point à `s` blocs du début du morceau, dans le sens de la route, et ce sens.
    pub fn point(&self, s: f32) -> (Vec3, Vec3) {
        let Some(path) = self.path() else {
            return (self.cell.as_vec3(), Vec3::X);
        };
        if self.forward {
            path.point(s)
        } else {
            let (at, ahead) = path.point(path.length() - s);
            (at, -ahead)
        }
    }

    /// Le morceau qui suit celui-ci (`None` : la voie s'arrête là).
    pub fn next(&self, sections: Sections) -> Option<Run> {
        if let Some(link) = self.link {
            // Au bout d'une liaison : la case droite du tronçon atteint, entrée par le côté où la
            // liaison arrive.
            let (cell, side) = if self.forward {
                (self.cell + link.other(), link.arrive)
            } else {
                (self.cell, link.leave)
            };
            let section = sections(cell)?;
            return (side.axis() == section.axis)
                .then(|| Run::segment(cell, section.axis, side.back()));
        }
        let ahead = Heading::new(self.axis);
        let end = if self.forward { ahead } else { ahead.back() };
        let mut best: Option<(f32, Run)> = None;
        // Le tronçon posé juste à côté, dans le même axe, d'abord : à égalité, il l'emporte.
        let beside = self.cell + end.step();
        if let Some(section) = sections(beside)
            && section.axis == end.axis()
        {
            best = Some((0.0, Run::segment(beside, section.axis, end)));
        }
        let from = track_end(self.cell, end);
        let section = sections(self.cell)?;
        for link in section.links.into_iter().filter(|l| l.leave == end) {
            // L'autre bout doit confirmer la liaison.
            let there = sections(self.cell + link.other());
            if !there.is_some_and(|s| s.links.contains(&link.mirrored())) {
                continue;
            }
            let Some(path) = link.path(self.cell) else {
                continue;
            };
            let seen = path.point(path.length().min(SIGHT)).0 - from;
            let aside = end.unit().perp_dot(Vec2::new(seen.x, seen.z)).abs() + seen.y.abs();
            if best.is_none_or(|(known, _)| aside + 1e-3 < known) {
                let run = Run {
                    cell: self.cell,
                    axis: self.axis,
                    link: Some(link),
                    forward: true,
                };
                best = Some((aside, run));
            }
        }
        best.map(|(_, run)| run)
    }

    /// Le morceau qui précède celui-ci.
    pub fn previous(&self, sections: Sections) -> Option<Run> {
        self.reversed().next(sections).map(Run::reversed)
    }
}
