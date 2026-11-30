//! Les structures **entraînées** : un actionneur (le vérin) détache des blocs du monde, les
//! déplace à la vitesse de sa rotation, puis les repose. Contrairement aux vaisseaux, elles ne
//! tombent pas et ne se heurtent pas : le jeu vérifie la place avant chaque case parcourue.
//!
//! Le mouvement se fait toujours d'un nombre entier de cases à un autre : une structure ne
//! s'arrête jamais à cheval sur deux cases, et se repose alors en blocs ordinaires.

use std::f32::consts::FRAC_PI_2;

use glam::{IVec3, Vec3};
use rustc_hash::FxHashSet as HashSet;
use serde::{Deserialize, Serialize};

use crate::block::BlockId;
use crate::blocks::paired_block::turned_about;
use crate::chunk::BlockEntity;
use crate::grid::{BlockAccess, GridId, GridPos};
use crate::motion::pegs::{Peg, Pegs, between, other_end};
use crate::motion::subgrid::{AssemblyError, SubGrid, SubGrids, TurnAxis, turned_entity};
use crate::motion::track::TRACK;
use crate::registry::{BlockDef, Shape, StateKind};
use crate::streaming::ChunkStreamer;
use crate::tech::kinetics::def::KineticDef;
use crate::tech::machines::{BlockBehavior, MachineAction, MachineContext};
use crate::world::World;

/// Le rôle d'un bloc dans les structures entraînées (`motion:` dans `blocks.ron`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum MotionDef {
    /// Un vérin : pousse la structure chevillée devant lui d'autant de cases qu'il a de
    /// rallonges (`rod`) derrière lui ; `head` est le bloc qu'il laisse au bout de son bras.
    Piston { rod: String, head: String },
    /// Un foret emporté : il creuse ce qui lui barre la route, jusqu'à ce palier.
    Drill { tier: u8 },
    /// Une scie emportée : elle abat les arbres qui lui barrent la route.
    Saw,
    /// Une faucheuse emportée : elle récolte les cultures mûres qu'elle traverse.
    Harvester,
    /// Un pivot : tant qu'il tourne, la structure posée sur lui tourne autour de la verticale.
    Bearing,
    /// Une charnière : la structure posée sur elle fait un quart de tour dans le sens de la
    /// rotation, puis attend le sens inverse. `other` est le même bloc dans l'autre position
    /// (`open` dit laquelle est celui-ci).
    Hinge { open: bool, other: String },
    /// Un moyeu de moulin : avec assez de toiles dans la structure posée devant lui, il la fait
    /// tourner et devient une source de rotation. Du courant l'arrête.
    Windmill,
    /// Une toile : ce que le vent pousse sur un moulin.
    Sail,
    /// Une poulie à corde : en tournant, elle descend ou remonte la structure pendue sous elle ;
    /// `rope` est le bloc dont elle tend sa corde.
    Pulley { rope: String },
    /// Une poutre de portique : un chariot avance le long d'elle quand elle tourne.
    Beam,
    /// Un chariot de portique : il emporte ce qui lui est chevillé le long des poutres qu'il a
    /// dans le dos (voir [`crate::motion::gantry`]).
    Gantry,
}

impl MotionDef {
    /// Ce bloc entraîne-t-il des structures ?
    pub fn is_actuator(&self) -> bool {
        matches!(
            self,
            Self::Piston { .. }
                | Self::Bearing
                | Self::Hinge { .. }
                | Self::Windmill
                | Self::Gantry
                | Self::Pulley { .. }
        )
    }

