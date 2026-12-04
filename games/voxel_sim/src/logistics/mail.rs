//! Le **courrier par train**. Une boîte à courrier appartient à la gare du panneau le plus proche.
//! Ce qu'on y met part en colis pour la gare choisie, comme à l'emballeuse ; un train arrêté à
//! côté l'emporte dans ses coffres (s'il a un horaire, seulement s'il dessert cette gare), et la
//! boîte de la gare d'arrivée l'en retire.

use engine_voxel::{
    BlockAccess, GridId, Inventory, ItemStack, MAILBOX_RECEIVED, PACKER_OUTPUT, SubGrid,
    container_slots, layout_of, mailbox_has_mail,
};
use glam::{IVec3, Vec3};

use super::address_of;
use crate::railway::cargo::car_chests;
use crate::railway::{Railway, driving};
use crate::server::VoxelServer;
use crate::vehicles::trains::route_of;
use crate::world::sound_ids::MAIL_FLAG_RAISE;

/// Jusqu'où une boîte atteint une voiture arrêtée, d'axe en axe.
const REACH: f32 = 4.0;
/// Jusqu'où elle cherche le panneau de sa gare, en blocs.
pub const STATION_REACH: i32 = 8;
const SOUND: &str = "core:place_soft";

fn same_station(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// Les cases principales d'un coffre à bord, créées au besoin.
fn slots_aboard(grid: &mut SubGrid, chest: IVec3) -> Option<&mut [Option<ItemStack>]> {
    let main = layout_of(grid.registry(), grid.block(chest))?.main_range();
    if grid
        .block_entity(chest)
        .and_then(|e| e.caps.as_ref()?.inventory.as_ref())
        .is_none()
    {
        let size = container_slots(grid.registry(), grid.block(chest))?;
        let mut entity = grid.block_entity(chest).cloned().unwrap_or_default();
        entity.caps_mut().inventory = Some(Inventory::new(size));
        grid.set_block_entity(chest, Some(entity));
    }
    let inventory = grid
        .block_entity_mut(chest)?
        .caps
        .as_mut()?
        .inventory
        .as_mut()?;
    inventory.slots.get_mut(main)
}

/// L'adresse du colis dans cette case, s'il y en a un d'adressé.
fn addressed(slot: Option<&ItemStack>) -> Option<String> {
    address_of(slot?.damage).filter(|a| !a.is_empty())
}

/// Met `stack` dans la première case libre ; le rend s'il n'y en a pas.
fn stow(slots: &mut [Option<ItemStack>], stack: ItemStack) -> Result<(), ItemStack> {
    match slots.iter_mut().find(|s| s.is_none()) {
        Some(free) => {
            *free = Some(stack);
            Ok(())
        }
        None => Err(stack),
    }
}

impl VoxelServer {
    /// La gare d'une boîte : celle du panneau le plus proche, s'il y en a un à portée.
    pub(crate) fn mailbox_station(&self, pos: IVec3) -> Option<String> {
        let railway = self.ecs.get_resource::<Railway>()?;
        railway
            .atlas
            .halts()
            .filter(|(halt, _)| (*halt - pos).abs().max_element() <= STATION_REACH)
            .min_by_key(|(halt, _)| ((*halt - pos).length_squared(), halt.to_array()))
            .map(|(_, name)| name.to_string())
    }

    /// Les trains arrêtés qu'atteint la boîte en `pos` : une voiture de chacun.
    fn trains_beside(&self, pos: IVec3) -> Vec<GridId> {
        let subs = self.mods.subgrids.borrow();
        let center = pos.as_vec3() + Vec3::splat(0.5);
        let mut found: Vec<GridId> = Vec::new();
        let mut ids = subs.ids();
        ids.sort_unstable_by_key(|id| id.0);
        for id in ids {
            let near = subs.get(id).is_some_and(|g| {
                let grid = g.borrow();
                grid.rail.is_some()
                    && grid.cells().any(|c| {
                        let at = grid.to_world(c.as_vec3() + Vec3::splat(0.5));
                        (at - center).abs().max_element() <= REACH
                    })
            });
            if !near {
                continue;
            }
            let train = driving::train_of(&subs, id);
            if driving::train_speed(&subs, &train) == 0.0
                && !found.iter().any(|&other| train.place_of(other).is_some())
            {
                found.push(id);
            }
        }
        found
    }

    /// Les gares que dessert le train de `car` (`None` : sans horaire, il va où on le mène).
    fn served_by(&self, car: GridId) -> Option<Vec<String>> {
        let holder = self.timetable_of(car)?;
        let railway = self.ecs.get_resource::<Railway>()?;
        let sheet = &railway.timetables.get(&holder.0)?.sheet;
        Some(
            route_of(sheet.damage)
                .stops
                .into_iter()
                .map(|s| s.station)
                .collect(),
        )
    }

    /// L'échange entre la boîte en `pos` et les trains arrêtés à côté.
    pub(super) fn exchange_mail(&mut self, pos: IVec3) {
        let Some(station) = self.mailbox_station(pos) else {
            return;
        };
        let Some(mut post) = self
            .slots_at(pos)
            .filter(|s| s.len() >= MAILBOX_RECEIVED.end)
        else {
            return;
        };
        let before = post.clone();
        // Un colis pour la gare même n'a pas besoin de train.
        if addressed(post[PACKER_OUTPUT].as_ref()).is_some_and(|a| same_station(&a, &station))
            && let Some(parcel) = post[PACKER_OUTPUT].take()
            && let Err(back) = stow(&mut post[MAILBOX_RECEIVED], parcel)
        {
            post[PACKER_OUTPUT] = Some(back);
        }
        for car in self.trains_beside(pos) {
            let served = self.served_by(car);
            let shared = self.mods.subgrids.clone();
            let subs = shared.borrow();
            for (id, _) in driving::train_of(&subs, car).cars {
                let Some(cell) = subs.get(id) else { continue };
                let chests = car_chests(&cell.borrow());
                for chest in chests {
                    let mut grid = cell.borrow_mut();
                    // Ne toucher qu'à un coffre qui change : une écriture le fait renvoyer.
                    let arrived = grid
                        .block_entity(chest)
                        .and_then(|e| e.caps.as_ref()?.inventory.as_ref())
                        .is_some_and(|i| {
                            i.slots.iter().any(|s| {
                                addressed(s.as_ref()).is_some_and(|a| same_station(&a, &station))
                            })
                        });
                    if arrived
                        && post[MAILBOX_RECEIVED].iter().any(Option::is_none)
                        && let Some(slots) = slots_aboard(&mut grid, chest)
                    {
                        for slot in slots {
                            let ours = addressed(slot.as_ref())
                                .is_some_and(|a| same_station(&a, &station));
                            if ours
                                && let Some(parcel) = slot.take()
                                && let Err(back) = stow(&mut post[MAILBOX_RECEIVED], parcel)
                            {
                                *slot = Some(back);
                            }
                        }
                    }
                    let leaving = addressed(post[PACKER_OUTPUT].as_ref()).is_some_and(|address| {
                        !same_station(&address, &station)
                            && served
                                .as_ref()
                                .is_none_or(|stops| stops.iter().any(|s| same_station(s, &address)))
                    });
                    if leaving
                        && let Some(slots) = slots_aboard(&mut grid, chest)
                        && slots.iter().any(Option::is_none)
                        && let Some(parcel) = post[PACKER_OUTPUT].take()
                        && let Err(back) = stow(slots, parcel)
                    {
                        post[PACKER_OUTPUT] = Some(back);
                    }
                }
            }
        }
        if post != before {
            let raised = mailbox_has_mail(&post) && !mailbox_has_mail(&before);
            if self
                .with_slots(pos, |inventory| inventory.slots = post)
                .is_some()
            {
                let sound = if raised { MAIL_FLAG_RAISE } else { SOUND };
                self.sound_at(sound, pos.as_vec3() + Vec3::splat(0.5));
            }
        }
    }
}
