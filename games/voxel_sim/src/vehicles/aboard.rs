//! Modifier un vaisseau sans le reposer : miner et poser à bord, le couper en deux, jeter l'ancre.
//!
//! Un **vaisseau** est une structure que seule la physique déplace : ni entraînée par un
//! actionneur, ni voiture de train. On le modifie en vol ; sa masse suit (voir `motion/body.rs`).
//! Ce qui ne tient plus par aucune face devient un autre vaisseau (`SubGrids::split`).
//!
//! Ce qu'on y mine va droit dans l'inventaire : un objet au sol ne tient pas sur un pont.

use engine_voxel::{
    BlockAccess, BlockEntity, BlockId, GridId, GridPos, Grids, MAX_BLOCKS, PlayerBody, RayHit,
    is_supported_in,
};
use glam::{IVec3, Vec3};

use crate::components::{Collider, Mob, Transform};
use crate::events::{BlockBroken, BlockPlaced};
use crate::net::player_view::Sound;
use crate::net::protocol::{Aim, DigPhase};
use crate::player::inventory::ItemStack;
use crate::player::players::PlayerId;
use crate::server::VoxelServer;
use crate::server::intents::{dig_refusal, start_dig};
use crate::world::sound_ids::BlockSound;

/// Le bloc qu'on jette pour immobiliser un vaisseau.
const ANCHOR: &str = "core:anchor";
const FACES: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

impl VoxelServer {
    /// La structure `id` est-elle un vaisseau, qu'on peut modifier tel qu'il est ?
    pub fn is_ship(&self, id: GridId) -> bool {
        self.mods.subgrids.borrow().get(id).is_some_and(|g| {
            let g = g.borrow();
            g.drive.is_none() && g.rail.is_none()
        })
    }

    /// Le bloc d'une case d'une structure, et son état.
    fn aboard_cell(&self, id: GridId, cell: IVec3) -> Option<(BlockId, Option<BlockEntity>)> {
        let subs = self.mods.subgrids.borrow();
        let grid = subs.get(id)?.borrow();
        let block = grid.block(cell);
        (!block.is_air()).then(|| (block, grid.block_entity(cell).cloned()))
    }

    /// Le temps pour casser `block` à bord. `None` : on ne le peut pas.
    pub fn mining_time_aboard(&self, block: BlockId) -> Option<f32> {
        let def = self.registry.def(block);
        // Une case de pièces taillées se démonte pièce par pièce, ce qui ne se fait qu'au sol.
        if engine_voxel::shaped::is_shaped_block(def) {
            return None;
        }
        self.time_to_break(def)
    }

    /// Le minage d'une case de vaisseau : les mêmes règles que dans le monde.
    pub(crate) fn dig_aboard(
        &mut self,
        player: PlayerId,
        aim: Aim,
        phase: DigPhase,
        id: GridId,
        cell: IVec3,
    ) {
        match phase {
            DigPhase::Abort => self.players.me_mut().dig = None,
            DigPhase::Start => {
                self.swing();
                self.with_aim(player, aim, |game| {
                    let aimed = game.ship_hit().map(|(id, hit)| (id, hit.block_pos));
                    if aimed == Some((id, cell)) && !game.is_ship(id) {
                        game.toast("Seul un vaisseau se modifie sans être reposé");
                    }
                    if aimed != Some((id, cell)) || !game.is_ship(id) {
                        log::debug!("minage à bord refusé en {cell}");
                        game.players.me_mut().dig = None;
                        return;
                    }
                    let Some((block, _)) = game.aboard_cell(id, cell) else {
                        return;
                    };
                    game.players.me_mut().dig = game.mining_time_aboard(block).map(|time| {
                        let mut dig = start_dig(cell, block, time, 1.0 / 60.0);
                        dig.grid = Some(id);
                        dig
                    });
                });
            }
            DigPhase::Finish => {
                let Some(dig) = self.players.me_mut().dig.take() else {
                    log::warn!("minage à bord refusé : {cell} n'a pas été commencé");
                    return;
                };
                let reach = self.players.me().gear.reach();
                self.with_aim(player, aim, |game| {
                    let Some((block, _)) = game.aboard_cell(id, cell) else {
                        return;
                    };
                    // La distance se mesure dans le repère du vaisseau, qui a pu avancer.
                    let eye = {
                        let subs = game.mods.subgrids.borrow();
                        let grid = subs.get(id).expect("case lue").borrow();
                        grid.to_local(game.aim().eye)
                    };
                    let refusal = if dig.grid != Some(id) {
                        Some("commencé ailleurs")
                    } else {
                        dig_refusal(&dig, cell, block, eye, reach)
                    };
                    if let Some(why) = refusal {
                        log::warn!("minage à bord refusé en {cell} : {why}");
                        return;
                    }
                    game.break_aboard(id, cell);
                });
            }
        }
    }

