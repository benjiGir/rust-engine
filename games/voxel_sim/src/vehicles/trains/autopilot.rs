//! Le pilote des trains en horaire. À chaque pas fixe, avant que les wagons roulent :
//!
//! 1. il regroupe les wagons attelés et trouve la tête de chaque train ;
//! 2. à quai, il attend la condition de départ de l'arrêt ;
//! 3. en route, il cherche le chemin vers la gare suivante, et repart en marche arrière si la
//!    voie ne continue que de ce côté ;
//! 4. il regarde devant lui (la distance de freinage) : il **réserve** les cantons et les
//!    aiguillages libres, s'arrête avant ceux d'un autre train, et met les aiguillages dans la
//!    bonne position ;
//! 5. il donne à chaque wagon la vitesse permise ([`TrainControl`]) : le système des wagons
//!    l'applique.

use engine_ecs::{Entity, World};
use engine_voxel::{
    ChunkStreamer, PathRail, Rail, RailAtlas, RailMotion, find_rail_path, forced_switch, rail_at,
    rail_neighbours, received_power, set_switch,
};
use glam::{IVec3, Vec3};
use rustc_hash::{FxHashMap, FxHashSet};

use super::{
    Claim, Departure, LOADED_TRAINS, RailMap, Status, Stop, Train, TrainAnchors, TrainControl,
    Trains,
};
use crate::mobs::FixedDt;
use crate::shared::StreamerExt;
use crate::vehicles::carts::{self, Cart, CartCargo, CartItems, CartKind, Ride};

/// La décélération d'un train qui s'arrête, en blocs par seconde².
const BRAKE: f32 = 6.0;
/// Ce que le pilote regarde au-delà de sa distance de freinage, en blocs.
const MARGIN: f32 = 4.0;
/// La distance gardée avant le rail d'un sémaphore ou d'un aiguillage où l'on doit s'arrêter.
const STOP_SHORT: f32 = 0.6;
/// L'écart au milieu du rail à quai à partir duquel le train est arrivé.
const ARRIVED: f32 = 0.1;
/// La plus petite vitesse permise tant qu'il reste du chemin.
const CREEP: f32 = 0.4;
/// Un wagon plus près que cela du centre d'un aiguillage l'occupe (plus que l'écart d'un
/// attelage : un train qui passe le tient sans interruption).
const JUNCTION_REACH: f32 = 1.6;
/// Le temps minimum à quai, en secondes.
const MIN_WAIT: f32 = 1.0;
/// Le temps entre deux recherches quand aucun chemin n'existe, en secondes.
const RETRY: f32 = 1.0;

/// Un wagon vu par le pilote.
struct Car {
    entity: Entity,
    id: u32,
    kind: CartKind,
    /// Sur un rail : son mouvement, avec la forme actuelle du rail.
    motion: Option<RailMotion>,
    position: Vec3,
    links: Vec<u32>,
    frozen: bool,
}

/// Ce qu'un train veut faire à ce pas, avant les réservations.
struct Plan {
    loco: u32,
    /// Ses wagons (indices), de la tête à la queue.
    cars: Vec<usize>,
    /// La distance jusqu'au milieu du rail à quai.
    goal: f32,
    /// Ce qu'il lui faut devant lui, dans l'ordre : la distance, la réservation, et pour un
    /// aiguillage la position voulue.
    wanted: Vec<(f32, Claim, Option<bool>)>,
}

/// Le système de pas fixe.
pub fn update(world: &mut World) {
    if world.get_resource::<Trains>().is_none() {
        return;
    }
    let mut trains = std::mem::take(&mut *world.resource_mut::<Trains>());
    let atlas = std::mem::take(&mut world.resource_mut::<RailMap>().0);
    let mut control = FxHashMap::default();
    let mut anchors = Vec::new();
    if !trains.list.is_empty() || !trains.forced.is_empty() {
        drive(world, &mut trains, &atlas, &mut control, &mut anchors);
    }
    *world.resource_mut::<Trains>() = trains;
    world.resource_mut::<RailMap>().0 = atlas;
    world.resource_mut::<TrainControl>().0 = control;
    world.resource_mut::<TrainAnchors>().0 = anchors;
}

/// Le rail en `pos` : le vrai si son chunk est chargé, sinon celui que la carte a retenu.
fn lookup(streamer: &ChunkStreamer, atlas: &RailAtlas, pos: IVec3) -> Option<Rail> {
    if streamer.is_generated(engine_voxel::World::chunk_containing(pos.as_vec3())) {
        rail_at(streamer, pos)
    } else {
        atlas.rail(pos)
    }
}

