//! Les **chariots de portique** chargent la poutre qu'ils longent. Un chariot n'est pas une pièce de
//! transmission (aucun bout d'arbre) : son `kinetic: (impact: …)` s'ajoute à la demande du réseau
//! de la poutre qu'il a dans le dos, qu'il soit posé ou parti avec sa charge.

use glam::IVec3;

use crate::block::BlockId;
use crate::grid::GridPos;
use crate::motion::drive::MotionDef;
use crate::motion::piston::block_facing;
use crate::registry::{BlockDef, StateKind};

/// Ce qu'un bloc est pour les chariots.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Role {
    /// Une poutre couchée selon cet axe.
    Beam(IVec3),
    /// Un chariot qui regarde de ce côté (sa poutre est de l'autre) et demande autant par tr/min.
    Carriage { facing: IVec3, impact: f32 },
}

impl Role {
    pub(super) fn of(def: &BlockDef) -> Option<Self> {
        match def.motion.as_deref()? {
            MotionDef::Beam => {
                let (_, &value) = def
                    .states
                    .iter()
                    .zip(&def.state_values)
                    .find(|&(&state, _)| state == StateKind::Axis)?;
                Some(Self::Beam(match value {
                    1 => IVec3::X,
                    2 => IVec3::Z,
                    _ => IVec3::Y,
                }))
            }
            MotionDef::Gantry => {
                let impact = def.kinetic.as_ref()?.impact;
                (impact > 0.0).then_some(Self::Carriage {
                    facing: block_facing(def)?,
                    impact,
                })
            }
            _ => None,
        }
    }
}

#[derive(Debug, Default)]
pub(super) struct Riders {
    /// Par numéro de bloc.
    roles: Vec<Option<Role>>,
    /// Les chariots partis avec leur charge : la poutre qu'ils longent et leur demande.
    pub moving: Vec<(GridPos, f32)>,
}

impl Riders {
    pub fn set_role(&mut self, block: BlockId, role: Role) {
        let i = block.0 as usize;
        if self.roles.len() <= i {
            self.roles.resize(i + 1, None);
        }
        self.roles[i] = Some(role);
    }

    pub fn role(&self, block: BlockId) -> Option<Role> {
        self.roles.get(block.0 as usize).copied().flatten()
    }

    pub fn is_carriage(&self, block: BlockId) -> bool {
        matches!(self.role(block), Some(Role::Carriage { .. }))
    }
}
