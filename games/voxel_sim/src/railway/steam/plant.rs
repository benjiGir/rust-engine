//! Les **chaudières** d'une voiture : la petite d'un seul bloc, et la grande bâtie en blocs.
//!
//! La grande part d'un **foyer** : les **corps** qui le touchent, de proche en proche, font sa
//! taille (huit au plus comptent). Il lui faut aussi une **soupape** posée contre un corps et une
//! **cheminée** contre un corps ou le foyer. Sa **pression** monte tant que le feu et l'eau
//! tiennent, et retombe sinon ; sa traction croît avec sa taille et sa pression.

use std::collections::{HashSet, VecDeque};

use engine_voxel::{BlockAccess, GridId, SubGrid, TRAIN_CHIMNEY};
use glam::IVec3;

use super::{TRAIN_BOILER, cells_of};
use crate::railway::driving::dynamics::FREE_MASS;

/// Les comportements des blocs de la grande chaudière.
pub const TRAIN_FIREBOX: &str = "core:train_firebox";
pub const TRAIN_DRUM: &str = "core:train_drum";
pub const TRAIN_VALVE: &str = "core:train_valve";
/// Le nombre de corps au-delà duquel une chaudière ne gagne plus rien.
pub const MOST_DRUMS: usize = 8;
/// La masse qu'une grande chaudière sous pression tire en plus pour chaque corps.
const PER_DRUM: f32 = 32.0;
/// Les millibuckets d'eau que boit chaque corps par seconde, à plein régime.
pub(super) const WATER_PER_DRUM: f32 = 8.0;
/// Ce que chaque corps ajoute au combustible brûlé.
const FUEL_PER_DRUM: f32 = 0.25;

const SIDES: [IVec3; 6] = [
    IVec3::X,
    IVec3::NEG_X,
    IVec3::Y,
    IVec3::NEG_Y,
    IVec3::Z,
    IVec3::NEG_Z,
];

/// Une chaudière à bord : la case qui garde son feu, et ses corps (aucun pour la petite).
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Plant {
    pub car: GridId,
    pub cell: IVec3,
    pub drums: Vec<IVec3>,
}

impl Plant {
    pub fn large(&self) -> bool {
        !self.drums.is_empty()
    }

    pub(super) fn valve(&self, grid: &SubGrid) -> Option<IVec3> {
        self.drums
            .iter()
            .flat_map(|&cell| SIDES.map(|side| cell + side))
            .find(|&cell| is(grid, cell, TRAIN_VALVE))
    }

    fn size(&self) -> f32 {
        self.drums.len().min(MOST_DRUMS) as f32
    }

    /// La masse qu'elle tire à l'allure de base, sous la pression `pressure` (de 0 à 1).
    pub fn power(&self, pressure: f32) -> f32 {
        FREE_MASS + PER_DRUM * self.size() * pressure
    }

    /// Les secondes de feu qu'elle use par seconde de marche.
    pub fn appetite(&self) -> f32 {
        1.0 + FUEL_PER_DRUM * self.size()
    }

    /// L'eau qu'elle boit par seconde de marche, en millibuckets.
    pub fn thirst(&self) -> f32 {
        WATER_PER_DRUM * self.size()
    }
}

fn is(grid: &SubGrid, cell: IVec3, behavior: &str) -> bool {
    grid.registry().def(grid.block(cell)).behavior.as_deref() == Some(behavior)
}

/// Les corps reliés au foyer `firebox`, sauf ceux qu'un autre foyer a déjà pris.
fn drums_of(grid: &SubGrid, firebox: IVec3, taken: &mut HashSet<IVec3>) -> Vec<IVec3> {
    let mut found = Vec::new();
    let mut queue = VecDeque::from([firebox]);
    while let Some(from) = queue.pop_front() {
        for side in SIDES {
            let next = from + side;
            if is(grid, next, TRAIN_DRUM) && taken.insert(next) {
                found.push(next);
                queue.push_back(next);
            }
        }
    }
    found
}

fn touches(grid: &SubGrid, cells: &[IVec3], behavior: &str) -> bool {
    cells
        .iter()
        .any(|&c| SIDES.iter().any(|&side| is(grid, c + side, behavior)))
}

/// Ce qui manque à une chaudière de corps `drums` bâtie sur le foyer `firebox`.
fn lacking(grid: &SubGrid, firebox: IVec3, drums: &[IVec3]) -> Option<&'static str> {
    if drums.is_empty() {
        return Some("un corps de chaudière contre le foyer");
    }
    if !touches(grid, drums, TRAIN_VALVE) {
        return Some("une soupape contre un corps");
    }
    let mut body = drums.to_vec();
    body.push(firebox);
    if !touches(grid, &body, TRAIN_CHIMNEY) {
        return Some("une cheminée contre un corps ou le foyer");
    }
    None
}

/// Les chaudières d'une voiture : celles qui sont complètes, et le nombre de foyers à finir.
pub(super) fn plants(grid: &SubGrid, car: GridId) -> (Vec<Plant>, usize) {
    let mut out: Vec<Plant> = cells_of(grid, TRAIN_BOILER)
        .into_iter()
        .map(|cell| Plant {
            car,
            cell,
            drums: Vec::new(),
        })
        .collect();
    let mut unfinished = 0;
    let mut taken = HashSet::new();
    for firebox in cells_of(grid, TRAIN_FIREBOX) {
        let drums = drums_of(grid, firebox, &mut taken);
        if lacking(grid, firebox, &drums).is_none() {
            out.push(Plant {
                car,
                cell: firebox,
                drums,
            });
        } else {
            unfinished += 1;
        }
    }
    (out, unfinished)
}

/// La chaudière du foyer `firebox` : complète, ou ce qui lui manque.
pub(super) fn inspect(grid: &SubGrid, car: GridId, firebox: IVec3) -> Result<Plant, &'static str> {
    let mut taken = HashSet::new();
    for other in cells_of(grid, TRAIN_FIREBOX) {
        let drums = drums_of(grid, other, &mut taken);
        if other == firebox {
            return match lacking(grid, firebox, &drums) {
                Some(missing) => Err(missing),
                None => Ok(Plant {
                    car,
                    cell: firebox,
                    drums,
                }),
            };
        }
    }
    Err("un foyer")
}