fn collect(world: &World, rails: &dyn Fn(IVec3) -> Option<Rail>) -> Vec<Car> {
    carts::all(world)
        .into_iter()
        .filter_map(|entity| {
            let cart = world.get::<Cart>(entity)?;
            let position = world
                .get::<crate::components::Transform>(entity)
                .map(|t| t.position)
                .unwrap_or_default();
            let motion = match cart.ride {
                Ride::Rail(mut m) => {
                    if let Some(rail) = rails(m.pos) {
                        m.shape = rail.shape;
                    }
                    Some(m)
                }
                Ride::Free { .. } => None,
            };
            Some(Car {
                entity,
                id: cart.id,
                kind: cart.kind,
                motion,
                position,
                links: cart.links.clone(),
                frozen: cart.frozen,
            })
        })
        .collect()
}

fn linked(a: &Car, b: &Car) -> bool {
    a.links.contains(&b.id) || b.links.contains(&a.id)
}

/// Les trains : pour chaque wagon, le plus petit numéro des wagons qui lui sont reliés.
fn groups(cars: &[Car]) -> Vec<u32> {
    let mut group: Vec<u32> = cars.iter().map(|c| c.id).collect();
    loop {
        let mut changed = false;
        for i in 0..cars.len() {
            for j in i + 1..cars.len() {
                if linked(&cars[i], &cars[j]) && group[i] != group[j] {
                    let low = group[i].min(group[j]);
                    (group[i], group[j]) = (low, low);
                    changed = true;
                }
            }
        }
        if !changed {
            return group;
        }
    }
}

/// Le sens de la marche d'un wagon sur rail.
fn forward(motion: &RailMotion) -> Vec3 {
    motion.tangent() * motion.heading
}

/// Les wagons du train de la locomotive `loco`, de la tête à la queue : on remonte la chaîne des
/// attelages de chaque côté de la locomotive.
fn chain(cars: &[Car], loco: usize) -> Vec<usize> {
    let dir = cars[loco].motion.as_ref().map_or(Vec3::X, forward);
    let from = cars[loco].position;
    let mut seen = vec![false; cars.len()];
    seen[loco] = true;
    let walk = |start: usize, seen: &mut Vec<bool>| {
        let mut out = vec![start];
        seen[start] = true;
        let mut at = start;
        while let Some(next) = (0..cars.len()).find(|&i| !seen[i] && linked(&cars[at], &cars[i])) {
            seen[next] = true;
            out.push(next);
            at = next;
        }
        out
    };
    let (mut ahead, mut behind) = (Vec::new(), Vec::new());
    let neighbours: Vec<usize> = (0..cars.len())
        .filter(|&i| i != loco && linked(&cars[loco], &cars[i]))
        .collect();
    for next in neighbours {
        if seen[next] {
            continue;
        }
        if (cars[next].position - from).dot(dir) > 0.0 && ahead.is_empty() {
            ahead = walk(next, &mut seen);
        } else if behind.is_empty() {
            behind = walk(next, &mut seen);
        }
    }
    ahead.reverse();
    ahead.push(loco);
    ahead.extend(behind);
    ahead
}

/// La direction dans laquelle le bout `end` du train (0 : la tête, 1 : la queue) roulerait pour
/// s'éloigner du reste.
fn outward(cars: &[Car], train: &[usize], loco: usize, end: usize) -> Vec3 {
    let (tip, next) = if end == 0 {
        (train[0], train.get(1).copied())
    } else {
        (
            train[train.len() - 1],
            train.len().checked_sub(2).map(|i| train[i]),
        )
    };
    let along = cars[loco].motion.as_ref().map_or(Vec3::X, forward);
    match next {
        Some(next) if tip != loco => cars[tip].position - cars[next].position,
        _ if end == 0 => along,
        _ => -along,
    }
}

/// Le chemin du bout du train jusqu'au quai : la distance au milieu du rail à quai, et les rails à
/// parcourir après celui où il est.
fn route_to(
    head: &RailMotion,
    toward: Vec3,
    platforms: &FxHashSet<IVec3>,
    rails: &dyn Fn(IVec3) -> Option<Rail>,
) -> Option<(f32, Vec<PathRail>)> {
    let exit = usize::from(head.tangent().dot(toward) >= 0.0);
    let length = head.shape.length();
    // Ce qu'il reste du rail où l'on est.
    let remaining = if exit == 1 { length - head.s } else { head.s };
    if platforms.contains(&head.pos) {
        let to_middle = remaining - length * 0.5;
        if to_middle >= -0.5 {
            return Some((to_middle.max(0.0), Vec::new()));
        }
    }
    let path = find_rail_path(head.pos, head.shape, exit, rails, &|p| {
        platforms.contains(&p)
    })?;
    let last = path.len() - 1;
    let between: f32 = path[..last].iter().map(|r| r.shape.length()).sum();
    Some((remaining + between + path[last].shape.length() * 0.5, path))
}

