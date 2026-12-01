//! Les **cantons** de la grande voie : les signaux la découpent en parties où un seul train en
//! horaire s'engage à la fois.
//!
//! Le tronçon d'un signal est une **frontière** : il n'est d'aucun canton, et tout ce qui se
//! rejoint sans passer par une frontière fait un seul canton.

use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};

use super::Heading;
use super::route::{Run, Section};

/// Un canton, désigné par deux cases : la plus petite de ses tronçons, deux fois ; ou les deux
/// frontières qu'une liaison relie sans rien entre elles.
pub type CantonId = [IVec3; 2];

#[derive(Debug, Clone, Default)]
pub struct Cantons {
    sections: FxHashMap<IVec3, CantonId>,
    /// Les passages d'un tronçon à un autre, notés avec la plus petite case d'abord.
    edges: FxHashMap<[IVec3; 2], CantonId>,
}

fn earlier(a: IVec3, b: IVec3) -> bool {
    a.to_array() < b.to_array()
}

fn edge(a: IVec3, b: IVec3) -> [IVec3; 2] {
    if earlier(a, b) { [a, b] } else { [b, a] }
}

/// Les tronçons qu'on atteint depuis celui en `cell` : posés à côté dans le même axe, ou liés.
fn neighbours(sections: &FxHashMap<IVec3, Section>, cell: IVec3) -> Vec<IVec3> {
    let Some(section) = sections.get(&cell) else {
        return Vec::new();
    };
    let along = Heading::new(section.axis);
    let beside = [along, along.back()].into_iter().filter_map(|end| {
        let next = cell + end.step();
        let other = sections.get(&next)?;
        (other.axis == section.axis && other.narrow == section.narrow).then_some(next)
    });
    let linked = section.links.iter().filter_map(|link| {
        let next = cell + link.other();
        let other = sections.get(&next)?;
        (other.links.contains(&link.mirrored()) && other.narrow == section.narrow).then_some(next)
    });
    beside.chain(linked).collect()
}

impl Cantons {
    /// Découpe la voie `sections` aux tronçons `boundaries`.
    pub fn build(sections: &FxHashMap<IVec3, Section>, boundaries: &FxHashSet<IVec3>) -> Self {
        let mut cantons = Self::default();
        // Dans l'ordre des cases : le premier tronçon atteint nomme le canton.
        let mut cells: Vec<IVec3> = sections.keys().copied().collect();
        cells.sort_unstable_by_key(IVec3::to_array);
        for &first in &cells {
            if boundaries.contains(&first) || cantons.sections.contains_key(&first) {
                continue;
            }
            let id = [first, first];
            cantons.sections.insert(first, id);
            let mut open = vec![first];
            while let Some(cell) = open.pop() {
                for next in neighbours(sections, cell) {
                    cantons.edges.insert(edge(cell, next), id);
                    if !boundaries.contains(&next) && cantons.sections.insert(next, id).is_none() {
                        open.push(next);
                    }
                }
            }
        }
        for &cell in cells.iter().filter(|c| boundaries.contains(c)) {
            for next in neighbours(sections, cell) {
                let key = edge(cell, next);
                cantons.edges.entry(key).or_insert(key);
            }
        }
        cantons
    }

    /// Le canton du morceau de route `run` (`None` : le tronçon d'un signal, ou une voie
    /// inconnue).
    pub fn of(&self, run: &Run) -> Option<CantonId> {
        match run.link {
            Some(link) => self
                .edges
                .get(&edge(run.cell, run.cell + link.other()))
                .copied(),
            None => self.sections.get(&run.cell).copied(),
        }
    }

    /// Les cantons qui touchent le tronçon en `cell`.
    pub fn around(&self, cell: IVec3) -> impl Iterator<Item = CantonId> + '_ {
        self.edges
            .iter()
            .filter(move |(ends, _)| ends.contains(&cell))
            .map(|(_, &id)| id)
    }
}
