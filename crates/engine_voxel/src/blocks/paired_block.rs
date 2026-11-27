//! Les deux cellules d'un lit, d'une porte ou d'une plante haute se modifient ensemble.

use glam::{IVec3, Vec3};

use crate::registry::StateKind;
use crate::{BlockId, BlockRegistry, blocks::bed, blocks::door, blocks::tall_plant};

pub fn partner(registry: &BlockRegistry, pos: IVec3, block: BlockId) -> Option<(IVec3, BlockId)> {
    bed::partner(registry, pos, block)
        .or_else(|| door::partner(registry, pos, block))
        .or_else(|| tall_plant::partner(registry, pos, block))
}

pub fn display_parts(registry: &BlockRegistry, block: BlockId) -> Option<[(BlockId, Vec3); 2]> {
    bed::display_parts(registry, block).or_else(|| door::display_parts(registry, block))
}

/// Le bloc après `k` quarts de tour autour de la verticale (nord, est, sud, ouest) : ses états
/// d'orientation tournent, et une grume couchée change d'axe. Une structure qui se repose les
/// applique à tous ses blocs.
pub(crate) fn turned(registry: &BlockRegistry, block: BlockId, k: u8) -> BlockId {
    let k = k % 4;
    if k == 0 {
        return block;
    }
    let def = registry.def(block);
    if def.states.is_empty() {
        // Les grumes couchées du jeu sont deux blocs distincts, un par axe.
        let swapped = [("_x_log", "_z_log"), ("_z_log", "_x_log")]
            .into_iter()
            .find_map(|(from, to)| Some(format!("{}{to}", def.key.strip_suffix(from)?)));
        return match swapped {
            Some(key) if k % 2 == 1 => registry.id(&key).unwrap_or(block),
            _ => block,
        };
    }
    let values: Vec<u8> = def
        .states
        .iter()
        .zip(&def.state_values)
        .map(|(state, &v)| match state {
            StateKind::Facing4 => (v + k) % 4,
            StateKind::Facing6 if v < 4 => (v + k) % 4,
            // X et Z s'échangent à chaque quart de tour impair.
            StateKind::Axis if v > 0 && k % 2 == 1 => 3 - v,
            _ => v,
        })
        .collect();
    registry.variant(block, &values)
}
