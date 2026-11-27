//! La géométrie d'un vérin. Son bras est fait de blocs : la tête et des rallonges, alignées
//! derrière lui (rentrées) et devant lui (sorties). Les compter suffit à connaître sa course et
//! où il en est : le vérin n'a aucun état à sauvegarder.
//!
//! Avec `n` rallonges et une course de `k` cases, le monde contient les rallonges en `-1 .. -(n-k)`
//! derrière lui, et `k` blocs devant, la tête au bout. Un tronçon reste caché dans le vérin.

use glam::IVec3;
use rustc_hash::FxHashSet as HashSet;

use crate::block::BlockId;
use crate::blocks::{double_chest, paired_block};
use crate::motion::drive::{DrivenCell, MotionDef, passable};
use crate::motion::pegs::{Pegs, movable};
use crate::motion::subgrid::{AssemblyError, MAX_BLOCKS};
use crate::registry::{BlockDef, BlockRegistry, StateKind};
use crate::streaming::ChunkStreamer;
use crate::tech::circuits::FACINGS;

/// La plus longue course d'un vérin, en cases.
pub const MAX_STROKE: i32 = 32;

/// La direction que regarde un bloc orienté (`Facing4` ou `Facing6` : nord, est, sud, ouest,
/// haut, bas).
pub fn block_facing(def: &BlockDef) -> Option<IVec3> {
    let value = state_of(def, StateKind::Facing6).or_else(|| state_of(def, StateKind::Facing4))?;
    Some(match value {
        0 => IVec3::NEG_Z,
        1 => IVec3::X,
        2 => IVec3::Z,
        3 => IVec3::NEG_X,
        4 => IVec3::Y,
        _ => IVec3::NEG_Y,
    })
}

fn state_of(def: &BlockDef, wanted: StateKind) -> Option<u8> {
    def.states
        .iter()
        .zip(&def.state_values)
        .find(|&(&state, _)| state == wanted)
        .map(|(_, &value)| value)
}

/// La variante de `base` tournée vers `dir`, pour un bloc `Facing6` ou `Axis`.
fn turned_toward(registry: &BlockRegistry, base: BlockId, dir: IVec3) -> BlockId {
    let def = registry.def(base);
    let values: Vec<u8> = def
        .states
        .iter()
        .map(|state| match state {
            StateKind::Facing6 => match (dir.x, dir.y, dir.z) {
                (1, ..) => 1,
                (-1, ..) => 3,
                (_, 1, _) => 4,
                (_, -1, _) => 5,
                (.., 1) => 2,
                _ => 0,
            },
            StateKind::Axis => match (dir.x != 0, dir.z != 0) {
                (true, _) => 1,
                (_, true) => 2,
                _ => 0,
            },
            _ => 0,
        })
        .collect();
    registry.variant(base, &values)
}

/// Un vérin posé dans le monde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Piston {
    pub at: IVec3,
    /// La direction vers laquelle il pousse.
    pub dir: IVec3,
    /// La variante de la rallonge et de la tête dans cette direction.
    pub rod: BlockId,
    pub head: BlockId,
}

impl Piston {
    /// Le vérin en `at`, s'il y en a un.
    pub fn at(streamer: &ChunkStreamer, at: IVec3) -> Option<Self> {
        let registry = streamer.world().registry();
        let def = registry.def(streamer.world().block(at));
        let Some(MotionDef::Piston { rod, head }) = def.motion.as_deref() else {
            return None;
        };
        let dir = block_facing(def)?;
        Some(Self {
            at,
            dir,
            rod: turned_toward(registry, registry.id(rod)?, dir),
            head: turned_toward(registry, registry.id(head)?, dir),
        })
    }

    /// La course parcourue (les blocs sortis devant) et la course totale.
    pub fn stroke(&self, streamer: &ChunkStreamer) -> (i32, i32) {
        let block = |i: i32| streamer.world().block(self.at + self.dir * i);
        let mut out = 0;
        while out < MAX_STROKE {
            let next = block(out + 1);
            if next != self.rod && next != self.head {
                break;
            }
            out += 1;
            if next == self.head {
                break;
            }
        }
        let mut behind = 0;
        while out + behind < MAX_STROKE && block(-(behind + 1)) == self.rod {
            behind += 1;
        }
        (out, out + behind)
    }

