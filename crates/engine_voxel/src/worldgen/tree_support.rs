//! Le bois qui soutient les feuilles : aucune feuille générée ne doit mourir.
//!
//! Les feuilles « se décomposent » (voir `plants::Leaves`) quand elles sont à plus de
//! [`plants::LEAF_REACH`](crate::worldgen::plants::LEAF_REACH) pas d'un tronc, en ne traversant
//! que des feuilles. Une couronne trop large ou trop touffue pour son tronc perdrait donc ses
//! feuilles du bord au fil des ticks.
//!
//! Plutôt que de retoucher chaque forme d'arbre, on passe derrière elles : [`support_leaves`] reçoit
//! la liste des blocs d'un arbre fini et, pour chaque feuille trop éloignée du bois, ajoute une
//! **branche** (quelques bûches) qui la rapproche d'un tronc. Les couronnes denses gagnent ainsi
//! du bois, là où il en manquait.
//!
//! Tout est déterministe : un arbre est regénéré par chaque chunk qu'il touche, il doit donc
//! toujours sortir identique. C'est pourquoi on ne dépend jamais de l'ordre d'itération d'un
//! `HashMap` (il change d'une exécution à l'autre) : les choix se font par clé triable.

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};
use std::collections::VecDeque;

use glam::IVec3;

use crate::block::BlockId;
use crate::worldgen::trees::Part;

/// La distance maximale (en pas à travers les feuilles) qu'on tolère entre une feuille et du bois.
/// Le jeu en accepte 4 ; on en garde 3 : une marge d'un pas, et un peu plus de bois visible.
pub const MAX_LEAF_STEPS: i32 = 3;

const DIRECTIONS: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// Ajoute à `parts` les bûches (et les feuilles de liaison) qui garantissent que chaque feuille est
/// à au plus [`MAX_LEAF_STEPS`] pas d'une bûche. Les blocs `undecaying` (lianes, rameaux de saule,
/// feuilles de bambou) portent `Part::Leaves` mais ne se décomposent pas, on les ignore.
pub fn support_leaves(parts: &mut Vec<(IVec3, BlockId, Part)>, undecaying: &[BlockId]) {
    let mut logs: HashSet<IVec3> = HashSet::default();
    let mut leaves: HashMap<IVec3, BlockId> = HashMap::default();
    let mut log_block = None;
    for &(pos, block, part) in parts.iter() {
        match part {
            Part::Log => {
                logs.insert(pos);
                log_block.get_or_insert(block);
            }
            Part::Leaves if !undecaying.contains(&block) => {
                leaves.insert(pos, block);
            }
            Part::Leaves | Part::Foot | Part::Root => {}
        }
    }
    // Un tronc écrase les feuilles posées au même endroit (c'est ce que fait l'écriture du chunk).
    leaves.retain(|pos, _| !logs.contains(pos));
    let Some(log_block) = log_block else {
        return;
    };
    if leaves.is_empty() {
        return;
    }
    // La boîte de l'arbre : les branches ne sortent jamais de ce que la forme occupait déjà, donc
    // restent dans les bornes que la génération par chunk suppose.
    let (mut low, mut high) = (IVec3::MAX, IVec3::MIN);
    for &pos in logs.iter().chain(leaves.keys()) {
        low = low.min(pos);
        high = high.max(pos);
    }

    let mut added: Vec<(IVec3, BlockId, Part)> = Vec::new();
    // Chaque tour règle au moins une feuille : la boucle se termine.
    for _ in 0..=leaves.len() {
        let distance = leaf_distances(&logs, &leaves);
        // La pire feuille d'abord (une feuille isolée compte pour « infiniment loin »). La clé
        // inclut la position : le choix ne dépend pas de l'ordre du `HashMap`.
        let worst = leaves
            .keys()
            .filter_map(|&pos| {
                let d = distance.get(&pos).copied().unwrap_or(i32::MAX);
                (d > MAX_LEAF_STEPS).then_some((d, pos.x, pos.y, pos.z))
            })
            .max();
        let Some((_, x, y, z)) = worst else {
            break;
        };
        let orphan = IVec3::new(x, y, z);
        let Some(path) = path_to_log(orphan, &logs, low, high) else {
            break;
        };
        // `path` = [orphan, c1, ..., ck] où `ck` touche une bûche. Les `j` premières cases restent
        // (ou deviennent) des feuilles, le reste devient une branche de bois qui touche le tronc.
        let k = path.len() - 1;
        let j = k.min(MAX_LEAF_STEPS as usize);
        let leaf_block = leaves[&orphan];
        for (i, &pos) in path.iter().enumerate().skip(1) {
            if i < j {
                if let std::collections::hash_map::Entry::Vacant(slot) = leaves.entry(pos) {
                    slot.insert(leaf_block);
                    added.push((pos, leaf_block, Part::Leaves));
                }
            } else {
                leaves.remove(&pos);
                logs.insert(pos);
                added.push((pos, log_block, Part::Log));
            }
        }
    }
    // Les bûches ajoutées passent après tout le reste : elles remplacent les feuilles qu'elles croisent.
    parts.extend(added);
}

/// Pour chaque feuille atteignable, le nombre de pas (à travers des feuilles) jusqu'à une bûche.
/// Un parcours en largeur qui part de toutes les bûches à la fois.
fn leaf_distances(logs: &HashSet<IVec3>, leaves: &HashMap<IVec3, BlockId>) -> HashMap<IVec3, i32> {
    let mut distance: HashMap<IVec3, i32> = HashMap::default();
    let mut queue: VecDeque<IVec3> = VecDeque::new();
    // Les feuilles collées à du bois sont à 1 pas.
    for &log in logs {
        for dir in DIRECTIONS {
            let next = log + dir;
            if leaves.contains_key(&next) && !distance.contains_key(&next) {
                distance.insert(next, 1);
                queue.push_back(next);
            }
        }
    }
    while let Some(pos) = queue.pop_front() {
        let d = distance[&pos];
        for dir in DIRECTIONS {
            let next = pos + dir;
            if leaves.contains_key(&next) && !distance.contains_key(&next) {
                distance.insert(next, d + 1);
                queue.push_back(next);
            }
        }
    }
    distance
}

/// Le plus court chemin de `from` à une case voisine d'une bûche, à travers n'importe quelle case
/// (feuille ou air) de la boîte `low..=high` qui n'est pas déjà une bûche.
fn path_to_log(from: IVec3, logs: &HashSet<IVec3>, low: IVec3, high: IVec3) -> Option<Vec<IVec3>> {
    let mut parent: HashMap<IVec3, IVec3> = HashMap::default();
    let mut queue = VecDeque::from([from]);
    let mut seen = HashSet::from_iter([from]);
    while let Some(pos) = queue.pop_front() {
        if DIRECTIONS.iter().any(|&d| logs.contains(&(pos + d))) {
            let mut path = vec![pos];
            let mut current = pos;
            while let Some(&before) = parent.get(&current) {
                path.push(before);
                current = before;
            }
            path.reverse();
            return Some(path);
        }
        for dir in DIRECTIONS {
            let next = pos + dir;
            let inside = next.cmpge(low).all() && next.cmple(high).all();
            if inside && !logs.contains(&next) && seen.insert(next) {
                parent.insert(next, pos);
                queue.push_back(next);
            }
        }
    }
    None
}
