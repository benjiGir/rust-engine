//! Mâchoire à pivot, tringlerie de décrochage et tampons télescopiques.

use std::{collections::HashMap, f32::consts::FRAC_PI_2};

use engine_render::CubeInstance;
use engine_voxel::{BlockDef, GridId, block_facing};
use glam::{IVec3, Quat, Vec3};
use voxel_sim::net::player_view::RailMotion;

use super::train_cab::{BRASS, CAST, Fitting, OXIDE, STEEL};

#[derive(Default)]
pub(super) struct Motion {
    impacts: HashMap<(GridId, bool), Impact>,
    releases: HashMap<(GridId, IVec3), f32>,
}

#[derive(Clone, Copy)]
struct Impact {
    at: f32,
    start: f32,
    peak: f32,
}

const COMPRESSION_END: f32 = 0.39;
const RELEASE_END: f32 = 0.49;

fn ease(value: f32) -> f32 {
    let v = value.clamp(0.0, 1.0);
    v * v * (3.0 - 2.0 * v)
}

impl Impact {
    fn compression(self, now: f32) -> f32 {
        let age = now - self.at;
        if age < 0.055 {
            self.start + (self.peak - self.start) * ease(age / 0.055)
        } else {
            self.peak * (1.0 - ease((age - 0.055) / (COMPRESSION_END - 0.055)))
        }
    }
}

impl Motion {
    pub(super) fn receive(&mut self, motion: RailMotion, now: f32) {
        match motion {
            RailMotion::Impact { ends, force } => {
                for end in ends {
                    let start = self.compression(end, now);
                    self.impacts.insert(
                        end,
                        Impact {
                            at: now,
                            start,
                            peak: start.max(f32::from(force) / 255.0),
                        },
                    );
                }
            }
            RailMotion::Release { car, cell } => {
                self.releases.insert((car, cell), now);
            }
            _ => {}
        }
    }

    pub(super) fn expire(&mut self, now: f32) {
        self.impacts.retain(|_, hit| now - hit.at < COMPRESSION_END);
        self.releases.retain(|_, at| now - *at < RELEASE_END);
    }

    pub(super) fn compression(&self, end: (GridId, bool), now: f32) -> f32 {
        self.impacts
            .get(&end)
            .map_or(0.0, |hit| hit.compression(now))
    }

    pub(super) fn release(&self, car: GridId, cell: IVec3, now: f32) -> Option<f32> {
        self.releases
            .get(&(car, cell))
            .map(|&at| (now - at).max(0.0))
    }
}

pub(super) fn handle_pull(age: f32) -> f32 {
    ease(age / 0.10) * (1.0 - ease((age - 0.19) / (RELEASE_END - 0.19)))
}

fn front_texture(def: &BlockDef) -> u32 {
    let forward = block_facing(def).unwrap_or(IVec3::NEG_Z);
    let axis = if forward.x == 0 { 2 } else { 0 };
    def.face_texture(axis, forward[axis] > 0)
}

