//! Les structures entraînées dans le jeu : un vérin qui tourne détache sa charge, la pousse case
//! par case à la vitesse de sa rotation, puis la repose. Les forets, scies et faucheuses emportés
//! travaillent le monde au passage et rangent leur butin dans les coffres de la structure.
//!
//! La géométrie et les vérifications sont dans `engine_voxel` (`motion/drive.rs`,
//! `motion/piston.rs`) ; le mouvement lui-même est avancé avec les autres structures
//! (`vehicles/ships.rs`), qui portent leurs passagers.

use std::collections::HashMap;

use engine_voxel::{
    BlockAccess, BlockId, GridId, MotionDef, PegChange, Piston, StructureDrive, ToolKind,
    block_facing, obstacles, rest_cells, settle_drive,
};
use glam::{IVec3, Vec3};

use crate::player::inventory::ItemStack;
use crate::server::VoxelServer;
use crate::storage::ui::to_engine;

/// Les tours par minute qui font avancer d'une case par seconde.
const RPM_PER_CELL: f32 = 32.0;
/// La vitesse la plus basse pour finir une case commencée quand la rotation s'arrête.
const FINISH_PACE: f32 = 1.0;
/// Sans rotation pendant ce temps, la structure se repose.
const IDLE_BEFORE_REST: f32 = 0.5;
/// La vitesse à laquelle un outil emporté met une seconde par point de dureté.
const TOOL_RPM: f32 = 48.0;
/// Le temps d'un outil emporté, en secondes par point de dureté (à `TOOL_RPM`).
const TOOL_SECONDS: f32 = 0.8;
/// Au plus tant de bûches abattues d'un coup par une scie.
const TREE_LOGS: usize = 96;

/// Ce que le jeu retient d'une structure entraînée entre deux pas (rien n'est à sauvegarder).
#[derive(Debug, Default, Clone, Copy)]
pub struct Working {
    /// Le temps passé sans rotation.
    idle: f32,
    /// Le travail des outils sur ce qui barre la route, en secondes à `TOOL_RPM`.
    effort: f32,
}

/// Les structures entraînées en cours.
pub type Contraptions = HashMap<GridId, Working>;

/// La longueur du bras d'une structure poussée par un vérin : la tête (en `0`) puis les
/// rallonges, alignées à l'opposé de la course.
fn arm_length(grid: &engine_voxel::SubGrid, dir: IVec3) -> i32 {
    (1..=engine_voxel::MAX_STROKE)
        .take_while(|&j| !grid.block(-dir * j).is_air())
        .count() as i32
}

fn pace(speed: f32) -> f32 {
    (speed.abs() / RPM_PER_CELL).max(0.05)
}

