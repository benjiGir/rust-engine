//! Les structures mobiles dans le jeu : assembler, faire avancer, dessiner, y monter.
//!
//! - **L'assembleur** : un clic droit sur lui, dans le monde, détache du monde la structure qui
//!   y est reliée (tout ce qui touche, sauf le terrain) ; un clic droit sur lui, sur la
//!   structure, la repose (si la place est libre, arrondie au quart de tour).
//! - **Le mouvement** (système ECS) : les structures entraînées et les voitures avancent, puis la
//!   physique (`SubGrids::step_physics` : gravité, flottaison, ballons, hélices, barre, chocs)
//!   fait bouger les vaisseaux ; enfin les passagers sont portés avec leur structure.
//! - **Les passagers** : une entité qui se tient sur le pont reçoit `OnGrid` ; sa physique se fait
//!   alors dans le repère de la structure (voir `mobs::physics`), donc elle marche, saute et tombe
//!   normalement sur un pont qui avance et tourne. Un pont de vaisseau les retient jusqu'à 35°
//!   de penchant ; une structure qui tourne couchée (pont-levis, roue), jusqu'à 45°.
//! - **Le dessin** : chaque chunk local est maillé avec le mailleur du monde, et déplacé chaque
//!   image avec la transformation de la structure (voir `Renderer::set_mesh_transform`).
//!
//! Un vaisseau se modifie en vol (voir `vehicles/aboard.rs`) ; une structure entraînée ou une
//! voiture, non. Leurs machines (câbles, moteurs, hélices, leviers) continuent de tourner.

use engine_voxel::BlockId;
use engine_voxel::BlockRegistry;
use glam::IVec3;
use glam::Vec3;
use std::collections::HashMap;

use engine_ecs::{Entity, World as Ecs};
use engine_voxel::{GridId, GridPos, Grids, ShipInput, TurnAxis, stays_aboard, step_drive};

use crate::components::{Collider, OnGrid, Transform};
use crate::railway::{Railway, driving};
use crate::shared::{SharedSubGrids, StreamerExt};
use crate::{components, mobs};

/// Ce qui commande les vaisseaux à ce pas : les barres tenues (`-1` à gauche, `1` à droite) et le
/// vent.
#[derive(Debug, Clone, Default)]
pub struct ShipControl {
    pub pilots: HashMap<GridId, f32>,
    /// Un braquage imposé de l'extérieur (la commande `steer`), qui passe avant le clavier.
    pub forced: Option<(GridId, f32)>,
    /// La manche tenue (1 pour cabrer, -1 pour piquer), et celle imposée par la commande `stick`.
    pub sticks: HashMap<GridId, f32>,
    pub forced_stick: Option<(GridId, f32)>,
    /// La vitesse du vent, en blocs par seconde.
    pub wind: Vec3,
}

impl ShipControl {
    fn stick(&self, id: GridId) -> f32 {
        match self.forced_stick {
            Some((forced, stick)) if forced == id => stick,
            _ => self.sticks.get(&id).copied().unwrap_or(0.0),
        }
    }

    pub(crate) fn steer(&self, id: GridId) -> f32 {
        match self.forced {
            Some((forced, steer)) if forced == id => steer,
            _ => self.pilots.get(&id).copied().unwrap_or(0.0),
        }
    }
}

/// La vitesse du vent le plus fort, en blocs par seconde.
const GALE: f32 = 6.0;

/// Ce que le système de mouvement laisse au jeu : de combien les structures ont tourné sous les
/// pieds de leurs passagers (pour tourner la caméra des joueurs avec elles).
#[derive(Debug, Clone, Default)]
pub struct ShipEvents {
    pub turns: Vec<(Entity, f32)>,
}

