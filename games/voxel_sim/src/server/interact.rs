//! La part serveur de `client/interact.rs` : ses méthodes sur `VoxelServer` (voir le lot 8 du plan
//! multijoueur ; la fenêtre reste dans `client/interact.rs`).

use crate::mobs::MobRegistry;
use crate::storage::ui::{to_engine, to_game};
use crate::{components, mobs::breeding, player::inventory};
use glam::IVec3;

impl crate::server::VoxelServer {
    // (lot 4b) Méthodes du serveur.
    /// Un clic droit sur un levier, un bouton ou un répéteur.
    pub fn use_machine(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        // Les circuits du jeu, et les machines des mods (leur script décide s'il prend le clic).
        let behavior = self.registry.def(block).behavior.as_deref();
        let clickable = match behavior {
            Some("core:lever" | "core:button" | "core:repeater") => true,
            Some(b) => !b.starts_with("core:"),
            None => false,
        };
        if !clickable {
            return false;
        }
        // Le script voit le joueur de ce clic : son regard, l'objet qu'il tient.
        let snapshot = self.player_snapshot();
        self.mods.set_player(snapshot);
        let (used, actions) = self.mods.use_block(hit.block_pos);
        // Le script peut ouvrir son menu, mais seulement en réponse à ce clic.
        self.allow_mod_menu = true;
        self.apply_machine_actions(actions);
        self.allow_mod_menu = false;
        if used {
            self.punch();
            self.sound("core:place_hard");
        }
        used
    }

    /// Un clic droit sur une courroie ou un établi de pose : à main vide, on reprend la pile
    /// portée ; sur son dessus, la pile en main s'y pose si la place est libre. Sinon le clic continue (poser un bloc
    /// contre elle, par exemple).
    pub fn use_belt(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let pos = hit.block_pos;
        let block = self.streamer().world().block(pos);
        if !self.registry.def(block).is_carrier() {
            return false;
        }
        let items = self.content.items.clone();
        let Some(carried) = self
            .streamer()
            .block_entity(pos)
            .map(|e| engine_voxel::belt_load(e).cloned())
        else {
            return false;
        };
        let held = self.players.me().inventory.selected_stack();
        match (held, carried) {
            (None, Some(carried)) => {
                // Un objet inconnu (mod absent) reste sur la courroie.
                let Some(stack) = to_game(&items, &carried) else {
                    return false;
                };
                let left = self.players.me_mut().inventory.add_stack(stack, &items);
                if left == stack.count {
                    return false;
                }
                if let Some(entity) = self.streamer_mut().block_entity_mut(pos) {
                    if left == 0 {
                        engine_voxel::belt_take(entity);
                    } else if let Some(inventory) =
                        entity.caps.as_mut().and_then(|c| c.inventory.as_mut())
                        && let Some(Some(rest)) = inventory.slots.first_mut()
                    {
                        rest.count = left;
                    }
                }
            }
            (Some(held), None) => {
                // Une courroie ou un établi en main se pose contre, au lieu d'être porté.
                let extends = items
                    .get(held.item)
                    .block
                    .is_some_and(|b| self.registry.def(b).is_carrier());
                if hit.normal != IVec3::Y || extends {
                    return false;
                }
                let stack = to_engine(&items, held);
                let put = self
                    .streamer_mut()
                    .block_entity_mut(pos)
                    .is_some_and(|e| engine_voxel::belt_put(e, stack).is_ok());
                if !put {
                    return false;
                }
                let inventory = &mut self.players.me_mut().inventory;
                let selected = inventory.selected;
                inventory.slots[selected] = None;
            }
            _ => return false,
        }
        self.mods.machines.wake(engine_voxel::GridPos::world(pos));
        self.punch();
        self.sound("core:place_hard");
        true
    }

