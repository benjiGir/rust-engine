//! L'ambiance du biome autour de la caméra (v5, voir `engine_voxel::Air`) : la fenêtre la suit en
//! douceur pour teinter le ciel et la brume.

use std::time::Instant;

use engine_voxel::{Air, TerrainGenerator};
use glam::Vec3;

/// La vitesse à laquelle l'air rejoint sa cible, par seconde.
const EASE: f32 = 1.5;
/// Au-delà de ce saut entre deux images (téléportation), l'air change d'un coup.
const JUMP: f32 = 96.0;

#[derive(Debug, Default)]
pub struct AirFollower {
    air: Air,
    /// Où et quand l'air a été lu la dernière fois.
    seen: Option<(Vec3, Instant)>,
}

impl AirFollower {
    /// L'air à dessiner maintenant, la caméra étant en `eye`.
    pub fn follow(&mut self, generator: &TerrainGenerator, eye: Vec3) -> Air {
        let target = generator.air_at(eye.x, eye.z);
        let now = Instant::now();
        self.air = match self.seen {
            Some((at, then)) if at.distance(eye) < JUMP => {
                let passed = now.duration_since(then).as_secs_f32();
                self.air.lerp(target, 1.0 - (-EASE * passed).exp())
            }
            _ => target,
        };
        self.seen = Some((eye, now));
        self.air
    }
}
