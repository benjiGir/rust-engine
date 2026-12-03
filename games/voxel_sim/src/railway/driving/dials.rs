//! Les **cadrans** : un bloc bâti dans une voiture qui surveille la vitesse, le feu de la
//! chaudière ou le remplissage des coffres, et émet un signal au seuil choisi.
//!
//! Un clic droit change ce qu'il surveille, accroupi il change le seuil. Les deux sont notés
//! dans l'entité du bloc.

use engine_voxel::{BlockAccess, Consist, GridId, GridPos, Grids, ItemRegistry, SubGrid, SubGrids};
use glam::IVec3;

use super::TOP_SPEED;
use crate::railway::{cargo, steam};
use crate::server::VoxelServer;

/// Le comportement d'un cadran.
pub const TRAIN_DIAL: &str = "core:train_dial";
/// Tous les combien de pas les cadrans sont relus.
const LOOK: u64 = 10;
/// La réserve de feu, en secondes, qui vaut « pleine » pour un cadran.
const FULL_FIRE: f32 = 120.0;
/// Le nombre de seuils : des quarts.
const LEVELS: u8 = 4;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Watch {
    /// Signale à partir d'une vitesse.
    Speed,
    /// Signale quand la réserve de feu descend à ce niveau.
    Fire,
    /// Signale à partir d'un remplissage des coffres.
    Load,
}

impl Watch {
    fn of(code: u8) -> Self {
        match code % 3 {
            0 => Self::Speed,
            1 => Self::Fire,
            _ => Self::Load,
        }
    }

    fn describe(self, level: u8) -> String {
        let percent = u32::from(level + 1) * 25;
        match self {
            Self::Speed => format!(
                "vitesse, signal à partir de {:.0} km/h",
                TOP_SPEED * 3.6 * percent as f32 / 100.0
            ),
            Self::Fire => format!(
                "feu, signal quand il reste {:.0} s ou moins",
                FULL_FIRE * percent as f32 / 100.0
            ),
            Self::Load => format!("chargement, signal à partir de {percent} % des coffres"),
        }
    }
}

fn setting(grid: &SubGrid, cell: IVec3) -> (u8, u8) {
    let data = grid.block_entity(cell).map(|e| e.data.as_slice());
    match data {
        Some(&[watch, level, ..]) => (watch % 3, level % LEVELS),
        _ => (0, 1),
    }
}

/// La part remplie des coffres du train, de 0 à 1 (`None` : il n'en a pas).
fn filled(grids: &SubGrids, train: &Consist, items: &ItemRegistry) -> Option<f32> {
    let (mut full, mut slots) = (0.0, 0usize);
    for &(car, _) in &train.cars {
        let Some(grid) = grids.get(car).map(std::cell::RefCell::borrow) else {
            continue;
        };
        for chest in cargo::car_chests(&grid) {
            let Some(inventory) = grid
                .block_entity(chest)
                .and_then(|e| e.caps.as_ref()?.inventory.as_ref())
            else {
                continue;
            };
            slots += inventory.slots.len();
            full += inventory
                .slots
                .iter()
                .flatten()
                .map(|stack| {
                    let most = items
                        .id(&stack.item)
                        .map_or(engine_voxel::MAX_STACK, |id| items.get(id).max_stack);
                    stack.count as f32 / most.max(1) as f32
                })
                .sum::<f32>();
        }
    }
    (slots > 0).then(|| full / slots as f32)
}

impl Watch {
    fn measure(self, grids: &SubGrids, train: &Consist, items: &ItemRegistry) -> Option<f32> {
        match self {
            Self::Speed => Some(super::train_speed(grids, train).abs() / TOP_SPEED),
            Self::Fire => steam::fire_left(grids, train).map(|left| left / FULL_FIRE),
            Self::Load => filled(grids, train, items),
        }
    }

    fn tripped(self, fraction: f32, level: u8) -> bool {
        let threshold = f32::from(level + 1) / f32::from(LEVELS);
        match self {
            Self::Speed => fraction >= threshold - 0.05 / TOP_SPEED,
            Self::Fire => fraction <= threshold,
            Self::Load => fraction >= threshold - 1e-4,
        }
    }
}

impl VoxelServer {
    /// Un clic droit sur le cadran en `local` de la voiture `id`. `false` : ce n'en est pas un.
    pub(crate) fn use_car_dial(&mut self, id: GridId, local: IVec3, sneaking: bool) -> bool {
        let said = {
            let subs = self.mods.subgrids.borrow();
            let Some(grid) = subs.get(id) else {
                return false;
            };
            let mut grid = grid.borrow_mut();
            if grid.registry().def(grid.block(local)).behavior.as_deref() != Some(TRAIN_DIAL) {
                return false;
            }
            let (mut watch, mut level) = setting(&grid, local);
            if sneaking {
                level = (level + 1) % LEVELS;
            } else {
                watch = (watch + 1) % 3;
            }
            if let Some(entity) = grid.ensure_block_entity(local) {
                entity.data = vec![watch, level];
            }
            format!("Cadran : {}", Watch::of(watch).describe(level))
        };
        self.punch();
        self.toast(&said);
        true
    }

    /// De temps en temps : chaque cadran à bord allume ou éteint son signal.
    pub(crate) fn tend_dials(&mut self) {
        if !self.sim_step.is_multiple_of(LOOK) {
            return;
        }
        let shared = self.mods.subgrids.clone();
        let mut changed = Vec::new();
        let mut dial_readings = std::collections::HashMap::new();
        {
            let subs = shared.borrow();
            let items = self.content.items.clone();
            let mut readings = Vec::new();
            for id in subs.ids() {
                let Some(grid) = subs.get(id).map(std::cell::RefCell::borrow) else {
                    continue;
                };
                if grid.rail.is_none() {
                    continue;
                }
                let mut settings: Vec<_> = grid
                    .cells()
                    .filter(|&c| {
                        grid.registry().def(grid.block(c)).behavior.as_deref() == Some(TRAIN_DIAL)
                    })
                    .map(|cell| (cell, setting(&grid, cell)))
                    .collect();
                drop(grid);
                if settings.is_empty() {
                    continue;
                }
                let train = super::train_of(&subs, id);
                settings.sort_unstable_by_key(|(cell, _)| cell.to_array());
                let mut measured = [None; 3];
                let mut display = Vec::with_capacity(settings.len());
                for (cell, (code, level)) in settings {
                    let watch = Watch::of(code);
                    let value = *measured[usize::from(code)]
                        .get_or_insert_with(|| watch.measure(&subs, &train, &items));
                    let on = value.is_some_and(|fraction| watch.tripped(fraction, level));
                    readings.push((id, cell, if on { 15 } else { 0 }));
                    let needle = (value.unwrap_or(0.0).clamp(0.0, 1.0) * 255.0).round() as u8;
                    display.push((cell, needle));
                }
                dial_readings.insert(id, display);
            }
            let grids = Grids::with_subgrids(&self.world, &subs);
            for (id, cell, power) in readings {
                let moved = grids.write_or_create(GridPos::new(id, cell), |entity| {
                    std::mem::replace(&mut entity.power, power) != power
                });
                if moved == Some(true) {
                    changed.push((id, cell));
                }
            }
        }
        if let Some(mut railway) = self.ecs.get_resource_mut::<crate::railway::Railway>() {
            railway.dial_readings = dial_readings;
        }
        for (id, cell) in changed {
            self.notify_aboard(id, cell);
        }
    }
}
