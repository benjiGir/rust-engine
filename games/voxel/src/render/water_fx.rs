//! L'eau vue du joueur : éclaboussures quand on plonge, ondes et sillages à la surface (voir
//! `engine_render::Ripples`), bulles sous l'eau, et le degré d'immersion de la caméra que le shader
//! utilise (brume bleue, reflets mouvants).
//!
//! Tout est décoratif : de petites boîtes (comme la pluie) dessinées avec les créatures, sans
//! effet sur la simulation.

use engine_render::{CubeInstance, Ripples};
use engine_voxel::{PlayerBody, Swell, World};
use glam::{Vec2, Vec3};

use crate::VoxelGame;
use engine_voxel::Precipitation;

mod falls;

/// La gravité d'une gouttelette (blocs par seconde au carré).
const DROP_GRAVITY: f32 = 22.0;
/// Délai entre deux relevés des rives pour les ondes.
const SHORE_PERIOD: f32 = 0.25;
/// Gouttes de pluie par seconde autour du joueur, sous la plus forte averse.
const RAIN_DROPS: f32 = 170.0;
/// Combien de temps entre deux bulles sous l'eau.
const BUBBLE_PERIOD: f32 = 0.45;
/// Plus petite vitesse d'entrée qui éclabousse.
const MIN_SPLASH: f32 = 2.5;
/// Au-delà, les plus vieilles gouttes disparaissent.
const MAX_DROPS: usize = 2000;

struct Particle {
    position: Vec3,
    velocity: Vec3,
    age: f32,
    surface: f32,
    /// La largeur d'une goutte ou d'un nuage de brume, en blocs.
    size: f32,
}

/// Ce que les effets savent du joueur : ses pieds et sa caméra, la vitesse d'entrée dans l'eau à
/// ce pas (voir `PlayerBody::splash`), sa vitesse horizontale, et s'il est dans un liquide.
pub struct Swimmer {
    pub feet: Vec3,
    pub eye: Vec3,
    pub splash: f32,
    pub speed: f32,
    /// La direction de sa nage, à plat.
    pub heading: Vec2,
    pub swimming: bool,
}

#[derive(Default)]
pub struct WaterFx {
    drops: Vec<Particle>,
    bubbles: Vec<Particle>,
    pub(crate) ripples: Ripples,
    shore_timer: f32,
    rain: f32,
    item_positions: std::collections::HashMap<voxel_sim::net::entities::NetId, Vec3>,
    /// De 0 (dehors) à 1 (la caméra est sous la surface), lissé.
    underwater: f32,
    /// L'altitude de la surface au-dessus de la caméra.
    surface: f32,
    bob_timer: f32,
    diving: bool,
    bubble_timer: f32,
    seed: u32,
    falls: falls::Falls,
    /// La houle de l'image : celle que dessine le shader et qui balance ce qui flotte.
    pub(crate) swell: Swell,
}

fn water_at(world: &World, cell: glam::IVec3) -> bool {
    let def = world.registry().def(world.block(cell));
    def.liquid && def.alpha < 1.0 && def.light_emission == 0
}

/// La surface de l'eau sous le point `from`, à 24 blocs au plus.
fn surface_below(world: &World, from: Vec3) -> Option<f32> {
    let top = from.floor().as_ivec3();
    (0..24).find_map(|down| {
        let cell = top - glam::IVec3::Y * down;
        if !water_at(world, cell) || water_at(world, cell + glam::IVec3::Y) {
            return None;
        }
        let level = world.fluid_amount(cell).map_or(1., |amount| {
            f32::from(amount) / engine_voxel::FLUID_FULL as f32
        });
        Some(cell.y as f32 + 0.875 * level.min(1.))
    })
}

fn submerged_surface(world: &World, eye: Vec3) -> Option<f32> {
    let mut cell = eye.floor().as_ivec3();
    if !water_at(world, cell) {
        return None;
    }
    while water_at(world, cell + glam::IVec3::Y) {
        cell.y += 1;
    }
    let level = world.fluid_amount(cell).map_or(1., |amount| {
        f32::from(amount) / engine_voxel::FLUID_FULL as f32
    });
    let surface = cell.y as f32 + 0.875 * level.min(1.);
    (eye.y < surface).then_some(surface)
}

