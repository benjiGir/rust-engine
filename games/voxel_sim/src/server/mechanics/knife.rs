//! La **lame** : un clic droit sur la pile d'une courroie ou d'un établi de pose (la planche à
//! découper) lui applique une recette du type que porte l'objet en main (`blade:`). La pile se
//! travaille d'un coup, et la lame s'use d'un point par objet.

use engine_voxel::{GridPos, ItemId};
use glam::IVec3;

use crate::server::VoxelServer;

impl VoxelServer {
    /// `false` : pas de lame en main, ou rien à découper là.
    pub fn use_blade(&mut self) -> bool {
        let Some(item) = self.players.me().inventory.selected_item() else {
            return false;
        };
        let Some(kind) = self.content.items.get(item).blade.clone() else {
            return false;
        };
        let Some(pos) = self.aim().hit.map(|h| h.block_pos) else {
            return false;
        };
        if !self.cut(pos, &kind) {
            return false;
        }
        self.punch();
        true
    }

    /// Découpe la pile du support en `pos` ; la lame est l'objet en main.
    fn cut(&mut self, pos: IVec3, kind: &str) -> bool {
        let block = self.streamer().world().block(pos);
        if !self.registry.def(block).is_carrier() {
            return false;
        }
        let Some(load) = self
            .streamer()
            .block_entity(pos)
            .and_then(|e| engine_voxel::belt_load(e).cloned())
        else {
            return false;
        };
        // Un objet usé ou en cours d'assemblage ne se découpe pas.
        let Some(item) = self
            .content
            .items
            .id(&load.item)
            .filter(|_| load.damage == 0)
        else {
            return false;
        };
        let Some((made, each)) = self.cut_of(kind, item) else {
            return false;
        };
        let count = load.count.saturating_mul(each);
        if count > self.content.items.get(made).max_stack {
            self.toast("Pile trop grosse pour la planche");
            return true;
        }
        let key = self.content.items.get(made).key.clone();
        if let Some(slot) = self
            .streamer_mut()
            .block_entity_mut(pos)
            .and_then(|e| e.caps.as_mut()?.inventory.as_mut()?.slots.first_mut())
        {
            *slot = Some(engine_voxel::ItemStack {
                item: key,
                count,
                damage: 0,
            });
        }
        for _ in 0..load.count {
            if self.wear_held() {
                self.sound("core:break_glass");
                break;
            }
        }
        self.mods.machines.wake(GridPos::world(pos));
        self.sound_at("core:place_soft", pos.as_vec3() + glam::Vec3::splat(0.5));
        true
    }

    /// Ce que la découpe de `kind` fait d'un exemplaire de `item`.
    fn cut_of(&self, kind: &str, item: ItemId) -> Option<(ItemId, u32)> {
        self.content
            .machine_recipes
            .recipes(kind)
            .iter()
            .find(|r| r.stage.is_none() && r.inputs.len() == 1 && r.inputs[0].0.matches(item))
            .and_then(|r| r.outputs.first().copied())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::inventory::ItemStack;
    use crate::server::boot::tests::headless;

    fn run(server: &mut VoxelServer, steps: u32) {
        for _ in 0..steps {
            server.fixed_step(1.0 / 60.0);
        }
    }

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
        let at = feet.floor().as_ivec3() + IVec3::new(3, 8, 0);
        (server, at)
    }

    fn set(server: &mut VoxelServer, pos: IVec3, key: &str) {
        let block = server.registry.id(key).expect(key);
        assert!(server.edit(pos, block), "{key}");
    }

    fn slots(server: &VoxelServer, pos: IVec3) -> Vec<Option<(String, u32)>> {
        let streamer = server.streamer();
        let entity = streamer.block_entity(pos).expect("un état");
        let inventory = entity.caps.as_ref().and_then(|c| c.inventory.as_ref());
        inventory
            .expect("des cases")
            .slots
            .iter()
            .map(|s| s.as_ref().map(|s| (s.item.clone(), s.count)))
            .collect()
    }

    fn put(server: &mut VoxelServer, pos: IVec3, index: usize, key: &str, count: u32) {
        let mut state = server
            .streamer()
            .block_entity(pos)
            .cloned()
            .expect("un état");
        state
            .caps_mut()
            .inventory
            .as_mut()
            .expect("des cases")
            .slots[index] = Some(engine_voxel::ItemStack {
            item: key.to_string(),
            count,
            damage: 0,
        });
        server.streamer_mut().set_block_entity(pos, Some(state));
        server.mods.machines.wake(GridPos::world(pos));
    }

