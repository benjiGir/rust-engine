//! Les gestes : choisir un tronçon, tirer la voie, la défaire.

use engine_voxel::{BlockId, TrackError, TrackLink};
use glam::IVec3;

use super::Railway;
use crate::player::inventory::ItemStack;
use crate::server::VoxelServer;

impl VoxelServer {
    fn is_track(&self, pos: IVec3) -> bool {
        let block = self.streamer().world().block(pos);
        engine_voxel::track_axis(&self.registry, block).is_some()
    }

    fn links_at(&self, pos: IVec3) -> Vec<TrackLink> {
        engine_voxel::track_links(self.streamer().block_entity(pos))
    }

    fn set_links(&mut self, pos: IVec3, links: &[TrackLink]) -> bool {
        // L'aiguilleur du tronçon survit aux liaisons qu'on tend ou défait.
        let switch = engine_voxel::track_switch(self.streamer().block_entity(pos));
        let entity = engine_voxel::track_entity_with(links, switch);
        self.streamer_mut().set_block_entity(pos, Some(entity))
    }

    /// Le tronçon choisi par le joueur `id`.
    pub(crate) fn track_anchor(&self, id: crate::player::players::PlayerId) -> Option<[i32; 3]> {
        let railway = self.ecs.get_resource::<Railway>()?;
        railway.anchors.get(&id).map(IVec3::to_array)
    }

    /// Un clic droit, de la voie en main : choisir un tronçon, ou tirer la voie jusqu'à la case
    /// visée. `false` : rien de tel, le tronçon se pose comme un bloc.
    pub fn use_track(&mut self, sneaking: bool) -> bool {
        let held = self.players.me().inventory.selected_item();
        let Some((item, base)) = held.and_then(|item| {
            let block = self.content.items.get(item).block?;
            (self.registry.def(block).behavior.as_deref() == Some(engine_voxel::TRACK))
                .then_some((item, block))
        }) else {
            return false;
        };
        let player = self.players.current_id();
        let Some(anchor) = self.track_anchor(player).map(IVec3::from_array) else {
            let Some(hit) = self.aim().hit else {
                return false;
            };
            if sneaking || !self.is_track(hit.block_pos) {
                return false;
            }
            self.ecs
                .resource_mut::<Railway>()
                .anchors
                .insert(player, hit.block_pos);
            self.punch();
            self.sound("core:place_soft");
            self.toast("Voie choisie : clic droit plus loin pour la tirer (accroupi pour annuler)");
            return true;
        };
        let aim = self.aim();
        let target = aim.hit.and_then(|hit| {
            let streamer = self.streamer();
            engine_voxel::track_target(&self.registry, streamer.world(), hit.block_pos, hit.normal)
        });
        if sneaking || target == Some(anchor) || !self.is_track(anchor) {
            self.ecs.resource_mut::<Railway>().anchors.remove(&player);
            self.toast("Tracé abandonné");
            return true;
        }
        let Some(target) = target else {
            return true;
        };
        let planned = engine_voxel::plan_track(&self.streamer(), anchor, target, aim.forward);
        let plan = match planned {
            Ok(plan) => plan,
            Err(error) => {
                self.toast(error.message());
                return true;
            }
        };
        // Les rails neufs ont l'écartement de la voie en main : il doit être celui du départ.
        let gauge = |block| engine_voxel::track_is_narrow(&self.registry, block);
        if gauge(base) != gauge(self.streamer().world().block(anchor)) {
            self.toast(TrackError::Gauge.message());
            return true;
        }
        let held = self.players.me().inventory.count(item);
        if held < plan.cost {
            self.toast(&format!("Il faut {} voies (tu en as {held})", plan.cost));
            return true;
        }
        if let Some(axis) = plan.new_end {
            let block = self.registry.variant(base, &[axis]);
            if !self.edit(target, block) {
                self.toast(TrackError::Occupied.message());
                return true;
            }
        }
        // Les deux bouts notent la liaison ; une trace morte vers la même case est remplacée.
        let there = plan.link.mirrored();
        for (pos, link) in [(anchor, plan.link), (target, there)] {
            let mut links = self.links_at(pos);
            links.retain(|l| l.other() != link.other());
            links.push(link);
            self.set_links(pos, &links);
        }
        self.players.me_mut().inventory.remove(item, plan.cost);
        self.ecs.resource_mut::<Railway>().anchors.remove(&player);
        self.punch();
        self.sound("core:place_hard");
        self.toast(&format!(
            "Voie posée : {} blocs, {} voies",
            plan.path.length().round(),
            plan.cost
        ));
        true
    }

    /// Le tronçon en `pos` vient d'être remplacé : ses liaisons se défont des deux côtés, leurs
    /// rails tombent là, et les tracés commencés depuis lui sont oubliés.
    pub(crate) fn unlink_track(&mut self, pos: IVec3, old: BlockId, links: Vec<TrackLink>) {
        if let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() {
            railway.anchors.retain(|_, anchor| *anchor != pos);
        }
        let item = self.content.items.of_block(self.registry.base(old));
        for link in links {
            let other = pos + link.other();
            let mut theirs = self.links_at(other);
            // Seule une liaison que l'autre bout confirme est rendue : jamais deux fois.
            let Some(index) = theirs.iter().position(|l| *l == link.mirrored()) else {
                continue;
            };
            theirs.remove(index);
            if !self.set_links(other, &theirs) {
                continue;
            }
            if let Some(item) = item {
                let cost = link.cost(pos);
                if cost > 0 {
                    self.drop_stack(pos, ItemStack::new(item, cost));
                }
            }
        }
    }
}