impl WaterFx {
    /// Le degré d'immersion de la caméra, et l'altitude de la surface au-dessus d'elle.
    pub fn underwater(&self) -> (f32, f32) {
        (self.underwater, self.surface)
    }

    fn random(&mut self) -> f32 {
        // Un petit générateur suffit : l'aléa n'a pas besoin d'être reproductible.
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) as f32 / (1u32 << 24) as f32
    }

    /// Avance les effets de `dt` secondes. `splash` : la vitesse d'entrée du joueur à ce pas
    /// (voir `PlayerBody::splash`) ; `feet` et `eye` : ses pieds et sa caméra ; `speed` : sa
    /// vitesse horizontale ; `swimming` : il est dans un liquide.
    pub fn update(&mut self, dt: f32, world: &World, player: Swimmer) {
        let Swimmer {
            feet,
            eye,
            splash,
            speed,
            heading,
            swimming,
        } = player;
        // La caméra est-elle sous la surface ?
        let surface = submerged_surface(world, eye);
        let submerged = surface.is_some();
        let target = if submerged { 1.0 } else { 0.0 };
        self.underwater += (target - self.underwater) * (dt * 10.0).min(1.0);
        if let Some(s) = surface {
            self.surface = s;
        }

        // Plonger : une gerbe de gouttes et deux rides qui s'élargissent.
        if splash > MIN_SPLASH
            && !self.diving
            && let Some(top) = PlayerBody::surface_at(world, feet)
        {
            let center = Vec3::new(feet.x, top, feet.z);
            if water_at(world, (center - Vec3::Y * 0.01).floor().as_ivec3()) {
                self.impact(center, splash, 0.55);
            }
        }

        self.diving = splash > MIN_SPLASH;

        // Nager à la surface creuse un sillage ; surnager sur place fait quelques ronds.
        self.bob_timer -= dt;
        if swimming && !submerged {
            if speed > 0.4 {
                self.wake(feet, heading, speed, 0.45, dt);
            } else if self.bob_timer <= 0.0 {
                self.bob_timer = 0.9;
                self.disturb(feet, 0.6, 0.025);
            }
        }

        // Sous l'eau : de petites bulles montent depuis le visage.
        self.bubble_timer -= dt;
        if submerged && self.bubble_timer <= 0.0 {
            self.bubble_timer = BUBBLE_PERIOD * (0.6 + self.random());
            let offset = Vec3::new(self.random() - 0.5, -0.25, self.random() - 0.5) * 0.5;
            let rise = 0.9 + self.random() * 0.6;
            self.bubbles.push(Particle {
                position: eye + offset,
                velocity: Vec3::new(0.0, rise, 0.0),
                surface: self.surface,
                age: 0.0,
                size: 0.05,
            });
        }

        // La vie des particules.
        for d in &mut self.drops {
            d.age += dt;
            d.velocity.y -= DROP_GRAVITY * dt;
            d.position += d.velocity * dt;
        }
        let mut landed = Vec::new();
        self.drops.retain(|d| {
            let flying = d.age < 0.1 || d.position.y > d.surface;
            if !flying {
                landed.push(d.position);
            }
            flying && d.age < 1.6
        });
        // Quelques gouttes qui retombent laissent un petit rond.
        for &at in landed.iter().step_by(4) {
            self.disturb(at, 0.18, 0.012);
        }
        let excess = self.drops.len().saturating_sub(MAX_DROPS);
        self.drops.drain(..excess);
        for b in &mut self.bubbles {
            b.age += dt;
            b.position += b.velocity * dt;
            // Une bulle dérive un peu de côté, comme dans un courant.
            b.position.x += (b.age * 3.0 + b.position.y).sin() * 0.15 * dt;
        }
        self.bubbles
            .retain(|b| b.age < 6.0 && b.position.y < b.surface - 0.03);
    }

    /// Une gerbe là où quelque chose entre dans l'eau à la vitesse `splash` : une couronne de
    /// gouttes, un jet au milieu, des embruns, un souffle d'eau pulvérisée, des bulles, une onde
    /// et de l'écume.
    fn impact(&mut self, center: Vec3, splash: f32, radius: f32) {
        let strength = (splash / 12.0).clamp(0.2, 1.0);
        let crown = (14.0 + splash * 5.0).min(72.0) as usize;
        for i in 0..crown {
            let angle = (i as f32 + self.random() * 0.8) / crown as f32 * std::f32::consts::TAU;
            let out = (0.7 + self.random() * 0.8) * (0.9 + splash * 0.17).min(3.2);
            let up = (2.2 + splash * 0.34).min(5.8) * (0.75 + self.random() * 0.45);
            let size = 0.045 + self.random() * 0.04;
            self.drop_from(center, angle, radius, out, up, size);
        }
        for _ in 0..(splash * 2.0).min(22.0) as usize {
            let angle = self.random() * std::f32::consts::TAU;
            let out = self.random() * 0.45;
            let up = (3.0 + splash * 0.6).min(8.5) * (0.55 + self.random() * 0.45);
            let size = 0.06 + self.random() * 0.05;
            self.drop_from(center, angle, radius * 0.3, out, up, size);
        }
        for _ in 0..(splash * 7.0).min(80.0) as usize {
            let angle = self.random() * std::f32::consts::TAU;
            let out = 0.3 + self.random() * (1.4 + splash * 0.2).min(3.4);
            let up = 1.0 + self.random() * (1.5 + splash * 0.4).min(5.0);
            let size = 0.022 + self.random() * 0.018;
            self.drop_from(center, angle, radius, out, up, size);
        }
        for _ in 0..(2.0 + splash * 0.5).min(8.0) as usize {
            let drift = Vec3::new(self.random() - 0.5, 0.0, self.random() - 0.5);
            let rise = 0.5 + self.random() * 1.8 * strength;
            self.puff(
                center + drift * radius + Vec3::Y * 0.15,
                drift * 1.6 + Vec3::Y * rise,
                0.22 + 0.4 * strength,
                0.6,
            );
        }
        for _ in 0..(splash * 2.0).clamp(3.0, 28.0) as usize {
            let depth = 0.1 + self.random() * (splash * 0.10).min(1.4);
            let x = (self.random() - 0.5) * radius * 2.;
            let z = (self.random() - 0.5) * radius * 2.;
            let rise = 0.45 + self.random() * 0.8;
            self.bubbles.push(Particle {
                position: center + Vec3::new(x, -depth, z),
                velocity: Vec3::new(x * 0.3, rise, z * 0.3),
                age: 0.,
                surface: center.y,
                size: 0.05,
            });
        }
        self.disturb(center, radius + 0.35, 0.34 * strength);
        self.froth(center, radius + 0.5 + strength, 0.6 + 0.4 * strength);
    }

    /// Une goutte lancée de la surface, à `radius` du centre dans la direction `angle`.
    fn drop_from(&mut self, center: Vec3, angle: f32, radius: f32, out: f32, up: f32, size: f32) {
        let side = Vec3::new(angle.cos(), 0.0, angle.sin());
        self.drops.push(Particle {
            position: center + side * radius + Vec3::Y * 0.05,
            velocity: side * out + Vec3::Y * up,
            surface: center.y,
            age: 0.0,
            size,
        });
    }

    /// De l'écume au point `at`, s'il est près de la surface suivie par les ondes. Le pied d'une
    /// chute est souvent un bloc au-dessus du bassin où retombe son écume.
    fn froth(&mut self, at: Vec3, radius: f32, amount: f32) {
        if (-1.8..1.3).contains(&(at.y - self.ripples.level())) {
            self.ripples.froth(Vec2::new(at.x, at.z), radius, amount);
        }
    }

    /// Une onde au point `at`, s'il est à la surface suivie par les ondes.
    fn disturb(&mut self, at: Vec3, radius: f32, depth: f32) {
        // Les pieds d'un nageur sont sous la surface.
        if (-1.8..0.4).contains(&(at.y - self.ripples.level())) {
            self.ripples.disturb(Vec2::new(at.x, at.z), radius, depth);
        }
    }

    /// Un corps qui avance dans l'eau : elle monte devant lui et se creuse derrière.
    fn wake(&mut self, at: Vec3, heading: Vec2, speed: f32, radius: f32, dt: f32) {
        let ahead = Vec3::new(heading.x, 0.0, heading.y) * radius * 0.7;
        let push = speed.min(8.0) * 0.2 * dt;
        self.disturb(at + ahead, radius, -push);
        self.disturb(at - ahead, radius, push);
    }

    /// Place les ondes sur le plan d'eau regardé et relève ses rives.
    fn follow_water(&mut self, world: &World, eye: Vec3, forward: Vec3, dt: f32) {
        let flat = Vec2::new(forward.x, forward.z).normalize_or_zero();
        let level = [0.0, 5.0, 11.0, 18.0, 28.0].into_iter().find_map(|ahead| {
            let at = Vec2::new(eye.x, eye.z) + flat * ahead;
            surface_below(world, Vec3::new(at.x, eye.y, at.y))
        });
        let Some(level) = level else {
            return;
        };
        let before = (self.ripples.origin(), self.ripples.level());
        self.ripples
            .follow(Vec2::new(eye.x, eye.z) + flat * 12.0, level);
        self.shore_timer -= dt;
        if self.shore_timer <= 0.0 || before != (self.ripples.origin(), level) {
            self.shore_timer = SHORE_PERIOD;
            // La surface d'une cellule est juste au-dessus de son fond quand l'eau y est mince.
            let y = (level - 0.001).floor() as i32;
            self.ripples.set_water(|block| {
                let cell = glam::IVec3::new(block.x, y, block.y);
                water_at(world, cell) && !water_at(world, cell + glam::IVec3::Y)
            });
        }
    }

    /// Les gouttes de pluie sur l'eau. `amount` : la force de l'averse, de 0 à 1.
    fn rain_on_water(&mut self, world: &World, eye: Vec3, amount: f32, dt: f32) {
        self.rain += amount * RAIN_DROPS * dt;
        while self.rain >= 1.0 {
            self.rain -= 1.0;
            let offset = Vec2::new(self.random() - 0.5, self.random() - 0.5) * 40.0;
            let at = Vec3::new(eye.x + offset.x, self.ripples.level(), eye.z + offset.y);
            // Pas de pluie sous un toit.
            let cell = at.floor().as_ivec3();
            if (1..12).all(|up| world.block(cell + glam::IVec3::Y * up).is_air()) {
                self.ripples.disturb(Vec2::new(at.x, at.z), 0.32, 0.035);
            }
        }
    }

    /// Les sillages des structures qui avancent sur l'eau.
    fn ship_wakes(&mut self, grids: &[&engine_voxel::SubGrid], eye: Vec3, dt: f32) {
        for grid in grids {
            let flat = Vec2::new(grid.velocity.x, grid.velocity.z);
            let (speed, heading) = (flat.length(), flat.normalize_or_zero());
            if speed < 0.3 && grid.velocity.y.abs() < 0.25 {
                continue;
            }
            if grid.position.distance_squared(eye) > 48.0 * 48.0 {
                continue;
            }
            let level = self.ripples.level();
            let hull: Vec<Vec3> = grid
                .cells()
                .map(|cell| grid.to_world(cell.as_vec3() + 0.5))
                .filter(|p| (p.y - level).abs() < 0.6)
                .collect();
            // Une grosse coque n'a pas besoin de pousser par chacun de ses blocs.
            for &point in hull.iter().step_by(hull.len() / 48 + 1) {
                let at = Vec3::new(point.x, level, point.z);
                if speed >= 0.3 {
                    self.wake(at, heading, speed, 0.8, dt * 0.4);
                } else {
                    self.disturb(at, 0.8, -grid.velocity.y * 0.05 * dt);
                }
            }
        }
    }

    fn item_impacts(
        &mut self,
        entities: &crate::client::entities::ClientEntities,
        world: &World,
        eye: Vec3,
        dt: f32,
    ) {
        self.item_positions
            .retain(|id, _| entities.get(*id).is_some());
        for (id, item) in entities.iter() {
            use voxel_sim::net::entities::EntityKind;
            let swims = matches!(
                item.kind,
                EntityKind::Mob { .. } | EntityKind::Player { .. }
            );
            if !swims && !matches!(item.kind, EntityKind::Item { .. }) {
                continue;
            }
            let position = item.pose_at(entities.now(1.0)).position;
            let Some(old) = self.item_positions.insert(id, position) else {
                continue;
            };
            if eye.distance_squared(position) > 32. * 32. {
                continue;
            }
            let step = Vec2::new(position.x - old.x, position.z - old.z);
            let speed = step.length() / dt.max(0.001);
            // Au-delà, c'est une téléportation.
            if swims
                && (0.3..12.0).contains(&speed)
                && water_at(world, (position + Vec3::Y * 0.1).floor().as_ivec3())
            {
                self.wake(position, step.normalize_or_zero(), speed, 0.5, dt);
            }
            if old.y <= position.y {
                continue;
            }
            if let Some(top) = PlayerBody::surface_at(world, position)
                && old.y >= top
                && position.y < top
                && water_at(
                    world,
                    Vec3::new(position.x, top - 0.01, position.z)
                        .floor()
                        .as_ivec3(),
                )
            {
                self.impact(
                    Vec3::new(position.x, top, position.z),
                    ((old.y - position.y) / dt.max(0.001) * 0.55).clamp(1.5, 6.),
                    0.12,
                );
            }
        }
    }

    /// Les boîtes à dessiner.
    pub fn instances(&self, camera: Vec3, out: &mut Vec<CubeInstance>) {
        // Ce qui est collé à la caméra masquerait tout : on ne le dessine pas.
        let far_enough = |p: Vec3| p.distance_squared(camera) > 1.4 * 1.4;
        for d in self.drops.iter().filter(|d| far_enough(d.position)) {
            // La traînée s'allonge avec la vitesse.
            let length = (d.size + d.velocity.length() * 0.03).min(0.55);
            let mut drop = CubeInstance::new(
                d.position,
                Vec3::new(d.size, length, d.size),
                Vec3::new(0.84, 0.93, 1.0),
            )
            .with_water_drop(d.velocity);
            drop.opacity = 0.85 * ((1.6 - d.age) * 2.5).clamp(0.0, 1.0);
            out.push(drop);
        }
        self.falls.instances(camera, out);
        for b in self.bubbles.iter().filter(|b| far_enough(b.position)) {
            let mut cube =
                CubeInstance::new(b.position, Vec3::splat(0.05), Vec3::new(0.8, 0.95, 1.0));
            cube.opacity = 0.55;
            out.push(cube);
        }
    }
}

