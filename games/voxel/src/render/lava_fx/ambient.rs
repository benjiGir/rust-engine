//! L'ambiance de la lave et du feu : braises qui montent, fumée, vapeur là où l'eau la fige, roche
//! encore rouge.

use engine_render::CubeInstance;
use engine_voxel::{BlockId, FIRE, World};
use glam::{IVec3, Vec3};
use voxel_sim::net::protocol::Contact;

use super::{Drop, LavaFx, MAX_DROPS};

const REACH: i32 = 16;
const BELOW: i32 = 8;
const ABOVE: i32 = 12;
const SIDE: i32 = 2 * REACH + 1;
const LEVELS: i32 = BELOW + ABOVE + 1;
const CELLS_PER_FRAME: i32 = 2500;
const MAX_FIRES: usize = 48;
const MAX_PUFFS: usize = 420;
/// Le temps qu'une roche fraîche reste rouge, et celui pendant lequel elle fume.
const ROCK_LIFE: f32 = 9.0;
const ROCK_STEAM: f32 = 3.0;
/// Au-delà, plus rien n'est dessiné ni entretenu.
const FAR: f32 = 30.0;

struct Puff {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    life: f32,
    from: f32,
    to: f32,
    color: Vec3,
    alpha: f32,
}

struct Rock {
    cell: IVec3,
    age: f32,
    steam: f32,
}

#[derive(Default)]
pub(super) struct Ambient {
    fire: Option<BlockId>,
    fires: Vec<IVec3>,
    found: Vec<IVec3>,
    center: IVec3,
    cursor: i32,
    puffs: Vec<Puff>,
    rocks: Vec<Rock>,
    smoke: f32,
    sparks: f32,
    wisps: f32,
}

impl LavaFx {
    /// Les contacts de la lave annoncés par le serveur.
    pub fn touch(&mut self, contacts: &[(Vec3, Contact)]) {
        for &(at, contact) in contacts {
            match contact {
                Contact::Quenched => {
                    let cell = at.floor().as_ivec3();
                    self.ambient.rocks.push(Rock {
                        cell,
                        age: 0.0,
                        steam: 0.0,
                    });
                    self.steam(at, 6);
                }
                Contact::Burnt => {
                    for _ in 0..5 {
                        self.smoke_puff(at, Vec3::new(0.09, 0.08, 0.08), 0.5, 1.4);
                    }
                    for _ in 0..4 {
                        self.ember(at);
                    }
                }
            }
        }
        let extra = self.ambient.rocks.len().saturating_sub(96);
        self.ambient.rocks.drain(..extra);
    }

    /// Un jet de vapeur : des bouffées claires qui montent vite et s'étalent.
    pub(super) fn steam(&mut self, at: Vec3, count: usize) {
        for _ in 0..count {
            let jitter = Vec3::new(self.random() - 0.5, 0.0, self.random() - 0.5) * 0.6;
            let up = 1.4 + self.random() * 1.3;
            let drift = Vec3::new(self.random() - 0.5, 0.0, self.random() - 0.5) * 0.9;
            let life = 1.8 + self.random() * 1.4;
            self.push_puff(Puff {
                position: at + jitter + Vec3::Y * 0.4,
                velocity: drift + Vec3::Y * up,
                age: 0.0,
                life,
                from: 0.4,
                to: 1.9,
                color: Vec3::new(0.9, 0.92, 0.95),
                alpha: 0.32,
            });
        }
    }

    fn push_puff(&mut self, puff: Puff) {
        if self.ambient.puffs.len() < MAX_PUFFS {
            self.ambient.puffs.push(puff);
        }
    }

