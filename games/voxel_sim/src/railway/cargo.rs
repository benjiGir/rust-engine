//! Les **coffres à bord** : les ouvrir sur un vaisseau (même en route) ou sur une voiture quand son
//! train est arrêté ; remplir et vider ceux des voitures à quai avec les bras de chargement, et
//! dire à l'horaire s'ils sont pleins ou vides.
//!
//! Un **bras** posé dans le monde atteint toute voiture arrêtée à un bloc de vide au plus. Celui
//! de chargement prend dans les blocs qui le touchent et range dans les coffres de la voiture ;
//! celui de déchargement fait l'inverse. Les règles sont celles des tubes. Quand il n'a plus rien
//! à déplacer, il émet un signal.

use std::collections::{BTreeMap, HashSet};

use engine_voxel::{
    BlockAccess, BlockId, BlockRegistry, FACINGS, GridId, GridPos, Grids, Inventory, ItemRegistry,
    SubGrid, SubGrids, TRAIN_LOADER, TRAIN_UNLOADER, chest_layout, container_slots, layout_of,
};
use glam::{IVec3, Vec3};

use super::{Railway, driving};
use crate::net::{player_view::Feedback, protocol::ServerMsg};
use crate::player::players::{OpenContainer, PlayerId};
use crate::server::VoxelServer;
use crate::server::screens::Screen;
use crate::vehicles::trains::Departure;

/// Tous les combien de pas les bras travaillent.
const DOCKS: u64 = 5;
/// Combien d'objets d'une pile un bras déplace à chaque passage.
const BATCH: u32 = 16;
/// La portée d'un bras, de centre à centre : un bloc de vide au plus entre lui et la voiture.
const REACH: f32 = 2.1;
// Les inventaires travaillent à leur cadence habituelle. Le geste montre un transfert
// représentatif lorsque plusieurs lots passent pendant la même course.
const ANIMATION_STEPS: u64 = 40;
const ANIMATION_REACH: f32 = 64.0;
/// Au-delà de cette distance, le coffre ouvert sur un vaisseau qui s'éloigne se ferme.
const LEFT_BEHIND: f32 = 10.0;

/// Le bloc range-t-il des objets comme un coffre ?
fn is_chest(registry: &BlockRegistry, block: BlockId) -> bool {
    registry
        .def(block)
        .behavior
        .as_deref()
        .and_then(chest_layout)
        .is_some()
}

/// La case qui garde l'inventaire du coffre en `pos` (la moitié gauche d'un grand coffre).
fn chest_at(grid: &SubGrid, pos: IVec3) -> Option<IVec3> {
    is_chest(grid.registry(), grid.block(pos))
        .then(|| engine_voxel::blocks::double_chest::storage_pos(grid, pos))
}

/// Les coffres d'une voiture.
pub(super) fn car_chests(grid: &SubGrid) -> Vec<IVec3> {
    let mut found: Vec<IVec3> = grid.cells().filter_map(|c| chest_at(grid, c)).collect();
    found.sort_unstable_by_key(IVec3::to_array);
    found.dedup();
    found
}

/// Le train de `car` roule-t-il ?
fn moving(grids: &SubGrids, car: GridId) -> bool {
    driving::train_speed(grids, &driving::train_of(grids, car)) != 0.0
}

/// La structure `id` est-elle une voiture d'un train qui roule ?
fn rolling(grids: &SubGrids, id: GridId) -> bool {
    grids.get(id).is_some_and(|g| g.borrow().rail.is_some()) && moving(grids, id)
}

/// Les cases principales de tous les coffres du train de `car` sont-elles pleines (départ
/// [`Departure::Full`]) ou vides (sinon) ? Un train sans coffre est les deux.
pub(crate) fn cargo_ready(
    grids: &SubGrids,
    items: &ItemRegistry,
    car: GridId,
    departure: Departure,
) -> bool {
    let full = departure == Departure::Full;
    driving::train_of(grids, car).cars.iter().all(|&(id, _)| {
        let Some(grid) = grids.get(id).map(std::cell::RefCell::borrow) else {
            return true;
        };
        car_chests(&grid).into_iter().all(|chest| {
            let Some(layout) = layout_of(grid.registry(), grid.block(chest)) else {
                return true;
            };
            let slots = grid
                .block_entity(chest)
                .and_then(|e| e.caps.as_ref()?.inventory.as_ref())
                .map_or(&[][..], |i| i.slots.as_slice());
            layout.main_range().all(|index| {
                let slot = slots.get(index).and_then(Option::as_ref);
                if !full {
                    return slot.is_none();
                }
                slot.is_some_and(|s| {
                    items
                        .id(&s.item)
                        .is_none_or(|id| s.count >= items.get(id).max_stack)
                })
            })
        })
    })
}

