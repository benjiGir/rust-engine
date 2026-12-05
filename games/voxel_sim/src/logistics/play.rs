//! La logistique vue du joueur : les écrans de l'emballeuse, de la déballeuse, du magasinier, du
//! guichet et du filtre d'adresse, passer une commande, ouvrir un colis tenu en main.

use engine_voxel::{BlockAccess, ItemStack, clean_address, mover_filter, set_mover_filter};
use glam::IVec3;
use serde::{Deserialize, Serialize};

use super::packing::totals;
use super::{DepotKind, Depots, MAX_ORDERED, MAX_ORDERS, Order, parcel_of};
use crate::player::item_data;
use crate::server::VoxelServer;
use crate::server::screens::Screen;

/// Un geste dans l'un de ces écrans.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum ParcelAction {
    /// L'adresse (emballeuse) ou le réseau (magasinier, guichet) du bloc ouvert.
    SetLabel(String),
    /// Guichet : l'adresse où livrer.
    SetDelivery(String),
    Order {
        item: String,
        damage: u32,
        count: u32,
    },
    Cancel(u32),
    /// Le filtre d'adresse de la trémie ou du tunnel ouvert (vide : plus de filtre).
    SetFilter(String),
    /// Jauge : ne plus rien surveiller.
    ForgetTarget,
}

/// Une ligne du stock d'un réseau.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StockLine {
    pub item: String,
    pub damage: u32,
    pub count: u32,
    /// Ce qu'on peut encore commander (le stock moins les commandes en cours).
    pub available: u32,
}

/// Une commande en cours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OrderLine {
    pub order: Order,
    pub status: String,
}

/// Ce que montrent les écrans de la logistique.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct DepotView {
    pub kind: DepotKind,
    /// Le texte du bloc (adresse, ou réseau tel que saisi).
    pub label: String,
    /// Guichet : l'adresse de livraison.
    pub delivery: String,
    pub stock: Vec<StockLine>,
    pub orders: Vec<OrderLine>,
    /// Les magasiniers du réseau, et combien ont une emballeuse contre leur coffre.
    pub keepers: u32,
    pub served: u32,
    /// Magasinier : un coffre est-il sous lui ?
    pub on_chest: bool,
    /// Boîte à courrier : sa gare, et les gares connues.
    pub station: Option<String>,
    pub stations: Vec<String>,
    /// Jauge : l'objet à garder et sa quantité, ce que contient le coffre et ce qui est attendu.
    pub target: Option<(String, u32)>,
    pub held: u32,
    pub expected: u32,
}

fn beside(a: IVec3, b: IVec3) -> bool {
    (a - b).abs().element_sum() == 1
}

impl Depots {
    /// Les coffres du réseau, et ceux qu'une emballeuse touche.
    fn network_chests(&self, network: &str) -> (Vec<(IVec3, &[ItemStack])>, Vec<IVec3>) {
        let chests: Vec<(IVec3, &[ItemStack])> = self
            .of_kind(DepotKind::Stockkeeper)
            .filter(|(_, d)| d.network() == network)
            .map(|(p, d)| (p - IVec3::Y, d.stock.as_slice()))
            .collect();
        let served = chests
            .iter()
            .map(|&(chest, _)| chest)
            .filter(|&chest| {
                self.of_kind(DepotKind::Packer)
                    .any(|(packer, _)| beside(packer, chest))
            })
            .collect();
        (chests, served)
    }

    /// Le stock d'un réseau (dernières valeurs vues), avec ce qui reste à commander.
    pub fn network_stock(&self, network: &str) -> Vec<StockLine> {
        let (chests, _) = self.network_chests(network);
        totals(chests.iter().flat_map(|(_, stock)| stock.iter()))
            .into_iter()
            .map(|s| {
                let reserved: u32 = self
                    .orders
                    .iter()
                    .filter(|o| o.network == network && o.item == s.item && o.damage == s.damage)
                    .map(|o| o.remaining)
                    .sum();
                StockLine {
                    available: s.count.saturating_sub(reserved),
                    item: s.item,
                    damage: s.damage,
                    count: s.count,
                }
            })
            .collect()
    }

