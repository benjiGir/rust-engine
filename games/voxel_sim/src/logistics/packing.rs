//! À chaque passage (six fois par seconde) : suivre les blocs de logistique, préparer les
//! commandes, emballer et déballer.
//!
//! Tout se fait sur les blocs chargés ; les objets ne sont jamais créés ni perdus : ils passent
//! d'un inventaire à un colis et d'un colis à un inventaire dans le même pas.

use engine_voxel::{
    GridPos, Inventory, ItemStack, PACKER_OUTPUT, PARCEL_SLOTS, World, block_label,
};
use glam::IVec3;

use super::{DepotKind, Depots, Order, Parcel, parcel_of, seal};
use crate::player::item_data;
use crate::server::VoxelServer;

/// Tous les combien de pas fixes les dépôts travaillent.
const EVERY: u64 = 10;
/// Une emballeuse part quand rien n'y arrive depuis ce délai, en secondes.
const SETTLE: f32 = 2.0;

const SIDES: [IVec3; 6] = [
    IVec3::NEG_Y,
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Z,
    IVec3::NEG_Z,
    IVec3::Y,
];

impl VoxelServer {
    /// La case `pos` du monde a pu changer : est-ce (encore) un bloc de logistique ?
    pub fn observe_depot(&mut self, pos: IVec3) {
        let seen = {
            let streamer = self.streamer();
            if !streamer.is_generated(World::chunk_containing(pos.as_vec3())) {
                return;
            }
            let block = streamer.world().block(pos);
            DepotKind::of(self.registry.def(block).behavior.as_deref())
                .map(|kind| (kind, block_label(&*streamer, pos)))
        };
        let Some(mut depots) = self.ecs.get_resource_mut::<Depots>() else {
            return;
        };
        let key = pos.to_array();
        match seen {
            Some((kind, mut label)) => {
                // L'état d'une jauge porte aussi l'objet surveillé : le réseau est devant.
                if kind == DepotKind::Gauge {
                    label = label.split('\u{1f}').next().unwrap_or_default().to_string();
                }
                let known = depots.list.get(&key);
                if known.is_some_and(|d| d.kind == kind && d.label == label) {
                    return;
                }
                let depot = depots
                    .list
                    .entry(key)
                    .or_insert_with(|| super::Depot::new(kind));
                if depot.kind != kind {
                    *depot = super::Depot::new(kind);
                }
                depot.label = label;
                depots.touch();
            }
            None => {
                if depots.list.remove(&key).is_some() {
                    depots.waiting.remove(&key);
                    depots.promised.remove(&key);
                    depots.touch();
                }
            }
        }
    }

    /// À chaque pas : apprendre les dépôts des chunks chargés, puis les faire travailler.
    pub fn tend_parcels(&mut self, loaded: &[IVec3]) {
        for &pos in loaded {
            let depot = {
                let streamer = self.streamer();
                let block = streamer.world().block(pos);
                DepotKind::of(self.registry.def(block).behavior.as_deref()).is_some()
            };
            if depot {
                self.observe_depot(pos);
            }
        }
        if !self.sim_step.is_multiple_of(EVERY) {
            return;
        }
        let Some(depots) = self.ecs.get_resource::<Depots>() else {
            return;
        };
        let known: Vec<[i32; 3]> = depots.list.keys().copied().collect();
        drop(depots);
        for key in &known {
            self.observe_depot(IVec3::from_array(*key));
        }
        self.read_stocks();
        self.serve_orders();
        for key in known {
            let pos = IVec3::from_array(key);
            match self.depot_kind(pos) {
                Some(DepotKind::Packer) => self.pack(pos, EVERY as f32 / 60.0),
                Some(DepotKind::Unpacker) => self.unpack(pos),
                Some(DepotKind::Mailbox) => {
                    self.pack(pos, EVERY as f32 / 60.0);
                    self.exchange_mail(pos);
                }
                Some(DepotKind::Gauge) => self.restock(pos, EVERY as f32 / 60.0),
                _ => {}
            }
        }
    }

    /// La sorte du dépôt connu en `pos`, si son chunk est chargé.
    fn depot_kind(&self, pos: IVec3) -> Option<DepotKind> {
        if !self
            .streamer()
            .is_generated(World::chunk_containing(pos.as_vec3()))
        {
            return None;
        }
        let depots = self.ecs.get_resource::<Depots>()?;
        depots.list.get(&pos.to_array()).map(|d| d.kind)
    }

