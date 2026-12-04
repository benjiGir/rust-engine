//! Le **pilote** des grands trains : à chaque pas, il cherche le chemin de chaque train en
//! horaire vers sa gare, lui commande sa vitesse et ses aiguillages, et attend à quai la condition
//! de départ. Le mouvement lui-même est celui de la conduite à la main (`driving.rs`).

use std::collections::{HashMap, HashSet};

use engine_voxel::{
    ChunkStreamer, GridId, ItemRegistry, Steering, SubGrids, TrackRun, find_route, received_power,
};
use glam::IVec3;

use super::driving::Pull;
use super::schedule::Timetable;
use super::signals::{Traffic, train_number};
use super::{Railway, cargo, driving};
use crate::components::OnGrid;
use crate::server::VoxelServer;
use crate::vehicles::trains::{Departure, Status, Stop, route_of};

/// La part du freinage possible qu'il prévoit pour s'arrêter à quai.
const APPROACH: f32 = 0.5;
/// À cette distance du milieu du quai, le train est arrivé.
const ARRIVED: f32 = 0.02;
/// Secondes avant de chercher de nouveau un chemin quand il n'y en avait pas.
const RETRY: f32 = 2.0;
/// Ce qu'il réserve devant lui en plus de sa distance de freinage.
const SIGHT: f32 = 8.0;
/// À moins de cette distance d'un signal fermé, un train immobile dit qu'il l'attend : l'avant
/// d'une voiture peut buter, un peu avant lui, sur le train juste au-delà.
const AT_SIGNAL: f32 = 3.0;
/// Secondes d'arrêt devant un obstacle ou un signal avant de chercher un autre chemin.
const PATIENCE: f32 = 5.0;
/// Secondes à quai avant de regarder les coffres : le temps que les bras commencent.
const SETTLE: f32 = 2.0;
/// Secondes à quai avant de regarder qui est à bord : le temps de monter ou de descendre.
const BOARDING: f32 = 3.0;
/// Les secondes qu'un train appelé au sifflet reste à quai.
pub(crate) const CALL_WAIT: u16 = 20;

/// Ce que le pilote commande à un train pour ce pas.
#[derive(Debug, Clone)]
pub(crate) struct Order {
    /// La vitesse voulue, positive vers l'avant de la voiture qui porte l'horaire.
    pub speed: f32,
    /// Les morceaux à suivre, dans le sens de la marche.
    pub path: Vec<TrackRun>,
}

impl Order {
    /// S'arrêter, en ralentissant si le train roule encore à `speed`.
    fn stop(speed: f32, pull: Pull, dt: f32) -> Self {
        Self {
            speed: driving::next_speed(speed, 0.0, pull.without_push(speed), dt),
            path: Vec::new(),
        }
    }

    pub fn steering(&self) -> Steering<'_> {
        Steering::Path(&self.path)
    }
}

/// Ce que le pilote lit du monde.
struct Scene<'a> {
    streamer: &'a ChunkStreamer,
    grids: &'a SubGrids,
    atlas: &'a engine_voxel::TrackAtlas,
    items: &'a ItemRegistry,
    weights: &'a HashMap<GridId, f32>,
    /// Les voitures qui ont un joueur à bord.
    ridden: &'a HashSet<GridId>,
}