    pub(crate) fn check(
        &self,
        states: &[StateKind],
        kinetic: Option<&KineticDef>,
    ) -> Result<(), &'static str> {
        if matches!(self, Self::Piston { .. }) && !states.contains(&StateKind::Facing6) {
            return Err("un vérin demande l'état `Facing6` : il pousse dans un sens");
        }
        if matches!(self, Self::Drill { .. } | Self::Saw)
            && !states.contains(&StateKind::Facing4)
            && !states.contains(&StateKind::Facing6)
        {
            return Err("un outil emporté demande un état `Facing4` ou `Facing6`");
        }
        // Un chariot lit la rotation de sa poutre : il n'a pas besoin de la sienne.
        if self.is_actuator() && !matches!(self, Self::Gantry) && kinetic.is_none() {
            return Err("un actionneur demande un `kinetic:` : la rotation l'entraîne");
        }
        if matches!(self, Self::Gantry) && !states.contains(&StateKind::Facing6) {
            return Err("un chariot demande l'état `Facing6` : il tourne le dos à sa poutre");
        }
        if matches!(self, Self::Beam) && (!states.contains(&StateKind::Axis) || kinetic.is_none()) {
            return Err("une poutre demande l'état `Axis` et un `kinetic:` qui transmette");
        }
        if matches!(self, Self::Windmill) {
            if !states.contains(&StateKind::Facing4) {
                return Err("un moulin demande l'état `Facing4` : ses ailes tournent devant lui");
            }
            if kinetic.is_none_or(|k| k.capacity <= 0.0) {
                return Err(
                    "un moulin demande un `kinetic:` avec une `capacity` : c'est une source",
                );
            }
        }
        Ok(())
    }
}

/// Le bloc `tool`, emporté contre `target` et tourné vers lui, sait-il le dégager ?
pub fn tool_clears(tool: &BlockDef, target: &BlockDef) -> bool {
    target.hardness >= 0.0
        && match tool.motion.as_deref() {
            Some(MotionDef::Drill { tier }) => target.tier <= *tier,
            Some(MotionDef::Saw) => target.key.ends_with("_log"),
            _ => false,
        }
}

/// L'avancée d'un échantillon de la trajectoire d'une case qui tourne, en blocs.
const SWEEP_STEP: f32 = 0.35;

/// La « direction » d'une structure portée par un wagon : sa longueur (3) la distingue des courses
/// en ligne droite et des rotations. Son `goal` est alors le numéro du wagon.
const ON_CART: IVec3 = IVec3::new(0, 3, 0);

/// Le mouvement imposé d'une structure.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StructureDrive {
    /// Le bloc du monde qui l'entraîne.
    pub anchor: IVec3,
    /// La direction de sa course, ou [`StructureDrive::turning`].
    pub dir: IVec3,
    /// La course parcourue : des cases en ligne droite (la case locale `c` est alors dans le monde
    /// en `anchor + c + dir × travel`), ou des quarts de tour autour de la colonne de `anchor`.
    pub travel: f32,
    /// La course (entière) vers laquelle elle va.
    pub goal: i32,
    /// Sa vitesse, en cases (ou quarts de tour) par seconde.
    pub pace: f32,
    /// Les chevilles entre ses cases, en coordonnées locales.
    pub pegs: Vec<Peg>,
}

impl StructureDrive {
    /// La structure est à sa course visée.
    pub fn arrived(&self) -> bool {
        self.travel == self.goal as f32
    }

    /// La « direction » d'un mouvement tournant autour de l'axe `axis`. Sa longueur (2) la
    /// distingue d'une course en ligne droite, qui avance d'une case à la fois.
    pub fn turning(axis: TurnAxis) -> IVec3 {
        axis.unit() * 2
    }

    /// Une structure posée sur le wagon `cart`, détachée au-dessus de la case `anchor`. Le jeu la
    /// déplace avec le wagon : sa course ne bouge pas.
    pub fn on_cart(anchor: IVec3, cart: u32) -> Self {
        Self {
            anchor,
            dir: ON_CART,
            travel: 0.0,
            goal: cart as i32,
            pace: 0.0,
            pegs: Vec::new(),
        }
    }

    /// Le wagon qui porte la structure, s'il y en a un.
    pub fn cart(&self) -> Option<u32> {
        (self.dir == ON_CART).then_some(self.goal as u32)
    }

    /// La structure tourne-t-elle, au lieu d'avancer en ligne droite ?
    pub fn rotary(&self) -> bool {
        self.dir.length_squared() > 1
    }