    /// Les cases de l'inventaire du bloc `pos` (`None` : pas chargé, ou sans inventaire).
    pub(super) fn slots_at(&self, pos: IVec3) -> Option<Vec<Option<ItemStack>>> {
        let streamer = self.streamer();
        let inventory = streamer
            .block_entity(pos)?
            .caps
            .as_ref()?
            .inventory
            .as_ref()?;
        Some(inventory.slots.clone())
    }

    /// Change l'inventaire du bloc `pos` et réveille les machines autour.
    pub(super) fn with_slots<R>(
        &mut self,
        pos: IVec3,
        f: impl FnOnce(&mut Inventory) -> R,
    ) -> Option<R> {
        let result = {
            let mut streamer = self.streamer_mut();
            let inventory = streamer
                .block_entity_mut(pos)?
                .caps
                .as_mut()?
                .inventory
                .as_mut()?;
            f(inventory)
        };
        self.mods.machines.wake(GridPos::world(pos));
        Some(result)
    }

    /// Ce que contient le coffre sous chaque magasinier chargé.
    fn read_stocks(&mut self) {
        let Some(depots) = self.ecs.get_resource::<Depots>() else {
            return;
        };
        let keepers: Vec<IVec3> = depots
            .of_kind(DepotKind::Stockkeeper)
            .map(|(p, _)| p)
            .collect();
        drop(depots);
        for pos in keepers {
            let chest = pos - IVec3::Y;
            if !self
                .streamer()
                .is_generated(World::chunk_containing(chest.as_vec3()))
            {
                continue;
            }
            let stock = totals(self.slots_at(chest).unwrap_or_default().iter().flatten());
            let mut depots = self.ecs.resource_mut::<Depots>();
            if let Some(depot) = depots.list.get_mut(&pos.to_array())
                && depot.stock != stock
            {
                depot.stock = stock;
                depots.touch();
            }
        }
    }

    /// Les coffres du réseau `network` posés contre le bloc `packer`.
    pub(super) fn chests_beside(&self, packer: IVec3, network: &str) -> Vec<IVec3> {
        let Some(depots) = self.ecs.get_resource::<Depots>() else {
            return Vec::new();
        };
        SIDES
            .iter()
            .map(|&side| packer + side)
            .filter(|&chest| {
                depots
                    .list
                    .get(&(chest + IVec3::Y).to_array())
                    .is_some_and(|d| d.kind == DepotKind::Stockkeeper && d.network() == network)
            })
            .collect()
    }

    /// Chaque emballeuse dont la sortie est libre prépare un colis de commande, si un coffre contre elle le permet.
    fn serve_orders(&mut self) {
        let Some(depots) = self.ecs.get_resource::<Depots>() else {
            return;
        };
        if depots.orders.is_empty() {
            return;
        }
        let packers: Vec<IVec3> = depots.of_kind(DepotKind::Packer).map(|(p, _)| p).collect();
        drop(depots);
        for packer in packers {
            let free = self.depot_kind(packer).is_some()
                && self
                    .slots_at(packer)
                    .is_some_and(|s| s.get(PACKER_OUTPUT).is_some_and(Option::is_none));
            if free {
                self.serve_with(packer);
            }
        }
    }

    /// Prépare à l'emballeuse `packer` un colis pour la plus ancienne adresse qu'elle peut servir.
    fn serve_with(&mut self, packer: IVec3) {
        let orders = self.ecs.resource::<Depots>().orders.clone();
        let mut tried: Vec<(&str, &str)> = Vec::new();
        for first in &orders {
            let group = (first.network.as_str(), first.address.as_str());
            if tried.contains(&group) {
                continue;
            }
            tried.push(group);
            let chests = self.chests_beside(packer, &first.network);
            if chests.is_empty() {
                continue;
            }
            let mut stock: Vec<(IVec3, Vec<Option<ItemStack>>)> = chests
                .into_iter()
                .filter_map(|c| Some((c, self.slots_at(c)?)))
                .collect();
            let wanted = orders
                .iter()
                .filter(|o| (o.network.as_str(), o.address.as_str()) == group);
            let (contents, shipped) = self.fill_parcel(wanted, &mut stock);
            if contents.is_empty() {
                continue;
            }
            let parcel = Parcel {
                address: first.address.clone(),
                contents,
            };
            let Some(stack) = self.parcel_stack(parcel) else {
                return;
            };
            // Tout est décidé : les coffres, la sortie et les commandes changent ensemble.
            for (chest, slots) in stock {
                self.with_slots(chest, |inventory| inventory.slots = slots);
            }
            self.with_slots(packer, |inventory| {
                if let Some(output) = inventory.slots.get_mut(PACKER_OUTPUT) {
                    *output = Some(stack);
                }
            });
            let mut depots = self.ecs.resource_mut::<Depots>();
            for (id, count) in shipped {
                if let Some(order) = depots.orders.iter_mut().find(|o| o.id == id) {
                    order.remaining -= count;
                }
            }
            depots.orders.retain(|o| o.remaining > 0);
            depots.touch();
            return;
        }
    }

