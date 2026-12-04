//! Les effets brefs sont déclenchés par le serveur. Leurs particules ne touchent pas la simulation.

use std::collections::HashMap;

use engine_render::CubeInstance;
use engine_voxel::{GridId, World};
use glam::{IVec3, Quat, Vec3};
use voxel_sim::net::player_view::RailMotion;

use super::steam_models::Spout;
use super::train_cab::{BRASS, CAST, OXIDE, STEEL};

#[derive(Default)]
pub(super) struct Effects {
    wrecks: Vec<(f32, [Vec3; 2], Vec3)>,
    jacks: Vec<(f32, Vec3)>,
    doors: HashMap<(GridId, IVec3), f32>,
    vents: HashMap<(GridId, IVec3), f32>,
    pours: HashMap<IVec3, Pour>,
}

struct Pour {
    target: Vec3,
    start: f32,
    last: f32,
}

fn smooth(t: f32) -> f32 {
    let v = t.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

impl Effects {
    pub(super) fn receive(&mut self, motion: RailMotion, now: f32) {
        match motion {
            RailMotion::Derail { contacts, travel } => self.wrecks.push((now, contacts, travel)),
            RailMotion::Jack { base } => self.jacks.push((now, base)),
            RailMotion::FireDoor { car, cell } => {
                self.doors.insert((car, cell), now);
            }
            RailMotion::SteamJet { car, cell } => {
                self.vents.insert((car, cell), now);
            }
            RailMotion::FillColumn { column, target } => {
                let pour = self.pours.entry(column).or_insert(Pour {
                    target,
                    start: now,
                    last: now,
                });
                if now - pour.last > 0.67 {
                    pour.start = now;
                }
                pour.last = now;
                pour.target = target;
            }
            _ => {}
        }
    }

    pub(super) fn expire(&mut self, now: f32) {
        self.wrecks.retain(|(at, _, _)| now - *at < 1.46);
        self.jacks.retain(|(at, _)| now - *at < 1.10);
        self.doors.retain(|_, at| now - *at < 2.10);
        self.vents.retain(|_, at| now - *at < 1.35);
        self.pours.retain(|_, p| now - p.last < 0.92);
    }

    pub(super) fn door(&self, car: GridId, cell: IVec3, now: f32) -> f32 {
        self.doors.get(&(car, cell)).map_or(0.0, |at| {
            let age = now - at;
            smooth(age / 0.16) * (1.0 - smooth((age - 1.72) / 0.38))
        })
    }

    pub(super) fn vent(&self, car: GridId, cell: IVec3, now: f32) -> Option<f32> {
        self.vents.get(&(car, cell)).map(|&at| (now - at).max(0.0))
    }

    pub(super) fn spout(&self, column: IVec3, now: f32) -> Spout {
        self.pours.get(&column).map_or_else(Spout::default, |pour| {
            let centre = column.as_vec3() + Vec3::splat(0.5);
            let d = pour.target - centre;
            let turn =
                smooth((now - pour.start) / 0.23) * (1.0 - smooth((now - pour.last - 0.56) / 0.36));
            let (length, height) = (
                d.x.hypot(d.z),
                (pour.target.y - column.y as f32) * 16.0 + 4.0,
            );
            Spout {
                yaw: (-d.x).atan2(-d.z) * turn,
                length: 11.0 + ((16.0 * length).clamp(7.5, 66.0) - 11.0) * turn,
                height: 15.2 + (height.clamp(15.2, 64.0) - 15.2) * turn,
            }
        })
    }

    pub(super) fn draw(&self, world: &World, eye: Vec3, now: f32, out: &mut Vec<CubeInstance>) {
        let near = |at: Vec3| at.distance_squared(eye) <= 84.0 * 84.0;
        for &(at, marks, travel) in &self.wrecks {
            for (i, p) in marks.into_iter().enumerate() {
                if near(p) && (i == 0 || p.distance_squared(marks[0]) > 0.04) {
                    wreck(world, p, travel, now - at, i as u32 * 37, out);
                }
            }
        }
        for &(at, base) in &self.jacks {
            if near(base) {
                jack(world, base, now - at, out);
            }
        }
        for (&column, pour) in &self.pours {
            let age = now - pour.start;
            let centre = column.as_vec3() + Vec3::splat(0.5);
            let valve = world.registry().def(world.block(column)).rail_fitting();
            if !near(centre)
                || age < 0.13
                || now - pour.last > 0.60
                || valve != Some(engine_voxel::RailFitting::WaterColumn)
            {
                continue;
            }
            let spout = self.spout(column, now);
            let from = centre
                + Quat::from_rotation_y(spout.yaw) * Vec3::NEG_Z * (spout.length / 16.0)
                + Vec3::Y * ((spout.height - 2.45) / 16.0 - 0.5);
            water(world, from, pour.target, now, out);
        }
    }
}

fn noise(i: u32) -> f32 {
    let n = i.wrapping_mul(1_597_334_677).wrapping_add(1_013_904_223);
    ((n ^ n.rotate_left(13)) >> 8) as f32 / 16_777_216.0
}

fn light(world: &World, p: Vec3) -> [f32; 2] {
    let (a, b) = world.light((p + Vec3::Y * 0.2).floor().as_ivec3());
    [f32::from(a) / 15.0, f32::from(b) / 15.0]
}

fn mist(world: &World, p: Vec3, size: Vec3, shade: Vec3, alpha: f32) -> CubeInstance {
    let [a, b] = light(world, p);
    CubeInstance::new(p, size, shade)
        .with_surface([0; 3], Vec3::ZERO, Vec3::ONE, false, alpha.clamp(0.0, 1.0))
        .with_light(a, b)
}

fn wreck(
    world: &World,
    mark: Vec3,
    travel: Vec3,
    age: f32,
    seed: u32,
    out: &mut Vec<CubeInstance>,
) {
    let axis = travel.with_y(0.0).try_normalize().unwrap_or(Vec3::Z);
    let cross = axis.cross(Vec3::Y);
    for i in 0..28 {
        let id = i + seed;
        let t = age - i as f32 * 0.012;
        let life = 0.68 + noise(id + 91) * 0.43;
        if t < 0.0 || t >= life {
            continue;
        }
        let scatter = cross * (noise(id + 9) - 0.5) * 2.1 + axis * (noise(id + 19) * 1.3 + 0.32);
        let point =
            mark + scatter * t + Vec3::Y * (0.15 + t * (1.60 - t) * 1.1 + noise(id + 5) * 0.27);
        let tint = Vec3::new(0.43, 0.325, 0.24) * (0.78 + noise(id + 102) * 0.26);
        out.push(
            mist(
                world,
                point,
                Vec3::splat(0.09 + t * 0.47),
                tint,
                0.32 * (1.0 - t / life),
            )
            .with_soft_particle(),
        );
    }
    for i in 0..21 {
        let id = i + seed + 300;
        let t = age - i as f32 * 0.008;
        let life = 0.19 + noise(id + 84) * 0.30;
        if t < 0.0 || t >= life {
            continue;
        }
        let velocity = axis * (2.8 + noise(id + 51) * 2.7)
            + cross * (noise(id + 25) - 0.5) * 4.0
            + Vec3::Y * (noise(id + 123) * 2. + 0.7);
        let point = mark + velocity * t - Vec3::Y * (4.4 * t * t);
        let direction = (velocity - Vec3::Y * (8.8 * t)).normalize_or_zero();
        let k = 1.0 - t / life;
        out.push(
            CubeInstance::new(
                point,
                Vec3::new(0.024, 0.024, 0.06 + 0.18 * k),
                Vec3::new(1.45 + 0.65 * k, 0.38 + 0.63 * k, 0.035 + 0.22 * k),
            )
            .with_orientation(Quat::from_rotation_arc(Vec3::Z, direction))
            .with_surface([0; 3], Vec3::ZERO, Vec3::ONE, false, 0.15 + 0.83 * k)
            .with_light(0.0, 1.0),
        );
    }
}

pub(super) fn steam(
    world: &World,
    top: Vec3,
    direction: Vec3,
    age: f32,
    out: &mut Vec<CubeInstance>,
) {
    for i in 0..32 {
        let t = age - i as f32 * 0.023;
        if !(0.0..0.59).contains(&t) {
            continue;
        }
        let drift = Vec3::new(noise(i + 1) - 0.5, noise(i + 9) * 0.25, noise(i + 51) - 0.5);
        let point = top + direction * (t * (3.25 - 1.25 * t)) + drift * (0.1 + 0.7 * t);
        let size = 0.052 + 0.37 * t;
        let life = 1.0 - t / 0.59;
        out.push(
            mist(
                world,
                point,
                Vec3::new(size, size * (1.12 + 0.36 * life), size),
                Vec3::new(0.81, 0.89, 0.91),
                0.47 * life,
            )
            .with_soft_particle(),
        );
    }
}

fn water(world: &World, from: Vec3, to: Vec3, now: f32, out: &mut Vec<CubeInstance>) {
    for i in 0..13 {
        let t = (now * 2.7 + i as f32 / 13.0).fract();
        let fall = |q: f32| {
            let mut p = from.lerp(to, q);
            p.y = from.y + (to.y - from.y) * q * q;
            p
        };
        let p = fall(t);
        let d = fall((t + 0.09).min(1.0)) - p;
        if d.length_squared() < 1e-6 {
            continue;
        }
        out.push(
            mist(
                world,
                p,
                Vec3::new(0.068, 0.068, d.length() + 0.08),
                Vec3::new(0.38, 0.66, 0.81),
                0.66,
            )
            .with_orientation(Quat::from_rotation_arc(Vec3::Z, d.normalize())),
        );
    }
    for i in 0..6 {
        let t = (now * 4.3 + i as f32 / 6.0).fract();
        let drift = Vec3::new(noise(i + 73) - 0.5, 0.0, noise(i + 311) - 0.5);
        let p = to + drift * t * 0.65 + Vec3::Y * (t * (1.0 - t) * 0.68);
        out.push(
            mist(
                world,
                p,
                Vec3::splat(0.053),
                Vec3::new(0.54, 0.8, 0.9),
                0.65 * (1.0 - t),
            )
            .with_soft_particle(),
        );
    }
}

fn jack(world: &World, base: Vec3, t: f32, out: &mut Vec<CubeInstance>) {
    let [sky, block] = light(world, base);
    let vertical = Quat::from_rotation_x(std::f32::consts::FRAC_PI_2);
    let lift = 0.14 + 0.44 * smooth(t / 0.40) * (1.0 - smooth((t - 0.73) / 0.37));
    let render = |at, size, tint, turn| {
        CubeInstance::new(base + at, size, tint)
            .with_orientation(turn)
            .with_light(sky, block)
    };
    let q = Quat::IDENTITY;
    out.push(render(
        Vec3::Y * 0.045,
        Vec3::new(0.41, 0.09, 0.41),
        CAST,
        q,
    ));
    out.push(render(Vec3::Y * 0.16, Vec3::new(0.25, 0.24, 0.25), OXIDE, vertical).with_cylinder());
    out.push(
        render(
            Vec3::Y * (0.13 + lift * 0.5),
            Vec3::new(0.115, 0.115, lift),
            BRASS,
            vertical,
        )
        .with_cylinder(),
    );
    out.push(render(
        Vec3::Y * (0.13 + lift),
        Vec3::new(0.27, 0.06, 0.25),
        STEEL,
        q,
    ));
    for x in [-0.143, 0.143] {
        for z in [-0.143, 0.143] {
            out.push(
                render(
                    Vec3::new(x, 0.102, z),
                    Vec3::new(0.045, 0.045, 0.022),
                    STEEL,
                    vertical,
                )
                .with_cylinder(),
            );
        }
    }
    for (y, r, h, tint) in [
        (0.117, 0.154, 0.037, CAST),
        (0.239, 0.139, 0.046, CAST),
        (0.274, 0.104, 0.033, STEEL),
    ] {
        out.push(render(Vec3::Y * y, Vec3::new(2. * r, 2. * r, h), tint, vertical).with_cylinder());
    }
    for z in [-0.083, 0.083] {
        out.push(render(
            Vec3::new(0.0, 0.165 + lift, z),
            Vec3::new(0.238, 0.023, 0.031),
            CAST,
            q,
        ));
    }
    out.push(render(
        Vec3::new(0.114, 0.153, 0.),
        Vec3::new(0.14, 0.115, 0.118),
        CAST,
        q,
    ));
    let pump = Quat::from_rotation_z(-0.74 + (t * std::f32::consts::TAU * 4.0).sin() * 0.32);
    let hinge = Vec3::new(0.08, 0.16, 0.);
    out.push(render(
        hinge + pump * (Vec3::Y * 0.20),
        Vec3::new(0.051, 0.40, 0.051),
        STEEL,
        pump,
    ));
    out.push(render(
        hinge + pump * (Vec3::Y * 0.38),
        Vec3::new(0.080, 0.14, 0.076),
        OXIDE,
        pump,
    ));
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_spout_rests_after_the_real_transfer_ends() {
        let mut fx = Effects::default();
        fx.receive(
            RailMotion::FillColumn {
                column: IVec3::ZERO,
                target: Vec3::new(2., 1.4, 0.5),
            },
            0.,
        );
        let open = fx.spout(IVec3::ZERO, 0.35);
        assert!(open.yaw < -1.5 && open.length > 23.);
        fx.expire(1.);
        assert_eq!(fx.spout(IVec3::ZERO, 1.).length, 11.);
    }
}