/// La distance au bout du rail de tête : là où commence le premier rail du chemin.
fn first_distance(goal: f32, path: &[PathRail]) -> f32 {
    let Some((last, before)) = path.split_last() else {
        return goal;
    };
    goal - last.shape.length() * 0.5 - before.iter().map(|r| r.shape.length()).sum::<f32>()
}

/// Ce qu'il faut réserver sur le chemin, jusqu'à `lookahead` blocs.
fn wanted_ahead(
    trains: &Trains,
    atlas: &RailAtlas,
    head: IVec3,
    goal: f32,
    path: &[PathRail],
    lookahead: f32,
) -> Vec<(f32, Claim, Option<bool>)> {
    let mut out = Vec::new();
    let mut distance = first_distance(goal, path);
    let mut current = trains.cantons.get(&head).copied();
    // Le début du sémaphore qu'on est en train de franchir.
    let mut border: Option<f32> = None;
    for rail in path {
        if distance > lookahead && border.is_none() {
            break;
        }
        if let Some(want) = rail.switch {
            out.push((distance, Claim::Junction(rail.pos), Some(want)));
        }
        if atlas.is_boundary(rail.pos) {
            border.get_or_insert(distance);
        } else if let Some(&canton) = trains.cantons.get(&rail.pos) {
            if let Some(at) = border.take()
                && current != Some(canton)
            {
                out.push((at, Claim::Canton(canton), None));
            }
            current = Some(canton);
        }
        distance += rail.shape.length();
    }
    // Un aiguillage au milieu d'un sémaphore a été noté avant son canton : l'ordre des distances.
    out.sort_by(|a, b| a.0.total_cmp(&b.0));
    out
}

/// Les trains dont un wagon occupe chaque canton.
fn occupied_cantons(
    trains: &Trains,
    cars: &[Car],
    group: &[u32],
    rails: &dyn Fn(IVec3) -> Option<Rail>,
) -> FxHashMap<u32, Vec<u32>> {
    let mut out: FxHashMap<u32, Vec<u32>> = FxHashMap::default();
    for (car, &train) in cars.iter().zip(group) {
        let Some(motion) = &car.motion else { continue };
        let own = trains.cantons.get(&motion.pos).copied();
        // Sur le rail d'un sémaphore : à cheval, il occupe les cantons des deux côtés.
        let around: Vec<u32> = match own {
            Some(canton) => vec![canton],
            None => rail_neighbours(motion.pos, rails)
                .into_iter()
                .filter_map(|p| trains.cantons.get(&p).copied())
                .collect(),
        };
        for canton in around {
            out.entry(canton).or_default().push(train);
        }
    }
    out
}

/// Les trains dont un wagon est sur l'aiguillage en `pos`.
fn on_junction<'a>(
    cars: &'a [Car],
    group: &'a [u32],
    pos: IVec3,
) -> impl Iterator<Item = u32> + 'a {
    let centre = pos.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
    cars.iter()
        .zip(group)
        .filter(move |(car, _)| car.position.distance(centre) < JUNCTION_REACH)
        .map(|(_, &train)| train)
}

/// La condition de départ est-elle remplie ?
fn may_leave(
    world: &World,
    streamer: &ChunkStreamer,
    atlas: &RailAtlas,
    cars: &[Car],
    train: &[usize],
    stop: &Stop,
    waited: f32,
) -> bool {
    if waited < MIN_WAIT {
        return false;
    }
    let cargo = || {
        train
            .iter()
            .filter(|&&i| matches!(cars[i].kind, CartKind::Chest | CartKind::Hopper))
            .filter_map(|&i| world.get::<CartCargo>(cars[i].entity))
    };
    match stop.departure {
        Departure::Wait(seconds) => waited >= f32::from(seconds),
        Departure::Empty => cargo().all(|c| c.0.slots.iter().all(Option::is_none)),
        Departure::Full => {
            let items = world.resource::<CartItems>().items.clone();
            cargo().all(|c| {
                c.0.slots.iter().all(|slot| {
                    slot.as_ref().is_some_and(|s| {
                        items
                            .id(&s.item)
                            .is_none_or(|id| s.count >= items.get(id).max_stack)
                    })
                })
            })
        }
        // Réservées aux grands trains : un train de wagonnets ne s'y attarde pas.
        Departure::Pass | Departure::Aboard | Departure::Nobody => true,
        Departure::Signal => atlas
            .stations()
            .filter(|(_, name)| *name == stop.station)
            .any(|(pos, _)| received_power(streamer, pos) > 0),
    }
}