/// Le secteur fixe guide une seule mâchoire, comme sur une tête d'attelage à pivot vertical.
pub(super) fn coupling(
    frame: &Fitting,
    def: &BlockDef,
    closure: f32,
    pull: f32,
    out: &mut Vec<CubeInstance>,
) {
    let id = Quat::IDENTITY;
    let upright = Quat::from_rotation_x(FRAC_PI_2);
    let guard = Quat::from_rotation_y(-0.15);
    let plate = Vec3::new(0.146, 0.166, 0.176);
    let rub = front_texture(def);
    let steel = |part: CubeInstance| {
        part.with_surface(
            [rub; 3],
            Vec3::new(0.25, 0.37, 0.32),
            Vec3::new(0.70, 0.62, 0.68),
            false,
            1.0,
        )
    };
    out.extend([
        steel(frame.piece(
            Vec3::new(5.15, 8.0, 4.65),
            Vec3::new(2.95, 4.30, 6.35),
            Vec3::ONE,
            guard,
        )),
        frame.piece(
            Vec3::new(5.4, 8.0, 1.72),
            Vec3::new(2.82, 3.42, 2.09),
            plate,
            Quat::from_rotation_y(-0.53),
        ),
        frame.piece(
            Vec3::new(6.7, 8.0, 1.65),
            Vec3::new(1.75, 2.56, 1.02),
            STEEL,
            guard,
        ),
        frame.piece(
            Vec3::new(8.75, 8.0, 7.5),
            Vec3::new(4.85, 4.18, 2.16),
            CAST,
            id,
        ),
    ]);

    let pivot = Vec3::new(10.24, 8., 6.70);
    let swing = Quat::from_rotation_y((-44.0 + 51.0 * closure).to_radians());
    let tip = pivot + swing * Vec3::new(-0.09, 0.0, -4.17);
    out.extend([
        frame
            .piece(pivot, Vec3::new(3.66, 3.66, 5.26), CAST, upright)
            .with_cylinder(),
        frame
            .piece(
                pivot + Vec3::Y * 2.74,
                Vec3::new(1.58, 1.58, 0.32),
                STEEL,
                upright,
            )
            .with_cylinder(),
        steel(frame.piece(
            pivot + swing * Vec3::new(0., 0., -2.35),
            Vec3::new(2.28, 4.04, 4.73),
            Vec3::ONE,
            swing,
        )),
        frame.piece(
            tip + swing * Vec3::new(-0.64, 0., -0.75),
            Vec3::new(2.90, 3.25, 1.78),
            plate,
            swing,
        ),
        frame.piece(
            tip + swing * Vec3::new(-1.61, 0., -0.52),
            Vec3::new(1.16, 2.52, 1.28),
            STEEL,
            swing,
        ),
    ]);
    // Levier latéral et biellette qui remonte la goupille du verrou.
    let latch = pivot + Vec3::Y * (2.70 + pull * 0.96);
    out.push(
        frame
            .piece(latch, Vec3::new(0.75, 0.75, 1.4), BRASS, upright)
            .with_cylinder(),
    );
    let heel = Vec3::new(12.05, 9.40, 11.87);
    let lever = Quat::from_rotation_z(-0.16 - pull * 1.03);
    let grip = heel + lever * Vec3::Y * 3.18;
    out.extend([
        frame
            .piece(heel, Vec3::new(1.77, 1.77, 1.18), CAST, id)
            .with_cylinder(),
        frame.piece(
            heel + lever * Vec3::Y * 1.59,
            Vec3::new(0.65, 3.18, 0.63),
            STEEL,
            lever,
        ),
        frame
            .piece(grip, Vec3::new(1.22, 1.22, 2.25), OXIDE, id)
            .with_cylinder(),
    ]);
    let link_at = heel + lever * Vec3::Y * 0.71;
    let link = latch - link_at;
    out.push(
        frame
            .piece(
                (link_at + latch) * 0.5,
                Vec3::new(0.40, 0.40, link.length()),
                STEEL,
                Quat::from_rotation_arc(Vec3::Z, link.normalize()),
            )
            .with_cylinder(),
    );
}

pub(super) fn buffer(
    frame: &Fitting,
    def: &BlockDef,
    compression: f32,
    out: &mut Vec<CubeInstance>,
) {
    let id = Quat::IDENTITY;
    let stroke = 2.55 * compression;
    let face = front_texture(def);
    for x in [4.0, 12.0] {
        let at = |z| Vec3::new(x, 8.0, z);
        let head = 2.73 + stroke;
        let stem = 9.85 - head;
        out.extend([
            frame
                .piece(at(9.58), Vec3::new(4.06, 4.06, 1.35), CAST, id)
                .with_cylinder(),
            frame
                .piece(at(8.82), Vec3::new(2.68, 2.68, 0.40), BRASS * 0.81, id)
                .with_cylinder(),
            frame
                .piece(at(head + stem * 0.5), Vec3::new(2.0, 2.0, stem), STEEL, id)
                .with_cylinder(),
        ]);
        for fraction in [0.26, 0.46, 0.66] {
            out.push(
                frame
                    .piece(
                        at(head + stem * fraction),
                        Vec3::new(3.18, 3.18, 0.58),
                        CAST,
                        id,
                    )
                    .with_cylinder(),
            );
        }
        let edge = def.face_textures[1];
        out.extend([
            frame
                .piece(at(head + 0.64), Vec3::new(4.50, 4.50, 1.22), CAST, id)
                .with_cylinder(),
            frame
                .piece(at(head), Vec3::new(6.18, 6.18, 0.63), Vec3::ONE, id)
                .with_surface([edge; 3], Vec3::ZERO, Vec3::ONE, false, 1.0)
                .with_ends(face, edge)
                .with_cylinder(),
        ]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_hit_end_compresses_and_repeated_hits_stay_continuous() {
        let mut motion = Motion::default();
        let ends = [(GridId(1), true), (GridId(2), false)];
        motion.receive(RailMotion::Impact { ends, force: 128 }, 0.0);
        let compressed = motion.compression(ends[0], 0.055);
        assert!((compressed - 0.5).abs() < 0.01);
        assert_eq!(motion.compression((GridId(1), false), 0.055), 0.0);
        motion.receive(RailMotion::Impact { ends, force: 255 }, 0.055);
        assert_eq!(motion.compression(ends[0], 0.055), compressed);
        assert!(motion.compression(ends[1], 0.11) > compressed);
        motion.expire(0.5);
        assert_eq!(motion.compression(ends[0], 0.5), 0.0);
    }

    #[test]
    fn the_release_handle_returns_to_its_rest() {
        assert_eq!(handle_pull(0.0), 0.0);
        assert_eq!(handle_pull(0.10), 1.0);
        assert!(handle_pull(0.35) > 0.1);
        assert_eq!(handle_pull(RELEASE_END), 0.0);
    }
}