    /// Pourquoi cette commande n'est pas encore partie.
    fn status(&self, order: &Order, stack_size: u32) -> &'static str {
        let (chests, served) = self.network_chests(&order.network);
        if chests.is_empty() {
            return "aucun magasinier dans ce réseau";
        }
        if served.is_empty() {
            return "aucune emballeuse contre un coffre du réseau";
        }
        // Chaque emballeuse ne prend que dans les coffres qu'elle touche.
        let ready = self.of_kind(DepotKind::Packer).any(|(packer, _)| {
            let within_reach: u32 = chests
                .iter()
                .filter(|(chest, _)| beside(packer, *chest))
                .flat_map(|(_, stock)| stock.iter())
                .filter(|s| s.item == order.item && s.damage == order.damage)
                .map(|s| s.count)
                .sum();
            within_reach >= order.remaining.min(stack_size)
        });
        if ready {
            "en préparation (la sortie de l'emballeuse doit être libre)"
        } else {
            "en attente de stock près d'une emballeuse"
        }
    }
}

impl Depots {
    /// Commande au réseau, dans la limite de ce qu'il a de libre ; deux commandes semblables n'en
    /// font qu'une. Rend la quantité commandée.
    pub(super) fn order(
        &mut self,
        network: String,
        address: String,
        item: String,
        damage: u32,
        count: u32,
    ) -> Result<u32, &'static str> {
        let available = self
            .network_stock(&network)
            .iter()
            .find(|s| s.item == item && s.damage == damage)
            .map_or(0, |s| s.available);
        let count = count.min(available).min(MAX_ORDERED);
        if count == 0 {
            return Err("Plus rien de disponible dans le réseau");
        }
        let same = self.orders.iter_mut().find(|o| {
            o.network == network && o.address == address && o.item == item && o.damage == damage
        });
        if let Some(order) = same {
            order.remaining = order.remaining.saturating_add(count).min(MAX_ORDERED);
        } else if self.orders.len() >= MAX_ORDERS {
            return Err("Trop de commandes en cours");
        } else {
            self.next_order = self.next_order.wrapping_add(1);
            self.orders.push(Order {
                id: self.next_order,
                network,
                address,
                item,
                damage,
                remaining: count,
            });
        }
        self.touch();
        Ok(count)
    }
}

impl VoxelServer {
    /// Un clic droit sur un bloc de logistique : son écran.
    pub fn use_depot(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        let Some(kind) = DepotKind::of(self.registry.def(block).behavior.as_deref()) else {
            return false;
        };
        self.observe_depot(hit.block_pos);
        self.punch();
        if kind == DepotKind::Gauge && self.watch_held(hit.block_pos) {
            return true;
        }
        self.open_screen(match kind {
            DepotKind::Packer | DepotKind::Unpacker | DepotKind::Mailbox => {
                Screen::Packing(hit.block_pos)
            }
            DepotKind::Stockkeeper | DepotKind::Desk | DepotKind::Gauge => {
                Screen::Depot(hit.block_pos)
            }
        });
        true
    }

    /// Accroupi, à main vide, sur une trémie, une goulotte ou un tunnel : son filtre d'adresse.
    pub fn use_address_filter(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if self.players.me().inventory.selected_stack().is_some()
            || !self.registry.def(block).is_mover()
        {
            return false;
        }
        self.punch();
        self.open_screen(Screen::AddressFilter(hit.block_pos));
        true
    }

