//! Le bâtisseur au travail : ce qui lui reste à poser, ce que ça coûte, et un bloc à la fois.
//!
//! Les blocs se posent de bas en haut. Une case prise par autre chose est sautée ; un bloc dont
//! le support manque, dont le chunk n'est pas chargé, qu'un joueur ou une créature gêne ou dont
//! les matériaux manquent attend un passage suivant, sans arrêter les autres.

use std::collections::HashMap;
use std::sync::Arc;

use engine_voxel::{
    BUILDER, BlockAccess, BlockId, ChunkStreamer, GridPos, Planned, World, chest_storage_pos,
    copy_of, layout_of, shaped, would_stay,
};
use glam::IVec3;

use super::{
    BuilderSettings, Builders, Cached, Design, Material, PREVIEW_MAX, Preview, Report, design_of,
    origin,
};
use crate::server::VoxelServer;
use crate::shaping::materials;

/// Tous les combien de pas fixes les rapports et les aperçus sont refaits.
const EVERY: u64 = 10;

/// Les directions des quatre valeurs d'un état d'orientation horizontale.
const FRONTS: [IVec3; 4] = [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X];

const SIDES: [IVec3; 6] = [
    IVec3::NEG_Y,
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Z,
    IVec3::NEG_Z,
    IVec3::Y,
];

/// Ce qu'un bloc coûte : (objet, `damage`, nombre).
type Cost = Vec<(engine_voxel::ItemId, u32, u32)>;
/// Ce que des coffres tiennent, par objet et `damage`.
type Stock = HashMap<(engine_voxel::ItemId, u32), u32>;

/// L'état de la place d'un bloc à poser.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Spot {
    Done,
    Occupied,
    /// Libre.
    Free,
    NotLoaded,
}

/// Le chantier d'un bâtisseur : son gabarit, tourné et placé.
pub(crate) struct Site {
    pub origin: IVec3,
    pub plan: Arc<Vec<Planned>>,
}

impl VoxelServer {
    /// Le bloc `pos` est-il un bâtisseur chargé ?
    pub(crate) fn is_builder(&self, pos: IVec3) -> bool {
        let streamer = self.streamer();
        streamer.is_generated(World::chunk_containing(pos.as_vec3()))
            && self
                .registry
                .def(streamer.world().block(pos))
                .behavior
                .as_deref()
                == Some(BUILDER)
    }

    pub(crate) fn builder_settings(&self, pos: IVec3) -> BuilderSettings {
        self.streamer()
            .block_entity(pos)
            .map(|e| BuilderSettings::read(&e.data))
            .unwrap_or_default()
    }

    /// La pile rangée dans le bâtisseur `pos`.
    pub(crate) fn builder_slot(&self, pos: IVec3) -> Option<engine_voxel::ItemStack> {
        self.streamer()
            .block_entity(pos)?
            .caps
            .as_ref()?
            .inventory
            .as_ref()?
            .slots
            .first()?
            .clone()
    }

    /// Le chantier du bâtisseur `pos` (`None` : sans gabarit).
    pub(crate) fn site(&mut self, pos: IVec3) -> Option<Site> {
        if !self.is_builder(pos) {
            return None;
        }
        let held = self.builder_slot(pos)?;
        let settings = self.builder_settings(pos);
        let forward = {
            let streamer = self.streamer();
            let def = self.registry.def(streamer.world().block(pos));
            let front = def.state_values.first().copied().unwrap_or(0);
            // Le chantier est derrière la façade : posé face à soi, il bâtit devant le joueur.
            -FRONTS[usize::from(front) % 4]
        };
        let key = pos.to_array();
        let cached = self
            .ecs
            .resource::<Builders>()
            .plans
            .get(&key)
            .filter(|c| c.damage == held.damage && c.turns == settings.turns)
            .map(|c| (c.plan.clone(), c.size));
        let (plan, size) = match cached {
            Some(known) => known,
            None => {
                let Design { template, .. } = design_of(held.damage)?;
                let plan = Arc::new(template.plan(&self.registry, settings.turns));
                let size = template.turned_extent(settings.turns);
                self.ecs.resource_mut::<Builders>().plans.insert(
                    key,
                    Cached {
                        damage: held.damage,
                        turns: settings.turns,
                        plan: plan.clone(),
                        size,
                    },
                );
                (plan, size)
            }
        };
        Some(Site {
            origin: origin(pos, forward, size, settings.offset),
            plan,
        })
    }

