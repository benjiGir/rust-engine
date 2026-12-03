//! Les pièces animées sont exprimées dans le repère du bord, comme les blocs de la coque.

use std::{collections::HashSet, sync::Arc};

use engine_render::CubeInstance;
use engine_voxel::{
    BlockDef, FlightPart, SubGrid, WHEEL_STEERING, World, rotor_at, rotor_blades,
    wheel_ground_contact, wheel_heading,
};
use glam::{IVec3, Mat3, Quat, Vec3};

const WHEEL_RADIUS: f32 = 0.49;
const WHEEL_WIDTH: f32 = 0.44;
const REACH: f32 = 160.0;
/// La hauteur, dans sa case, du fond de la coupe d'un brasero.
const BOWL: f32 = 10.0 / 16.0;

#[derive(Default)]
pub(super) struct FlightModels {
    pub(super) cells: Arc<HashSet<IVec3>>,
    rotors: Vec<Rotor>,
    wheels: Vec<Wheel>,
    braziers: Vec<IVec3>,
    center_of_mass: Vec3,
    last_time: Option<f32>,
}

pub(super) struct Frame<'a> {
    pub scene: &'a World,
    pub eye: Vec3,
    pub now: f32,
}

struct Rotor {
    cell: IVec3,
    axis: Vec3,
    blades: Vec<IVec3>,
    angle: f32,
}

struct Wheel {
    cell: IVec3,
    forward: Vec3,
    mount: Option<Vec3>,
    angle: f32,
    last: Option<Vec3>,
}

fn center(cell: IVec3) -> Vec3 {
    cell.as_vec3() + Vec3::splat(0.5)
}

impl FlightModels {
    pub(super) fn build(grid: &SubGrid, previous: Option<Self>) -> Self {
        let world = grid.world();
        let kind = |cell| world.registry().def(world.block(cell)).flight;
        let mut out = Self::default();
        let mut cells: Vec<_> = grid.cells().collect();
        cells.sort_unstable_by_key(IVec3::to_array);
        let mut mass = 0.0;
        for &cell in &cells {
            let weight = world.registry().def(world.block(cell)).mass;
            out.center_of_mass += (center(cell) - grid.pivot) * weight;
            mass += weight;
        }
        out.center_of_mass /= mass.max(1e-6);
        let excluded = Arc::make_mut(&mut out.cells);
        for cell in cells {
            match kind(cell) {
                Some(FlightPart::Rotor) => {
                    let axis = rotor_at(grid, cell).thrust.as_vec3();
                    let angle = previous
                        .as_ref()
                        .and_then(|old| {
                            old.rotors
                                .iter()
                                .find(|rotor| rotor.cell == cell && rotor.axis == axis)
                        })
                        .map_or(0.0, |rotor| rotor.angle);
                    excluded.insert(cell);
                    let blades = rotor_blades(grid, cell)
                        .filter(|&blade| excluded.insert(blade))
                        .collect();
                    out.rotors.push(Rotor {
                        cell,
                        axis,
                        blades,
                        angle,
                    });
                }
                Some(FlightPart::Wheel) => {
                    let Some(forward) = wheel_heading(grid, cell).map(|d| d.as_vec3()) else {
                        continue;
                    };
                    let prior = previous.as_ref().and_then(|old| {
                        old.wheels
                            .iter()
                            .find(|wheel| wheel.cell == cell && wheel.forward == forward)
                    });
                    excluded.insert(cell);
                    let axle = forward.cross(Vec3::Y);
                    let mount = [axle, -axle]
                        .into_iter()
                        .find(|side| world.is_solid(cell + side.as_ivec3()));
                    out.wheels.push(Wheel {
                        cell,
                        forward,
                        mount,
                        angle: prior.map_or(0.0, |wheel| wheel.angle),
                        last: prior.and_then(|wheel| wheel.last),
                    });
                }
                Some(FlightPart::Brazier) => out.braziers.push(cell),
                _ => {}
            }
        }
        out.last_time = previous.and_then(|old| old.last_time);
        out
    }

