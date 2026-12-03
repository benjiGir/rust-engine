//! Le terrain vu par la physique : des collisionneurs par sections de 16 blocs, seulement
//! autour des vaisseaux.
//!
//! Une section se garde tant que son chunk n'a pas changé. Les chunks sont des `Arc` copiés à
//! l'écriture : en garder une copie suffit pour voir, d'une simple comparaison d'adresses, qu'un
//! bloc a pu changer.

use std::hash::Hasher;
use std::sync::Arc;

use glam::{IVec3, Vec3};
use rapier3d::pipeline::PhysicsWorld;
use rapier3d::prelude::ColliderHandle;
use rustc_hash::{FxHashMap as HashMap, FxHashSet as HashSet, FxHasher};

use crate::chunk::{CHUNK_SIZE, Chunk};
use crate::motion::body::shapes::Solids;
use crate::motion::subgrid::SubGrid;
use crate::world::World;

const SIZE: i32 = 16;
/// La marge autour d'un vaisseau, en blocs.
const MARGIN: f32 = 2.0;

/// Les sections que le vaisseau peut toucher pendant ce pas. `bounds` : sa boîte, autour du pivot.
pub(super) fn around(grid: &SubGrid, bounds: (Vec3, Vec3)) -> Vec<IVec3> {
    let attitude = grid.attitude();
    let (mut lo, mut hi) = (Vec3::splat(f32::MAX), Vec3::splat(f32::MIN));
    for corner in 0..8 {
        let pick = |axis: usize| {
            if corner >> axis & 1 == 0 {
                bounds.0[axis]
            } else {
                bounds.1[axis]
            }
        };
        let at = grid.position + attitude * Vec3::new(pick(0), pick(1), pick(2));
        lo = lo.min(at);
        hi = hi.max(at);
    }
    let reach = Vec3::splat(MARGIN) + grid.velocity.abs() * 0.1;
    let section = |p: Vec3| p.floor().as_ivec3().div_euclid(IVec3::splat(SIZE));
    let (from, to) = (section(lo - reach), section(hi + reach));
    let mut out = Vec::new();
    for y in from.y..=to.y {
        for z in from.z..=to.z {
            for x in from.x..=to.x {
                out.push(IVec3::new(x, y, z));
            }
        }
    }
    out
}

/// Le chunk qui contient la section.
pub(super) fn chunk_of(section: IVec3) -> IVec3 {
    (section * SIZE).div_euclid(IVec3::splat(CHUNK_SIZE as i32))
}

struct Section {
    chunk: Option<Arc<Chunk>>,
    signature: u64,
    colliders: Vec<ColliderHandle>,
}

#[derive(Default)]
pub(super) struct Terrain {
    sections: HashMap<IVec3, Section>,
}

impl Terrain {
    /// Met les collisionneurs à jour : les sections de `needed`, et elles seules.
    pub fn sync(&mut self, physics: &mut PhysicsWorld, world: &World, needed: &HashSet<IVec3>) {
        self.sections.retain(|at, section| {
            let keep = needed.contains(at);
            if !keep {
                for &collider in &section.colliders {
                    physics.remove_collider(collider);
                }
            }
            keep
        });
        for &at in needed {
            let chunk = world.chunk_arc(chunk_of(at));
            if let Some(known) = self.sections.get(&at)
                && match (&known.chunk, &chunk) {
                    (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                    (None, None) => true,
                    _ => false,
                }
            {
                continue;
            }
            let mut solids = Solids::default();
            if chunk.is_some() {
                for y in 0..SIZE {
                    for z in 0..SIZE {
                        for x in 0..SIZE {
                            let local = IVec3::new(x, y, z);
                            solids.add(world, at * SIZE + local, local);
                        }
                    }
                }
            }
            let mut hasher = FxHasher::default();
            solids.hash(&mut hasher);
            let signature = hasher.finish();
            let section = self.sections.entry(at).or_insert(Section {
                chunk: None,
                signature: u64::MAX,
                colliders: Vec::new(),
            });
            section.chunk = chunk;
            // Un changement de lumière ne touche pas aux collisions.
            if section.signature == signature {
                continue;
            }
            section.signature = signature;
            for collider in section.colliders.drain(..) {
                physics.remove_collider(collider);
            }
            section.colliders = solids
                .colliders((at * SIZE).as_vec3())
                .into_iter()
                .map(|c| physics.insert_collider(c, None))
                .collect();
        }
    }
}