    /// Casse la case `cell` d'un vaisseau : le butin, l'usure de l'outil, ce qui tenait à elle,
    /// puis la découpe si le vaisseau n'est plus d'un seul tenant.
    pub fn break_aboard(&mut self, id: GridId, cell: IVec3) -> bool {
        if !self.is_ship(id) {
            return false;
        }
        let Some((block, _)) = self.aboard_cell(id, cell) else {
            return false;
        };
        let def = self.registry.def(block).clone();
        if def.hardness < 0.0 || engine_voxel::shaped::is_shaped_block(&def) {
            return false;
        }
        let tool = self.held_tool();
        let harvest = engine_voxel::can_harvest(&def, tool.as_ref());
        let freed = self.take_aboard(id, cell, tool.as_ref().map(|t| t.kind), harvest);
        if harvest {
            let points = self.roll_range(def.xp);
            self.grant_xp(points);
        }
        if tool.is_some() && def.hardness > 0.0 && self.wear_held() {
            log::info!("l'outil s'est cassé");
            self.sound("core:break_glass");
        }
        self.exert(self.hunger_rules.mine);
        self.drop_unsupported(id, freed);
        self.settle_ship(id);
        true
    }

    /// Retire un bloc d'un vaisseau et en ramasse le butin et le contenu. Renvoie les cases
    /// vidées (deux pour une porte ou un lit).
    fn take_aboard(
        &mut self,
        id: GridId,
        cell: IVec3,
        tool: Option<engine_voxel::ToolKind>,
        harvest: bool,
    ) -> Vec<IVec3> {
        let shared = self.mods.subgrids.clone();
        let (block, entity, partner, at) = {
            let subs = shared.borrow();
            let Some(grid) = subs.get(id) else {
                return Vec::new();
            };
            let mut grid = grid.borrow_mut();
            let block = grid.block(cell);
            // Un grand coffre se sépare d'abord : chaque moitié garde sa part.
            engine_voxel::blocks::double_chest::split(&mut *grid, cell);
            let entity = grid.block_entity(cell).cloned();
            let partner = engine_voxel::blocks::paired_block::partner(&self.registry, cell, block)
                .filter(|&(p, expected)| grid.block(p) == expected)
                .map(|(p, _)| p);
            let at = grid.cell_center_in_world(cell);
            grid.set_block(cell, BlockId::AIR);
            (block, entity, partner, at)
        };
        let mut gained = self.contents_of(block, entity.as_ref());
        gained.extend(self.roll_loot(block, tool, harvest));
        let spot = at.floor().as_ivec3();
        for stack in gained {
            let left = self.collect_stack(stack);
            if left > 0 {
                self.drop_stack(
                    spot,
                    ItemStack {
                        count: left,
                        ..stack
                    },
                );
            }
        }
        self.sound_near(
            Sound::Block {
                block: block.0,
                kind: BlockSound::Break,
            },
            at,
        );
        // Les quêtes et les mods le voient comme un bloc cassé.
        crate::events::send(
            &self.ecs,
            BlockBroken {
                grid: id,
                pos: cell,
                block,
                player: Some(self.players.current_id()),
            },
        );
        let freed: Vec<IVec3> = std::iter::once(cell).chain(partner).collect();
        for &c in &freed {
            self.notify_aboard(id, c);
        }
        freed
    }

    /// Prévient les machines d'un vaisseau qu'une case a changé.
    pub(crate) fn notify_aboard(&mut self, id: GridId, cell: IVec3) {
        let shared = self.mods.subgrids.clone();
        let mut actions = Vec::new();
        {
            let subs = shared.borrow();
            if subs.get(id).is_none() {
                return;
            }
            let grids = Grids::with_subgrids(&self.world, &subs);
            self.mods
                .machines
                .grid_block_changed(grids, GridPos::new(id, cell), &mut actions);
        }
        self.apply_machine_actions(actions);
    }

    /// Ce qui tenait aux cases vidées (une torche, une fleur) tombe à son tour.
    fn drop_unsupported(&mut self, id: GridId, mut freed: Vec<IVec3>) {
        while let Some(cell) = freed.pop() {
            for d in FACES {
                let n = cell + d;
                let Some((block, _)) = self.aboard_cell(id, n) else {
                    continue;
                };
                let def = self.registry.def(block);
                let held = {
                    let subs = self.mods.subgrids.borrow();
                    let grid = subs.get(id).expect("case lue").borrow();
                    is_supported_in(grid.world(), &self.registry, n, def.support)
                };
                if !held {
                    let harvest = engine_voxel::can_harvest(def, None);
                    freed.extend(self.take_aboard(id, n, None, harvest));
                }
            }
        }
    }

