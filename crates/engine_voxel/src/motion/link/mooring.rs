//! L'**amarre** : deux blocs face à face, l'un de départ et l'autre d'arrivée, sur deux structures
//! ou sur une structure et au sol. Amarrées, elles tiennent leurs structures l'une à l'autre ; ce
//! qui passe de l'une à l'autre est dans `tech/moorings.rs`.
//!
//! La face d'amarrage est la face avant du bloc : celle qu'on voit en le posant.

use glam::{IVec3, Vec3};

use super::{Link, LinkEnd, LinkKind};
use crate::block::BlockId;
use crate::grid::{BlockAccess as _, GridId};
use crate::motion::air::{self, FlightPart};
use crate::motion::subgrid::SubGrids;
use crate::registry::BlockRegistry;
use crate::world::World;

/// L'écart le plus grand entre deux faces qui s'amarrent.
pub const MOORING_REACH: f32 = 2.0;
/// Le recouvrement toléré quand les deux structures se touchent presque.
const OVERLAP: f32 = 0.3;
/// Le décalage de côté toléré.
const SKEW: f32 = 0.75;
/// Les deux faces se regardent à environ trente degrés près.
const FACING: f32 = -0.85;
/// Au-delà de cette vitesse de l'une par rapport à l'autre, on ne s'amarre pas.
const SPEED: f32 = 1.5;
/// Jusqu'où chercher une amarre au sol autour de celle d'un vaisseau.
const SEARCH: i32 = 3;

/// Si ce bloc est une amarre : est-elle de départ, et vers où regarde sa face (dans sa grille).
pub fn mooring_face(registry: &BlockRegistry, block: BlockId) -> Option<(bool, IVec3)> {
    let departs = match registry.def(block).flight? {
        FlightPart::MooringOut => true,
        FlightPart::MooringIn => false,
        _ => return None,
    };
    Some((departs, air::facing(registry, block)))
}

/// Pourquoi une amarre ne prend rien.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MooringMiss {
    /// Aucune amarre de l'autre sorte en face, à portée.
    Nothing,
    /// Il y en a une, mais les deux bougent trop l'une par rapport à l'autre.
    TooFast,
}

/// Une amarre vue du monde.
#[derive(Debug, Clone, Copy)]
struct Plug {
    grid: GridId,
    cell: IVec3,
    departs: bool,
    /// Le centre du bloc et la normale de sa face, dans le monde.
    center: Vec3,
    normal: Vec3,
    velocity: Vec3,
}

impl Plug {
    /// Ce qui sépare les deux centres le long de la face, si `other` est en face de celle-ci.
    fn meets(&self, other: &Plug) -> Option<f32> {
        let apart = other.center - self.center;
        let along = apart.dot(self.normal);
        let facing = self.normal.dot(other.normal) <= FACING;
        let near = (1.0 - OVERLAP..=1.0 + MOORING_REACH).contains(&along);
        let aligned = (apart - self.normal * along).length() <= SKEW;
        (self.departs != other.departs && facing && near && aligned).then_some(along)
    }
}

impl SubGrids {
    /// Le lien d'amarrage dont ce bloc est l'un des deux bouts.
    pub fn moored(&self, grid: GridId, cell: IVec3) -> Option<usize> {
        let wanted = cell.to_array();
        self.links.0.iter().position(|l| {
            l.kind == LinkKind::Mooring
                && ((l.grid == grid && l.cell == wanted)
                    || matches!(l.end, LinkEnd::Grid { grid: g, cell: c, .. }
                        if g == grid && c == wanted))
        })
    }

    /// Largue l'amarre dont ce bloc est l'un des bouts.
    pub fn unmoor(&mut self, grid: GridId, cell: IVec3) -> bool {
        let found = self.moored(grid, cell);
        if let Some(index) = found {
            self.links.0.remove(index);
        }
        found.is_some()
    }

