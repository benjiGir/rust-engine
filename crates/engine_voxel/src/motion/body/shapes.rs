//! La forme d'une structure vue par la physique : ce qui heurte, ce que ça pèse.

use std::hash::{Hash, Hasher};

use glam::{IVec3, Mat3, Vec3};
use rapier3d::prelude::{ColliderBuilder, IVector, MassProperties, Pose, SharedShape, Vector};
use rustc_hash::FxHasher;

use crate::motion::air::wing::SurfaceKind;
use crate::motion::air::{self, FlightPart, Pocket};
use crate::motion::body::{to_rapier, to_rapier_matrix};
use crate::motion::ship::{BALLOON_LIFT, Part};
use crate::motion::subgrid::SubGrid;
use crate::motion::track::car::derail::is_wreck;
use crate::motion::track::car::{BOGIE, TRUCK_DEPTH, TRUCK_HALF_LENGTH, TRUCK_HALF_WIDTH};
use crate::world::World;

/// Les cubes pleins et les boîtes des blocs partiels (dalles, escaliers, barrières).
#[derive(Default)]
pub(super) struct Solids {
    pub cubes: Vec<IVec3>,
    /// Les boîtes partielles, en coordonnées de la grille.
    pub boxes: Vec<(Vec3, Vec3)>,
}

impl Solids {
    /// Ajoute ce qui arrête un corps dans la case `cell` de `world`, rangée en `at`.
    pub fn add(&mut self, world: &World, cell: IVec3, at: IVec3) {
        if !world.is_solid(cell) {
            return;
        }
        match world.collision_boxes(cell) {
            None => {}
            Some(boxes) if boxes.is_empty() => self.cubes.push(at),
            Some(boxes) => self.boxes.extend(
                boxes
                    .iter()
                    .map(|b| (at.as_vec3() + b.min, at.as_vec3() + b.max)),
            ),
        }
    }

    pub fn hash(&self, state: &mut impl Hasher) {
        for c in &self.cubes {
            c.hash(state);
        }
        for (min, max) in &self.boxes {
            for v in min.to_array().into_iter().chain(max.to_array()) {
                v.to_bits().hash(state);
            }
        }
    }

    /// Les collisionneurs, les coordonnées de la grille étant décalées de `offset`.
    pub fn colliders(&self, offset: Vec3) -> Vec<ColliderBuilder> {
        let mut out = Vec::new();
        if !self.cubes.is_empty() {
            let keys: Vec<IVector> = self
                .cubes
                .iter()
                .map(|c| IVector::from_array(c.to_array()))
                .collect();
            out.push(
                ColliderBuilder::voxels(Vector::splat(1.0), &keys).translation(to_rapier(offset)),
            );
        }
        if !self.boxes.is_empty() {
            let parts = self
                .boxes
                .iter()
                .map(|&(min, max)| {
                    let half = (max - min) * 0.5;
                    (
                        Pose::from_translation(to_rapier(min + half + offset)),
                        SharedShape::cuboid(half.x, half.y, half.z),
                    )
                })
                .collect();
            out.push(ColliderBuilder::compound(parts));
        }
        out
    }
}

/// Les boîtes des bogies d'une voiture, sous leurs blocs, en coordonnées de la grille.
fn trucks(grid: &SubGrid) -> Vec<(Vec3, Vec3)> {
    if grid.nose == Vec3::ZERO {
        return Vec::new();
    }
    let registry = grid.world().registry();
    let along = grid.nose.abs();
    let across = Vec3::new(along.z, 0.0, along.x);
    let half = along * TRUCK_HALF_LENGTH + across * TRUCK_HALF_WIDTH;
    let mut cells: Vec<IVec3> = grid
        .cells()
        .filter(|&c| registry.def(grid.world().block(c)).behavior.as_deref() == Some(BOGIE))
        .collect();
    cells.sort_by_key(IVec3::to_array);
    cells
        .iter()
        .map(|c| {
            let under = c.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
            (under - half - Vec3::Y * TRUCK_DEPTH, under + half)
        })
        .collect()
}