    /// Après un bloc retiré : les morceaux détachés deviennent des vaisseaux, un vaisseau vide
    /// disparaît, et la barre suit le morceau qui en a une.
    pub(crate) fn settle_ship(&mut self, id: GridId) {
        let shared = self.mods.subgrids.clone();
        let pieces = shared.borrow_mut().split(id);
        for &piece in &pieces {
            // Le vaisseau d'origine oublie ce qui est parti, le nouveau démarre ses machines.
            let moved: Vec<IVec3> = shared
                .borrow()
                .get(piece)
                .map(|g| g.borrow().cells().collect())
                .unwrap_or_default();
            for cell in moved {
                self.notify_aboard(id, cell);
            }
            self.wake_grid(piece);
        }
        if !pieces.is_empty() {
            self.toast(&format!(
                "La structure se sépare en {} morceaux",
                pieces.len() + 1
            ));
        }
        if shared
            .borrow()
            .get(id)
            .is_some_and(|g| g.borrow().is_empty())
        {
            shared.borrow_mut().remove(id);
        }
        // Les pilotes suivent le morceau qui garde les commandes.
        if !self.has_helm(id) {
            let next = pieces.into_iter().find(|&p| self.has_helm(p));
            for player in self.players.iter_mut() {
                if player.helm == Some(id) {
                    player.helm = next;
                }
            }
        }
    }

    fn has_helm(&self, id: GridId) -> bool {
        self.mods.subgrids.borrow().get(id).is_some_and(|g| {
            let g = g.borrow();
            g.cells().any(|c| {
                let def = self.registry.def(self.registry.base(g.block(c)));
                def.key == "core:helm" || def.flight == Some(engine_voxel::FlightPart::Deck)
            })
        })
    }

    /// Pose le bloc tenu contre la case visée d'un vaisseau. `false` : rien n'a été posé.
    pub fn place_aboard(&mut self, id: GridId, hit: RayHit) -> bool {
        if !self.is_ship(id) || hit.normal == IVec3::ZERO {
            return false;
        }
        let Some(block) = self.held_block() else {
            return false;
        };
        let def = self.registry.def(block);
        // Une grande voie et un bogie ne vivent que dans le monde.
        let rooted = engine_voxel::track_axis(&self.registry, block).is_some()
            || def.behavior.as_deref() == Some(engine_voxel::BOGIE);
        if rooted {
            self.toast("Cela ne se pose qu'au sol");
            return false;
        }
        let aim = self.aim();
        let pos = hit.block_pos + hit.normal;
        let (forward, hit_y, full) = {
            let subs = self.mods.subgrids.borrow();
            let grid = subs.get(id).expect("vaisseau").borrow();
            let forward = grid.direction_to_local(aim.forward);
            let point = grid.to_local(aim.eye) + forward * hit.distance;
            (
                forward,
                point.y - hit.block_pos.y as f32,
                grid.len() >= MAX_BLOCKS,
            )
        };
        if full {
            self.toast(&format!("La structure a déjà {MAX_BLOCKS} blocs"));
            return false;
        }
        let paired = self.paired_placement(pos, block, forward);
        let parts: Vec<(IVec3, BlockId)> = match paired {
            Some(parts) => parts.to_vec(),
            None => vec![(
                pos,
                self.registry
                    .placement_variant(block, forward, hit.normal, hit_y),
            )],
        };
        if !parts.iter().all(|&(p, _)| self.free_aboard(id, p)) {
            return false;
        }
        // Un support : à bord seulement, le monde n'en donne pas.
        let (below, first) = parts[0];
        let supported = {
            let subs = self.mods.subgrids.borrow();
            let grid = subs.get(id).expect("vaisseau").borrow();
            let support = self.registry.def(first).support;
            let paired_stands = paired.is_none() || !grid.block(below - IVec3::Y).is_air();
            paired_stands && is_supported_in(grid.world(), &self.registry, below, support)
        };
        if !supported {
            return false;
        }
        let shared = self.mods.subgrids.clone();
        let at = {
            let subs = shared.borrow();
            let mut grid = subs.get(id).expect("vaisseau").borrow_mut();
            for &(p, b) in &parts {
                grid.set_block(p, b);
                let def = self.registry.def(b);
                let state = def
                    .behavior
                    .as_deref()
                    .and_then(|behavior| engine_voxel::placement_state(behavior, forward));
                if let Some(state) = state {
                    grid.set_block_entity(p, Some(state));
                }
                // Une structure chevillée garde ce qu'on lui ajoute quand on la réassemble.
                if !grid.pegs().is_empty() {
                    grid.peg(hit.block_pos, p);
                }
            }
            if parts.len() > 1 && !grid.pegs().is_empty() {
                grid.peg(parts[0].0, parts[1].0);
            }
            grid.cell_center_in_world(pos)
        };
        for &(p, _) in &parts {
            self.notify_aboard(id, p);
        }
        self.sound_near(
            Sound::Block {
                block: parts[0].1.0,
                kind: BlockSound::Place,
            },
            at,
        );
        crate::events::send(
            &self.ecs,
            BlockPlaced {
                grid: id,
                pos: parts[0].0,
                block: parts[0].1,
                player: Some(self.players.current_id()),
            },
        );
        self.players.me_mut().inventory.consume_selected();
        self.punch();
        true
    }