impl Scene<'_> {
    /// La voiture de tête quand le train de `car` roule dans le sens `dir` de celle-ci, et si
    /// elle-même avance alors vers son avant.
    fn leader(&self, car: GridId, dir: f32) -> Option<(GridId, bool)> {
        let train = driving::train_of(self.grids, car);
        let (_, sense) = train.place_of(car)?;
        let toward_head = dir * sense > 0.0;
        let &(leader, flipped) = if toward_head {
            train.cars.first()?
        } else {
            train.cars.last()?
        };
        Some((leader, toward_head != flipped))
    }

    /// La masse et la pente du train de `car`, comptées vers l'avant de cette voiture.
    fn pull(&self, car: GridId) -> Pull {
        let train = driving::train_of(self.grids, car);
        let sense = train.place_of(car).map_or(1.0, |(_, sense)| sense);
        driving::dynamics::pull_of(self.grids, &train, self.weights).seen(sense)
    }

    /// Le bogie de tête dans ce sens : son morceau de voie et ce qui en est parcouru.
    fn head(&self, car: GridId, dir: f32) -> Option<(TrackRun, f32)> {
        let (leader, ahead) = self.leader(car, dir)?;
        self.grids.get(leader)?.borrow().rail.as_ref()?.head(ahead)
    }

    /// Cherche le chemin vers la gare `station`, d'abord dans le sens du poste de conduite, et
    /// de préférence sans passer là où se trouve un autre train.
    fn plan(&self, car: GridId, timetable: &mut Timetable, station: &str, traffic: &Traffic) {
        let goals: Vec<IVec3> = self
            .atlas
            .halts()
            .filter(|(_, name)| *name == station)
            .filter_map(|(halt, _)| self.atlas.platform(self.streamer, halt))
            .collect();
        timetable.retry = RETRY;
        if goals.is_empty() {
            timetable.status = Status::NoStation;
            return;
        }
        // Le train déjà à cheval sur le quai y est arrivé.
        if let Some(platform) = self.standing_at(car, &goals) {
            timetable.halt = self.halt_at(station, platform);
            timetable.waited = Some(0.0);
            timetable.status = Status::Waiting;
            return;
        }
        let sections = |cell| self.atlas.section(self.streamer, cell);
        let train = train_number(self.grids, car);
        let held = |run: &TrackRun| traffic.held_by_others(train, run);
        let found = [timetable.sign, -timetable.sign]
            .into_iter()
            .find_map(|dir| {
                let (run, done) = self.head(car, dir)?;
                let route = find_route(run, done, &goals, &sections, &held)
                    .or_else(|| find_route(run, done, &goals, &sections, &|_| false))?;
                Some((route, dir))
            });
        let Some((route, dir)) = found else {
            timetable.status = Status::NoPath;
            return;
        };
        // La route déjà prolongée au-delà du bogie de tête a pu prendre une autre branche.
        if let Some((leader, ahead)) = self.leader(car, dir)
            && let Some(grid) = self.grids.get(leader)
            && let Some(rail) = grid.borrow_mut().rail.as_mut()
        {
            rail.cut_ahead(ahead);
        }
        timetable.plan = Some((route, dir));
        timetable.status = Status::Travelling;
        timetable.retry = 0.0;
    }

    /// Le premier des tronçons `goals` que le train de `car` couvre.
    fn standing_at(&self, car: GridId, goals: &[IVec3]) -> Option<IVec3> {
        let cars = driving::train_of(self.grids, car).cars;
        cars.into_iter().find_map(|(id, _)| {
            let grid = self.grids.get(id)?.borrow();
            let mut covered = grid.rail.as_ref()?.covered(0.0, 0.0);
            covered
                .find(|run| run.link.is_none() && goals.contains(&run.cell))
                .map(|run| run.cell)
        })
    }

    /// Le panneau de ce nom dont le quai est `platform`.
    fn halt_at(&self, station: &str, platform: IVec3) -> Option<IVec3> {
        self.atlas
            .halts()
            .filter(|(_, name)| *name == station)
            .map(|(halt, _)| halt)
            .find(|&halt| self.atlas.platform(self.streamer, halt) == Some(platform))
    }

    /// Un pas de l'horaire de la voiture `car`.
    fn drive(
        &self,
        car: GridId,
        timetable: &mut Timetable,
        traffic: &mut Traffic,
        dt: f32,
    ) -> Order {
        let speed = self
            .grids
            .get(car)
            .and_then(|g| g.borrow().rail.as_ref().map(|rail| rail.speed))
            .unwrap_or(0.0);
        let pull = self.pull(car);
        let stand = Order::stop(speed, pull, dt);
        let stops = route_of(timetable.sheet.damage).stops;
        // Sans arrêt écrit, seul un appel le fait rouler.
        if stops.is_empty() && timetable.call.is_none() {
            timetable.status = Status::NoStops;
            return stand;
        }
        timetable.stop %= stops.len().max(1);
        // Un appel au sifflet passe devant l'arrêt prévu.
        let stop = match &timetable.call {
            Some(station) => Stop {
                station: station.clone(),
                departure: Departure::Wait(CALL_WAIT),
            },
            None => stops[timetable.stop].clone(),
        };
        if let Some(waited) = timetable.waited {
            let waited = waited + dt;
            timetable.waited = Some(waited);
            timetable.status = Status::Waiting;
            let leave = match stop.departure {
                Departure::Signal => timetable
                    .halt
                    .is_some_and(|halt| received_power(self.streamer, halt) > 0),
                Departure::Wait(seconds) => waited >= f32::from(seconds),
                Departure::Aboard | Departure::Nobody => {
                    let aboard = driving::train_of(self.grids, car)
                        .cars
                        .iter()
                        .any(|c| self.ridden.contains(&c.0));
                    waited >= BOARDING && aboard == (stop.departure == Departure::Aboard)
                }
                // Un train à l'arrêt sur un quai « sans arrêt » repart aussitôt.
                Departure::Pass => true,
                Departure::Full | Departure::Empty => {
                    waited >= SETTLE
                        && cargo::cargo_ready(self.grids, self.items, car, stop.departure)
                }
            };
            if leave {
                // Après un appel, il reprend l'arrêt qu'il visait.
                if timetable.call.take().is_none() {
                    timetable.stop = (timetable.stop + 1) % stops.len().max(1);
                }
                timetable.waited = None;
                timetable.halt = None;
                timetable.status = Status::Travelling;
                timetable.retry = 0.0;
            }
            return stand;
        }
        if timetable.plan.is_none() {
            timetable.retry = (timetable.retry - dt).max(0.0);
            // On ne repart que d'un train arrêté.
            if timetable.retry > 0.0 || speed != 0.0 {
                return stand;
            }
            self.plan(car, timetable, &stop.station, traffic);
            // Une gare d'appel qu'il ne peut pas atteindre : il reprend son horaire.
            if matches!(timetable.status, Status::NoStation | Status::NoPath) {
                timetable.call = None;
            }
        }
        let Some((route, dir)) = timetable.plan.as_mut() else {
            return stand;
        };
        let dir = *dir;
        let Some((done, left)) = self
            .head(car, dir)
            .and_then(|(run, done)| Some((done, route.follow(&run, done)?)))
        else {
            // Il a quitté son chemin (voie changée, voiture attelée) : en chercher un autre.
            timetable.plan = None;
            return stand;
        };
        let current = (speed * dir).max(0.0);
        // Sans arrêt : il passe le quai sans ralentir et vise déjà la gare suivante, si elle est
        // dans son sens de marche ; sinon il s'arrête et cherche son chemin à l'arrêt.
        if stop.departure == Departure::Pass && left <= ARRIVED.max(2.0 * current * dt) {
            timetable.stop = (timetable.stop + 1) % stops.len();
            timetable.plan = None;
            self.plan(car, timetable, &stops[timetable.stop].station, traffic);
            return match &timetable.plan {
                Some((route, next)) if *next == dir => Order {
                    speed: dir * current,
                    path: route.ahead().to_vec(),
                },
                _ => stand,
            };
        }
        if left <= ARRIVED {
            let platform = route.goal();
            timetable.plan = None;
            timetable.halt = self.halt_at(&stop.station, platform);
            timetable.waited = Some(0.0);
            timetable.status = Status::Waiting;
            // Il arrive au pas : il s'arrête net.
            return Order::stop(0.0, pull, dt);
        }
        // Un train lourd ou en descente freine plus tôt.
        let ahead = pull.seen(dir);
        let approach = APPROACH * ahead.braking(1.0);
        let look = current * current / (2.0 * approach) + SIGHT;
        let train = train_number(self.grids, car);
        // Jusqu'où il peut avancer : le quai, ou un signal fermé avant lui.
        let signal = traffic
            .clearance(train, route.ahead(), done, look)
            .filter(|&stop| stop < left);
        // Un quai « sans arrêt » ne freine pas le train.
        let room = signal.unwrap_or(if stop.departure == Departure::Pass {
            f32::MAX
        } else {
            left
        });
        let wanted = if room <= ARRIVED {
            0.0
        } else {
            driving::next_speed(current, 1.0, ahead, dt)
                .min((2.0 * approach * room).sqrt())
                .min(room / dt)
        };
        // Le pas précédent voulait avancer et le train est resté sur place.
        if current == 0.0 && timetable.retry < 0.0 {
            timetable.status = if signal.is_some_and(|stop| stop <= AT_SIGNAL) {
                Status::AtSignal
            } else {
                Status::Blocked
            };
        } else if current > 0.0 {
            timetable.status = Status::Travelling;
        }
        timetable.retry = if current == 0.0 {
            timetable.retry.min(0.0) - dt
        } else {
            0.0
        };
        let path = route.ahead().to_vec();
        if timetable.retry < -PATIENCE {
            timetable.plan = None;
            timetable.retry = 0.0;
        }
        Order {
            speed: dir * wanted,
            path,
        }
    }
}

