//! Les pièces de cabine dessinent la même mécanique au sol et dans le repère du train.

use std::collections::HashMap;
use std::f32::consts::FRAC_PI_2;

use engine_render::CubeInstance;
use engine_voxel::{BlockDef, RailFitting, Spinner, SubGrid, World};
use glam::{IVec3, Quat, Vec3};
use voxel_sim::net::protocol::TrainInstruments;

use crate::client::world::spinning::Spinning;

use super::rail_ends::{self, Motion};
use super::{rail_effects, steam_models};

const DRAW_RANGE: f32 = 96.0;
pub(super) const STEEL: Vec3 = Vec3::new(0.25, 0.29, 0.31);
pub(super) const CAST: Vec3 = Vec3::new(0.093, 0.112, 0.121);
pub(super) const BRASS: Vec3 = Vec3::new(0.53, 0.33, 0.127);
pub(super) const OXIDE: Vec3 = Vec3::new(0.42, 0.056, 0.034);
const GRIP: Vec3 = Vec3::new(0.090, 0.031, 0.018);

#[derive(Default)]
pub(super) struct CabModels {
    pub(super) pieces: Vec<Spinner>,
    values: HashMap<IVec3, f32>,
    last_time: Option<f32>,
}

pub(super) struct Frame<'a> {
    pub scene: &'a World,
    pub eye: Vec3,
    pub now: f32,
    pub ends: &'a Motion,
    pub fx: &'a rail_effects::Effects,
}

fn brake_angle(engaged: bool) -> f32 {
    (if engaged { 48.0_f32 } else { -31.0 }).to_radians()
}

fn notch_angle(notch: i8) -> f32 {
    (-24.0 + f32::from(notch.clamp(-1, 4)) * 16.0).to_radians()
}

/// Au zéro, l'aiguille est en bas à gauche quand on regarde la face -Z du cadran.
fn needle_angle(value: f32) -> f32 {
    (-45.0 + 270.0 * value).to_radians()
}

fn target(part: RailFitting, cell: IVec3, input: &TrainInstruments) -> f32 {
    match part {
        RailFitting::Brake { engaged } => brake_angle(engaged),
        RailFitting::Buffer
        | RailFitting::Drum
        | RailFitting::SafetyValve
        | RailFitting::WaterColumn => 0.0,
        RailFitting::Firebox => input
            .heat
            .filter(|&(at, _)| at == cell)
            .map_or(0.0, |(_, heat)| f32::from(heat) / 15.0),
        RailFitting::Coupler { closed } => f32::from(u8::from(closed)),
        RailFitting::Controls => {
            notch_angle(input.lever.filter(|&(at, _)| at == cell).map_or(0, |p| p.1))
        }
        RailFitting::Dial => input
            .dials
            .iter()
            .find(|&&(at, _)| at == cell)
            .map_or(0.0, |p| f32::from(p.1) / 255.0),
    }
}

fn cell_center(cell: IVec3) -> Vec3 {
    cell.as_vec3() + Vec3::splat(0.5)
}

impl CabModels {
    pub(super) fn with_parts(mut self, pieces: Vec<Spinner>) -> Self {
        self.values
            .retain(|cell, _| pieces.iter().any(|p| p.cell == *cell));
        self.pieces = pieces;
        self
    }

