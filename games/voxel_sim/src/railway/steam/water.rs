//! L'**eau** des chaudières : ce qu'un train en garde dans ses corps, ses réservoirs et ses
//! amarres, ce qu'elles boivent, et la **colonne d'eau** près de la voie qui fait le plein des
//! trains arrêtés.

use engine_voxel::{BlockAccess, Consist, GridId, SubGrid, SubGrids};
use glam::{IVec3, Vec3};

use super::plant::TRAIN_DRUM;
use super::{TANK, cells_of};
use crate::railway::driving;
use crate::server::VoxelServer;
use crate::world::sound_ids as audio;

/// Le comportement d'une colonne d'eau.
pub const WATER_COLUMN: &str = "core:water_column";
pub(super) const WATER: &str = "core:water";
/// Tous les combien de pas les colonnes versent, et combien de millibuckets d'un coup.
const POURS: u64 = 30;
const GUSH: u32 = 1_000;
/// Jusqu'où une colonne atteint la voiture, en blocs, d'axe en axe.
const REACH: f32 = 3.0;

/// Les réservoirs d'une voiture qu'une colonne remplit : les corps d'abord.
fn holders(grid: &SubGrid) -> Vec<IVec3> {
    let mut cells = cells_of(grid, TRAIN_DRUM);
    cells.extend(cells_of(grid, TANK));
    cells
}

/// Retire jusqu'à `amount` millibuckets d'eau de ces cases ; rend ce qui a été pris.
fn drain(grid: &mut SubGrid, cells: &[IVec3], amount: u32) -> u32 {
    let mut taken = 0;
    for &cell in cells {
        if taken >= amount {
            break;
        }
        // Ne toucher qu'à ce qui a de l'eau : une écriture fait renvoyer le bloc.
        let wet = grid
            .block_entity(cell)
            .and_then(|e| e.caps.as_ref())
            .is_some_and(|c| {
                c.tanks
                    .iter()
                    .any(|t| t.amount > 0 && t.fluid.as_deref() == Some(WATER))
            });
        if !wet {
            continue;
        }
        if let Some(caps) = grid.block_entity_mut(cell).and_then(|e| e.caps.as_mut()) {
            taken += caps.drain(None, Some(WATER), amount - taken, false);
        }
    }
    taken
}

/// Boit jusqu'à `amount` millibuckets : dans les corps `own` de la chaudière d'abord, puis dans
/// tout ce qui garde de l'eau à bord du train.
pub(super) fn drink(
    grids: &SubGrids,
    train: &Consist,
    car: GridId,
    own: &[IVec3],
    amount: u32,
) -> u32 {
    let mut taken = grids
        .get(car)
        .map_or(0, |g| drain(&mut g.borrow_mut(), own, amount));
    for &(id, _) in &train.cars {
        if taken >= amount {
            break;
        }
        let Some(grid) = grids.get(id) else {
            continue;
        };
        let mut grid = grid.borrow_mut();
        let mut all: Vec<IVec3> = grid.cells().collect();
        all.sort_unstable_by_key(IVec3::to_array);
        taken += drain(&mut grid, &all, amount - taken);
    }
    taken
}

/// L'eau à bord du train et ce que ses corps, réservoirs et amarres pourraient en garder.
pub(super) fn stock(grids: &SubGrids, train: &Consist) -> (u32, u32) {
    let (mut held, mut room) = (0, 0);
    for &(id, _) in &train.cars {
        let Some(grid) = grids.get(id).map(std::cell::RefCell::borrow) else {
            continue;
        };
        for cell in grid.cells() {
            let Some(caps) = grid.block_entity(cell).and_then(|e| e.caps.as_ref()) else {
                continue;
            };
            for tank in &caps.tanks {
                match tank.fluid.as_deref() {
                    Some(WATER) => {
                        held += tank.amount;
                        room += tank.capacity;
                    }
                    None => room += tank.capacity,
                    Some(_) => {}
                }
            }
        }
    }
    (held, room)
}