    /// Remplit les cases d'un colis avec ce que les coffres `stock` ont pour ces commandes.
    /// Renvoie le contenu et ce qui part pour chaque commande. Une commande ne part pas par
    /// miettes : au moins une pile entière, ou tout ce qui lui reste.
    fn fill_parcel<'a>(
        &self,
        orders: impl Iterator<Item = &'a Order>,
        stock: &mut [(IVec3, Vec<Option<ItemStack>>)],
    ) -> (Vec<ItemStack>, Vec<(u32, u32)>) {
        let mut contents: Vec<ItemStack> = Vec::new();
        let mut shipped = Vec::new();
        for order in orders {
            let Some(id) = self.content.items.id(&order.item) else {
                continue;
            };
            let size = self.content.items.get(id).max_stack.max(1);
            let matches = |s: &ItemStack| s.item == order.item && s.damage == order.damage;
            let available: u32 = stock
                .iter()
                .flat_map(|(_, slots)| slots.iter().flatten())
                .filter(|s| matches(s))
                .map(|s| s.count)
                .sum();
            if available == 0 || available < order.remaining.min(size) {
                continue;
            }
            let mut sent = 0;
            while sent < order.remaining && contents.len() < PARCEL_SLOTS {
                let mut want = size.min(order.remaining - sent);
                let mut got = 0;
                for slot in stock.iter_mut().flat_map(|(_, slots)| slots.iter_mut()) {
                    if want == 0 {
                        break;
                    }
                    if let Some(stack) = slot.as_mut().filter(|s| matches(s)) {
                        let n = want.min(stack.count);
                        stack.count -= n;
                        want -= n;
                        got += n;
                        if stack.count == 0 {
                            *slot = None;
                        }
                    }
                }
                if got == 0 {
                    break;
                }
                contents.push(ItemStack {
                    item: order.item.clone(),
                    count: got,
                    damage: order.damage,
                });
                sent += got;
            }
            if sent > 0 {
                shipped.push((order.id, sent));
            }
        }
        (contents, shipped)
    }

    /// La pile d'un colis neuf (`None` sans objet colis : mod absent).
    fn parcel_stack(&mut self, parcel: Parcel) -> Option<ItemStack> {
        let item = self.parcel_item()?;
        Some(ItemStack {
            item,
            count: 1,
            damage: seal(parcel)?,
        })
    }

    /// La clé de l'objet colis (le premier objet marqué `parcel: true`).
    pub(super) fn parcel_item(&self) -> Option<String> {
        let items = &self.content.items;
        items
            .iter()
            .find(|(_, d)| d.parcel)
            .map(|(_, d)| d.key.clone())
    }

    /// L'emballeuse `pos` : ses cases d'entrée deviennent un colis quand elles sont pleines ou que
    /// rien n'y arrive plus. Un colis déjà fait passe directement à la sortie.
    fn pack(&mut self, pos: IVec3, elapsed: f32) {
        let Some(slots) = self.slots_at(pos).filter(|s| s.len() > PACKER_OUTPUT) else {
            return;
        };
        let inputs = &slots[..PARCEL_SLOTS];
        let is_parcel = |s: &ItemStack| {
            self.content
                .items
                .id(&s.item)
                .is_some_and(|id| self.content.items.get(id).parcel)
        };
        let loose: Vec<usize> = (0..PARCEL_SLOTS)
            .filter(|&i| inputs[i].as_ref().is_some_and(|s| !is_parcel(s)))
            .collect();
        let output_free = slots[PACKER_OUTPUT].is_none();
        if output_free
            && let Some(i) = (0..PARCEL_SLOTS).find(|&i| inputs[i].as_ref().is_some_and(is_parcel))
        {
            self.with_slots(pos, |inventory| {
                inventory.slots[PACKER_OUTPUT] = inventory.slots[i].take();
            });
            return;
        }
        let full = loose.len() == PARCEL_SLOTS
            && inputs.iter().flatten().all(|s| {
                self.content
                    .items
                    .id(&s.item)
                    .is_some_and(|id| s.count >= self.content.items.get(id).max_stack)
            });
        let settled = {
            let mut depots = self.ecs.resource_mut::<Depots>();
            let seen = depots
                .waiting
                .entry(pos.to_array())
                .or_insert_with(|| (Vec::new(), 0.0));
            if seen.0 == inputs {
                seen.1 += elapsed;
            } else {
                *seen = (inputs.to_vec(), 0.0);
            }
            seen.1 >= SETTLE
        };
        if loose.is_empty() || !output_free || !(full || settled) {
            return;
        }
        let address = block_label(&*self.streamer(), pos);
        // Une boîte à courrier attend qu'on lui dise où envoyer.
        if address.is_empty() && self.depot_kind(pos) == Some(DepotKind::Mailbox) {
            return;
        }
        let contents = loose.iter().filter_map(|&i| inputs[i].clone()).collect();
        let Some(stack) = self.parcel_stack(Parcel { address, contents }) else {
            return;
        };
        self.with_slots(pos, |inventory| {
            for &i in &loose {
                inventory.slots[i] = None;
            }
            inventory.slots[PACKER_OUTPUT] = Some(stack);
        });
    }

    /// La déballeuse `pos` : le colis de sa première case se vide dans les suivantes, autant que
    /// la place le permet.
    fn unpack(&mut self, pos: IVec3) {
        let Some(mut slots) = self.slots_at(pos).filter(|s| s.len() > 1) else {
            return;
        };
        let Some(held) = slots[0].clone() else { return };
        let Some(mut parcel) = parcel_of(held.damage) else {
            return;
        };
        let before = parcel.total();
        for stack in &mut parcel.contents {
            let size = self
                .content
                .items
                .id(&stack.item)
                .map_or(64, |id| self.content.items.get(id).max_stack.max(1));
            stack.count -= put(&mut slots[1..], stack, size);
        }
        parcel.contents.retain(|s| s.count > 0);
        if parcel.contents.is_empty() {
            // Le colis disparaît avec sa fiche (un seul à la fois : ils ne s'empilent pas).
            slots[0] = (held.count > 1).then(|| ItemStack {
                count: held.count - 1,
                ..held.clone()
            });
            if held.count == 1 {
                item_data::write(|s| s.remove(item_data::number(held.damage)));
            }
        } else if parcel.total() == before {
            return;
        } else {
            item_data::write(|s| {
                if let Some(sheet) = s.edit(item_data::number(held.damage), false) {
                    sheet.parcel = Some(parcel);
                }
            });
        }
        self.with_slots(pos, |inventory| inventory.slots = slots);
    }
}

