//! Le **siphon** : un clic droit y verse de son expérience, qui devient de la quintessence ;
//! accroupi, il la reprend.

use engine_voxel::{GridPos, SIPHON};
use glam::IVec3;

use crate::server::VoxelServer;

const FLUID: &str = "core:quintessence";
/// Les millibuckets d'un point d'expérience.
const PER_POINT: u32 = 10;
/// Les points déplacés par un clic.
const GULP: u32 = 100;

impl VoxelServer {
    /// `false` : pas de siphon visé, ou un bloc en main (il se pose contre le siphon).
    pub fn use_siphon(&mut self, sneaking: bool) -> bool {
        let Some(pos) = self.aim().hit.map(|h| h.block_pos) else {
            return false;
        };
        let block = self.streamer().world().block(pos);
        if self.registry.def(block).behavior.as_deref() != Some(SIPHON) {
            return false;
        }
        let places = self
            .players
            .me()
            .inventory
            .selected_item()
            .is_some_and(|item| self.content.items.get(item).places.is_some());
        if places {
            return false;
        }
        self.punch();
        self.siphon(pos, sneaking);
        true
    }

    /// Verse (ou reprend, si `back`) une gorgée d'expérience au siphon en `pos`.
    pub(crate) fn siphon(&mut self, pos: IVec3, back: bool) {
        let held = self.players.me().experience.points;
        let Some((moved, amount)) = self
            .streamer_mut()
            .block_entity_mut(pos)
            .and_then(|e| e.caps.as_mut()?.tanks.first_mut())
            .map(|tank| {
                if tank.fluid.as_deref().is_some_and(|f| f != FLUID) {
                    return (0, tank.amount);
                }
                let moved = if back {
                    let points = (tank.amount / PER_POINT).min(GULP);
                    tank.amount -= points * PER_POINT;
                    points
                } else {
                    let room = tank.capacity.saturating_sub(tank.amount) / PER_POINT;
                    let points = held.min(GULP).min(room);
                    tank.amount += points * PER_POINT;
                    points
                };
                tank.fluid = (tank.amount > 0).then(|| FLUID.to_string());
                (moved, tank.amount)
            })
        else {
            return;
        };
        let stored = amount / PER_POINT;
        if moved == 0 {
            self.toast(&format!(
                "Siphon : rien à déplacer ({stored} points en réserve)"
            ));
            return;
        }
        let experience = &mut self.players.me_mut().experience;
        let verb = if back {
            experience.add(moved);
            "repris"
        } else {
            experience.points -= moved;
            "versés"
        };
        self.mods.machines.wake(GridPos::world(pos));
        self.sound_at("core:splash", pos.as_vec3() + glam::Vec3::splat(0.5));
        self.toast(&format!(
            "Siphon : {moved} points {verb} ({stored} en réserve)"
        ));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::boot::tests::headless;

    #[test]
    fn experience_goes_into_the_siphon_and_comes_back_whole() {
        let mut server = headless();
        for _ in 0..2000 {
            server.stream_world();
            if server.streamer().is_idle() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
        let feet = crate::player::body(&server.ecs, server.players.entity()).position;
        let pos = feet.floor().as_ivec3() + IVec3::new(3, 4, 0);
        let block = server.registry.id("savoir:siphon").expect("le siphon");
        assert!(server.edit(pos, block));
        for _ in 0..3 {
            server.fixed_step(1.0 / 60.0);
        }
        server.players.me_mut().experience.points = 130;
        server.siphon(pos, false);
        server.siphon(pos, false);
        server.siphon(pos, false);
        assert_eq!(server.players.me().experience.points, 0);
        server.siphon(pos, true);
        server.siphon(pos, true);
        assert_eq!(server.players.me().experience.points, 130);
    }
}