    /// Un clic droit avec un colis en main : son contenu passe dans l'inventaire.
    pub fn use_parcel(&mut self) -> bool {
        let slot = self.players.me().inventory.selected;
        let Some(held) = self.players.me().inventory.selected_stack() else {
            return false;
        };
        if !self.content.items.get(held.item).parcel {
            return false;
        }
        let Some(mut parcel) = parcel_of(held.damage) else {
            self.toast("Ce colis est vide");
            return true;
        };
        let items = self.content.items.clone();
        // La case du colis se libère d'abord : son contenu peut y prendre place.
        self.players.me_mut().inventory.slots[slot] = None;
        for stack in &mut parcel.contents {
            // Un objet inconnu (mod absent) reste dans le colis.
            let Some(item) = items.id(&stack.item) else {
                continue;
            };
            let size = items.get(item).max_stack.max(1);
            while stack.count > 0 {
                let n = stack.count.min(size);
                let given = crate::player::inventory::ItemStack {
                    item,
                    count: n,
                    damage: stack.damage,
                };
                let left = self.players.me_mut().inventory.add_stack(given, &items);
                stack.count -= n - left;
                if left > 0 {
                    break;
                }
            }
        }
        parcel.contents.retain(|s| s.count > 0);
        let number = item_data::number(held.damage);
        if parcel.contents.is_empty() {
            item_data::write(|s| s.remove(number));
        } else {
            // Le colis reprend sa place, ou une autre ; sans aucune, il tombe aux pieds.
            item_data::write(|s| {
                if let Some(sheet) = s.edit(number, false) {
                    sheet.parcel = Some(parcel);
                }
            });
            let inventory = &mut self.players.me_mut().inventory;
            if inventory.slots[slot].is_none() {
                inventory.slots[slot] = Some(held);
            } else if inventory.add_stack(held, &items) > 0 {
                let at = crate::player::body(&self.ecs, self.players.entity())
                    .position
                    .floor()
                    .as_ivec3();
                self.drop_stack(at, held);
            }
            self.toast("Inventaire plein : le reste est dans le colis");
        }
        self.punch();
        self.sound("core:place_hard");
        true
    }

    /// La vue du bloc de logistique `pos` pour son écran.
    pub fn depot_view(&self, pos: IVec3) -> Option<DepotView> {
        let depots = self.ecs.get_resource::<Depots>()?;
        let depot = depots.list.get(&pos.to_array())?;
        let mut view = DepotView {
            kind: depot.kind,
            label: depot.label.clone(),
            delivery: depot.delivery.clone(),
            stock: Vec::new(),
            orders: Vec::new(),
            keepers: 0,
            served: 0,
            on_chest: false,
            station: None,
            stations: Vec::new(),
            target: None,
            held: 0,
            expected: 0,
        };
        if matches!(depot.kind, DepotKind::Packer | DepotKind::Unpacker) {
            return Some(view);
        }
        if depot.kind == DepotKind::Mailbox {
            view.station = self.mailbox_station(pos);
            view.stations = self
                .ecs
                .get_resource::<crate::railway::Railway>()?
                .atlas
                .halt_names();
            return Some(view);
        }
        let network = depot.network();
        let (chests, served) = depots.network_chests(network);
        view.keepers = chests.len() as u32;
        view.served = served.len() as u32;
        if depot.kind == DepotKind::Gauge {
            self.gauge_view(pos, &depots, &mut view);
            return Some(view);
        }
        if depot.kind == DepotKind::Stockkeeper {
            view.on_chest = self.slots_at(pos - IVec3::Y).is_some();
            view.stock = totals(depot.stock.iter())
                .into_iter()
                .map(|s| StockLine {
                    available: s.count,
                    item: s.item,
                    damage: s.damage,
                    count: s.count,
                })
                .collect();
            return Some(view);
        }
        view.stock = depots.network_stock(network);
        view.orders = depots
            .orders
            .iter()
            .filter(|o| o.network == network)
            .map(|order| {
                let size = self
                    .content
                    .items
                    .id(&order.item)
                    .map_or(64, |id| self.content.items.get(id).max_stack.max(1));
                OrderLine {
                    order: order.clone(),
                    status: depots.status(order, size).to_string(),
                }
            })
            .collect();
        Some(view)
    }

    /// Le filtre noté sur la trémie ou le tunnel `pos` (`None` : le bloc n'en est pas un).
    pub fn filter_view(&self, pos: IVec3) -> Option<Option<String>> {
        let streamer = self.streamer();
        let block = streamer.world().block(pos);
        self.registry.def(block).is_mover().then(|| {
            streamer
                .block_entity(pos)
                .and_then(mover_filter)
                .map(str::to_string)
        })
    }

