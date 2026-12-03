//! Voler : l'air chaud retenu sous une voilure, les rotors et leurs pales, le vent.
//!
//! # L'air chaud
//!
//! Au-dessus de chaque **brasero**, on remonte la colonne jusqu'à un plafond, puis on remplit la
//! poche **vers le bas**, étage par étage, tant que l'air ne s'échappe pas de la structure. Une
//! voilure ouverte en dessous retient donc son air comme une vraie montgolfière ; un trou au
//! sommet vide tout, un trou plus bas ne laisse que ce qui est au-dessus. Tout cube plein retient
//! l'air ; une dalle, une barrière ou un vide le laissent passer.
//!
//! L'air chauffé (en cases) porte chacun le poids d'un bloc de bois. Il porte moins en altitude :
//! à une flamme donnée correspond une hauteur de croisière.

#[cfg(test)]
pub(crate) mod testing;
pub(crate) mod wheel;
pub mod wing;

use glam::{IVec3, Vec3};
use rustc_hash::FxHashSet as HashSet;
use serde::{Deserialize, Serialize};

use crate::block::BlockId;
use crate::grid::BlockAccess as _;
use crate::motion::subgrid::SubGrid;
use crate::registry::{BlockRegistry, StateKind};

/// Le rôle d'un bloc dans un engin volant (`flight:` dans `blocks.ron`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub enum FlightPart {
    /// Chauffe l'air de la poche qui le surmonte.
    Brazier,
    /// Brûle le combustible du bord pour faire tourner un arbre.
    Engine,
    /// Pousse selon ses pales et la rotation qu'il reçoit.
    Rotor,
    /// Une pale : en ligne autour d'un rotor.
    Blade,
    /// Le poste de pilotage.
    Deck,
    /// Donne la hauteur.
    Altimeter,
    /// Porte quand elle avance (voir `air/wing.rs`).
    Wing,
    /// Empêche de glisser de côté.
    Fin,
    /// La gouverne de profondeur : par elle le pilote cabre et pique.
    Elevator,
    /// Redresse et amortit.
    Gyroscope,
    /// Le cristal qui porte et tient sa hauteur.
    Aerolith,
    /// La roue, à état `Facing4` (voir `air/wheel.rs`).
    Wheel,
    /// Le treuil : sa corde prend ce qui est en dessous (voir `motion/link.rs`).
    Winch,
    /// Le pivot de bord : ce qui est bâti dessus devient un bras qui tourne.
    Swivel,
    /// L'amarre de départ : ce qu'elle reçoit passe à l'amarre d'en face (voir
    /// `motion/link/mooring.rs`).
    MooringOut,
    /// L'amarre d'arrivée.
    MooringIn,
}

/// La flamme à fond.
pub const MAX_FLAME: u8 = 8;
/// L'allure à fond, dans un sens ou dans l'autre.
pub const MAX_CRUISE: i8 = 4;
/// Une poche plus grande ne compte pas.
pub const MAX_POCKET: usize = 4096;
/// Le nombre de pales d'un bras de rotor qui comptent.
pub const MAX_ARM: i32 = 4;
/// La poussée d'une pale à 64 tr/min.
pub const BLADE_THRUST: f32 = 12.0;
/// Couché, un rotor porte : chaque pale vaut alors autant de fois sa poussée. Sans cela, au régime
/// du moteur de bord, il ne soulèverait pas même ses propres pales.
pub const ROTOR_LIFT: f32 = 4.0;
/// La traînée au vent, par case de surface de la poche et par bloc/s d'écart.
pub const WIND_DRAG: f32 = 0.6;
/// Ce qui freine la montée et la descente, en 1/s, pour une poche qui porte tout le poids.
pub const BUOYANT_DAMPING: f32 = 2.0;
/// Les ticks de combustible qu'un brasero à fond brûle par seconde.
pub const BRAZIER_BURN: f32 = 10.0;
/// Ceux qu'un moteur brûle par seconde quand il tourne.
pub const ENGINE_BURN: f32 = 8.0;
/// La hauteur où l'air porte exactement le poids d'un bloc par case.
const REFERENCE_HEIGHT: f32 = 100.0;
/// Ce que l'air perd en montant de cette hauteur.
const THINNING: f32 = 400.0;
/// Le temps pour gonfler entièrement une poche froide, en secondes.
const INFLATE: f32 = 20.0;
/// Et pour qu'elle refroidisse entièrement.
const COOL: f32 = 40.0;

