//! Les projections annoncées par le serveur : le paquet qui vole et sa traînée, puis
//! l'éclaboussure et la tache qui refroidit là où il tombe.

use engine_render::CubeInstance;
use engine_voxel::{BLOB_STEP, Blob, BlobFlight, World};
use glam::Vec3;

use super::{Drop, LavaFx, MAX_DROPS, lava_at};

const MAX_FLYING: usize = 96;
const MAX_EMBERS: usize = 640;
const MAX_STAINS: usize = 96;
/// Le temps qu'une braise de la traînée reste visible.
const EMBER_LIFE: f32 = 0.38;
/// Le temps qu'une tache met à s'éteindre.
const STAIN_LIFE: f32 = 6.0;

struct Ember {
    position: Vec3,
    radius: f32,
    age: f32,
}

struct Stain {
    center: Vec3,
    radius: f32,
    age: f32,
}

#[derive(Default)]
pub(super) struct Spatter {
    flying: Vec<Blob>,
    embers: Vec<Ember>,
    stains: Vec<Stain>,
    pending: f32,
}

impl LavaFx {
    /// Une gerbe annoncée par le serveur : départ, vitesse et taille de chaque paquet.
    pub fn throw(&mut self, blobs: &[(Vec3, Vec3, f32)]) {
        let room = MAX_FLYING.saturating_sub(self.spatter.flying.len());
        self.spatter.flying.extend(
            blobs
                .iter()
                .take(room)
                .map(|&(position, velocity, radius)| Blob::new(position, velocity, radius)),
        );
    }

    pub(super) fn spatter_step(&mut self, world: &World, camera: Vec3, dt: f32) {
        for e in &mut self.spatter.embers {
            e.age += dt;
        }
        self.spatter.embers.retain(|e| e.age < EMBER_LIFE);
        for s in &mut self.spatter.stains {
            s.age += dt;
        }
        self.spatter.stains.retain(|s| s.age < STAIN_LIFE);
        self.spatter.pending += dt;
        // Le même pas que le serveur : la chute est la même.
        while self.spatter.pending >= BLOB_STEP - 1e-5 {
            self.spatter.pending -= BLOB_STEP;
            let mut flying = std::mem::take(&mut self.spatter.flying);
            // Les pieds du joueur de cette fenêtre : le paquet qui le frappe s'arrête sur lui.
            let feet = camera - Vec3::Y * 1.6;
            flying.retain_mut(|blob| {
                let flight = blob.step(world);
                if blob.touches(feet) {
                    return false;
                }
                match flight {
                    BlobFlight::Flying => {
                        if self.spatter.embers.len() < MAX_EMBERS {
                            self.spatter.embers.push(Ember {
                                position: blob.position,
                                radius: blob.radius * 0.75,
                                age: 0.0,
                            });
                        }
                        true
                    }
                    BlobFlight::Landed { block, free, .. } => {
                        // Sur un dessus (ou au pied d'une herbe), il s'étale ; contre un mur, il
                        // ne fait qu'éclabousser.
                        let floor = if free == block {
                            Some(block.y as f32)
                        } else {
                            (free.y > block.y).then_some(block.y as f32 + 1.0)
                        };
                        let mut origin = blob.position;
                        if let Some(floor) = floor {
                            origin.y = floor + 0.03;
                            if self.spatter.stains.len() >= MAX_STAINS {
                                self.spatter.stains.remove(0);
                            }
                            // Chaque tache un cheveu plus haut : deux taches ne scintillent pas.
                            let lift = 0.006 + (self.spatter.stains.len() % 8) as f32 * 0.0008;
                            self.spatter.stains.push(Stain {
                                center: Vec3::new(origin.x, floor + lift, origin.z),
                                radius: blob.radius * 3.4,
                                age: 0.0,
                            });
                        } else {
                            origin -= blob.velocity.normalize_or_zero() * 0.22;
                        }
                        self.splash(origin, blob.radius);
                        false
                    }
                    BlobFlight::Gone => {
                        let cell = blob.position.floor().as_ivec3();
                        if lava_at(world, cell).is_some() {
                            self.splash(blob.position + Vec3::Y * 0.1, blob.radius);
                        } else if world.registry().def(world.block(cell)).liquid {
                            // Tombé dans l'eau : un jet de vapeur.
                            self.steam(blob.position, 3);
                        }
                        false
                    }
                }
            });
            self.spatter.flying = flying;
        }
    }

