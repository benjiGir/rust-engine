//! Les **trains** : des voitures attelées qui roulent d'un seul tenant. La première dans le sens
//! de la marche choisit sa route aux aiguillages ; chacune des suivantes reprend la route de celle
//! qui la précède et se tient à la distance de son attelage. Une voiture seule est un train d'une
//! voiture. Qui est attelé à qui est noté à part (`track/consist.rs`).

use std::f32::consts::TAU;

use glam::Vec3;

#[cfg(test)]
mod tests;

use super::{TrainCar, WHEEL_RADIUS, apply, wrap};
use crate::motion::subgrid::SubGrid;
use crate::motion::track::route::{Run, Sections, Steering};

/// La plus grande distance à vol d'oiseau entre les deux bogies que relie un attelage.
pub const MAX_COUPLING: f32 = 12.0;
/// Ce qu'une voiture garde de route en plus de l'attelage, du côté attelé.
const SPARE: f32 = 6.0;
/// Le jeu d'un attelage, en blocs de part et d'autre de sa longueur : au démarrage et au
/// renversement de marche, chaque voiture attend que le sien soit tendu (ou comprimé).
pub const COUPLING_PLAY: f32 = 0.12;

/// Une voiture à sa place dans un train, de la tête vers la queue.
pub struct Member<'a> {
    pub grid: &'a mut SubGrid,
    /// Son avant regarde vers la queue du train.
    pub flipped: bool,
}

impl Member<'_> {
    fn sense(&self) -> f32 {
        if self.flipped { -1.0 } else { 1.0 }
    }
}

/// Ce qu'a donné un pas d'un train.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct TrainStep {
    /// De combien chaque voiture a tourné (ses passagers avec elle).
    pub turned: Vec<f32>,
    /// Il s'est arrêté : bout de la voie, ou obstacle.
    pub stopped: bool,
    /// Ce qu'il a heurté : la voiture qui a touché (sa place dans le train), et le point.
    pub hit: Option<(usize, Vec3)>,
    /// Les attelages qui viennent de finir leur jeu (la place de la voiture qui suit).
    pub clanks: Vec<usize>,
}

/// La place d'une voiture avant le pas, et ce qu'elle occupait.
struct Before {
    pose: (Vec3, f32, f32, [f32; 2]),
    /// Le centre de chaque bloc plein : dans la structure, et dans le monde.
    cells: Vec<(Vec3, Vec3)>,
}

impl Before {
    fn of(grid: &SubGrid, moving: bool) -> Self {
        let cells = grid
            .cells()
            .filter(|&c| moving && grid.world().is_solid(c))
            .map(|c| {
                let local = c.as_vec3() + Vec3::splat(0.5);
                (local, grid.to_world(local))
            })
            .collect();
        Self {
            pose: (grid.position, grid.yaw, grid.pitch, grid.swivel),
            cells,
        }
    }

    /// Le point où une case de la voiture entre dans du plein où elle n'était pas.
    fn runs_into(&self, grid: &SubGrid, solid: &dyn Fn(Vec3) -> bool) -> Option<Vec3> {
        self.cells.iter().find_map(|&(local, before)| {
            let now = grid.to_world(local);
            (solid(now) && !solid(before)).then_some(now)
        })
    }

    fn restore(&self, grid: &mut SubGrid) {
        (grid.position, grid.yaw, grid.pitch, grid.swivel) = self.pose;
    }
}

/// La route à garder derrière et devant chaque voiture, pour que sa voisine la suive.
fn margins(train: &[Member], reaches: &[f32], index: usize) -> [f32; 2] {
    let mut keep = [0.0; 2];
    let flipped = train[index].flipped;
    let mut need = |toward_head: bool, reach: f32| {
        // `keep[1]` : devant la voiture.
        keep[usize::from(toward_head != flipped)] = reach * 1.25 + SPARE;
    };
    if index > 0 {
        need(true, reaches[index - 1]);
    }
    if index + 1 < train.len() {
        need(false, reaches[index]);
    }
    keep
}