/// Les blocs du terrain : une structure s'arrête à eux (voir `engine_voxel::extract`).
pub fn terrain_blocks(registry: &BlockRegistry) -> std::collections::HashSet<BlockId> {
    [
        "core:stone",
        "core:dirt",
        "core:grass",
        "core:sand",
        "core:gravel",
        "core:deepstone",
        "core:bedrock",
        "core:snow",
        "core:ice",
        "core:clay",
        "core:sandstone",
        "core:volcanic_rock",
        "core:water",
        "core:lava",
        "core:coal_ore",
        "core:iron_ore",
        "core:copper_ore",
        "core:gold_ore",
        "core:cinnabar_ore",
        "core:malachite_ore",
        "core:sapphire_ore",
        "core:jade_ore",
    ]
    .iter()
    .filter_map(|k| registry.id(k))
    .collect()
}

/// Le système de mouvement (pas fixe) : avance les structures, porte les passagers, et fait
/// monter ou descendre les entités.
pub fn update(world: &mut Ecs) {
    let Some(shared) = world.get_resource::<SharedSubGrids>().map(|s| s.0.clone()) else {
        return;
    };
    let subs = shared.borrow();
    if subs.is_empty() {
        // Plus de structure : plus de passagers.
        let riding: Vec<Entity> = {
            let mut out = Vec::new();
            world.query::<(&OnGrid,)>().for_each(|e, _| out.push(e));
            out
        };
        for e in riding {
            world.commands().remove::<OnGrid>(e);
        }
        return;
    }
    let dt = world.resource::<mobs::FixedDt>().0;
    let control = world
        .get_resource::<ShipControl>()
        .map(|c| c.clone())
        .unwrap_or_default();
    let shared_world = world.streamer();
    let streamer = shared_world.borrow();

    // Les passagers, avant que la structure ne bouge : leur position dans son repère.
    let mut riders: Vec<(Entity, GridId, Vec3)> = Vec::new();
    world
        .query::<(&OnGrid, &Transform)>()
        .for_each(|e, (g, t)| match subs.get(g.0) {
            Some(cell) => riders.push((e, g.0, cell.borrow().to_local(t.position))),
            None => world.commands().remove::<OnGrid>(e),
        });

    // Les structures dont le jeu impose le mouvement avancent d'abord.
    let mut turned: HashMap<GridId, f32> = HashMap::new();
    let mut knocks = Vec::new();
    for id in subs.ids() {
        // Les voitures roulent par trains entiers, une fois chacun.
        if subs
            .get(id)
            .expect("identifiant connu")
            .borrow()
            .rail
            .is_some()
        {
            if !turned.contains_key(&id) {
                let railway = world.get_resource::<Railway>();
                let railway = railway.as_deref();
                // Un plateau tournant l'emporte : elle ne roule pas.
                let swung = railway.and_then(|r| {
                    let mut grid = subs.get(id)?.borrow_mut();
                    r.swing(id, &mut grid, dt)
                });
                turned.extend(match swung {
                    Some(angle) => vec![(id, angle)],
                    None => driving::step(&streamer, &subs, railway, id, dt, &mut knocks),
                });
            }
            continue;
        }
        let mut grid = subs.get(id).expect("identifiant connu").borrow_mut();
        if grid.drive.is_some() {
            let angle = step_drive(&mut grid, dt);
            turned.insert(id, angle);
        }
    }
    drop(subs);
    if let Some(mut railway) = world.get_resource_mut::<Railway>() {
        railway.knocks.append(&mut knocks);
    }

    // Puis la physique : les vaisseaux, que les autres structures poussent.
    let reports = shared.borrow_mut().step_physics(
        streamer.world(),
        &|chunk| streamer.is_generated(chunk),
        &|id| ShipInput {
            steer: control.steer(id),
            wind: control.wind,
            pitch: control.stick(id),
        },
        dt,
    );
    turned.extend(reports.into_iter().map(|(id, report)| (id, report.turned)));
    let subs = shared.borrow();

    // Les passagers suivent : même position locale, nouvelle position dans le monde.
    let mut turns = Vec::new();
    for (entity, id, local) in &riders {
        let Some(cell) = subs.get(*id) else { continue };
        let grid = cell.borrow();
        // Le joueur d'une fenêtre marche à bord chez elle : elle seule le fait monter,
        // descendre et tourner (voir `net/predicted.rs`).
        let own = world.has::<components::Predicted>(*entity)
            && !world.has::<components::Driving>(*entity);
        // Un passager ne pivote avec elle qu'autour de la verticale : couchée, elle le soulève.
        let turn = match grid.axis {
            TurnAxis::Yaw if !own => turned.get(id).copied().unwrap_or(0.0),
            _ => 0.0,
        };
        if let Some(mut t) = world.get_mut::<Transform>(*entity) {
            t.position = grid.to_world(*local);
            t.yaw += turn;
        }
        if turn != 0.0 {
            turns.push((*entity, turn));
        }
        // Un passager qui a quitté le pont (sauté, tombé, ou glissé d'un pont trop penché)
        // redevient un habitant du monde.
        if !own && !stays_aboard(&grid, *local) {
            world.commands().remove::<OnGrid>(*entity);
        }
    }
    if let Some(mut events) = world.get_resource_mut::<ShipEvents>() {
        events.turns.extend(turns);
    }

    // Une entité qui se pose sur un pont y monte (en étant remise exactement dessus).
    let mut boarding: Vec<(Entity, GridId, Vec3)> = Vec::new();
    world
        .query::<(&Transform, &Collider)>()
        .for_each(|e, (t, _)| {
            if world.has::<OnGrid>(e)
                || world.has::<components::Flying>(e)
                || world.has::<components::Predicted>(e)
            {
                return;
            }
            for id in subs.ids() {
                let grid = subs.get(id).expect("identifiant connu").borrow();
                if let Some(local) = engine_voxel::boarding(&grid, t.position) {
                    boarding.push((e, id, local));
                    return;
                }
            }
        });
    for (entity, id, local) in boarding {
        let grid = subs.get(id).expect("identifiant connu").borrow();
        if let Some(mut t) = world.get_mut::<Transform>(entity) {
            t.position = grid.to_world(local);
        }
        world.commands().insert(entity, OnGrid(id));
    }
}

