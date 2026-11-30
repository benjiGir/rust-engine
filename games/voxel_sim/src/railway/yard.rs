//! Le montage : poser un bogie sur la voie, assembler une voiture au poste, la démonter.

use engine_voxel::{BOGIE, GridId, RAILYARD, TRAIN_CONTROLS};
use glam::{IVec3, Vec3};

use super::{Railway, driving};
use crate::server::VoxelServer;
use crate::vehicles::ships::terrain_blocks;

/// Jusqu'où le poste de montage cherche un bogie, à plat et en hauteur.
const REACH: i32 = 12;
const HEIGHT: i32 = 3;

/// Ce que le poste de montage trouve de plus proche.
enum Found {
    /// Un bogie posé dans le monde.
    Bogie(IVec3),
    /// Une voiture assemblée.
    Car(GridId),
}

impl VoxelServer {
    /// Un clic droit avec un bogie en main : il se pose sur la voie visée, et nulle part
    /// ailleurs.
    pub fn use_bogie(&mut self) -> bool {
        let held = self.players.me().inventory.selected_item();
        let Some((item, bogie)) = held.and_then(|item| {
            let block = self.content.items.get(item).block?;
            (self.registry.def(block).behavior.as_deref() == Some(BOGIE)).then_some((item, block))
        }) else {
            return false;
        };
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if engine_voxel::track_axis(&self.registry, block).is_none() {
            self.toast("Un bogie se pose sur un tronçon de grande voie");
            return true;
        }
        let above = hit.block_pos + IVec3::Y;
        let player = self.players.current_id();
        if !self.streamer().world().block(above).is_air()
            || !self.edit_by(above, bogie, Some(player))
        {
            self.toast("Pas de place au-dessus de la voie");
            return true;
        }
        self.players.me_mut().inventory.remove(item, 1);
        self.punch();
        self.sound("core:place_hard");
        true
    }

    /// Ce qu'il y a de plus proche du poste `post` : un bogie libre ou une voiture.
    fn nearest_work(&self, post: IVec3) -> Option<Found> {
        let from = post.as_vec3() + Vec3::splat(0.5);
        let mut best: Option<(f32, Found)> = None;
        let mut offer = |distance: f32, found: Found| {
            if best.as_ref().is_none_or(|(known, _)| distance < *known) {
                best = Some((distance, found));
            }
        };
        {
            let streamer = self.streamer();
            for x in -REACH..=REACH {
                for y in -HEIGHT..=HEIGHT {
                    for z in -REACH..=REACH {
                        let cell = post + IVec3::new(x, y, z);
                        let block = streamer.world().block(cell);
                        if self.registry.def(block).behavior.as_deref() == Some(BOGIE) {
                            let at = cell.as_vec3() + Vec3::splat(0.5);
                            offer(at.distance(from), Found::Bogie(cell));
                        }
                    }
                }
            }
        }
        let subs = self.mods.subgrids.borrow();
        for id in subs.ids() {
            let grid = subs.get(id).expect("identifiant connu").borrow();
            if grid.rail.is_none() {
                continue;
            }
            for cell in grid.cells() {
                let def = self.registry.def(grid.world().block(cell));
                if def.behavior.as_deref() != Some(BOGIE) {
                    continue;
                }
                let at = grid.cell_center_in_world(cell);
                let off = (at - from).abs();
                if off.x.max(off.z) <= REACH as f32 && off.y <= HEIGHT as f32 + 1.0 {
                    offer(at.distance(from), Found::Car(id));
                }
            }
        }
        best.map(|(_, found)| found)
    }

    /// Un clic droit sur un poste de montage : assembler la voiture du bogie le plus proche, ou
    /// démonter la voiture arrêtée là.
    pub fn use_railyard(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if self.registry.def(block).behavior.as_deref() != Some(RAILYARD) {
            return false;
        }
        self.punch();
        match self.nearest_work(hit.block_pos) {
            None => self.toast("Aucun bogie à portée : pose un bogie sur la voie et bâtis autour"),
            Some(Found::Bogie(seed)) => match self.assemble_train(seed) {
                Ok(id) => {
                    let (blocks, drivable) = self.describe_car(id);
                    let advice = if drivable {
                        ""
                    } else {
                        " : sans poste de conduite, elle ne roulera pas"
                    };
                    self.toast(&format!("Voiture assemblée ({blocks} blocs){advice}"));
                    self.sound("core:place_hard");
                }
                Err(error) => self.toast(&error),
            },
            Some(Found::Car(id)) => match self.dismantle_train(id) {
                Ok(blocks) => {
                    self.toast(&format!("Voiture démontée ({blocks} blocs)"));
                    self.sound("core:place_hard");
                }
                Err(error) => self.toast(&error),
            },
        }
        true
    }

    /// Le nombre de blocs d'une voiture, et si elle a un poste de conduite.
    fn describe_car(&self, id: GridId) -> (usize, bool) {
        let subs = self.mods.subgrids.borrow();
        subs.get(id).map_or((0, false), |grid| {
            let grid = grid.borrow();
            let drivable = grid.cells().any(|cell| {
                let def = self.registry.def(grid.world().block(cell));
                def.behavior.as_deref() == Some(TRAIN_CONTROLS)
            });
            (grid.len(), drivable)
        })
    }

    /// Assemble la voiture bâtie autour du bogie en `seed`.
    pub fn assemble_train(&mut self, seed: IVec3) -> Result<GridId, String> {
        let terrain = terrain_blocks(&self.registry);
        let shared = self.mods.subgrids.clone();
        let id = engine_voxel::assemble_car(
            &mut self.streamer_mut(),
            &mut shared.borrow_mut(),
            seed,
            &|b| terrain.contains(&b),
        )
        .map_err(|e| e.to_string())?;
        self.wake_grid(id);
        Ok(id)
    }

    /// Repose en blocs la voiture `id`, arrêtée sur des tronçons droits.
    pub fn dismantle_train(&mut self, id: GridId) -> Result<usize, String> {
        let shared = self.mods.subgrids.clone();
        {
            let subs = shared.borrow();
            let train = driving::train_of(&subs, id);
            if driving::train_speed(&subs, &train) != 0.0 {
                return Err("Arrête d'abord le train".to_string());
            }
            let mut grid = subs
                .get(id)
                .ok_or_else(|| "structure inconnue".to_string())?
                .borrow_mut();
            let streamer = self.streamer();
            let sections = |cell| engine_voxel::section_at(&streamer, cell);
            if !engine_voxel::dock_car(&mut grid, &sections) {
                return Err(
                    "Pour la démonter, arrête ses bogies sur des tronçons droits, \
                            à plat et dans l'axe où elle a été montée"
                        .to_string(),
                );
            }
        }
        let driver = self
            .ecs
            .get_resource::<Railway>()
            .and_then(|r| r.drivers.get(&id).map(|d| d.player));
        let blocks = self.land_grid(id)?;
        // Démontée, elle laisse ses voisines et rend son horaire.
        shared.borrow_mut().couplings.forget(id);
        self.take_timetable(id);
        if let Some(player) = driver {
            self.release_controls(player);
        }
        Ok(blocks)
    }
}