    /// L'axe d'une structure qui tourne.
    pub fn axis(&self) -> TurnAxis {
        TurnAxis::along(self.dir)
    }

    /// La case du monde de la case locale `cell` quand la course vaut `travel`.
    pub fn world_cell(&self, cell: IVec3, travel: i32) -> IVec3 {
        if self.rotary() {
            self.anchor + self.axis().quarter(cell, travel)
        } else {
            self.anchor + cell + self.dir * travel
        }
    }

    /// La case locale de la case du monde `at` quand la course vaut `travel`.
    fn local_cell(&self, at: IVec3, travel: i32) -> IVec3 {
        if self.rotary() {
            self.axis().quarter(at - self.anchor, -travel)
        } else {
            at - self.anchor - self.dir * travel
        }
    }

    /// La case locale qui reste dans l'actionneur à la course `travel` : le tronçon du bras d'un
    /// vérin, ou la case du pivot lui-même (qu'aucune structure n'occupe).
    pub fn hidden(&self, travel: i32) -> IVec3 {
        if self.rotary() {
            IVec3::ZERO
        } else {
            -self.dir * travel
        }
    }

    /// Les cases du monde que la case locale `cell` traverse entre la course actuelle et `goal`,
    /// celle d'arrivée comprise.
    pub fn sweep(&self, cell: IVec3, goal: i32) -> Vec<IVec3> {
        let mut cells = vec![self.world_cell(cell, goal)];
        if !self.rotary() {
            return cells;
        }
        let axis = self.axis();
        let arm = cell.as_vec3();
        let radius = (arm - arm * axis.unit().as_vec3()).length();
        let from = self.travel * FRAC_PI_2;
        let span = goal as f32 * FRAC_PI_2 - from;
        let samples = (span.abs() * radius / SWEEP_STEP).ceil() as u32;
        for i in 1..samples {
            let angle = from + span * i as f32 / samples as f32;
            let centre = axis.rotate(arm, angle) + Vec3::splat(0.5);
            let at = self.anchor + centre.floor().as_ivec3();
            if !cells.contains(&at) {
                cells.push(at);
            }
        }
        cells
    }
}

/// Avance une structure entraînée vers sa course visée. Renvoie l'angle dont elle a tourné, en
/// radians (ce que ses passagers tournent avec elle).
pub fn step_drive(grid: &mut SubGrid, dt: f32) -> f32 {
    let pivot = grid.pivot;
    // Une structure portée par un wagon est déplacée par le jeu.
    let Some(drive) = grid.drive.as_mut().filter(|d| d.cart().is_none()) else {
        return 0.0;
    };
    let goal = drive.goal as f32;
    let left = goal - drive.travel;
    let step = (drive.pace * dt).max(0.0);
    drive.travel = if left.abs() <= step {
        goal
    } else {
        drive.travel + step.copysign(left)
    };
    let (position, yaw) = place_of(drive, pivot);
    let moved = position - grid.position;
    let turned = yaw - grid.yaw;
    grid.position = position;
    grid.yaw = yaw;
    grid.velocity = if dt > 0.0 { moved / dt } else { Vec3::ZERO };
    grid.yaw_rate = if dt > 0.0 { turned / dt } else { 0.0 };
    turned
}

/// La position du pivot et le lacet d'une structure à sa course actuelle.
fn place_of(drive: &StructureDrive, pivot: Vec3) -> (Vec3, f32) {
    if drive.rotary() {
        (drive.anchor.as_vec3() + pivot, drive.travel * FRAC_PI_2)
    } else {
        let along = drive.dir.as_vec3() * drive.travel;
        (drive.anchor.as_vec3() + along + pivot, 0.0)
    }
}

/// Un bloc qu'une structure peut traverser ou recouvrir : de l'air, un liquide, une plante. Pas
/// une grande voie, qui porte des liaisons.
pub fn passable(def: &BlockDef, block: BlockId) -> bool {
    block.is_air()
        || def.liquid
        || (!def.solid && def.shape != Shape::Cube && def.behavior.as_deref() != Some(TRACK))
}