    /// Une bouffée de fumée : `thin` est sa transparence, `big` sa taille finale.
    fn smoke_puff(&mut self, at: Vec3, color: Vec3, thin: f32, big: f32) {
        let jitter = Vec3::new(self.random() - 0.5, 0.0, self.random() - 0.5) * 0.4;
        let up = 0.8 + self.random() * 0.7;
        let drift = Vec3::new(self.random() - 0.5, 0.0, self.random() - 0.5) * 0.35;
        let life = 2.6 + self.random() * 1.6;
        self.push_puff(Puff {
            position: at + jitter,
            velocity: drift + Vec3::Y * up,
            age: 0.0,
            life,
            from: 0.3,
            to: big,
            color,
            alpha: thin * 0.4,
        });
    }

    /// Une braise qui monte, ballottée, et refroidit.
    fn ember(&mut self, at: Vec3) {
        if self.drops.len() >= MAX_DROPS {
            return;
        }
        let angle = self.random() * std::f32::consts::TAU;
        let sway = 0.2 + self.random() * 0.4;
        let up = 1.3 + self.random() * 1.2;
        let radius = 0.018 + self.random() * 0.016;
        // Une braise est une goutte qui monte : la gravité des gouttes la reprend vite, d'où un
        // élan plus fort et une vie courte.
        self.drops.push(Drop {
            position: at,
            velocity: Vec3::new(angle.cos() * sway, up + 1.6, angle.sin() * sway),
            radius,
            age: 0.0,
        });
    }

    pub(super) fn ambient_step(&mut self, world: &World, camera: Vec3, dt: f32) {
        self.ambient_search(world, camera);
        let fires = self.ambient.fires.len().min(MAX_FIRES);
        self.ambient.smoke += dt * fires as f32 * 1.2;
        self.ambient.sparks += dt * fires as f32 * 1.1;
        while self.ambient.smoke >= 1.0 {
            self.ambient.smoke -= 1.0;
            let pick = (self.random() * fires as f32) as usize % fires;
            let cell = self.ambient.fires[pick];
            let at = cell.as_vec3() + Vec3::new(0.5, 1.0, 0.5);
            self.smoke_puff(at, Vec3::new(0.12, 0.11, 0.11), 0.6, 1.5);
        }
        while self.ambient.sparks >= 1.0 {
            self.ambient.sparks -= 1.0;
            let pick = (self.random() * fires as f32) as usize % fires;
            let cell = self.ambient.fires[pick];
            self.ember(cell.as_vec3() + Vec3::new(0.5, 0.8, 0.5));
        }
        // Les grands lacs fument à peine et lâchent de rares braises.
        let vents = self.vents.len().min(120);
        if vents > 0 {
            self.ambient.wisps += dt * vents as f32 * 0.02;
        }
        while self.ambient.wisps >= 1.0 {
            self.ambient.wisps -= 1.0;
            let pick = (self.random() * vents as f32) as usize % vents;
            let cell = self.vents[pick].cell;
            let at = cell.as_vec3() + Vec3::new(0.5, 1.0, 0.5);
            if self.random() < 0.6 {
                self.smoke_puff(at, Vec3::new(0.16, 0.13, 0.12), 0.35, 2.4);
            } else {
                self.ember(at);
            }
        }
        for puff in &mut self.ambient.puffs {
            puff.age += dt;
            puff.position += puff.velocity * dt;
            puff.velocity *= 1.0 - 0.45 * dt;
        }
        self.ambient
            .puffs
            .retain(|p| p.age < p.life && p.position.distance_squared(camera) < FAR * FAR);
        let mut steam = Vec::new();
        for rock in &mut self.ambient.rocks {
            rock.age += dt;
            if rock.age < ROCK_STEAM {
                rock.steam += dt * 2.2;
                while rock.steam >= 1.0 {
                    rock.steam -= 1.0;
                    steam.push(rock.cell.as_vec3() + Vec3::new(0.5, 1.0, 0.5));
                }
            }
        }
        for at in steam {
            self.steam(at, 1);
        }
        self.ambient.rocks.retain(|r| r.age < ROCK_LIFE);
    }