    #[test]
    fn a_knife_cuts_the_whole_stack_on_the_board() {
        let (mut server, at) = stage();
        set(&mut server, at, "cuisine:board");
        run(&mut server, 3);
        put(&mut server, at, 0, "core:carrot", 5);
        let knife = server
            .content
            .items
            .id("cuisine:knife")
            .expect("le couteau");
        let selected = server.players.me().inventory.selected;
        server.players.me_mut().inventory.slots[selected] = Some(ItemStack::new(knife, 1));
        assert!(server.cut(at, "cuisine:cut"));
        assert_eq!(
            slots(&server, at)[0],
            Some(("cuisine:diced_carrot".to_string(), 5))
        );
        let held = server.players.me().inventory.slots[selected].expect("le couteau");
        assert_eq!(held.damage, 5);
        assert!(!server.cut(at, "cuisine:cut"), "rien de plus à découper");
    }

    #[test]
    fn a_pot_cooks_on_a_hearth_without_any_rotation() {
        let (mut server, hearth) = stage();
        set(&mut server, hearth, "mecanique:hearth");
        let pot = hearth + IVec3::Y;
        set(&mut server, pot, "cuisine:pot");
        run(&mut server, 3);
        put(&mut server, pot, 0, "cuisine:diced_carrot", 1);
        put(&mut server, pot, 1, "cuisine:diced_potato", 1);
        put(&mut server, pot, 2, "cuisine:shredded_cabbage", 1);
        let mut state = server.streamer().block_entity(pot).cloned().expect("état");
        let tank = &mut state.caps_mut().tanks[0];
        tank.fluid = Some("core:water".to_string());
        tank.amount = 1_000;
        server.streamer_mut().set_block_entity(pot, Some(state));
        run(&mut server, 60);
        assert_eq!(slots(&server, pot)[4], None, "sans feu, rien ne cuit");
        put(&mut server, hearth, 0, "core:coal", 1);
        run(&mut server, 900);
        assert_eq!(
            slots(&server, pot)[4],
            Some(("cuisine:vegetable_soup".to_string(), 1))
        );
    }

    #[test]
    fn a_driven_slicer_cuts_what_lies_on_the_board_below() {
        let (mut server, at) = stage();
        set(&mut server, at, "cuisine:board");
        let slicer = at + IVec3::Y;
        set(&mut server, slicer, "cuisine:slicer");
        set(
            &mut server,
            slicer + IVec3::X,
            "mecanique:water_wheel[axis=x]",
        );
        set(&mut server, slicer + IVec3::X + IVec3::Y, "core:water");
        run(&mut server, 5);
        put(&mut server, at, 0, "core:cabbage", 1);
        run(&mut server, 600);
        assert_eq!(
            slots(&server, at)[0],
            Some(("cuisine:shredded_cabbage".to_string(), 1))
        );
    }

    #[test]
    fn a_bucket_fills_the_pot_and_takes_the_water_back() {
        let (mut server, pot) = stage();
        set(&mut server, pot, "cuisine:pot");
        run(&mut server, 3);
        let items = server.content.items.clone();
        let mut state = server.streamer().block_entity(pot).cloned().expect("état");
        let bucket = items.id("core:water_bucket").expect("le seau d'eau");
        let full = ItemStack {
            item: bucket,
            count: 1,
            damage: 1_000,
        };
        let empty = crate::player::bucket::exchange(&items, full, state.caps_mut())
            .expect("l'eau se verse");
        assert_eq!(items.get(empty.item).key, "core:bucket");
        assert_eq!(state.caps_mut().tanks[0].amount, 1_000);
        let back = crate::player::bucket::exchange(&items, empty, state.caps_mut())
            .expect("l'eau se reprend");
        assert_eq!(back, full);
        assert_eq!(state.caps_mut().tanks[0].amount, 0);
    }

    #[test]
    fn a_dish_gives_its_effect_without_returning_a_flask() {
        let (server, _) = stage();
        let soup = server
            .content
            .items
            .id("cuisine:vegetable_soup")
            .expect("la soupe");
        assert!(server.potions.is_meal(soup));
        assert!(server.potions.get(soup).is_some());
    }
}
