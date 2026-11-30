//! Les trains vus du serveur : tenir la carte des rails, ranger une feuille de route dans une
//! locomotive, et les écrans de la gare, de la feuille de route et du train.

use engine_ecs::Entity;
use engine_voxel::{
    BlockAccess, ItemStack, RAIL_SIDES, STATION, clean_station_name, received_power, station_name,
};
use glam::IVec3;
use rustc_hash::FxHashSet;
use serde::{Deserialize, Serialize};

use super::{
    Departure, MAX_STOPS, MAX_WAIT, RailMap, Route, Status, Stop, Train, Trains, route_of,
};
use crate::player::item_data::{self, ItemData};
use crate::server::VoxelServer;
use crate::server::screens::Screen;
use crate::vehicles::carts::{self, Cart, CartKind};

/// Tous les combien de pas la carte revérifie les gares et les sémaphores connus (une demi
/// seconde), et tous les combien les rails aussi (deux secondes).
const CHECK_SIDES: u64 = 30;
const CHECK_RAILS: u64 = 120;

/// Un geste dans l'écran d'une gare, d'une feuille de route ou d'un train.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum TrainAction {
    /// Renommer la gare ouverte.
    Rename(String),
    /// Ajouter un arrêt à cette gare au bout de la feuille tenue.
    AddStop(String),
    RemoveStop(u8),
    /// Avancer cet arrêt d'une place (`up`) ou le reculer.
    MoveStop {
        stop: u8,
        up: bool,
    },
    SetDeparture {
        stop: u8,
        departure: Departure,
    },
    /// Reprendre la feuille de route de la locomotive ouverte.
    TakeRoute,
}

/// Ce que montre l'écran d'une gare.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct StationView {
    pub name: String,
    /// Un rail touche-t-il la gare ?
    pub on_track: bool,
    /// Les trains à quai, et ceux qui viennent.
    pub at_platform: Vec<String>,
    pub expected: Vec<String>,
    pub powered: bool,
}

/// Ce que montre l'écran d'une feuille de route tenue.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct RouteView {
    pub stops: Vec<Stop>,
    /// Les gares connues dans cette dimension.
    pub stations: Vec<String>,
}

/// Ce que montre en plus l'écran d'une locomotive.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrainView {
    pub stops: Vec<Stop>,
    /// L'arrêt visé.
    pub next: u8,
    pub status: String,
}

/// L'état d'un train, en une phrase.
pub fn status_line(train: &Train) -> String {
    let route = train.route();
    let name = route
        .stops
        .get(train.stop % route.stops.len().max(1))
        .map_or("", |s| s.station.as_str());
    match train.status {
        Status::NoStops => "La feuille de route n'a aucun arrêt".to_string(),
        Status::Travelling => format!("En route vers {name}"),
        Status::Waiting => {
            let when = route
                .stops
                .get(train.stop % route.stops.len().max(1))
                .map_or_else(String::new, |s| s.departure.label());
            format!("À quai à {name}, départ {when}")
        }
        Status::NoStation => format!("Gare « {name} » introuvable"),
        Status::NoPath => format!("Aucune voie vers {name}"),
        Status::Blocked | Status::AtSignal => {
            format!("Attend que la voie se libère, vers {name}")
        }
        Status::NoFuel => "Plus de combustible".to_string(),
        Status::Derailed => "Un wagon a déraillé".to_string(),
        Status::Frozen => "Trop loin des joueurs : le train attend".to_string(),
    }
}

impl VoxelServer {
    /// La case `pos` du monde a pu changer (rail, gare, sémaphore) : la carte la relit, ainsi que
    /// ses voisines, et une gare neuve reçoit un nom.
    pub fn observe_rails(&mut self, pos: IVec3) {
        let around = std::iter::once(pos).chain(
            RAIL_SIDES
                .into_iter()
                .flat_map(|s| (-1..=1).map(move |k| pos + s + IVec3::Y * k)),
        );
        let around: Vec<IVec3> = around.collect();
        for at in around {
            self.observe_rail_cell(at);
        }
    }

