//! Une **voiture** de grand train : une structure mobile posée sur un ou deux bogies. Les bogies
//! suivent la voie, et la place de la structure s'en déduit : à mi-chemin entre eux, tournée et
//! penchée comme la droite qui les joint.
//!
//! Un bogie est un bloc posé juste au-dessus d'un tronçon. La voiture s'assemble sur place
//! ([`assemble_car`]), sans bouger d'un cheveu, et se repose en blocs là où ses bogies sont de
//! nouveau au milieu de tronçons ([`TrainCar::dock`]). Elle roule seule ou attelée à d'autres
//! ([`train`]).

use std::f32::consts::{PI, TAU};

use glam::{IVec3, Vec2, Vec3};
use serde::{Deserialize, Serialize};

pub mod derail;
#[cfg(test)]
mod tests;
pub mod train;
pub mod turntable;

use super::route::{Run, Sections, Steering, section_at};
use super::{Heading, TRACK};
use crate::RAIL_TOP;
use crate::block::BlockId;
use crate::grid::GridId;
use crate::motion::piston::block_facing;
use crate::motion::subgrid::{AssemblyError, SubGrid, SubGrids, connected_structure, extract};
use crate::registry::BlockRegistry;
use crate::streaming::ChunkStreamer;

/// Un bogie : ce sur quoi une voiture roule.
pub const BOGIE: &str = "core:bogie";
/// Le poste de montage : il assemble et démonte les voitures.
pub const RAILYARD: &str = "core:railyard";
/// Le poste de conduite d'une voiture.
pub const TRAIN_CONTROLS: &str = "core:train_controls";
/// Le bras de chargement : il remplit les coffres d'une voiture arrêtée près de lui.
pub const TRAIN_LOADER: &str = "core:train_loader";
/// Le bras de déchargement : il les vide.
pub const TRAIN_UNLOADER: &str = "core:train_unloader";
/// Le sifflet d'une voiture.
pub const TRAIN_WHISTLE: &str = "core:train_whistle";
/// La cheminée : elle fume quand sa voiture roule.
pub const TRAIN_CHIMNEY: &str = "core:train_chimney";
/// La porte coulissante, fermée ou ouverte.
pub const SLIDING_DOOR: &str = "core:sliding_door";

/// Le plus long trajet entre les deux bogies d'une voiture, le long de la voie.
const MAX_SPAN: f32 = 80.0;
/// Ce que la route garde au-delà des bogies.
const MARGIN: f32 = 1.0;
/// De combien le bogie de tête peut être déplacé pour se garer au milieu d'un tronçon.
const DOCK_REACH: f32 = 0.75;
/// Le rayon d'une roue : ce qu'elle tourne par bloc parcouru.
pub const WHEEL_RADIUS: f32 = 0.28;
/// L'encombrement d'un bogie sous son bloc : jusqu'au bas des roues, et de part et d'autre de
/// son milieu.
pub(crate) const TRUCK_DEPTH: f32 = 1.0 - RAIL_TOP;
pub(crate) const TRUCK_HALF_LENGTH: f32 = 1.05;
pub(crate) const TRUCK_HALF_WIDTH: f32 = 1.0;

/// La place d'une voiture sur sa route.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TrainCar {
    /// Les morceaux de voie, de l'arrière vers l'avant.
    runs: Vec<Run>,
    /// Les distances des bogies depuis le début du premier morceau.
    rear: f32,
    front: f32,
    /// La distance à vol d'oiseau entre les bogies (0 : un seul bogie).
    span: f32,
    /// La vitesse, en blocs par seconde, positive vers l'avant.
    pub speed: f32,
}

/// Où une voiture doit être dessinée, d'après ses bogies.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CarPlace {
    pub position: Vec3,
    pub yaw: f32,
    /// Positif : l'avant monte.
    pub pitch: f32,
    /// De combien chaque bogie (avant, arrière) est tourné par rapport à la caisse.
    pub swivel: [f32; 2],
}

/// Un angle ramené entre -π et π.
fn wrap(angle: f32) -> f32 {
    (angle + PI).rem_euclid(TAU) - PI
}

