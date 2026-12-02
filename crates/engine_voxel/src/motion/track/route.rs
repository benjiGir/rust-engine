//! La route d'une voiture le long de la grande voie : la suite des morceaux de voie compris entre
//! ses bogies, parcourus dans le sens de la marche.
//!
//! Un **morceau** ([`Run`]) est la case droite d'un tronçon, ou une liaison. On passe de l'un au
//! suivant par un bout de tronçon : la liaison qui en part, ou le tronçon posé juste à côté. À un
//! aiguillage, la route prend le chemin le plus droit, ou le plus à gauche ou à droite quand le
//! conducteur le demande.

use glam::{IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

use super::geometry::TrackPath;
use super::{
    Heading, Switch, TrackLink, segment_path, track_axis, track_end, track_is_narrow, track_links,
    track_switch,
};
use crate::streaming::ChunkStreamer;

/// Ce qu'on regarde au-delà d'un aiguillage pour dire quel chemin est le plus droit.
const SIGHT: f32 = 6.0;

/// Un tronçon tel que la route le lit : son axe et ses liaisons.
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub axis: u8,
    pub links: Vec<TrackLink>,
    /// Voie étroite : elle ne se joint qu'à de la voie étroite.
    pub narrow: bool,
    /// Ce que l'aiguilleur de ce tronçon demande aux trains sans consigne.
    pub switch: Switch,
}

/// Le tronçon en `cell` (`None` : pas de voie là, ou pas chargée).
pub fn section_at(streamer: &ChunkStreamer, cell: IVec3) -> Option<Section> {
    let world = streamer.world();
    let axis = track_axis(world.registry(), world.block(cell))?;
    Some(Section {
        axis,
        links: track_links(streamer.block_entity(cell)),
        narrow: track_is_narrow(world.registry(), world.block(cell)),
        switch: track_switch(streamer.block_entity(cell)),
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

    /// Le morceau qui suit celui-ci (`None` : la voie s'arrête là). `turn` choisit le chemin à
    /// un aiguillage, vu dans le sens de la marche : négatif à gauche, positif à droite, nul tout
    /// droit.
    pub fn next(&self, sections: Sections, turn: f32) -> Option<Run> {
        let mut best: Option<(f32, f32, Run)> = None;
        // Sans consigne du conducteur, l'aiguilleur du tronçon décide.
        let turn = match (turn == 0.0, self.link, sections(self.cell)) {
            (true, None, Some(section)) => section.switch.turn(),
            _ => turn,
        };
        for way in self.onward(sections) {
            // À égalité, le premier proposé l'emporte : le tronçon posé à côté.
            let side = if turn == 0.0 {
                0.0
            } else {
                -way.side * turn.signum()
            };
            let better = best.is_none_or(|(known, aside, _)| {
                side < known - 1e-3 || (side < known + 1e-3 && way.aside + 1e-3 < aside)
            });
            if better {
                best = Some((side, way.aside, way.run));
            }
        }
        best.map(|(_, _, run)| run)
    }

    /// Tous les morceaux qui peuvent suivre celui-ci.
    pub fn onward(&self, sections: Sections) -> Vec<Way> {
        let straight = |run| Way {
            run,
            side: 0.0,
            aside: 0.0,
        };
        if let Some(link) = self.link {
            // Au bout d'une liaison : la case droite du tronçon atteint, entrée par le côté où la
            // liaison arrive.
            let (cell, side) = if self.forward {
                (self.cell + link.other(), link.arrive)
            } else {
                (self.cell, link.leave)
            };
            let narrow = sections(self.cell).is_some_and(|s| s.narrow);
            return sections(cell)
                .filter(|section| side.axis() == section.axis && section.narrow == narrow)
                .map(|section| straight(Run::segment(cell, section.axis, side.back())))
                .into_iter()
                .collect();
        }
        let ahead = Heading::new(self.axis);
        let end = if self.forward { ahead } else { ahead.back() };
        let mut ways = Vec::new();
        // Le tronçon posé juste à côté, dans le même axe, d'abord.
        let beside = self.cell + end.step();
        let narrow = sections(self.cell).is_some_and(|s| s.narrow);
        if let Some(section) = sections(beside)
            && section.axis == end.axis()
            && section.narrow == narrow
        {
            ways.push(straight(Run::segment(beside, section.axis, end)));
        }
        let from = track_end(self.cell, end);
        // Le tronçon sous la route a disparu : la voie s'arrête là.
        let Some(section) = sections(self.cell) else {
            return Vec::new();
        };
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
            let side = end.unit().perp_dot(Vec2::new(seen.x, seen.z));
            let run = Run {
                cell: self.cell,
                axis: self.axis,
                link: Some(link),
                forward: true,
            };
            ways.push(Way {
                run,
                side,
                aside: side.abs() + seen.y.abs(),
            });
        }
        ways
    }

    /// Le morceau qui précède celui-ci (`turn` : vu en remontant la route).
    pub fn previous(&self, sections: Sections, turn: f32) -> Option<Run> {
        self.reversed().next(sections, turn).map(Run::reversed)
    }

    /// Le même bout de voie, quel que soit le sens où on le parcourt.
    pub fn same_track(&self, other: &Run) -> bool {
        match (self.link, other.link) {
            (None, None) => self.cell == other.cell,
            (Some(a), Some(b)) => {
                (self.cell == other.cell && a == b)
                    || (other.cell == self.cell + a.other() && b == a.mirrored())
            }
            _ => false,
        }
    }

    /// Le même bout de voie, parcouru dans le même sens.
    pub fn same_way(&self, other: &Run) -> bool {
        // Une liaison se note de l'un ou l'autre de ses bouts : `forward` s'inverse avec.
        let flipped = self.link.is_some() && self.cell != other.cell;
        self.same_track(other) && (self.forward == other.forward) != flipped
    }
}

/// Comment un train choisit sa route aux aiguillages.
#[derive(Debug, Clone, Copy)]
pub enum Steering<'a> {
    /// Le côté que demande son conducteur (voir [`Run::next`]).
    Turn(f32),
    /// Les morceaux d'un chemin calculé, dans le sens de la marche ; au-delà, tout droit.
    Path(&'a [Run]),
}

impl Steering<'_> {
    /// Le morceau qui suit `run`, tous deux lus dans le sens de la marche.
    pub fn after(&self, run: &Run, sections: Sections) -> Option<Run> {
        match *self {
            Self::Turn(turn) => run.next(sections, turn),
            Self::Path(path) => {
                let planned = path
                    .iter()
                    .position(|r| r.same_way(run))
                    .and_then(|index| path.get(index + 1));
                planned
                    .and_then(|wanted| {
                        run.onward(sections)
                            .into_iter()
                            .map(|way| way.run)
                            .find(|r| r.same_way(wanted))
                    })
                    .or_else(|| run.next(sections, 0.0))
            }
        }
    }
}

/// Un chemin possible au bout d'un morceau.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Way {
    pub run: Run,
    /// De combien il part de côté, un peu plus loin : positif à droite.
    pub side: f32,
    /// De combien il s'écarte de la ligne droite, hauteur comprise.
    pub aside: f32,
}