fn transfer_end(
    grids: &Grids,
    subs: &SubGrids,
    registry: &BlockRegistry,
    at: GridPos,
) -> Option<Vec3> {
    let def = registry.def(grids.block(at));
    let height = def
        .boxes
        .iter()
        .map(|b| b.max.y)
        .reduce(f32::max)
        .unwrap_or(1.0);
    let point = at.pos.as_vec3() + Vec3::new(0.5, height, 0.5);
    if at.grid == GridId::WORLD {
        Some(point)
    } else {
        Some(subs.get(at.grid)?.borrow().to_world(point))
    }
}

impl VoxelServer {
    /// Un clic droit sur un coffre à bord : l'ouvrir (sur une voiture, si son train est arrêté).
    /// `false` si le bloc visé n'est pas un coffre.
    pub(crate) fn open_aboard_chest(&mut self, car: GridId, pos: IVec3) -> bool {
        let shared = self.mods.subgrids.clone();
        let opened = {
            let grids = shared.borrow();
            let Some(opened) = grids.get(car).and_then(|g| chest_at(&g.borrow(), pos)) else {
                return false;
            };
            if rolling(&grids, car) {
                drop(grids);
                self.toast("Arrête le train pour ouvrir ses coffres");
                return true;
            }
            // Un coffre venu d'un gabarit ou d'un mod n'a peut-être pas encore son inventaire.
            if let Some(mut grid) = grids.get(car).map(std::cell::RefCell::borrow_mut)
                && let Some(slots) = container_slots(&self.registry, grid.block(opened))
                && grid
                    .block_entity(opened)
                    .and_then(|e| e.caps.as_ref()?.inventory.as_ref())
                    .is_none()
            {
                let mut entity = grid.block_entity(opened).cloned().unwrap_or_default();
                entity.caps_mut().inventory = Some(Inventory::new(slots));
                grid.set_block_entity(opened, Some(entity));
            }
            opened
        };
        self.punch();
        self.open_screen(Screen::CarChest {
            car: car.0,
            pos: opened,
        });
        true
    }

    /// Un coffre à bord ouvert se ferme quand il n'est plus là, quand son train repart, ou quand
    /// son vaisseau s'en va sans le joueur.
    pub(crate) fn close_moving_chests(&mut self) {
        let stale: Vec<PlayerId> = {
            let grids = self.mods.subgrids.borrow();
            self.players
                .iter()
                .filter(|p| {
                    let Some(OpenContainer::Car(car, pos)) = p.open else {
                        return false;
                    };
                    let Some(grid) = grids.get(car).map(std::cell::RefCell::borrow) else {
                        return true;
                    };
                    if chest_at(&grid, pos).is_none() {
                        return true;
                    }
                    if grid.rail.is_some() {
                        return rolling(&grids, car);
                    }
                    let chest = grid.to_world(pos.as_vec3() + Vec3::splat(0.5));
                    crate::player::body(&self.ecs, p.entity)
                        .position
                        .distance(chest)
                        > LEFT_BEHIND
                })
                .map(|p| p.id)
                .collect()
        };
        for id in stale {
            let before = self.players.set_acting(Some(id));
            self.close_menu();
            self.players.set_acting(before);
            self.replies.push((id, ServerMsg::CloseScreen));
        }
    }