/// L'angle à plat d'une direction, de +X vers +Z.
fn heading(v: Vec3) -> f32 {
    v.z.atan2(v.x)
}

impl TrainCar {
    /// Un seul bogie, au milieu du tronçon `cell`, tourné vers `toward`.
    fn single(cell: IVec3, axis: u8, toward: Heading) -> Self {
        let run = Run::segment(cell, axis, toward);
        let middle = run.length() / 2.0;
        Self {
            runs: vec![run],
            rear: middle,
            front: middle,
            span: 0.0,
            speed: 0.0,
        }
    }

    /// Deux bogies au milieu des tronçons `rear` et `front`, reliés par la voie.
    fn between(rear: IVec3, front: IVec3, sections: Sections) -> Option<Self> {
        let start = sections(rear)?;
        let ahead = Heading::new(start.axis);
        [ahead, ahead.back()].into_iter().find_map(|toward| {
            let first = Run::segment(rear, start.axis, toward);
            let mut runs = vec![first];
            let mut total = first.length();
            while total <= MAX_SPAN {
                let run = runs.last()?.next(sections, 0.0)?;
                runs.push(run);
                total += run.length();
                if run.link.is_none() && run.cell == front {
                    let mut car = Self {
                        runs,
                        rear: first.length() / 2.0,
                        front: total - run.length() / 2.0,
                        span: 0.0,
                        speed: 0.0,
                    };
                    car.span = car.point(car.front).0.distance(car.point(car.rear).0);
                    return Some(car);
                }
            }
            None
        })
    }

    fn total(&self) -> f32 {
        self.runs.iter().map(Run::length).sum()
    }

    /// Le point et le sens à `d` blocs du début de la route.
    fn point(&self, d: f32) -> (Vec3, Vec3) {
        let mut left = d.max(0.0);
        for (index, run) in self.runs.iter().enumerate() {
            let length = run.length();
            if left <= length || index + 1 == self.runs.len() {
                return run.point(left.min(length));
            }
            left -= length;
        }
        (Vec3::ZERO, Vec3::X)
    }

    /// Le morceau qui porte le point à `d` blocs, et la distance de son début. Entre deux
    /// morceaux, `later` prend le second.
    fn run_at(&self, d: f32, later: bool) -> (usize, f32) {
        let mut start = 0.0;
        for (index, run) in self.runs.iter().enumerate() {
            let end = start + run.length();
            let inside = if later {
                d < end - 1e-4
            } else {
                d <= end + 1e-4
            };
            if inside || index + 1 == self.runs.len() {
                return (index, start);
            }
            start = end;
        }
        (0, 0.0)
    }

    /// Ajoute un morceau devant. `false` : la voie s'arrête là.
    fn extend_front(&mut self, sections: Sections, steering: Steering) -> bool {
        let Some(run) = self
            .runs
            .last()
            .and_then(|run| steering.after(run, sections))
        else {
            return false;
        };
        self.runs.push(run);
        true
    }

    /// Ajoute un morceau derrière. `false` : la voie s'arrête là.
    fn extend_back(&mut self, sections: Sections, steering: Steering) -> bool {
        // En reculant, le sens de la marche est l'inverse de celui de la route.
        let Some(run) = self
            .runs
            .first()
            .and_then(|run| steering.after(&run.reversed(), sections))
            .map(Run::reversed)
        else {
            return false;
        };
        let length = run.length();
        self.runs.insert(0, run);
        self.rear += length;
        self.front += length;
        true
    }

    /// Avance (ou recule, `distance` négative) le long de la voie. Renvoie le chemin fait : moins
    /// que demandé au bout de la voie, où le bogie de tête s'arrête au milieu du dernier tronçon.
    pub fn travel(&mut self, distance: f32, sections: Sections) -> f32 {
        self.steer(distance, sections, Steering::Turn(0.0), [0.0; 2])
    }