    pub(super) fn draw(
        &mut self,
        grid: &SubGrid,
        speeds: &[(IVec3, f32)],
        steer: f32,
        frame: &Frame<'_>,
        out: &mut Vec<CubeInstance>,
    ) {
        let Frame { scene, eye, now } = *frame;
        let dt = (now - self.last_time.replace(now).unwrap_or(now)).clamp(0.0, 0.1);
        let attitude = grid.attitude();
        let registry = grid.world().registry();
        let within = |point: Vec3| point.distance_squared(eye) <= REACH * REACH;
        for rotor in &mut self.rotors {
            let rpm = speeds
                .iter()
                .find(|&&(cell, _)| cell == rotor.cell)
                .map_or(0.0, |x| x.1);
            rotor.angle =
                (rotor.angle + rpm.to_radians() * 6.0 * dt).rem_euclid(std::f32::consts::TAU);
            let pivot = center(rotor.cell);
            if !within(grid.to_world(pivot)) {
                continue;
            }
            let turn = Quat::from_axis_angle(rotor.axis, rotor.angle);
            for &cell in std::iter::once(&rotor.cell).chain(&rotor.blades) {
                let def = registry.def(grid.world().block(cell));
                for b in &def.boxes {
                    let local = cell.as_vec3() + (b.min + b.max) * 0.5;
                    let at = grid.to_world(pivot + turn * (local - pivot));
                    let [sky, block] = light(scene, at);
                    out.push(
                        CubeInstance::new(at, b.max - b.min, Vec3::ONE)
                            .with_surface(def.face_textures, b.min, b.max, def.cutout, def.alpha)
                            .with_ends(def.face_texture(2, false), def.face_texture(2, true))
                            .with_orientation(attitude * turn)
                            .with_light(sky, block),
                    );
                }
            }
        }
        for &cell in &self.braziers {
            let height = speeds.iter().find(|x| x.0 == cell).map_or(0.0, |x| x.1);
            let base = center(cell) + Vec3::Y * (BOWL - 0.5);
            if height > 0.0 && within(grid.to_world(base)) {
                out.extend(flame(grid.to_world(base), attitude, height));
            }
        }
        let world_mass = grid.to_world(grid.pivot + self.center_of_mass);
        for wheel in &mut self.wheels {
            let point = grid.to_world(center(wheel.cell));
            let displacement = point - wheel.last.replace(point).unwrap_or(point);
            if !within(point) {
                continue;
            }
            let forward = (attitude * wheel.forward).with_y(0.0).normalize_or_zero();
            let front = (point - world_mass).dot(forward) > 0.25;
            let turn = if front { steer * WHEEL_STEERING } else { 0.0 };
            let contact = wheel_ground_contact(scene, point, forward, displacement);
            if contact.is_some() && displacement.length_squared() < 4.0 {
                let rolling = Quat::from_rotation_y(-turn) * forward;
                wheel.angle = (wheel.angle - displacement.dot(rolling) / WHEEL_RADIUS)
                    .rem_euclid(std::f32::consts::TAU);
            }
            let at = contact.map_or(point, |height| {
                point + Vec3::Y * (height + WHEEL_RADIUS - point.y).clamp(-0.49, 0.20)
            });
            let steering = attitude * Quat::from_rotation_y(-turn);
            let orientation =
                steering * wheel_rest(wheel.forward) * Quat::from_rotation_z(wheel.angle);
            let def = registry.def(grid.world().block(wheel.cell));
            let lighting = light(scene, at);
            out.push(wheel_piece(def, at, orientation, lighting));
            if let Some(side) = wheel.mount {
                let from = at + steering * side * (WHEEL_WIDTH * 0.44);
                let to = point + attitude * side * 0.54;
                let arm = to - from;
                let Some(direction) = arm.try_normalize() else {
                    continue;
                };
                let orientation = Quat::from_rotation_arc(Vec3::Z, direction);
                out.push(
                    CubeInstance::new(
                        (from + to) * 0.5,
                        Vec3::new(0.13, 0.13, arm.length()),
                        Vec3::splat(0.20),
                    )
                    .with_cylinder()
                    .with_orientation(orientation)
                    .with_light(lighting[0], lighting[1]),
                );
            }
        }
    }
}

