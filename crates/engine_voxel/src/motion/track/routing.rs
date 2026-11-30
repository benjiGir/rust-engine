//! Chercher un **chemin** sur la grande voie : du bogie de tête d'un train jusqu'au milieu d'un
//! des tronçons visés, le plus court, en passant les aiguillages comme il faut.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use glam::IVec3;
use rustc_hash::FxHashSet;

use super::TrackLink;
use super::route::{Run, Sections};

/// Le plus long chemin cherché, en blocs.
pub const MAX_ROUTE: f32 = 4096.0;
/// De combien un bogie peut avoir dépassé le milieu de son but en y étant encore.
const OVERSHOOT: f32 = 0.05;

/// Un chemin calculé, suivi morceau par morceau.
#[derive(Debug, Clone, PartialEq)]
pub struct TrackRoute {
    /// Les morceaux, dans le sens de la marche ; le dernier est le tronçon visé.
    runs: Vec<Run>,
    /// Le morceau où le bogie de tête a été vu pour la dernière fois.
    at: usize,
    /// La distance qui restait à parcourir au départ.
    pub length: f32,
}

impl TrackRoute {
    /// Les morceaux qui restent, à partir de celui du bogie de tête.
    pub fn ahead(&self) -> &[Run] {
        &self.runs[self.at..]
    }

    /// Le tronçon où le chemin mène.
    pub fn goal(&self) -> IVec3 {
        self.runs.last().map_or(IVec3::ZERO, |run| run.cell)
    }

    /// Le bogie de tête est sur `run`, dont `done` blocs sont parcourus : ce qui reste jusqu'au
    /// but. `None` : il a quitté le chemin.
    pub fn follow(&mut self, run: &Run, done: f32) -> Option<f32> {
        let found = self.ahead().iter().position(|r| r.same_way(run))?;
        self.at += found;
        let ahead = self.ahead();
        let Some((last, before)) = ahead.split_last() else {
            return Some(0.0);
        };
        let whole: f32 = before.iter().map(Run::length).sum();
        Some((whole + last.length() / 2.0 - done).max(0.0))
    }
}

/// Le même morceau parcouru dans le même sens a la même clé, de quelque bout qu'on le note.
fn key(run: &Run) -> (IVec3, Option<TrackLink>, bool) {
    match run.link {
        Some(link) if !run.forward => (run.cell + link.other(), Some(link.mirrored()), true),
        link => (run.cell, link, run.forward),
    }
}

/// Le chemin le plus court depuis `start`, dont `done` blocs sont déjà parcourus, jusqu'au milieu
/// d'un des tronçons `goals`, sans emprunter les morceaux que `avoid` refuse.
pub fn find_route(
    start: Run,
    done: f32,
    goals: &[IVec3],
    sections: Sections,
    avoid: &dyn Fn(&Run) -> bool,
) -> Option<TrackRoute> {
    let is_goal = |run: &Run| run.link.is_none() && goals.contains(&run.cell);
    let half = start.length() / 2.0;
    if is_goal(&start) && done <= half + OVERSHOOT {
        return Some(TrackRoute {
            runs: vec![start],
            at: 0,
            length: (half - done).max(0.0),
        });
    }
    // Chaque morceau atteint, avec celui d'où l'on vient ; le départ est le premier.
    let mut reached: Vec<(Run, usize)> = vec![(start, 0)];
    let mut open = BinaryHeap::new();
    // Le départ n'est pas marqué : une boucle peut y revenir.
    let mut seen = FxHashSet::default();
    let millimetres = |blocks: f32| (blocks * 1000.0) as u64;
    let expand = |from: usize,
                  end: f32,
                  reached: &mut Vec<(Run, usize)>,
                  open: &mut BinaryHeap<Reverse<(u64, usize)>>| {
        if end > MAX_ROUTE {
            return;
        }
        let ways = reached[from].0.onward(sections);
        for way in ways.into_iter().filter(|way| !avoid(&way.run)) {
            reached.push((way.run, from));
            open.push(Reverse((millimetres(end), reached.len() - 1)));
        }
    };
    expand(0, (start.length() - done).max(0.0), &mut reached, &mut open);
    while let Some(Reverse((travelled, index))) = open.pop() {
        let run = reached[index].0;
        if !seen.insert(key(&run)) {
            continue;
        }
        let travelled = travelled as f32 / 1000.0;
        if is_goal(&run) {
            let mut runs = vec![run];
            let mut at = index;
            while at != 0 {
                at = reached[at].1;
                runs.push(reached[at].0);
            }
            runs.reverse();
            return Some(TrackRoute {
                runs,
                at: 0,
                length: travelled + run.length() / 2.0,
            });
        }
        expand(index, travelled + run.length(), &mut reached, &mut open);
    }
    None
}
