//! Les articulations de Rapier qui tiennent les liens entre structures.

use glam::Vec3;
use rapier3d::pipeline::PhysicsWorld;
use rapier3d::prelude::{
    FixedJointBuilder, GenericJoint, ImpulseJointHandle, Pose, RevoluteJointBuilder,
    RigidBodyBuilder, RigidBodyHandle, RopeJointBuilder,
};
use rustc_hash::FxHashMap as HashMap;

use crate::grid::GridId;
use crate::motion::body::{Body, to_rapier};
use crate::motion::link::{Link, LinkEnd, LinkKind, Links, REEL_SPEED};
use crate::motion::subgrid::SubGrid;

/// La raideur et l'amortissement du moteur d'un pivot (indépendants de la masse).
const SWIVEL_MOTOR: (f32, f32) = (30.0, 12.0);

/// Ce qui décrit une articulation posée : si l'un change, on la refait.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Held {
    bodies: (RigidBodyHandle, RigidBodyHandle),
    anchors: (Vec3, Vec3),
    kind: LinkKind,
}

#[derive(Default)]
pub(super) struct Joints {
    /// Le corps immobile auquel s'amarrent les cordes prises au sol.
    ground: Option<RigidBodyHandle>,
    held: HashMap<(GridId, [i32; 3]), (ImpulseJointHandle, Held)>,
}

impl Joints {
    pub fn sync(
        &mut self,
        physics: &mut PhysicsWorld,
        bodies: &HashMap<GridId, Body>,
        grids: &std::collections::HashMap<
            GridId,
            std::cell::RefCell<SubGrid>,
            impl std::hash::BuildHasher,
        >,
        links: &mut Links,
        dt: f32,
    ) {
        let mut wanted: Vec<((GridId, [i32; 3]), Held)> = Vec::new();
        for link in &mut links.0 {
            if let LinkKind::Rope { length, target } = &mut link.kind {
                let step = REEL_SPEED * dt;
                *length += (*target - *length).clamp(-step, step);
            }
            if let Some(held) = self.describe(physics, bodies, grids, link) {
                wanted.push(((link.grid, link.cell), held));
            }
        }
        let gone: Vec<_> = self
            .held
            .iter()
            .filter(|(key, (_, held))| !wanted.iter().any(|(k, w)| k == *key && w == held))
            .map(|(key, _)| *key)
            .collect();
        for key in gone {
            if let Some((handle, held)) = self.held.remove(&key) {
                // Un corps disparu a déjà emporté ses articulations.
                if physics.bodies.contains(held.bodies.0) && physics.bodies.contains(held.bodies.1)
                {
                    physics.remove_impulse_joint(handle);
                }
            }
        }
        for (key, held) in wanted {
            if self.held.contains_key(&key) {
                continue;
            }
            let (a, b) = (to_rapier(held.anchors.0), to_rapier(held.anchors.1));
            let joint: GenericJoint = match held.kind {
                LinkKind::Rope { length, .. } => RopeJointBuilder::new(length)
                    .local_anchor1(a)
                    .local_anchor2(b)
                    .build()
                    .into(),
                LinkKind::Swivel { angle } => RevoluteJointBuilder::new(to_rapier(Vec3::Y))
                    .local_anchor1(a)
                    .local_anchor2(b)
                    .contacts_enabled(false)
                    .motor_position(angle, SWIVEL_MOTOR.0, SWIVEL_MOTOR.1)
                    .build()
                    .into(),
                // La soudure garde la place que les deux corps ont à cet instant : rien n'est
                // tiré d'un coup.
                LinkKind::Mooring => {
                    let first = Pose::from_translation(a);
                    let joined = *physics.bodies[held.bodies.0].position() * first;
                    let second = physics.bodies[held.bodies.1].position().inverse() * joined;
                    FixedJointBuilder::new()
                        .local_frame1(first)
                        .local_frame2(second)
                        .contacts_enabled(false)
                        .build()
                        .into()
                }
            };
            let handle = physics.insert_impulse_joint(held.bodies.0, held.bodies.1, joint);
            for body in [held.bodies.0, held.bodies.1] {
                physics.bodies[body].wake_up(true);
            }
            self.held.insert(key, (handle, held));
        }
    }

    fn describe(
        &mut self,
        physics: &mut PhysicsWorld,
        bodies: &HashMap<GridId, Body>,
        grids: &std::collections::HashMap<
            GridId,
            std::cell::RefCell<SubGrid>,
            impl std::hash::BuildHasher,
        >,
        link: &Link,
    ) -> Option<Held> {
        let local = |id: GridId, point: Vec3| Some(point - grids.get(&id)?.borrow().pivot);
        let first = bodies.get(&link.grid)?.handle;
        let (second, anchor) = match link.end {
            LinkEnd::Grid {
                grid: GridId::WORLD,
                point,
                ..
            }
            | LinkEnd::World(point) => {
                let ground = *self
                    .ground
                    .get_or_insert_with(|| physics.insert_body(RigidBodyBuilder::fixed()));
                (ground, Vec3::from_array(point))
            }
            LinkEnd::Grid { grid, point, .. } => (
                bodies.get(&grid)?.handle,
                local(grid, Vec3::from_array(point))?,
            ),
        };
        Some(Held {
            bodies: (first, second),
            anchors: (local(link.grid, link.anchor())?, anchor),
            kind: link.kind,
        })
    }
}