    fn plug(&self, grid: GridId, cell: IVec3, world: &World) -> Option<Plug> {
        let middle = cell.as_vec3() + Vec3::splat(0.5);
        if grid == GridId::WORLD {
            let (departs, face) = mooring_face(world.registry(), world.block(cell))?;
            return Some(Plug {
                grid,
                cell,
                departs,
                center: middle,
                normal: face.as_vec3(),
                velocity: Vec3::ZERO,
            });
        }
        let sub = self.get(grid)?.borrow();
        let (departs, face) = mooring_face(sub.registry(), sub.block(cell))?;
        Some(Plug {
            grid,
            cell,
            departs,
            center: sub.to_world(middle),
            normal: sub.direction_to_world(face.as_vec3()),
            velocity: sub.velocity,
        })
    }

    /// Les amarres libres qui pourraient prendre celle-ci : celles des autres structures et, pour
    /// une amarre de vaisseau, celles du sol autour.
    fn partners(&self, from: &Plug, world: &World) -> Vec<Plug> {
        let wanted = if from.departs {
            FlightPart::MooringIn
        } else {
            FlightPart::MooringOut
        };
        let mut cells: Vec<(GridId, IVec3)> = Vec::new();
        for id in self.ids() {
            if id != from.grid
                && let Some(grid) = self.get(id)
            {
                let found = air::parts_of(&grid.borrow(), wanted);
                cells.extend(found.into_iter().map(|c| (id, c)));
            }
        }
        if from.grid != GridId::WORLD {
            let around = from.center.floor().as_ivec3();
            for x in -SEARCH..=SEARCH {
                for y in -SEARCH..=SEARCH {
                    for z in -SEARCH..=SEARCH {
                        let cell = around + IVec3::new(x, y, z);
                        if world.registry().def(world.block(cell)).flight == Some(wanted) {
                            cells.push((GridId::WORLD, cell));
                        }
                    }
                }
            }
        }
        cells
            .into_iter()
            .filter(|&(grid, cell)| self.moored(grid, cell).is_none())
            .filter_map(|(grid, cell)| self.plug(grid, cell, world))
            .collect()
    }

    /// Amarre le bloc `cell` de `grid` (un vaisseau, ou le monde) à la plus proche amarre de
    /// l'autre sorte qui lui fait face.
    pub fn moor(&mut self, grid: GridId, cell: IVec3, world: &World) -> Result<Link, MooringMiss> {
        let from = self.plug(grid, cell, world).ok_or(MooringMiss::Nothing)?;
        if self.moored(grid, cell).is_some() {
            return Err(MooringMiss::Nothing);
        }
        let mut facing: Vec<(f32, Plug)> = self
            .partners(&from, world)
            .into_iter()
            .filter_map(|p| Some((from.meets(&p)?, p)))
            .collect();
        if facing.is_empty() {
            return Err(MooringMiss::Nothing);
        }
        facing.sort_by(|a, b| a.0.total_cmp(&b.0));
        let (_, to) = facing
            .into_iter()
            .find(|(_, p)| p.velocity.distance(from.velocity) <= SPEED)
            .ok_or(MooringMiss::TooFast)?;
        // Le lien est porté par un vaisseau : le sol n'est jamais que l'autre bout.
        let (owner, other) = if from.grid == GridId::WORLD {
            (to, from)
        } else {
            (from, to)
        };
        let point = if other.grid == GridId::WORLD {
            other.center
        } else {
            other.cell.as_vec3() + Vec3::splat(0.5)
        };
        let link = Link {
            grid: owner.grid,
            cell: owner.cell.to_array(),
            end: LinkEnd::Grid {
                grid: other.grid,
                cell: other.cell.to_array(),
                point: point.to_array(),
            },
            kind: LinkKind::Mooring,
        };
        self.links.0.push(link);
        Ok(link)
    }
}

#[cfg(test)]
mod tests;
