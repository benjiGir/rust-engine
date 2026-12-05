//! Le seau, côté jeu : prendre un fluide, le reverser. (Sorti de `main.rs`, qui approche la limite
//! de taille des fichiers.)

use engine_voxel::{Capabilities, ItemId, ItemRegistry};

use crate::player::inventory;
use crate::world::sound_ids as audio;

/// Ce qu'un seau vide puise à un réservoir.
const BUCKET_VOLUME: u32 = 1000;

/// Un seau contre des réservoirs : plein, il y verse ce qui rentre (le reste reste dans le seau) ;
/// vide, il y puise jusqu'à un seau. Rend ce que devient l'objet en main, ou `None` si rien ne
/// bouge.
pub(crate) fn exchange(
    items: &ItemRegistry,
    held: inventory::ItemStack,
    caps: &mut Capabilities,
) -> Option<inventory::ItemStack> {
    let key = items.get(held.item).key.as_str();
    if key == engine_voxel::BUCKET {
        let fluid = caps.tanks.iter().find(|t| t.amount > 0)?.fluid.clone()?;
        let full = items.id(&format!("{fluid}_bucket"))?;
        let taken = caps.drain(None, Some(&fluid), BUCKET_VOLUME, false);
        return (taken > 0).then_some(inventory::ItemStack {
            item: full,
            count: 1,
            damage: taken,
        });
    }
    let fluid = key.strip_suffix("_bucket")?;
    let poured = caps.fill(None, fluid, held.damage, false);
    if poured == 0 {
        return None;
    }
    match held.damage.saturating_sub(poured) {
        0 => items
            .id(engine_voxel::BUCKET)
            .map(|empty| inventory::ItemStack::new(empty, 1)),
        left => Some(inventory::ItemStack {
            damage: left,
            ..held
        }),
    }
}

impl crate::server::VoxelServer {
    // (lot 4b) Méthodes du serveur.
    /// Le seau : vide, il prend le fluide de la première cellule visée ; plein, il le
    /// reverse dans la cellule devant le bloc visé. La quantité transférée est celle de
    /// la cellule (jusqu'à un bloc) : elle est gardée dans l'objet (son champ `damage`).
    pub fn use_bucket(&mut self, item: ItemId) {
        let items = self.content.items.clone();
        let key = items.get(item).key.clone();
        let slot = self.players.me_mut().inventory.selected;
        if key == "core:bucket" {
            // Le long du rayon, la première cellule de fluide.
            let found = {
                let reach = self.players.me().gear.reach();
                let aim = self.aim();
                let streamer = self.streamer();
                (1..(reach * 10.0) as i32)
                    .map(|k| {
                        (aim.eye + aim.forward * (k as f32 * 0.1))
                            .floor()
                            .as_ivec3()
                    })
                    .find(|&p| self.fluids.kind_of(streamer.world().block(p)).is_some())
            };
            let Some(pos) = found else { return };
            let Some((kind, amount)) = self.fluids.take(&mut self.world.borrow_mut(), pos) else {
                return;
            };
            let fluid = self.fluids.kinds()[kind].key.clone();
            let Some(full) = items.id(&format!("{fluid}_bucket")) else {
                return;
            };
            self.players.me_mut().inventory.consume_selected();
            let filled = inventory::ItemStack {
                item: full,
                count: 1,
                damage: amount as u32,
            };
            if self.players.me_mut().inventory.slots[slot].is_none() {
                self.players.me_mut().inventory.slots[slot] = Some(filled);
            } else if self.players.me_mut().inventory.add_stack(filled, &items) > 0 {
                self.drop_stack(pos, filled);
            }
            self.sound(audio::SPLASH);
            self.punch();
        } else {
            let Some(hit) = self.aim().hit else { return };
            let Some(stack) = self.players.me_mut().inventory.selected_stack() else {
                return;
            };
            let fluid_key = key.trim_end_matches("_bucket");
            let Some(kind) = self.fluids.kinds().iter().position(|k| k.key == fluid_key) else {
                return;
            };
            let pos = hit.block_pos + hit.normal;
            let poured =
                self.fluids
                    .pour(&mut self.world.borrow_mut(), pos, kind, stack.damage as i32);
            if poured == 0 {
                return;
            }
            let left = stack.damage as i32 - poured;
            self.players.me_mut().inventory.slots[slot] = Some(if left > 0 {
                inventory::ItemStack {
                    damage: left as u32,
                    ..stack
                }
            } else {
                inventory::ItemStack::new(items.id("core:bucket").unwrap_or(item), 1)
            });
            self.sound(audio::SPLASH);
            self.punch();
        }
    }

    /// Remet en main ce qu'est devenu le seau après un échange avec un réservoir.
    pub(crate) fn keep_bucket(&mut self, next: inventory::ItemStack) {
        let items = self.content.items.clone();
        let inventory = &mut self.players.me_mut().inventory;
        if inventory.selected_stack().is_some_and(|s| s.count > 1) {
            // Une pile de seaux vides : on en use un, le plein va ailleurs.
            inventory.consume_selected();
            inventory.add_stack(next, &items);
        } else {
            let slot = inventory.selected;
            inventory.slots[slot] = Some(next);
        }
        self.sound(audio::SPLASH);
    }
}
