//! Les trains en horaire : des wagons attelés à une locomotive qui porte une **feuille de route**,
//! et qui roulent seuls d'une gare nommée à l'autre.
//!
//! - La **feuille de route** ([`Route`]) est un objet ; ses arrêts sont rangés dans sa fiche
//!   (`player/item_data.rs`). On la range dans une locomotive : elle devient un [`Train`].
//! - Le **pilote** ([`autopilot`]) cherche à chaque pas le chemin vers la gare suivante, commande
//!   les aiguillages, respecte les sémaphores et attend à quai la condition de départ.
//! - La **carte des rails** ([`RailMap`], voir `engine_voxel::RailAtlas`) connaît la voie même
//!   dans les chunks déchargés.
//! - Les [`LOADED_TRAINS`] premiers trains gardent les chunks autour d'eux chargés ; les autres
//!   attendent qu'un joueur approche.
//!
//! L'état des trains est écrit dans `trains.bin`, la carte dans `rails.bin`, à côté de
//! `carts.bin`.

pub mod autopilot;
pub mod play;

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result};
use engine_ecs::World;
use engine_voxel::{ItemStack, RailAtlas};
use glam::{IVec3, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

/// Au plus ce nombre de trains gardent leurs chunks chargés loin des joueurs.
pub const LOADED_TRAINS: usize = 4;
/// Au plus ce nombre d'arrêts sur une feuille de route.
pub const MAX_STOPS: usize = 16;
/// La plus longue attente qu'un arrêt peut demander, en secondes.
pub const MAX_WAIT: u16 = 600;
const FILE: &str = "trains.bin";

/// La condition de départ d'un arrêt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Departure {
    /// Attendre ce nombre de secondes.
    Wait(u16),
    /// Les wagons coffres et trémies n'ont plus de place.
    Full,
    /// Les wagons coffres et trémies sont vides.
    Empty,
    /// La gare reçoit un signal de circuit.
    Signal,
    /// Ne pas s'arrêter : le train passe la gare sans ralentir (grands trains seulement ; un
    /// train de wagonnets ne s'y arrête qu'un instant).
    Pass,
    /// Un joueur est monté à bord (grands trains seulement).
    Aboard,
    /// Aucun joueur à bord (grands trains seulement).
    Nobody,
}

impl Default for Departure {
    fn default() -> Self {
        Self::Wait(10)
    }
}

impl Departure {
    pub fn label(self) -> String {
        match self {
            Self::Wait(s) => format!("après {s} s"),
            Self::Full => "wagons pleins".to_string(),
            Self::Empty => "wagons vides".to_string(),
            Self::Signal => "au signal".to_string(),
            Self::Pass => "sans arrêt".to_string(),
            Self::Aboard => "avec un joueur à bord".to_string(),
            Self::Nobody => "sans personne à bord".to_string(),
        }
    }
}

/// Un arrêt : la gare où aller, et quand en repartir.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Stop {
    pub station: String,
    pub departure: Departure,
}

/// Les arrêts d'une feuille de route, parcourus en boucle.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Route {
    pub stops: Vec<Stop>,
}

/// Ce que fait un train en horaire.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Status {
    /// La feuille de route n'a aucun arrêt : le train se conduit à la main.
    #[default]
    NoStops,
    Travelling,
    /// À quai, il attend sa condition de départ.
    Waiting,
    /// La gare de l'arrêt suivant n'existe pas (ou aucun rail ne la touche).
    NoStation,
    /// Aucun chemin n'y mène.
    NoPath,
    /// Un autre train occupe la voie devant.
    Blocked,
    /// Un grand train arrêté devant un signal fermé.
    AtSignal,
    NoFuel,
    /// Un wagon a quitté la voie.
    Derailed,
    /// Le terrain n'est pas chargé : le train attend qu'un joueur approche.
    Frozen,
}

/// Une locomotive qui porte une feuille de route.
#[derive(Debug, Clone, PartialEq)]
pub struct Train {
    /// La feuille de route rangée dans la locomotive.
    pub sheet: ItemStack,
    /// L'arrêt visé (ou celui où il attend).
    pub stop: usize,
    /// À quai : les secondes d'attente.
    pub waited: Option<f32>,
    pub status: Status,
    /// Secondes avant de rechercher un chemin quand il n'y en avait pas.
    pub retry: f32,
}

impl Train {
    pub fn new(sheet: ItemStack) -> Self {
        Self {
            sheet,
            stop: 0,
            waited: None,
            status: Status::NoStops,
            retry: 0.0,
        }
    }

    /// Les arrêts de la feuille, relus dans sa fiche.
    pub fn route(&self) -> Route {
        route_of(self.sheet.damage)
    }
}