    pub(super) fn draw(
        &mut self,
        grid: &SubGrid,
        input: &TrainInstruments,
        frame: &Frame<'_>,
        out: &mut Vec<CubeInstance>,
    ) {
        let Frame {
            scene,
            eye,
            now,
            ends,
            fx,
        } = *frame;
        let dt = (now - self.last_time.replace(now).unwrap_or(now)).clamp(0.0, 0.1);
        let easing = 1.0 - (-18.0 * dt).exp();
        let world = grid.world();
        for spinner in &self.pieces {
            let at = grid.to_world(cell_center(spinner.cell));
            if at.distance_squared(eye) > DRAW_RANGE * DRAW_RANGE {
                continue;
            }
            let def = world.registry().def(spinner.block);
            let Some(part) = def.rail_fitting() else {
                continue;
            };
            let release = ends.release(grid.id, spinner.cell, now);
            let value = if part == RailFitting::Buffer {
                let front = (cell_center(spinner.cell) - grid.pivot).dot(grid.nose) >= 0.0;
                ends.compression((grid.id, front), now)
            } else {
                let wanted = if matches!(part, RailFitting::Coupler { closed: false })
                    && release.is_some_and(|age| age < 0.068)
                {
                    1.0
                } else {
                    target(part, spinner.cell, input)
                };
                let animate = self.values.entry(spinner.cell).or_insert(wanted);
                *animate += (wanted - *animate) * easing;
                *animate
            };
            let (sky, block) = scene.light((at + Vec3::Y).floor().as_ivec3());
            let light = [sky, block.max(spinner.light[1])];
            let value = if part == RailFitting::Firebox {
                value * (0.945 + 0.036 * (now * 15.0).sin() + 0.019 * (now * 29.0).cos())
            } else {
                value
            };
            let animated = match part {
                RailFitting::Firebox => fx.door(grid.id, spinner.cell, now),
                RailFitting::SafetyValve => {
                    fx.vent(grid.id, spinner.cell, now).map_or(0.0, |age| {
                        let up = grid.attitude() * Vec3::Y;
                        rail_effects::steam(scene, at + up * 0.245, up, age, out);
                        (age / 0.09).clamp(0.0, 1.0) * (1.0 - ((age - 0.60) / 0.31).clamp(0.0, 1.0))
                    })
                }
                _ => release.map_or(0.0, rail_ends::handle_pull),
            };
            Fitting::new(at, grid.attitude(), def, light).draw(part, def, value, animated, out);
        }
    }
}

pub(super) fn draw_parked_cab(
    spinning: &Spinning,
    world: &World,
    eye: Vec3,
    now: f32,
    fx: &rail_effects::Effects,
    out: &mut Vec<CubeInstance>,
) {
    for spinner in spinning.animated_cells() {
        let at = cell_center(spinner.cell);
        let def = world.registry().def(spinner.block);
        if at.distance_squared(eye) > DRAW_RANGE * DRAW_RANGE
            || world.block(spinner.cell) != spinner.block
        {
            continue;
        }
        if let Some(part) = def.rail_fitting() {
            let frame = Fitting::new(at, Quat::IDENTITY, def, spinner.light);
            if part == RailFitting::WaterColumn {
                steam_models::column(&frame, def, fx.spout(spinner.cell, now), out);
            } else {
                let value = target(part, spinner.cell, &TrainInstruments::default());
                frame.draw(part, def, value, 0.0, out);
            }
        }
    }
}

pub(super) struct Fitting {
    center: Vec3,
    turn: Quat,
    light: [f32; 2],
}

impl Fitting {
    fn new(center: Vec3, attitude: Quat, def: &BlockDef, light: [u8; 2]) -> Self {
        let facing = -f32::from(def.facing_turns()) * FRAC_PI_2;
        Self {
            center,
            turn: attitude * Quat::from_rotation_y(facing),
            light: light.map(|value| f32::from(value) / 15.0),
        }
    }

    pub(super) fn piece(&self, at: Vec3, size: Vec3, material: Vec3, local: Quat) -> CubeInstance {
        CubeInstance::new(
            self.center + self.turn * (at / 16.0 - Vec3::splat(0.5)),
            size / 16.0,
            material,
        )
        .with_orientation(self.turn * local)
        .with_light(self.light[0], self.light[1])
    }

