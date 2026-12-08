//! Les corps rigides des structures mobiles, avec la bibliothèque **Rapier**.
//!
//! # Qui fait quoi
//!
//! - La [`SubGrid`] reste la vérité du jeu : sa position, son orientation et ses vitesses. Si le
//!   jeu les change (une commande, un chargement), le corps est replacé.
//! - Rapier fait la gravité, les chocs et les rotations ; les forces du jeu (eau, ballons,
//!   hélices, barre) sont calculées dans `motion/ship.rs` et lui sont données à chaque pas.
//! - Un **vaisseau** est un corps *dynamique*. Une structure entraînée ou une voiture de train est
//!   un corps *cinématique* : le jeu impose sa place, elle pousse les vaisseaux sans être poussée.
//!   Un vaisseau à l'ancre aussi : sa place ne change plus.
//! - Le terrain n'est donné à Rapier qu'autour des vaisseaux, par sections de 16 blocs
//!   (`body/terrain.rs`).
//!
//! Rapier ne sort pas de ce module : il utilise une autre version de `glam` que le moteur, et les
//! conversions sont ici.

mod joints;
mod shapes;
mod terrain;
#[cfg(test)]
mod tests;

use std::cell::RefCell;

use glam::{IVec3, Mat3, Quat, Vec2, Vec3};
use rapier3d::pipeline::PhysicsWorld;
use rapier3d::prelude::{
    ColliderHandle, Pose, RigidBodyBuilder, RigidBodyHandle, Rotation, Vector,
};
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet};

use crate::grid::GridId;
use crate::motion::link::Links;
use crate::motion::ship::{
    AIR_DRAG, Fittings, Forces, GRAVITY, MAX_SPEED, MAX_SPIN, ShipInput, StepReport, TUMBLE_DRAG,
    WATER_DRAG, WINGED_DRAG, YAW_DRAG, forces,
};
use crate::motion::subgrid::SubGrid;
use crate::world::World;

use joints::Joints;
use shapes::Shape;
use terrain::Terrain;

/// Au-delà de cette vitesse, un pas est coupé en deux : à pleine vitesse, une coque traverserait
/// sinon un sol mince.
const SUBSTEP_SPEED: f32 = 14.0;
/// Un écart de force ou de couple qui réveille un vaisseau endormi.
const WAKE_FORCE: f32 = 0.5;

fn to_rapier(v: Vec3) -> Vector {
    Vector::from_array(v.to_array())
}

fn from_rapier(v: Vector) -> Vec3 {
    Vec3::from_array(v.to_array())
}

fn pose(position: Vec3, attitude: Quat) -> Pose {
    Pose::from_parts(
        to_rapier(position),
        Rotation::from_array(attitude.to_array()),
    )
}

/// Ce que le corps a écrit dans la structure au dernier pas : tout autre état vient du jeu.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Motion {
    position: Vec3,
    yaw: f32,
    tilt: Quat,
    velocity: Vec3,
    yaw_rate: f32,
    tumble: Vec2,
}

impl Motion {
    fn of(grid: &SubGrid) -> Self {
        Self {
            position: grid.position,
            yaw: grid.yaw,
            tilt: grid.tilt,
            velocity: grid.velocity,
            yaw_rate: grid.yaw_rate,
            tumble: grid.tumble,
        }
    }

    /// La vitesse de rotation dans le monde (le lacet du jeu tourne à l'envers autour de +Y).
    fn spin(&self) -> Vec3 {
        Vec3::new(self.tumble.x, -self.yaw_rate, self.tumble.y)
    }
}

struct Body {
    handle: RigidBodyHandle,
    kinematic: bool,
    colliders: Vec<ColliderHandle>,
    shape: Shape,
    revision: u64,
    written: Option<Motion>,
    applied: Forces,
    input: ShipInput,
    frozen: bool,
}

/// Tous les corps d'un ensemble de structures, et le terrain qui les entoure.
#[derive(Default)]
pub(crate) struct ShipBodies {
    physics: Option<Box<PhysicsWorld>>,
    bodies: HashMap<GridId, Body>,
    terrain: Terrain,
    joints: Joints,
    /// La houle des prochains pas (voir `SubGrids::set_swell`).
    pub(crate) swell: Option<crate::fluids::swell::Swell>,
}

impl std::fmt::Debug for ShipBodies {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShipBodies")
            .field("bodies", &self.bodies.len())
            .finish_non_exhaustive()
    }
}