impl VoxelServer {
    /// De temps en temps : les colonnes d'eau font le plein des voitures arrêtées à leur portée.
    pub(crate) fn run_water_columns(&mut self) {
        if !self.sim_step.is_multiple_of(POURS) {
            return;
        }
        let mut poured = std::collections::HashMap::new();
        {
            let shared = self.mods.subgrids.clone();
            let grids = shared.borrow();
            for id in grids.ids() {
                let train = driving::train_of(&grids, id);
                if driving::train_speed(&grids, &train) != 0.0 {
                    continue;
                }
                let Some(grid) = grids.get(id) else {
                    continue;
                };
                let (holders, centres) = {
                    let grid = grid.borrow();
                    if grid.rail.is_none() {
                        continue;
                    }
                    let holders = holders(&grid);
                    let centres: Vec<Vec3> = holders
                        .iter()
                        .map(|&c| grid.to_world(c.as_vec3() + Vec3::splat(0.5)))
                        .collect();
                    (holders, centres)
                };
                let Some(column) = self.column_near(&centres) else {
                    continue;
                };
                if let Some(target) = self.pour_column(column, &mut grid.borrow_mut(), &holders) {
                    let centre = column.as_vec3() + Vec3::splat(0.5);
                    let mouth = if (target - centre).abs().max_element() <= REACH + 0.45 {
                        target
                    } else {
                        centres
                            .iter()
                            .copied()
                            .min_by(|a, b| {
                                a.distance_squared(centre)
                                    .total_cmp(&b.distance_squared(centre))
                            })
                            .unwrap_or(target)
                            + Vec3::Y * 0.45
                    };
                    poured.entry(column).or_insert(mouth);
                }
            }
        }
        for (column, target) in poured {
            let at = column.as_vec3() + Vec3::splat(0.5);
            self.show_rail_motion(
                at,
                crate::net::player_view::RailMotion::FillColumn { column, target },
            );
            self.sound_at(audio::SPLASH, at);
        }
    }

    /// Une colonne qui a de l'eau et touche l'un de ces points.
    fn column_near(&self, points: &[Vec3]) -> Option<IVec3> {
        let low = points.iter().copied().reduce(Vec3::min)?;
        let high = points.iter().copied().reduce(Vec3::max)?;
        let low = (low - REACH).floor().as_ivec3();
        let high = (high + REACH).floor().as_ivec3();
        let streamer = self.streamer();
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                for z in low.z..=high.z {
                    let pos = IVec3::new(x, y, z);
                    let def = self.registry.def(streamer.world().block(pos));
                    if def.behavior.as_deref() != Some(WATER_COLUMN) {
                        continue;
                    }
                    let centre = pos.as_vec3() + Vec3::splat(0.5);
                    let full = streamer
                        .block_entity(pos)
                        .and_then(|e| e.caps.as_ref())
                        .is_some_and(|c| c.tanks.iter().any(|t| t.amount > 0));
                    if full
                        && points
                            .iter()
                            .any(|&p| (p - centre).abs().max_element() <= REACH)
                    {
                        return Some(pos);
                    }
                }
            }
        }
        None
    }

    /// Verse une gorgée dans la voiture et renvoie le premier réservoir rempli.
    fn pour_column(
        &mut self,
        column: IVec3,
        grid: &mut SubGrid,
        holders: &[IVec3],
    ) -> Option<Vec3> {
        let mut left = self
            .streamer()
            .block_entity(column)
            .and_then(|e| e.caps.as_ref())
            .and_then(|c| c.tanks.first())
            .filter(|t| t.fluid.as_deref() == Some(WATER))
            .map_or(0, |t| t.amount.min(GUSH));
        let mut moved = 0;
        let mut first = None;
        for &cell in holders {
            if left == 0 {
                break;
            }
            let space = grid
                .block_entity(cell)
                .and_then(|e| e.caps.as_ref())
                .is_some_and(|c| {
                    c.tanks.iter().any(|t| {
                        t.fluid.as_deref().is_none_or(|f| f == WATER) && t.amount < t.capacity
                    })
                });
            if !space {
                continue;
            }
            if let Some(caps) = grid.block_entity_mut(cell).and_then(|e| e.caps.as_mut()) {
                let filled = caps.fill(None, WATER, left, false);
                left -= filled;
                moved += filled;
                if filled > 0 {
                    first.get_or_insert(cell);
                }
            }
        }
        if moved > 0
            && let Some(caps) = self
                .streamer_mut()
                .block_entity_mut(column)
                .and_then(|e| e.caps.as_mut())
        {
            caps.drain(None, Some(WATER), moved, false);
        }
        first.map(|cell| grid.to_world(cell.as_vec3() + Vec3::new(0.5, 0.95, 0.5)))
    }
}