/// La locomotive a-t-elle encore de quoi brûler ?
fn has_fuel(world: &World, loco: Entity) -> bool {
    world.get::<Cart>(loco).is_some_and(|c| c.burn > 0.0)
        || world
            .get::<CartCargo>(loco)
            .is_some_and(|c| c.0.slots.iter().any(Option::is_some))
}

fn drive(
    world: &mut World,
    trains: &mut Trains,
    atlas: &RailAtlas,
    control: &mut FxHashMap<u32, f32>,
    anchors: &mut Vec<Vec3>,
) {
    let dt = world.resource::<FixedDt>().0;
    let shared = world.streamer();
    let mut streamer = shared.borrow_mut();
    if trains.cantons_revision != Some(atlas.revision()) {
        trains.cantons = atlas.cantons();
        trains.cantons_revision = Some(atlas.revision());
        trains
            .claims
            .retain(|claim, _| matches!(claim, Claim::Junction(_)));
    }

    // ----- 1. Ce que veut chaque train -----
    let cars = {
        let rails = |p: IVec3| lookup(&streamer, atlas, p);
        collect(world, &rails)
    };
    let group = groups(&cars);
    let mut plans: Vec<Plan> = Vec::new();
    let mut flips: Vec<Entity> = Vec::new();
    let mut loaded = 0;
    let numbers: Vec<u32> = trains.list.keys().copied().collect();
    for number in numbers {
        let Some(loco) = cars
            .iter()
            .position(|c| c.id == number && c.kind == CartKind::Locomotive)
        else {
            continue;
        };
        let members = if cars[loco].motion.is_some() {
            chain(&cars, loco)
        } else {
            vec![loco]
        };
        let Some(train) = trains.list.get_mut(&number) else {
            continue;
        };
        let route = train.route();
        if route.stops.is_empty() {
            train.status = Status::NoStops;
            train.waited = None;
            continue;
        }
        if loaded < LOADED_TRAINS {
            loaded += 1;
            anchors.extend(members.iter().map(|&i| cars[i].position));
        }
        let mut hold = |train: &mut Train, status: Status| {
            train.status = status;
            for &i in &members {
                control.insert(cars[i].id, 0.0);
            }
        };
        if members.iter().any(|&i| cars[i].motion.is_none()) {
            hold(train, Status::Derailed);
            continue;
        }
        if members.iter().any(|&i| cars[i].frozen) {
            hold(train, Status::Frozen);
            continue;
        }
        train.stop %= route.stops.len();
        let stop = &route.stops[train.stop];
        if let Some(waited) = train.waited {
            let waited = waited + dt;
            if may_leave(world, &streamer, atlas, &cars, &members, stop, waited) {
                train.waited = None;
                train.stop = (train.stop + 1) % route.stops.len();
                train.retry = 0.0;
                // Le chemin vers l'arrêt suivant se cherche au pas d'après.
                hold(train, Status::Travelling);
            } else {
                train.waited = Some(waited);
                hold(train, Status::Waiting);
            }
            continue;
        }
        let platforms = atlas.platforms(&stop.station);
        if platforms.is_empty() {
            hold(train, Status::NoStation);
            continue;
        }
        if train.retry > 0.0 {
            train.retry -= dt;
            let status = train.status;
            hold(train, status);
            continue;
        }
        let rails = |p: IVec3| lookup(&streamer, atlas, p);
        let plan_from = |end: usize| {
            let tip = if end == 0 {
                members[0]
            } else {
                members[members.len() - 1]
            };
            let toward = outward(&cars, &members, loco, end);
            route_to(cars[tip].motion.as_ref()?, toward, &platforms, &rails)
        };
        let mut members_ordered = members.clone();
        let mut found = plan_from(0);
        let stopped = members
            .iter()
            .all(|&i| cars[i].motion.is_some_and(|m| m.speed.abs() < 0.05));
        if found.is_none() && stopped {
            // La voie ne continue que de l'autre côté : le train repart en marche arrière.
            if let Some(back) = plan_from(1) {
                found = Some(back);
                members_ordered.reverse();
                flips.extend(members.iter().map(|&i| cars[i].entity));
            }
        }
        let Some((goal, path)) = found else {
            train.retry = RETRY;
            hold(train, Status::NoPath);
            continue;
        };
        let head = &cars[members_ordered[0]];
        let Some(motion) = head.motion else { continue };
        let speed = motion.speed.abs();
        let lookahead = speed * speed / (2.0 * BRAKE) + MARGIN;
        train.status = if has_fuel(world, cars[loco].entity) {
            Status::Travelling
        } else {
            Status::NoFuel
        };
        plans.push(Plan {
            loco: number,
            cars: members_ordered,
            goal,
            wanted: wanted_ahead(trains, atlas, motion.pos, goal, &path, lookahead),
        });
    }

    // ----- 2. Les réservations -----
    let occupied = {
        let rails = |p: IVec3| lookup(&streamer, atlas, p);
        occupied_cantons(trains, &cars, &group, &rails)
    };
    let mut claims: FxHashMap<Claim, u32> = FxHashMap::default();
    // D'abord ce que chacun tenait déjà et veut toujours.
    for plan in &plans {
        for (_, claim, _) in &plan.wanted {
            if trains.claims.get(claim) == Some(&plan.loco) {
                claims.insert(*claim, plan.loco);
            }
        }
    }
    for plan in &plans {
        let own = group[plan.cars[0]];
        let mut stop_at: Option<f32> = None;
        for &(distance, claim, switch) in &plan.wanted {
            let taken = claims.get(&claim).is_some_and(|&t| t != plan.loco)
                || match claim {
                    Claim::Canton(c) => occupied
                        .get(&c)
                        .is_some_and(|list| list.iter().any(|&t| t != own)),
                    Claim::Junction(pos) => on_junction(&cars, &group, pos).any(|t| t != own),
                };
            if taken {
                stop_at = Some(distance);
                break;
            }
            if let (Claim::Junction(pos), Some(want)) = (claim, switch) {
                // On ne bascule jamais un aiguillage sous un wagon.
                let loaded =
                    streamer.is_generated(engine_voxel::World::chunk_containing(pos.as_vec3()));
                if loaded && forced_switch(&*streamer, pos) != Some(want) {
                    let shape_changes =
                        rail_at(&*streamer, pos).is_some_and(|r| r.shape.is_curve() != want);
                    if shape_changes && on_junction(&cars, &group, pos).next().is_some() {
                        stop_at = Some(distance);
                        break;
                    }
                    if set_switch(&mut *streamer, pos, Some(want)) {
                        trains.forced.insert(pos);
                    }
                }
            }
            claims.insert(claim, plan.loco);
        }
        let blocked = stop_at.map(|at| (at - STOP_SHORT).max(0.0));
        let limit_distance = blocked.map_or(plan.goal, |b| b.min(plan.goal));
        let limit = if limit_distance <= ARRIVED {
            0.0
        } else {
            (2.0 * BRAKE * limit_distance).sqrt().max(CREEP)
        };
        for &i in &plan.cars {
            control.insert(cars[i].id, limit);
        }
        if let Some(train) = trains.list.get_mut(&plan.loco) {
            if blocked.is_some_and(|b| b < plan.goal && b <= ARRIVED) {
                train.status = Status::Blocked;
            } else if plan.goal <= ARRIVED {
                train.waited = Some(0.0);
                train.status = Status::Waiting;
            }
        }
    }
    trains.claims = claims;

    // ----- 3. Rendre les aiguillages passés à leur signal -----
    let done: Vec<IVec3> = trains
        .forced
        .iter()
        .copied()
        .filter(|&pos| {
            !trains.claims.contains_key(&Claim::Junction(pos))
                && on_junction(&cars, &group, pos).next().is_none()
                && streamer.is_generated(engine_voxel::World::chunk_containing(pos.as_vec3()))
        })
        .collect();
    for pos in done {
        set_switch(&mut *streamer, pos, None);
        trains.forced.remove(&pos);
    }

    // ----- 4. Les demi-tours -----
    for entity in flips {
        if let Some(mut cart) = world.get_mut::<Cart>(entity)
            && let Ride::Rail(motion) = &mut cart.ride
        {
            motion.heading = -motion.heading;
            motion.speed = 0.0;
        }
    }
}