    /// Un clic droit sur une trémie, une goulotte ou un tunnel : l'objet en main devient son filtre (il
    /// reste en main) ; à main vide, le filtre est retiré.
    pub fn use_filter(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let pos = hit.block_pos;
        let block = self.streamer().world().block(pos);
        if !self.registry.def(block).is_mover() {
            return false;
        }
        let held = self.players.me().inventory.selected_stack();
        let items = self.content.items.clone();
        // Un colis adressé en main : le filtre retient son adresse, pas l'objet « colis ».
        let address = held
            .and_then(|s| crate::logistics::address_of(s.damage))
            .filter(|a| !a.is_empty())
            .map(|a| format!("@{a}"));
        let wanted = address
            .as_deref()
            .or_else(|| held.map(|s| items.get(s.item).key.as_str()));
        let entity = self.streamer().block_entity(pos).cloned();
        if entity.as_ref().and_then(engine_voxel::mover_filter) == wanted {
            // Rien à changer : à main vide sans filtre, ou l'objet déjà noté.
            return wanted.is_some();
        }
        let mut entity = entity.unwrap_or_default();
        engine_voxel::set_mover_filter(&mut entity, wanted);
        if !self.streamer_mut().set_block_entity(pos, Some(entity)) {
            return false;
        }
        match (held, address.as_deref().and_then(|a| a.strip_prefix('@'))) {
            (_, Some(address)) => self.toast(&format!("Filtre : colis pour « {address} »")),
            (Some(s), None) => self.toast(&format!("Filtre : {}", items.get(s.item).name)),
            (None, None) => self.toast("Filtre retiré"),
        }
        self.mods.machines.wake(engine_voxel::GridPos::world(pos));
        self.punch();
        self.sound("core:place_hard");
        true
    }

    /// Une fiole vide, face à de l'eau : elle se remplit.
    pub fn fill_flask(&mut self, flask: engine_voxel::ItemId) {
        let items = self.content.items.clone();
        let Some(full) = items.id("core:water_flask") else {
            return;
        };
        let aim = self.aim();
        let water = {
            let streamer = self.streamer();
            (1..(self.players.me().gear.reach() * 10.0) as i32)
                .map(|k| {
                    (aim.eye + aim.forward * (k as f32 * 0.1))
                        .floor()
                        .as_ivec3()
                })
                .find(|&p| self.fluids.kind_of(streamer.world().block(p)).is_some())
        };
        let Some(pos) = water else { return };
        if self.players.me_mut().inventory.selected_item() != Some(flask) {
            return;
        }
        self.players.me_mut().inventory.consume_selected();
        let left = self
            .players
            .me_mut()
            .inventory
            .add_stack(inventory::ItemStack::new(full, 1), &items);
        if left > 0 {
            self.drop_stack(pos, inventory::ItemStack::new(full, left));
        }
        self.sound(crate::world::sound_ids::SPLASH);
        self.punch();
    }

    /// Une houe en main, clic droit sur de l'herbe ou de la terre dégagée : on laboure.
    /// Renvoie `true` si le sol a été labouré.
    pub fn use_hoe(&mut self) -> bool {
        if !self
            .held_tool()
            .is_some_and(|t| t.kind == engine_voxel::ToolKind::Hoe)
        {
            return false;
        }
        let Some(hit) = self.aim().hit else {
            return false;
        };
        // On ne laboure que par le dessus du bloc.
        if hit.normal != IVec3::Y {
            return false;
        }
        let farmland = engine_voxel::tilled(self.streamer().world(), &self.registry, hit.block_pos);
        let Some(farmland) = farmland else {
            return false;
        };
        if !self.edit(hit.block_pos, farmland) {
            return false;
        }
        self.wear_held();
        self.punch();
        self.sound("core:place_soft");
        true
    }

    /// Un clic droit sur un buisson à baies mûr : on cueille ses baies (son butin de buisson mûr), et
    /// il retombe d'un stade pour en refaire.
    pub fn pick_berries(&mut self) -> bool {
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        let Some(picked) = engine_voxel::picked_bush(&self.registry, block) else {
            return false;
        };
        if !self.edit(hit.block_pos, picked) {
            return false;
        }
        self.drop_loot(hit.block_pos, block, None, true);
        self.punch();
        self.sound("core:break_soft");
        true
    }