/// Les cases qui empêchent la structure d'aller à la course `goal` (en tournant, tout son
/// trajet compte) : des paires (case locale, case du monde). `cells` sont ses cases locales ; `vacated` les cases du monde qu'elle occupe
/// encore et qu'elle libérera (vide si elle en est déjà détachée). La case de l'actionneur
/// n'accepte que la case locale `through` (le bras qui le traverse).
pub fn obstacles(
    streamer: &ChunkStreamer,
    drive: &StructureDrive,
    cells: impl Iterator<Item = IVec3>,
    goal: i32,
    through: IVec3,
    vacated: &HashSet<IVec3>,
) -> Result<Vec<(IVec3, IVec3)>, AssemblyError> {
    let world = streamer.world();
    let mut blocked = Vec::new();
    for cell in cells {
        for at in drive.sweep(cell, goal) {
            if at == drive.anchor {
                if cell != through {
                    blocked.push((cell, at));
                }
                continue;
            }
            let chunk = World::split(at).0;
            if !streamer.is_generated(chunk) || !world.vertical().contains(&chunk.y) {
                return Err(AssemblyError::NotLoaded);
            }
            let block = world.block(at);
            if !vacated.contains(&at) && !passable(world.registry().def(block), block) {
                blocked.push((cell, at));
            }
        }
    }
    blocked.sort_by_key(|(c, at)| (c.to_array(), at.to_array()));
    Ok(blocked)
}

/// Une case qui rejoint la structure.
#[derive(Debug, Clone)]
pub struct DrivenCell {
    /// Où elle est dans le monde à la course de départ.
    pub at: IVec3,
    pub block: BlockId,
    pub entity: Option<BlockEntity>,
    /// Elle n'est pas dans le monde (le tronçon du bras caché dans le vérin).
    pub hidden: bool,
}

/// Détache du monde ces cases et en fait une structure entraînée à la course `drive.travel`.
/// Leurs chevilles les suivent. Renvoie la structure et les cases vidées.
pub fn detach(
    streamer: &mut ChunkStreamer,
    grids: &mut SubGrids,
    pegs: &mut Pegs,
    cells: Vec<DrivenCell>,
    mut drive: StructureDrive,
) -> Result<(GridId, Vec<IVec3>), AssemblyError> {
    let start = drive.travel.round() as i32;
    let origin = drive.clone();
    let local = |at: IVec3| origin.local_cell(at, start);
    let taken: HashSet<IVec3> = cells.iter().filter(|c| !c.hidden).map(|c| c.at).collect();
    if taken
        .iter()
        .any(|&at| !streamer.is_generated(World::split(at).0))
    {
        return Err(AssemblyError::NotLoaded);
    }
    let id = grids.create();
    let mut grid = grids.remove(id).expect("grille créée");
    for cell in &cells {
        let at = local(cell.at);
        grid.set_block(at, cell.block);
        if cell.entity.is_some() {
            grid.set_block_entity(at, cell.entity.clone());
        }
    }
    drive.pegs = pegs
        .take_group(&taken)
        .into_iter()
        .map(|(at, axis)| (local(at), axis))
        .collect();
    let mut emptied: Vec<IVec3> = taken.into_iter().collect();
    emptied.sort_by_key(|c| c.to_array());
    for &at in &emptied {
        streamer.set_block_quiet(at, BlockId::AIR);
    }
    if drive.rotary() {
        grid.pivot = Vec3::splat(0.5);
        grid.axis = drive.axis();
    } else {
        grid.recenter();
    }
    (grid.position, grid.yaw) = place_of(&drive, grid.pivot);
    grid.drive = Some(drive);
    grids.insert(grid);
    Ok((id, emptied))
}

/// Les cases du monde qu'occuperait la structure reposée à la course `travel` (sans le tronçon
/// `hidden`) : des paires (case locale, case du monde).
pub fn rest_cells(grid: &SubGrid, travel: i32, hidden: IVec3) -> Vec<(IVec3, IVec3)> {
    let Some(drive) = grid.drive.as_ref() else {
        return Vec::new();
    };
    let mut cells: Vec<(IVec3, IVec3)> = grid
        .cells()
        .filter(|&c| c != hidden)
        .map(|c| (c, drive.world_cell(c, travel)))
        .collect();
    cells.sort_by_key(|(c, _)| c.to_array());
    cells
}