impl ShipBodies {
    pub(crate) fn step(
        &mut self,
        grids: &std::collections::HashMap<GridId, RefCell<SubGrid>, impl std::hash::BuildHasher>,
        world: &World,
        links: &mut Links,
        loaded: &dyn Fn(IVec3) -> bool,
        input: &dyn Fn(GridId) -> ShipInput,
        dt: f32,
    ) -> Vec<(GridId, StepReport)> {
        let physics = self.physics.get_or_insert_with(|| {
            let mut physics = PhysicsWorld::new();
            physics.gravity = Vector::new(0.0, -GRAVITY, 0.0);
            Box::new(physics)
        });
        // Les structures disparues, et celles qui changent de nature (un vérin qui les prend).
        let gone: Vec<GridId> = self
            .bodies
            .iter()
            .filter(|(id, body)| {
                grids
                    .get(id)
                    .is_none_or(|g| is_kinematic(&g.borrow()) != body.kinematic)
            })
            .map(|(id, _)| *id)
            .collect();
        for id in gone {
            if let Some(body) = self.bodies.remove(&id) {
                physics.remove_body(body.handle);
            }
        }

        let mut ids: Vec<GridId> = grids.keys().copied().collect();
        ids.sort();
        for &id in &ids {
            let grid = grids[&id].borrow();
            if grid.is_empty() {
                continue;
            }
            let body = self.bodies.entry(id).or_insert_with(|| {
                let kinematic = is_kinematic(&grid);
                let builder = if kinematic {
                    RigidBodyBuilder::kinematic_position_based()
                } else {
                    RigidBodyBuilder::dynamic()
                };
                Body {
                    handle: physics.insert_body(builder.pose(pose(grid.position, grid.attitude()))),
                    kinematic,
                    colliders: Vec::new(),
                    shape: Shape::default(),
                    revision: u64::MAX,
                    written: None,
                    applied: Forces::default(),
                    input: ShipInput::default(),
                    frozen: false,
                }
            });
            body.sync_shape(physics, &grid);
            if body.kinematic {
                physics.bodies[body.handle]
                    .set_next_kinematic_position(pose(grid.position, grid.attitude()));
            } else if body.written != Some(Motion::of(&grid)) {
                let motion = Motion::of(&grid);
                let rigid = &mut physics.bodies[body.handle];
                rigid.set_position(pose(grid.position, grid.attitude()), true);
                rigid.set_linvel(to_rapier(motion.velocity), true);
                rigid.set_angvel(to_rapier(motion.spin()), true);
            }
        }

        // Le terrain autour des vaisseaux ; sans lui, ils attendent.
        let mut needed: HashSet<IVec3> = HashSet::default();
        for &id in &ids {
            let Some(body) = self.bodies.get_mut(&id).filter(|b| !b.kinematic) else {
                continue;
            };
            let grid = grids[&id].borrow();
            let sections = terrain::around(&grid, body.shape.bounds);
            body.frozen = !sections.iter().all(|&s| loaded(terrain::chunk_of(s)));
            physics.bodies[body.handle].set_enabled(!body.frozen);
            if !body.frozen {
                needed.extend(sections);
            }
        }
        self.terrain.sync(physics, world, &needed);

        self.joints.sync(physics, &self.bodies, grids, links, dt);

        // Les forces et les frottements.
        let mut fastest: f32 = 0.0;
        let mut submerged: HashMap<GridId, usize> = HashMap::default();
        for &id in &ids {
            let Some(body) = self
                .bodies
                .get_mut(&id)
                .filter(|b| !b.kinematic && !b.frozen)
            else {
                continue;
            };
            let grid = grids[&id].borrow();
            let attitude = grid.attitude();
            let center = grid.position + attitude * body.shape.center;
            let pilot = input(id);
            let applied = forces(
                &grid,
                Fittings {
                    parts: &body.shape.parts,
                    pocket: &body.shape.pocket,
                    gyros: body.shape.gyros,
                    wheels: body.shape.wheels,
                    mass: body.shape.mass,
                    winged: body.shape.winged,
                    swell: self.swell,
                },
                world,
                attitude,
                center,
                body.shape.inertia,
                pilot,
            );
            let wake = pilot != body.input
                || applied.force.distance(body.applied.force) > WAKE_FORCE
                || applied.torque.distance(body.applied.torque) > WAKE_FORCE;
            let rigid = &mut physics.bodies[body.handle];
            if wake {
                rigid.wake_up(true);
                body.applied = applied;
                body.input = pilot;
            }
            rigid.reset_forces(false);
            rigid.reset_torques(false);
            rigid.add_force(to_rapier(applied.force), false);
            rigid.add_torque(to_rapier(applied.torque), false);
            submerged.insert(id, applied.submerged);
            if rigid.is_sleeping() {
                continue;
            }
            let wet = (applied.submerged as f32 / body.shape.parts.len().max(1) as f32).min(1.0);
            let air = if body.shape.winged {
                WINGED_DRAG
            } else {
                AIR_DRAG
            };
            let drag = air + (WATER_DRAG - air) * wet;
            let tumble = TUMBLE_DRAG.0 + (TUMBLE_DRAG.1 - TUMBLE_DRAG.0) * wet;
            let velocity = from_rapier(rigid.linvel()) * (1.0 - drag * dt).max(0.0);
            let spin = from_rapier(rigid.angvel())
                * Vec3::new(
                    (1.0 - tumble * dt).max(0.0),
                    (1.0 - YAW_DRAG * dt).max(0.0),
                    (1.0 - tumble * dt).max(0.0),
                );
            rigid.set_linvel(to_rapier(velocity.clamp_length_max(MAX_SPEED)), false);
            rigid.set_angvel(to_rapier(spin.clamp_length_max(MAX_SPIN)), false);
            fastest = fastest.max(velocity.length());
        }

        let substeps = if fastest > SUBSTEP_SPEED { 2 } else { 1 };
        physics.integration_parameters.dt = dt / substeps as f32;
        for _ in 0..substeps {
            physics.step();
        }

        // Les nouvelles places.
        let mut reports = Vec::new();
        for &id in &ids {
            let Some(body) = self.bodies.get_mut(&id).filter(|b| !b.kinematic) else {
                continue;
            };
            let mut grid = grids[&id].borrow_mut();
            if body.frozen {
                body.written = Some(Motion::of(&grid));
                reports.push((
                    id,
                    StepReport {
                        frozen: true,
                        ..StepReport::default()
                    },
                ));
                continue;
            }
            let (start, yaw) = (grid.position, grid.yaw);
            let rigid = &physics.bodies[body.handle];
            grid.position = from_rapier(rigid.translation());
            grid.set_attitude(Quat::from_array(rigid.rotation().to_array()));
            grid.velocity = from_rapier(rigid.linvel()).clamp_length_max(MAX_SPEED);
            let spin = from_rapier(rigid.angvel());
            grid.yaw_rate = -spin.y;
            grid.tumble = Vec2::new(spin.x, spin.z);
            body.written = Some(Motion::of(&grid));
            reports.push((
                id,
                StepReport {
                    moved: grid.position - start,
                    turned: grid.yaw - yaw,
                    submerged: submerged.get(&id).copied().unwrap_or(0),
                    frozen: false,
                },
            ));
        }
        reports
    }
}