    fn draw(
        &self,
        part: RailFitting,
        def: &BlockDef,
        value: f32,
        release: f32,
        out: &mut Vec<CubeInstance>,
    ) {
        match part {
            RailFitting::Brake { engaged } => self.brake(value, engaged, out),
            RailFitting::Controls => self.controls(value, out),
            RailFitting::Dial => self.dial(def, value, out),
            RailFitting::Coupler { .. } => rail_ends::coupling(self, def, value, release, out),
            RailFitting::Buffer => rail_ends::buffer(self, def, value, out),
            RailFitting::Firebox => steam_models::firebox(self, def, value, release, out),
            RailFitting::Drum => steam_models::drum(self, def, out),
            RailFitting::SafetyValve => steam_models::valve(self, def, release, out),
            RailFitting::WaterColumn => {
                steam_models::column(self, def, steam_models::Spout::default(), out)
            }
        }
    }

    fn brake(&self, angle: f32, engaged: bool, out: &mut Vec<CubeInstance>) {
        let pivot = Vec3::new(8.0, 5.3, 8.3);
        let cross = Quat::from_rotation_y(FRAC_PI_2);
        // Chapes, axe traversant et cliquet visible à l'extérieur du levier.
        out.push(
            self.piece(pivot, Vec3::new(2.5, 2.5, 8.4), STEEL, cross)
                .with_cylinder(),
        );
        for side in [-1.0, 1.0] {
            out.push(
                self.piece(
                    pivot + Vec3::X * (side * 4.25),
                    Vec3::new(1.7, 1.7, 0.43),
                    BRASS,
                    cross,
                )
                .with_cylinder(),
            );
        }
        for degrees in [-39.0_f32, 6.0, 51.0] {
            let turn = Quat::from_rotation_x(degrees.to_radians());
            out.push(self.piece(
                pivot + Vec3::X * 1.67 + turn * Vec3::Y * 2.45,
                Vec3::new(0.65, 4.65, 0.62),
                CAST,
                turn,
            ));
        }
        for i in 0..7 {
            let turn = Quat::from_rotation_x((-39.0 + i as f32 * 15.0).to_radians());
            let at = pivot + Vec3::X * 1.67 + turn * Vec3::Y * 4.5;
            out.push(self.piece(at, Vec3::new(0.72, 0.87, 1.37), CAST, turn));
            out.push(self.piece(
                at + turn * Vec3::Y * 0.35,
                Vec3::new(0.72, 0.30, 0.65),
                STEEL,
                turn,
            ));
        }
        self.lever(
            pivot,
            angle,
            8.1,
            3.9,
            if engaged { OXIDE } else { GRIP },
            out,
        );
    }

    fn controls(&self, angle: f32, out: &mut Vec<CubeInstance>) {
        let pivot = Vec3::new(6.6, 11.6, 5.5);
        let cross = Quat::from_rotation_y(FRAC_PI_2);
        out.push(
            self.piece(pivot, Vec3::new(1.45, 1.45, 2.8), CAST, cross)
                .with_cylinder(),
        );
        out.push(
            self.piece(
                pivot + Vec3::X * 1.48,
                Vec3::new(0.96, 0.96, 0.29),
                BRASS,
                cross,
            )
            .with_cylinder(),
        );
        for notch in -1..=4 {
            let z = pivot.z + notch_angle(notch).sin() * 3.4;
            let at = Vec3::new(8.6, 11.07, z);
            out.push(self.piece(
                at,
                Vec3::new(1.07, 0.15, 0.23),
                if notch == -1 { OXIDE } else { BRASS },
                Quat::IDENTITY,
            ));
        }
        self.lever(pivot, angle, 3.62, 3.22, GRIP, out);
    }

    fn lever(
        &self,
        pivot: Vec3,
        angle: f32,
        length: f32,
        width: f32,
        grip: Vec3,
        out: &mut Vec<CubeInstance>,
    ) {
        let arm = Quat::from_rotation_x(angle);
        let handle_at = pivot + arm * (Vec3::Y * length);
        out.push(self.piece(
            pivot + arm * Vec3::Y * (length * 0.5),
            Vec3::new(0.82, length, 0.72),
            STEEL,
            arm,
        ));
        let cross = Quat::from_rotation_y(FRAC_PI_2);
        out.push(
            self.piece(handle_at, Vec3::new(1.32, 1.32, width), grip, cross)
                .with_cylinder(),
        );
        for side in [-1.0, 1.0] {
            out.push(
                self.piece(
                    handle_at + Vec3::X * (side * width * 0.43),
                    Vec3::new(1.37, 1.37, 0.21),
                    BRASS,
                    cross,
                )
                .with_cylinder(),
            );
        }
    }

