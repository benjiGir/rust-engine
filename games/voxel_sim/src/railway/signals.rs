//! La **circulation** de la grande voie : qui occupe quel canton, ce que les trains en horaire
//! réservent devant eux, et la couleur des signaux.
//!
//! Un train en horaire ne passe un signal que si le canton qui suit est libre. Les trains conduits
//! à la main occupent la voie sans obéir aux signaux. Sans signal, il n'y a qu'un canton, et rien
//! ne retient personne.

use std::collections::{HashMap, HashSet};

use engine_voxel::{CantonId, Cantons, CarEnd, GridId, SubGrids, TrackRun};
use glam::IVec3;

use super::{Railway, driving};
use crate::server::VoxelServer;

/// Tous les combien de pas les signaux changent de couleur.
const LIGHTS: u64 = 10;
/// Le suffixe du bloc d'un signal fermé.
const CLOSED: &str = "_stop";

/// Les cantons occupés et réservés, d'un pas à l'autre.
#[derive(Debug, Default)]
pub(crate) struct Traffic {
    cantons: Cantons,
    /// La version de la carte d'où viennent les cantons.
    revision: Option<u64>,
    /// Les trains présents dans chaque canton.
    occupied: HashMap<CantonId, Vec<u32>>,
    /// Ce que chaque train en horaire a réservé devant lui, à ce pas et au précédent.
    claims: HashMap<CantonId, u32>,
    previous: HashMap<CantonId, u32>,
}

/// Le numéro d'un train : le plus petit de ses voitures.
pub(crate) fn train_number(grids: &SubGrids, car: GridId) -> u32 {
    driving::train_of(grids, car)
        .cars
        .iter()
        .map(|c| c.0.0)
        .min()
        .unwrap_or(car.0)
}

impl Traffic {
    /// Un nouveau pas : relit les cantons si la voie a changé, et où sont les trains.
    pub fn survey(&mut self, revision: u64, cantons: impl FnOnce() -> Cantons, grids: &SubGrids) {
        if self.revision != Some(revision) {
            self.cantons = cantons();
            self.revision = Some(revision);
            self.claims.clear();
        }
        self.previous = std::mem::take(&mut self.claims);
        self.occupied.clear();
        for id in grids.ids() {
            let Some(grid) = grids.get(id).map(std::cell::RefCell::borrow) else {
                continue;
            };
            let Some(car) = grid.rail.as_ref() else {
                continue;
            };
            let number = train_number(grids, id);
            // Entre deux voitures attelées, la voie est occupée aussi.
            let reach = |front| {
                grids
                    .couplings
                    .at(CarEnd { car: id, front })
                    .map_or(0.0, |(_, reach)| reach)
            };
            for run in car.covered(reach(false), reach(true)) {
                if let Some(canton) = self.cantons.of(run) {
                    let present = self.occupied.entry(canton).or_default();
                    if !present.contains(&number) {
                        present.push(number);
                    }
                }
            }
        }
    }

    /// Le morceau est-il dans un canton où se trouve un autre train que `train` (et pas lui) ?
    pub fn held_by_others(&self, train: u32, run: &TrackRun) -> bool {
        self.cantons
            .of(run)
            .and_then(|canton| self.occupied.get(&canton))
            .is_some_and(|present| !present.contains(&train))
    }

    /// Le train `train`, dont le bogie de tête a parcouru `done` blocs du premier morceau de
    /// `path`, réserve les cantons libres jusqu'à `look` blocs devant lui. Renvoie la distance
    /// jusqu'au signal où il doit s'arrêter, s'il y en a un.
    pub fn clearance(
        &mut self,
        train: u32,
        path: &[TrackRun],
        done: f32,
        look: f32,
    ) -> Option<f32> {
        let mut start = -done;
        // Le milieu du dernier signal rencontré : là où l'on peut attendre.
        let mut gate = None;
        for run in path {
            if start > look {
                break;
            }
            let length = run.length();
            match self.cantons.of(run) {
                None if run.link.is_none() => gate = Some(start + length / 2.0),
                None => {}
                Some(canton) => {
                    let inside = self.occupied.get(&canton);
                    let mine = inside.is_some_and(|p| p.contains(&train));
                    if !mine {
                        let other = |held: &HashMap<CantonId, u32>| {
                            held.get(&canton).is_some_and(|&t| t != train)
                        };
                        let taken = inside.is_some_and(|p| !p.is_empty())
                            || other(&self.claims)
                            || other(&self.previous);
                        // Le signal déjà dépassé ne retient plus.
                        match gate.filter(|&g: &f32| g > -0.05) {
                            Some(stop) if taken => return Some(stop.max(0.0)),
                            _ => {
                                self.claims.insert(canton, train);
                            }
                        }
                    }
                }
            }
            start += length;
        }
        None
    }

    /// Un des cantons qui touchent le tronçon `cell` est-il occupé ou réservé ?
    fn busy(&self, cell: IVec3) -> bool {
        let around: HashSet<CantonId> = self.cantons.around(cell).collect();
        around
            .iter()
            .any(|canton| self.occupied.contains_key(canton) || self.claims.contains_key(canton))
    }
}

impl VoxelServer {
    /// De temps en temps : chaque signal chargé prend la couleur de sa voie.
    pub(crate) fn light_signals(&mut self) {
        if !self.sim_step.is_multiple_of(LIGHTS) {
            return;
        }
        let changes: Vec<(IVec3, engine_voxel::BlockId)> = {
            let streamer = self.streamer();
            let Some(railway) = self.ecs.get_resource::<Railway>() else {
                return;
            };
            railway
                .atlas
                .signals()
                .filter_map(|signal| {
                    let block = streamer.world().block(signal);
                    let def = self.registry.def(block);
                    if def.behavior.as_deref() != Some(engine_voxel::TRACK_SIGNAL) {
                        return None;
                    }
                    let busy = railway
                        .atlas
                        .platform(&streamer, signal)
                        .is_some_and(|cell| railway.traffic.busy(cell));
                    let open = def.key.strip_suffix(CLOSED).unwrap_or(&def.key);
                    let wanted = if busy {
                        self.registry.id(&format!("{open}{CLOSED}"))
                    } else {
                        self.registry.id(open)
                    }?;
                    (wanted != block).then_some((signal, wanted))
                })
                .collect()
        };
        for (pos, block) in changes {
            self.edit(pos, block);
        }
    }
}
