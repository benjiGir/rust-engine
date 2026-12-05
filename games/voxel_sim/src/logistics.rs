//! La logistique : les **colis** adressés et les **commandes** au réseau de stockage.
//!
//! - Un **colis** est un objet dont la fiche (`player/item_data.rs`) porte une [`Parcel`] : une
//!   adresse et au plus [`PARCEL_SLOTS`] piles. Il circule comme n'importe quel objet ; les
//!   filtres des trémies et des tunnels lisent son adresse (`engine_voxel`, `parcels.rs`).
//! - L'**emballeuse** emballe ce qui arrive dans ses cases ; la **déballeuse** vide un colis dans
//!   ses cases de sortie.
//! - Un **magasinier** posé sur un coffre l'inscrit dans un réseau ; le **guichet** montre ce que
//!   ce réseau contient et passe des **commandes**, qu'une emballeuse posée contre un de ses
//!   coffres prépare ([`packing`]).
//! - Une **boîte à courrier** en gare envoie des colis par le train ([`mail`]).
//!
//! L'état ([`Depots`]) est écrit dans `parcels.bin`, un par dimension : les blocs connus, le
//! dernier stock vu de chaque magasinier (un chunk déchargé reste consultable) et les commandes.

pub mod mail;
pub mod packing;
pub mod play;
pub mod restock;

use std::collections::BTreeMap;
use std::path::Path;
use std::sync::{LazyLock, Mutex};

use anyhow::{Context as _, Result};
use engine_ecs::World;
use engine_voxel::{
    ItemStack, MAILBOX, ORDER_DESK, PACKER, PARCEL_SLOTS, RESTOCK_GAUGE, STOCKKEEPER, UNPACKER,
};
use glam::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::player::item_data::{self, ItemData};

/// Au plus ce nombre de commandes en cours par dimension.
pub const MAX_ORDERS: usize = 32;
/// Au plus ce nombre d'objets pour une commande.
pub const MAX_ORDERED: u32 = 4096;
/// Au plus ce nombre de magasiniers gardent leurs chunks chargés pour des commandes en cours.
pub const LOADED_DEPOTS: usize = 4;
/// Le réseau d'un magasinier ou d'un guichet qui n'en nomme aucun.
pub const DEFAULT_NETWORK: &str = "Entrepôt";
const FILE: &str = "parcels.bin";

/// Ce que contient un colis.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Parcel {
    /// Vide : sans adresse.
    pub address: String,
    pub contents: Vec<ItemStack>,
}

impl Parcel {
    /// « 64 objets en 2 piles », pour un message.
    pub fn total(&self) -> u32 {
        self.contents.iter().map(|s| s.count).sum()
    }
}

/// Les colis que le serveur a décrits à cette fenêtre : un invité n'a pas les fiches du monde.
static SHOWN: LazyLock<Mutex<BTreeMap<u32, Parcel>>> = LazyLock::new(Mutex::default);

/// Remplace les colis décrits par le serveur (`ServerMsg::Parcels`).
pub fn show_parcels(parcels: Vec<(u32, Parcel)>) {
    *SHOWN.lock().unwrap_or_else(|e| e.into_inner()) = parcels.into_iter().collect();
}

/// Le colis d'une pile montrée à l'écran (bulle d'information).
pub fn shown_parcel(damage: u32) -> Option<Parcel> {
    if !item_data::is_extended(damage) {
        return None;
    }
    let shown = SHOWN.lock().unwrap_or_else(|e| e.into_inner());
    shown
        .get(&item_data::number(damage))
        .cloned()
        .or_else(|| parcel_of(damage))
}

/// Le colis d'une pile, si elle en est un.
pub fn parcel_of(damage: u32) -> Option<Parcel> {
    if !item_data::is_extended(damage) {
        return None;
    }
    item_data::read(|s| s.get(item_data::number(damage))?.parcel.clone())
}

/// L'adresse du colis d'une pile (sans copier son contenu : les filtres la lisent à chaque tick).
pub fn address_of(damage: u32) -> Option<String> {
    if !item_data::is_extended(damage) {
        return None;
    }
    item_data::read(|s| {
        s.get(item_data::number(damage))
            .and_then(|d| d.parcel.as_ref())
            .map(|p| p.address.clone())
    })
}

/// Range un colis dans une fiche neuve ; renvoie le `damage` de sa pile (`None` : plus de numéro
/// de fiche).
pub fn seal(parcel: Parcel) -> Option<u32> {
    debug_assert!(parcel.contents.len() <= PARCEL_SLOTS);
    item_data::write(|s| {
        s.create(ItemData {
            parcel: Some(parcel),
            ..ItemData::default()
        })
    })
    .map(|number| item_data::EXTENDED | number)
}

/// La sorte d'un bloc suivi.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum DepotKind {
    Packer,
    Unpacker,
    Stockkeeper,
    Desk,
    Mailbox,
    Gauge,
}