    /// Le bloc que pose l'objet tenu en main.
    pub(crate) fn held_block(&mut self) -> Option<BlockId> {
        let item = self.players.me_mut().inventory.selected_item()?;
        let def = self.content.items.get(item);
        if def.key.ends_with("bucket") || def.key == "core:flask" {
            return None;
        }
        def.block
            .or_else(|| def.plants.as_deref().and_then(|key| self.registry.id(key)))
            .or_else(|| def.places.as_deref().and_then(|key| self.registry.id(key)))
    }

    /// La case `cell` d'un vaisseau est-elle vide, hors du terrain et sans personne dedans ?
    fn free_aboard(&self, id: GridId, cell: IVec3) -> bool {
        let subs = self.mods.subgrids.borrow();
        let Some(grid) = subs.get(id) else {
            return false;
        };
        let grid = grid.borrow();
        if !grid.block(cell).is_air() {
            return false;
        }
        let center = grid.cell_center_in_world(cell).floor().as_ivec3();
        if self.streamer().world().is_solid(center) {
            return false;
        }
        let blocks = |feet: Vec3, width: f32, height: f32| {
            PlayerBody::with_size(grid.to_local(feet), width, height).overlaps_block(cell)
        };
        let mut taken = self.players.iter().any(|p| {
            let body = crate::player::body(&self.ecs, p.entity);
            blocks(body.position, body.width, body.height)
        });
        self.ecs
            .query::<(&Transform, &Collider, &Mob)>()
            .for_each(|_, (t, c, _)| taken |= blocks(t.position, c.width, c.height));
        !taken
    }

    /// Un clic droit sur une ancre de vaisseau : la jeter, ou la relever.
    pub(crate) fn use_anchor(&mut self, id: GridId, cell: IVec3) {
        let shared = self.mods.subgrids.clone();
        let text = {
            let subs = shared.borrow();
            let Some(grid) = subs.get(id) else { return };
            let mut grid = grid.borrow_mut();
            if grid.anchor().is_some() {
                grid.set_anchor(None);
                "Ancre relevée".to_string()
            } else {
                match grid.anchor_depth(self.streamer().world(), cell) {
                    Some(depth) => {
                        grid.set_anchor(Some(cell));
                        format!("Ancre jetée, le sol est à {depth} blocs")
                    }
                    None => format!(
                        "La chaîne n'atteint pas le sol ({} blocs au plus)",
                        engine_voxel::ANCHOR_REACH
                    ),
                }
            }
        };
        self.toast(&text);
    }

    /// Jette d'emblée l'ancre d'une structure qu'on vient d'assembler. `false` si elle n'en a
    /// pas ; sinon le message dit si la chaîne touche le sol.
    pub(crate) fn anchor_new(&mut self, id: GridId) -> bool {
        let cell = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id).map(std::cell::RefCell::borrow) else {
                return false;
            };
            let mut anchors: Vec<IVec3> = grid
                .cells()
                .filter(|&c| self.is_anchor(grid.world().block(c)))
                .collect();
            anchors.sort_unstable_by_key(IVec3::to_array);
            anchors.first().copied()
        };
        let Some(cell) = cell else { return false };
        self.use_anchor(id, cell);
        true
    }

    /// Cette structure a-t-elle une ancre en `cell` ?
    pub(crate) fn is_anchor(&self, block: BlockId) -> bool {
        self.registry.def(self.registry.base(block)).key == ANCHOR
    }
}

#[cfg(test)]
mod tests;