impl crate::server::VoxelServer {
    /// Chaque image : la barre du pilote, tant qu'il reste près de sa structure, et la caméra du
    /// joueur porté qui tourne avec elle (`ServerMsg::Turn`).
    pub fn update_helm(&mut self) {
        let mut pilots: HashMap<GridId, f32> = HashMap::new();
        let mut sticks: HashMap<GridId, f32> = HashMap::new();
        let ids: Vec<_> = self.players.iter().map(|p| p.id).collect();
        for player in ids {
            let Some(state) = self.players.get(player) else {
                continue;
            };
            let Some(id) = state.helm else {
                continue;
            };
            let at = crate::player::body(&self.ecs, state.entity).position;
            let near = self.mods.subgrids.borrow().get(id).is_some_and(|g| {
                let g = g.borrow();
                g.to_local(at).distance(g.pivot) < g.len() as f32 + 10.0
            });
            let Some(state) = self.players.get_mut(player) else {
                continue;
            };
            if near {
                *pilots.entry(id).or_default() += state.steer;
                if state.at_deck {
                    *sticks.entry(id).or_default() += state.stick;
                }
            } else {
                state.helm = None;
                state.at_deck = false;
            }
        }
        // La houle suit l'heure du serveur, que les fenêtres connaissent par `ServerMsg::Tick`.
        let seconds = self.sends.tick as f64 * f64::from(crate::player::movement::STEP_SECONDS);
        let swell = engine_voxel::Swell::new(seconds, self.weather.overcast);
        self.mods.subgrids.borrow_mut().set_swell(Some(swell));
        let wind = self.weather.wind();
        let wind = glam::Vec2::from_angle(wind.direction) * (wind.strength * GALE);
        if let Some(mut control) = self.ecs.get_resource_mut::<ShipControl>() {
            for steer in pilots.values_mut() {
                *steer = steer.clamp(-1.0, 1.0);
            }
            control.pilots = pilots;
            control.sticks = sticks;
            control.wind = Vec3::new(wind.x, 0.0, wind.y);
        }
        let turns = self
            .ecs
            .get_resource_mut::<ShipEvents>()
            .map(|mut e| std::mem::take(&mut e.turns))
            .unwrap_or_default();
        let mut by_player: HashMap<crate::player::players::PlayerId, f32> = HashMap::new();
        for (entity, turn) in turns {
            if let Some(player) = self.players.by_entity(entity) {
                *by_player.entry(player.id).or_default() += turn;
            }
        }
        for (id, turn) in by_player {
            self.replies
                .push((id, crate::net::protocol::ServerMsg::Turn(turn)));
        }
    }
}

