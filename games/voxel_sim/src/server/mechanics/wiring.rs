//! **Tendre un fil** : accroupi, une bobine de fil en main, un clic droit sur un isolateur note
//! le départ et un second sur un autre l'arrivée. Casser un isolateur rend le fil de chacune
//! de ses liaisons.

use engine_ecs::Entity;
use engine_voxel::{
    ARC_COST, BlockEntity, GridPos, Grids, INSULATOR, ItemId, MAX_WIRES, WorkshopEffect,
    set_wire_ends, wire_cost, wire_ends,
};
use glam::{IVec3, Vec3};

use crate::components::{Mob, Transform};
use crate::mobs::damage_mob;
use crate::player::inventory::ItemStack;
use crate::server::VoxelServer;
use crate::world::sound_ids::{ELECTRIC_ARC, WIRE_TENSION};

/// La portée d'un arc de bobine, en blocs, et ses dégâts.
const ARC_REACH: f32 = 3.0;
const ARC_DAMAGE: f32 = 4.0;

impl VoxelServer {
    fn is_insulator(&self, pos: IVec3) -> bool {
        let block = self.streamer().world().block(pos);
        self.registry.def(block).behavior.as_deref() == Some(INSULATOR)
    }

    fn wires_at(&self, pos: IVec3) -> Vec<IVec3> {
        wire_ends(self.streamer().block_entity(pos))
    }

    /// Note les fils d'un isolateur et fait revoir son réseau.
    fn set_wires(&mut self, pos: IVec3, ends: &[IVec3]) -> bool {
        let mut entity = BlockEntity::default();
        set_wire_ends(&mut entity, ends);
        let done = self.streamer_mut().set_block_entity(pos, Some(entity));
        if done {
            self.mods
                .machines
                .block_replaced(Grids::new(&self.world), GridPos::world(pos));
        }
        done
    }

    /// Un clic droit accroupi avec du fil en main. `false` : rien de tel, ou pas d'isolateur
    /// visé.
    pub fn use_wire(&mut self, sneaking: bool) -> bool {
        if !sneaking {
            return false;
        }
        let Some(item) = self.players.me().inventory.selected_item() else {
            return false;
        };
        let Some(reach) = self.content.items.get(item).wire else {
            return false;
        };
        let Some(pos) = self.aim().hit.map(|h| h.block_pos) else {
            return false;
        };
        if !self.is_insulator(pos) {
            return false;
        }
        self.punch();
        let start = self
            .players
            .me()
            .wire_start
            .filter(|&s| self.is_insulator(s));
        let Some(start) = start else {
            self.players.me_mut().wire_start = Some(pos);
            self.toast("Fil : départ noté. Accroupi, clic droit sur un autre isolateur");
            return true;
        };
        if start == pos {
            self.players.me_mut().wire_start = None;
            self.toast("Fil : tracé abandonné");
            return true;
        }
        match self.string_wire(item, reach, start, pos) {
            Ok(cost) => {
                self.players.me_mut().wire_start = None;
                self.toast(&format!("Fil tendu ({cost})"));
                self.sound_at(WIRE_TENSION, pos.as_vec3() + Vec3::splat(0.5));
            }
            Err(why) => self.toast(&why),
        }
        true
    }

    /// Relie deux isolateurs et prend le fil dans l'inventaire. Rend ce qu'il a coûté.
    fn string_wire(
        &mut self,
        item: ItemId,
        reach: u32,
        from: IVec3,
        to: IVec3,
    ) -> Result<u32, String> {
        let end = to - from;
        if end.as_vec3().length() > reach as f32 || end.abs().max_element() > i32::from(i8::MAX) {
            return Err(format!("Fil : {reach} cases au plus"));
        }
        let (mut here, mut there) = (self.wires_at(from), self.wires_at(to));
        // Une liaison que l'autre bout a oubliée ne compte plus.
        here.retain(|&e| self.wires_at(from + e).contains(&-e));
        there.retain(|&e| self.wires_at(to + e).contains(&-e));
        if here.contains(&end) {
            return Err("Fil : ces deux isolateurs sont déjà reliés".to_string());
        }
        if here.len() >= MAX_WIRES || there.len() >= MAX_WIRES {
            return Err(format!("Fil : {MAX_WIRES} par isolateur au plus"));
        }
        let cost = wire_cost(end);
        let owned = self.players.me().inventory.count(item);
        if owned < cost {
            return Err(format!("Fil : il en faut {cost}, vous en avez {owned}"));
        }
        here.push(end);
        there.push(-end);
        if !self.set_wires(from, &here) || !self.set_wires(to, &there) {
            return Err("Fil : un des isolateurs est trop loin".to_string());
        }
        self.players.me_mut().inventory.remove(item, cost);
        Ok(cost)
    }

