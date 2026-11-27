//! La géométrie d'un portique : un chariot posé contre une file de poutres, qui avance le long
//! d'elle en emportant tout ce qui lui est chevillé. Le chariot part avec sa charge ; les poutres
//! restent, et c'est la rotation de celle qui est sous lui qui le pousse.

use glam::IVec3;
use rustc_hash::FxHashSet as HashSet;

use crate::motion::drive::{DrivenCell, MotionDef};
use crate::motion::pegs::Pegs;
use crate::motion::piston::{block_facing, carried, cluster};
use crate::motion::subgrid::{AssemblyError, MAX_BLOCKS};
use crate::registry::StateKind;
use crate::streaming::ChunkStreamer;

/// La direction (positive) de l'axe de la poutre en `at`, s'il y en a une.
pub fn beam_along(streamer: &ChunkStreamer, at: IVec3) -> Option<IVec3> {
    let world = streamer.world();
    let def = world.registry().def(world.block(at));
    if def.motion.as_deref() != Some(&MotionDef::Beam) {
        return None;
    }
    let (_, &value) = def
        .states
        .iter()
        .zip(&def.state_values)
        .find(|&(&state, _)| state == StateKind::Axis)?;
    Some(match value {
        1 => IVec3::X,
        2 => IVec3::Z,
        _ => IVec3::Y,
    })
}

/// Un chariot posé sur sa poutre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Gantry {
    pub at: IVec3,
    /// La poutre contre son dos.
    pub beam: IVec3,
    /// La direction positive de l'axe des poutres : celle qu'une rotation positive lui fait suivre.
    pub along: IVec3,
}

impl Gantry {
    /// Le chariot en `at`, s'il a une poutre dans le dos, couchée en travers de son regard.
    pub fn at(streamer: &ChunkStreamer, at: IVec3) -> Option<Self> {
        let world = streamer.world();
        let def = world.registry().def(world.block(at));
        if def.motion.as_deref() != Some(&MotionDef::Gantry) {
            return None;
        }
        let facing = block_facing(def)?;
        let beam = at - facing;
        let along = beam_along(streamer, beam)?;
        (along.dot(facing) == 0).then_some(Self { at, beam, along })
    }

    /// Les cases qui partent avec le chariot : lui-même et tout ce qui lui est chevillé, sans ses
    /// poutres.
    pub fn moving_cells(
        &self,
        streamer: &ChunkStreamer,
        pegs: &Pegs,
    ) -> Result<Vec<DrivenCell>, AssemblyError> {
        let mut beams: HashSet<IVec3> = HashSet::default();
        for way in [self.along, -self.along] {
            let mut at = self.beam;
            while beams.len() < MAX_BLOCKS && beam_along(streamer, at) == Some(self.along) {
                beams.insert(at);
                at += way;
            }
        }
        let load = cluster(streamer, pegs, self.at, &beams)?;
        Ok(carried(streamer, load).collect())
    }
}
