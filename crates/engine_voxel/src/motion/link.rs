//! Les liens entre structures : la **corde** d'un treuil (vers une autre structure ou vers le
//! sol), le **pivot de bord** qui fait tourner un bras et l'**amarre** (`link/mooring.rs`).
//!
//! Les liens sont de la donnée ; ce sont les articulations de Rapier qui les tiennent
//! (`body/joints.rs`). Un lien tombe quand l'un de ses blocs disparaît.

use std::collections::BTreeSet;

use glam::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::grid::{BlockAccess as _, GridId};
use crate::motion::subgrid::{SubGrid, SubGrids};
use crate::world::World;

/// La corde la plus longue.
pub const MAX_CABLE: f32 = 40.0;
/// La plus courte.
pub const MIN_ROPE: f32 = 0.75;
/// Ce qu'un tour de treuil enroule ou déroule.
pub const REEL_STEP: f32 = 2.0;
/// La vitesse à laquelle il le fait, en blocs par seconde.
pub(crate) const REEL_SPEED: f32 = 2.0;
/// En dessous de sa longueur de tant, une corde est molle.
const SLACK: f32 = 0.4;
/// Jusqu'où un treuil cherche une prise sous lui.
const CAST_DEPTH: f32 = 32.0;
/// Ce dont un clic fait tourner un pivot, en radians.
pub const SWIVEL_STEP: f32 = std::f32::consts::FRAC_PI_4;

/// Où mène le second bout d'une corde, ou le bras d'un pivot.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LinkEnd {
    /// Un point d'une structure, dans son repère, porté par le bloc `cell`. Pour une amarre prise
    /// au sol, la grille est le monde.
    Grid {
        grid: GridId,
        cell: [i32; 3],
        point: [f32; 3],
    },
    /// Un point du monde.
    World([f32; 3]),
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum LinkKind {
    /// La longueur du moment, et celle vers laquelle le treuil va.
    Rope { length: f32, target: f32 },
    /// L'angle voulu du bras, en radians.
    Swivel { angle: f32 },
    /// Deux amarres face à face : leurs structures gardent leur place l'une par rapport à l'autre.
    Mooring,
}

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Link {
    /// La structure qui porte le treuil ou le pivot, et la case de ce bloc.
    pub grid: GridId,
    pub cell: [i32; 3],
    pub end: LinkEnd,
    pub kind: LinkKind,
}

impl Link {
    pub fn block(&self) -> IVec3 {
        IVec3::from_array(self.cell)
    }

    /// Le point d'attache sur la structure porteuse, dans son repère : sous un treuil, sur le
    /// dessus d'un pivot.
    pub fn anchor(&self) -> Vec3 {
        let height = match self.kind {
            LinkKind::Rope { .. } => 0.0,
            LinkKind::Swivel { .. } => 1.0,
            LinkKind::Mooring => 0.5,
        };
        self.block().as_vec3() + Vec3::new(0.5, height, 0.5)
    }

    /// La structure à l'autre bout.
    pub fn other(&self) -> Option<GridId> {
        match self.end {
            LinkEnd::Grid { grid, .. } => Some(grid),
            LinkEnd::World(_) => None,
        }
    }
}

/// Tous les liens d'un monde.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Links(pub Vec<Link>);

impl Links {
    /// Le lien dont le treuil ou le pivot est ce bloc.
    pub fn at(&self, grid: GridId, cell: IVec3) -> Option<usize> {
        self.0
            .iter()
            .position(|l| l.grid == grid && l.block() == cell)
    }

    /// Un morceau `cells` de `from` est devenu la structure `to` : les liens suivent leurs blocs.
    pub(crate) fn follow(&mut self, from: GridId, cells: &[IVec3], to: GridId) {
        let moved: BTreeSet<[i32; 3]> = cells.iter().map(|c| c.to_array()).collect();
        for link in &mut self.0 {
            if link.grid == from && moved.contains(&link.cell) {
                link.grid = to;
            }
            if let LinkEnd::Grid { grid, cell, .. } = &mut link.end
                && *grid == from
                && moved.contains(cell)
            {
                *grid = to;
            }
        }
    }
}

/// Un point d'une structure donné dans son repère, dans le monde.
fn in_world(grid: &SubGrid, point: Vec3) -> Vec3 {
    grid.to_world(point)
}

impl SubGrids {
    /// Les deux bouts d'un lien, dans le monde.
    pub fn link_ends(&self, link: &Link) -> Option<(Vec3, Vec3)> {
        let from = in_world(&self.get(link.grid)?.borrow(), link.anchor());
        let to = match link.end {
            LinkEnd::Grid {
                grid: GridId::WORLD,
                point,
                ..
            } => Vec3::from_array(point),
            LinkEnd::Grid { grid, point, .. } => {
                in_world(&self.get(grid)?.borrow(), Vec3::from_array(point))
            }
            LinkEnd::World(point) => Vec3::from_array(point),
        };
        Some((from, to))
    }