impl crate::server::VoxelServer {
    // (lot 4b) Méthodes du serveur.
    /// Repose une structure dans le monde. Renvoie le nombre de blocs posés.
    pub fn disassemble(&mut self, id: GridId) -> Result<usize, String> {
        let shared = self.mods.subgrids.clone();
        let driven = shared
            .borrow()
            .get(id)
            .and_then(|g| g.borrow().drive.as_ref().map(|d| d.goal));
        if driven.is_some() {
            return Err("une structure entraînée se repose seule".to_string());
        }
        if shared
            .borrow()
            .get(id)
            .is_some_and(|g| g.borrow().rail.is_some())
        {
            return Err("une voiture se démonte au poste de montage".to_string());
        }
        self.land_grid(id)
    }

    /// Repose dans le monde la structure `id`, où qu'elle soit.
    pub(crate) fn land_grid(&mut self, id: GridId) -> Result<usize, String> {
        let shared = self.mods.subgrids.clone();
        let grid = shared
            .borrow_mut()
            .remove(id)
            .ok_or_else(|| "structure inconnue".to_string())?;
        let landed = engine_voxel::land(&mut self.streamer_mut(), &grid);
        let placed = match landed {
            Ok(placed) => {
                engine_voxel::restore_pegs(&grid, &mut self.mods.pegs);
                placed
            }
            Err(err) => {
                shared.borrow_mut().insert(grid);
                return Err(err.to_string());
            }
        };
        for player in self.players.iter_mut() {
            if player.helm == Some(id) {
                player.helm = None;
                player.at_deck = false;
            }
        }
        // Les machines se réveillent à leur nouvelle place.
        for pos in &placed {
            let block = self.streamer().world().block(*pos);
            if self.mods.machines.has_behavior(block) {
                let actions = self.mods.block_changed(*pos);
                self.apply_machine_actions(actions);
            }
        }
        Ok(placed.len())
    }

    /// Détache du monde la structure qui contient `pos`.
    pub fn assemble(&mut self, pos: IVec3) -> Result<GridId, String> {
        let terrain = terrain_blocks(&self.registry);
        let shared = self.mods.subgrids.clone();
        let id = {
            let mut subs = shared.borrow_mut();
            let mut streamer = self.world.borrow_mut();
            engine_voxel::assemble_structure(
                &mut streamer,
                &mut subs,
                &mut self.mods.pegs,
                pos,
                &|b| terrain.contains(&b),
            )
        }
        .map_err(|e| e.to_string())?;
        self.wake_grid(id);
        Ok(id)
    }

    /// Les machines d'une structure neuve démarrent, comme après un chargement.
    pub(crate) fn wake_grid(&mut self, id: GridId) {
        let shared = self.mods.subgrids.clone();
        let subs = shared.borrow();
        let grid = subs.get(id).expect("grille créée").borrow();
        let active: Vec<GridPos> = grid
            .cells()
            .filter(|c| self.mods.machines.has_behavior(grid.world().block(*c)))
            .map(|c| GridPos::new(id, c))
            .collect();
        drop(grid);
        let mut actions = Vec::new();
        let grids = Grids::with_subgrids(&self.world, &subs);
        self.mods
            .machines
            .grid_blocks_loaded(grids, &active, &mut actions);
        drop(subs);
        self.apply_machine_actions(actions);
    }