    /// La place `pos` pour le bloc `planned`.
    fn spot(&self, streamer: &ChunkStreamer, pos: IVec3, planned: &Planned) -> Spot {
        let cells = [(pos, planned.block)].into_iter().chain(
            planned
                .pair
                .map(|(other, block)| (pos + other - planned.at, block)),
        );
        let (mut done, mut free) = (true, true);
        for (at, wanted) in cells {
            if !streamer.is_generated(World::chunk_containing(at.as_vec3())) {
                return Spot::NotLoaded;
            }
            let there = streamer.world().block(at);
            let def = self.registry.def(there);
            let same = if shaped::is_shaped_block(self.registry.def(wanted)) {
                there == wanted
                    && streamer
                        .block_entity(at)
                        .is_some_and(|e| e.data == planned.data)
            } else {
                there == wanted
                    || copy_of(&self.registry, &self.content.items, there) == Some(wanted)
            };
            done &= same;
            free &= there.is_air() || def.liquid;
        }
        match (done, free) {
            (true, _) => Spot::Done,
            (false, true) => Spot::Free,
            (false, false) => Spot::Occupied,
        }
    }

    /// Ce que coûte un bloc (`None` : il ne peut plus être payé, un mod a disparu).
    fn cost(&self, planned: &Planned) -> Option<Cost> {
        let items = &self.content.items;
        if !shaped::is_shaped_block(self.registry.def(planned.block)) {
            let item = items
                .of_block(planned.block)
                .or_else(|| engine_voxel::seed_of(&self.registry, items, planned.block))?;
            return Some(vec![(item, 0, 1)]);
        }
        // Une case de formes coûte exactement les pièces qu'elle rendrait cassée.
        let cell = shaped::Shaped::decode(&planned.data)?;
        let mut cost: Cost = Vec::new();
        for part in &cell.parts {
            let material = cell.material_of(part);
            self.registry.id(material)?;
            let damage = materials::number_of(material);
            for (kind, count) in part.piece.drops() {
                let item = items.id(kind.key())?;
                match cost.iter_mut().find(|c| c.0 == item && c.1 == damage) {
                    Some(line) => line.2 += count,
                    None => cost.push((item, damage, count)),
                }
            }
        }
        Some(cost)
    }

    /// Les coffres qui touchent le bâtisseur `pos` : la place de leur inventaire et le nombre de
    /// leurs cases de rangement.
    fn supplies(&self, pos: IVec3) -> Vec<(IVec3, usize)> {
        let streamer = self.streamer();
        let mut chests: Vec<(IVec3, usize)> = Vec::new();
        for side in SIDES {
            let at = chest_storage_pos(&*streamer, pos + side);
            if chests.iter().any(|c| c.0 == at) {
                continue;
            }
            if let Some(layout) = layout_of(&self.registry, streamer.world().block(at)) {
                chests.push((at, layout.main));
            }
        }
        chests
    }

    fn stock(&self, chests: &[(IVec3, usize)]) -> Stock {
        let streamer = self.streamer();
        let mut stock = Stock::new();
        for &(at, main) in chests {
            let Some(inventory) = streamer
                .block_entity(at)
                .and_then(|e| e.caps.as_ref()?.inventory.as_ref())
            else {
                continue;
            };
            for stack in inventory.slots.iter().take(main).flatten() {
                if let Some(item) = self.content.items.id(&stack.item) {
                    *stock.entry((item, stack.damage)).or_insert(0) += stack.count;
                }
            }
        }
        stock
    }