    /// [`TrainCar::travel`] en choisissant le chemin aux aiguillages (`steering`) et en gardant
    /// `keep` blocs de route derrière et devant les bogies, pour les voitures attelées.
    fn steer(
        &mut self,
        distance: f32,
        sections: Sections,
        steering: Steering,
        keep: [f32; 2],
    ) -> f32 {
        let wanted = distance.abs();
        if wanted <= 0.0 {
            return 0.0;
        }
        let ahead = distance > 0.0;
        let moved = if ahead {
            let stop = |car: &Self| car.runs.last().map_or(0.0, |r| r.length() / 2.0);
            while self.front + wanted + stop(self) > self.total()
                && self.extend_front(sections, steering)
            {}
            let moved = wanted.min(self.total() - stop(self) - self.front).max(0.0);
            self.front += moved;
            self.rear += moved;
            moved
        } else {
            let stop = |car: &Self| car.runs.first().map_or(0.0, |r| r.length() / 2.0);
            while self.rear - wanted - stop(self) < 0.0 && self.extend_back(sections, steering) {}
            let moved = wanted.min(self.rear - stop(self)).max(0.0);
            self.front -= moved;
            self.rear -= moved;
            moved
        };
        self.follow(ahead, sections);
        self.trim(keep);
        moved.copysign(distance)
    }

    /// Replace le bogie qui suit à sa distance de celui qui mène.
    fn follow(&mut self, ahead: bool, sections: Sections) {
        if self.span <= 0.0 {
            if ahead {
                self.rear = self.front;
            } else {
                self.front = self.rear;
            }
            return;
        }
        let straight = Steering::Turn(0.0);
        for _ in 0..8 {
            let error = self.point(self.front).0.distance(self.point(self.rear).0) - self.span;
            if error.abs() < 1e-4 {
                break;
            }
            if ahead {
                while self.rear + error < 0.0 && self.extend_back(sections, straight) {}
                self.rear = (self.rear + error).clamp(0.0, self.front);
            } else {
                while self.front - error > self.total() && self.extend_front(sections, straight) {}
                self.front = (self.front - error).min(self.total()).max(self.rear);
            }
        }
    }

    /// Oublie les morceaux loin derrière et loin devant les bogies.
    fn trim(&mut self, keep: [f32; 2]) {
        while self.runs.len() > 1 {
            let length = self.runs[0].length();
            if self.rear <= length + MARGIN + keep[0] {
                break;
            }
            self.runs.remove(0);
            self.rear -= length;
            self.front -= length;
        }
        while self.runs.len() > 1 {
            let last = self.runs.last().map_or(0.0, Run::length);
            if self.front >= self.total() - last - MARGIN - keep[1] {
                break;
            }
            self.runs.pop();
        }
    }

    /// Le morceau qui porte le bogie de tête quand elle roule vers son avant (`ahead`) ou vers
    /// son arrière, lu dans ce sens, et ce qui en est déjà parcouru.
    pub fn head(&self, ahead: bool) -> Option<(Run, f32)> {
        let d = if ahead { self.front } else { self.rear };
        let (index, start) = self.run_at(d, !ahead);
        let run = *self.runs.get(index)?;
        let done = (d - start).clamp(0.0, run.length());
        Some(if ahead {
            (run, done)
        } else {
            (run.reversed(), run.length() - done)
        })
    }

    /// Oublie la route au-delà du bogie de tête (vers l'avant ou vers l'arrière) : un nouveau
    /// chemin sera choisi à partir de lui.
    pub fn cut_ahead(&mut self, ahead: bool) {
        let d = if ahead { self.front } else { self.rear };
        let (index, start) = self.run_at(d, !ahead);
        if ahead {
            self.runs.truncate(index + 1);
        } else {
            self.runs.drain(..index);
            self.rear -= start;
            self.front -= start;
        }
    }

    /// Les morceaux que la voiture couvre, depuis `behind` blocs derrière son bogie arrière
    /// jusqu'à `ahead` blocs devant son bogie avant.
    pub fn covered(&self, behind: f32, ahead: f32) -> impl Iterator<Item = &Run> {
        let (from, to) = (self.rear - behind - 0.01, self.front + ahead + 0.01);
        self.runs
            .iter()
            .scan(0.0, |start, run| {
                let here = *start;
                *start += run.length();
                Some((here, *start, run))
            })
            .filter(move |&(start, end, _)| end > from && start < to)
            .map(|(_, _, run)| run)
    }

