//! Bulles et projections décoratives de lave, bornées et locales à la fenêtre.
mod ambient;
mod falls;
mod spatter;

use engine_render::CubeInstance;
use engine_voxel::{BlockId, FLUID_FULL, World};
use glam::{IVec3, Vec3};

const RADIUS: i32 = 16;
const DIAMETER: usize = (RADIUS * 2 + 1) as usize;
const MAX_BUBBLES: usize = 48;
const MAX_DROPS: usize = 192;
const GRAVITY: f32 = 11.0;

struct Vent {
    cell: IVec3,
    wait: f32,
}

struct Bubble {
    cell: IVec3,
    center: Vec3,
    radius: f32,
    age: f32,
    life: f32,
}

struct Drop {
    position: Vec3,
    velocity: Vec3,
    radius: f32,
    age: f32,
}

#[derive(Default)]
pub struct LavaFx {
    vents: Vec<Vent>,
    bubbles: Vec<Bubble>,
    drops: Vec<Drop>,
    falls: falls::Falls,
    spatter: spatter::Spatter,
    ambient: ambient::Ambient,
    pending: f32,
    column: usize,
    rng: u32,
}

fn lava_at(world: &World, cell: IVec3) -> Option<BlockId> {
    let id = world.block(cell);
    let def = world.registry().def(id);
    (def.liquid && def.fluid.as_deref() == Some("core:lava")).then_some(id)
}

fn exposed(world: &World, cell: IVec3) -> bool {
    lava_at(world, cell).is_some() && world.block(cell + IVec3::Y).is_air()
}

// Même moyenne des quatre coins que le maillage : les bulles suivent les niveaux
// partiels et les bords de coulée, y compris à la limite d'un chunk.
fn surface(world: &World, cell: IVec3, x: f32, z: f32) -> f32 {
    let id = world.block(cell);
    let corner = |cx: i32, cz: i32| {
        let (mut sum, mut count) = (0., 0.);
        for (dx, dz) in [(-1, -1), (0, -1), (-1, 0), (0, 0)] {
            let p = IVec3::new(cx + dx, cell.y, cz + dz);
            if world.block(p) == id {
                if world.block(p + IVec3::Y) == id {
                    return 1.0;
                }
                sum += 0.875
                    * world
                        .fluid_amount(p)
                        .map_or(1.0, |a| (a as f32 / FLUID_FULL as f32).min(1.0));
                count += 1.;
            } else if !world.is_solid(p) {
                count += 1.;
            }
        }
        if count > 0. { sum / count } else { 0.875 }
    };
    let (u, v) = (x - cell.x as f32, z - cell.z as f32);
    let a = corner(cell.x, cell.z);
    let b = corner(cell.x + 1, cell.z);
    let c = corner(cell.x, cell.z + 1);
    let d = corner(cell.x + 1, cell.z + 1);
    cell.y as f32 + a * (1. - u) * (1. - v) + b * u * (1. - v) + c * (1. - u) * v + d * u * v
}

