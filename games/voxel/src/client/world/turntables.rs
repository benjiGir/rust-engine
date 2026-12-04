//! La plaque tournante à l'écran : le tablier sous les rails du plateau, et, pendant un cran, la
//! voie entière qui pivote à la place de ses tronçons (déjà posés dans leur nouvel axe).

use std::collections::{HashMap, HashSet};
use std::f32::consts::FRAC_PI_4;

use engine_render::CubeInstance;
use engine_voxel::{
    BlockRegistry, CHUNK_SIZE, Chunk, Heading, TURNTABLE, TrackBox, World, plate_cells,
    plate_reach, segment_path, track_axis, track_boxes, track_gauge,
};
use glam::{IVec3, Vec2, Vec3};
use voxel_sim::railway::TURN_SECONDS;

use super::tracks::track_parts;

/// La largeur et l'épaisseur du tablier.
const DECK: Vec2 = Vec2::new(2.7, 0.04);
/// La teinte de son acier.
const STEEL: Vec3 = Vec3::new(0.06, 0.065, 0.075);
/// Au-delà, un plateau ne se dessine plus.
const REACH: f32 = 128.0;

#[derive(Debug, Clone, Copy)]
struct Turn {
    from: u8,
    to: u8,
    /// Quand la fenêtre l'a vu commencer ; `None` : à la prochaine image.
    since: Option<f32>,
}

/// Un palier d'un chunk reçu : le compteur de crans qu'on lui connaît.
#[derive(Debug, Default)]
pub struct Plates {
    pivots: HashMap<IVec3, u8>,
    turning: HashMap<IVec3, Turn>,
}

impl Plates {
    /// Les paliers d'un chunk reçu ou changé : un compteur qui bouge lance un cran.
    pub fn read_chunk(&mut self, pos: IVec3, chunk: &Chunk, registry: &BlockRegistry) {
        let side = CHUNK_SIZE;
        let found: Vec<(IVec3, [u8; 4])> = chunk
            .block_entities()
            .filter_map(|(index, entity)| {
                let (x, y, z) = (index % side, index / (side * side), index / side % side);
                let behavior = registry.def(chunk.get(x, y, z)).behavior.as_deref();
                if behavior != Some(TURNTABLE) {
                    return None;
                }
                let mut data = [0; 4];
                for (slot, &byte) in data.iter_mut().zip(&entity.data) {
                    *slot = byte;
                }
                let cell = World::chunk_origin(pos) + IVec3::new(x as i32, y as i32, z as i32);
                Some((cell, data))
            })
            .collect();
        self.pivots.retain(|&cell, _| {
            World::split(cell).0 != pos || found.iter().any(|&(other, _)| other == cell)
        });
        for (cell, [_, from, to, serial]) in found {
            let known = self.pivots.insert(cell, serial);
            if known.is_some_and(|known| known != serial) {
                let turn = Turn {
                    from,
                    to,
                    since: None,
                };
                self.turning.insert(cell, turn);
            }
        }
    }

    pub fn forget_chunk(&mut self, pos: IVec3) {
        self.pivots.retain(|&cell, _| World::split(cell).0 != pos);
    }

    /// Dessine les tabliers et les plateaux en train de tourner. Renvoie les tronçons que la
    /// voie ordinaire ne doit pas dessiner pendant ce temps.
    pub fn draw(
        &mut self,
        world: &World,
        eye: Vec3,
        now: f32,
        out: &mut Vec<CubeInstance>,
    ) -> HashSet<IVec3> {
        let mut hidden = HashSet::new();
        let registry = world.registry();
        self.turning.retain(|_, turn| {
            let since = *turn.since.get_or_insert(now);
            (0.0..TURN_SECONDS).contains(&(now - since))
        });
        for &pivot in self.pivots.keys() {
            let center = pivot + IVec3::Y;
            let middle = center.as_vec3() + Vec3::new(0.5, 0.0, 0.5);
            if middle.distance(eye) > REACH {
                continue;
            }
            let block = world.block(center);
            let Some(axis) = track_axis(registry, block) else {
                continue;
            };
            let turn = self.turning.get(&pivot);
            // L'axe montré, et de combien le plateau s'en est écarté.
            let (shown, swung) = match turn {
                Some(turn) => {
                    let way = if (turn.from + 1) % 4 == turn.to {
                        1.0
                    } else {
                        -1.0
                    };
                    let done = (now - turn.since.unwrap_or(now)) / TURN_SECONDS;
                    (turn.from, way * FRAC_PI_4 * done.clamp(0.0, 1.0))
                }
                None => (axis, 0.0),
            };
            let along = Heading::new(shown).unit();
            let cell_length = Heading::new(shown).step().as_vec3().length();
            let length = cell_length * (2 * plate_reach(shown) + 1) as f32;
            let yaw = along.y.atan2(along.x) + swung;
            let (sky, lamp) = world.light(center + IVec3::Y);
            let size = Vec3::new(length, DECK.y, DECK.x);
            out.push(
                CubeInstance::new(middle + Vec3::Y * DECK.y / 2.0, size, STEEL)
                    .with_yaw(yaw)
                    .with_light(f32::from(sky) / 15.0, f32::from(lamp) / 15.0),
            );
            if turn.is_none() {
                continue;
            }
            hidden.extend(plate_cells(center, axis));
            let mut boxes: Vec<TrackBox> = Vec::new();
            for cell in plate_cells(center, shown) {
                if let Some(path) = segment_path(cell, shown) {
                    track_boxes(&path, track_gauge(registry, block), &mut boxes);
                }
            }
            let turned = Vec2::from_angle(swung);
            for part in &mut boxes {
                let offset = turned.rotate(Vec2::new(
                    part.center.x - middle.x,
                    part.center.z - middle.z,
                ));
                part.center.x = middle.x + offset.x;
                part.center.z = middle.z + offset.y;
                part.yaw += swung;
            }
            out.extend(track_parts(
                world,
                registry.def(block).face_textures,
                &boxes,
            ));
        }
        hidden
    }
}