/// Fait rouler le train à `speed` (blocs par seconde, positive vers la tête) pendant `dt`.
/// `reaches[i]` : la longueur de l'attelage entre les voitures `i` et `i + 1` ; `play[i]` : ce
/// qu'il s'en écarte en ce moment (voir [`COUPLING_PLAY`] ; une liste vide : aucun jeu).
/// `steering` choisit
/// le chemin de la voiture de tête aux aiguillages. `solid` dit si un
/// point du monde est occupé par autre chose que ce train.
#[allow(clippy::too_many_arguments)]
pub fn drive_train(
    train: &mut [Member],
    reaches: &[f32],
    play: &mut [f32],
    speed: f32,
    steering: Steering,
    sections: Sections,
    solid: &dyn Fn(Vec3) -> bool,
    dt: f32,
) -> TrainStep {
    let count = train.len();
    let Some(mut cars) = train
        .iter()
        .map(|m| m.grid.rail.as_deref().cloned())
        .collect::<Option<Vec<TrainCar>>>()
    else {
        return TrainStep::default();
    };
    if count == 0 || reaches.len() + 1 < count {
        return TrainStep::default();
    }
    let before: Vec<Before> = train
        .iter()
        .map(|m| Before::of(m.grid, speed != 0.0))
        .collect();
    let mut stopped = false;
    let mut hit = None;
    let mut clanks = Vec::new();
    let mut rolled = vec![0.0; count];
    if speed != 0.0 {
        let mut slack = play.to_vec();
        // Ce qu'a fait la voiture de devant.
        let mut led;
        let order: Vec<usize> = if speed > 0.0 {
            (0..count).collect()
        } else {
            (0..count).rev().collect()
        };
        let wanted = speed.abs() * dt;
        let mut done = wanted;
        led = wanted;
        for (rank, &index) in order.iter().enumerate() {
            let sign = speed.signum() * train[index].sense();
            let keep = margins(train, reaches, index);
            if rank == 0 {
                let moved = cars[index].steer(sign * wanted, sections, steering, keep);
                done = moved.abs();
                led = done;
            } else {
                let ahead = order[rank - 1];
                let leader = cars[ahead].clone();
                let same = train[index].flipped == train[ahead].flipped;
                let coupling = index.min(ahead);
                // Le jeu de l'attelage : tendu quand le train avance, comprimé quand il recule.
                let target = COUPLING_PLAY.copysign(speed);
                let mut follow = led;
                let mut offset = 0.0;
                if let Some(slack) = slack.get_mut(coupling) {
                    let left = target - *slack;
                    let taken = left.clamp(-led, led);
                    *slack += taken;
                    follow = (led - taken).max(0.0);
                    if left.abs() > 1e-4 && (target - *slack).abs() <= 1e-4 {
                        clanks.push(index);
                    }
                    offset = *slack;
                }
                let hitch = Hitch {
                    leader: &leader,
                    same,
                    reach: reaches[coupling] + offset,
                };
                cars[index].follow_car(&hitch, sign, follow, sections, keep);
                led = follow;
            }
            rolled[index] = sign * led;
        }
        for (member, car) in train.iter_mut().zip(&cars) {
            let place = car.place(member.grid.nose);
            apply(member.grid, &place);
        }
        hit = train
            .iter()
            .zip(&before)
            .enumerate()
            .find_map(|(i, (member, before))| Some((i, before.runs_into(member.grid, solid)?)));
        if hit.is_some() {
            stopped = true;
            clanks.clear();
            for (member, before) in train.iter_mut().zip(&before) {
                before.restore(member.grid);
            }
        } else {
            stopped = done < wanted - 1e-6;
            play.copy_from_slice(&slack);
            for (member, (car, rolled)) in train.iter_mut().zip(cars.into_iter().zip(rolled)) {
                member.grid.roll = (member.grid.roll + rolled / WHEEL_RADIUS).rem_euclid(TAU);
                member.grid.rail = Some(Box::new(car));
            }
        }
    }
    let dt = dt.max(1e-6);
    let turned = train
        .iter_mut()
        .zip(&before)
        .map(|(member, before)| {
            let sense = member.sense();
            let grid = &mut *member.grid;
            if let Some(car) = grid.rail.as_mut() {
                car.speed = if stopped { 0.0 } else { speed * sense };
            }
            let turned = wrap(grid.yaw - before.pose.1);
            grid.velocity = (grid.position - before.pose.0) / dt;
            grid.yaw_rate = turned / dt;
            turned
        })
        .collect();
    TrainStep {
        turned,
        stopped,
        hit,
        clanks,
    }
}

/// L'attelage vu par la voiture qui suit.
struct Hitch<'a> {
    leader: &'a TrainCar,
    /// Les deux voitures sont tournées du même côté.
    same: bool,
    reach: f32,
}

/// Une route lue dans l'autre sens.
fn backwards(runs: &[Run]) -> Vec<Run> {
    runs.iter().rev().map(|run| run.reversed()).collect()
}

impl TrainCar {
    /// La distance du bogie de ce bout depuis le début de la route.
    fn bogie(&self, front: bool) -> f32 {
        if front { self.front } else { self.rear }
    }

    /// Remplace la route au-delà du bogie du bout `front` par celle de `trail`, écrite dans le
    /// même sens, quand `trail` passe par le morceau de ce bogie.
    fn splice(&mut self, trail: &[Run], front: bool) {
        let (here, start) = self.run_at(self.bogie(front), !front);
        let Some(found) = trail.iter().position(|r| r.same_way(&self.runs[here])) else {
            return;
        };
        if front {
            self.runs.truncate(here + 1);
            self.runs.extend_from_slice(&trail[found + 1..]);
        } else {
            let before: f32 = trail[..found].iter().map(Run::length).sum();
            let mut runs = trail[..found].to_vec();
            runs.extend_from_slice(&self.runs[here..]);
            self.runs = runs;
            self.rear += before - start;
            self.front += before - start;
        }
    }