    /// La case locale du tronçon caché dans le vérin quand la course vaut `travel`.
    pub fn hidden_cell(&self, travel: i32) -> IVec3 {
        -self.dir * travel
    }

    /// Les cases qui partent avec le vérin : son bras entier (tête comprise) puis la charge, le
    /// bloc que touche la tête et tout ce qui lui est chevillé.
    pub fn moving_cells(
        &self,
        streamer: &ChunkStreamer,
        pegs: &Pegs,
    ) -> Result<Vec<DrivenCell>, AssemblyError> {
        let (out, length) = self.stroke(streamer);
        let mut cells: Vec<DrivenCell> = (0..=length)
            .map(|j| DrivenCell {
                at: self.at + self.dir * (out - j),
                block: if j == 0 { self.head } else { self.rod },
                entity: None,
                hidden: j == out,
            })
            .collect();
        let arm: HashSet<IVec3> = cells.iter().map(|c| c.at).collect();
        let root = self.at + self.dir * (out + 1);
        let load = cluster(streamer, pegs, root, &arm)?;
        cells.extend(carried(streamer, load));
        Ok(cells)
    }
}

pub(super) fn carried(
    streamer: &ChunkStreamer,
    cells: Vec<IVec3>,
) -> impl Iterator<Item = DrivenCell> + '_ {
    cells.into_iter().map(|at| DrivenCell {
        at,
        block: streamer.world().block(at),
        entity: streamer.block_entity(at).cloned(),
        hidden: false,
    })
}

/// Les cases qui tournent avec le pivot en `at` tourné vers `facing` : le bloc posé contre lui de
/// ce côté et tout ce qui lui est chevillé.
pub fn turntable_cells(
    streamer: &ChunkStreamer,
    pegs: &Pegs,
    at: IVec3,
    facing: IVec3,
) -> Result<Vec<DrivenCell>, AssemblyError> {
    let pivot = HashSet::from_iter([at]);
    let load = cluster(streamer, pegs, at + facing, &pivot)?;
    Ok(carried(streamer, load).collect())
}

/// Le bloc en `root` et tout ce qui lui est chevillé, de proche en proche, sans passer par les
/// cases `excluded`. Vide si `root` n'est pas un bloc qu'on pousse.
pub fn cluster(
    streamer: &ChunkStreamer,
    pegs: &Pegs,
    root: IVec3,
    excluded: &HashSet<IVec3>,
) -> Result<Vec<IVec3>, AssemblyError> {
    let world = streamer.world();
    let registry = world.registry();
    let first = world.block(root);
    if excluded.contains(&root) || !movable(registry, first) || passable(registry.def(first), first)
    {
        return Ok(Vec::new());
    }
    let mut seen: HashSet<IVec3> = HashSet::default();
    seen.insert(root);
    let mut cells = vec![root];
    let mut next = 0;
    while let Some(&cell) = cells.get(next) {
        next += 1;
        // L'autre moitié d'une porte, d'un lit ou d'un grand coffre suit toujours.
        let half = paired_block::partner(registry, cell, world.block(cell))
            .filter(|&(p, expected)| world.block(p) == expected)
            .map(|(p, _)| p)
            .or_else(|| {
                double_chest::partner(registry, cell, world.block(cell))
                    .filter(|&(p, expected)| world.block(p) == expected)
                    .map(|(p, _)| p)
            });
        let linked = FACINGS
            .iter()
            .map(|&d| cell + d)
            .filter(|&n| pegs.linked(cell, n));
        for n in linked.chain(half) {
            if seen.contains(&n) || excluded.contains(&n) || !movable(registry, world.block(n)) {
                continue;
            }
            if cells.len() >= MAX_BLOCKS {
                return Err(AssemblyError::TooBig);
            }
            seen.insert(n);
            cells.push(n);
        }
    }
    Ok(cells)
}

#[cfg(test)]
mod tests;
