//! Ce que les machines font au monde et aux objets au sol : casser, récolter, poser, ramasser
//! (demandes des scripts), et les courroies qui prennent ce qui tombe sur elles.

use engine_ecs::Entity;
use engine_mods::ground::GroundItem;
use engine_voxel::{BlockId, GridPos, ToolKind};
use glam::{IVec3, Vec3};

use crate::components::Transform;
use crate::events::{self, BlockBroken};
use crate::player::drops::DroppedItem;
use crate::player::inventory::ItemStack;
use crate::storage::ui::to_engine;

/// Un objet tout juste lâché n'est pas pris par une courroie : le temps de le voir tomber.
const CARRIER_DELAY: f32 = 0.3;
/// De combien regarder sous une pile au sol pour trouver ce qui la porte.
const UNDERFOOT: f32 = 0.05;

/// Le nom d'une pile au sol pour les scripts : son entité, d'un seul nombre.
fn ground_id(entity: Entity) -> u64 {
    u64::from(entity.index) | u64::from(entity.generation) << 32
}

fn ground_entity(id: u64) -> Entity {
    Entity {
        index: id as u32,
        generation: (id >> 32) as u32,
    }
}

impl crate::server::VoxelServer {
    /// Une machine casse ce bloc, s'il est toujours là : le butin d'un joueur qui aurait le bon
    /// outil, au nom de personne (les quêtes le comptent pour tous). L'expérience d'un minerai va
    /// au joueur le plus proche.
    pub(crate) fn mine_by_machine(&mut self, pos: IVec3, block: BlockId, drops_at: IVec3) {
        if self.streamer().world().block(pos) != block {
            return;
        }
        let (tool, xp) = (self.registry.def(block).tool, self.registry.def(block).xp);
        if self.edit_by(pos, BlockId::AIR, None) {
            for stack in self.machine_loot(block, tool) {
                self.drop_at_rest(drops_at, stack);
            }
            self.grant_machine_xp(pos, xp);
        }
    }

    /// Une machine récolte cette plante, si elle est toujours mûre.
    pub(crate) fn harvest_by_machine(&mut self, pos: IVec3, block: BlockId, drops_at: IVec3) {
        if self.streamer().world().block(pos) != block {
            return;
        }
        for stack in self.harvest_loot(pos, block).unwrap_or_default() {
            self.drop_at_rest(drops_at, stack);
        }
    }

    /// Récolte la plante mûre en `pos` et rend ce qu'elle donne ; `None` si elle n'est pas mûre.
    /// Une culture est replantée : une des graines récoltées y passe.
    pub(crate) fn harvest_loot(&mut self, pos: IVec3, block: BlockId) -> Option<Vec<ItemStack>> {
        let left = engine_voxel::regrown(&self.registry, block)?;
        let loot = self.machine_loot(block, None);
        // Un buisson cueilli reste en place : rien à replanter.
        let mut seeds = u32::from(engine_voxel::picked_bush(&self.registry, block).is_none());
        if !self.edit_by(pos, left, None) {
            return None;
        }
        // Une culture moissonnée compte comme cassée, comme sous la main d'un joueur.
        if engine_voxel::picked_bush(&self.registry, block).is_none() {
            events::send(
                &self.ecs,
                BlockBroken {
                    grid: engine_voxel::GridId::WORLD,
                    pos,
                    block,
                    player: None,
                },
            );
        }
        let sprout = self.registry.def(left).key.clone();
        let mut kept = Vec::new();
        for mut stack in loot {
            let plants = self.content.items.get(stack.item).plants.as_ref();
            if seeds > 0 && plants == Some(&sprout) {
                stack.count -= 1;
                seeds = 0;
            }
            if stack.count > 0 {
                kept.push(stack);
            }
        }
        Some(kept)
    }

