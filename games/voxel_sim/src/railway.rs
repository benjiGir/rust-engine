//! La **grande voie** des vrais trains (sans rapport avec les rails des wagonnets, voir
//! `vehicles/`). La géométrie est dans le moteur (`engine_voxel::plan_track`) ; ici, les gestes
//! des joueurs ([`placing`]) :
//!
//! - la voie en main, un clic ailleurs que sur une voie pose un tronçon, comme un bloc ;
//! - un clic droit sur un tronçon le choisit, un second clic droit tend la voie jusque-là ;
//! - casser un tronçon défait ses liaisons et rend leurs rails.
//!
//! Les liaisons sont dans les entités des tronçons : il n'y a rien d'autre à sauvegarder.
//!
//! Les **voitures** sont des structures mobiles posées sur des bogies (`engine_voxel`,
//! `motion/track/car.rs`), sauvegardées avec les autres structures :
//!
//! - [`yard`] : poser un bogie, assembler et démonter au poste de montage ;
//! - [`hitching`] : atteler et détacher les voitures ;
//! - [`driving`] : rouler, prendre et lâcher les commandes ;
//! - [`halts`] : les panneaux de gare et la carte des voies ;
//! - [`schedule`] : les horaires rangés dans les trains ;
//! - [`autopilot`] : les conduire d'une gare à l'autre ;
//! - [`cargo`] : les coffres des voitures et les bras de chargement ;
//! - [`whistle`] : le sifflet ;
//! - [`doors`] : les portes coulissantes ;
//! - [`signals`] : les cantons, les réservations et les signaux ;
//! - [`switches`] : les aiguilleurs ;
//! - [`turntable`] : la plaque tournante ;
//! - [`couplers`] : les coupleurs de voie ;
//! - [`steam`] : les chaudières et leur combustible ;
//! - [`conductor`] : le contrôleur à bord, ses annonces et ses courses ;
//! - [`calls`] : le sifflet d'appel ;
//! - [`buffers`] : l'approche des heurtoirs ;
//! - [`handcar`] : la draisine.

pub mod autopilot;
pub(crate) mod buffers;
pub(crate) mod calls;
pub mod cargo;
pub(crate) mod conductor;
pub(crate) mod couplers;
pub(crate) mod doors;
pub mod driving;
pub mod halts;
pub(crate) mod handcar;
pub mod hitching;
pub mod placing;
pub mod schedule;
pub mod signals;
pub(crate) mod steam;
pub(crate) mod switches;
#[cfg(test)]
mod tests;
pub(crate) mod turntable;
pub(crate) mod whistle;
pub mod yard;

pub use turntable::TURN_SECONDS;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::Path;

use engine_voxel::{GridId, TrackAtlas};
use glam::{IVec3, Vec3};

/// Au plus ce nombre de grands trains en horaire gardent leurs chunks chargés loin des joueurs.
pub const LOADED_TIMETABLES: usize = 4;

use crate::player::players::PlayerId;

