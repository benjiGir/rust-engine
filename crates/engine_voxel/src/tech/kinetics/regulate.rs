//! Les **régulateurs d'allure** : chacun lie deux réseaux. Celui de son entrée le porte comme une
//! pièce ordinaire ; celui de sa sortie tourne à la vitesse choisie, dans le sens de l'entrée, et
//! sa demande retombe sur l'entrée. Les réseaux se calculent donc dans l'ordre de la chaîne : la
//! demande de l'aval vers l'amont, puis la vitesse de l'amont vers l'aval.

use std::collections::VecDeque;

use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use super::def::normal;
use super::{EPSILON, Kinetics, MAX_SPEED, survey};
use crate::grid::{GridPos, Grids};

/// Le régulateur qui entraîne un réseau.
#[derive(Debug, Clone, Copy)]
pub(super) struct Feed {
    /// Le réseau de son entrée.
    pub source: u32,
    /// Le rapport du régulateur dans ce réseau : son signe donne le sens.
    pub input_ratio: f32,
    /// La vitesse qu'aurait une pièce de rapport 1 du réseau entraîné quand l'entrée tourne dans
    /// le sens positif ; 0 quand la vitesse choisie est nulle.
    pub nominal: f32,
}

/// Ce qu'un réseau doit à ses régulateurs.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct Linked {
    pub feed: Option<Feed>,
    /// Deux régulateurs sur la même sortie, ou une boucle : rien ne peut tourner.
    pub stuck: bool,
    /// Ce que demandent les réseaux que ses régulateurs entraînent.
    pub load: f32,
}

/// L'ordre des réseaux et leurs liens. `None` sans aucun régulateur : chacun se calcule seul.
pub(super) fn plan(kinetics: &Kinetics, grids: Grids) -> Option<(Vec<u32>, HashMap<u32, Linked>)> {
    if kinetics
        .networks
        .values()
        .all(|net| net.regulators.is_empty())
    {
        return None;
    }
    let mut links: HashMap<u32, Linked> = HashMap::default();
    let mut outputs: HashMap<u32, Vec<u32>> = HashMap::default();
    for (&id, net) in &kinetics.networks {
        let Some(cell) = grids.get(net.grid) else {
            continue;
        };
        let grid = cell.borrow();
        for regulator in &net.regulators {
            let next = regulator.pos + normal(regulator.out);
            let Some(&(fed, member)) = kinetics.index.get(&GridPos::new(net.grid, next)) else {
                continue;
            };
            let Some(part) = kinetics.part(grid.block(next)) else {
                continue;
            };
            let theirs = part.ports.shafts[regulator.out.opposite() as usize];
            if theirs == 0 || part.channel != regulator.channel {
                continue;
            }
            let Some(ratio) = kinetics
                .networks
                .get(&fed)
                .and_then(|n| n.members.get(member as usize))
                .map(|m| m.1)
            else {
                continue;
            };
            let target = grid
                .block_entity(regulator.pos)
                .and_then(|b| b.caps.as_ref()?.kinetic.as_ref())
                .map_or(0.0, |k| k.speed.abs().min(MAX_SPEED));
            outputs.entry(id).or_default().push(fed);
            let link = links.entry(fed).or_default();
            link.stuck |= link.feed.is_some();
            link.feed = Some(Feed {
                source: id,
                input_ratio: regulator.ratio,
                nominal: target / (f32::from(theirs) * ratio),
            });
        }
    }

    // L'ordre de la chaîne (Kahn) : un réseau passe après tous ceux qui l'entraînent.
    let mut waiting: HashMap<u32, usize> = HashMap::default();
    for fed in outputs.values().flatten() {
        *waiting.entry(*fed).or_default() += 1;
    }
    let mut ready: VecDeque<u32> = kinetics
        .networks
        .keys()
        .copied()
        .filter(|id| !waiting.contains_key(id))
        .collect();
    let mut order = Vec::with_capacity(kinetics.networks.len());
    while let Some(id) = ready.pop_front() {
        order.push(id);
        for fed in outputs.get(&id).into_iter().flatten() {
            if let Some(count) = waiting.get_mut(fed) {
                *count -= 1;
                if *count == 0 {
                    ready.push_back(*fed);
                }
            }
        }
    }
    // Ceux qui restent sont pris dans une boucle, ou en aval d'une boucle.
    let ordered: HashSet<u32> = order.iter().copied().collect();
    for &id in kinetics.networks.keys() {
        if !ordered.contains(&id) {
            links.entry(id).or_default().stuck = true;
            order.push(id);
        }
    }

    // La demande remonte la chaîne, du dernier réseau au premier.
    for id in order.iter().rev() {
        let Some(&Linked {
            feed: Some(feed),
            stuck: false,
            load,
        }) = links.get(id)
        else {
            continue;
        };
        let Some(net) = kinetics.networks.get(id) else {
            continue;
        };
        let Some(cell) = grids.get(net.grid) else {
            continue;
        };
        let survey = survey(&*cell.borrow(), net);
        let blocked = net.incoherent
            || survey.forward
            || survey.backward
            || feed.nominal.abs() * net.max_ratio > MAX_SPEED + EPSILON;
        if !blocked && feed.nominal != 0.0 {
            links.entry(feed.source).or_default().load += survey.demand(feed.nominal) + load;
        }
    }
    Some((order, links))
}