    /// Relit une case chargée pour la carte des rails.
    fn observe_rail_cell(&mut self, pos: IVec3) {
        let Some(mut map) = self.ecs.get_resource_mut::<RailMap>() else {
            return;
        };
        let mut streamer = self.streamer_mut();
        if !streamer.is_generated(engine_voxel::World::chunk_containing(pos.as_vec3())) {
            return;
        }
        let block = streamer.world().block(pos);
        let station = self.registry.def(block).behavior.as_deref() == Some(STATION);
        if station && station_name(&*streamer, pos).is_empty() {
            // Le premier numéro libre.
            let used = map.0.station_names();
            let name = (1..)
                .map(|n| format!("Gare {n}"))
                .find(|n| !used.contains(n))
                .unwrap_or_default();
            if let Some(entity) = streamer.ensure_block_entity(pos) {
                entity.data = name.into_bytes();
            }
        }
        map.0.observe(&*streamer, pos);
    }

    /// À chaque pas : apprendre les rails des chunks chargés, et de temps en temps vérifier que ce
    /// que la carte retient est toujours là.
    pub fn tend_rails(&mut self, loaded: &[IVec3]) {
        for &pos in loaded {
            let rail = {
                let streamer = self.streamer();
                let def = self.registry.def(streamer.world().block(pos));
                def.rail.is_some()
                    || matches!(
                        def.behavior.as_deref(),
                        Some(STATION | engine_voxel::SEMAPHORE)
                    )
            };
            if rail {
                self.observe_rail_cell(pos);
            }
        }
        let step = self.sim_step;
        if !step.is_multiple_of(CHECK_SIDES) {
            return;
        }
        let known: Vec<IVec3> = {
            let Some(map) = self.ecs.get_resource::<RailMap>() else {
                return;
            };
            if step.is_multiple_of(CHECK_RAILS) {
                map.0.positions().collect()
            } else {
                map.0
                    .stations()
                    .map(|(p, _)| p)
                    .chain(map.0.semaphores())
                    .collect()
            }
        };
        for pos in known {
            self.observe_rail_cell(pos);
        }
    }

    /// La feuille de route tenue en main.
    fn held_route(&self) -> Option<crate::player::inventory::ItemStack> {
        let stack = self.players.me().inventory.selected_stack()?;
        self.content.items.get(stack.item).route.then_some(stack)
    }

    /// Un clic droit avec une feuille de route : la ranger dans la locomotive visée (`true`).
    pub fn use_route_on_cart(&mut self) -> bool {
        let Some(held) = self.held_route() else {
            return false;
        };
        let Some(entity) = self.aimed_cart() else {
            return false;
        };
        let Some((kind, number)) = self.ecs.get::<Cart>(entity).map(|c| (c.kind, c.id)) else {
            return false;
        };
        if kind != CartKind::Locomotive {
            self.toast("La feuille de route se range dans la locomotive");
            return true;
        }
        let sheet = ItemStack {
            item: self.content.items.get(held.item).key.clone(),
            count: 1,
            damage: held.damage,
        };
        let stops = route_of(held.damage).stops.len();
        let slot = self.players.me().inventory.selected;
        // La feuille change de place avec celle qui y était.
        let previous = self
            .ecs
            .resource_mut::<Trains>()
            .list
            .insert(number, Train::new(sheet))
            .map(|t| t.sheet);
        self.players.me_mut().inventory.consume_selected();
        if let Some(previous) = previous
            && let Some(item) = self.content.items.id(&previous.item)
        {
            self.players.me_mut().inventory.slots[slot] =
                Some(crate::player::inventory::ItemStack {
                    item,
                    count: 1,
                    damage: previous.damage,
                });
        }
        self.punch();
        self.toast(&match stops {
            0 => "Feuille de route vide : ajoute des arrêts avant de la ranger".to_string(),
            1 => "Feuille de route rangée : 1 arrêt".to_string(),
            n => format!("Feuille de route rangée : {n} arrêts"),
        });
        true
    }

    /// Un clic droit avec une feuille de route ailleurs : l'écrire.
    pub fn use_route(&mut self) -> bool {
        if self.held_route().is_none() {
            return false;
        }
        self.punch();
        self.open_screen(Screen::Route);
        true
    }