/// Ce que porte l'air à cette hauteur (1 à la hauteur de référence).
pub fn air_density(height: f32) -> f32 {
    (1.0 - (height - REFERENCE_HEIGHT) / THINNING).clamp(0.3, 1.15)
}

/// L'état de vol d'une structure : les manettes, l'air chaud et le combustible.
#[derive(Debug, Clone, Copy, Default, PartialEq, Serialize, Deserialize)]
pub struct Flight {
    /// La flamme des braseros et la montée des rotors couchés, de 0 à [`MAX_FLAME`].
    pub flame: u8,
    /// L'allure des rotors debout, de -[`MAX_CRUISE`] à [`MAX_CRUISE`].
    pub power: i8,
    /// L'air chaud retenu, en cases.
    pub heat: f32,
    /// Le combustible en réserve, en ticks de four.
    pub fuel: f32,
    /// La hauteur que tiennent les aérolithes (`None` : pas encore prise).
    pub hold: Option<f32>,
}

impl Flight {
    /// Fait avancer l'air chaud de `dt` secondes dans une poche de `volume` cases chauffée par
    /// `braziers` braseros, et brûle leur combustible.
    pub fn advance(&mut self, volume: usize, braziers: usize, dt: f32) {
        let volume = volume as f32;
        let burning = braziers > 0 && self.flame > 0 && self.fuel > 0.0;
        let lever = f32::from(self.flame.min(MAX_FLAME)) / f32::from(MAX_FLAME);
        if burning {
            self.fuel = (self.fuel - BRAZIER_BURN * lever * braziers as f32 * dt).max(0.0);
        }
        let target = if burning { volume * lever } else { 0.0 };
        // Une déchirure laisse fuir tout de suite ce qui dépasse.
        self.heat = self.heat.min(volume);
        let time = if target > self.heat { INFLATE } else { COOL };
        let step = (volume / time).max(0.5) * dt;
        self.heat += (target - self.heat).clamp(-step, step);
    }
}

/// L'air qu'une structure peut retenir.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pocket {
    /// Le nombre de cases.
    pub cells: usize,
    /// Leur centre, en coordonnées locales continues.
    pub center: Vec3,
}

fn part(grid: &SubGrid, cell: IVec3) -> Option<FlightPart> {
    grid.registry().def(grid.world().block(cell)).flight
}

/// Les cases de la structure qui jouent ce rôle, triées.
pub fn parts_of(grid: &SubGrid, wanted: FlightPart) -> Vec<IVec3> {
    let mut found: Vec<IVec3> = grid
        .cells()
        .filter(|&c| part(grid, c) == Some(wanted))
        .collect();
    found.sort_by_key(|c| c.to_array());
    found
}

/// Un cube plein : il retient l'air.
fn seals(grid: &SubGrid, cell: IVec3) -> bool {
    grid.world().is_solid(cell)
        && grid
            .world()
            .collision_boxes(cell)
            .is_some_and(|boxes| boxes.is_empty())
}

/// La poche au-dessus de `start`, dans la boîte `bounds` des cases de la structure.
fn pocket_above(grid: &SubGrid, start: IVec3, bounds: (IVec3, IVec3)) -> Vec<IVec3> {
    let inside = |c: IVec3| c.cmpge(bounds.0).all() && c.cmple(bounds.1).all();
    let mut ceiling = start;
    while inside(ceiling) && !seals(grid, ceiling) {
        ceiling += IVec3::Y;
    }
    if !inside(ceiling) || ceiling == start {
        return Vec::new();
    }
    let top = ceiling - IVec3::Y;
    let mut kept: Vec<IVec3> = Vec::new();
    let mut seen: HashSet<IVec3> = HashSet::default();
    // Les cases vues mais sous l'étage en cours.
    let mut below: Vec<IVec3> = vec![top];
    seen.insert(top);
    for floor in (start.y..=top.y).rev() {
        let (mut frontier, deeper): (Vec<IVec3>, Vec<IVec3>) =
            below.into_iter().partition(|c| c.y >= floor);
        below = deeper;
        let mut layer = Vec::new();
        while let Some(cell) = frontier.pop() {
            layer.push(cell);
            for step in [
                IVec3::X,
                IVec3::NEG_X,
                IVec3::Y,
                IVec3::NEG_Y,
                IVec3::Z,
                IVec3::NEG_Z,
            ] {
                let next = cell + step;
                if seen.contains(&next) || seals(grid, next) {
                    continue;
                }
                // L'air trouve une sortie à cet étage : la poche s'arrête au-dessus.
                if !inside(next) {
                    if next.y >= floor {
                        return kept;
                    }
                    continue;
                }
                seen.insert(next);
                if next.y >= floor {
                    frontier.push(next);
                } else {
                    below.push(next);
                }
            }
        }
        kept.extend(layer);
        if kept.len() > MAX_POCKET {
            return Vec::new();
        }
    }
    kept
}

