//! Le **bras articulé** : réglé à la clé, il prend des objets dans des blocs et les porte dans
//! d'autres, au rythme de l'arbre qui l'entraîne. Le jeu suit les règles des tubes
//! (`move_items`) : un bras ne vide que les sorties d'une machine et n'en remplit que les entrées.

use std::collections::HashMap;

use mod_sdk::{Block, Pos};

/// La portée du bras, en blocs, dans chaque direction.
pub const REACH: i32 = 4;
/// Au plus ce nombre de points réglés.
const POINTS: usize = 8;
/// Le nombre d'objets d'un voyage.
const LOAD: u32 = 8;
/// Les ticks d'un voyage à 1 tr/min : à 16 tr/min, un voyage par seconde.
const PACE: f32 = 320.0;
const FASTEST: u32 = 2;
const SLOWEST: u32 = 80;
/// Le nombre de ticks entre deux regards quand rien n'entraîne le bras.
pub const IDLE: u32 = 10;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Role {
    Take,
    Put,
}

/// Un point réglé : sa case vue du bras, et ce que le bras y fait.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Point {
    pub offset: [i8; 3],
    pub role: Role,
}

/// Ce qu'un coup de clé a changé.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Change {
    Take,
    Put,
    Removed,
    Full,
}

/// Les points rangés dans les données du bras : quatre octets chacun.
pub fn encode(points: &[Point]) -> Vec<u8> {
    points
        .iter()
        .flat_map(|p| {
            let [x, y, z] = p.offset.map(|v| v as u8);
            let role = match p.role {
                Role::Take => 1,
                Role::Put => 2,
            };
            [x, y, z, role]
        })
        .collect()
}

pub fn decode(bytes: &[u8]) -> Vec<Point> {
    bytes
        .as_chunks::<4>()
        .0
        .iter()
        .filter_map(|b| {
            let role = match b[3] {
                1 => Role::Take,
                2 => Role::Put,
                _ => return None,
            };
            Some(Point {
                offset: [b[0] as i8, b[1] as i8, b[2] as i8],
                role,
            })
        })
        .take(POINTS)
        .collect()
}

/// Un coup de clé sur une case : à prendre, puis à déposer, puis retirée.
pub fn cycle(points: &mut Vec<Point>, offset: [i8; 3]) -> Change {
    match points.iter().position(|p| p.offset == offset) {
        Some(i) if points[i].role == Role::Take => {
            points[i].role = Role::Put;
            Change::Put
        }
        Some(i) => {
            points.remove(i);
            Change::Removed
        }
        None if points.len() >= POINTS => Change::Full,
        None => {
            points.push(Point {
                offset,
                role: Role::Take,
            });
            Change::Take
        }
    }
}

/// Les ticks entre deux voyages à cette vitesse.
pub fn period(speed: f32) -> u32 {
    ((PACE / speed.abs().max(1.0)).round() as u32).clamp(FASTEST, SLOWEST)
}

/// Les cases d'un rôle, en commençant à la `by`-ième : chacune passe en tête à son tour.
fn turned(points: &[Point], role: Role, pos: Pos, by: usize) -> Vec<Pos> {
    let mut list: Vec<Pos> = points
        .iter()
        .filter(|p| p.role == role)
        .map(|p| {
            let [x, y, z] = p.offset.map(i32::from);
            pos.offset(Pos::new(x, y, z))
        })
        .collect();
    if !list.is_empty() {
        let by = by % list.len();
        list.rotate_left(by);
    }
    list
}

#[derive(Default)]
pub struct Arms {
    pub block: Block,
    /// Le bras en cours de réglage.
    selecting: Option<Pos>,
    /// Les voyages de chaque bras, pour servir ses points chacun leur tour. Pas sauvegardés.
    trips: HashMap<Pos, usize>,
}

impl Arms {
    fn is_arm(&self, pos: Pos) -> bool {
        mod_sdk::block_base(mod_sdk::get_block(pos)) == self.block
    }

    fn points(pos: Pos) -> Vec<Point> {
        mod_sdk::data(pos).map_or_else(Vec::new, |bytes| decode(&bytes))
    }

    /// Un coup de clé sur le bloc en `pos`. Faux : il ne concerne aucun bras.
    pub fn wrench(&mut self, pos: Pos) -> bool {
        if self.is_arm(pos) {
            if self.selecting == Some(pos) {
                self.selecting = None;
                let points = Self::points(pos);
                let takes = points.iter().filter(|p| p.role == Role::Take).count();
                mod_sdk::say(&format!(
                    "Bras réglé : {takes} où prendre, {} où déposer.",
                    points.len() - takes
                ));
            } else {
                self.selecting = Some(pos);
                mod_sdk::say(
                    "Réglage du bras : accroupi, visez un bloc pour y prendre, encore pour y \
                     déposer, encore pour l'oublier. Un coup sur le bras termine.",
                );
            }
            return true;
        }
        let Some(arm) = self.selecting else {
            return false;
        };
        if !self.is_arm(arm) || arm.grid != pos.grid {
            self.selecting = None;
            return false;
        }
        let delta = [pos.x - arm.x, pos.y - arm.y, pos.z - arm.z];
        if delta.iter().any(|d| d.abs() > REACH) {
            mod_sdk::say("Trop loin pour le bras (quatre blocs au plus).");
            return true;
        }
        let mut points = Self::points(arm);
        let change = cycle(&mut points, delta.map(|d| d as i8));
        mod_sdk::set_data(arm, &encode(&points));
        mod_sdk::say(match change {
            Change::Take => "Le bras prendra ici.",
            Change::Put => "Le bras déposera ici.",
            Change::Removed => "Point oublié.",
            Change::Full => "Le bras a déjà huit points.",
        });
        true
    }

    /// Un voyage, puis l'attente du suivant.
    pub fn run(&mut self, pos: Pos) {
        let speed = mod_sdk::kinetic_speed(pos).abs();
        if speed == 0.0 {
            mod_sdk::schedule_tick(pos, IDLE);
            return;
        }
        let points = Self::points(pos);
        let trip = self.trips.entry(pos).or_default();
        // Les dépôts tournent à chaque voyage, les prises à chaque tour des dépôts.
        let puts = turned(&points, Role::Put, pos, *trip);
        let takes = turned(&points, Role::Take, pos, *trip / puts.len().max(1));
        if !takes.is_empty() && !puts.is_empty() {
            mod_sdk::move_items(&takes, &puts, LOAD);
            *trip = trip.wrapping_add(1);
        }
        mod_sdk::schedule_tick(pos, period(speed));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_wrench_cycles_a_point_through_its_roles() {
        let mut points = Vec::new();
        assert_eq!(cycle(&mut points, [1, 0, -4]), Change::Take);
        assert_eq!(decode(&encode(&points)), points);
        assert_eq!(cycle(&mut points, [1, 0, -4]), Change::Put);
        assert_eq!(decode(&encode(&points)), points);
        assert_eq!(cycle(&mut points, [1, 0, -4]), Change::Removed);
        assert!(points.is_empty());
        for x in 0..8 {
            assert_eq!(cycle(&mut points, [x, 1, 0]), Change::Take);
        }
        assert_eq!(cycle(&mut points, [0, 2, 0]), Change::Full);
        // Un point connu se règle encore quand le bras est plein.
        assert_eq!(cycle(&mut points, [3, 1, 0]), Change::Put);
    }

    #[test]
    fn a_faster_shaft_makes_shorter_trips() {
        assert_eq!(period(16.0), 20);
        assert_eq!(period(-64.0), 5);
        assert_eq!(period(256.0), 2);
        assert_eq!(period(0.5), 80);
    }
}
