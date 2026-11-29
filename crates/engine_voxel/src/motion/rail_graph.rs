//! La voie vue comme un réseau : par où un train peut passer, quel chemin mène à un rail donné,
//! et quels morceaux de voie les sémaphores séparent (les **cantons**).
//!
//! Tout se calcule avec une fonction `rails(pos)` qui dit quel rail se trouve à une position :
//! le monde chargé, ou la carte retenue des rails (voir `rail_atlas.rs`).
//!
//! # Les aiguillages
//!
//! Un rail ordinaire avec trois voisins ou plus peut prendre deux formes : tout droit, ou le
//! virage vers sa branche (voir `rails::choose_shape`). Le chemin cherche à travers les deux et
//! note, pour chaque aiguillage traversé, la position qu'il lui faut.

use std::collections::VecDeque;

use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};

use super::rails::{Rail, RailEnd, RailShape, SIDES, choose_shape, links};

/// Au plus ce nombre de rails explorés par une recherche.
pub const SEARCH_LIMIT: usize = 20_000;

/// Les formes `[droite, virage]` d'un aiguillage, ou `None` si ce rail n'en est pas un.
pub fn switch_shapes(
    pos: IVec3,
    rail: Rail,
    rails: &dyn Fn(IVec3) -> Option<Rail>,
) -> Option<[RailShape; 2]> {
    if !rail.kind.curves() {
        return None;
    }
    let links = links(pos, rails);
    if links.iter().flatten().count() < 3 {
        return None;
    }
    let straight = choose_shape(rail.kind, links, false, rail.shape);
    let curved = choose_shape(rail.kind, links, true, rail.shape);
    (straight != curved).then_some([straight, curved])
}

/// Les formes que ce rail peut prendre, avec la position d'aiguillage de chacune (`None` : ce
/// n'est pas un aiguillage, sa forme est fixe).
fn options(
    pos: IVec3,
    rail: Rail,
    rails: &dyn Fn(IVec3) -> Option<Rail>,
) -> [Option<(RailShape, Option<bool>)>; 2] {
    match switch_shapes(pos, rail, rails) {
        Some([straight, curved]) => [Some((straight, Some(false))), Some((curved, Some(true)))],
        None => [Some((rail.shape, None)), None],
    }
}

/// Le rail atteint en sortant de `pos` (de forme `shape`) par son extrémité `end` (0 ou 1) : sa
/// position et l'extrémité par laquelle on y entre. Un aiguillage compte avec ses deux formes.
pub fn next_rail(
    pos: IVec3,
    shape: RailShape,
    end: usize,
    rails: &dyn Fn(IVec3) -> Option<Rail>,
) -> Option<(IVec3, Rail, RailEnd)> {
    let out = shape.ends()[end];
    [0, 1, -1].into_iter().find_map(|k| {
        let next = pos + SIDES[out.side] + IVec3::Y * k;
        let rail = rails(next)?;
        let entry = RailEnd {
            side: (out.side + 2) % 4,
            rise: out.rise - k,
        };
        options(next, rail, rails)
            .into_iter()
            .flatten()
            .any(|(shape, _)| shape.ends().contains(&entry))
            .then_some((next, rail, entry))
    })
}

/// Un rail d'un chemin, et comment on le traverse.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PathRail {
    pub pos: IVec3,
    /// La forme qu'il doit avoir pour ce passage.
    pub shape: RailShape,
    /// L'extrémité d'entrée dans cette forme (0 : abscisse 0).
    pub entry: usize,
    /// Pour un aiguillage : la position voulue (`true` : le virage).
    pub switch: Option<bool>,
}

/// Une étape de la recherche : un rail et l'extrémité par laquelle on y est entré.
type State = (IVec3, usize, i32);

