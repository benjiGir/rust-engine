//! Le **poste de conduite** : la manette à crans, le frein et les instruments.
//!
//! La manette reste où on la met : marche arrière, point mort, puis quatre crans en avant. Le
//! frein est une commande à part, tenue. Les deux ne valent que tant que le poste est tenu.

use super::Railway;
use super::dynamics::{self, Pull};
use crate::net::protocol::{BoilerGauge, TrainGauge};
use crate::player::players::PlayerId;
use crate::server::VoxelServer;

/// Les crans de la manette : la part de la vitesse de pointe que chacun demande.
const NOTCHES: [f32; 6] = [-0.5, 0.0, 0.25, 0.5, 0.75, 1.0];
/// La place du point mort dans [`NOTCHES`].
const NEUTRAL: i8 = 1;

/// Le cran le plus proche d'une position de la manette, compté depuis le point mort (`-1` :
/// marche arrière).
fn notch(lever: f32) -> i8 {
    let nearest = (0..NOTCHES.len())
        .min_by(|&a, &b| {
            (NOTCHES[a] - lever)
                .abs()
                .total_cmp(&(NOTCHES[b] - lever).abs())
        })
        .unwrap_or(NEUTRAL as usize);
    nearest as i8 - NEUTRAL
}

/// La position de la manette poussée d'un cran, en avant (`push` positif) ou en arrière.
pub fn pushed(lever: f32, push: i8) -> f32 {
    let place = i16::from(notch(lever) + NEUTRAL) + i16::from(push.signum());
    NOTCHES[place.clamp(0, NOTCHES.len() as i16 - 1) as usize]
}

/// La vitesse un pas plus tard d'un train qu'un conducteur mène, la manette en `lever`.
/// `dry` : ses chaudières sont éteintes.
pub(super) fn driven(speed: f32, lever: f32, braking: bool, dry: bool, pull: Pull, dt: f32) -> f32 {
    if braking {
        dynamics::brake(speed, pull, dt)
    } else if dry {
        dynamics::unattended(speed, pull, dt)
    } else if lever == 0.0 {
        dynamics::roll(speed, pull, dt)
    } else {
        dynamics::next_speed(speed, lever, pull, dt)
    }
}

impl Railway {
    /// Le poste occupé et son cran, même pour les autres joueurs à bord.
    pub(crate) fn cab_lever(&self, car: engine_voxel::GridId) -> Option<(glam::IVec3, i8)> {
        let driver = self.drivers.get(&car)?;
        let lever = self.inputs.get(&driver.player).copied().unwrap_or(0.0);
        Some((driver.controls, notch(lever)))
    }
}

impl VoxelServer {
    /// Un appui du conducteur pousse la manette d'un cran. `false` : il ne conduit pas de train.
    pub(crate) fn push_train_lever(&mut self, push: i8) -> bool {
        let player = self.players.current_id();
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return false;
        };
        if railway.driven_by(player).is_none() {
            return false;
        }
        if push != 0 {
            let lever = railway.inputs.get(&player).copied().unwrap_or(0.0);
            railway.inputs.insert(player, pushed(lever, push));
        }
        true
    }

    /// Le conducteur serre ou lâche le frein.
    pub(crate) fn hold_train_brake(&mut self, held: bool) {
        let player = self.players.current_id();
        let Some(mut railway) = self.ecs.get_resource_mut::<Railway>() else {
            return;
        };
        if held && railway.driven_by(player).is_some() {
            railway.braking.insert(player);
        } else {
            railway.braking.remove(&player);
        }
    }

    /// Les instruments du poste que tient `player`.
    pub(crate) fn train_gauge(&self, player: PlayerId) -> Option<TrainGauge> {
        let railway = self.ecs.get_resource::<Railway>()?;
        let id = railway.driven_by(player)?;
        let subs = self.mods.subgrids.borrow();
        let speed = subs.get(id)?.borrow().rail.as_ref()?.speed;
        let train = super::train_of(&subs, id);
        let pull = railway.pull(&subs, &train);
        let facing = railway.facing(&train);
        Some(TrainGauge {
            speed: (speed.abs() * 3.6).round().min(255.0) as u8,
            notch: notch(railway.inputs.get(&player).copied().unwrap_or(0.0)),
            slope: (pull.rise() * facing * 100.0).round() as i8,
            weight: pull.mass.round().min(f32::from(u16::MAX)) as u16,
            fire: crate::railway::steam::fire_left(&subs, &train)
                .map(|seconds| seconds.ceil().min(f32::from(u16::MAX)) as u16),
            braking: railway.braking.contains(&player),
            handbrake: super::handbrake::engaged(&subs, &train),
            dry: railway.dry.contains_key(&id),
            boiler: crate::railway::steam::boiler_gauges(&subs, &train)
                .map(|(pressure, water)| BoilerGauge { pressure, water }),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lever_moves_one_notch_at_a_time_and_stops_at_its_ends() {
        let mut lever = 0.0;
        for expected in [0.25, 0.5, 0.75, 1.0, 1.0] {
            lever = pushed(lever, 1);
            assert_eq!(lever, expected);
        }
        assert_eq!(notch(lever), 4);
        for _ in 0..9 {
            lever = pushed(lever, -1);
        }
        assert_eq!((lever, notch(lever)), (-0.5, -1));
        assert_eq!(pushed(lever, 1), 0.0);
    }
}