impl LavaFx {
    fn random(&mut self) -> f32 {
        self.rng = self.rng.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.rng >> 8) as f32 / (1u32 << 24) as f32
    }

    pub fn update(&mut self, dt: f32, world: &World, camera: Vec3) {
        let dt = dt.clamp(0., 0.1);
        self.vents.retain(|v| {
            exposed(world, v.cell) && (v.cell.as_vec3() - camera).length_squared() < 28. * 28.
        });
        // Travail fixe par seconde, indépendant de la taille du lac et du FPS.
        self.pending += dt * 900.;
        let origin = camera.floor().as_ivec3();
        while self.pending >= 1. {
            self.pending -= 1.;
            // Permutation des colonnes : découvrir aussi le centre du champ dès le début.
            let n = (self.column * 541 + DIAMETER * DIAMETER / 2) % (DIAMETER * DIAMETER);
            self.column = (self.column + 1) % (DIAMETER * DIAMETER);
            let dx = n % DIAMETER;
            let dz = n / DIAMETER;
            if self.vents.len() >= 256 {
                continue;
            }
            for dy in (-24..=12).rev() {
                let cell = origin + IVec3::new(dx as i32 - RADIUS, dy, dz as i32 - RADIUS);
                if exposed(world, cell) {
                    if !self.vents.iter().any(|v| v.cell == cell) {
                        let wait = self.random() * 2.;
                        self.vents.push(Vent { cell, wait });
                    }
                    break;
                }
            }
        }
        for v in &mut self.vents {
            v.wait -= dt;
        }
        for i in 0..self.vents.len() {
            if self.vents[i].wait > 0. || self.bubbles.len() >= MAX_BUBBLES {
                continue;
            }
            self.vents[i].wait = 3. + self.random() * 7.;
            let cell = self.vents[i].cell;
            let x = cell.x as f32 + 0.22 + self.random() * 0.56;
            let z = cell.z as f32 + 0.22 + self.random() * 0.56;
            let radius = 0.065 + self.random() * 0.075;
            let life = 0.65 + self.random() * 0.65;
            self.bubbles.push(Bubble {
                cell,
                center: Vec3::new(x, surface(world, cell, x, z), z),
                radius,
                age: 0.,
                life,
            });
        }
        self.lavafalls(world, camera, dt);
        self.spatter_step(world, camera, dt);
        self.ambient_step(world, camera, dt);
        let mut bursts = Vec::new();
        self.bubbles.retain_mut(|b| {
            if !exposed(world, b.cell) || b.center.distance_squared(camera) > 28. * 28. {
                return false;
            }
            b.age += dt;
            b.center.y = surface(world, b.cell, b.center.x, b.center.z);
            if b.age >= b.life {
                bursts.push(b.center);
                return false;
            }
            true
        });
        for center in bursts {
            self.burst(center);
        }
        self.drops.retain_mut(|d| {
            let old = d.position;
            d.age += dt;
            d.velocity.y -= GRAVITY * dt;
            d.position += d.velocity * dt;
            if d.age > 1.5 || d.position.distance_squared(camera) > 28. * 28. {
                return false;
            }
            // De petits sous-pas de collision évitent de traverser un plafond ou une rive.
            let steps = ((d.position - old).length() / 0.04).ceil().max(1.) as usize;
            (1..=steps).all(|i| {
                let p = old.lerp(d.position, i as f32 / steps as f32);
                let cell = p.floor().as_ivec3();
                !world.is_solid(cell)
                    && (!world.registry().def(world.block(cell)).liquid
                        || (lava_at(world, cell).is_some() && p.y > surface(world, cell, p.x, p.z)))
            })
        });
    }

    fn burst(&mut self, center: Vec3) {
        let count = 3 + (self.random() * 3.) as usize;
        for _ in 0..count {
            if self.drops.len() >= MAX_DROPS {
                break;
            }
            let angle = self.random() * std::f32::consts::TAU;
            let speed = 0.2 + self.random() * 0.65;
            let up = 1.5 + self.random() * 2.2;
            let radius = 0.018 + self.random() * 0.018;
            self.drops.push(Drop {
                position: center + Vec3::Y * 0.035,
                velocity: Vec3::new(angle.cos() * speed, up, angle.sin() * speed),
                radius,
                age: 0.,
            });
        }
    }

    pub fn instances(&self, camera: Vec3, out: &mut Vec<CubeInstance>) {
        self.falls.instances(camera, out);
        self.spatter.instances(camera, out);
        self.ambient_instances(camera, out);
        for b in &self.bubbles {
            if b.center.distance_squared(camera) < 0.35 {
                continue;
            }
            let growth = (b.age / b.life).sqrt();
            let r = b.radius * (0.35 + 0.65 * growth);
            // Un peu au-dessus : le dessus de la lave se bombe de quelques centimètres.
            let center = b.center + Vec3::Y * (r * 0.12 + 0.025);
            out.push(
                CubeInstance::new(
                    center,
                    Vec3::new(r * 2., r * 1.5, r * 2.),
                    Vec3::new(1., 0.24, 0.012),
                )
                .with_lava_particle(true),
            );
        }
        for d in &self.drops {
            if d.position.distance_squared(camera) < 0.2 {
                continue;
            }
            let cool = (d.age / 1.1).clamp(0., 1.);
            let color = Vec3::new(1., 0.27, 0.01).lerp(Vec3::new(0.19, 0.012, 0.002), cool);
            let r = d.radius * (1. - 0.28 * cool);
            out.push(
                CubeInstance::new(d.position, Vec3::new(r * 2., r * 2.6, r * 2.), color)
                    .with_lava_particle(false),
            );
        }
    }
}