    /// La place de la voiture dont l'avant, en coordonnées locales, est la direction `nose`.
    pub fn place(&self, nose: Vec3) -> CarPlace {
        let (front, front_along) = self.point(self.front);
        let (rear, rear_along) = self.point(self.rear);
        let along = if self.span > 0.0 {
            front - rear
        } else {
            front_along
        };
        let body = heading(along);
        CarPlace {
            position: (front + rear) / 2.0 + Vec3::Y,
            yaw: wrap(body - heading(nose)),
            pitch: along.y.atan2(Vec2::new(along.x, along.z).length()),
            swivel: [front_along, rear_along].map(|v| wrap(heading(v) - body)),
        }
    }

    /// Gare la voiture : amène le bogie de tête au milieu du tronçon le plus proche. Renvoie les
    /// tronçons sous les bogies (avant, arrière) si les deux y sont ; sinon rien ne bouge.
    pub fn dock(&mut self, sections: Sections) -> Option<[IVec3; 2]> {
        let mut car = self.clone();
        while car.front + 1.0 > car.total() && car.extend_front(sections, Steering::Turn(0.0)) {}
        let mut offset = 0.0;
        let mut best: Option<f32> = None;
        for run in &car.runs {
            let length = run.length();
            let delta = offset + length / 2.0 - car.front;
            if run.link.is_none()
                && delta.abs() <= DOCK_REACH
                && best.is_none_or(|b| delta.abs() < b.abs())
            {
                best = Some(delta);
            }
            offset += length;
        }
        let delta = best?;
        car.travel(delta, sections);
        let under = |d: f32| {
            let mut offset = 0.0;
            car.runs.iter().find_map(|run| {
                let length = run.length();
                let centered = run.link.is_none() && (offset + length / 2.0 - d).abs() < 0.05;
                offset += length;
                (centered && sections(run.cell).is_some()).then_some(run.cell)
            })
        };
        let cells = [under(car.front)?, under(car.rear)?];
        car.speed = 0.0;
        *self = car;
        Some(cells)
    }
}

/// Pourquoi une voiture ne s'assemble pas.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TrainError {
    NoBogie,
    TooManyBogies,
    /// Ce bogie n'a pas de voie sous lui.
    OffTrack(IVec3),
    Unlevel,
    NotLinked,
    Structure(AssemblyError),
}

impl std::fmt::Display for TrainError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NoBogie => write!(f, "aucun bogie dans cette construction"),
            Self::TooManyBogies => write!(f, "une voiture a un ou deux bogies, pas plus"),
            Self::OffTrack(p) => write!(f, "le bogie en {p} n'a pas de voie sous lui"),
            Self::Unlevel => write!(f, "les deux bogies doivent être à la même hauteur"),
            Self::NotLinked => write!(f, "la voie ne relie pas les deux bogies"),
            Self::Structure(e) => write!(f, "{e}"),
        }
    }
}

impl std::error::Error for TrainError {}

fn behaves(registry: &BlockRegistry, block: BlockId, wanted: &str) -> bool {
    registry.def(block).behavior.as_deref() == Some(wanted)
}

