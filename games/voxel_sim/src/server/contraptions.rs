//! Les structures entraînées dans le jeu : un actionneur qui tourne détache sa charge, la déplace
//! à la vitesse de sa rotation, puis la repose. Le vérin la pousse case par case ; le pivot la
//! fait tourner quart de tour par quart de tour ; la charnière s'arrête après un seul ; le moulin
//! la fait tourner tout seul et en tire sa rotation (`contraptions/windmill.rs`) ; le chariot de
//! portique part avec elle le long de ses poutres (`contraptions/gantry.rs`) ; la poulie la
//! descend et la remonte au bout d'une corde (`contraptions/pulley.rs`) ; un wagonnet la prend
//! sur un rail d'assemblage (`contraptions/carrier.rs`). Les forets, scies et
//! faucheuses emportés en ligne droite ou par un wagonnet travaillent le monde au passage et
//! rangent leur butin dans les coffres de la structure ; sur un pivot, seules les faucheuses
//! travaillent.
//!
//! La géométrie et les vérifications sont dans `engine_voxel` (`motion/drive.rs`,
//! `motion/piston.rs`) ; le mouvement lui-même est avancé avec les autres structures
//! (`vehicles/ships.rs`), qui portent leurs passagers.

use std::collections::HashMap;

use engine_voxel::{
    BlockAccess, BlockId, DrivenCell, Gantry, GridId, MotionDef, PegChange, Piston, StructureDrive,
    ToolKind, TurnAxis, block_facing, obstacles, rest_cells, settle_drive, turntable_cells,
};
use glam::{IVec3, Vec3};

use crate::player::inventory::ItemStack;
use crate::server::VoxelServer;
use crate::storage::ui::to_engine;

/// Les tours par minute qui font avancer d'une case par seconde.
const RPM_PER_CELL: f32 = 32.0;
/// Les tours par minute qui font un quart de tour par seconde (un pivot tourne comme son arbre).
const RPM_PER_QUARTER: f32 = 15.0;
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

fn turn_pace(speed: f32) -> f32 {
    (speed.abs() / RPM_PER_QUARTER).max(0.05)
}

/// Ce que fait l'actionneur d'une structure.
#[derive(Debug, Clone, PartialEq)]
enum Mover {
    Piston(Piston),
    Bearing {
        facing: IVec3,
    },
    /// Une charnière, ouverte ou non, et le bloc de son autre position.
    Hinge {
        facing: IVec3,
        open: bool,
        other: String,
    },
    Windmill {
        facing: IVec3,
    },
    /// Un chariot de portique, posé ou parti avec sa charge.
    Gantry(Gantry),
    /// Une poulie à corde, et le bloc de sa corde.
    Pulley {
        rope: BlockId,
    },
}

impl Mover {
    /// Le côté sur lequel est posé ce que fait tourner l'actionneur.
    fn facing(&self) -> Option<IVec3> {
        match self {
            Self::Piston(_) | Self::Gantry(_) | Self::Pulley { .. } => None,
            Self::Bearing { facing } | Self::Hinge { facing, .. } | Self::Windmill { facing } => {
                Some(*facing)
            }
        }
    }
}

impl VoxelServer {
    /// L'actionneur posé en `at`, s'il y en a un.
    fn mover(&self, at: IVec3) -> Option<Mover> {
        let streamer = self.streamer();
        let def = self.registry.def(streamer.world().block(at));
        // Un actionneur sans état d'orientation regarde en haut.
        let facing = block_facing(def).unwrap_or(IVec3::Y);
        match def.motion.as_deref()? {
            MotionDef::Piston { .. } => Piston::at(&streamer, at).map(Mover::Piston),
            MotionDef::Bearing => Some(Mover::Bearing { facing }),
            MotionDef::Hinge { open, other } => Some(Mover::Hinge {
                facing,
                open: *open,
                other: other.clone(),
            }),
            MotionDef::Windmill => Some(Mover::Windmill { facing }),
            MotionDef::Gantry => Gantry::at(&streamer, at).map(Mover::Gantry),
            MotionDef::Pulley { rope } => Some(Mover::Pulley {
                rope: self.registry.id(rope)?,
            }),
            _ => None,
        }
    }