    fn dial(&self, def: &BlockDef, fraction: f32, out: &mut Vec<CubeInstance>) {
        let center = Vec3::new(8.0, 10.6, 8.2);
        let body = def.face_textures[1];
        out.push(
            self.piece(
                center,
                Vec3::new(10.3, 10.3, 4.7),
                Vec3::ONE,
                Quat::IDENTITY,
            )
            .with_surface([body; 3], Vec3::ZERO, Vec3::ONE, false, 1.0)
            .with_cylinder(),
        );
        out.push(
            self.piece(
                center.with_z(5.87),
                Vec3::new(10.6, 10.6, 0.8),
                BRASS,
                Quat::IDENTITY,
            )
            .with_cylinder(),
        );
        let front = engine_voxel::block_facing(def).unwrap_or(IVec3::NEG_Z);
        let axis = if front.x != 0 { 0 } else { 2 };
        let face = def.face_texture(axis, front[axis] > 0);
        out.push(
            self.piece(
                center.with_z(5.42),
                Vec3::new(9.75, 9.75, 0.26),
                Vec3::ONE,
                Quat::IDENTITY,
            )
            .with_surface(
                [body; 3],
                Vec3::new(3.125, 5.65, 0.0) / 16.0,
                Vec3::new(12.875, 15.4, 16.0) / 16.0,
                false,
                1.0,
            )
            .with_ends(face, body)
            .with_cylinder(),
        );
        let pivot = center.with_z(5.19);
        let swing = Quat::from_rotation_z(needle_angle(fraction));
        out.push(self.piece(
            pivot + swing * Vec3::X * 1.53,
            Vec3::new(3.95, 0.36, 0.16),
            OXIDE,
            swing,
        ));
        out.push(
            self.piece(
                pivot.with_z(5.04),
                Vec3::new(1.25, 1.25, 0.32),
                BRASS,
                Quat::IDENTITY,
            )
            .with_cylinder(),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn east_facing_dials_keep_the_housing_and_render_the_needle_on_the_front() {
        let registry = std::sync::Arc::new(crate::test_registry());
        let dial = registry.id("mecanique:train_dial[facing=east]").unwrap();
        let mut world = World::with_registry(registry.clone());
        let cell = IVec3::splat(1);
        world.set_block(cell, dial);
        let hood = engine_voxel::Neighbourhood::from_world(&world, IVec3::ZERO).unwrap();
        let plain = engine_voxel::Mesher::Binary.mesh(&hood);
        let cabin = engine_voxel::Mesher::Binary.mesh(&hood.with_rail_instruments());
        assert_eq!(cabin.spinners.len(), 1);
        assert!(cabin.indices.len() < plain.indices.len() && !cabin.indices.is_empty());
        let def = registry.def(dial);
        let mut parts = Vec::new();
        Fitting::new(cell_center(cell), Quat::IDENTITY, def, [15, 0]).draw(
            RailFitting::Dial,
            def,
            0.5,
            0.0,
            &mut parts,
        );
        let axle = Vec3::from_array(parts.last().unwrap().center) - cell_center(cell);
        assert!(axle.x > 0.10);
    }

    #[test]
    fn only_the_occupied_post_follows_the_notch() {
        let input = TrainInstruments {
            heat: None,
            lever: Some((IVec3::X, 4)),
            dials: vec![(IVec3::Z, 128)],
        };
        assert_eq!(
            target(RailFitting::Controls, IVec3::X, &input),
            notch_angle(4)
        );
        assert_eq!(
            target(RailFitting::Controls, IVec3::Y, &input),
            notch_angle(0)
        );
        assert_eq!(target(RailFitting::Dial, IVec3::Z, &input), 128.0 / 255.0);
    }
}