impl VoxelServer {
    /// La vitesse de rotation du bloc en `pos` ; `None` si son chunk n'est pas chargé.
    fn rotation_at(&self, pos: IVec3) -> Option<f32> {
        let streamer = self.streamer();
        if !streamer.is_generated(engine_voxel::World::chunk_containing(pos.as_vec3())) {
            return None;
        }
        Some(
            streamer
                .block_entity(pos)
                .and_then(|e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
                .unwrap_or(0.0),
        )
    }

    fn drives_from(&self, anchor: IVec3) -> bool {
        let subs = self.mods.subgrids.borrow();
        subs.ids().into_iter().any(|id| {
            subs.get(id)
                .and_then(|g| g.borrow().drive.as_ref().map(|d| d.anchor))
                == Some(anchor)
        })
    }

    /// Un actionneur tourne : s'il peut avancer d'une case, sa structure se détache et part.
    pub(crate) fn actuate(&mut self, anchor: IVec3) {
        let Some(speed) = self.rotation_at(anchor) else {
            return;
        };
        if speed == 0.0 || self.drives_from(anchor) {
            return;
        }
        let Some((cells, drive)) = ({
            let streamer = self.streamer();
            Piston::at(&streamer, anchor).and_then(|piston| {
                let (out, length) = piston.stroke(&streamer);
                let way = speed.signum() as i32;
                if length == 0 || !(0..=length).contains(&(out + way)) {
                    return None;
                }
                let cells = piston.moving_cells(&streamer, &self.mods.pegs).ok()?;
                let drive = StructureDrive {
                    anchor,
                    dir: piston.dir,
                    travel: out as f32,
                    goal: out + way,
                    pace: pace(speed),
                    pegs: Vec::new(),
                };
                let local = |at: IVec3| at - anchor - piston.dir * out;
                let vacated = cells.iter().filter(|c| !c.hidden).map(|c| c.at).collect();
                let blocked = obstacles(
                    &streamer,
                    &drive,
                    cells.iter().map(|c| local(c.at)),
                    drive.goal,
                    piston.hidden_cell(drive.goal),
                    &vacated,
                )
                .ok()?;
                // Barré : on ne part que si ses outils peuvent dégager la route.
                let clearable = blocked.iter().all(|&(cell, at)| {
                    cells
                        .iter()
                        .find(|c| local(c.at) == cell)
                        .is_some_and(|c| self.tool_clears(&streamer, c.block, piston.dir * way, at))
                });
                if !clearable {
                    return None;
                }
                let drive = StructureDrive {
                    goal: if blocked.is_empty() { drive.goal } else { out },
                    ..drive
                };
                Some((cells, drive))
            })
        }) else {
            return;
        };
        let (shared, world) = (self.mods.subgrids.clone(), self.world.clone());
        let detached = engine_voxel::detach(
            &mut world.borrow_mut(),
            &mut shared.borrow_mut(),
            &mut self.mods.pegs,
            cells,
            drive,
        );
        match detached {
            Ok((id, emptied)) => {
                self.contraptions.insert(id, Working::default());
                for pos in emptied {
                    self.after_edit(pos);
                }
                self.sound_at("core:place_metal", anchor.as_vec3() + Vec3::splat(0.5));
            }
            Err(err) => log::warn!("vérin en {anchor} : {err}"),
        }
    }

    /// Un outil emporté qui avance vers `way` peut-il dégager le bloc en `at` ?
    fn tool_clears(
        &self,
        streamer: &engine_voxel::ChunkStreamer,
        tool: BlockId,
        way: IVec3,
        at: IVec3,
    ) -> bool {
        let def = self.registry.def(tool);
        let target = self.registry.def(streamer.world().block(at));
        if target.hardness < 0.0 || block_facing(def) != Some(way) {
            return false;
        }
        match def.motion.as_deref() {
            Some(MotionDef::Drill { tier }) => target.tier <= *tier,
            Some(MotionDef::Saw) => target.key.ends_with("_log"),
            _ => false,
        }
    }

    /// Chaque pas, après le mouvement : ce que fait chaque structure arrivée sur une case.
    pub(crate) fn update_contraptions(&mut self, dt: f32) {
        let driven: Vec<(GridId, StructureDrive)> = {
            let subs = self.mods.subgrids.borrow();
            subs.ids()
                .into_iter()
                .filter_map(|id| Some((id, subs.get(id)?.borrow().drive.clone()?)))
                .collect()
        };
        self.contraptions
            .retain(|id, _| driven.iter().any(|(d, _)| d == id));
        for (id, drive) in driven {
            self.update_contraption(id, drive, dt);
        }
    }

    fn update_contraption(&mut self, id: GridId, drive: StructureDrive, dt: f32) {
        // L'actionneur hors de la zone chargée : on attend.
        let Some(speed) = self.rotation_at(drive.anchor) else {
            self.set_pace(id, 0.0);
            return;
        };
        let piston = Piston::at(&self.streamer(), drive.anchor).filter(|p| p.dir == drive.dir);
        if !drive.arrived() {
            let wanted = if speed == 0.0 || piston.is_none() {
                FINISH_PACE
            } else {
                pace(speed)
            };
            self.set_pace(id, wanted);
            return;
        }
        let travel = drive.goal;
        if piston.is_none() {
            self.rest(id, travel);
            return;
        }
        let mut working = self.contraptions.get(&id).copied().unwrap_or_default();
        if speed == 0.0 {
            working.idle += dt;
            let waited = working.idle >= IDLE_BEFORE_REST;
            self.contraptions.insert(id, working);
            if waited {
                self.rest(id, travel);
            }
            return;
        }
        working.idle = 0.0;
        let way = speed.signum() as i32;
        let next = travel + way;
        // Les cases de la structure, ce qui lui barre la route, et les outils face à ces blocs.
        let (blocked, tools, length) = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id).map(|g| g.borrow()) else {
                return;
            };
            let streamer = self.streamer();
            let blocked = obstacles(
                &streamer,
                &drive,
                grid.cells(),
                next,
                -drive.dir * next,
                &Default::default(),
            );
            let tools: Vec<(BlockId, IVec3)> = grid
                .cells()
                .map(|c| (grid.block(c), drive.world_cell(c, next)))
                .filter(|&(block, _)| self.registry.def(block).motion.is_some())
                .collect();
            (blocked, tools, arm_length(&grid, drive.dir))
        };
        if !(0..=length).contains(&next) {
            self.rest(id, travel);
            return;
        }
        let Ok(blocked) = blocked else {
            self.set_pace(id, 0.0);
            return;
        };
        if blocked.is_empty() {
            for (tool, at) in tools {
                if self.registry.def(tool).motion.as_deref() == Some(&MotionDef::Harvester) {
                    self.contraption_harvest(id, at);
                }
            }
            working.effort = 0.0;
            self.contraptions.insert(id, working);
            self.head_for(id, next, pace(speed));
            return;
        }
        // Chaque bloc qui barre la route doit avoir son outil.
        let mut work = Vec::new();
        {
            let streamer = self.streamer();
            for &(_, at) in &blocked {
                let tool = tools.iter().find(|&&(tool, target)| {
                    target == at && self.tool_clears(&streamer, tool, drive.dir * way, at)
                });
                let Some(&(tool, _)) = tool else {
                    drop(streamer);
                    self.rest(id, travel);
                    return;
                };
                let block = streamer.world().block(at);
                work.push((tool, at, self.registry.def(block).hardness));
            }
        }
        working.effort += dt * speed.abs() / TOOL_RPM;
        let needed = work.iter().map(|w| w.2).fold(0.3, f32::max) * TOOL_SECONDS;
        if working.effort >= needed {
            working.effort = 0.0;
            for (tool, at, _) in work {
                if self.registry.def(tool).motion.as_deref() == Some(&MotionDef::Saw) {
                    self.contraption_fell(id, at);
                } else {
                    self.contraption_mine(id, at);
                }
            }
        }
        self.contraptions.insert(id, working);
    }

    fn set_pace(&mut self, id: GridId, pace: f32) {
        if let Some(grid) = self.mods.subgrids.borrow().get(id)
            && let Some(drive) = grid.borrow_mut().drive.as_mut()
        {
            drive.pace = pace;
        }
    }

    fn head_for(&mut self, id: GridId, goal: i32, pace: f32) {
        if let Some(grid) = self.mods.subgrids.borrow().get(id)
            && let Some(drive) = grid.borrow_mut().drive.as_mut()
        {
            drive.goal = goal;
            drive.pace = pace;
        }
    }

    /// La structure tiendrait-elle en blocs à la course `travel` ?
    fn fits(&self, id: GridId, travel: i32) -> bool {
        let subs = self.mods.subgrids.borrow();
        let Some(grid) = subs.get(id).map(|g| g.borrow()) else {
            return false;
        };
        let Some(drive) = grid.drive.as_ref() else {
            return false;
        };
        let hidden = -drive.dir * travel;
        obstacles(
            &self.streamer(),
            drive,
            grid.cells().filter(|&c| c != hidden),
            travel,
            hidden,
            &Default::default(),
        )
        .is_ok_and(|blocked| blocked.is_empty())
    }

    /// Repose la structure à la course `travel`. Si une case s'est remplie entre-temps, elle
    /// essaie la case d'à côté sur sa course, et reste en l'air sinon.
    pub(crate) fn rest(&mut self, id: GridId, travel: i32) {
        if !self.fits(id, travel) {
            if let Some(next) = [travel - 1, travel + 1]
                .into_iter()
                .find(|&next| self.fits(id, next))
            {
                self.head_for(id, next, FINISH_PACE);
            }
            return;
        }
        let shared = self.mods.subgrids.clone();
        let Some(grid) = shared.borrow_mut().remove(id) else {
            return;
        };
        let Some(drive) = grid.drive.clone() else {
            shared.borrow_mut().insert(grid);
            return;
        };
        let hidden = -drive.dir * travel;
        // Les plantes sous la structure sont cassées, avec leur butin.
        let plants: Vec<IVec3> = {
            let streamer = self.streamer();
            rest_cells(&grid, travel, hidden)
                .into_iter()
                .map(|(_, at)| at)
                .filter(|&at| {
                    let block = streamer.world().block(at);
                    let def = self.registry.def(block);
                    !block.is_air() && !def.liquid && engine_voxel::passable(def, block)
                })
                .collect()
        };
        for at in plants {
            self.contraption_mine(id, at);
        }
        let world = self.world.clone();
        let settled = settle_drive(
            &mut world.borrow_mut(),
            &mut self.mods.pegs,
            &grid,
            travel,
            hidden,
        );
        let placed = match settled {
            Ok(placed) => placed,
            Err(err) => {
                log::warn!("structure {} non reposée : {err}", id.0);
                shared.borrow_mut().insert(grid);
                return;
            }
        };
        self.contraptions.remove(&id);
        for &pos in &placed {
            self.fluids.wake(pos);
        }
        let actions = self.mods.structure_placed(&placed);
        self.apply_machine_actions(actions);
        // L'actionneur cassé : le tronçon qu'il cachait tombe à sa place.
        // (La case 1 du bras est toujours une rallonge.)
        if Piston::at(&self.streamer(), drive.anchor).is_none()
            && let Some(rod) = self
                .content
                .items
                .of_block(self.registry.base(grid.block(-drive.dir)))
        {
            self.drop_stack(drive.anchor, ItemStack::new(rod, 1));
        }
        self.sound_at(
            "core:place_metal",
            drive.anchor.as_vec3() + Vec3::splat(0.5),
        );
    }

    /// Range une pile dans les coffres de la structure ; ce qui ne rentre pas tombe en `at`.
    fn store_aboard(&mut self, id: GridId, mut stack: ItemStack, at: IVec3) {
        {
            let subs = self.mods.subgrids.borrow();
            if let Some(mut grid) = subs.get(id).map(|g| g.borrow_mut()) {
                let mut chests: Vec<IVec3> = grid
                    .cells()
                    .filter(|&c| {
                        let def = self.registry.def(grid.block(c));
                        def.behavior.as_deref() == Some("core:chest")
                    })
                    .collect();
                chests.sort_by_key(|c| c.to_array());
                for chest in chests {
                    let offered = to_engine(&self.content.items, stack);
                    let taken = self.mods.machines.insert_item(&mut *grid, chest, &offered);
                    stack.count -= taken.min(stack.count);
                    if stack.count == 0 {
                        return;
                    }
                }
            }
        }
        self.drop_at_rest(at, stack);
    }

    /// Un foret emporté casse le bloc en `at`.
    fn contraption_mine(&mut self, id: GridId, at: IVec3) {
        let block = self.streamer().world().block(at);
        let tool: Option<ToolKind> = self.registry.def(block).tool;
        if block.is_air() || !self.edit_by(at, BlockId::AIR, None) {
            return;
        }
        for stack in self.machine_loot(block, tool) {
            self.store_aboard(id, stack, at);
        }
    }

    /// Une scie emportée abat l'arbre dont le tronc est en `at`.
    fn contraption_fell(&mut self, id: GridId, at: IVec3) {
        let is_log = |server: &Self, pos: IVec3| {
            let block = server.streamer().world().block(pos);
            server.registry.def(block).key.ends_with("_log")
        };
        let mut logs = vec![at];
        let mut next = 0;
        while let Some(&log) = logs.get(next) {
            next += 1;
            for y in 0..=1 {
                for x in -1..=1 {
                    for z in -1..=1 {
                        let near = log + IVec3::new(x, y, z);
                        if logs.len() < TREE_LOGS && !logs.contains(&near) && is_log(self, near) {
                            logs.push(near);
                        }
                    }
                }
            }
        }
        for log in logs {
            self.contraption_mine(id, log);
        }
    }

    /// Une faucheuse emportée récolte la culture mûre en `at`, s'il y en a une.
    fn contraption_harvest(&mut self, id: GridId, at: IVec3) {
        let block = self.streamer().world().block(at);
        for stack in self.harvest_loot(at, block).unwrap_or_default() {
            self.store_aboard(id, stack, at);
        }
    }

    /// Cheville ou décheville les blocs d'une boîte, et le dit au joueur.
    pub(crate) fn peg_box(&mut self, a: IVec3, b: IVec3) {
        let world = self.world.clone();
        let change = self.mods.pegs.peg_box(&world.borrow(), a, b);
        let text = match change {
            PegChange::Added(1) => "Une cheville posée".to_string(),
            PegChange::Added(n) => format!("{n} chevilles posées"),
            PegChange::Removed(1) => "Une cheville retirée".to_string(),
            PegChange::Removed(n) => format!("{n} chevilles retirées"),
            PegChange::Nothing => "Aucun bloc à cheviller ici".to_string(),
            PegChange::Refused => "Boîte trop grande pour être chevillée".to_string(),
        };
        self.toast(&text);
    }

    /// Le tronçon que cachait un vérin sorti qu'on est en train de casser, comme objet.
    pub(crate) fn hidden_rod(&self, pos: IVec3) -> Option<engine_voxel::ItemId> {
        let streamer = self.streamer();
        let piston = Piston::at(&streamer, pos)?;
        (piston.stroke(&streamer).0 > 0)
            .then(|| self.content.items.of_block(self.registry.base(piston.rod)))?
    }
}

#[cfg(test)]
mod tests;