    /// Une machine pose le bloc d'une case de son inventaire, si rien n'a changé entre-temps et
    /// que personne ne se tient là.
    pub(crate) fn place_by_machine(
        &mut self,
        machine: IVec3,
        slot: usize,
        pos: IVec3,
        look: IVec3,
    ) {
        let block = {
            let streamer = self.streamer();
            let item = streamer
                .block_entity(machine)
                .and_then(|e| {
                    e.caps
                        .as_ref()?
                        .inventory
                        .as_ref()?
                        .slots
                        .get(slot)?
                        .as_ref()
                })
                .and_then(|stack| self.content.items.id(&stack.item));
            item.and_then(|item| {
                let item = self.content.items.get(item);
                engine_voxel::machine_placement(&streamer, &self.registry, item, pos, look)
            })
        };
        let Some(block) = block else {
            return;
        };
        let occupied = self.mob_overlaps(pos)
            || self
                .players
                .iter()
                .any(|p| crate::player::body(&self.ecs, p.entity).overlaps_block(pos));
        if occupied || !self.edit_by(pos, block, None) {
            return;
        }
        self.mark_placed(pos, block, look.as_vec3());
        if let Some(cell) = self
            .streamer_mut()
            .block_entity_mut(machine)
            .and_then(|e| e.caps.as_mut()?.inventory.as_mut()?.slots.get_mut(slot))
            && let Some(stack) = cell
        {
            stack.count -= 1;
            if stack.count == 0 {
                *cell = None;
            }
        }
        self.mods.machines.wake(GridPos::world(machine));
    }

    /// Le butin d'un bloc travaillé par une machine : rien de ce que porte un joueur n'y
    /// compte (enchantements, chance, aspiration).
    pub(crate) fn machine_loot(
        &mut self,
        block: BlockId,
        tool: Option<ToolKind>,
    ) -> Vec<ItemStack> {
        let mut rng = engine_voxel::Rng64::new(self.next_random());
        self.content
            .loot
            .roll(block, tool, true, &self.content.items, &mut rng)
            .into_iter()
            .map(|(item, count)| ItemStack::new(item, count))
            .collect()
    }

    /// Rend des objets dans une case : droit sur la courroie qui s'y trouve (libre, ou chargée
    /// du même objet), sinon posés sans élan, au-dessus du bloc qui l'occupe s'il y a la place.
    pub(crate) fn drop_at_rest(&mut self, pos: IVec3, stack: ItemStack) {
        if self.add_to_carried(pos, stack) || self.put_on_carrier(pos, stack) {
            return;
        }
        let solid = |at| {
            let block = self.streamer().world().block(at);
            self.registry.def(block).solid
        };
        // Nés dans les boîtes d'une courroie occupée, ils passeraient au travers.
        let height = if solid(pos) && !solid(pos + IVec3::Y) {
            1.0
        } else {
            0.4
        };
        let bottom = pos.as_vec3() + Vec3::new(0.5, height, 0.5);
        crate::player::drops::place(&mut self.ecs, stack, bottom);
    }

    /// Ajoute la pile à celle que porte la courroie de cette case, si elle tient dedans.
    fn add_to_carried(&mut self, pos: IVec3, stack: ItemStack) -> bool {
        let stack = to_engine(&self.content.items, stack);
        let item = self.content.items.id(&stack.item);
        let max = item.map_or(0, |id| self.content.items.get(id).max_stack);
        let fits = |carried: &engine_voxel::ItemStack| {
            carried.item == stack.item
                && carried.damage == stack.damage
                && carried.count + stack.count <= max
        };
        let block = self.streamer().world().block(pos);
        let joins = self.registry.def(block).is_carrier()
            && self
                .streamer()
                .block_entity(pos)
                .and_then(engine_voxel::belt_load)
                .is_some_and(fits);
        if !joins {
            return false;
        }
        if let Some(Some(carried)) = self
            .streamer_mut()
            .block_entity_mut(pos)
            .and_then(|e| e.caps.as_mut()?.inventory.as_mut()?.slots.first_mut())
        {
            carried.count += stack.count;
        }
        self.mods.machines.wake(GridPos::world(pos));
        true
    }

    /// Met la pile sur la courroie ou l'établi de cette case, s'il y en a un de libre.
    fn put_on_carrier(&mut self, pos: IVec3, stack: ItemStack) -> bool {
        let free = {
            let streamer = self.streamer();
            let block = streamer.world().block(pos);
            // Lire d'abord : un accès en écriture ferait renvoyer le chunk à chaque pas.
            self.registry.def(block).is_carrier()
                && streamer
                    .block_entity(pos)
                    .is_none_or(|e| engine_voxel::belt_load(e).is_none())
        };
        if !free {
            return false;
        }
        let stack = to_engine(&self.content.items, stack);
        let put = self
            .streamer_mut()
            .block_entity_mut(pos)
            .is_some_and(|e| engine_voxel::belt_put(e, stack).is_ok());
        if put {
            self.mods.machines.wake(GridPos::world(pos));
        }
        put
    }