/// L'air que retiennent ensemble les braseros de la structure.
pub fn pocket(grid: &SubGrid) -> Pocket {
    let braziers = parts_of(grid, FlightPart::Brazier);
    if braziers.is_empty() {
        return Pocket::default();
    }
    let bounds = grid.cells().fold(
        (IVec3::splat(i32::MAX), IVec3::splat(i32::MIN)),
        |(lo, hi), c| (lo.min(c), hi.max(c)),
    );
    let mut air: HashSet<IVec3> = HashSet::default();
    for brazier in braziers {
        air.extend(pocket_above(grid, brazier + IVec3::Y, bounds));
    }
    if air.is_empty() {
        return Pocket::default();
    }
    let sum: Vec3 = air.iter().map(|c| c.as_vec3() + Vec3::splat(0.5)).sum();
    Pocket {
        cells: air.len(),
        center: sum / air.len() as f32,
    }
}

/// L'avant d'un bloc orienté de la structure (l'état `Facing4` ou `Facing6` de sa variante).
fn front(grid: &SubGrid, cell: IVec3) -> IVec3 {
    facing(grid.registry(), grid.world().block(cell))
}

/// La direction que regarde la face avant d'un bloc à état `Facing4` ou `Facing6`.
pub(crate) fn facing(registry: &BlockRegistry, block: BlockId) -> IVec3 {
    let def = registry.def(block);
    let value = def
        .states
        .iter()
        .zip(&def.state_values)
        .find_map(|(s, &v)| matches!(s, StateKind::Facing4 | StateKind::Facing6).then_some(v))
        .unwrap_or(0);
    [
        IVec3::NEG_Z,
        IVec3::X,
        IVec3::Z,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
    ][usize::from(value) % 6]
}

/// Le sens de roulement de la roue en `cell`, si c'en est une.
pub fn wheel_heading(grid: &SubGrid, cell: IVec3) -> Option<IVec3> {
    (part(grid, cell) == Some(FlightPart::Wheel)).then(|| -front(grid, cell))
}

/// La surface que fait le bloc en `cell`, s'il en fait une.
pub fn surface(grid: &SubGrid, cell: IVec3) -> Option<wing::Surface> {
    let kind = match part(grid, cell)? {
        FlightPart::Wing => wing::SurfaceKind::Wing,
        FlightPart::Fin => wing::SurfaceKind::Fin,
        FlightPart::Elevator => wing::SurfaceKind::Elevator,
        _ => return None,
    };
    // Comme un rotor : l'avant du bloc regarde le constructeur, le bord d'attaque est au dos.
    let forward = -front(grid, cell);
    Some(wing::Surface { kind, forward })
}

/// Un rotor vu par la physique.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Rotor {
    /// Où il pousse, en local : un rotor couché porte toujours vers le haut ; un rotor debout
    /// pousse dans le dos de sa face (là où regardait celui qui l'a posé).
    pub thrust: IVec3,
    pub blades: u8,
}

impl Rotor {
    pub fn lifting(self) -> bool {
        self.thrust.y != 0
    }
}

/// Les pales contiguës du rotor, dans le même plan et à la même portée que la poussée.
pub fn rotor_blades(grid: &SubGrid, cell: IVec3) -> impl Iterator<Item = IVec3> + '_ {
    let ahead = front(grid, cell);
    [
        IVec3::X,
        IVec3::NEG_X,
        IVec3::Y,
        IVec3::NEG_Y,
        IVec3::Z,
        IVec3::NEG_Z,
    ]
    .into_iter()
    .filter(move |arm| arm.dot(ahead) == 0)
    .flat_map(move |arm| {
        (1..=MAX_ARM)
            .map(move |k| cell + arm * k)
            .take_while(|&blade| part(grid, blade) == Some(FlightPart::Blade))
    })
}

/// Le rotor posé en `cell` : poussée et nombre de pales dans son plan.
pub fn rotor(grid: &SubGrid, cell: IVec3) -> Rotor {
    let ahead = front(grid, cell);
    let blades = rotor_blades(grid, cell).count() as u8;
    Rotor {
        thrust: if ahead.y != 0 { IVec3::Y } else { -ahead },
        blades,
    }
}

#[cfg(test)]
mod tests;