    /// Les bras à portée d'une voiture arrêtée : `true` pour un chargement, et les coffres qu'ils
    /// atteignent.
    fn docks(&self) -> BTreeMap<[i32; 3], (bool, Vec<GridPos>)> {
        let grids = self.mods.subgrids.borrow();
        let streamer = self.streamer();
        let mut docks = BTreeMap::new();
        for id in grids.ids() {
            if moving(&grids, id) {
                continue;
            }
            let Some(grid) = grids.get(id).map(std::cell::RefCell::borrow) else {
                continue;
            };
            if grid.rail.is_none() {
                continue;
            }
            let cells: Vec<Vec3> = grid
                .cells()
                .map(|c| grid.to_world(c.as_vec3() + Vec3::splat(0.5)))
                .collect();
            let low = cells.iter().copied().reduce(Vec3::min);
            let high = cells.iter().copied().reduce(Vec3::max);
            let (Some(low), Some(high)) = (low, high) else {
                continue;
            };
            let low = (low - REACH).floor().as_ivec3();
            let high = (high + REACH).floor().as_ivec3();
            for x in low.x..=high.x {
                for y in low.y..=high.y {
                    for z in low.z..=high.z {
                        let pos = IVec3::new(x, y, z);
                        let def = self.registry.def(streamer.world().block(pos));
                        let load = match def.behavior.as_deref() {
                            Some(TRAIN_LOADER) => true,
                            Some(TRAIN_UNLOADER) => false,
                            _ => continue,
                        };
                        let centre = pos.as_vec3() + Vec3::splat(0.5);
                        if cells
                            .iter()
                            .any(|&c| (c - centre).abs().max_element() <= REACH)
                        {
                            let dock = docks
                                .entry(pos.to_array())
                                .or_insert_with(|| (load, Vec::new()));
                            let chests = car_chests(&grid).into_iter();
                            dock.1.extend(chests.map(|c| GridPos::new(id, c)));
                        }
                    }
                }
            }
        }
        docks
    }

    /// De temps en temps : les bras font passer les objets, et signalent quand ils ont fini.
    pub(crate) fn run_docks(&mut self) {
        if !self.sim_step.is_multiple_of(DOCKS) || self.ecs.get_resource::<Railway>().is_none() {
            return;
        }
        let step = self.sim_step;
        let mut active = std::mem::take(&mut self.ecs.resource_mut::<Railway>().dock_animation);
        active.retain(|_, start| step.saturating_sub(*start) < ANIMATION_STEPS);
        let mut finished = HashSet::new();
        for (cell, (load, car)) in self.docks() {
            let pos = IVec3::from_array(cell);
            let beside: Vec<GridPos> = FACINGS.iter().map(|&o| GridPos::world(pos + o)).collect();
            let (from, to) = if load {
                (&beside, &car)
            } else {
                (&car, &beside)
            };
            let mut actions = Vec::new();
            let (moved, feedback) = {
                let subs = self.mods.subgrids.borrow();
                let grids = Grids::with_subgrids(&self.world, &subs);
                let transfer =
                    self.mods
                        .machines
                        .transfer_items(grids, from, to, BATCH, &mut actions);
                let feedback = transfer
                    .as_ref()
                    .filter(|_| !active.contains_key(&pos))
                    .and_then(|event| {
                        let source = transfer_end(&grids, &subs, &self.registry, event.source)?;
                        let target = transfer_end(&grids, &subs, &self.registry, event.target)?;
                        Some(Feedback::DockTransfer {
                            arm: pos,
                            source,
                            target,
                            item: event.item.item.clone(),
                        })
                    });
                (transfer.is_some(), feedback)
            };
            self.apply_machine_actions(actions);
            if let Some(feedback) = feedback {
                active.insert(pos, step);
                let center = pos.as_vec3() + Vec3::splat(0.5);
                self.replies.extend(
                    self.players
                        .iter()
                        .filter(|p| {
                            crate::player::eye(&self.ecs, p.entity, 1.0).distance_squared(center)
                                < ANIMATION_REACH * ANIMATION_REACH
                        })
                        .map(|p| (p.id, ServerMsg::Feedback(feedback.clone()))),
                );
            }
            if !moved {
                finished.insert(pos);
            }
        }
        self.ecs.resource_mut::<Railway>().dock_animation = active;
        // Le signal : allumé quand le travail est fini, éteint sinon (ou si le train est parti).
        let previous = std::mem::take(&mut self.ecs.resource_mut::<Railway>().docked);
        for &pos in finished.difference(&previous) {
            self.streamer_mut().ensure_block_entity(pos);
            self.mods.set_power(pos, 15);
        }
        for &pos in previous.difference(&finished) {
            self.mods.set_power(pos, 0);
        }
        self.ecs.resource_mut::<Railway>().docked = finished;
    }
}