    fn grid_block(&self, id: GridId, cell: IVec3) -> BlockId {
        let subs = self.mods.subgrids.borrow();
        subs.get(id)
            .map_or(BlockId::AIR, |g| g.borrow().world().block(cell))
    }

    /// Le bloc de structure visé, s'il est plus près que celui du monde.
    pub fn ship_hit(&self) -> Option<(GridId, engine_voxel::RayHit)> {
        let subs = self.mods.subgrids.borrow();
        let aim = self.aim();
        let (origin, direction) = (aim.eye, aim.forward);
        let mut best: Option<(GridId, engine_voxel::RayHit)> = None;
        for id in subs.ids() {
            let grid = subs.get(id).expect("identifiant connu").borrow();
            let hit = engine_voxel::raycast(
                grid.world(),
                grid.to_local(origin),
                grid.direction_to_local(direction),
                self.players.me().gear.reach(),
            );
            if let Some(hit) = hit
                && best.is_none_or(|(_, b)| hit.distance < b.distance)
            {
                best = Some((id, hit));
            }
        }
        let world_distance = aim.hit.map_or(f32::MAX, |h| h.distance);
        best.filter(|(_, hit)| hit.distance < world_distance)
    }

    /// Un clic droit sur un bloc de structure : l'assembleur la repose, la barre la dirige,
    /// l'ancre l'immobilise, un levier ou un bouton marche ; sur le reste, on pose le bloc tenu
    /// (accroupi : toujours).
    pub fn use_ship(&mut self, sneaking: bool) -> bool {
        let Some((id, hit)) = self.ship_hit() else {
            return false;
        };
        if self
            .mods
            .subgrids
            .borrow()
            .get(id)
            .is_some_and(|g| g.borrow().drive.is_some())
        {
            self.toast("La structure est en mouvement");
            return true;
        }
        let (block, behavior) = {
            let subs = self.mods.subgrids.borrow();
            let grid = subs.get(id).expect("identifiant connu").borrow();
            let def = self
                .registry
                .def(self.registry.base(grid.world().block(hit.block_pos)));
            (def.key.clone(), def.behavior.clone())
        };
        let car = self
            .mods
            .subgrids
            .borrow()
            .get(id)
            .is_some_and(|g| g.borrow().rail.is_some());
        if car && behavior.as_deref() == Some(engine_voxel::TRAIN_CONTROLS) {
            self.use_controls(id, hit.block_pos);
            return true;
        }
        // Accroupi un bloc en main, on pose contre le coffre au lieu de l'ouvrir (pas sur une
        // voiture, où l'on ne pose rien).
        let placing = !car && sneaking && self.held_block().is_some();
        if !placing && self.open_aboard_chest(id, hit.block_pos) {
            return true;
        }
        if car
            && (self.use_car_tank(id, hit.block_pos)
                || self.use_car_firebox(id, hit.block_pos)
                || self.use_car_conductor(id, hit.block_pos))
        {
            return true;
        }
        if car
            && (self.use_car_auto_coupler(id, hit.block_pos)
                || self.use_car_handbrake(id, hit.block_pos)
                || self.use_car_dial(id, hit.block_pos, sneaking))
        {
            return true;
        }
        if self.use_car_whistle(id, hit.block_pos) || self.use_car_door(id, hit.block_pos) {
            self.punch();
            return true;
        }
        if sneaking && !car && self.held_block().is_some() {
            self.place_aboard(id, hit);
            return true;
        }
        if self.use_flight_part(id, hit, sneaking) {
            self.punch();
            return true;
        }
        match block.as_str() {
            _ if !car && self.is_anchor(self.grid_block(id, hit.block_pos)) => {
                self.use_anchor(id, hit.block_pos);
                self.punch();
            }
            "core:assembler" | "core:helm" if car => {
                self.toast("Une voiture se démonte au poste de montage");
            }
            "core:assembler" => match self.disassemble(id) {
                Ok(n) => self.toast(&format!("Structure reposée ({n} blocs)")),
                Err(err) => self.toast(&err),
            },
            "core:helm" => {
                let me = self.players.me_mut();
                if me.helm == Some(id) && !me.at_deck {
                    me.helm = None;
                    self.toast("Barre lâchée");
                } else {
                    me.helm = Some(id);
                    me.at_deck = false;
                    self.toast("À la barre : gauche et droite pour tourner");
                }
            }
            _ => {
                let used = behavior.is_some() && {
                    let subs = self.mods.subgrids.borrow();
                    let grids = Grids::with_subgrids(&self.world, &subs);
                    let mut actions = Vec::new();
                    let used = self.mods.machines.use_grid_block(
                        grids,
                        GridPos::new(id, hit.block_pos),
                        &mut actions,
                    );
                    drop(subs);
                    self.apply_machine_actions(actions);
                    used
                };
                if !used {
                    if car {
                        self.toast("Démonte la voiture au poste de montage pour la modifier");
                    } else {
                        self.place_aboard(id, hit);
                    }
                }
            }
        }
        true
    }