    /// Suit la voiture de devant, qui vient d'avancer de `done` blocs. `sign` : cette voiture-ci
    /// roule vers son avant (`1`) ou vers son arrière (`-1`).
    fn follow_car(
        &mut self,
        hitch: &Hitch,
        sign: f32,
        done: f32,
        sections: Sections,
        keep: [f32; 2],
    ) {
        let ahead = sign > 0.0;
        let leader = hitch.leader;
        let trail = if hitch.same {
            leader.runs.clone()
        } else {
            backwards(&leader.runs)
        };
        self.splice(&trail, ahead);
        // Le bogie de la voiture de devant qui regarde celle-ci.
        let facing = ahead != hitch.same;
        let anchor = leader.point(leader.bogie(facing)).0;
        let straight = Steering::Turn(0.0);
        self.steer(sign * done, sections, straight, keep);
        for _ in 0..8 {
            let error = anchor.distance(self.point(self.bogie(ahead)).0) - hitch.reach;
            let correction = if ahead { error } else { -error };
            if error.abs() < 1e-3 || self.steer(correction, sections, straight, keep) == 0.0 {
                break;
            }
        }
    }
}

/// Un attelage possible entre deux voitures.
struct Found {
    /// La voie de l'une à l'autre, du bogie de `a` à celui de `b`.
    path: Vec<Run>,
    /// Le bout de `b` atteint.
    b_front: bool,
    /// La longueur de la voie entre les deux bogies.
    along: f32,
    /// La distance à vol d'oiseau.
    reach: f32,
}

/// La voie la plus courte qui part du bout `a_front` de `a`, en s'éloignant d'elle, jusqu'au
/// premier bogie de `b`.
fn search(a: &TrainCar, a_front: bool, b: &TrainCar, sections: Sections) -> Option<Found> {
    let limit = MAX_COUPLING * 1.25 + 2.0;
    let from = a.bogie(a_front);
    let (here, start) = a.run_at(from, !a_front);
    let run = a.runs[here];
    let (first, offset) = if a_front {
        (run, from - start)
    } else {
        (run.reversed(), run.length() - (from - start))
    };
    let targets = [true, false].map(|front| {
        let d = b.bogie(front);
        let (index, start) = b.run_at(d, !front);
        (b.runs[index], d - start, b.point(d).0)
    });
    let anchor = a.point(from).0;
    let mut best: Option<Found> = None;
    let mut open = vec![(vec![first], 0.0_f32)];
    while let Some((path, travelled)) = open.pop() {
        let Some(&last) = path.last() else { continue };
        let length = last.length();
        for &(target, at, point) in &targets {
            if !last.same_track(&target) {
                continue;
            }
            let same = last.same_way(&target);
            let s = if same { at } else { length - at };
            let along = travelled + s - offset;
            let reach = anchor.distance(point);
            if along > 0.1
                && along <= limit
                && reach <= MAX_COUPLING
                && best.as_ref().is_none_or(|f| along < f.along)
            {
                best = Some(Found {
                    path: path.clone(),
                    b_front: !same,
                    along,
                    reach,
                });
            }
        }
        let next = travelled + length;
        if next - offset < limit {
            for way in last.onward(sections) {
                let mut longer = path.clone();
                longer.push(way.run);
                open.push((longer, next));
            }
        }
    }
    best
}

/// La longueur de voie entre le bout `a_front` de la voiture `a` et la voiture `b`, si un attelage
/// peut les relier.
pub fn coupling_gap(a: &SubGrid, a_front: bool, b: &SubGrid, sections: Sections) -> Option<f32> {
    Some(search(a.rail.as_deref()?, a_front, b.rail.as_deref()?, sections)?.along)
}

/// Attelle le bout `a_front` de la voiture `a` à la voiture `b`, sans les bouger. Renvoie le bout
/// de `b` attelé et la longueur de l'attelage.
pub fn couple_cars(
    a: &mut SubGrid,
    a_front: bool,
    b: &mut SubGrid,
    sections: Sections,
) -> Option<(bool, f32)> {
    let found = search(a.rail.as_deref()?, a_front, b.rail.as_deref()?, sections)?;
    let (first, second) = (a.rail.as_mut()?, b.rail.as_mut()?);
    // Chacune note la voie qui mène à l'autre : elle la suivra, quel que soit le sens.
    let trail = if a_front {
        found.path.clone()
    } else {
        backwards(&found.path)
    };
    first.splice(&trail, a_front);
    // Vue de `b`, la même voie arrive par son avant quand elle se lit à rebours.
    let trail = if found.b_front {
        backwards(&found.path)
    } else {
        found.path
    };
    second.splice(&trail, found.b_front);
    first.speed = 0.0;
    second.speed = 0.0;
    Some((found.b_front, found.reach))
}