/// Le plus court chemin (en nombre de rails) depuis la sortie `exit` du rail `from` jusqu'à un
/// rail qui satisfait `goal`. Le rail de départ n'est pas dans le résultat, le rail d'arrivée si.
/// `None` : aucun chemin dans ce sens.
pub fn find_rail_path(
    from: IVec3,
    shape: RailShape,
    exit: usize,
    rails: &dyn Fn(IVec3) -> Option<Rail>,
    goal: &dyn Fn(IVec3) -> bool,
) -> Option<Vec<PathRail>> {
    // Chaque rail trouvé garde d'où l'on vient : le chemin se remonte à la fin.
    let mut found: Vec<(PathRail, Option<usize>)> = Vec::new();
    let mut seen: FxHashSet<State> = FxHashSet::default();
    let mut queue: VecDeque<usize> = VecDeque::new();
    let mut leave = |found: &mut Vec<(PathRail, Option<usize>)>,
                     queue: &mut VecDeque<usize>,
                     pos: IVec3,
                     shape: RailShape,
                     exit: usize,
                     parent: Option<usize>| {
        let Some((next, rail, entry)) = next_rail(pos, shape, exit, rails) else {
            return;
        };
        if !seen.insert((next, entry.side, entry.rise)) {
            return;
        }
        for (shape, switch) in options(next, rail, rails).into_iter().flatten() {
            if let Some(index) = shape.ends().iter().position(|e| *e == entry) {
                queue.push_back(found.len());
                found.push((
                    PathRail {
                        pos: next,
                        shape,
                        entry: index,
                        switch,
                    },
                    parent,
                ));
            }
        }
    };
    leave(&mut found, &mut queue, from, shape, exit, None);
    while let Some(index) = queue.pop_front() {
        let step = found[index].0;
        if goal(step.pos) {
            let mut path = Vec::new();
            let mut at = Some(index);
            while let Some(i) = at {
                path.push(found[i].0);
                at = found[i].1;
            }
            path.reverse();
            return Some(path);
        }
        if found.len() >= SEARCH_LIMIT {
            continue;
        }
        leave(
            &mut found,
            &mut queue,
            step.pos,
            step.shape,
            1 - step.entry,
            Some(index),
        );
    }
    None
}

/// Les rails reliés à `pos`, par toutes ses formes possibles.
pub fn neighbours(pos: IVec3, rails: &dyn Fn(IVec3) -> Option<Rail>) -> Vec<IVec3> {
    let Some(rail) = rails(pos) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for (shape, _) in options(pos, rail, rails).into_iter().flatten() {
        for end in 0..2 {
            if let Some((next, ..)) = next_rail(pos, shape, end, rails)
                && !out.contains(&next)
            {
                out.push(next);
            }
        }
    }
    out
}

/// Les cantons : le numéro du morceau de voie de chaque rail. Les rails `boundary` (ceux qu'un
/// sémaphore touche) n'appartiennent à aucun canton : ils les séparent.
pub fn cantons(
    all: impl IntoIterator<Item = IVec3>,
    rails: &dyn Fn(IVec3) -> Option<Rail>,
    boundary: &dyn Fn(IVec3) -> bool,
) -> FxHashMap<IVec3, u32> {
    let mut out: FxHashMap<IVec3, u32> = FxHashMap::default();
    let mut starts: Vec<IVec3> = all.into_iter().filter(|&p| !boundary(p)).collect();
    // Un ordre fixe : les mêmes numéros d'un calcul à l'autre tant que la voie ne change pas.
    starts.sort_by_key(|p| (p.x, p.y, p.z));
    let mut next = 0;
    for start in starts {
        if out.contains_key(&start) {
            continue;
        }
        out.insert(start, next);
        let mut todo = vec![start];
        while let Some(pos) = todo.pop() {
            for near in neighbours(pos, rails) {
                if !boundary(near) && !out.contains_key(&near) {
                    out.insert(near, next);
                    todo.push(near);
                }
            }
        }
        next += 1;
    }
    out
}

#[cfg(test)]
mod tests;
