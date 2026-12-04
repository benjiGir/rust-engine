//! Effets courts déclenchés par les ateliers de la simulation.

use std::collections::VecDeque;

use engine_render::CubeInstance;
use engine_voxel::{SPRINKLER_DROP, SPRINKLER_REACH, WorkshopAir, WorkshopEffect, World};
use glam::{Quat, Vec3};

const MAX_PULSES: usize = 96;
const REACH: f32 = 64.0;

#[derive(Default)]
pub(super) struct WorkshopFx {
    pulses: VecDeque<(WorkshopEffect, f32)>,
}

impl WorkshopFx {
    pub(super) fn receive(&mut self, effect: WorkshopEffect, now: f32) {
        if self.pulses.len() == MAX_PULSES {
            self.pulses.pop_front();
        }
        self.pulses.push_back((effect, now));
    }

    pub(super) fn draw(&mut self, world: &World, eye: Vec3, now: f32, out: &mut Vec<CubeInstance>) {
        self.pulses
            .retain(|(effect, start)| now - start < duration(*effect));
        for &(effect, start) in &self.pulses {
            let at = effect.origin();
            if eye.distance_squared(at) > REACH * REACH {
                continue;
            }
            let age = (now - start).max(0.0);
            let seed = at.x.to_bits() ^ at.y.to_bits() ^ at.z.to_bits() ^ start.to_bits();
            match effect {
                WorkshopEffect::Spray {
                    at,
                    right,
                    forward,
                    tint,
                    mist,
                } => spray(world, out, [at, right, forward], tint, mist, age, seed),
                WorkshopEffect::Arc { from, to } => electric(out, from, to, age, seed),
                WorkshopEffect::Charge { from, to } => charge(out, from, to, age, seed),
                WorkshopEffect::Air { from, to, kind } => air(out, from, to, kind, age, seed),
            }
        }
    }
}

fn duration(effect: WorkshopEffect) -> f32 {
    match effect {
        WorkshopEffect::Spray { mist: true, .. } => 1.53,
        WorkshopEffect::Spray { .. } => 1.38,
        WorkshopEffect::Arc { .. } => 0.21,
        WorkshopEffect::Charge { .. } => 0.37,
        WorkshopEffect::Air { .. } => 0.62,
    }
}

fn noise(seed: u32) -> f32 {
    let mut x = seed.wrapping_add(0x9e37_79b9);
    x = (x ^ (x >> 16)).wrapping_mul(0x7feb_352d);
    ((x ^ (x >> 15)) >> 8) as f32 / 16_777_216.0
}

fn beam(from: Vec3, to: Vec3, width: f32, color: Vec3, opacity: f32) -> CubeInstance {
    let along = to - from;
    let rotation = Quat::from_rotation_arc(Vec3::Y, along.try_normalize().unwrap_or(Vec3::Y));
    let mut part = CubeInstance::new(
        (from + to) * 0.5,
        Vec3::new(width, along.length(), width),
        color,
    )
    .with_orientation(rotation)
    .with_light(1.0, 1.0);
    part.opacity = opacity;
    part
}

fn particle(at: Vec3, size: f32, tint: Vec3, alpha: f32) -> CubeInstance {
    let mut part = CubeInstance::new(at, Vec3::splat(size), tint).with_soft_particle();
    part.opacity = alpha;
    part
}

fn spray(
    world: &World,
    out: &mut Vec<CubeInstance>,
    [at, right, forward]: [Vec3; 3],
    [r, g, b, alpha]: [f32; 4],
    mist: bool,
    age: f32,
    seed: u32,
) {
    let reach = SPRINKLER_REACH;
    let color = Vec3::new(r, g, b).lerp(Vec3::ONE, if mist { 0.27 } else { 0.37 });
    let fall = right.cross(forward);
    let count = if mist { 1 } else { 2 };
    let side = reach * 2 + 1;
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            for drop in 0..count {
                let key = seed.wrapping_add(
                    ((dx + reach) + (dz + reach) * side + drop * side * side) as u32 * 7,
                );
                let lag = noise(key) * 0.31 + drop as f32 * 0.15;
                let t = (age - lag) / if mist { 1.16 } else { 0.91 };
                if !(0.0..1.0).contains(&t) {
                    continue;
                }
                let x = dx as f32 + (noise(key.wrapping_add(1)) - 0.5) * 0.84;
                let z = dz as f32 + (noise(key.wrapping_add(2)) - 0.5) * 0.84;
                let spread = t * (2.0 - t);
                let down = (SPRINKLER_DROP as f32 + 0.25) * t.powi(2);
                let at = at + (right * x + forward * z) * spread + fall * down;
                let cell = at.floor().as_ivec3();
                if world.is_solid(cell)
                    && let Some(boxes) = world.collision_boxes(cell)
                {
                    let local = at - cell.as_vec3();
                    if boxes.is_empty()
                        || boxes
                            .iter()
                            .any(|b| local.cmpge(b.min).all() && local.cmple(b.max).all())
                    {
                        continue;
                    }
                }
                let fade = (t * 12.0).min(1.0) * ((1.0 - t) * 5.0).min(1.0) * alpha;
                let (sky, block) = world.light(cell);
                let drop = if mist {
                    particle(at, 0.11 + 0.64 * t, color, 0.43 * fade)
                } else {
                    let trail =
                        fall * (0.03 + t * 0.075) + (right * x + forward * z) * (1.0 - t) * 0.026;
                    beam(at - trail, at, 0.026, color, fade * 0.85)
                };
                out.push(drop.with_light(f32::from(sky) / 15., f32::from(block) / 15.));
            }
        }
    }
}