    /// Un clic droit sur une gare : son écran.
    pub fn use_station(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        if self.registry.def(block).behavior.as_deref() != Some(STATION) {
            return false;
        }
        self.observe_rails(hit.block_pos);
        self.punch();
        self.open_screen(Screen::Station(hit.block_pos));
        true
    }

    pub fn station_view(&self, pos: IVec3) -> Option<StationView> {
        let streamer = self.streamer();
        if self
            .registry
            .def(streamer.world().block(pos))
            .behavior
            .as_deref()
            != Some(STATION)
        {
            return None;
        }
        let name = station_name(&*streamer, pos);
        let platforms: Vec<IVec3> = RAIL_SIDES
            .into_iter()
            .map(|s| pos + s)
            .filter(|&p| engine_voxel::rail_at(&*streamer, p).is_some())
            .collect();
        let (mut at_platform, mut expected) = (Vec::new(), Vec::new());
        let trains = self.ecs.get_resource::<Trains>()?;
        let carts: Vec<_> = carts::all(&self.ecs)
            .into_iter()
            .filter_map(|e| self.ecs.get::<Cart>(e))
            .collect();
        // Les wagons sans horaire à quai : ni une locomotive en horaire, ni un de ses attelés.
        let mut scheduled: FxHashSet<u32> = trains.list.keys().copied().collect();
        loop {
            let before = scheduled.len();
            for cart in &carts {
                if scheduled.contains(&cart.id) {
                    scheduled.extend(cart.links.iter().copied());
                } else if cart.links.iter().any(|l| scheduled.contains(l)) {
                    scheduled.insert(cart.id);
                }
            }
            if scheduled.len() == before {
                break;
            }
        }
        let loose: Vec<u32> = carts
            .iter()
            .filter(|c| !scheduled.contains(&c.id))
            .filter(|c| c.rail_block().is_some_and(|p| platforms.contains(&p)))
            .map(|c| c.id)
            .collect();
        for (number, train) in &trains.list {
            let route = train.route();
            let Some(stop) = route.stops.get(train.stop % route.stops.len().max(1)) else {
                continue;
            };
            if stop.station != name {
                continue;
            }
            if train.waited.is_some() {
                at_platform.push(format!(
                    "Train n° {number}, départ {}",
                    stop.departure.label()
                ));
            } else {
                expected.push(format!("Train n° {number} : {}", status_line(train)));
            }
        }
        at_platform.extend(loose.iter().map(|n| format!("Wagon n° {n}")));
        Some(StationView {
            name,
            on_track: !platforms.is_empty(),
            at_platform,
            expected,
            powered: received_power(&*streamer, pos) > 0,
        })
    }

    pub fn route_view(&self) -> Option<RouteView> {
        let held = self.held_route()?;
        Some(RouteView {
            stops: route_of(held.damage).stops,
            stations: self
                .ecs
                .get_resource::<RailMap>()
                .map(|m| m.0.station_names())
                .unwrap_or_default(),
        })
    }

    pub fn train_view(&self, cart: Entity) -> Option<TrainView> {
        let number = self.ecs.get::<Cart>(cart)?.id;
        let trains = self.ecs.get_resource::<Trains>()?;
        let train = trains.list.get(&number)?;
        let stops = train.route().stops;
        Some(TrainView {
            next: (train.stop % stops.len().max(1)) as u8,
            stops,
            status: status_line(train),
        })
    }

    /// Applique un geste d'écran des trains, pour l'écran ouvert par le joueur courant.
    pub fn train_action(&mut self, action: TrainAction) {
        match (action, self.players.me().screen) {
            (TrainAction::Rename(name), Some(Screen::Station(pos))) => {
                self.rename_station(pos, &name)
            }
            (TrainAction::Rename(name), Some(Screen::Halt(pos))) => self.rename_halt(pos, &name),
            (TrainAction::TakeRoute, Some(Screen::ScheduledTrain(car))) => {
                self.take_timetable(engine_voxel::GridId(car))
            }
            (TrainAction::TakeRoute, Some(Screen::Cart(id))) => {
                let Some(cart) = self.server_entity(id) else {
                    return;
                };
                self.take_route(cart);
            }
            (action, Some(Screen::Route)) => {
                if let Some(held) = self.held_route() {
                    self.edit_sheet(held, action);
                }
            }
            (
                TrainAction::SetDeparture {
                    departure: Departure::Full | Departure::Empty,
                    ..
                },
                Some(Screen::Timetable),
            ) => {
                log::warn!("les grands trains ne chargent pas encore");
            }
            (action, Some(Screen::Timetable)) => {
                if let Some(held) = self.held_timetable() {
                    self.edit_sheet(held, action);
                }
            }
            (action, screen) => {
                log::warn!("geste de train refusé : {action:?} (écran ouvert : {screen:?})");
            }
        }
    }

