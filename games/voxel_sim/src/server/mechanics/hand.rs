//! Ce qu'une machine fait **comme un joueur** : se servir d'un outil ou d'un objet (la main
//! mécanique), échanger ce qu'elle tient avec celui qui clique, et rendre au joueur d'à côté
//! l'expérience des minerais qu'elle casse.

use engine_ecs::Entity;
use engine_voxel::{BlockId, GridPos, MachineUse, ToolKind};
use glam::{IVec3, Vec3};

use crate::components::{self, Collider, Transform};
use crate::mobs::breeding;
use crate::player::inventory::{ItemStack, wear_stack};
use crate::server::VoxelServer;
use crate::storage::ui::{to_engine, to_game};
use crate::world::sound_ids as audio;

/// La portée à laquelle l'expérience d'une machine rejoint un joueur, en blocs.
const XP_REACH: f32 = 16.0;

impl VoxelServer {
    /// L'expérience d'un minerai cassé par une machine : au joueur le plus proche, s'il y en a
    /// un à portée.
    pub(crate) fn grant_machine_xp(&mut self, pos: IVec3, range: (u32, u32)) {
        if range.1 == 0 {
            return;
        }
        let centre = pos.as_vec3() + Vec3::splat(0.5);
        let nearest = self
            .players
            .iter()
            .map(|p| {
                let body = crate::player::body(&self.ecs, p.entity);
                (body.position.distance(centre), p.id)
            })
            .filter(|&(distance, _)| distance <= XP_REACH)
            .min_by(|a, b| a.0.total_cmp(&b.0));
        let Some((_, who)) = nearest else {
            return;
        };
        let points = self.roll_range(range);
        let before = self.players.set_acting(Some(who));
        self.grant_xp(points);
        self.players.set_acting(before);
    }

    /// La pile d'une case de l'inventaire d'un bloc ; `None` : vide, absente ou d'un objet
    /// inconnu.
    fn machine_slot(&self, machine: IVec3, slot: usize) -> Option<ItemStack> {
        let streamer = self.streamer();
        let caps = streamer.block_entity(machine)?.caps.as_ref()?;
        let stack = caps.inventory.as_ref()?.slots.get(slot)?.as_ref()?;
        to_game(&self.content.items, stack)
    }

    fn set_machine_slot(&mut self, machine: IVec3, slot: usize, stack: Option<ItemStack>) {
        let stack = stack
            .filter(|s| s.count > 0)
            .map(|s| to_engine(&self.content.items, s));
        if let Some(cell) = self
            .streamer_mut()
            .block_entity_mut(machine)
            .and_then(|e| e.caps.as_mut()?.inventory.as_mut()?.slots.get_mut(slot))
        {
            *cell = stack;
        }
        self.mods.machines.wake(GridPos::world(machine));
    }

    /// L'outil de la case s'use d'un point.
    fn wear_machine(&mut self, machine: IVec3, slot: usize) {
        let mut held = self.machine_slot(machine, slot);
        let roll = engine_voxel::Rng64::new(self.next_random()).next_f32();
        if wear_stack(&mut held, &self.content.items, roll) {
            self.sound_at("core:break_glass", machine.as_vec3() + Vec3::splat(0.5));
        }
        self.set_machine_slot(machine, slot, held);
    }

    /// Un exemplaire de la pile de la case est dépensé.
    fn spend_machine(&mut self, machine: IVec3, slot: usize) {
        if let Some(mut held) = self.machine_slot(machine, slot) {
            held.count = held.count.saturating_sub(1);
            self.set_machine_slot(machine, slot, Some(held));
        }
    }

    /// Une machine se sert de l'objet de sa case `slot` sur la case `front`, si c'est toujours
    /// possible.
    pub(crate) fn use_by_machine(
        &mut self,
        machine: IVec3,
        slot: usize,
        front: IVec3,
        look: IVec3,
    ) {
        let Some(held) = self.machine_slot(machine, slot) else {
            return;
        };
        let items = self.content.items.clone();
        let found = {
            let streamer = self.streamer();
            let item = items.get(held.item);
            engine_voxel::machine_use(&streamer, &self.registry, item, front, look)
        };
        let Some(found) = found else {
            return;
        };
        // Derrière la machine : là où tombe ce qu'elle obtient.
        let out = machine - look;
        let spot = found.target(front).as_vec3() + Vec3::splat(0.5);
        match found {
            MachineUse::Place(_) => self.place_by_machine(machine, slot, front, look),
            MachineUse::Mine { pos, block, .. } => {
                let tool = items.get(held.item).tool.map(|t| t.kind);
                let xp = self.registry.def(block).xp;
                if self.edit_by(pos, BlockId::AIR, None) {
                    for stack in self.machine_loot(block, tool) {
                        self.drop_at_rest(out, stack);
                    }
                    self.grant_machine_xp(pos, xp);
                    if self.registry.def(block).hardness > 0.0 {
                        self.wear_machine(machine, slot);
                    }
                }
            }
            MachineUse::Till { pos, farmland } => {
                if self.edit_by(pos, farmland, None) {
                    self.wear_machine(machine, slot);
                    self.sound_at("core:place_soft", spot);
                }
            }
            MachineUse::Fertilize { pos, next } => {
                if self.edit_by(pos, next, None) {
                    self.spend_machine(machine, slot);
                    self.sound_at("core:place_soft", spot);
                }
            }
            MachineUse::Scoop { pos } => self.scoop_by_machine(machine, slot, pos, out),
            MachineUse::Pour { pos, fluid } => {
                let key = self.registry.def(fluid).key.clone();
                let Some(kind) = self.fluids.kinds().iter().position(|k| k.key == key) else {
                    return;
                };
                let amount = held.damage as i32;
                let poured = self
                    .fluids
                    .pour(&mut self.world.borrow_mut(), pos, kind, amount);
                if poured == 0 {
                    return;
                }
                let left = if poured < amount {
                    Some(ItemStack {
                        damage: (amount - poured) as u32,
                        ..held
                    })
                } else {
                    items
                        .id(engine_voxel::BUCKET)
                        .map(|empty| ItemStack::new(empty, 1))
                };
                self.set_machine_slot(machine, slot, left);
                self.sound_at(audio::SPLASH, spot);
            }
            MachineUse::Creature => self.tend_by_machine(machine, slot, front, look, out),
        }
    }

