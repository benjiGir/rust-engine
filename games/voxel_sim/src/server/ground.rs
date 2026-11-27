//! Ce que les machines font au monde et aux objets au sol : casser un bloc, ramasser une pile
//! (demandes des scripts), et les courroies qui prennent ce qui tombe sur elles.

use engine_ecs::Entity;
use engine_mods::ground::GroundItem;
use engine_voxel::{BlockId, GridPos};
use glam::{IVec3, Vec3};

use crate::components::Transform;
use crate::player::drops::DroppedItem;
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
    /// outil, sans expérience ni usure, et au nom de personne.
    pub(crate) fn mine_by_machine(&mut self, pos: IVec3, block: BlockId) {
        if self.streamer().world().block(pos) != block {
            return;
        }
        let tool = self.registry.def(block).tool;
        if self.edit_by(pos, BlockId::AIR, None) {
            self.drop_loot(pos, block, tool, true);
        }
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
            let free = {
                let streamer = self.streamer();
                let block = streamer.world().block(pos);
                // Lire d'abord : un accès en écriture ferait renvoyer le chunk à chaque pas.
                self.registry.def(block).is_carrier()
                    && streamer
                        .block_entity(pos)
                        .is_some_and(|e| engine_voxel::belt_load(e).is_none())
            };
            if !free {
                continue;
            }
            let stack = to_engine(&self.content.items, stack);
            let put = self
                .streamer_mut()
                .block_entity_mut(pos)
                .is_some_and(|e| engine_voxel::belt_put(e, stack).is_ok());
            if put {
                self.ecs.despawn(entity);
                self.mods.machines.wake(GridPos::world(pos));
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
        };
        server.apply_machine_actions(vec![mine.clone(), mine]);
        assert!(server.streamer().world().block(at).is_air());
        assert_eq!(on_the_ground(&server, "core:cobblestone"), before + 1);
    }

    #[test]
    fn a_script_takes_part_of_a_stack_then_the_rest() {
        let (mut server, at) = stage();
        let coal = server.content.items.id("core:coal").unwrap();
        server.drop_stack(at, crate::player::inventory::ItemStack::new(coal, 5));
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
        let stack = crate::player::inventory::ItemStack::new(coal, 4);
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