    /// Retire les liens dont un bloc a disparu.
    pub fn prune_links(&mut self) {
        let held = |id: GridId, cell: [i32; 3]| {
            self.get(id)
                .is_some_and(|g| !g.borrow().block(IVec3::from_array(cell)).is_air())
        };
        let kept: Vec<Link> = self
            .links
            .0
            .iter()
            .copied()
            .filter(|l| {
                held(l.grid, l.cell)
                    && match l.end {
                        // Le monde n'est pas à nous : le jeu vérifie l'amarre au sol.
                        LinkEnd::Grid {
                            grid: GridId::WORLD,
                            ..
                        } => true,
                        LinkEnd::Grid { grid, cell, .. } => held(grid, cell),
                        LinkEnd::World(_) => true,
                    }
            })
            .collect();
        self.links.0 = kept;
    }

    /// Laisse descendre la corde du treuil en `cell` : elle prend la première chose à la verticale
    /// en dessous, une autre structure ou le sol.
    pub fn cast_rope(&mut self, id: GridId, cell: IVec3, world: &World) -> Option<Link> {
        let mut link = Link {
            grid: id,
            cell: cell.to_array(),
            end: LinkEnd::World([0.0; 3]),
            kind: LinkKind::Rope {
                length: 0.0,
                target: 0.0,
            },
        };
        let from = self.get(id)?.borrow().to_world(link.anchor());
        let others = self.ids();
        let mut depth = 0.05;
        let end = loop {
            if depth > CAST_DEPTH {
                return None;
            }
            let at = from - Vec3::Y * depth;
            let hooked = others.iter().filter(|&&o| o != id).find_map(|&other| {
                let grid = self.get(other)?.borrow();
                let point = grid.to_local(at);
                let found = point.floor().as_ivec3();
                (!grid.block(found).is_air()).then(|| LinkEnd::Grid {
                    grid: other,
                    cell: found.to_array(),
                    point: point.to_array(),
                })
            });
            if let Some(hooked) = hooked {
                break hooked;
            }
            if world.is_solid(at.floor().as_ivec3()) {
                break LinkEnd::World(at.to_array());
            }
            depth += 0.1;
        };
        let length = depth.max(MIN_ROPE);
        link.end = end;
        link.kind = LinkKind::Rope {
            length,
            target: length,
        };
        self.links.0.push(link);
        Some(link)
    }

    /// Enroule (`delta` négatif) ou déroule la corde du treuil. Rend la longueur visée.
    pub fn reel(&mut self, id: GridId, cell: IVec3, delta: f32) -> Option<f32> {
        let index = self.links.at(id, cell)?;
        match &mut self.links.0[index].kind {
            LinkKind::Rope { target, .. } => {
                *target = (*target + delta).clamp(MIN_ROPE, MAX_CABLE);
                Some(*target)
            }
            LinkKind::Swivel { .. } | LinkKind::Mooring => None,
        }
    }

    /// La corde du treuil est-elle molle : ce qu'elle tenait repose ailleurs ?
    pub fn rope_is_slack(&self, id: GridId, cell: IVec3) -> bool {
        let Some(link) = self.links.at(id, cell).map(|i| self.links.0[i]) else {
            return false;
        };
        let LinkKind::Rope { length, .. } = link.kind else {
            return false;
        };
        self.link_ends(&link)
            .is_some_and(|(a, b)| a.distance(b) < length - SLACK)
    }

    pub fn unlink(&mut self, id: GridId, cell: IVec3) -> bool {
        let found = self.links.at(id, cell);
        if let Some(index) = found {
            self.links.0.remove(index);
        }
        found.is_some()
    }

    /// Détache ce qui est bâti sur le dessus du pivot en `cell` et l'y articule. `None` : rien
    /// dessus, ou ce bras tient aussi au reste de la structure.
    pub fn mount_arm(&mut self, id: GridId, cell: IVec3) -> Option<GridId> {
        if self.links.at(id, cell).is_some() {
            return None;
        }
        let arm = self.get(id)?.borrow().arm_above(cell)?;
        let new = self.carve(id, &arm)?;
        let foot = cell + IVec3::Y;
        self.links.0.push(Link {
            grid: id,
            cell: cell.to_array(),
            end: LinkEnd::Grid {
                grid: new,
                cell: foot.to_array(),
                // Le bras garde les cases de la structure : le même point dans les deux repères.
                point: (cell.as_vec3() + Vec3::new(0.5, 1.0, 0.5)).to_array(),
            },
            kind: LinkKind::Swivel { angle: 0.0 },
        });
        Some(new)
    }

    /// Fait tourner le bras du pivot en `cell`. Rend l'angle visé.
    pub fn turn_arm(&mut self, id: GridId, cell: IVec3, delta: f32) -> Option<f32> {
        use std::f32::consts::{PI, TAU};
        let index = self.links.at(id, cell)?;
        match &mut self.links.0[index].kind {
            LinkKind::Swivel { angle } => {
                *angle = (*angle + delta + PI).rem_euclid(TAU) - PI;
                Some(*angle)
            }
            LinkKind::Rope { .. } | LinkKind::Mooring => None,
        }
    }
}

mod mooring;
pub use mooring::{MOORING_REACH, MooringMiss, mooring_face};

#[cfg(test)]
mod tests;