/// Détache du monde la voiture bâtie autour du bogie en `seed`. La construction s'arrête au
/// terrain (`is_terrain`), à la voie et au poste de montage.
pub fn assemble_car(
    streamer: &mut ChunkStreamer,
    grids: &mut SubGrids,
    seed: IVec3,
    is_terrain: &dyn Fn(BlockId) -> bool,
) -> Result<GridId, TrainError> {
    let registry = streamer.world().registry().clone();
    let outside = |block: BlockId| {
        is_terrain(block) || behaves(&registry, block, TRACK) || behaves(&registry, block, RAILYARD)
    };
    let cells = connected_structure(streamer, seed, &outside).map_err(TrainError::Structure)?;
    let find = |streamer: &ChunkStreamer, wanted: &str| -> Vec<IVec3> {
        let mut found: Vec<IVec3> = cells
            .iter()
            .copied()
            .filter(|&p| behaves(&registry, streamer.world().block(p), wanted))
            .collect();
        found.sort_by_key(IVec3::to_array);
        found
    };
    let bogies = find(streamer, BOGIE);
    // Le sens du conducteur : dos à la face du poste, qui regarde celui qui l'a posé.
    let forward = find(streamer, TRAIN_CONTROLS)
        .first()
        .and_then(|&p| block_facing(registry.def(streamer.world().block(p))))
        .map(|facing| -facing.as_vec3());
    let sections = |cell| section_at(streamer, cell);
    for &bogie in &bogies {
        if sections(bogie - IVec3::Y).is_none() {
            return Err(TrainError::OffTrack(bogie));
        }
    }
    let (car, nose) = match *bogies.as_slice() {
        [] => return Err(TrainError::NoBogie),
        [only] => {
            let below = only - IVec3::Y;
            let axis = sections(below).ok_or(TrainError::OffTrack(only))?.axis;
            let ahead = Heading::new(axis);
            let against = forward.is_some_and(|f| ahead.step().as_vec3().dot(f) < 0.0);
            let toward = if against { ahead.back() } else { ahead };
            let unit = toward.unit();
            (
                TrainCar::single(below, axis, toward),
                Vec3::new(unit.x, 0.0, unit.y),
            )
        }
        [mut front, mut rear] => {
            if front.y != rear.y {
                return Err(TrainError::Unlevel);
            }
            if forward.is_some_and(|f| (front - rear).as_vec3().dot(f) < 0.0) {
                std::mem::swap(&mut front, &mut rear);
            }
            let car = TrainCar::between(rear - IVec3::Y, front - IVec3::Y, &sections)
                .ok_or(TrainError::NotLinked)?;
            (car, (front - rear).as_vec3().normalize())
        }
        _ => return Err(TrainError::TooManyBogies),
    };
    let min = cells.iter().fold(cells[0], |m, c| m.min(*c));
    let id = extract(streamer, grids, seed, &outside).map_err(TrainError::Structure)?;
    let mut grid = grids.get(id).expect("grille créée").borrow_mut();
    let anchor = |cell: IVec3| (cell - min).as_vec3() + Vec3::new(0.5, 0.0, 0.5);
    grid.pivot = bogies.iter().map(|&b| anchor(b)).sum::<Vec3>() / bogies.len().max(1) as f32;
    grid.nose = nose;
    let place = car.place(nose);
    apply(&mut grid, &place);
    grid.rail = Some(Box::new(car));
    drop(grid);
    Ok(id)
}

fn apply(grid: &mut SubGrid, place: &CarPlace) {
    grid.position = place.position;
    grid.yaw = place.yaw;
    grid.pitch = place.pitch;
    grid.swivel = place.swivel;
}

/// Gare la voiture `grid` (voir [`TrainCar::dock`]) et l'aligne sur la grille du monde, prête à
/// être reposée. `false` : elle n'est pas au bon endroit, rien ne change.
pub fn dock_car(grid: &mut SubGrid, sections: Sections) -> bool {
    let Some(mut car) = grid.rail.take() else {
        return false;
    };
    let mut docked = (*car).clone();
    let ready = docked.dock(sections).is_some() && {
        let place = docked.place(grid.nose);
        let quarter = std::f32::consts::FRAC_PI_2;
        let off = place.yaw - (place.yaw / quarter).round() * quarter;
        // De niveau, et tournée d'un nombre entier de quarts de tour.
        let square = off.abs() < 0.02 && place.pitch.abs() < 0.02;
        if square {
            apply(grid, &place);
            grid.yaw = (place.yaw / quarter).round() * quarter;
            grid.pitch = 0.0;
            *car = docked;
        }
        square
    };
    grid.velocity = Vec3::ZERO;
    grid.yaw_rate = 0.0;
    grid.rail = Some(car);
    ready
}