/// La feuille de route d'une pile (vide si elle n'en a pas encore).
pub fn route_of(damage: u32) -> Route {
    crate::player::item_data::sheet(damage)
        .and_then(|s| s.route)
        .unwrap_or_default()
}

/// Ce que le pilote réserve pour un train : un canton, ou un aiguillage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Claim {
    Canton(u32),
    Junction(IVec3),
}

/// Les trains de la dimension (ressource), par numéro de locomotive.
#[derive(Debug, Default)]
pub struct Trains {
    pub list: BTreeMap<u32, Train>,
    /// Ce que chaque train a réservé devant lui.
    pub claims: FxHashMap<Claim, u32>,
    /// Les aiguillages qu'un train a pris en main, à rendre à leur signal après son passage.
    pub forced: FxHashSet<IVec3>,
    /// Les cantons de la voie, et la révision de la carte qui les a donnés.
    pub cantons: FxHashMap<IVec3, u32>,
    pub cantons_revision: Option<u64>,
}

/// La carte des rails de la dimension (ressource).
#[derive(Debug, Default)]
pub struct RailMap(pub RailAtlas);

/// La vitesse que le pilote permet à chaque wagon d'un train en horaire (ressource), par numéro de
/// wagon. 0 : arrêté.
#[derive(Debug, Default)]
pub struct TrainControl(pub FxHashMap<u32, f32>);

/// Les points à garder chargés (ressource) : les wagons des premiers trains en horaire.
#[derive(Debug, Default)]
pub struct TrainAnchors(pub Vec<Vec3>);

#[derive(Serialize, Deserialize)]
struct SavedTrain {
    loco: u32,
    sheet: ItemStack,
    stop: u32,
    waited: Option<f32>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    trains: Vec<SavedTrain>,
    forced: Vec<[i32; 3]>,
}

/// Prépare l'ECS pour un monde : les trains et la carte des rails de son dossier.
pub fn setup(world: &mut World, dir: Option<&Path>) {
    let (mut trains, mut atlas) = (Trains::default(), RailAtlas::default());
    if let Some(dir) = dir {
        match load(dir) {
            Ok(saved) => trains = saved,
            Err(err) => log::error!("trains non chargés : {err:#}"),
        }
        match RailAtlas::load(dir) {
            Ok(saved) => atlas = saved,
            Err(err) => log::error!("carte des rails non chargée : {err:#}"),
        }
    }
    world.insert_resource(trains);
    world.insert_resource(RailMap(atlas));
    world.insert_resource(TrainControl::default());
    world.insert_resource(TrainAnchors::default());
}

/// Écrit les trains et la carte des rails dans le dossier de la dimension.
pub fn save(world: &World, dir: &Path) {
    if let Some(trains) = world.get_resource::<Trains>()
        && let Err(err) = write(dir, &trains)
    {
        log::error!("sauvegarde des trains : {err:#}");
    }
    if let Some(mut map) = world.get_resource_mut::<RailMap>()
        && (map.0.is_dirty() || map.0.is_empty())
        && let Err(err) = map.0.save(dir)
    {
        log::error!("sauvegarde de la carte des rails : {err:#}");
    }
}

/// Écrit `trains.bin` (le fichier disparaît quand il n'y a plus de train).
fn write(dir: &Path, trains: &Trains) -> Result<()> {
    let path = dir.join(FILE);
    if trains.list.is_empty() && trains.forced.is_empty() {
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    let mut forced: Vec<[i32; 3]> = trains.forced.iter().map(|p| p.to_array()).collect();
    forced.sort_unstable();
    let saved = Saved {
        version: 1,
        trains: trains
            .list
            .iter()
            .map(|(&loco, t)| SavedTrain {
                loco,
                sheet: t.sheet.clone(),
                stop: t.stop as u32,
                waited: t.waited,
            })
            .collect(),
        forced,
    };
    let bytes = postcard::to_allocvec(&saved).context("encodage des trains")?;
    engine_voxel::write_atomic(&path, &bytes)
}

fn load(dir: &Path) -> Result<Trains> {
    let path = dir.join(FILE);
    if !path.exists() {
        return Ok(Trains::default());
    }
    let bytes = std::fs::read(&path).with_context(|| format!("lecture de {}", path.display()))?;
    let saved: Saved = postcard::from_bytes(&bytes).context("décodage des trains")?;
    anyhow::ensure!(saved.version == 1, "version de trains.bin inconnue");
    Ok(Trains {
        list: saved
            .trains
            .into_iter()
            .map(|t| {
                let train = Train {
                    stop: t.stop as usize,
                    waited: t.waited,
                    ..Train::new(t.sheet)
                };
                (t.loco, train)
            })
            .collect(),
        forced: saved.forced.into_iter().map(IVec3::from_array).collect(),
        ..Trains::default()
    })
}

#[cfg(test)]
mod tests;