    /// Les gouttes qui giclent d'un impact, plus nombreuses pour un gros paquet.
    fn splash(&mut self, origin: Vec3, size: f32) {
        let count = 4 + (size * 40.0) as usize;
        for _ in 0..count {
            if self.drops.len() >= MAX_DROPS {
                return;
            }
            let angle = self.random() * std::f32::consts::TAU;
            let speed = 0.6 + self.random() * 1.8;
            let up = 1.2 + self.random() * 2.6;
            let radius = 0.02 + self.random() * size * 0.25;
            self.drops.push(Drop {
                position: origin,
                velocity: Vec3::new(angle.cos() * speed, up, angle.sin() * speed),
                radius,
                age: 0.,
            });
        }
    }
}

impl Spatter {
    pub(super) fn instances(&self, camera: Vec3, out: &mut Vec<CubeInstance>) {
        // Des couleurs linéaires : un peu trop de vert et la lave vire au jaune moutarde.
        let hot = Vec3::new(1.0, 0.23, 0.008);
        let cold = Vec3::new(0.16, 0.01, 0.001);
        for blob in &self.flying {
            if blob.position.distance_squared(camera) < 0.2 {
                continue;
            }
            let d = blob.radius * 3.0;
            // La cloque : sombre au milieu, vive au bord, comme une matière lourde en fusion.
            out.push(
                CubeInstance::new(blob.position, Vec3::splat(d), hot).with_lava_particle(true),
            );
            // Deux lobes qui roulent autour : un paquet de lave n'est pas une bille.
            for k in [1.0_f32, 3.7] {
                let roll = Vec3::new(
                    (blob.age * 11.0 + k).sin(),
                    (blob.age * 9.0 + k * 2.0).cos(),
                    (blob.age * 13.0 + k * 3.0).sin(),
                );
                let lobe = blob.position + roll * blob.radius * 0.8;
                out.push(
                    CubeInstance::new(lobe, Vec3::splat(d * 0.62), hot).with_lava_particle(false),
                );
            }
        }
        for e in &self.embers {
            if e.position.distance_squared(camera) < 0.2 {
                continue;
            }
            let t = e.age / EMBER_LIFE;
            let d = e.radius * 2.0 * (1.0 - 0.75 * t);
            out.push(
                CubeInstance::new(e.position, Vec3::splat(d), hot.lerp(cold, t))
                    .with_lava_particle(false),
            );
        }
        for s in &self.stains {
            let t = s.age / STAIN_LIFE;
            // Vive d'abord, puis une croûte sombre qui se resserre avant de disparaître.
            let color = hot.lerp(cold, (t * 1.8).min(1.0)) * (1.0 - 0.55 * t);
            let shrink = 1.0 - 0.6 * ((t - 0.7) / 0.3).clamp(0.0, 1.0);
            let wide = s.radius * 2.0 * shrink;
            out.push(
                CubeInstance::new(s.center, Vec3::new(wide, 0.004, wide), color).with_lava_stain(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::IVec3;

    #[test]
    fn a_thrown_blob_trails_embers_then_splashes_and_leaves_a_cooling_stain() {
        let mut world = World::new();
        let stone = world.registry().id("core:stone").unwrap();
        for x in -8..=8 {
            for z in -8..=8 {
                world.set_block(IVec3::new(x, 0, z), stone);
            }
        }
        let camera = Vec3::new(0.5, 4.0, -6.0);
        let mut fx = LavaFx::default();
        fx.throw(&[(Vec3::new(0.5, 1.2, 0.5), Vec3::new(1.0, 8.0, 0.0), 0.15)]);
        let (mut trail, mut splashed) = (false, false);
        for _ in 0..120 {
            fx.update(1.0 / 60.0, &world, camera);
            trail |= !fx.spatter.embers.is_empty();
            splashed |= !fx.drops.is_empty();
        }
        assert!(trail && splashed && fx.spatter.flying.is_empty());
        assert_eq!(fx.spatter.stains.len(), 1);
        assert!((fx.spatter.stains[0].center.y - 1.0).abs() < 0.05);
        for _ in 0..400 {
            fx.update(1.0 / 60.0, &world, camera);
        }
        assert!(fx.spatter.stains.is_empty());
    }
}