/// La flamme d'un brasero posée en `base` : deux feuilles croisées, plus hautes à pleine flamme.
fn flame(base: Vec3, attitude: Quat, height: f32) -> [CubeInstance; 2] {
    let tall = 0.3 + 0.7 * height.min(1.0);
    let wide = 0.3 + 0.2 * height.min(1.0);
    let at = base + attitude * Vec3::Y * (tall / 2.0);
    [Vec3::new(wide, tall, 0.002), Vec3::new(0.002, tall, wide)].map(|size| {
        CubeInstance::new(at, size, Vec3::ONE)
            .with_flame()
            .with_orientation(attitude)
    })
}

fn wheel_rest(forward: Vec3) -> Quat {
    Quat::from_mat3(&Mat3::from_cols(forward, Vec3::Y, forward.cross(Vec3::Y)))
}

pub(crate) fn draw_parked_wheels(
    spinning: &crate::client::world::spinning::Spinning,
    scene: &World,
    eye: Vec3,
    now: f32,
    out: &mut Vec<CubeInstance>,
) {
    for spinner in spinning.animated_cells() {
        let def = scene.registry().def(spinner.block);
        if def.flight != Some(FlightPart::Wheel) || scene.block(spinner.cell) != spinner.block {
            continue;
        }
        let at = center(spinner.cell);
        if eye.distance_squared(at) > REACH * REACH {
            continue;
        }
        let angle = spinning
            .angle_of(spinner.cell, f64::from(now))
            .unwrap_or_default()
            .rem_euclid(std::f64::consts::TAU) as f32;
        // Le premier Facing4 regarde vers -Z ; le véhicule roule dans le sens opposé.
        let turn = f32::from(def.facing_turns()) * std::f32::consts::FRAC_PI_2;
        let orientation =
            Quat::from_rotation_y(-turn) * wheel_rest(Vec3::Z) * Quat::from_rotation_z(angle);
        out.push(wheel_piece(
            def,
            at,
            orientation,
            spinner.light.map(|l| f32::from(l) / 15.0),
        ));
    }
}

fn wheel_piece(def: &BlockDef, at: Vec3, orientation: Quat, light: [f32; 2]) -> CubeInstance {
    let tread = def.face_textures[0];
    let face = def.face_textures[1];
    CubeInstance::new(
        at,
        Vec3::new(2.0 * WHEEL_RADIUS, 2.0 * WHEEL_RADIUS, WHEEL_WIDTH),
        Vec3::ONE,
    )
    .with_surface([tread, face, tread], Vec3::ZERO, Vec3::ONE, false, 1.0)
    .with_road_wheel()
    .with_orientation(orientation)
    .with_light(light[0], light[1])
}

