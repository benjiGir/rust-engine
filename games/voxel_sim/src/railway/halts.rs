//! Les **panneaux de gare** de la grande voie : tenir la carte des voies, nommer les panneaux, et
//! leur écran.

use engine_voxel::{
    BlockAccess, HALT, TRACK, TRACK_SIGNAL, clean_station_name, received_power, station_name,
};
use glam::IVec3;

use super::{Railway, schedule};
use crate::server::VoxelServer;
use crate::server::screens::Screen;
use crate::vehicles::trains::play::StationView;
use crate::vehicles::trains::route_of;

/// Tous les combien de pas la carte relit la voie chargée (deux secondes).
const CHECK: u64 = 120;

impl VoxelServer {
    /// À chaque pas : apprendre les voies des chunks qui viennent de se charger, et de temps en
    /// temps relire tout ce qui est chargé (voies posées ou cassées depuis).
    pub(crate) fn tend_tracks(&mut self, loaded: &[IVec3]) {
        let check = self.sim_step.is_multiple_of(CHECK);
        if loaded.is_empty() && !check {
            return;
        }
        let cells: Vec<IVec3> = {
            let streamer = self.streamer();
            let Some(railway) = self.ecs.get_resource::<Railway>() else {
                return;
            };
            let mut cells: Vec<IVec3> = loaded.to_vec();
            if check {
                cells.extend(streamer.block_entity_cells());
                cells.extend(railway.atlas.cells());
            }
            cells
                .into_iter()
                .filter(|&cell| {
                    let def = self.registry.def(streamer.world().block(cell));
                    matches!(def.behavior.as_deref(), Some(TRACK | HALT | TRACK_SIGNAL))
                        || railway.atlas.knows(cell)
                })
                .collect()
        };
        for cell in cells {
            self.observe_track(cell);
        }
    }

    /// La case `pos` a pu changer (voie ou panneau de gare) : la carte la relit, et un panneau
    /// neuf reçoit un nom.
    pub(crate) fn observe_track(&mut self, pos: IVec3) {
        let shared = self.world.clone();
        let mut streamer = shared.borrow_mut();
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        if !streamer.is_generated(engine_voxel::World::chunk_containing(pos.as_vec3())) {
            return;
        }
        let block = streamer.world().block(pos);
        let halt = self.registry.def(block).behavior.as_deref() == Some(HALT);
        if halt && station_name(&*streamer, pos).is_empty() {
            // Le premier numéro libre.
            let used = railway.atlas.halt_names();
            let name = (1..)
                .map(|n| format!("Gare {n}"))
                .find(|n| !used.contains(n))
                .unwrap_or_default();
            if let Some(entity) = streamer.ensure_block_entity(pos) {
                entity.data = name.into_bytes();
            }
        }
        railway.atlas.observe(&streamer, pos);
    }

    /// Un clic droit sur un panneau de gare : son écran.
    pub fn use_halt(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if self.registry.def(block).behavior.as_deref() != Some(HALT) {
            return false;
        }
        self.observe_track(hit.block_pos);
        self.punch();
        self.open_screen(Screen::Halt(hit.block_pos));
        true
    }

    pub fn halt_view(&self, pos: IVec3) -> Option<StationView> {
        let streamer = self.streamer();
        let block = streamer.world().block(pos);
        if self.registry.def(block).behavior.as_deref() != Some(HALT) {
            return None;
        }
        let name = station_name(&*streamer, pos);
        let railway = self.ecs.get_resource::<Railway>()?;
        let (mut at_platform, mut expected) = (Vec::new(), Vec::new());
        for (&car, timetable) in &railway.timetables {
            let route = route_of(timetable.sheet.damage);
            let Some(stop) = route.stops.get(timetable.stop % route.stops.len().max(1)) else {
                continue;
            };
            if stop.station != name {
                continue;
            }
            if timetable.waited.is_some() {
                let when = schedule::departure_label(stop.departure);
                at_platform.push(format!("Train n° {car}, départ {when}"));
            } else {
                expected.push(format!(
                    "Train n° {car} : {}",
                    schedule::status_line(timetable)
                ));
            }
        }
        Some(StationView {
            on_track: railway.atlas.platform(&streamer, pos).is_some(),
            name,
            at_platform,
            expected,
            powered: received_power(&*streamer, pos) > 0,
        })
    }

    /// Donne un nouveau nom au panneau en `pos` (les horaires désignent les gares par leur nom :
    /// deux gares de même nom sont deux quais au choix).
    pub fn rename_halt(&mut self, pos: IVec3, name: &str) {
        let name = clean_station_name(name);
        if name.is_empty() {
            return;
        }
        {
            let mut streamer = self.streamer_mut();
            let block = streamer.world().block(pos);
            if self.registry.def(block).behavior.as_deref() != Some(HALT) {
                return;
            }
            let Some(entity) = streamer.ensure_block_entity(pos) else {
                return;
            };
            entity.data = name.into_bytes();
        }
        self.observe_track(pos);
    }
}
