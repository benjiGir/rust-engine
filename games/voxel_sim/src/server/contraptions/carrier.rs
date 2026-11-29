//! Les rails d'assemblage : alimenté, un tel rail fait prendre à un wagonnet la structure posée
//! au-dessus de lui, ou reposer celle qu'il porte. Il agit quand le wagon arrive en son milieu, ou
//! quand le courant arrive sous un wagon déjà là. Les outils portés travaillent aussi : le wagon
//! dit ce qui les occupe (`vehicles/carrier.rs`), le jeu casse et récolte.

use std::collections::HashMap;

use engine_ecs::Entity;
use engine_voxel::{
    GridId, RailKind, StructureDrive, TurnAxis, quarter_turns, rail_at, turntable_cells,
};
use glam::IVec3;

use crate::server::VoxelServer;
use crate::vehicles::carrier::{CartWork, carried_by};
use crate::vehicles::carts::{self, Cart, CartKind, Ride};

/// La distance au milieu du rail en deçà de laquelle un wagon y est arrivé.
const CENTRE: f32 = 0.3;

/// Pour chaque wagonnet (par numéro), le rail d'assemblage alimenté où il se trouve.
pub type CartStops = HashMap<u32, Option<IVec3>>;

impl VoxelServer {
    /// Après les wagons : les faucheuses portées récoltent, les foreuses et les scies dégagent ce
    /// qui retient leur wagonnet, aussi vite qu'un outil entraîné à `TOOL_RPM`.
    pub(super) fn work_cart_tools(&mut self, dt: f32) {
        let Some(mut work) = self
            .ecs
            .get_resource_mut::<CartWork>()
            .map(|mut work| std::mem::take(&mut *work))
        else {
            return;
        };
        for (id, at) in std::mem::take(&mut work.harvest) {
            self.contraption_harvest(id, at);
        }
        for (id, targets) in std::mem::take(&mut work.dig) {
            let hardest = targets.iter().fold(0.3f32, |most, &(_, at)| {
                let block = self.streamer().world().block(at);
                most.max(self.registry.def(block).hardness)
            });
            let effort = work.effort.entry(id).or_default();
            *effort += dt;
            if *effort < hardest * super::TOOL_SECONDS {
                continue;
            }
            *effort = 0.0;
            for (tool, at) in targets {
                self.contraption_clear(id, tool, at);
            }
        }
        if let Some(mut kept) = self.ecs.get_resource_mut::<CartWork>() {
            kept.effort = work.effort;
        }
    }

    /// Chaque pas : les wagonnets qui arrivent sur un rail d'assemblage alimenté.
    pub(crate) fn update_cart_stops(&mut self) {
        for entity in carts::all(&self.ecs) {
            let Some(cart) = self.ecs.get::<Cart>(entity).map(|c| (*c).clone()) else {
                continue;
            };
            if cart.kind != CartKind::Minecart || cart.frozen {
                continue;
            }
            let Ride::Rail(motion) = cart.ride else {
                self.cart_stops.insert(cart.id, None);
                continue;
            };
            let assembling = rail_at(&*self.streamer(), motion.pos)
                .is_some_and(|r| r.kind == RailKind::Assembler && r.powered);
            if !assembling {
                self.cart_stops.insert(cart.id, None);
                continue;
            }
            if (motion.s - motion.shape.length() * 0.5).abs() > CENTRE {
                continue;
            }
            // Un wagon vu pour la première fois (un monde qu'on relit) ne fait que prendre place.
            let Some(before) = self.cart_stops.insert(cart.id, Some(motion.pos)) else {
                continue;
            };
            if before == Some(motion.pos) {
                continue;
            }
            match carried_by(&self.ecs, cart.id) {
                Some(grid) => self.unload_cart(grid, motion.pos),
                None => self.load_cart(entity, cart.id, motion.pos),
            }
        }
    }

    /// Le wagonnet prend le bloc au-dessus du rail en `rail` et tout ce qui lui est chevillé.
    fn load_cart(&mut self, entity: Entity, cart: u32, rail: IVec3) {
        if self
            .ecs
            .get::<Cart>(entity)
            .is_none_or(|c| c.rider.is_some())
        {
            return;
        }
        let cells = turntable_cells(&self.streamer(), &self.mods.pegs, rail, IVec3::Y);
        let cells = match cells {
            Ok(cells) if !cells.is_empty() => cells,
            Ok(_) => return,
            Err(err) => {
                log::warn!("rail d'assemblage en {rail} : {err}");
                return;
            }
        };
        let (shared, world) = (self.mods.subgrids.clone(), self.world.clone());
        let detached = engine_voxel::detach(
            &mut world.borrow_mut(),
            &mut shared.borrow_mut(),
            &mut self.mods.pegs,
            cells,
            StructureDrive::on_cart(rail, cart),
        );
        match detached {
            Ok((_, emptied)) => {
                for pos in emptied {
                    self.after_edit(pos);
                }
                self.sound_at("core:place_metal", rail.as_vec3() + glam::Vec3::splat(0.5));
            }
            Err(err) => log::warn!("rail d'assemblage en {rail} : {err}"),
        }
    }

    /// Repose au-dessus du rail en `rail` la structure d'un wagonnet, sur son quart de tour le
    /// plus proche. Sans la place, il la garde.
    fn unload_cart(&mut self, id: GridId, rail: IVec3) {
        let shared = self.mods.subgrids.clone();
        let carried = {
            let subs = shared.borrow();
            let Some(mut grid) = subs.get(id).map(|g| g.borrow_mut()) else {
                return;
            };
            let Some(carried) = grid.drive.clone() else {
                return;
            };
            let quarters = i32::from(quarter_turns(grid.yaw));
            grid.drive = Some(StructureDrive {
                anchor: rail,
                dir: StructureDrive::turning(TurnAxis::Yaw),
                travel: quarters as f32,
                goal: quarters,
                pace: 0.0,
                pegs: carried.pegs.clone(),
            });
            (carried, quarters)
        };
        let (carried, quarters) = carried;
        if self.fits(id, quarters) {
            self.rest(id, quarters);
        }
        // Posée, la structure a disparu ; sinon elle reste sur son wagon.
        if let Some(grid) = shared.borrow().get(id) {
            grid.borrow_mut().drive = Some(carried);
            self.toast("Pas la place de reposer la structure ici");
        }
    }
}