    /// L'actionneur en `drive.anchor`, s'il peut encore mener ce mouvement.
    fn mover_of(&self, drive: &StructureDrive) -> Option<Mover> {
        self.mover(drive.anchor).filter(|mover| match mover {
            Mover::Piston(piston) => piston.dir == drive.dir,
            // Un chariot posé à la place de l'ancre n'est pas celui qui l'entraînait.
            Mover::Gantry(_) => false,
            Mover::Pulley { .. } => drive.dir == IVec3::NEG_Y,
            other => drive.rotary() && other.facing().map(TurnAxis::along) == Some(drive.axis()),
        })
    }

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

    /// Un actionneur tourne (ou un moulin est libre) : s'il peut avancer d'un cran, sa structure
    /// se détache et part.
    pub(crate) fn actuate(&mut self, anchor: IVec3) {
        let Some(speed) = self.rotation_at(anchor) else {
            return;
        };
        if self.drives_from(anchor) {
            return;
        }
        let start = match self.mover(anchor) {
            Some(Mover::Windmill { facing }) => self.windmill_start(anchor, facing),
            Some(Mover::Gantry(gantry)) => self.gantry_start(gantry),
            _ if speed == 0.0 => None,
            Some(Mover::Piston(piston)) => self.piston_start(piston, speed),
            Some(Mover::Pulley { .. }) => self.pulley_start(anchor, speed),
            Some(Mover::Bearing { facing }) => self.turn_start(anchor, facing, speed),
            // Une charnière ne repart que dans l'autre sens.
            Some(Mover::Hinge { facing, open, .. })
                if open == (TurnAxis::along(facing).sense(speed) < 0) =>
            {
                self.turn_start(anchor, facing, speed)
            }
            _ => None,
        };
        let Some((cells, drive)) = start else {
            return;
        };
        // Une poulie qui remonte reprend d'abord la case de corde où la charge va entrer.
        let reel = self
            .rope_of(anchor)
            .map(|rope| (rope, (drive.travel.round() as i32).min(drive.goal)));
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
                if let Some((rope, length)) = reel {
                    self.reel(anchor, rope, length);
                }
                self.sound_at("core:place_metal", anchor.as_vec3() + Vec3::splat(0.5));
            }
            Err(err) => log::warn!("actionneur en {anchor} : {err}"),
        }
    }

    /// Ce qui partirait avec le vérin s'il avançait d'une case ; `None` s'il ne le peut pas.
    fn piston_start(
        &self,
        piston: Piston,
        speed: f32,
    ) -> Option<(Vec<DrivenCell>, StructureDrive)> {
        let streamer = self.streamer();
        let anchor = piston.at;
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
        let through = drive.hidden(drive.goal);
        self.depart(cells, drive, through)
    }

    /// Le départ en ligne droite de `cells` vers `drive.goal` : `None` si la voie est barrée par
    /// autre chose que ce que leurs outils savent dégager. `through` est la case locale qui peut
    /// traverser l'ancre.
    fn depart(
        &self,
        cells: Vec<DrivenCell>,
        drive: StructureDrive,
        through: IVec3,
    ) -> Option<(Vec<DrivenCell>, StructureDrive)> {
        let streamer = self.streamer();
        let start = drive.travel.round() as i32;
        let way = drive.goal - start;
        let local = |at: IVec3| at - drive.anchor - drive.dir * start;
        let vacated = cells.iter().filter(|c| !c.hidden).map(|c| c.at).collect();
        let blocked = obstacles(
            &streamer,
            &drive,
            cells.iter().map(|c| local(c.at)),
            drive.goal,
            through,
            &vacated,
        )
        .ok()?;
        // Barré : on ne part que si ses outils peuvent dégager la route.
        let clearable = blocked.iter().all(|&(cell, at)| {
            cells
                .iter()
                .find(|c| local(c.at) == cell)
                .is_some_and(|c| self.tool_clears(&streamer, c.block, drive.dir * way, at))
        });
        if !clearable {
            return None;
        }
        let goal = if blocked.is_empty() {
            drive.goal
        } else {
            start
        };
        Some((cells, StructureDrive { goal, ..drive }))
    }

    /// Ce qui tournerait d'un quart de tour sur le pivot en `anchor`, tourné vers `facing` ;
    /// `None` si rien n'est posé contre lui ou si le trajet est barré.
    fn turn_start(
        &self,
        anchor: IVec3,
        facing: IVec3,
        speed: f32,
    ) -> Option<(Vec<DrivenCell>, StructureDrive)> {
        let streamer = self.streamer();
        let cells = turntable_cells(&streamer, &self.mods.pegs, anchor, facing).ok()?;
        self.quarter_of(anchor, TurnAxis::along(facing), cells, speed)
    }

    /// Le départ d'un quart de tour de `cells` autour de `anchor`, si la voie est libre.
    fn quarter_of(
        &self,
        anchor: IVec3,
        axis: TurnAxis,
        cells: Vec<DrivenCell>,
        speed: f32,
    ) -> Option<(Vec<DrivenCell>, StructureDrive)> {
        if cells.is_empty() {
            return None;
        }
        let drive = StructureDrive {
            anchor,
            dir: StructureDrive::turning(axis),
            travel: 0.0,
            goal: axis.sense(speed),
            pace: turn_pace(speed),
            pegs: Vec::new(),
        };
        let vacated = cells.iter().map(|c| c.at).collect();
        let blocked = obstacles(
            &self.streamer(),
            &drive,
            cells.iter().map(|c| c.at - anchor),
            drive.goal,
            IVec3::ZERO,
            &vacated,
        )
        .ok()?;
        blocked.is_empty().then_some((cells, drive))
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
        block_facing(def) == Some(way) && engine_voxel::tool_clears(def, target)
    }

    /// Chaque pas, après le mouvement : ce que fait chaque structure arrivée sur une case.
    pub(crate) fn update_contraptions(&mut self, dt: f32) {
        self.work_cart_tools(dt);
        let driven: Vec<(GridId, StructureDrive)> = {
            let subs = self.mods.subgrids.borrow();
            subs.ids()
                .into_iter()
                .filter_map(|id| Some((id, subs.get(id)?.borrow().drive.clone()?)))
                // Celles que portent des wagons suivent leur voie (`contraptions/carrier.rs`).
                .filter(|(_, drive)| drive.cart().is_none())
                .collect()
        };
        self.contraptions
            .retain(|id, _| driven.iter().any(|(d, _)| d == id));
        for (id, drive) in driven {
            self.update_contraption(id, drive, dt);
        }
        self.load_beams();
    }

    fn update_contraption(&mut self, id: GridId, drive: StructureDrive, dt: f32) {
        let carriage = self.is_carriage(id);
        // Un chariot est poussé par la poutre qu'il longe, les autres par leur actionneur.
        let rotation = if carriage {
            self.beam_speed(
                drive.anchor + drive.dir * drive.travel.round() as i32,
                drive.dir,
            )
        } else {
            self.rotation_at(drive.anchor)
        };
        // Hors de la zone chargée : on attend.
        let Some(speed) = rotation else {
            self.set_pace(id, 0.0);
            return;
        };
        let held = carriage || self.mover_of(&drive).is_some();
        if !drive.arrived() {
            let wanted = match speed {
                _ if speed == 0.0 || !held => FINISH_PACE,
                _ if drive.rotary() => turn_pace(speed),
                _ => pace(speed),
            };
            self.set_pace(id, wanted);
            return;
        }
        let travel = drive.goal;
        let mover = if carriage {
            None
        } else {
            self.mover_of(&drive)
        };
        match mover {
            // Un chariot continue tant que sa poutre tourne (voir plus bas).
            None if carriage => {}
            // Une charnière ne fait qu'un quart de tour.
            None | Some(Mover::Hinge { .. }) => {
                self.rest(id, travel);
                return;
            }
            Some(Mover::Windmill { .. }) => {
                self.windmill_quarter(id, &drive);
                return;
            }
            _ => {}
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
        if drive.rotary() {
            self.contraptions.insert(id, working);
            self.turn_on(id, &drive, speed, travel + drive.axis().sense(speed));
            return;
        }
        let way = speed.signum() as i32;
        let next = travel + way;
        let pulley = match &mover {
            Some(Mover::Pulley { rope }) => Some(*rope),
            _ => None,
        };
        // Les cases de la structure, ce qui lui barre la route, et les outils face à ces blocs.
        let (blocked, tools, in_reach) = {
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
                self.hidden_of(&grid, &drive, next),
                &Default::default(),
            );
            let tools: Vec<(BlockId, IVec3)> = grid
                .cells()
                .map(|c| (grid.block(c), drive.world_cell(c, next)))
                .filter(|&(block, _)| self.registry.def(block).motion.is_some())
                .collect();
            // Un vérin s'arrête au bout de son bras, un chariot au bout de ses poutres, une
            // poulie au bout de sa corde.
            let in_reach = if pulley.is_some() {
                (0..=engine_voxel::MAX_ROPE).contains(&next)
            } else if carriage {
                let at = drive.anchor + drive.dir * next;
                self.rotation_at(at).is_none()
                    || engine_voxel::beam_along(&streamer, at) == Some(drive.dir)
            } else {
                (0..=arm_length(&grid, drive.dir)).contains(&next)
            };
            (blocked, tools, in_reach)
        };
        if !in_reach {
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
            if let Some(rope) = pulley {
                self.reel(drive.anchor, rope, travel.min(next));
            }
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
                self.contraption_clear(id, tool, at);
            }
        }
        self.contraptions.insert(id, working);
    }

    /// Un pivot arrivé sur un quart de tour : il continue si la voie est libre (ses faucheuses
    /// récoltent ce qu'elles balaient), et repose sa structure sinon.
    fn turn_on(&mut self, id: GridId, drive: &StructureDrive, speed: f32, next: i32) {
        let (blocked, swept) = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id).map(|g| g.borrow()) else {
                return;
            };
            let blocked = obstacles(
                &self.streamer(),
                drive,
                grid.cells(),
                next,
                IVec3::ZERO,
                &Default::default(),
            );
            let swept: Vec<IVec3> = grid
                .cells()
                .filter(|&c| {
                    let def = self.registry.def(grid.block(c));
                    def.motion.as_deref() == Some(&MotionDef::Harvester)
                })
                .flat_map(|c| drive.sweep(c, next))
                .collect();
            (blocked, swept)
        };
        match blocked {
            Err(_) => self.set_pace(id, 0.0),
            Ok(blocked) if !blocked.is_empty() => self.rest(id, drive.goal),
            Ok(_) => {
                for at in swept {
                    self.contraption_harvest(id, at);
                }
                self.head_for(id, next, turn_pace(speed));
            }
        }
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
        let hidden = self.hidden_of(&grid, drive, travel);
        // La seule case d'arrivée : le trajet pour y aller est vérifié avant de partir.
        let there = StructureDrive {
            travel: travel as f32,
            ..drive.clone()
        };
        obstacles(
            &self.streamer(),
            &there,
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
        let hidden = self.hidden_of(&grid, &drive, travel);
        let carriage = carriage_in(&self.registry, &grid, &drive);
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
        if !drive.rotary()
            && let Some(rope) = self.rope_of(drive.anchor)
        {
            self.reel(drive.anchor, rope, travel);
        }
        for &pos in &placed {
            self.fluids.wake(pos);
        }
        let actions = self.mods.structure_placed(&placed);
        self.apply_machine_actions(actions);
        // L'actionneur cassé : le tronçon qu'il cachait tombe à sa place.
        // (La case 1 du bras est toujours une rallonge.)
        if !drive.rotary()
            && !carriage
            && Piston::at(&self.streamer(), drive.anchor).is_none()
            && !grid.block(-drive.dir).is_air()
            && let Some(rod) = self
                .content
                .items
                .of_block(self.registry.base(grid.block(-drive.dir)))
        {
            self.drop_stack(drive.anchor, ItemStack::new(rod, 1));
        }
        match self.mover_of(&drive) {
            // Un quart de tour impair fait passer une charnière dans son autre position, avec la
            // même orientation.
            Some(Mover::Hinge { open, other, .. }) if travel == if open { -1 } else { 1 } => {
                let current = self.streamer().world().block(drive.anchor);
                if let Some(other) = self.registry.id(&other) {
                    let values = &self.registry.def(current).state_values;
                    let block = self.registry.variant(other, values);
                    self.edit(drive.anchor, block);
                }
            }
            // Un moulin posé ne donne plus rien.
            Some(Mover::Windmill { .. }) => self.set_source(drive.anchor, 0.0, 0.0),
            _ => {}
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
        let (tool, xp): (Option<ToolKind>, _) =
            (self.registry.def(block).tool, self.registry.def(block).xp);
        if block.is_air() || !self.edit_by(at, BlockId::AIR, None) {
            return;
        }
        for stack in self.machine_loot(block, tool) {
            self.store_aboard(id, stack, at);
        }
        self.grant_machine_xp(at, xp);
    }

    /// L'outil emporté `tool` (un foret ou une scie) dégage le bloc en `at`.
    fn contraption_clear(&mut self, id: GridId, tool: BlockId, at: IVec3) {
        if self.registry.def(tool).motion.as_deref() == Some(&MotionDef::Saw) {
            self.contraption_fell(id, at);
        } else {
            self.contraption_mine(id, at);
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

mod carrier;
mod gantry;
mod pulley;
mod windmill;

pub use carrier::CartStops;

use gantry::carriage_in;

#[cfg(test)]
mod tests;