    /// Retire `cost` des coffres, qui le contiennent (voir [`Self::stock`]).
    fn pay(&mut self, chests: &[(IVec3, usize)], cost: &Cost) {
        for &(item, damage, mut count) in cost {
            let key = self.content.items.get(item).key.clone();
            for &(at, main) in chests {
                if count == 0 {
                    break;
                }
                let mut streamer = self.streamer_mut();
                let Some(inventory) = streamer
                    .block_entity_mut(at)
                    .and_then(|e| e.caps.as_mut()?.inventory.as_mut())
                else {
                    continue;
                };
                for slot in inventory.slots.iter_mut().take(main) {
                    if let Some(stack) = slot
                        .as_mut()
                        .filter(|s| s.item == key && s.damage == damage)
                    {
                        let n = count.min(stack.count);
                        stack.count -= n;
                        count -= n;
                        if stack.count == 0 {
                            *slot = None;
                        }
                    }
                }
            }
        }
        for &(at, _) in chests {
            self.mods.machines.wake(GridPos::world(at));
        }
    }

    /// Un joueur ou une créature gêne-t-il la pose de `block` en `pos` ?
    fn in_the_way(&self, pos: IVec3, block: BlockId) -> bool {
        self.registry.def(block).solid
            && (self.mob_overlaps(pos)
                || self
                    .players
                    .entities()
                    .into_iter()
                    .any(|e| crate::player::body(&self.ecs, e).overlaps_block(pos)))
    }

    /// Pose le bloc `planned` en `pos`. Les matériaux ne sont retirés que s'il l'est.
    fn raise(&mut self, pos: IVec3, planned: &Planned) -> bool {
        if let Some((other, block)) = planned.pair {
            let other = pos + other - planned.at;
            if !self
                .streamer_mut()
                .place_pair([(pos, planned.block), (other, block)])
            {
                return false;
            }
            self.announce(pos, planned.block);
            for at in [pos, other] {
                self.after_edit(at);
            }
            return true;
        }
        if shaped::is_shaped_block(self.registry.def(planned.block)) {
            let Some(cell) = shaped::Shaped::decode(&planned.data) else {
                return false;
            };
            if !shaped::store(&mut self.streamer_mut(), pos, &cell) {
                return false;
            }
            self.announce(pos, planned.block);
            self.after_edit(pos);
            return true;
        }
        if !self.edit_by(pos, planned.block, None) {
            return false;
        }
        if let Some(entity) = planned.entity(&self.registry) {
            self.streamer_mut().set_block_entity(pos, Some(entity));
        }
        true
    }

    fn announce(&mut self, pos: IVec3, block: BlockId) {
        crate::events::send(
            &self.ecs,
            crate::events::BlockPlaced {
                grid: engine_voxel::GridId::WORLD,
                pos,
                block,
                player: None,
            },
        );
    }

    /// Un bâtisseur qui tourne demande son bloc suivant.
    pub fn build_step(&mut self, pos: IVec3) {
        if !self.is_builder(pos) {
            return;
        }
        let mut settings = self.builder_settings(pos);
        if !settings.running {
            return;
        }
        let Some(site) = self.site(pos) else {
            return;
        };
        let chests = self.supplies(pos);
        let stock = self.stock(&chests);
        // Reste-t-il quelque chose à faire plus tard ?
        let mut pending = false;
        for planned in site.plan.iter() {
            let at = site.origin + planned.at;
            let spot = self.spot(&self.streamer(), at, planned);
            match spot {
                Spot::Done | Spot::Occupied => continue,
                Spot::NotLoaded => {
                    pending = true;
                    continue;
                }
                Spot::Free => {}
            }
            let Some(cost) = self.cost(planned) else {
                continue;
            };
            pending = true;
            if cost
                .iter()
                .any(|&(item, damage, count)| stock.get(&(item, damage)).copied() < Some(count))
            {
                continue;
            }
            let pair = planned.pair.map(|(o, b)| (at + o - planned.at, b));
            let stays = would_stay(&self.streamer(), at, planned.block);
            let blocked = self.in_the_way(at, planned.block)
                || pair.is_some_and(|(o, b)| self.in_the_way(o, b));
            if !stays || blocked || !self.raise(at, planned) {
                continue;
            }
            self.pay(&chests, &cost);
            self.built(pos, at, planned.block);
            return;
        }
        if !pending {
            settings.running = false;
            self.store_settings(pos, settings);
            self.ecs
                .resource_mut::<Builders>()
                .previewed
                .remove(&pos.to_array());
        }
    }