    /// Cherche les feux autour de la caméra, quelques milliers de cases par image : rien n'est à
    /// tenir à jour quand un feu s'allume ou s'éteint.
    fn ambient_search(&mut self, world: &World, camera: Vec3) {
        let ambient = &mut self.ambient;
        let fire = *ambient
            .fire
            .get_or_insert_with(|| world.registry().id(FIRE).unwrap_or(BlockId::AIR));
        if fire == BlockId::AIR {
            return;
        }
        if ambient.cursor == 0 {
            ambient.center = camera.floor().as_ivec3();
        }
        let total = SIDE * SIDE * LEVELS;
        let end = (ambient.cursor + CELLS_PER_FRAME).min(total);
        for i in ambient.cursor..end {
            let offset = IVec3::new(i % SIDE, i / (SIDE * SIDE), (i / SIDE) % SIDE);
            let cell = ambient.center + offset - IVec3::new(REACH, BELOW, REACH);
            if world.block(cell) == fire {
                ambient.found.push(cell);
            }
        }
        ambient.cursor = end;
        if end == total {
            ambient.cursor = 0;
            ambient.fires = std::mem::take(&mut ambient.found);
        }
    }

    pub(super) fn ambient_instances(&self, camera: Vec3, out: &mut Vec<CubeInstance>) {
        for puff in &self.ambient.puffs {
            let t = puff.age / puff.life;
            let fade = smooth(0.0, 0.12, t) * (1.0 - smooth(0.35, 1.0, t));
            let size = puff.from + (puff.to - puff.from) * t.sqrt();
            // Une bouffée sous le nez cacherait tout : elle s'efface en s'approchant.
            let near = smooth(1.5, 4.5, puff.position.distance(camera));
            let mut part = CubeInstance::new(puff.position, Vec3::splat(size), puff.color)
                .with_light(0.8, 0.45)
                .with_soft_particle();
            part.opacity = puff.alpha * fade * near;
            out.push(part);
        }
        for rock in &self.ambient.rocks {
            let heat = (1.0 - rock.age / ROCK_LIFE).powf(1.3);
            let center = rock.cell.as_vec3() + Vec3::splat(0.5);
            if center.distance_squared(camera) > FAR * FAR {
                continue;
            }
            let mut part =
                CubeInstance::new(center, Vec3::splat(1.012), Vec3::new(1.0, 0.2, 0.012))
                    .with_hot_rock();
            part.opacity = (heat * 0.95).min(0.98);
            out.push(part);
        }
    }
}

fn smooth(low: f32, high: f32, x: f32) -> f32 {
    let t = ((x - low) / (high - low)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fires_smoke_and_rise_in_embers_and_quenched_lava_steams_then_cools() {
        let mut world = World::new();
        let stone = world.registry().id("core:stone").unwrap();
        let fire = world.registry().id(FIRE).unwrap();
        for x in -4..=4 {
            for z in -4..=4 {
                world.set_block(IVec3::new(x, 0, z), stone);
            }
        }
        world.set_block(IVec3::new(0, 1, 0), fire);
        let camera = Vec3::new(0.5, 3.0, -6.0);
        let mut fx = LavaFx::default();
        let (mut smoke, mut embers) = (false, false);
        for _ in 0..240 {
            fx.update(1.0 / 30.0, &world, camera);
            smoke |= !fx.ambient.puffs.is_empty();
            embers |= !fx.drops.is_empty();
        }
        assert!(smoke && embers && fx.ambient.fires == vec![IVec3::new(0, 1, 0)]);
        let mut out = Vec::new();
        fx.instances(camera, &mut out);
        fx.touch(&[(Vec3::new(2.5, 1.5, 2.5), Contact::Quenched)]);
        assert_eq!(fx.ambient.rocks.len(), 1);
        out.clear();
        fx.instances(camera, &mut out);
        assert!(out.iter().any(|p| p.cutout == 10), "la roche rougeoie");
        for _ in 0..300 {
            fx.update(1.0 / 30.0, &world, camera);
        }
        assert!(fx.ambient.rocks.is_empty(), "la roche a refroidi");
    }
}