    /// L'engrais en main, clic droit sur une culture : elle avance de deux stades.
    pub fn use_fertilizer(&mut self) -> bool {
        let Some(item) = self.players.me_mut().inventory.selected_item() else {
            return false;
        };
        if self.content.items.get(item).key != "core:fertilizer" {
            return false;
        }
        let Some(hit) = self.aim().hit else {
            return false;
        };
        let block = self.streamer().world().block(hit.block_pos);
        let Some(next) = engine_voxel::fertilized(&self.registry, block) else {
            return false;
        };
        if !self.edit(hit.block_pos, next) {
            return false;
        }
        self.players.me_mut().inventory.consume_selected();
        self.punch();
        self.sound("core:place_soft");
        true
    }

    /// Un clic droit sur un habitant : l'écran d'échange.
    pub fn trade_with_villager(&mut self) -> bool {
        let Some(mob) = self.aim().mob else {
            return false;
        };
        let key = self.mob_key(mob);
        if !key.as_deref().is_some_and(|k| self.trades.trades(k)) {
            return false;
        }
        let Some(id) = self
            .ecs
            .get::<crate::net::entities::NetId>(mob)
            .map(|id| *id)
        else {
            return false;
        };
        self.open_screen(crate::server::screens::Screen::Trade(id));
        true
    }

    /// Maj + clic droit avec un conduit : poser contre une machine sans ouvrir son menu.
    pub fn place_conduit_first(&mut self) -> bool {
        // Un sac à dos en main : Maj + clic droit le pose au sol (voir
        // `storage/backpack_block.rs`).
        if self.place_backpack() {
            return true;
        }
        let Some(block) = self
            .players
            .me_mut()
            .inventory
            .selected_item()
            .and_then(|item| self.content.items.get(item).block)
        else {
            return false;
        };
        if self.registry.def(block).connections.is_none() {
            return false;
        }
        self.place_at_target();
        true
    }

    /// L'identifiant d'une créature (`core:farmer`).
    pub fn mob_key(&self, mob: engine_ecs::Entity) -> Option<String> {
        let kind = self.ecs.get::<components::Mob>(mob)?.kind;
        self.ecs
            .resource::<std::sync::Arc<MobRegistry>>()
            .get(kind)
            .map(|d| d.key.clone())
    }

    /// Clic droit sur un cheval : l'apprivoiser (il se cabre jusqu'à accepter), lui poser une selle
    /// (`core:saddle` en main), puis le monter. Tout se joue ici, sur le serveur (voir
    /// `mobs/mounts.rs`).
    pub fn use_mount(&mut self) -> bool {
        use crate::mobs::mounts::{self, Mounting};
        let Some(horse) = self.aim().mob else {
            return false;
        };
        if mounts::def_of(&self.ecs, horse).is_none() {
            return false;
        }
        let held = self
            .players
            .me_mut()
            .inventory
            .selected_item()
            .map(|item| self.content.items.get(item).key.clone());
        let saddle = held.as_deref() == Some("core:saddle");
        let rider = self.players.entity();
        match mounts::try_mount(&mut self.ecs, rider, horse, saddle) {
            Mounting::NotAMount => return false,
            Mounting::Mounted => self.sound("core:place_soft"),
            Mounting::Bucked { .. } => {
                // Jeté à terre, loin du cheval.
                let at = crate::player::body(&self.ecs, rider).position;
                let from = self
                    .ecs
                    .get::<components::Transform>(horse)
                    .map_or(at, |t| t.position);
                let away = glam::Vec3::new(at.x - from.x, 0.0, at.z - from.z).normalize_or_zero();
                self.push_player(5.0, away * 5.0);
                self.toast("Le cheval se cabre et te jette à terre. Insiste !");
                self.sound("core:break_soft");
            }
            Mounting::Tamed => {
                self.toast("Le cheval t'accepte. Il lui faut une selle.");
                self.sound("core:place_soft");
            }
            Mounting::Saddled => {
                self.players.me_mut().inventory.consume_selected();
                self.toast("Selle posée : tu peux le monter (Maj pour descendre).");
                self.sound("core:place_soft");
            }
            Mounting::NeedsSaddle => self.toast("Il lui faut une selle."),
            Mounting::TooYoung => self.toast("Ce poulain est trop jeune pour être monté."),
            Mounting::Taken => self.toast("Quelqu'un le monte déjà."),
        }
        self.punch();
        true
    }