/// Le jeu impose la place de cette structure (un actionneur, une voiture sur sa voie, une
/// ancre).
fn is_kinematic(grid: &SubGrid) -> bool {
    grid.drive.is_some() || grid.rail.is_some() || grid.anchor().is_some()
}

impl Body {
    /// Refait les collisionneurs et la masse quand les blocs de la structure ont changé.
    fn sync_shape(&mut self, physics: &mut PhysicsWorld, grid: &SubGrid) {
        if self.revision == grid.revision() && self.shape.pivot == grid.pivot {
            return;
        }
        self.revision = grid.revision();
        let shape = Shape::of(grid);
        // La révision monte aussi pour un changement de dessin : on ne casse pas les contacts.
        if shape.signature == self.shape.signature {
            return;
        }
        for collider in self.colliders.drain(..) {
            physics.remove_collider(collider);
        }
        for collider in shape.colliders() {
            self.colliders
                .push(physics.insert_collider(collider.density(0.0), Some(self.handle)));
        }
        if !self.kinematic {
            physics.bodies[self.handle]
                .set_additional_mass_properties(shape.mass_properties(), true);
        }
        self.shape = shape;
    }
}

/// Une matrice du moteur, pour Rapier.
fn to_rapier_matrix(m: Mat3) -> rapier3d::math::Matrix {
    rapier3d::math::Matrix::from_cols_array(&m.to_cols_array())
}
