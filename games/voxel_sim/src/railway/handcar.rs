//! La **draisine** : un petit véhicule à pédales qu'on pose directement sur la voie, sans bogie
//! à bâtir ni poste de montage.
//!
//! La draisine en main, un clic droit sur un tronçon droit (nord-sud ou est-ouest) bâtit une
//! voiture de trois blocs, dans le sens du regard : un bogie, une planche derrière lui où se
//! tenir, et le pupitre à pédales. On la mène comme un train, moins vite, et pédaler donne faim.
//! Accroupi, un clic droit sur son pupitre la reprend en main.

use engine_voxel::{BlockId, Consist, GridId, RAILYARD, SubGrid, SubGrids, TRACK, TRAIN_CONTROLS};
use glam::IVec3;

use super::{Railway, driving};
use crate::player::inventory::ItemStack;
use crate::player::players::PlayerId;
use crate::server::VoxelServer;
use crate::vehicles::ships::terrain_blocks;

/// La clé du pupitre à pédales, qui est aussi l'objet qu'on tient pour poser la draisine.
const HANDCAR: &str = "mecanique:handcar";
const BOGIE: &str = "mecanique:bogie";
const DECK: &str = "core:oak_planks";
/// La vitesse la plus grande à la force des jambes, en blocs par seconde.
pub(crate) const PEDAL_SPEED: f32 = 4.0;
/// La fatigue d'un bloc parcouru à pédales.
const PEDAL_EFFORT: f32 = 0.05;
/// Au plus ce nombre de blocs fait une draisine (au-delà, c'est une voiture bâtie).
const SIZE: usize = 3;

/// La voiture est-elle une draisine ?
fn is_handcar(grid: &SubGrid) -> bool {
    grid.len() <= SIZE
        && grid.cells().any(|cell| {
            let registry = grid.world().registry();
            registry.def(registry.base(grid.world().block(cell))).key == HANDCAR
        })
}

/// La vitesse `speed` du train, limitée s'il porte une draisine.
pub(crate) fn pedalled(grids: &SubGrids, train: &Consist, speed: f32) -> f32 {
    let slow = train
        .cars
        .iter()
        .any(|c| grids.get(c.0).is_some_and(|g| is_handcar(&g.borrow())));
    if slow {
        speed.clamp(-PEDAL_SPEED, PEDAL_SPEED)
    } else {
        speed
    }
}

impl VoxelServer {
    /// Un clic droit, la draisine en main : la poser sur le tronçon visé. `false` si ce n'est
    /// pas une draisine qu'on tient.
    pub fn use_handcar(&mut self) -> bool {
        let held = self.players.me().inventory.selected_item();
        let holds = held
            .and_then(|item| self.content.items.get(item).block)
            .is_some_and(|block| self.registry.def(block).key == HANDCAR);
        if !holds {
            return false;
        }
        self.punch();
        match self.place_handcar() {
            Ok(()) => {
                self.players.me_mut().inventory.consume_selected();
                self.sound("core:place_metal");
                self.toast("Draisine posée : monte dessus et clic droit sur le pupitre");
            }
            Err(why) => self.toast(why),
        }
        true
    }