    /// Clic droit sur un chat ou un chien : un aliment qu'il aime l'apprivoise (parfois), et un
    /// clic à vide sur le sien le fait asseoir ou se relever (voir `mobs/pets.rs`).
    pub fn use_pet(&mut self) -> bool {
        use crate::mobs::pets::{self, Outcome};
        let Some(mob) = self.aim().mob else {
            return false;
        };
        let held = self
            .players
            .me_mut()
            .inventory
            .selected_item()
            .map(|item| self.content.items.get(item).key.clone());
        let roll = engine_voxel::Rng64::new(self.next_random()).next_f32();
        let player = self.players.entity();
        match pets::interact(&mut self.ecs, player, mob, held.as_deref(), roll) {
            Outcome::Ignored => return false,
            Outcome::Refused => {
                self.players.me_mut().inventory.consume_selected();
                self.toast("Il renifle l'offrande, mais se méfie encore.");
                self.sound("core:place_soft");
            }
            Outcome::Tamed => {
                self.players.me_mut().inventory.consume_selected();
                self.toast("Il te fait confiance : c'est ton compagnon.");
                self.sound("core:place_soft");
            }
            Outcome::Sat => self.toast("Il reste assis."),
            Outcome::Stood => self.toast("Il te suit de nouveau."),
        }
        self.punch();
        true
    }

    /// Un aliment en main, clic droit sur un animal qui l'aime : il entre en rut.
    pub fn feed_mob(&mut self) -> bool {
        let Some(item) = self.players.me_mut().inventory.selected_item() else {
            return false;
        };
        let Some(mob) = self.aim().mob else {
            return false;
        };
        let key = self.content.items.get(item).key.clone();
        if !breeding::feed(&mut self.ecs, mob, &key) {
            return false;
        }
        self.players.me_mut().inventory.consume_selected();
        self.punch();
        self.sound("core:place_soft");
        true
    }

    /// Des cisailles en main, clic droit sur un animal à toison (mouton, alpaga) : on le tond. La
    /// laine, de la couleur de l'animal, tombe à ses pieds ; elle repousse quand il a brouté.
    pub fn shear_mob(&mut self) -> bool {
        let Some(mob) = self.aim().mob else {
            return false;
        };
        if self
            .held_tool()
            .is_none_or(|t| t.kind != engine_voxel::ToolKind::Shears)
        {
            return false;
        }
        let roll = engine_voxel::Rng64::new(self.next_random()).next_f32();
        let Some((key, count)) = crate::mobs::fleece::shear(&mut self.ecs, mob, roll) else {
            return false;
        };
        let at = self
            .ecs
            .get::<components::Transform>(mob)
            .map_or(glam::Vec3::ZERO, |t| t.position);
        match self.content.items.id(&key) {
            Some(item) => self.give_loot(
                at.floor().as_ivec3(),
                crate::player::inventory::ItemStack::new(item, count),
                true,
            ),
            None => log::warn!("tonte : objet « {key} » inconnu"),
        }
        self.wear_held();
        self.punch();
        self.sound("core:break_soft");
        true
    }

    /// Rend des points de vie, sans dépasser le maximum.
    pub fn heal(&mut self, amount: f32) {
        if let Some(mut health) = self
            .ecs
            .get_mut::<components::Health>(self.players.entity())
        {
            health.current = (health.current + amount).min(health.max);
        }
    }
}
