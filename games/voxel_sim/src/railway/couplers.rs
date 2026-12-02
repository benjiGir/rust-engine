//! Les **coupleurs de voie** : deux blocs posés près de la voie, qui attellent ou détachent un
//! train arrêté à leur hauteur dès qu'ils reçoivent un signal (levier, bouton, horloge, bras de
//! chargement qui a fini...), sans que personne ne touche la barre d'attelage.
//!
//! - le **coupleur** attelle un bout libre de voiture à la voiture la plus proche de ce côté ;
//! - le **découpleur** détache ce qui est attelé à ce bout.
//!
//! Un bout est « à leur hauteur » quand son bogie est sur le tronçon que le bloc a choisi (le plus
//! proche de lui, comme pour un signal), ou à un tronçon de là. Les règles sont celles de la barre
//! d'attelage ([`VoxelServer::hitch`]) : train arrêté, bogies à portée.

use engine_voxel::{CarEnd, received_power};
use glam::IVec3;

use super::Railway;
use crate::server::VoxelServer;

/// Le comportement du coupleur.
pub const TRACK_COUPLER: &str = "core:track_coupler";
/// Le comportement du découpleur.
pub const TRACK_UNCOUPLER: &str = "core:track_uncoupler";
/// Tous les combien de pas on regarde (un sixième de seconde).
const CHECK: u64 = 10;
/// Jusqu'où un bloc se trouve d'un bout de voiture, à plat, et de combien au-dessus de sa voie.
const REACH: i32 = 3;
const HEIGHT: i32 = 2;

impl VoxelServer {
    /// Un pas : les coupleurs alimentés agissent sur les voitures arrêtées près d'eux.
    pub(crate) fn update_couplers(&mut self) {
        if !self.sim_step.is_multiple_of(CHECK) {
            return;
        }
        for (end, cell, joined) in self.stopped_ends() {
            if self.coupler_at(cell, joined) {
                // Le résultat dit ce qui a été fait ou pourquoi non ; personne ne le lit ici.
                let _ = self.hitch(end);
            }
        }
    }

    /// Les bouts des voitures arrêtées : le bout, le tronçon de son bogie, et s'il est attelé.
    fn stopped_ends(&self) -> Vec<(CarEnd, IVec3, bool)> {
        let subs = self.mods.subgrids.borrow();
        let mut ends = Vec::new();
        for id in subs.ids() {
            let Some(grid) = subs.get(id).map(std::cell::RefCell::borrow) else {
                continue;
            };
            let Some(car) = grid.rail.as_ref().filter(|car| car.speed == 0.0) else {
                continue;
            };
            for front in [false, true] {
                let Some((run, _)) = car.head(front) else {
                    continue;
                };
                let end = CarEnd { car: id, front };
                ends.push((end, run.cell, subs.couplings.at(end).is_some()));
            }
        }
        ends
    }

    /// Un coupleur alimenté (ou, si `joined`, un découpleur) agit-il sur le tronçon `cell` ?
    fn coupler_at(&self, cell: IVec3, joined: bool) -> bool {
        let wanted = if joined {
            TRACK_UNCOUPLER
        } else {
            TRACK_COUPLER
        };
        let streamer = self.streamer();
        let Some(railway) = self.ecs.get_resource::<Railway>() else {
            return false;
        };
        for y in 0..=HEIGHT {
            for x in -REACH..=REACH {
                for z in -REACH..=REACH {
                    let pos = cell + IVec3::new(x, y, z);
                    let block = streamer.world().block(pos);
                    if self.registry.def(block).behavior.as_deref() != Some(wanted)
                        || received_power(&*streamer, pos) == 0
                    {
                        continue;
                    }
                    let near = railway
                        .atlas
                        .platform(&streamer, pos)
                        .is_some_and(|track| (track - cell).abs().max_element() <= 1);
                    if near {
                        return true;
                    }
                }
            }
        }
        false
    }
}