    /// L'isolateur en `pos` a disparu avec ces fils : les autres bouts les oublient et le fil
    /// tombe là.
    pub(crate) fn unstring(&mut self, pos: IVec3, ends: Vec<IVec3>) {
        let items = &self.content.items;
        let item = items.iter().find(|(_, d)| d.wire.is_some()).map(|(i, _)| i);
        for end in ends {
            let other = pos + end;
            let mut theirs = self.wires_at(other);
            // Seule une liaison que l'autre bout confirme est rendue : jamais deux fois.
            let Some(index) = theirs.iter().position(|&e| e == -end) else {
                continue;
            };
            theirs.remove(index);
            if !self.set_wires(other, &theirs) {
                continue;
            }
            if let Some(item) = item {
                self.drop_stack(pos, ItemStack::new(item, wire_cost(end)));
            }
        }
    }

    /// Une bobine chargée en `pos` : la créature la plus proche reçoit un arc, qui vide une part
    /// de sa réserve.
    pub(crate) fn coil_arc(&mut self, pos: IVec3) {
        let centre = pos.as_vec3() + Vec3::splat(0.5);
        let mut nearest: Option<(f32, Entity, Vec3)> = None;
        self.ecs
            .query::<(&Transform, &Mob)>()
            .for_each(|entity, (transform, _)| {
                let away = transform.position + Vec3::Y * 0.5 - centre;
                let distance = away.length();
                if distance <= ARC_REACH && nearest.is_none_or(|(d, ..)| distance < d) {
                    nearest = Some((distance, entity, away));
                }
            });
        let Some((_, mob, away)) = nearest else {
            return;
        };
        let Some(mut entity) = self.streamer().block_entity(pos).cloned() else {
            return;
        };
        let Some(store) = entity.caps.as_mut().and_then(|c| c.energy.as_mut()) else {
            return;
        };
        if store.amount < ARC_COST || !damage_mob(&mut self.ecs, mob, ARC_DAMAGE, away) {
            return;
        }
        store.amount -= ARC_COST;
        self.streamer_mut().set_block_entity(pos, Some(entity));
        self.workshop(WorkshopEffect::Arc {
            from: pos.as_vec3() + Vec3::new(0.5, 0.015, 0.5),
            to: centre + away,
        });
        self.sound_at(ELECTRIC_ARC, centre);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::player::inventory::wear_stack;
    use crate::server::boot::tests::headless;
    use engine_voxel::{BlockId, World};

    fn amount(server: &VoxelServer, pos: IVec3) -> u64 {
        server
            .streamer()
            .block_entity(pos)
            .and_then(|e| e.caps.as_ref()?.energy.as_ref())
            .map_or(0, |s| s.amount)
    }

    fn run(server: &mut VoxelServer, steps: u32) {
        for _ in 0..steps {
            server.fixed_step(1.0 / 60.0);
        }
    }

    #[test]
    fn a_strung_wire_carries_power_across_a_gap_until_an_insulator_breaks() {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        let a = feet.floor().as_ivec3() + IVec3::new(3, 8, 0);
        let b = a + IVec3::new(12, 0, 0);
        assert!(
            server
                .streamer()
                .is_generated(World::chunk_containing(b.as_vec3()))
        );
        let block = |server: &VoxelServer, key| server.registry.id(key).expect(key);
        let insulator = block(&server, "courant:insulator");
        let bank = block(&server, "courant:accumulator");
        let (source, twin, sink) = (a - IVec3::X, a - IVec3::X * 2, b + IVec3::X);
        for x in -3..=15 {
            server.edit(a + IVec3::X * x, BlockId::AIR);
        }
        for (pos, id) in [
            (a, insulator),
            (b, insulator),
            (source, bank),
            (twin, bank),
            (sink, bank),
        ] {
            assert!(server.edit(pos, id));
        }
        run(&mut server, 5);
        let mut full = server
            .streamer()
            .block_entity(twin)
            .cloned()
            .expect("un état");
        full.caps_mut()
            .energy
            .as_mut()
            .expect("de l'énergie")
            .amount = 50_000;
        server.streamer_mut().set_block_entity(twin, Some(full));
        run(&mut server, 40);
        assert!(amount(&server, source) > 0, "le banc partage sa charge");
        assert_eq!(amount(&server, sink), 0, "sans fil, rien ne passe");

        let item = server.content.items.id("courant:wire").expect("le fil");
        let slot = server.players.me().inventory.selected;
        server.players.me_mut().inventory.slots[slot] = Some(ItemStack::new(item, 3));
        assert_eq!(server.string_wire(item, 24, a, b), Ok(2));
        assert!(server.string_wire(item, 24, a, b).is_err(), "déjà reliés");
        assert_eq!(server.players.me().inventory.count(item), 1);
        run(&mut server, 40);
        let carried = amount(&server, sink);
        assert!(carried > 0, "le fil porte le courant");

        server.edit(b, BlockId::AIR);
        assert!(server.wires_at(a).is_empty(), "l'autre bout oublie le fil");
        run(&mut server, 2);
        let after = amount(&server, sink);
        run(&mut server, 40);
        assert_eq!(amount(&server, sink), after);
    }

    #[test]
    fn drill_and_rollers_rotate_about_their_own_axes() {
        let root = crate::common::project_root();
        let registry =
            engine_voxel::BlockRegistry::load(&root.join("assets"), Some(&root.join("mods")))
                .expect("blocs d'atelier");
        let shape = |key| {
            engine_voxel::spin_shape(registry.def(registry.id(key).expect(key)), 0)
                .expect("pièce animée")
        };
        let derrick = shape("mecanique:derrick");
        assert!(
            derrick
                .vertices
                .iter()
                .any(|v| v.axis == 1 && v.factor != 0)
        );
        for key in ["courant:rolling_mill", "courant:rolling_mill[facing=west]"] {
            let mill = shape(key);
            let lower = mill
                .vertices
                .iter()
                .find(|v| v.pivot.y < 0.)
                .expect("rouleau inférieur");
            let upper = mill
                .vertices
                .iter()
                .find(|v| v.pivot.y > 0.)
                .expect("rouleau supérieur");
            assert_eq!(lower.axis, upper.axis);
            assert_eq!(lower.factor, -upper.factor);
            assert_eq!(lower.pivot.y, -2.5 / 16.);
            assert_eq!(upper.pivot.y, 3. / 16.);
        }
    }

    #[test]
    fn a_coil_recharges_a_flat_drill_and_a_water_wheel_drives_a_dynamo() {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        let depot = feet.floor().as_ivec3() + IVec3::new(3, 8, 0);
        let (coil, wheel) = (depot + IVec3::Y, depot + IVec3::Z * 4);
        let (dynamo, water) = (wheel + IVec3::X, wheel + IVec3::Y);
        for (pos, key) in [
            (depot, "mecanique:depot"),
            (coil, "courant:coil"),
            (wheel, "mecanique:water_wheel[axis=x]"),
            (dynamo, "courant:dynamo"),
            (water, "core:water"),
        ] {
            let block = server.registry.id(key).expect(key);
            assert!(server.edit(pos, block), "{key}");
        }
        run(&mut server, 5);
        let fill = |server: &mut VoxelServer, pos, energy| {
            let mut state = server
                .streamer()
                .block_entity(pos)
                .cloned()
                .expect("un état");
            state
                .caps_mut()
                .energy
                .as_mut()
                .expect("de l'énergie")
                .amount = energy;
            server.streamer_mut().set_block_entity(pos, Some(state));
        };
        fill(&mut server, coil, 2_000);

        let drill = server
            .content
            .items
            .id("courant:electric_drill")
            .expect("la foreuse");
        let durability = server.content.items.get(drill).durability.expect("usure");
        let mut slot = Some(ItemStack::new(drill, 1));
        for _ in 0..durability + 5 {
            assert!(
                !wear_stack(&mut slot, &server.content.items, 0.9),
                "ne casse pas"
            );
        }
        assert_eq!(slot.as_ref().expect("toujours là").damage, durability);
        let selected = server.players.me().inventory.selected;
        server.players.me_mut().inventory.slots[selected] = slot;
        assert!(
            server.held_tool().is_none(),
            "à plat, elle ne vaut pas mieux que la main"
        );

        let mut state = server
            .streamer()
            .block_entity(depot)
            .cloned()
            .expect("un établi");
        let inventory = state.caps_mut().inventory.as_mut().expect("une case");
        inventory.slots[0] = Some(engine_voxel::ItemStack {
            item: "courant:electric_drill".to_string(),
            count: 1,
            damage: 100,
        });
        server.streamer_mut().set_block_entity(depot, Some(state));
        run(&mut server, 200);
        let left = server
            .streamer()
            .block_entity(depot)
            .and_then(|e| e.caps.as_ref()?.inventory.as_ref()?.slots[0].clone())
            .expect("la foreuse");
        assert_eq!(left.damage, 0);
        assert_eq!(amount(&server, coil), 1_000, "dix par point rendu");
        use crate::net::{player_view::Feedback, protocol::ServerMsg};
        assert!(
            server.replies.iter().any(|(_, msg)| matches!(
                msg,
                ServerMsg::Feedback(Feedback::Workshop(WorkshopEffect::Charge { from, to }))
                    if from.floor().as_ivec3() == coil && to.floor().as_ivec3() == depot
            )),
            "la recharge réellement effectuée déclenche un effet"
        );

        let speed = server
            .streamer()
            .block_entity(dynamo)
            .and_then(|e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
            .unwrap_or(0.0);
        assert!(speed != 0.0, "une roue entraîne une génératrice");
        assert!(
            amount(&server, dynamo) > 0,
            "la génératrice rend du courant"
        );
    }
}