    /// Le son et la poussière d'un bloc posé à distance.
    fn built(&mut self, builder: IVec3, at: IVec3, block: BlockId) {
        self.sound_near(
            crate::net::player_view::Sound::Block {
                block: block.0,
                kind: crate::world::sound_ids::BlockSound::Place,
            },
            at.as_vec3() + glam::Vec3::splat(0.5),
        );
        self.dust(builder, at);
    }

    pub(crate) fn store_settings(&mut self, pos: IVec3, settings: BuilderSettings) {
        let mut streamer = self.streamer_mut();
        if let Some(entity) = streamer.ensure_block_entity(pos) {
            entity.data = settings.write();
        }
    }

    /// Où en est le bâtisseur `pos`.
    pub(crate) fn report(&mut self, pos: IVec3) -> Report {
        let Some(site) = self.site(pos) else {
            return Report::default();
        };
        let chests = self.supplies(pos);
        let mut left = self.stock(&chests);
        let mut report = Report {
            total: site.plan.len() as u32,
            ..Report::default()
        };
        let mut needed: Stock = Stock::new();
        for planned in site.plan.iter() {
            let spot = self.spot(&self.streamer(), site.origin + planned.at, planned);
            match spot {
                Spot::Done => report.placed += 1,
                Spot::Occupied => report.occupied += 1,
                Spot::Free | Spot::NotLoaded => {
                    for (item, damage, count) in self.cost(planned).unwrap_or_default() {
                        *needed.entry((item, damage)).or_insert(0) += count;
                    }
                }
            }
        }
        for ((item, damage), count) in needed {
            let have = left.entry((item, damage)).or_insert(0);
            if count > *have {
                report.missing.push(Material {
                    item: self.content.items.get(item).key.clone(),
                    damage,
                    count: count - *have,
                });
            }
        }
        report
            .missing
            .sort_by(|a, b| (b.count, &a.item, a.damage).cmp(&(a.count, &b.item, b.damage)));
        report
    }

    /// Les blocs qu'il reste à poser au bâtisseur `pos`.
    fn preview(&mut self, pos: IVec3) -> Option<Preview> {
        let site = self.site(pos)?;
        let streamer = self.streamer();
        let mut cells = Vec::new();
        for planned in site.plan.iter() {
            let at = site.origin + planned.at;
            if self.spot(&streamer, at, planned) == Spot::Done {
                continue;
            }
            cells.push((at.to_array(), planned.block.0));
            if let Some((other, block)) = planned.pair {
                cells.push(((at + other - planned.at).to_array(), block.0));
            }
            if cells.len() >= PREVIEW_MAX {
                break;
            }
        }
        Some(Preview {
            builder: pos.to_array(),
            cells,
        })
    }

    /// À chaque pas : refaire les rapports des écrans ouverts et les aperçus demandés.
    pub fn tend_builders(&mut self) {
        if !self.sim_step.is_multiple_of(EVERY) {
            return;
        }
        let watched = self.watched_builders();
        let Some(builders) = self.ecs.get_resource::<Builders>() else {
            return;
        };
        let previewed: Vec<[i32; 3]> = builders.previewed.iter().copied().collect();
        drop(builders);
        let mut reports = std::collections::BTreeMap::new();
        for pos in watched {
            reports.insert(pos.to_array(), self.report(pos));
        }
        let mut previews = Vec::new();
        let mut gone = Vec::new();
        for key in previewed {
            let pos = IVec3::from_array(key);
            let loaded = self
                .streamer()
                .is_generated(World::chunk_containing(pos.as_vec3()));
            if !loaded {
                continue;
            }
            match self.preview(pos) {
                Some(preview) => previews.push(preview),
                None => gone.push(key),
            }
        }
        let mut builders = self.ecs.resource_mut::<Builders>();
        for key in gone {
            builders.previewed.remove(&key);
            builders.plans.remove(&key);
        }
        builders.reports = reports;
        builders.previews = previews;
    }
}