fn light(world: &World, at: Vec3) -> [f32; 2] {
    let (sky, block) = world.light((at + Vec3::Y * 0.25).floor().as_ivec3());
    [f32::from(sky) / 15.0, f32::from(block) / 15.0]
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_voxel::{BlockAccess, GridId};

    fn frame(scene: &World, now: f32) -> Frame<'_> {
        Frame {
            scene,
            eye: Vec3::ZERO,
            now,
        }
    }

    #[test]
    fn only_attached_blades_orbit_the_rotor_and_stop_with_the_shaft() {
        let registry = Arc::new(crate::test_registry());
        let mut grid = SubGrid::new(GridId(1), registry.clone());
        let rotor = registry.id("envol:rotor").unwrap();
        let blade = registry.id("envol:blade").unwrap();
        grid.set_block(IVec3::ZERO, rotor);
        grid.set_block(IVec3::X, blade);
        grid.set_block(IVec3::X * 3, blade);
        let mut models = FlightModels::build(&grid, None);
        assert!(models.cells.contains(&IVec3::ZERO));
        assert!(models.cells.contains(&IVec3::X));
        assert!(!models.cells.contains(&(IVec3::X * 3)));
        let scene = World::with_registry(registry);
        let mut out = Vec::new();
        let powered = [(IVec3::ZERO, 60.)];
        models.draw(&grid, &powered, 0., &frame(&scene, 0.), &mut out);
        let rest = Vec3::from_array(out.last().unwrap().center);
        out.clear();
        models.draw(&grid, &powered, 0., &frame(&scene, 0.05), &mut out);
        let turn = Quat::from_axis_angle(models.rotors[0].axis, std::f32::consts::TAU * 0.05);
        let hub = center(IVec3::ZERO);
        let moved = Vec3::from_array(out.last().unwrap().center);
        assert!(moved.distance(hub + turn * (rest - hub)) < 1e-5);
        assert!(moved.distance(rest) > 0.1);
        out.clear();
        models.draw(&grid, &[], 0., &frame(&scene, 0.1), &mut out);
        assert_eq!(out.last().unwrap().center, moved.to_array());
    }

    #[test]
    fn a_parked_wheel_uses_the_same_model_as_a_mobile_wheel() {
        let registry = Arc::new(crate::test_registry());
        let mut scene = World::with_registry(registry.clone());
        let wheel = registry.id("envol:wheel[facing=east]").unwrap();
        let cell = IVec3::splat(2);
        scene.set_block(cell, wheel);
        let hood = engine_voxel::Neighbourhood::from_world(&scene, IVec3::ZERO)
            .unwrap()
            .with_spinning(true);
        let mesh = engine_voxel::Mesher::Binary.mesh(&hood);
        assert!(mesh.indices.is_empty());
        assert_eq!(mesh.spinners.len(), 1);
        let mut spinning = crate::client::world::spinning::Spinning::default();
        spinning.set_chunk(IVec3::ZERO, &mesh.spinners);
        let mut parked = Vec::new();
        draw_parked_wheels(&spinning, &scene, Vec3::ZERO, 0., &mut parked);
        assert_eq!(parked.len(), 1);

        let mut grid = SubGrid::new(GridId(1), registry);
        grid.set_block(cell, wheel);
        let mut moving = Vec::new();
        FlightModels::build(&grid, None).draw(&grid, &[], 0., &frame(&scene, 0.), &mut moving);
        assert_eq!(moving.len(), 1);
        assert_eq!(parked[0].center, moving[0].center);
        assert_eq!(parked[0].textures, moving[0].textures);
        let side = |part: &CubeInstance| Quat::from_array(part.orientation) * Vec3::Z;
        assert!(side(&parked[0]).distance(side(&moving[0])) < 1e-5);
    }

    #[test]
    fn the_front_wheel_steers_and_reversing_undoes_the_roll() {
        let registry = Arc::new(crate::test_registry());
        let mut grid = SubGrid::new(GridId(1), registry.clone());
        let wheel = registry.id("envol:wheel").unwrap();
        let rear = IVec3::ZERO;
        grid.set_block(rear, wheel);
        let heading = wheel_heading(&grid, rear).unwrap();
        grid.set_block(heading * 2, wheel);
        grid.position.y = 0.25;
        let mut models = FlightModels::build(&grid, None);
        let mut scene = World::with_registry(registry.clone());
        let stone = registry.id("core:stone").unwrap();
        for x in -5..=5 {
            for z in -5..=5 {
                scene.set_block(IVec3::new(x, -1, z), stone);
            }
        }
        let mut out = Vec::new();
        models.draw(&grid, &[], 0.7, &frame(&scene, 0.), &mut out);
        let front = models
            .wheels
            .iter()
            .position(|wheel| wheel.cell == heading * 2)
            .unwrap();
        let axle = |part: &CubeInstance| Quat::from_array(part.orientation) * Vec3::Z;
        assert!(axle(&out[front]).distance(axle(&out[1 - front])) > 0.25);
        out.clear();
        grid.position += heading.as_vec3() * 0.1;
        models.draw(&grid, &[], 0., &frame(&scene, 0.05), &mut out);
        assert!(models.wheels[front].angle > 0.1);
        out.clear();
        grid.position -= heading.as_vec3() * 0.1;
        models.draw(&grid, &[], 0., &frame(&scene, 0.1), &mut out);
        assert!(models.wheels.iter().all(|w| w.angle.cos() > 0.99999));
    }
}
