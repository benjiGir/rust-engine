//! La géométrie d'une poulie à corde : la corde sont des blocs alignés sous elle, et sa charge le
//! bloc au bout, avec tout ce qui lui est chevillé. La longueur sortie se lit dans le monde : la
//! poulie n'a aucun état à sauvegarder.

use glam::IVec3;
use rustc_hash::FxHashSet as HashSet;

use crate::block::BlockId;
use crate::motion::drive::{DrivenCell, MotionDef};
use crate::motion::pegs::Pegs;
use crate::motion::piston::{carried, cluster};
use crate::motion::subgrid::AssemblyError;
use crate::streaming::ChunkStreamer;

/// La plus longue corde, en cases.
pub const MAX_ROPE: i32 = 64;

/// Une poulie posée dans le monde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pulley {
    pub at: IVec3,
    /// Le bloc de sa corde.
    pub rope: BlockId,
}

impl Pulley {
    /// La poulie en `at`, s'il y en a une.
    pub fn at(streamer: &ChunkStreamer, at: IVec3) -> Option<Self> {
        let registry = streamer.world().registry();
        let def = registry.def(streamer.world().block(at));
        let Some(MotionDef::Pulley { rope }) = def.motion.as_deref() else {
            return None;
        };
        Some(Self {
            at,
            rope: registry.id(rope)?,
        })
    }

    /// La longueur de corde sortie.
    pub fn length(&self, streamer: &ChunkStreamer) -> i32 {
        (1..=MAX_ROPE)
            .take_while(|&i| streamer.world().block(self.at - IVec3::Y * i) == self.rope)
            .count() as i32
    }

    /// La charge pendue au bout d'une corde de `length` cases.
    pub fn moving_cells(
        &self,
        streamer: &ChunkStreamer,
        pegs: &Pegs,
        length: i32,
    ) -> Result<Vec<DrivenCell>, AssemblyError> {
        let held: HashSet<IVec3> = (0..=length).map(|i| self.at - IVec3::Y * i).collect();
        let hook = self.at - IVec3::Y * (length + 1);
        let load = cluster(streamer, pegs, hook, &held)?;
        Ok(carried(streamer, load).collect())
    }
}