    /// Les piles neuves au sol, pour les scripts.
    pub(crate) fn ground_items(&self) -> Vec<GroundItem> {
        let mut found = Vec::new();
        self.ecs
            .query::<(&Transform, &DroppedItem)>()
            .for_each(|entity, (transform, dropped)| {
                if dropped.stack.damage == 0 && dropped.stack.count > 0 {
                    found.push(GroundItem {
                        id: ground_id(entity),
                        position: transform.position,
                        item: self.content.items.get(dropped.stack.item).key.clone(),
                        count: dropped.stack.count,
                    });
                }
            });
        found
    }

    /// Retire des exemplaires d'une pile au sol qu'un script a ramassés.
    pub(crate) fn take_drop(&mut self, drop: u64, count: u32) {
        let entity = ground_entity(drop);
        let left = self.ecs.get_mut::<DroppedItem>(entity).map(|mut d| {
            d.stack.count = d.stack.count.saturating_sub(count);
            d.stack.count
        });
        if left == Some(0) {
            self.ecs.despawn(entity);
        }
    }

    /// Les piles au sol qui reposent sur une courroie ou un établi libre y montent.
    pub(crate) fn load_drops_onto_carriers(&mut self) {
        let mut resting = Vec::new();
        self.ecs
            .query::<(&Transform, &DroppedItem)>()
            .for_each(|entity, (transform, dropped)| {
                if dropped.age >= CARRIER_DELAY {
                    resting.push((entity, transform.position, dropped.stack));
                }
            });
        for (entity, position, stack) in resting {
            let pos = (position - Vec3::Y * UNDERFOOT).floor().as_ivec3();
            if self.put_on_carrier(pos, stack) {
                self.ecs.despawn(entity);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::VoxelServer;
    use crate::server::boot::tests::headless;
    use engine_voxel::MachineAction;

    /// Un serveur au monde chargé, et une case libre au-dessus d'une dalle devant le joueur.
    fn stage() -> (VoxelServer, IVec3) {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        // Assez loin pour que le joueur ne ramasse rien.
        let at = feet.floor().as_ivec3() + IVec3::new(5, 3, 0);
        for x in -1..=1 {
            for y in -1..=2 {
                for z in -1..=1 {
                    let key = if y < 0 { "core:stone" } else { "core:air" };
                    let block = server.registry.id(key).unwrap();
                    server.edit(at + IVec3::new(x, y, z), block);
                }
            }
        }
        steps(&mut server, 30);
        (server, at)
    }

    fn steps(server: &mut VoxelServer, count: u32) {
        for _ in 0..count {
            server.fixed_step(1.0 / 60.0);
        }
    }

    fn on_the_ground(server: &VoxelServer, key: &str) -> u32 {
        let found = server.ground_items();
        found
            .iter()
            .filter(|i| i.item == key)
            .map(|i| i.count)
            .sum()
    }

    #[test]
    fn a_machine_mines_a_block_once_and_drops_what_a_good_tool_would() {
        let (mut server, at) = stage();
        let stone = server.registry.id("core:stone").unwrap();
        server.edit(at, stone);
        let before = on_the_ground(&server, "core:cobblestone");
        let mine = MachineAction::MineBlock {
            pos: at,
            block: stone,
            drops_at: at,
        };
        server.apply_machine_actions(vec![mine.clone(), mine]);
        assert!(server.streamer().world().block(at).is_air());
        assert_eq!(on_the_ground(&server, "core:cobblestone"), before + 1);
    }

    #[test]
    fn a_machine_harvest_replants_with_one_of_the_seeds() {
        let (mut server, at) = stage();
        let id = |s: &VoxelServer, k: &str| s.registry.id(k).unwrap();
        let (farmland, ripe, sprout) = (
            id(&server, "core:farmland"),
            id(&server, "core:wheat_3"),
            id(&server, "core:wheat_0"),
        );
        server.edit(at - IVec3::Y, farmland);
        server.edit(at, ripe);
        // Le butin part deux cases plus loin, comme derrière une faucheuse.
        let out = at + IVec3::X;
        let wheat = on_the_ground(&server, "core:wheat");
        let seeds = on_the_ground(&server, "core:seeds");
        let harvest = MachineAction::Harvest {
            pos: at,
            block: ripe,
            drops_at: out,
        };
        server.apply_machine_actions(vec![harvest.clone(), harvest]);
        assert_eq!(server.streamer().world().block(at), sprout);
        assert_eq!(on_the_ground(&server, "core:wheat"), wheat + 1);
        // La table donne de 1 à 3 graines : une est replantée.
        let kept = on_the_ground(&server, "core:seeds") - seeds;
        assert!(kept <= 2, "{kept} graines au sol");
        let found = server.ground_items();
        let spot = out.as_vec3() + Vec3::new(0.5, 0.4, 0.5);
        assert!(found.iter().all(|i| i.position.distance(spot) < 0.1));
    }

    #[test]
    fn what_a_machine_drops_on_a_belt_rides_it() {
        let (mut server, at) = stage();
        let id = |s: &VoxelServer, k: &str| s.registry.id(k).unwrap();
        let (belt, stone) = (id(&server, "mecanique:belt"), id(&server, "core:stone"));
        server.edit(at, belt);
        let mined = at + IVec3::X;
        server.edit(mined, stone);
        // Un bloc sur la courroie : la pile n'a pas la place de tomber dessus.
        server.edit(at + IVec3::Y, stone);
        steps(&mut server, 6);
        server.apply_machine_actions(vec![MachineAction::MineBlock {
            pos: mined,
            block: stone,
            drops_at: at,
        }]);
        steps(&mut server, 90);
        let carried = server.streamer().block_entity(at).and_then(|e| {
            let stack = engine_voxel::belt_load(e)?;
            Some((stack.item.clone(), stack.count))
        });
        assert_eq!(carried, Some(("core:cobblestone".into(), 1)));
    }

    #[test]
    fn a_belt_gathers_what_machines_drop_of_the_same_item() {
        let (mut server, at) = stage();
        let id = |s: &VoxelServer, k: &str| s.registry.id(k).unwrap();
        let (belt, stone) = (id(&server, "mecanique:belt"), id(&server, "core:stone"));
        server.edit(at, belt);
        let mined: Vec<IVec3> = (0..3).map(|y| at + IVec3::new(1, y, 0)).collect();
        for &pos in &mined {
            server.edit(pos, stone);
        }
        steps(&mut server, 6);
        let actions = mined.iter().map(|&pos| MachineAction::MineBlock {
            pos,
            block: stone,
            drops_at: at,
        });
        server.apply_machine_actions(actions.collect());
        let carried = server
            .streamer()
            .block_entity(at)
            .and_then(|e| engine_voxel::belt_load(e).map(|s| s.count));
        assert_eq!(carried, Some(3));
    }

    #[test]
    fn a_machine_places_from_its_slot_only_where_it_can() {
        let (mut server, at) = stage();
        let id = |s: &VoxelServer, k: &str| s.registry.id(k).unwrap();
        let (hand, stone, wheat) = (
            id(&server, "mecanique:hand"),
            id(&server, "core:stone"),
            id(&server, "core:wheat_0"),
        );
        server.edit(at, hand);
        steps(&mut server, 6);
        let seeds = server.content.items.id("core:seeds").unwrap();
        let stack = to_engine(&server.content.items, ItemStack::new(seeds, 2));
        let slot = |s: &VoxelServer| {
            let streamer = s.streamer();
            let caps = streamer.block_entity(at)?.caps.as_ref()?;
            Some(caps.inventory.as_ref()?.slots.first()?.as_ref()?.count)
        };
        server
            .streamer_mut()
            .block_entity_mut(at)
            .and_then(|e| e.caps.as_mut()?.inventory.as_mut())
            .expect("l'inventaire de la main")
            .slots[0] = Some(stack);
        let target = at + IVec3::X;
        let plant = MachineAction::PlaceFrom {
            machine: at,
            slot: 0,
            pos: target,
            look: IVec3::X,
        };
        // Sur la pierre, une graine ne prend pas.
        server.apply_machine_actions(vec![plant.clone()]);
        assert!(server.streamer().world().block(target).is_air());
        assert_eq!(slot(&server), Some(2));
        let farmland = id(&server, "core:farmland");
        assert_ne!(farmland, stone);
        server.edit(target - IVec3::Y, farmland);
        server.apply_machine_actions(vec![plant.clone(), plant]);
        assert_eq!(server.streamer().world().block(target), wheat);
        assert_eq!(slot(&server), Some(1), "une seule graine");
    }

    #[test]
    fn a_driven_pump_draws_water_only_when_its_shaft_turns() {
        let (mut server, at) = stage();
        let id = |s: &VoxelServer, k: &str| s.registry.id(k).unwrap();
        let (pump, water) = (id(&server, "mecanique:pump"), id(&server, "core:water"));
        server.edit(at - IVec3::Y, water);
        server.edit(at, pump);
        let drawn = |s: &VoxelServer| {
            let streamer = s.streamer();
            let caps = streamer.block_entity(at).and_then(|e| e.caps.as_ref());
            caps.map_or(0, |c| c.tanks.iter().map(|t| t.amount).sum::<u32>())
        };
        steps(&mut server, 120);
        assert_eq!(drawn(&server), 0, "à l'arrêt");
        // Une roue à aubes contre elle : de l'eau sur une de ses aubes.
        let wheel = id(&server, "mecanique:water_wheel[axis=x]");
        server.edit(at + IVec3::X + IVec3::Z, id(&server, "core:stone"));
        server.edit(at + IVec3::X, wheel);
        server.edit(at + IVec3::X + IVec3::Y, water);
        steps(&mut server, 120);
        assert!(drawn(&server) > 0, "entraînée");
    }

    #[test]
    fn a_steam_engine_turns_on_water_and_a_lit_hearth_only() {
        let (mut server, at) = stage();
        let id = |s: &VoxelServer, k: &str| s.registry.id(k).unwrap();
        let (hearth, engine) = (
            id(&server, "mecanique:hearth"),
            id(&server, "mecanique:steam_engine"),
        );
        server.edit(at - IVec3::Y, hearth);
        server.edit(at, engine);
        steps(&mut server, 30);
        let coal = server.content.items.id("core:coal").unwrap();
        let fuel = to_engine(&server.content.items, ItemStack::new(coal, 1));
        server
            .streamer_mut()
            .block_entity_mut(at - IVec3::Y)
            .and_then(|e| e.caps.as_mut()?.inventory.as_mut())
            .expect("la case du foyer")
            .slots[0] = Some(fuel);
        let speed = |s: &VoxelServer| {
            let streamer = s.streamer();
            let caps = streamer.block_entity(at).and_then(|e| e.caps.as_ref());
            caps.and_then(|c| c.kinetic.as_ref())
                .map_or(0.0, |k| k.speed)
        };
        steps(&mut server, 90);
        assert_eq!(speed(&server), 0.0, "sans eau");
        let lit = |s: &VoxelServer| {
            let block = s.streamer().world().block(at - IVec3::Y);
            s.registry.def(block).heat > 0
        };
        assert!(!lit(&server), "rien à chauffer");
        let poured = server
            .streamer_mut()
            .block_entity_mut(at)
            .and_then(|e| e.caps.as_mut())
            .map(|c| c.fill(None, "core:water", 500, false));
        assert_eq!(poured, Some(500));
        steps(&mut server, 90);
        assert!(lit(&server));
        assert_eq!(speed(&server), 48.0);
        // 500 millibuckets : dix gorgées, cinq secondes.
        steps(&mut server, 400);
        assert_eq!(speed(&server), 0.0, "à sec");
    }

    #[test]
    fn a_script_takes_part_of_a_stack_then_the_rest() {
        let (mut server, at) = stage();
        let coal = server.content.items.id("core:coal").unwrap();
        server.drop_stack(at, ItemStack::new(coal, 5));
        let drop = server
            .ground_items()
            .into_iter()
            .find(|i| i.item == "core:coal");
        let drop = drop.expect("du charbon au sol").id;
        server.take_drop(drop, 2);
        assert_eq!(on_the_ground(&server, "core:coal"), 3);
        server.take_drop(drop, 3);
        assert_eq!(on_the_ground(&server, "core:coal"), 0);
        // La pile disparue : plus rien à prendre, sans erreur.
        server.take_drop(drop, 1);
    }

    #[test]
    fn a_belt_takes_what_falls_on_it_when_it_is_free() {
        let (mut server, at) = stage();
        let depot = server.registry.id("mecanique:depot");
        // Le jeu de test peut ne charger aucun mod : un bloc porteur du registre suffit.
        let carrier = depot.expect("l'établi de Mécanique");
        server.edit(at, carrier);
        steps(&mut server, 6);
        let coal = server.content.items.id("core:coal").unwrap();
        let stack = ItemStack::new(coal, 4);
        server.drop_stack(at + IVec3::Y, stack);
        server.drop_stack(at + IVec3::Y, stack);
        steps(&mut server, 150);
        let carried = server
            .streamer()
            .block_entity(at)
            .and_then(|e| engine_voxel::belt_load(e).map(|s| s.count));
        assert_eq!(carried, Some(4), "une pile à la fois");
        assert_eq!(on_the_ground(&server, "core:coal"), 4);
    }
}