/// Range ce qu'il peut de `stack` dans ces cases (piles de `size` au plus) ; renvoie le nombre
/// d'objets rangés.
fn put(slots: &mut [Option<ItemStack>], stack: &ItemStack, size: u32) -> u32 {
    let mut left = stack.count;
    // Ce qui porte une usure ou une fiche garde sa case.
    if stack.damage == 0 {
        for held in slots
            .iter_mut()
            .flatten()
            .filter(|s| s.item == stack.item && s.damage == 0)
        {
            let n = left.min(size.saturating_sub(held.count));
            held.count += n;
            left -= n;
        }
    }
    for slot in slots.iter_mut().filter(|s| s.is_none()) {
        if left == 0 {
            break;
        }
        let n = left.min(size);
        *slot = Some(ItemStack {
            count: n,
            ..stack.clone()
        });
        left -= n;
    }
    stack.count - left
}

/// Le total de chaque objet (clé et `damage`), dans un ordre stable.
pub fn totals<'a>(stacks: impl Iterator<Item = &'a ItemStack>) -> Vec<ItemStack> {
    let mut totals: Vec<ItemStack> = Vec::new();
    for stack in stacks {
        match totals
            .iter_mut()
            .find(|t| t.item == stack.item && t.damage == stack.damage)
        {
            Some(total) => total.count += stack.count,
            None => totals.push(stack.clone()),
        }
    }
    totals.sort_by(|a, b| (&a.item, a.damage).cmp(&(&b.item, b.damage)));
    totals
}