/// La forme, la masse et les cases actives d'une structure. Tout est relatif à son pivot.
#[derive(Default)]
pub(super) struct Shape {
    pub signature: u64,
    pub pivot: Vec3,
    solids: Solids,
    pub parts: Vec<Part>,
    /// L'air chaud qu'elle peut retenir.
    pub pocket: Pocket,
    pub gyros: usize,
    pub winged: bool,
    pub wheels: usize,
    pub mass: f32,
    /// Le centre de masse (le pivot est le centre des cases : un bloc lourd les sépare).
    pub center: Vec3,
    /// L'inertie autour du centre de masse.
    pub inertia: Mat3,
    /// Les coins de la boîte des cases.
    pub bounds: (Vec3, Vec3),
}

impl Shape {
    pub fn of(grid: &SubGrid) -> Self {
        let registry = grid.world().registry();
        let mut cells: Vec<IVec3> = grid.cells().collect();
        cells.sort_by_key(|c| c.to_array());
        let mut solids = Solids::default();
        let mut parts = Vec::with_capacity(cells.len());
        let mut masses = Vec::with_capacity(cells.len());
        let mut hasher = FxHasher::default();
        for &cell in &cells {
            let block = grid.world().block(cell);
            let def = registry.def(block);
            solids.add(grid.world(), cell, cell);
            let part = Part {
                cell,
                lift: if def.key == "core:balloon" {
                    BALLOON_LIFT
                } else {
                    0.0
                },
                propeller: def.behavior.as_deref() == Some("core:propeller"),
                rotor: (def.flight == Some(FlightPart::Rotor)).then(|| air::rotor(grid, cell)),
                surface: air::surface(grid, cell),
                aerolith: def.flight == Some(FlightPart::Aerolith),
                wheel: air::wheel_heading(grid, cell),
            };
            masses.push((cell.as_vec3() + Vec3::splat(0.5) - grid.pivot, def.mass));
            parts.push(part);
            (cell, block.0).hash(&mut hasher);
        }
        // Hors de la voie, les bogies reposent sur leurs roues : elles heurtent aussi.
        if is_wreck(grid) {
            solids.boxes.extend(trucks(grid));
        }
        solids.hash(&mut hasher);
        for v in grid.pivot.to_array() {
            v.to_bits().hash(&mut hasher);
        }
        let mass: f32 = masses.iter().map(|m| m.1).sum();
        let center = masses.iter().map(|&(at, m)| at * m).sum::<Vec3>() / mass.max(1e-6);
        // L'inertie d'un cube plein de côté 1 (m/6), plus son éloignement du centre de masse.
        let inertia = masses.iter().fold(Mat3::ZERO, |sum, &(at, m)| {
            let r = at - center;
            let apart = Mat3::from_diagonal(Vec3::splat(r.length_squared() + 1.0 / 6.0))
                - Mat3::from_cols(r * r.x, r * r.y, r * r.z);
            sum + apart * m
        });
        let bounds = masses.iter().fold(
            (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN)),
            |(lo, hi), &(at, _)| (lo.min(at - 0.5), hi.max(at + 0.5)),
        );
        let winged = parts
            .iter()
            .any(|p| p.surface.is_some_and(|s| s.kind == SurfaceKind::Wing));
        let wheels = parts.iter().filter(|p| p.wheel.is_some()).count();
        Self {
            wheels,
            winged,
            signature: hasher.finish(),
            pivot: grid.pivot,
            solids,
            parts,
            pocket: air::pocket(grid),
            gyros: air::parts_of(grid, FlightPart::Gyroscope).len(),
            mass,
            center,
            inertia,
            bounds,
        }
    }

    pub fn colliders(&self) -> Vec<ColliderBuilder> {
        self.solids.colliders(-self.pivot)
    }

    pub fn mass_properties(&self) -> MassProperties {
        MassProperties::with_inertia_matrix(
            to_rapier(self.center),
            self.mass,
            to_rapier_matrix(self.inertia),
        )
    }
}
