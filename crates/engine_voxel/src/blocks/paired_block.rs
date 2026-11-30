//! Les deux cellules d'un lit, d'une porte ou d'une plante haute se modifient ensemble.

use glam::{IVec3, Vec3};

use crate::motion::subgrid::TurnAxis;
use crate::registry::StateKind;
use crate::{BlockId, BlockRegistry, blocks::bed, blocks::door, blocks::tall_plant};

/// Les directions des valeurs d'un état `Facing4` (les quatre premières) ou `Facing6`.
const FACING_DIRECTIONS: [IVec3; 6] = [
    IVec3::NEG_Z,
    IVec3::X,
    IVec3::Z,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
];
/// Les axes des valeurs d'un état `Axis`.
const AXIS_DIRECTIONS: [IVec3; 3] = [IVec3::Y, IVec3::X, IVec3::Z];

pub fn partner(registry: &BlockRegistry, pos: IVec3, block: BlockId) -> Option<(IVec3, BlockId)> {
    bed::partner(registry, pos, block)
        .or_else(|| door::partner(registry, pos, block))
        .or_else(|| tall_plant::partner(registry, pos, block))
}

pub fn display_parts(registry: &BlockRegistry, block: BlockId) -> Option<[(BlockId, Vec3); 2]> {
    bed::display_parts(registry, block).or_else(|| door::display_parts(registry, block))
}

/// Le bloc après `k` quarts de tour autour de la verticale (nord, est, sud, ouest).
pub(crate) fn turned(registry: &BlockRegistry, block: BlockId, k: u8) -> BlockId {
    turned_about(registry, block, TurnAxis::Yaw, k)
}

/// Le bloc après `k` quarts de tour autour de l'axe `axis` : ses états d'orientation tournent, et
/// une grume change d'axe. Une structure qui se repose les applique à tous ses blocs. Un bloc qui
/// ne peut pas regarder en haut ou en bas garde son orientation.
pub(crate) fn turned_about(
    registry: &BlockRegistry,
    block: BlockId,
    axis: TurnAxis,
    k: u8,
) -> BlockId {
    let k = k % 4;
    if k == 0 {
        return block;
    }
    let turn = |dir: IVec3| axis.quarter(dir, i32::from(k));
    let def = registry.def(block);
    if def.states.is_empty() {
        return turned_log(registry, block, turn);
    }
    let values: Vec<u8> = def
        .states
        .iter()
        .zip(&def.state_values)
        .map(|(state, &v)| match state {
            StateKind::Facing4 | StateKind::Facing6 => {
                let to = turn(FACING_DIRECTIONS[usize::from(v) % 6]);
                let fits = *state == StateKind::Facing6 || to.y == 0;
                FACING_DIRECTIONS
                    .iter()
                    .position(|&d| d == to)
                    .filter(|_| fits)
                    .map_or(v, |i| i as u8)
            }
            StateKind::Axis => {
                let to = turn(AXIS_DIRECTIONS[usize::from(v) % 3]);
                AXIS_DIRECTIONS
                    .iter()
                    .position(|&d| d == to.abs())
                    .map_or(v, |i| i as u8)
            }
            // Une voie ne tourne qu'à plat : un quart de tour, deux crans.
            StateKind::TrackAxis if axis == TurnAxis::Yaw => (v + 2 * k) % 4,
            _ => v,
        })
        .collect();
    registry.variant(block, &values)
}

/// Les grumes du jeu sont trois blocs distincts, un par axe : debout, selon X, selon Z.
fn turned_log(registry: &BlockRegistry, block: BlockId, turn: impl Fn(IVec3) -> IVec3) -> BlockId {
    const ENDS: [(&str, IVec3); 3] = [
        ("_x_log", IVec3::X),
        ("_z_log", IVec3::Z),
        ("_log", IVec3::Y),
    ];
    let key = &registry.def(block).key;
    let Some((wood, axis)) = ENDS
        .into_iter()
        .find_map(|(end, axis)| Some((key.strip_suffix(end)?, axis)))
    else {
        return block;
    };
    // Sans variante couchée, ce n'est pas une grume à trois axes.
    if registry.id(&format!("{wood}_x_log")).is_none() {
        return block;
    }
    let to = turn(axis).abs();
    ENDS.into_iter()
        .find(|&(_, axis)| axis == to)
        .and_then(|(end, _)| registry.id(&format!("{wood}{end}")))
        .unwrap_or(block)
}
