//! Les **horaires** des grands trains : l'objet qu'on écrit en main et qu'on range dans le poste
//! de conduite, ce qu'un train en retient, et `timetables.bin`. Le pilote est dans `autopilot.rs`.
//!
//! Les arrêts s'écrivent comme ceux d'une feuille de route (`vehicles/trains`), mais l'objet est
//! à part et ne désigne que les panneaux de gare de la grande voie.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result};
use engine_voxel::{GridId, ItemStack, TrackRoute};
use glam::IVec3;
use serde::{Deserialize, Serialize};

use super::{Railway, driving};
use crate::player::inventory;
use crate::server::VoxelServer;
use crate::server::screens::Screen;
use crate::vehicles::trains::play::{RouteView, TrainView};
use crate::vehicles::trains::{Departure, Status, route_of};

const FILE: &str = "timetables.bin";

/// L'horaire rangé dans une voiture : il mène tout son train.
#[derive(Debug, Clone)]
pub struct Timetable {
    /// L'objet rangé, pour le rendre.
    pub sheet: ItemStack,
    /// `-1` quand le poste de conduite regarde vers l'arrière de la voiture.
    pub sign: f32,
    /// L'arrêt visé (ou celui où le train attend).
    pub stop: usize,
    /// À quai : les secondes d'attente, et le panneau de gare.
    pub waited: Option<f32>,
    pub halt: Option<IVec3>,
    pub status: Status,
    /// La gare où le sifflet d'appel l'a fait venir, le temps d'y passer (pas sauvegardé).
    pub(crate) call: Option<String>,
    /// L'horaire de passage d'un contrôleur : il finit avec l'appel et ne se sauvegarde pas.
    pub(crate) guest: bool,
    /// Le chemin suivi, et le sens dans lequel la voiture le parcourt (`1` : vers son avant).
    pub(crate) plan: Option<(TrackRoute, f32)>,
    /// Secondes avant de rechercher un chemin.
    pub(crate) retry: f32,
}

impl Timetable {
    pub fn new(sheet: ItemStack, sign: f32) -> Self {
        Self {
            sheet,
            sign,
            stop: 0,
            waited: None,
            halt: None,
            status: Status::NoStops,
            call: None,
            guest: false,
            plan: None,
            retry: 0.0,
        }
    }
}

#[derive(Serialize, Deserialize)]
struct SavedTimetable {
    car: u32,
    sheet: ItemStack,
    backwards: bool,
    stop: u32,
    waited: Option<f32>,
    halt: Option<[i32; 3]>,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    timetables: Vec<SavedTimetable>,
}

/// La condition de départ d'un grand train, en quelques mots.
pub fn departure_label(departure: Departure) -> String {
    match departure {
        Departure::Full => "coffres pleins".to_string(),
        Departure::Empty => "coffres vides".to_string(),
        other => other.label(),
    }
}

/// L'état d'un train en horaire, en une phrase.
pub fn status_line(timetable: &Timetable) -> String {
    let route = route_of(timetable.sheet.damage);
    let stop = route.stops.get(timetable.stop % route.stops.len().max(1));
    let name = stop.map_or("", |s| s.station.as_str());
    if let Some(called) = &timetable.call {
        return match timetable.status {
            Status::Waiting => format!("Appelé : à quai à {called}"),
            _ => format!("Appelé à {called}"),
        };
    }
    match timetable.status {
        Status::NoStops => "L'horaire n'a aucun arrêt".to_string(),
        Status::Waiting => {
            let when = stop.map_or_else(String::new, |s| departure_label(s.departure));
            format!("À quai à {name}, départ {when}")
        }
        Status::NoStation => format!("Gare « {name} » introuvable"),
        Status::NoPath => format!("Aucune voie vers {name}"),
        Status::Blocked => format!("Arrêté devant un obstacle, vers {name}"),
        Status::AtSignal => format!("Attend au signal, vers {name}"),
        _ => format!("En route vers {name}"),
    }
}

/// Écrit `timetables.bin` (le fichier disparaît quand aucun train n'a d'horaire).
pub(super) fn write(dir: &Path, timetables: &BTreeMap<u32, Timetable>) -> Result<()> {
    let path = dir.join(FILE);
    if timetables.values().all(|t| t.guest) {
        if path.exists() {
            std::fs::remove_file(&path)?;
        }
        return Ok(());
    }
    let saved = Saved {
        version: 1,
        timetables: timetables
            .iter()
            .filter(|(_, t)| !t.guest)
            .map(|(&car, t)| SavedTimetable {
                car,
                sheet: t.sheet.clone(),
                backwards: t.sign < 0.0,
                stop: t.stop as u32,
                waited: t.waited,
                halt: t.halt.map(|p| p.to_array()),
            })
            .collect(),
    };
    let bytes = postcard::to_allocvec(&saved).context("encodage des horaires")?;
    engine_voxel::write_atomic(&path, &bytes)
}