impl crate::VoxelGame {
    pub(crate) fn update_lava_fx(&mut self, dt: f32) {
        self.client
            .lava_fx
            .update(dt, self.client.view.world(), self.client.camera.position);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bubbles_burst_into_falling_drops_and_disappear_with_the_pool() {
        let mut world = World::new();
        let lava = world.registry().id("core:lava").unwrap();
        let stone = world.registry().id("core:stone").unwrap();
        // La rive continue au-delà du bassin : les gouttes qui en sortent
        // doivent se poser sur cette pierre plutôt que tomber dans le vide.
        for x in -5..=5 {
            for z in -5..=5 {
                world.set_block(IVec3::new(x, 0, z), stone);
            }
        }
        for x in -3..=3 {
            for z in -3..=3 {
                world.set_block(IVec3::new(x, 0, z), stone);
                world.set_block(IVec3::new(x, 1, z), lava);
            }
        }
        let camera = Vec3::new(0.5, 4., -4.);
        let mut fx = LavaFx::default();
        let (mut bubbles, mut drops, mut falling) = (false, false, false);
        for _ in 0..300 {
            fx.update(1. / 30., &world, camera);
            bubbles |= !fx.bubbles.is_empty();
            drops |= !fx.drops.is_empty();
            falling |= fx.drops.iter().any(|d| d.velocity.y < 0.);
            assert!(fx.bubbles.len() <= MAX_BUBBLES && fx.drops.len() <= MAX_DROPS);
            assert!(fx.drops.iter().all(|d| d.position.y > 1.0));
        }
        assert!(bubbles && drops && falling);
        let mut instances = Vec::new();
        fx.instances(camera, &mut instances);
        assert!(!instances.is_empty());
        assert!(
            instances
                .iter()
                .all(|p| p.cutout == 4 || p.cutout == 5 || p.cutout == 6)
        );
        for x in -3..=3 {
            for z in -3..=3 {
                world.set_block(IVec3::new(x, 1, z), BlockId::AIR);
            }
        }
        for _ in 0..60 {
            fx.update(1. / 30., &world, camera);
        }
        assert!(fx.bubbles.is_empty() && fx.drops.is_empty() && fx.vents.is_empty());
    }

    #[test]
    fn water_and_covered_lava_emit_nothing_and_partial_levels_follow_the_mesh() {
        let mut world = World::new();
        let water = world.registry().id("core:water").unwrap();
        let lava = world.registry().id("core:lava").unwrap();
        let stone = world.registry().id("core:stone").unwrap();
        let cell = IVec3::ZERO;
        world.set_block(cell, water);
        assert!(!exposed(&world, cell));
        world.set_block(cell, lava);
        world.set_block(cell + IVec3::Y, stone);
        assert!(!exposed(&world, cell));
        world.set_block(cell + IVec3::Y, BlockId::AIR);
        assert!(exposed(&world, cell));
        // Une cellule isolée au milieu de l'air : chaque coin est abaissé aux 3/4.
        assert!((surface(&world, cell, 0.5, 0.5) - 0.875 / 4.).abs() < 0.005);
        world
            .chunk_mut(IVec3::ZERO)
            .set_fluid_amount(0, 0, 0, Some((FLUID_FULL / 2) as u16));
        assert!((surface(&world, cell, 0.5, 0.5) - 0.875 / 8.).abs() < 0.005);
        let mut fx = LavaFx::default();
        fx.burst(Vec3::new(0.5, 2., 0.5));
        fx.update(0.1, &world, Vec3::splat(1000.));
        assert!(fx.drops.is_empty());
    }
}