    fn scoop_by_machine(&mut self, machine: IVec3, slot: usize, pos: IVec3, out: IVec3) {
        let Some(mut held) = self.machine_slot(machine, slot) else {
            return;
        };
        let items = self.content.items.clone();
        let fluid = {
            let block = self.streamer().world().block(pos);
            self.registry.def(block).fluid.clone()
        };
        // Le seau plein doit exister avant de prendre quoi que ce soit.
        let known = fluid.and_then(|f| items.id(&format!("{f}_bucket")));
        if known.is_none() {
            return;
        }
        let Some((kind, amount)) = self.fluids.take(&mut self.world.borrow_mut(), pos) else {
            return;
        };
        let key = self.fluids.kinds()[kind].key.clone();
        let Some(full) = items.id(&format!("{key}_bucket")) else {
            return;
        };
        let filled = ItemStack {
            item: full,
            count: 1,
            damage: amount as u32,
        };
        held.count = held.count.saturating_sub(1);
        if held.count == 0 {
            self.set_machine_slot(machine, slot, Some(filled));
        } else {
            self.set_machine_slot(machine, slot, Some(held));
            self.drop_at_rest(out, filled);
        }
        self.sound_at(audio::SPLASH, pos.as_vec3() + Vec3::splat(0.5));
    }

    /// La créature qui se tient dans cette case.
    fn mob_in(&self, pos: IVec3) -> Option<Entity> {
        let mut found = None;
        self.ecs
            .query::<(&Transform, &Collider, &components::Mob)>()
            .for_each(|entity, (transform, collider, _)| {
                let body = engine_voxel::PlayerBody::with_size(
                    transform.position,
                    collider.width,
                    collider.height,
                );
                if found.is_none() && body.overlaps_block(pos) {
                    found = Some(entity);
                }
            });
        found
    }

    /// Tondre, nourrir ou frapper la créature devant la machine.
    fn tend_by_machine(
        &mut self,
        machine: IVec3,
        slot: usize,
        front: IVec3,
        look: IVec3,
        out: IVec3,
    ) {
        let (Some(mob), Some(held)) = (self.mob_in(front), self.machine_slot(machine, slot)) else {
            return;
        };
        let items = self.content.items.clone();
        let item = items.get(held.item);
        match item.tool {
            Some(tool) if tool.kind == ToolKind::Shears => {
                let roll = engine_voxel::Rng64::new(self.next_random()).next_f32();
                let Some((key, count)) = crate::mobs::fleece::shear(&mut self.ecs, mob, roll)
                else {
                    return;
                };
                if let Some(wool) = items.id(&key) {
                    self.drop_at_rest(out, ItemStack::new(wool, count));
                }
                self.wear_machine(machine, slot);
            }
            Some(tool) if tool.kind == ToolKind::Sword => {
                if crate::mobs::damage_mob(&mut self.ecs, mob, tool.damage, look.as_vec3()) {
                    self.wear_machine(machine, slot);
                }
            }
            _ => {
                if breeding::feed(&mut self.ecs, mob, &item.key) {
                    self.spend_machine(machine, slot);
                }
            }
        }
    }

    /// Le joueur du clic échange ce qu'il tient avec la case `slot` du bloc en `pos`.
    pub(crate) fn exchange_held(&mut self, pos: IVec3, slot: usize) {
        let has = {
            let streamer = self.streamer();
            streamer
                .block_entity(pos)
                .and_then(|e| e.caps.as_ref()?.inventory.as_ref()?.slots.get(slot))
                .cloned()
        };
        let Some(there) = has else {
            return;
        };
        // Un objet inconnu (mod absent) reste où il est.
        let taken = match &there {
            Some(stack) => match to_game(&self.content.items, stack) {
                Some(stack) => Some(stack),
                None => return,
            },
            None => None,
        };
        let selected = self.players.me().inventory.selected;
        let given = std::mem::replace(&mut self.players.me_mut().inventory.slots[selected], taken);
        self.set_machine_slot(pos, slot, given);
    }
}

#[cfg(test)]
mod tests;
