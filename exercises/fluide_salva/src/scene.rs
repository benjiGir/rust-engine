//! La cuve, le seau qui se vide et le cube.

use nalgebra::Vector3;
use rapier3d::pipeline::PhysicsWorld;
use rapier3d::prelude::{ColliderBuilder, RigidBodyBuilder, RigidBodyHandle, SharedShape, Vector};
use salva3d::integrations::rapier::{ColliderSampling, FluidsPipeline};
use salva3d::object::{Boundary, Fluid, FluidHandle, interaction_groups::InteractionGroups};
use salva3d::sampling::shape_surface_ray_sample;
use salva3d::solver::ArtificialViscosity;

pub const STEP: f32 = 1.0 / 60.0;
/// La moitié du côté intérieur de la cuve, et la hauteur de ses parois.
pub const HALF: f32 = 1.2;
pub const WALL: f32 = 1.7;
/// La demi-arête du cube.
pub const CUBE: f32 = 0.2;
/// La profondeur d'eau au départ, et le volume versé.
const DEPTH: f32 = 0.3;
const POURED: f32 = 1.0;
/// Le bec du seau, sa section (carrée) et la vitesse du jet.
const SPOUT: [f32; 3] = [-1.0, 1.2, 0.0];
const SECTION: f32 = 0.4;
const JET: f32 = 1.5;

pub struct Scene {
    pub radius: f32,
    physics: PhysicsWorld,
    fluids: FluidsPipeline,
    water: FluidHandle,
    cube: RigidBodyHandle,
    time: f32,
    next_slice: f32,
    left: usize,
}

impl Scene {
    pub fn new(radius: f32) -> Self {
        let mut physics = PhysicsWorld::new();
        physics.gravity = Vector::new(0.0, -9.81, 0.0);
        physics.integration_parameters.dt = STEP;
        let mut fluids = FluidsPipeline::new(radius, 2.0);

        let gap = radius * 2.0;
        let mut start = Vec::new();
        let mut x = -HALF + radius;
        while x < HALF - radius {
            let mut z = -HALF + radius;
            while z < HALF - radius {
                let mut y = radius;
                while y < DEPTH {
                    start.push(Vector3::new(x, y, z));
                    y += gap;
                }
                z += gap;
            }
            x += gap;
        }
        let mut fluid = Fluid::new(start, radius, 1000.0, InteractionGroups::default());
        fluid
            .nonpressure_forces
            .push(Box::new(ArtificialViscosity::new(0.6, 0.2)));
        let water = fluids.liquid_world.add_fluid(fluid);

        // Le fond et les quatre parois, épais : une particule rapide ne les traverse pas.
        let side = HALF + 0.2;
        let walls = [
            ([0.0, -0.2, 0.0], [side, 0.2, side]),
            ([-side, WALL, 0.0], [0.2, WALL, side]),
            ([side, WALL, 0.0], [0.2, WALL, side]),
            ([0.0, WALL, -side], [side, WALL, 0.2]),
            ([0.0, WALL, side], [side, WALL, 0.2]),
        ];
        let cube = physics.insert_body(RigidBodyBuilder::dynamic().translation(Vector::new(
            0.45,
            DEPTH + CUBE + 2.0 * radius,
            0.2,
        )));
        let mut colliders: Vec<_> = walls
            .iter()
            .map(|&([x, y, z], [hx, hy, hz])| {
                let shape = ColliderBuilder::cuboid(hx, hy, hz).translation(Vector::new(x, y, z));
                physics.insert_collider(shape, None)
            })
            .collect();
        // Du bois : la moitié de la densité de l'eau.
        colliders.push(physics.insert_collider(
            ColliderBuilder::cuboid(CUBE, CUBE, CUBE).density(500.0),
            Some(cube),
        ));
        // Le cube porte des points fixes sur ses faces : avec l'échantillonnage au contact, il
        // restait posé sur l'eau au lieu de s'y enfoncer.
        let floating = *colliders.last().expect("le cube");
        for collider in colliders {
            let sampling = if collider == floating {
                let shape = SharedShape::cuboid(CUBE, CUBE, CUBE);
                let points = shape_surface_ray_sample(&*shape.0, radius).expect("points du cube");
                ColliderSampling::StaticSampling(points)
            } else {
                ColliderSampling::DynamicContactSampling
            };
            let boundary = fluids
                .liquid_world
                .add_boundary(Boundary::new(Vec::new(), InteractionGroups::default()));
            fluids
                .coupling
                .register_coupling(boundary, collider, sampling);
        }
        let slices = (POURED / (SECTION * SECTION * gap)).round() as usize;
        Self {
            radius,
            physics,
            fluids,
            water,
            cube,
            time: 0.0,
            next_slice: 0.4,
            left: slices,
        }
    }

    /// Une tranche du jet chaque fois qu'il a avancé d'un diamètre de particule.
    fn pour(&mut self) {
        let gap = self.radius * 2.0;
        while self.left > 0 && self.time >= self.next_slice {
            self.left -= 1;
            self.next_slice += gap / JET;
            let across = (SECTION / gap).round() as i32;
            let mut positions = Vec::new();
            for i in 0..across {
                for k in 0..across {
                    let offset = |n: i32| (n as f32 + 0.5) * gap - SECTION / 2.0;
                    positions.push(Vector3::new(
                        SPOUT[0],
                        SPOUT[1] + offset(i),
                        SPOUT[2] + offset(k),
                    ));
                }
            }
            let velocities = vec![Vector3::new(JET, 0.0, 0.0); positions.len()];
            let fluid = self.fluids.liquid_world.fluids_mut();
            fluid
                .get_mut(self.water)
                .expect("l'eau de la cuve")
                .add_particles(&positions, Some(&velocities));
        }
    }

    pub fn step(&mut self) {
        self.pour();
        let gravity = self.physics.gravity;
        self.fluids.step(
            &gravity,
            STEP,
            &self.physics.colliders,
            &mut self.physics.bodies,
        );
        self.physics.step();
        self.time += STEP;
    }

    pub fn particles(&self) -> Vec<[f32; 3]> {
        let fluid = self.fluids.liquid_world.fluids().get(self.water);
        fluid
            .expect("l'eau de la cuve")
            .positions
            .iter()
            .map(|p| [p.x, p.y, p.z])
            .collect()
    }

    /// Le centre du cube et ses trois axes.
    pub fn cube(&self) -> ([f32; 3], [[f32; 3]; 3]) {
        let pose = self.physics.bodies[self.cube].position();
        let axis = |v: Vector| (pose.rotation * v).to_array();
        (
            pose.translation.to_array(),
            [axis(Vector::X), axis(Vector::Y), axis(Vector::Z)],
        )
    }

    /// Dit si la simulation est restée saine : particules dans la cuve, cube à la surface.
    pub fn check(&self) {
        let particles = self.particles();
        let lost = particles
            .iter()
            .filter(|p| !(p[1] > -0.2 && p[0].abs() < HALF + 0.1 && p[2].abs() < HALF + 0.1))
            .count();
        let (cube, _) = self.cube();
        // La surface au calme : la hauteur sous laquelle sont 98 % des particules.
        let mut heights: Vec<f32> = particles.iter().map(|p| p[1]).collect();
        heights.sort_by(f32::total_cmp);
        let surface = heights[heights.len() * 98 / 100] + self.radius;
        println!(
            "  {lost} particules hors de la cuve ; surface vers {surface:.2}, bas du cube vers {:.2} \
             (à moitié immergé, il serait à {:.2})",
            cube[1] - CUBE,
            surface - CUBE
        );
    }
}