pub(super) fn load(dir: &Path) -> Result<BTreeMap<u32, Timetable>> {
    let path = dir.join(FILE);
    if !path.exists() {
        return Ok(BTreeMap::new());
    }
    let bytes = std::fs::read(&path).with_context(|| format!("lecture de {}", path.display()))?;
    let saved: Saved = postcard::from_bytes(&bytes).context("décodage des horaires")?;
    anyhow::ensure!(saved.version == 1, "version de timetables.bin inconnue");
    Ok(saved
        .timetables
        .into_iter()
        .map(|t| {
            let timetable = Timetable {
                stop: t.stop as usize,
                waited: t.waited,
                halt: t.halt.map(IVec3::from_array),
                ..Timetable::new(t.sheet, if t.backwards { -1.0 } else { 1.0 })
            };
            (t.car, timetable)
        })
        .collect())
}

impl VoxelServer {
    /// L'horaire tenu en main.
    pub(crate) fn held_timetable(&self) -> Option<inventory::ItemStack> {
        let stack = self.players.me().inventory.selected_stack()?;
        self.content
            .items
            .get(stack.item)
            .timetable
            .then_some(stack)
    }

    /// Un clic droit avec un horaire ailleurs que sur un poste de conduite : l'écrire.
    pub fn use_timetable(&mut self) -> bool {
        if self.held_timetable().is_none() {
            return false;
        }
        self.punch();
        self.open_screen(Screen::Timetable);
        true
    }

    /// La voiture du train de `car` qui porte l'horaire.
    pub(crate) fn timetable_of(&self, car: GridId) -> Option<GridId> {
        let cars = driving::train_of(&self.mods.subgrids.borrow(), car).cars;
        let railway = self.ecs.get_resource::<Railway>()?;
        cars.iter()
            .map(|c| c.0)
            .find(|c| railway.timetables.contains_key(&c.0))
    }

    /// Range l'horaire tenu dans la voiture `car`, dont le poste regarde du côté `sign`. Celui que
    /// le train avait déjà revient dans la main.
    pub(crate) fn install_timetable(&mut self, car: GridId, sign: f32) {
        let Some(held) = self.held_timetable() else {
            return;
        };
        let sheet = ItemStack {
            item: self.content.items.get(held.item).key.clone(),
            count: 1,
            damage: held.damage,
        };
        let stops = route_of(held.damage).stops.len();
        let previous = self.timetable_of(car).and_then(|old| {
            let mut railway = self.ecs.resource_mut::<Railway>();
            railway.orders.remove(&old);
            railway.timetables.remove(&old.0)
        });
        self.players.me_mut().inventory.consume_selected();
        if let Some(previous) = previous {
            self.give_sheet(&previous.sheet);
        }
        // Le train n'obéit plus qu'à son horaire.
        let cars = driving::train_of(&self.mods.subgrids.borrow(), car).cars;
        let drivers: Vec<_> = self
            .ecs
            .get_resource::<Railway>()
            .map(|r| {
                cars.iter()
                    .filter_map(|c| r.drivers.get(&c.0).map(|d| d.player))
                    .collect()
            })
            .unwrap_or_default();
        for player in drivers {
            self.release_controls(player);
        }
        self.ecs
            .resource_mut::<Railway>()
            .timetables
            .insert(car.0, Timetable::new(sheet, sign));
        self.punch();
        self.toast(&match stops {
            0 => "Horaire vide : reprends-le pour y ajouter des arrêts".to_string(),
            1 => "Horaire rangé : 1 arrêt".to_string(),
            n => format!("Horaire rangé : {n} arrêts"),
        });
    }

    /// Rend l'objet d'un horaire au joueur courant (à ses pieds s'il n'a pas de place).
    pub(crate) fn give_sheet(&mut self, sheet: &ItemStack) {
        let Some(item) = self.content.items.id(&sheet.item) else {
            return;
        };
        self.give_or_drop(inventory::ItemStack {
            item,
            count: 1,
            damage: sheet.damage,
        });
    }

    /// Retire l'horaire de la voiture `car` et le rend au joueur courant.
    pub(crate) fn take_timetable(&mut self, car: GridId) {
        let removed = {
            let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
                return;
            };
            railway.orders.remove(&car);
            railway.timetables.remove(&car.0)
        };
        if let Some(timetable) = removed {
            self.give_sheet(&timetable.sheet);
        }
    }

    /// L'écran de l'horaire tenu : ses arrêts et les gares connues.
    pub fn timetable_view(&self) -> Option<RouteView> {
        let held = self.held_timetable()?;
        Some(RouteView {
            stops: route_of(held.damage).stops,
            stations: self.ecs.get_resource::<Railway>()?.atlas.halt_names(),
        })
    }

    /// L'écran du train qui porte un horaire.
    pub fn scheduled_view(&self, car: u32) -> Option<TrainView> {
        let railway = self.ecs.get_resource::<Railway>()?;
        let timetable = railway.timetables.get(&car)?;
        let stops = route_of(timetable.sheet.damage).stops;
        Some(TrainView {
            next: (timetable.stop % stops.len().max(1)) as u8,
            status: status_line(timetable),
            stops,
        })
    }
}