impl VoxelServer {
    /// Chaque pas, avant que les voitures roulent : les ordres des trains en horaire. Un train
    /// arrivé à quai ouvre ses portes ; en partant, il les ferme et siffle.
    pub(crate) fn run_timetables(&mut self, dt: f32) {
        for (car, arrived) in self.order_trains(dt) {
            self.set_train_doors(car, arrived);
            self.announce_halt(car, arrived);
            if !arrived {
                self.whistle_train(car);
            }
        }
        self.retire_conductors();
    }

    /// Donne leurs ordres aux trains en horaire. Renvoie ceux qui viennent d'arriver à quai
    /// (`true`) ou de le quitter.
    fn order_trains(&mut self, dt: f32) -> Vec<(GridId, bool)> {
        let mut stopping = Vec::new();
        let shared = self.world.clone();
        let streamer = shared.borrow();
        let grids = self.mods.subgrids.clone();
        let grids = grids.borrow();
        let items = self.content.items.clone();
        let ridden: HashSet<GridId> = self
            .players
            .iter()
            .filter_map(|p| self.ecs.get::<OnGrid>(p.entity).map(|on| on.0))
            .collect();
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return stopping;
        };
        let railway = &mut *railway;
        let atlas = &railway.atlas;
        railway
            .traffic
            .survey(atlas.revision(), || atlas.cantons(&streamer), &grids);
        let scene = Scene {
            streamer: &streamer,
            grids: &grids,
            atlas,
            items: &items,
            weights: &railway.weights,
            ridden: &ridden,
        };
        let mut orders = HashMap::new();
        for (&number, timetable) in &mut railway.timetables {
            let car = GridId(number);
            let rolling = grids.get(car).is_some_and(|g| g.borrow().rail.is_some());
            if rolling {
                let waiting = timetable.waited.is_some();
                let order = scene.drive(car, timetable, &mut railway.traffic, dt);
                orders.insert(car, order);
                let now = timetable.waited.is_some();
                if waiting != now {
                    stopping.push((car, now));
                }
            }
        }
        railway.orders = orders;
        stopping
    }
}