    /// Applique un geste des écrans de la logistique, si l'écran qu'il vise est ouvert.
    pub fn parcel_action(&mut self, action: ParcelAction) {
        match (action, self.players.me().screen) {
            (ParcelAction::SetLabel(text), Some(Screen::Packing(pos) | Screen::Depot(pos))) => {
                self.set_depot_label(pos, &text);
            }
            (ParcelAction::SetDelivery(text), Some(Screen::Depot(pos))) => {
                let mut depots = self.ecs.resource_mut::<Depots>();
                if let Some(depot) = depots.list.get_mut(&pos.to_array()) {
                    depot.delivery = clean_address(&text);
                    depots.touch();
                }
            }
            (
                ParcelAction::Order {
                    item,
                    damage,
                    count,
                },
                Some(Screen::Depot(pos)),
            ) => self.place_order(pos, item, damage, count),
            (ParcelAction::Cancel(id), Some(Screen::Depot(pos))) => {
                let mut depots = self.ecs.resource_mut::<Depots>();
                let Some(network) = depots
                    .list
                    .get(&pos.to_array())
                    .map(|d| d.network().to_string())
                else {
                    return;
                };
                depots.orders.retain(|o| o.id != id || o.network != network);
                depots.touch();
            }
            (ParcelAction::SetFilter(text), Some(Screen::AddressFilter(pos))) => {
                self.set_address_filter(pos, &text);
            }
            (ParcelAction::ForgetTarget, Some(Screen::Depot(pos))) => self.set_target(pos, None),
            (action, screen) => {
                log::warn!("geste de colis refusé : {action:?} (écran ouvert : {screen:?})");
            }
        }
    }

    pub(crate) fn set_depot_label(&mut self, pos: IVec3, text: &str) {
        {
            let mut streamer = self.streamer_mut();
            let block = streamer.world().block(pos);
            let Some(kind) = DepotKind::of(self.registry.def(block).behavior.as_deref()) else {
                return;
            };
            let target = (kind == DepotKind::Gauge)
                .then(|| engine_voxel::gauge_settings(&*streamer, pos).1)
                .flatten();
            let Some(entity) = streamer.ensure_block_entity(pos) else {
                return;
            };
            let target = target.as_ref().map(|(item, count)| (item.as_str(), *count));
            entity.data = engine_voxel::gauge_data(&clean_address(text), target);
        }
        self.observe_depot(pos);
    }

    fn place_order(&mut self, desk: IVec3, item: String, damage: u32, count: u32) {
        let Some(name) = self
            .content
            .items
            .id(&item)
            .map(|id| self.content.items.get(id).name.clone())
        else {
            return;
        };
        let done = {
            let mut depots = self.ecs.resource_mut::<Depots>();
            let Some(depot) = depots
                .list
                .get(&desk.to_array())
                .filter(|d| d.kind == DepotKind::Desk)
            else {
                return;
            };
            let (network, address) = (depot.network().to_string(), depot.delivery.clone());
            depots.order(network, address, item, damage, count)
        };
        match done {
            Ok(count) => self.toast(&format!("Commande passée : {count} × {name}")),
            Err(why) => self.toast(why),
        }
    }

    fn set_address_filter(&mut self, pos: IVec3, text: &str) {
        let pattern = clean_address(text);
        let wanted = (!pattern.is_empty()).then(|| format!("@{pattern}"));
        if self.filter_view(pos).is_none() {
            return;
        }
        let mut entity = self
            .streamer()
            .block_entity(pos)
            .cloned()
            .unwrap_or_default();
        set_mover_filter(&mut entity, wanted.as_deref());
        if !self.streamer_mut().set_block_entity(pos, Some(entity)) {
            return;
        }
        self.mods.machines.wake(engine_voxel::GridPos::world(pos));
        self.toast(&match wanted {
            Some(_) => format!("Filtre : colis pour « {pattern} »"),
            None => "Filtre retiré".to_string(),
        });
    }
}