impl DepotKind {
    pub fn of(behavior: Option<&str>) -> Option<Self> {
        match behavior? {
            PACKER => Some(Self::Packer),
            UNPACKER => Some(Self::Unpacker),
            STOCKKEEPER => Some(Self::Stockkeeper),
            ORDER_DESK => Some(Self::Desk),
            MAILBOX => Some(Self::Mailbox),
            RESTOCK_GAUGE => Some(Self::Gauge),
            _ => None,
        }
    }
}

/// Un bloc suivi.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Depot {
    pub kind: DepotKind,
    /// Son adresse (emballeuse) ou son réseau (magasinier, guichet), tel que lu sur le bloc.
    pub label: String,
    /// Magasinier : ce que contenait son coffre la dernière fois qu'il était chargé.
    pub stock: Vec<ItemStack>,
    /// Guichet : l'adresse où livrer.
    pub delivery: String,
}

impl Depot {
    pub fn new(kind: DepotKind) -> Self {
        Self {
            kind,
            label: String::new(),
            stock: Vec::new(),
            delivery: String::new(),
        }
    }

    /// Le réseau d'un magasinier ou d'un guichet.
    pub fn network(&self) -> &str {
        if self.label.is_empty() {
            DEFAULT_NETWORK
        } else {
            &self.label
        }
    }
}

/// Une commande en cours.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Order {
    pub id: u32,
    pub network: String,
    pub address: String,
    /// L'objet voulu (clé et usure ou fiche).
    pub item: String,
    pub damage: u32,
    /// Ce qui reste à emballer.
    pub remaining: u32,
}

/// Les blocs de logistique et les commandes de la dimension (ressource).
#[derive(Debug, Default)]
pub struct Depots {
    pub list: BTreeMap<[i32; 3], Depot>,
    pub orders: Vec<Order>,
    pub next_order: u32,
    /// Emballeuses : ce qu'elles contenaient et depuis combien de secondes rien n'y change.
    pub waiting: BTreeMap<[i32; 3], (Vec<Option<ItemStack>>, f32)>,
    /// Jauges : ce qu'elles ont commandé et attendent encore (non sauvegardé).
    pub promised: BTreeMap<[i32; 3], restock::Promise>,
    dirty: bool,
}

impl Depots {
    pub fn touch(&mut self) {
        self.dirty = true;
    }

    /// Les positions des blocs d'une sorte.
    pub fn of_kind(&self, kind: DepotKind) -> impl Iterator<Item = (IVec3, &Depot)> {
        self.list
            .iter()
            .filter(move |(_, d)| d.kind == kind)
            .map(|(p, d)| (IVec3::from_array(*p), d))
    }

    /// Les points à garder chargés : les magasiniers des réseaux qui ont une commande en cours.
    pub fn anchors(&self) -> Vec<Vec3> {
        self.of_kind(DepotKind::Stockkeeper)
            .filter(|(_, d)| self.orders.iter().any(|o| o.network == d.network()))
            .take(LOADED_DEPOTS)
            .map(|(p, _)| p.as_vec3() + Vec3::splat(0.5))
            .collect()
    }
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    depots: Vec<([i32; 3], Depot)>,
    orders: Vec<Order>,
    next_order: u32,
}

/// Prépare l'ECS pour un monde : les dépôts et les commandes de son dossier.
pub fn setup(world: &mut World, dir: Option<&Path>) {
    let depots = match dir.map(load) {
        Some(Ok(saved)) => saved,
        Some(Err(err)) => {
            log::error!("colis et commandes non chargés : {err:#}");
            Depots::default()
        }
        None => Depots::default(),
    };
    world.insert_resource(depots);
}

/// Écrit `parcels.bin` dans le dossier de la dimension, s'il a changé.
pub fn save(world: &World, dir: &Path) {
    if let Some(mut depots) = world.get_resource_mut::<Depots>()
        && depots.dirty
    {
        match write(dir, &depots) {
            Ok(()) => depots.dirty = false,
            Err(err) => log::error!("sauvegarde des colis et commandes : {err:#}"),
        }
    }
}

fn write(dir: &Path, depots: &Depots) -> Result<()> {
    let path = dir.join(FILE);
    if depots.list.is_empty() && depots.orders.is_empty() {
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    let saved = Saved {
        version: 1,
        depots: depots.list.iter().map(|(p, d)| (*p, d.clone())).collect(),
        orders: depots.orders.clone(),
        next_order: depots.next_order,
    };
    let bytes = postcard::to_allocvec(&saved).context("encodage des commandes")?;
    engine_voxel::write_atomic(&path, &bytes)
}

fn load(dir: &Path) -> Result<Depots> {
    let path = dir.join(FILE);
    if !path.exists() {
        return Ok(Depots::default());
    }
    let bytes = std::fs::read(&path).with_context(|| format!("lecture de {}", path.display()))?;
    let saved: Saved = postcard::from_bytes(&bytes).context("décodage des commandes")?;
    anyhow::ensure!(saved.version == 1, "version de parcels.bin inconnue");
    Ok(Depots {
        list: saved.depots.into_iter().collect(),
        orders: saved.orders,
        next_order: saved.next_order,
        ..Depots::default()
    })
}

#[cfg(test)]
mod tests;
