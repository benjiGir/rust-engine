//! Le bois en plus des grands arbres (lot NM1 et NM2 de `docs/plan-nature-mods.md`) : des **branches**
//! qui partent du tronc en escalier et portent chacune une grappe de feuilles, et des **contreforts**
//! (des racines apparentes) au pied des gros troncs.
//!
//! Ce passage ne concerne que les mondes v3 (`TreeBlocks::tall`) : les arbres des mondes v1 ne changent
//! jamais. Il tourne **avant** `support_leaves`, qui compte donc ces branches comme du bois.

use std::collections::HashSet;

use glam::IVec3;

use super::trees::{Part, Rng64, TreeBlocks, TreeKind, blob};
use crate::block::BlockId;

const SIDES: [IVec3; 4] = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z];

/// (nombre de branches au plus, chance en % d'un contrefort supplémentaire, nombre de contreforts au
/// plus, longueur d'un contrefort).
fn recipe(kind: TreeKind) -> Option<(u32, u32, u32, i32)> {
    use TreeKind::*;
    Some(match kind {
        Oak => (2, 35, 2, 1),
        BigOak => (0, 100, 3, 2),
        DarkOak => (3, 100, 4, 2),
        Redwood => (0, 100, 4, 2),
        GiantSpruce => (0, 100, 4, 2),
        Swamp => (2, 100, 3, 1),
        Maple | MapleYellow | MapleGold | MapleRed | MapleCrimson => (2, 30, 2, 1),
        _ => return None,
    })
}

/// Ajoute à `parts` les branches et les contreforts de l'arbre. `rng` est celui de l'arbre : l'appeler
/// *après* la forme garde la forme identique, seule la suite du tirage change.
pub fn add_wood_detail(
    kind: TreeKind,
    base: IVec3,
    rng: &mut Rng64,
    blocks: &TreeBlocks,
    parts: &mut Vec<(IVec3, BlockId, Part)>,
) {
    let Some((branches, root_chance, roots, root_length)) = recipe(kind) else {
        return;
    };
    if !blocks.tall {
        return;
    }
    let wood = blocks.wood(kind);
    // Le tronc : les bûches de l'essence à moins de 2 blocs de l'axe de l'arbre (les branches des
    // formes elles-mêmes, plus loin, ne comptent pas).
    let mut trunk: Vec<IVec3> = parts
        .iter()
        .filter(|&&(p, block, part)| {
            part == Part::Log
                && block == wood.log
                && (p.x - base.x).abs() <= 1
                && (p.z - base.z).abs() <= 1
        })
        .map(|&(p, _, _)| p)
        .collect();
    trunk.sort_by_key(|p| (p.y, p.x, p.z));
    trunk.dedup();
    let Some(top) = trunk.iter().map(|p| p.y).max() else {
        return;
    };
    let height = top - base.y + 1;
    let in_trunk: HashSet<IVec3> = trunk.iter().copied().collect();

    // Les branches : au plus `branches`, dans la moitié haute du tronc, en escalier.
    if height >= 6 {
        for _ in 0..rng.below(branches + 1) {
            let y =
                base.y + height * 55 / 100 + rng.below((height * 25 / 100).max(1) as u32) as i32;
            let level: Vec<IVec3> = trunk.iter().copied().filter(|p| p.y == y).collect();
            let side = SIDES[rng.below(4) as usize];
            let rise = rng.below(2) as i32;
            let long = rng.below(10) < 3;
            let Some(&start) = level.get(rng.below(level.len().max(1) as u32) as usize) else {
                continue;
            };
            // Un tronc 2 × 2 : on part de la case la plus à l'extérieur dans ce sens.
            let mut from = start;
            while in_trunk.contains(&(from + side)) {
                from += side;
            }
            let mut cell = from + side;
            let steps = if long { 3 } else { 2 };
            for step in 0..steps {
                parts.push((cell, wood.log, Part::Log));
                if step == 0 && rise == 1 {
                    cell += IVec3::Y;
                    parts.push((cell, wood.log, Part::Log));
                }
                if step + 1 < steps {
                    cell += side;
                }
            }
            // Une grappe de feuilles au bout, pour que la branche ne soit pas nue.
            blob(cell + IVec3::Y, 1.9, wood.leaves, &mut |p, b, part| {
                parts.push((p, b, part))
            });
        }
    }

    // Les contreforts : des racines apparentes au pied, collées au tronc.
    if rng.below(100) < root_chance {
        let foot: Vec<IVec3> = trunk.iter().copied().filter(|p| p.y == base.y).collect();
        let mut candidates: Vec<(IVec3, IVec3)> = foot
            .iter()
            .flat_map(|&c| SIDES.iter().map(move |&d| (c, d)))
            .filter(|&(c, d)| !in_trunk.contains(&(c + d)))
            .collect();
        for _ in 0..rng.range(1, roots as i32).max(1) {
            if candidates.is_empty() {
                break;
            }
            let (cell, side) = candidates.swap_remove(rng.below(candidates.len() as u32) as usize);
            for k in 1..=root_length {
                parts.push((cell + side * k, wood.log, Part::Log));
            }
        }
    }
}