/// Repose la structure à la course entière `travel`. `hidden` est la case locale qui reste dans
/// l'actionneur. Rien n'est modifié si une case n'est pas libre. Renvoie les cases posées.
pub fn settle_drive(
    streamer: &mut ChunkStreamer,
    pegs: &mut Pegs,
    grid: &SubGrid,
    travel: i32,
    hidden: IVec3,
) -> Result<Vec<IVec3>, AssemblyError> {
    let Some(drive) = grid.drive.clone() else {
        return Err(AssemblyError::NothingHere);
    };
    let kept = grid.cells().filter(|&c| c != hidden);
    let blocked = obstacles(streamer, &drive, kept, travel, hidden, &HashSet::default())?;
    if let Some(&(_, at)) = blocked.first() {
        return Err(AssemblyError::Blocked(at));
    }
    let registry = streamer.world().registry().clone();
    // Les blocs d'une structure qui a tourné tournent avec elle.
    let quarters = if drive.rotary() {
        travel.rem_euclid(4) as u8
    } else {
        0
    };
    let cells = rest_cells(grid, travel, hidden);
    for &(local, at) in &cells {
        let block = turned_about(&registry, grid.block(local), drive.axis(), quarters);
        streamer.set_block_quiet(at, block);
    }
    // Les états après tous les blocs : poser une moitié de porte ne doit rien effacer.
    for &(local, at) in &cells {
        if let Some(entity) = grid.block_entity(local) {
            let block = streamer.world().block(at);
            let entity = turned_entity(&registry, block, entity.clone(), drive.axis(), quarters);
            streamer.set_block_entity(at, Some(entity));
        }
    }
    for &(local, axis) in &drive.pegs {
        let other = other_end((local, axis));
        if local != hidden
            && other != hidden
            && let Some(peg) = between(
                drive.world_cell(local, travel),
                drive.world_cell(other, travel),
            )
        {
            pegs.insert(peg);
        }
    }
    Ok(cells.into_iter().map(|(_, at)| at).collect())
}

/// Le comportement des actionneurs qu'aucun arbre ne réveille (moyeu de moulin, chariot de
/// portique) : ils demandent régulièrement au jeu de se mettre en marche
/// (`MachineAction::Actuate`), qui vérifie le reste.
pub(crate) struct Starter {
    /// L'attente entre deux essais, en ticks.
    pub every: u32,
    /// Du courant reçu les retient.
    pub stopped_by_power: bool,
}

impl BlockBehavior for Starter {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, 2);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            if at.grid != GridId::WORLD {
                continue;
            }
            if !self.stopped_by_power || ctx.received_power(at) == 0 {
                ctx.act(MachineAction::Actuate { pos: at.pos });
            }
            ctx.schedule(at, self.every);
        }
    }
}

/// Le comportement des actionneurs : tant que sa rotation tourne, il demande au jeu de se mettre
/// en marche. Le jeu fait le reste (`MachineAction::Actuate`).
pub(crate) struct Actuator;

/// L'attente entre deux essais d'un actionneur qui ne peut pas bouger, en ticks.
const RETRY: u32 = 10;

impl Actuator {
    fn wake(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            // Un actionneur emporté par une structure ne travaille pas.
            if at.grid != GridId::WORLD {
                continue;
            }
            let turning = ctx
                .with_block_entity(at, |e| {
                    e.caps
                        .as_ref()
                        .and_then(|c| c.kinetic.as_ref())
                        .is_some_and(|k| k.speed != 0.0)
                })
                .unwrap_or(false);
            if turning {
                ctx.act(MachineAction::Actuate { pos: at.pos });
                ctx.schedule(at, RETRY);
            }
        }
    }
}

impl BlockBehavior for Actuator {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, 2);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        self.wake(ctx, positions);
    }
}