impl VoxelGame {
    /// Met les effets de l'eau à jour avec l'état du joueur.
    pub(crate) fn update_water_fx(&mut self, dt: f32) {
        let body = self.client.body.body;
        let (splash, swimming) = (body.splash, body.in_liquid);
        let flat = Vec2::new(body.velocity.x, body.velocity.z);
        let (speed, heading) = (flat.length(), flat.normalize_or_zero());
        let eye = body.eye();
        // L'heure du serveur (voir `fluids/swell.rs`), celle des poses qu'on dessine.
        let seconds = f64::from(self.client.view.entities.frame_now())
            * f64::from(voxel_sim::player::movement::STEP_SECONDS);
        let swell = Swell::new(seconds, self.client.weather.overcast);
        self.client.water_fx.swell = swell;
        self.client.renderer.swell = [swell.time, swell.strength];
        self.client.water_fx.follow_water(
            self.client.view.world(),
            eye,
            self.client.camera.forward_flat(),
            dt,
        );
        let weather = &self.client.weather;
        if weather.precipitation() == Precipitation::Rain {
            self.client
                .water_fx
                .rain_on_water(self.client.view.world(), eye, weather.amount(), dt);
        }
        self.client
            .water_fx
            .waterfalls(self.client.view.world(), eye, dt);
        self.client
            .water_fx
            .ship_wakes(&self.client.view.entities.grids(), eye, dt);
        self.client.water_fx.item_impacts(
            &self.client.view.entities,
            self.client.view.world(),
            body.eye(),
            dt,
        );
        self.client.water_fx.update(
            dt,
            self.client.view.world(),
            Swimmer {
                feet: body.position,
                eye: body.eye(),
                splash,
                speed,
                heading,
                swimming,
            },
        );
        if self.client.water_fx.ripples.step(dt) {
            self.client
                .renderer
                .set_ripples(&self.client.water_fx.ripples);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn immersion_reaches_the_top_of_a_deep_column() {
        let mut world = World::new();
        let water = world.registry().id("core:water").unwrap();
        for y in 0..12 {
            world.set_block(glam::IVec3::new(0, y, 0), water);
        }
        assert_eq!(submerged_surface(&world, Vec3::splat(0.5)), Some(11.875));
        assert_eq!(submerged_surface(&world, Vec3::new(0.5, 11.9, 0.5)), None);
    }
}