    /// Donne un nouveau nom à la gare en `pos` (les feuilles de route désignent les gares par leur
    /// nom : deux gares de même nom sont deux quais au choix).
    pub fn rename_station(&mut self, pos: IVec3, name: &str) {
        let name = clean_station_name(name);
        if name.is_empty() {
            return;
        }
        {
            let mut streamer = self.streamer_mut();
            let block = streamer.world().block(pos);
            if self.registry.def(block).behavior.as_deref() != Some(STATION) {
                return;
            }
            let Some(entity) = streamer.ensure_block_entity(pos) else {
                return;
            };
            entity.data = name.into_bytes();
        }
        self.observe_rail_cell(pos);
    }

    fn take_route(&mut self, cart: Entity) {
        let Some(number) = self.ecs.get::<Cart>(cart).map(|c| c.id) else {
            return;
        };
        let Some(train) = self.ecs.resource_mut::<Trains>().list.remove(&number) else {
            return;
        };
        let Some(item) = self.content.items.id(&train.sheet.item) else {
            return;
        };
        let items = self.content.items.clone();
        let stack = crate::player::inventory::ItemStack {
            item,
            count: 1,
            damage: train.sheet.damage,
        };
        if self.players.me_mut().inventory.add_stack(stack, &items) > 0 {
            // Pas de place : elle reste dans la locomotive.
            self.ecs.resource_mut::<Trains>().list.insert(number, train);
            self.toast("Inventaire plein");
        }
    }

    /// Modifie les arrêts de l'objet tenu (feuille de route ou horaire) ; sa fiche est créée au
    /// premier arrêt.
    fn edit_sheet(&mut self, held: crate::player::inventory::ItemStack, action: TrainAction) {
        let mut route = route_of(held.damage);
        if !apply(&mut route, action) {
            return;
        }
        let slot = self.players.me().inventory.selected;
        if item_data::is_extended(held.damage) {
            item_data::write(|s| {
                if let Some(sheet) = s.edit(item_data::number(held.damage), false) {
                    sheet.route = Some(route);
                }
            });
        } else {
            let number = item_data::write(|s| {
                s.create(ItemData {
                    route: Some(route),
                    ..ItemData::default()
                })
            });
            if let (Some(number), Some(stack)) =
                (number, self.players.me_mut().inventory.slots[slot].as_mut())
            {
                stack.damage = item_data::EXTENDED | number;
            }
        }
    }
}

/// Le geste appliqué à une liste d'arrêts ; `false` s'il ne change rien.
fn apply(route: &mut Route, action: TrainAction) -> bool {
    let count = route.stops.len();
    match action {
        TrainAction::AddStop(station) => {
            let station = clean_station_name(&station);
            if station.is_empty() || count >= MAX_STOPS {
                return false;
            }
            route.stops.push(Stop {
                station,
                departure: Departure::default(),
            });
        }
        TrainAction::RemoveStop(i) if usize::from(i) < count => {
            route.stops.remove(usize::from(i));
        }
        TrainAction::MoveStop { stop, up } => {
            let from = usize::from(stop);
            let to = if up {
                from.checked_sub(1)
            } else {
                Some(from + 1)
            };
            match to {
                Some(to) if from < count && to < count => route.stops.swap(from, to),
                _ => return false,
            }
        }
        TrainAction::SetDeparture { stop, departure } => {
            let Some(target) = route.stops.get_mut(usize::from(stop)) else {
                return false;
            };
            target.departure = match departure {
                Departure::Wait(s) => Departure::Wait(s.clamp(1, MAX_WAIT)),
                other => other,
            };
        }
        _ => return false,
    }
    true
}
