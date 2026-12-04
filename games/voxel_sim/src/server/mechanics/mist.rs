//! La **brume** d'un arroseur à potion : les joueurs sous sa pluie en reçoivent l'effet, tant
//! qu'ils y restent et un peu après.

use engine_voxel::{MIST_USE, SPRINKLER_DROP, SPRINKLER_REACH, WorkshopEffect};
use glam::{IVec3, Vec3};

use crate::player::potions::{Effect, PotionDef};
use crate::server::VoxelServer;
use crate::world::sound_ids::POTION_MIST;

/// La durée que garde un effet reçu d'une bouffée, en secondes.
const LINGER: f32 = 8.0;
/// La part d'une potion de soin que rend une bouffée.
const HEAL_SHARE: f32 = 0.25;

/// Les pieds en `feet` sont-ils sous l'arroseur en `pos` ?
fn under(pos: IVec3, feet: Vec3) -> bool {
    let away = feet - (pos.as_vec3() + Vec3::new(0.5, 0.0, 0.5));
    let reach = SPRINKLER_REACH as f32 + 0.5;
    away.x.abs() <= reach
        && away.z.abs() <= reach
        && away.y <= 0.0
        && away.y >= -(SPRINKLER_DROP as f32) - 0.5
}

impl VoxelServer {
    pub(crate) fn mist(&mut self, pos: IVec3, potion: &str, tint: [f32; 4]) {
        let Some(def) = self
            .content
            .items
            .id(potion)
            .and_then(|item| self.potions.get(item))
        else {
            return;
        };
        let reached: Vec<_> = self
            .players
            .iter()
            .filter(|p| under(pos, crate::player::body(&self.ecs, p.entity).position))
            .map(|p| p.id)
            .collect();
        if reached.is_empty() {
            return;
        }
        // La bouffée ne part que s'il y a quelqu'un : rien ne se perd à vide.
        let Some(mut entity) = self.streamer().block_entity(pos).cloned() else {
            return;
        };
        let Some(caps) = entity.caps.as_mut() else {
            return;
        };
        if caps.drain(None, None, MIST_USE, false) < MIST_USE {
            return;
        }
        self.streamer_mut().set_block_entity(pos, Some(entity));
        let acting = self.players.set_acting(None);
        for id in reached {
            self.players.set_acting(Some(id));
            if def.effect == Effect::Healing {
                self.heal(def.power * HEAL_SHARE);
            } else {
                self.players.me_mut().effects.drink(PotionDef {
                    seconds: LINGER,
                    ..def
                });
            }
        }
        self.players.set_acting(acting);
        let at = pos.as_vec3() + Vec3::new(0.5, 0.31, 0.5);
        self.workshop(WorkshopEffect::Spray {
            at,
            right: Vec3::X,
            forward: Vec3::Z,
            tint,
            mist: true,
        });
        self.sound_at(POTION_MIST, at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mist_only_falls_in_the_square_below() {
        let pos = IVec3::new(10, 20, 10);
        assert!(under(pos, Vec3::new(10.5, 17.0, 10.5)));
        assert!(under(pos, Vec3::new(12.9, 18.0, 8.2)));
        assert!(!under(pos, Vec3::new(14.0, 18.0, 10.5)));
        assert!(!under(pos, Vec3::new(10.5, 21.0, 10.5)));
        assert!(!under(pos, Vec3::new(10.5, 12.0, 10.5)));
    }
}