fn electric(out: &mut Vec<CubeInstance>, from: Vec3, to: Vec3, age: f32, seed: u32) {
    let delta = to - from;
    let along = delta.normalize_or_zero();
    let across = along.cross(Vec3::Y).try_normalize().unwrap_or(Vec3::X);
    let cross = across.cross(along);
    let width = 0.025 + 0.035 * (1.0 - age / 0.21);
    let flicker = seed.wrapping_add((age * 38.0) as u32 * 71);
    let opacity = (1.0 - age / 0.21).sqrt();
    let mut prev = from;
    for i in 1..=8 {
        let t = i as f32 / 8.0;
        let key = flicker.wrapping_add(i * 3);
        let scatter = if i == 8 {
            0.0
        } else {
            delta.length().min(2.0) * 0.12
        };
        let offset = across * (noise(key) - 0.5) + cross * (noise(key.wrapping_add(1)) - 0.5);
        let at = from.lerp(to, t) + offset * scatter;
        out.push(beam(
            prev,
            at,
            width * 2.1,
            Vec3::new(0.17, 0.46, 1.0),
            opacity * 0.33,
        ));
        out.push(beam(prev, at, width, Vec3::new(0.78, 0.93, 1.0), opacity));
        if i == 2 || i == 6 {
            let fork = at + (at - prev) * 0.45 + across * (noise(key.wrapping_add(2)) - 0.5) * 0.53;
            out.push(beam(
                at,
                fork,
                width * 0.47,
                Vec3::new(0.32, 0.67, 1.0),
                opacity,
            ));
        }
        prev = at;
    }
}

fn charge(out: &mut Vec<CubeInstance>, from: Vec3, to: Vec3, age: f32, seed: u32) {
    let blue = Vec3::new(0.24, 0.68, 1.0);
    let fade = 1.0 - age / 0.37;
    out.push(particle(from, 0.21 + age * 0.28, blue, fade * 0.56).with_light(1.0, 1.0));
    for i in 0..7 {
        let key = seed.wrapping_add(i * 5);
        let t = (age * (3.4 + noise(key) * 2.2) + i as f32 * 0.14).fract();
        let angle = noise(key.wrapping_add(1)) * std::f32::consts::TAU;
        let radius = t * (1.0 - t) * 0.7;
        let at = from.lerp(to, t) + Vec3::new(angle.cos(), 0.0, angle.sin()) * radius;
        let tip = at + (from - to).normalize_or_zero() * 0.045;
        out.push(beam(at, tip, 0.016, blue.lerp(Vec3::ONE, t * 0.7), fade));
    }
}

fn air(out: &mut Vec<CubeInstance>, from: Vec3, to: Vec3, kind: WorkshopAir, age: f32, seed: u32) {
    let tint = match kind {
        WorkshopAir::Frost => Vec3::new(0.64, 0.84, 0.99),
        WorkshopAir::Grit => Vec3::new(0.59, 0.38, 0.19),
        WorkshopAir::Dye(tint) => Vec3::from_array(tint).lerp(Vec3::ONE, 0.16),
    };
    let across = (to - from).normalize_or_zero().cross(Vec3::Y);
    for i in 0..12 {
        let key = seed.wrapping_add(i * 5);
        let t = (age - noise(key) * 0.17) / 0.43;
        if !(0.0..1.0).contains(&t) {
            continue;
        }
        let spread = 0.12 + t * 0.45;
        let side = across * (noise(key.wrapping_add(1)) - 0.5);
        let lift = Vec3::Y * noise(key.wrapping_add(2)) * t * 0.54;
        let at = from.lerp(to, t) + side * spread + lift;
        let fade = (t * 7.0).min(1.0) * (1.0 - t);
        match kind {
            WorkshopAir::Frost => {
                let frost = particle(at, 0.07 + 0.08 * t, tint, fade * 0.75);
                out.push(if i % 3 == 0 {
                    frost.with_light(1., 0.4)
                } else {
                    frost
                });
            }
            WorkshopAir::Grit => {
                let tip = at - (to - from) * 0.024;
                out.push(beam(at, tip, 0.023, tint, fade * 0.9));
            }
            WorkshopAir::Dye(_) => out.push(particle(at, 0.16 + 0.36 * t, tint, fade * 0.63)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sprinkler_spreads_drops_over_the_five_cell_square() {
        let mut fx = WorkshopFx::default();
        let at = Vec3::new(0.5, 10.31, 0.5);
        fx.receive(
            WorkshopEffect::Spray {
                at,
                right: Vec3::X,
                forward: Vec3::Z,
                tint: [0.24, 0.53, 0.91, 0.77],
                mist: false,
            },
            0.0,
        );
        let mut out = Vec::new();
        fx.draw(&World::new(), at, 0.8, &mut out);
        assert!(out.len() > 25);
        let offsets: Vec<_> = out
            .iter()
            .map(|p| Vec3::from_array(p.center) - at)
            .collect();
        assert!(
            offsets
                .iter()
                .all(|p| p.x.abs() < 2.5 && p.z.abs() < 2.5 && p.y < 0.0)
        );
        for axis in [0, 2] {
            assert!(offsets.iter().any(|p| p[axis] < -1.5));
            assert!(offsets.iter().any(|p| p[axis] > 1.5));
        }
    }
}