    /// Un clic droit sur un assembleur du monde : la structure qui y est reliée s'en détache.
    pub fn use_assembler(&mut self, sneaking: bool) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if self.registry.def(self.registry.base(block)).key != "core:assembler" {
            return false;
        }
        match self.assemble(hit.block_pos) {
            Ok(id) => {
                let size = self
                    .mods
                    .subgrids
                    .borrow()
                    .get(id)
                    .map_or(0, |g| g.borrow().len());
                // Accroupi : à l'ancre d'emblée, pour une grue qui tomberait avant qu'on
                // atteigne la sienne.
                if !sneaking || !self.anchor_new(id) {
                    self.toast(&format!("Structure assemblée ({size} blocs)"));
                }
            }
            Err(err) => self.toast(&err),
        }
        true
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::rc::Rc;
    use std::sync::Arc;

    use super::*;
    use crate::components::Velocity;
    use crate::mobs::tests::sim_at;
    use crate::mobs::{MobRegistry, spawn_mob};
    use engine_voxel::SubGrids;

    /// Un pont de 6 × 6 planches, avec douze ballons sur ses deux bords qui le tiennent en l'air
    /// d'aplomb (la portance égale le poids : il ne monte ni ne tombe), loin au-dessus du terrain.
    fn hovering_deck(world: &Ecs) -> (Rc<RefCell<SubGrids>>, GridId) {
        let registry = world.streamer().borrow().world().registry().clone();
        let mut subs = SubGrids::new(registry.clone());
        let id = subs.create();
        {
            let mut grid = subs.get(id).unwrap().borrow_mut();
            let (planks, balloon) = (
                registry.id("core:oak_planks").unwrap(),
                registry.id("core:balloon").unwrap(),
            );
            use engine_voxel::BlockAccess;
            for x in 0..6 {
                for z in 0..6 {
                    grid.set_block(IVec3::new(x, 0, z), planks);
                }
            }
            for x in 0..6 {
                for z in [0, 5] {
                    grid.set_block(IVec3::new(x, 1, z), balloon);
                }
            }
            grid.recenter();
            grid.position = Vec3::new(5.0, 150.0, 5.0);
        }
        (Rc::new(RefCell::new(subs)), id)
    }

