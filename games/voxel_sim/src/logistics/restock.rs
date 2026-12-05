//! La **jauge de réapprovisionnement** : posée sur un coffre, elle commande au réseau ce qui lui
//! manque pour y garder une quantité d'un objet. Un clic droit avec une pile en main lui dit quoi
//! et combien ; son écran, de quel réseau et à quelle adresse.
//!
//! Ce qui est commandé mais pas encore arrivé est retenu comme **attendu**, pour ne pas commander
//! deux fois pendant qu'un colis voyage. Sans arrivage pendant [`PATIENCE`], on recommence.

use engine_voxel::{BlockAccess, gauge_data, gauge_settings};
use glam::IVec3;

use super::play::DepotView;
use super::{DepotKind, Depots};
use crate::server::VoxelServer;

/// Les secondes sans arrivage après lesquelles une jauge n'attend plus rien.
pub const PATIENCE: f32 = 120.0;

/// Ce qu'une jauge attend.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Promise {
    expected: u32,
    /// Ce que contenait le coffre au dernier passage.
    seen: u32,
    waited: f32,
}

impl Promise {
    /// Un passage : le coffre contient `held`. Les arrivages s'ôtent de l'attendu.
    fn observe(&mut self, held: u32, dt: f32) {
        let arrived = held.saturating_sub(self.seen);
        self.seen = held;
        self.expected = self.expected.saturating_sub(arrived);
        self.waited = if arrived > 0 || self.expected == 0 {
            0.0
        } else {
            self.waited + dt
        };
        if self.waited >= PATIENCE {
            self.expected = 0;
        }
    }

    /// Ce qui manque pour atteindre `target`.
    fn missing(&self, target: u32) -> u32 {
        target.saturating_sub(self.seen.saturating_add(self.expected))
    }
}

impl VoxelServer {
    /// Un clic droit avec une pile en main sur une jauge : elle surveillera cet objet, en gardant
    /// autant que la pile. `false` : main vide.
    pub(super) fn watch_held(&mut self, pos: IVec3) -> bool {
        let Some(stack) = self.players.me().inventory.selected_stack() else {
            return false;
        };
        let def = self.content.items.get(stack.item);
        let (key, name) = (def.key.clone(), def.name.clone());
        self.set_target(pos, Some((&key, stack.count)));
        self.toast(&format!("Jauge : garder {} × {name}", stack.count));
        true
    }

    /// Change l'objet que la jauge en `pos` surveille.
    pub(crate) fn set_target(&mut self, pos: IVec3, target: Option<(&str, u32)>) {
        {
            let mut streamer = self.streamer_mut();
            let block = streamer.world().block(pos);
            if DepotKind::of(self.registry.def(block).behavior.as_deref()) != Some(DepotKind::Gauge)
            {
                return;
            }
            let network = gauge_settings(&*streamer, pos).0;
            let Some(entity) = streamer.ensure_block_entity(pos) else {
                return;
            };
            entity.data = gauge_data(&network, target);
        }
        self.ecs
            .resource_mut::<Depots>()
            .promised
            .remove(&pos.to_array());
        self.observe_depot(pos);
    }

    /// Ce que contient le coffre sous la jauge, pour cet objet (`None` : pas de coffre).
    fn gauge_held(&self, pos: IVec3, item: &str) -> Option<u32> {
        let slots = self.slots_at(pos - IVec3::Y)?;
        Some(
            slots
                .iter()
                .flatten()
                .filter(|s| s.item == item && s.damage == 0)
                .map(|s| s.count)
                .sum(),
        )
    }

    /// Un passage d'une jauge, `dt` secondes après le précédent.
    pub(super) fn restock(&mut self, pos: IVec3, dt: f32) {
        let target = gauge_settings(&*self.streamer(), pos).1;
        let Some((item, wanted)) = target else {
            return;
        };
        let Some(held) = self.gauge_held(pos, &item) else {
            return;
        };
        let mut depots = self.ecs.resource_mut::<Depots>();
        let Some(depot) = depots.list.get(&pos.to_array()) else {
            return;
        };
        let (network, address) = (depot.network().to_string(), depot.delivery.clone());
        let mut promise = depots
            .promised
            .get(&pos.to_array())
            .copied()
            .unwrap_or(Promise {
                seen: held,
                ..Promise::default()
            });
        promise.observe(held, dt);
        let missing = promise.missing(wanted);
        // Sans adresse, le colis ne reviendrait jamais ici.
        if missing > 0
            && !address.is_empty()
            && let Ok(ordered) = depots.order(network, address, item, 0, missing)
        {
            promise.expected += ordered;
        }
        depots.promised.insert(pos.to_array(), promise);
    }

    /// Complète la vue de l'écran d'une jauge.
    pub(super) fn gauge_view(&self, pos: IVec3, depots: &Depots, view: &mut DepotView) {
        view.target = gauge_settings(&*self.streamer(), pos).1;
        view.on_chest = self.slots_at(pos - IVec3::Y).is_some();
        if let Some((item, _)) = &view.target {
            view.held = self.gauge_held(pos, item).unwrap_or(0);
        }
        view.expected = depots
            .promised
            .get(&pos.to_array())
            .map_or(0, |p| p.expected);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_is_on_its_way_is_not_ordered_again() {
        let mut promise = Promise::default();
        promise.observe(4, 1.0);
        assert_eq!(promise.missing(16), 12);
        promise.expected += 12;
        promise.observe(4, 1.0);
        assert_eq!(promise.missing(16), 0);
        promise.observe(10, 1.0);
        assert_eq!((promise.expected, promise.missing(16)), (6, 0));
        // Plus rien n'arrive : après la patience, la jauge recommence.
        promise.observe(10, PATIENCE);
        assert_eq!(promise.missing(16), 6);
    }

    #[test]
    fn a_gauge_keeps_its_network_beside_its_target() {
        let data = gauge_data("Atelier", Some(("core:stone", 32)));
        let text = String::from_utf8(data).unwrap();
        assert!(text.starts_with("Atelier"));
        assert!(text.ends_with("32"));
    }
}