    fn place_handcar(&mut self) -> Result<(), &'static str> {
        let aim = self.aim();
        let track = aim
            .hit
            .map(|hit| hit.block_pos)
            .ok_or("La draisine se pose sur un tronçon")?;
        let axis = {
            let streamer = self.streamer();
            engine_voxel::track_axis(&self.registry, streamer.world().block(track))
                .ok_or("La draisine se pose sur un tronçon")?
        };
        let look = aim.forward;
        // En avant : le long de la voie, du côté où l'on regarde.
        let (ahead, facing) = match axis {
            0 if look.z < 0.0 => (IVec3::NEG_Z, 2),
            0 => (IVec3::Z, 0),
            2 if look.x < 0.0 => (IVec3::NEG_X, 1),
            2 => (IVec3::X, 3),
            _ => return Err("Pose-la sur une voie nord-sud ou est-ouest"),
        };
        let bogie = track + IVec3::Y;
        let cells = [bogie, bogie - ahead, bogie + IVec3::Y];
        if !self.room_for(&cells) {
            return Err("Pas la place : il faut du vide autour");
        }
        let id = |key: &str| self.registry.id(key).ok_or("Un bloc de la draisine manque");
        let controls = self.registry.variant(id(HANDCAR)?, &[facing]);
        let blocks = [id(BOGIE)?, id(DECK)?, controls];
        for (cell, block) in cells.into_iter().zip(blocks) {
            self.edit(cell, block);
        }
        if self.assemble_train(bogie).is_err() {
            for cell in cells {
                self.edit(cell, BlockId::AIR);
            }
            return Err("La draisine ne tient pas sur ce tronçon");
        }
        Ok(())
    }

    /// Les cases `cells` sont vides, et rien d'autre que du terrain ou de la voie ne les touche :
    /// sinon le montage emporterait une construction voisine.
    fn room_for(&self, cells: &[IVec3]) -> bool {
        let terrain = terrain_blocks(&self.registry);
        let streamer = self.streamer();
        let free = |pos: IVec3| {
            let block = streamer.world().block(pos);
            let behavior = self.registry.def(block).behavior.as_deref();
            block.is_air() || terrain.contains(&block) || matches!(behavior, Some(TRACK | RAILYARD))
        };
        cells.iter().all(|&cell| {
            streamer.world().block(cell).is_air()
                && engine_voxel::FACINGS
                    .iter()
                    .map(|&side| cell + side)
                    .filter(|next| !cells.contains(next))
                    .all(free)
        })
    }

    /// Accroupi, un clic droit sur le pupitre d'une draisine arrêtée : elle revient en main.
    pub fn take_handcar(&mut self) -> bool {
        let Some((id, hit)) = self.ship_hit() else {
            return false;
        };
        {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id).map(std::cell::RefCell::borrow) else {
                return false;
            };
            let def = self.registry.def(grid.world().block(hit.block_pos));
            if !is_handcar(&grid) || def.behavior.as_deref() != Some(TRAIN_CONTROLS) {
                return false;
            }
        }
        self.punch();
        if self.remove_handcar(id) {
            self.sound("core:break_metal");
        } else {
            self.toast("Arrête-la et détache-la d'abord");
        }
        true
    }

    fn remove_handcar(&mut self, id: GridId) -> bool {
        let driver = self
            .ecs
            .get_resource::<Railway>()
            .and_then(|r| r.drivers.get(&id).map(|d| d.player));
        {
            let shared = self.mods.subgrids.clone();
            let mut subs = shared.borrow_mut();
            let train = driving::train_of(&subs, id);
            if train.cars.len() > 1 || driving::train_speed(&subs, &train) != 0.0 {
                return false;
            }
            subs.couplings.forget(id);
            if subs.remove(id).is_none() {
                return false;
            }
        }
        self.take_timetable(id);
        if let Some(player) = driver {
            self.release_controls(player);
        }
        if let Some(item) = self.content.items.id(HANDCAR) {
            self.give_or_drop(ItemStack {
                item,
                count: 1,
                damage: 0,
            });
        }
        true
    }

    /// Chaque pas : pédaler fatigue le conducteur d'une draisine qui roule.
    pub(crate) fn tire_pedallers(&mut self, dt: f32) {
        let pedalling: Vec<(PlayerId, f32)> = {
            let Some(railway) = self.ecs.get_resource::<Railway>() else {
                return;
            };
            let subs = self.mods.subgrids.borrow();
            railway
                .drivers
                .iter()
                .filter_map(|(&car, driver)| {
                    let grid = subs.get(car)?.borrow();
                    let speed = grid.rail.as_ref()?.speed.abs();
                    (speed > 0.0 && is_handcar(&grid)).then_some((driver.player, speed))
                })
                .collect()
        };
        for (player, speed) in pedalling {
            let acting = self.players.set_acting(Some(player));
            self.exert(PEDAL_EFFORT * speed * dt);
            self.players.set_acting(acting);
        }
    }
}