/// L'état de la grande voie d'une dimension. Seuls les horaires et la carte sont sauvegardés.
#[derive(Default)]
pub struct Railway {
    /// Le tronçon que chaque joueur a choisi pour tirer une voie.
    pub(crate) anchors: HashMap<PlayerId, IVec3>,
    /// Qui conduit quelle voiture.
    pub(crate) drivers: HashMap<GridId, Driver>,
    /// La manette de chaque conducteur, de -1 à 1 (voir `driving/cab.rs`).
    pub(crate) inputs: HashMap<PlayerId, f32>,
    /// Les conducteurs qui tiennent le frein (`ClientMsg::TrainBrake`).
    pub(crate) braking: HashSet<PlayerId>,
    pub(crate) boiler_heat: HashMap<GridId, (IVec3, u8)>,
    pub(crate) dial_readings: HashMap<GridId, Vec<(IVec3, u8)>>,
    /// Le côté qu'il demande aux aiguillages (`ClientMsg::Steer`).
    pub(crate) turns: HashMap<PlayerId, f32>,
    /// Les horaires, par la voiture qui les porte.
    pub(crate) timetables: BTreeMap<u32, schedule::Timetable>,
    /// La masse de chaque voiture sur la voie, repesée de temps en temps.
    pub(crate) weights: HashMap<GridId, f32>,
    /// Les chocs et les claquements d'attelage du dernier mouvement (voir `driving/contact.rs`).
    pub(crate) knocks: Vec<driving::contact::Knock>,
    /// Depuis combien de pas de suite une voiture penche trop : le dernier pas, et leur nombre.
    pub(crate) leaning: HashMap<GridId, (u64, u32)>,
    /// Ce que le pilote commande pour ce pas.
    pub(crate) orders: HashMap<GridId, autopilot::Order>,
    /// La carte des voies, des panneaux de gare et des signaux.
    pub(crate) atlas: TrackAtlas,
    /// Les cantons occupés et réservés.
    pub(crate) traffic: signals::Traffic,
    /// Les bras de chargement qui n'ont plus rien à déplacer, et qui le signalent.
    pub(crate) docked: HashSet<IVec3>,
    /// Dernier transfert montré à chaque bras, pour éviter de superposer les cycles.
    pub(crate) dock_animation: HashMap<IVec3, u64>,
    /// Les plateaux en train de tourner.
    pub(crate) turning: Vec<turntable::Turning>,
    /// Les sifflets qui viennent de siffler.
    pub(crate) whistles: whistle::Whistles,
    /// Les voitures des trains dont toutes les chaudières sont éteintes : ils ne roulent pas.
    pub(crate) dry: HashMap<GridId, steam::Lack>,
    /// La masse que la chaudière de chaque voiture à vapeur sait tirer à l'allure de base.
    pub(crate) power: HashMap<GridId, f32>,
    /// L'embranchement déjà annoncé à chaque conducteur, et la voie annoncée.
    pub(crate) announced: HashMap<PlayerId, (IVec3, engine_voxel::Switch)>,
}

/// Le conducteur d'une voiture.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Driver {
    pub player: PlayerId,
    pub controls: IVec3,
    /// `-1` quand son poste regarde vers l'arrière de la voiture.
    pub sign: f32,
}

/// La voie d'une dimension qu'on ouvre, avec les horaires et la carte de son dossier.
pub fn setup(world: &mut engine_ecs::World, dir: Option<&Path>) {
    let mut railway = Railway::default();
    if let Some(dir) = dir {
        match schedule::load(dir) {
            Ok(saved) => railway.timetables = saved,
            Err(err) => log::error!("horaires non chargés : {err:#}"),
        }
        match TrackAtlas::load(dir) {
            Ok(saved) => railway.atlas = saved,
            Err(err) => log::error!("carte des voies non chargée : {err:#}"),
        }
    }
    world.insert_resource(railway);
}

/// Écrit les horaires et la carte des voies dans le dossier de la dimension.
pub fn save(world: &engine_ecs::World, dir: &Path) {
    let Some(mut railway) = world.get_resource_mut::<Railway>() else {
        return;
    };
    if let Err(err) = schedule::write(dir, &railway.timetables) {
        log::error!("sauvegarde des horaires : {err:#}");
    }
    if (railway.atlas.is_dirty() || railway.atlas.is_empty())
        && let Err(err) = railway.atlas.save(dir)
    {
        log::error!("sauvegarde de la carte des voies : {err:#}");
    }
}

/// Les points à garder chargés : les voitures des premiers trains en horaire.
pub(crate) fn anchors(world: &engine_ecs::World) -> Vec<Vec3> {
    let Some(shared) = world.get_resource::<crate::shared::SharedSubGrids>() else {
        return Vec::new();
    };
    let Some(railway) = world.get_resource::<Railway>() else {
        return Vec::new();
    };
    let grids = shared.0.borrow();
    railway
        .timetables
        .keys()
        .take(LOADED_TIMETABLES)
        .flat_map(|&car| driving::train_of(&grids, GridId(car)).cars)
        .filter_map(|(id, _)| Some(grids.get(id)?.borrow().position))
        .collect()
}