    #[test]
    fn passengers_ride_a_moving_and_turning_deck_and_fall_off_the_edge() {
        let mut world = sim_at(Vec3::new(5.0, 40.0, 5.0), 5);
        let (subs, id) = hovering_deck(&world);
        world.insert_resource(SharedSubGrids(subs.clone()));
        world.insert_resource(ShipControl::default());
        world.insert_resource(ShipEvents::default());
        // Un cochon posé sur le pont, côté libre (z = 4) : le dessus est à y local 1.
        let pig_kind = world.resource::<Arc<MobRegistry>>().id("core:pig").unwrap();
        let start = subs
            .borrow()
            .get(id)
            .unwrap()
            .borrow()
            .to_world(Vec3::new(3.0, 1.0, 4.5));
        let pig = spawn_mob(&mut world, pig_kind, start).unwrap();
        let local_of = |world: &Ecs| {
            let position = world.get::<Transform>(pig).unwrap().position;
            subs.borrow().get(id).unwrap().borrow().to_local(position)
        };
        let before = local_of(&world);

        for _ in 0..180 {
            // Le pont avance et tourne (on le pilote à la main : ce test vérifie les passagers).
            {
                let subs = subs.borrow();
                let mut grid = subs.get(id).unwrap().borrow_mut();
                grid.velocity.x = 3.0;
                grid.yaw_rate = 0.4;
            }
            update(&mut world);
            world.apply_commands();
            crate::mobs::physics(&mut world);
        }
        assert!(world.has::<OnGrid>(pig), "il est monté sur le pont");
        let all = subs.borrow();
        let grid = all.get(id).unwrap().borrow();
        assert!(
            grid.position.x > 12.0,
            "le pont a avancé : {}",
            grid.position.x
        );
        assert!(grid.yaw > 0.5, "et tourné : {}", grid.yaw);
        // Le cochon n'a presque pas bougé dans le repère du pont, alors qu'il a voyagé.
        let after = grid.to_local(world.get::<Transform>(pig).unwrap().position);
        assert!((after - before).length() < 0.3, "{before} → {after}");
        let world_move = world.get::<Transform>(pig).unwrap().position.x - start.x;
        assert!(world_move > 5.0, "il a voyagé : {world_move}");
        assert!(
            world
                .get::<crate::components::Collider>(pig)
                .unwrap()
                .on_ground
        );
        // Le passager a tourné avec le pont.
        assert!(world.get::<Transform>(pig).unwrap().yaw > 0.5);
        drop(grid);
        drop(all);

        // Poussé hors du pont (à vitesse locale), il en descend : plus de `OnGrid`.
        {
            let subs = subs.borrow();
            let grid = subs.get(id).unwrap().borrow();
            let outside = grid.to_world(Vec3::new(3.0, 1.0, 12.0));
            drop(grid);
            world.get_mut::<Transform>(pig).unwrap().position = outside;
            world.get_mut::<Velocity>(pig).unwrap().0 = Vec3::ZERO;
        }
        update(&mut world);
        world.apply_commands();
        assert!(!world.has::<OnGrid>(pig), "il a quitté le pont");
    }

    #[test]
    fn deck_gap_finds_the_floor_under_the_feet() {
        let (subs, id) = hovering_deck(&sim_at(Vec3::new(5.0, 40.0, 5.0), 5));
        let subs = subs.borrow();
        let grid = subs.get(id).unwrap().borrow();
        // Debout sur le pont (dessus à y local 1) : écart nul.
        let gap = |at| engine_voxel::deck_gap(&grid, at);
        assert_eq!(gap(Vec3::new(3.5, 1.0, 4.5)), Some(0.0));
        // Un saut de 0,8 : écart 0,8. Trop haut ou hors du pont : rien.
        assert!((gap(Vec3::new(3.5, 1.8, 4.5)).unwrap() - 0.8).abs() < 1e-5);
        assert_eq!(gap(Vec3::new(3.5, 5.0, 4.5)), None);
        assert_eq!(gap(Vec3::new(20.5, 1.0, 4.5)), None);
    }

    #[test]
    fn terrain_blocks_are_left_in_the_world() {
        let registry = engine_voxel::BlockRegistry::builtin();
        let terrain = terrain_blocks(&registry);
        for key in ["core:stone", "core:dirt", "core:water", "core:sand"] {
            assert!(terrain.contains(&registry.id(key).unwrap()), "{key}");
        }
        for key in [
            "core:oak_planks",
            "core:glass",
            "core:cobblestone",
            "core:assembler",
        ] {
            assert!(!terrain.contains(&registry.id(key).unwrap()), "{key}");
        }
    }
}
