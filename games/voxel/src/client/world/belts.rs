//! Les piles portées par les courroies et les établis de pose, telles que la fenêtre les anime. Le serveur n'écrit le
//! mouvement d'une pile qu'à ses passages d'un segment à l'autre (voir
//! [`engine_voxel::BeltMotion`]) et envoie alors le chunk ; la fenêtre en déduit sa place à chaque
//! image, depuis l'heure à laquelle elle l'a reçu.

use std::collections::HashMap;
use std::time::Instant;

use engine_render::CubeInstance;
use engine_voxel::{
    BeltMotion, BeltSlope, BlockRegistry, CHUNK_SIZE, Chunk, MACHINE_TICKS_PER_SECOND, World,
    belt_load, belt_motion,
};
use glam::{IVec3, Vec3};

/// La hauteur du dessus d'un tapis dans sa case.
const SURFACE: f32 = 13.0 / 16.0;
/// Une pente est faite de marches : la pile y passe un peu au-dessus de la ligne droite, sauf aux
/// deux bouts, pour ne pas s'y enfoncer.
const STEP_LIFT: f32 = 2.0 / 16.0;

struct Carried {
    cell: IVec3,
    /// Le sens de la courroie.
    forward: Vec3,
    slope: BeltSlope,
    item: String,
    motion: Option<BeltMotion>,
    received: Instant,
}

impl Carried {
    /// La progression de la pile à l'instant `now`, de 0 à 1.
    fn progress(&self, now: Instant) -> f32 {
        self.motion.map_or(0.0, |m| {
            let ticks = now.saturating_duration_since(self.received).as_secs_f32()
                * MACHINE_TICKS_PER_SECOND as f32;
            (m.progress + m.rate * ticks).clamp(0.0, 1.0)
        })
    }

    /// Le point du tapis sous la pile.
    fn place(&self, now: Instant) -> Vec3 {
        let progress = self.progress(now);
        self.cell.as_vec3()
            + Vec3::new(0.5, SURFACE, 0.5)
            + self.forward * (progress - 0.5)
            + Vec3::Y * climb(self.slope, progress)
    }
}

/// La hauteur d'une pile par rapport au tapis d'un segment plat.
fn climb(slope: BeltSlope, progress: f32) -> f32 {
    if slope == BeltSlope::Flat {
        return 0.0;
    }
    let from_an_end = progress.min(1.0 - progress);
    slope.height(progress) + STEP_LIFT * (4.0 * from_an_end).min(1.0)
}

/// Pose sur le tapis un modèle d'objet centré sur l'origine : un modèle plat (une icône en
/// relief) est couché, puis le tout est remonté jusqu'à ce que son point le plus bas touche
/// `surface`.
pub fn rest_on(parts: &mut [CubeInstance], surface: Vec3) {
    let extent = |axis: usize| {
        parts.iter().fold(0.0f32, |far, p| {
            far.max(p.center[axis].abs() + p.size[axis] / 2.0)
        })
    };
    if extent(2) < extent(1) / 2.0 {
        for part in &mut *parts {
            let [x, y, z] = part.center;
            part.center = [x, z, -y];
            let [x, y, z] = part.size;
            part.size = [x, z, y];
        }
    }
    let lowest = parts
        .iter()
        .map(|p| p.center[1] - p.size[1] / 2.0)
        .fold(f32::MAX, f32::min);
    for part in parts {
        let lifted = Vec3::from_array(part.center) + surface - Vec3::Y * lowest;
        part.center = lifted.to_array();
    }
}

/// Les piles en route, par chunk reçu.
#[derive(Default)]
pub struct Belts {
    chunks: HashMap<IVec3, Vec<Carried>>,
}

impl Belts {
    /// Un chunk reçu ou changé : ses courroies chargées. Une pile dont le mouvement n'a pas changé
    /// garde son heure de réception.
    pub fn read_chunk(&mut self, pos: IVec3, chunk: &Chunk, registry: &BlockRegistry) {
        let now = Instant::now();
        let before = self.chunks.remove(&pos).unwrap_or_default();
        let side = CHUNK_SIZE;
        let carried: Vec<Carried> = chunk
            .block_entities()
            .filter_map(|(index, entity)| {
                let item = &belt_load(entity)?.item;
                let (x, y, z) = (index % side, index / (side * side), index / side % side);
                let def = registry.def(chunk.get(x, y, z));
                if !def.is_carrier() {
                    return None;
                }
                let cell = World::chunk_origin(pos) + IVec3::new(x as i32, y as i32, z as i32);
                let motion = belt_motion(entity);
                let received = before
                    .iter()
                    .find(|c| c.cell == cell && c.motion == motion && c.item == *item)
                    .map_or(now, |c| c.received);
                Some(Carried {
                    cell,
                    // Un établi de pose n'a pas de sens : sa pile reste au milieu.
                    forward: def.flow.map_or(Vec3::ZERO, |f| f.as_vec3()),
                    slope: def.belt.as_ref().map_or(BeltSlope::Flat, |b| b.slope),
                    item: item.clone(),
                    motion,
                    received,
                })
            })
            .collect();
        if !carried.is_empty() {
            self.chunks.insert(pos, carried);
        }
    }

    pub fn forget_chunk(&mut self, pos: IVec3) {
        self.chunks.remove(&pos);
    }

    /// Chaque pile à dessiner : son objet et le point du tapis sous elle.
    pub fn items(&self) -> impl Iterator<Item = (&str, Vec3)> {
        let now = Instant::now();
        self.chunks
            .values()
            .flatten()
            .map(move |c| (c.item.as_str(), c.place(now)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part(center: Vec3, size: Vec3) -> CubeInstance {
        CubeInstance::new(center, size, Vec3::ONE)
    }

    #[test]
    fn a_slope_carries_a_stack_from_one_level_to_the_next() {
        // Les bouts rejoignent les tapis voisins, un étage plus bas pour une montée.
        assert_eq!(climb(BeltSlope::Up, 0.0), -1.0);
        assert_eq!(climb(BeltSlope::Up, 1.0), 0.0);
        assert_eq!(climb(BeltSlope::Down, 0.0), 0.0);
        assert_eq!(climb(BeltSlope::Down, 1.0), -1.0);
        assert_eq!(climb(BeltSlope::Up, 0.5), -0.5 + STEP_LIFT);
        assert_eq!(climb(BeltSlope::Flat, 0.5), 0.0);
    }

    #[test]
    fn a_flat_model_lies_on_the_belt_and_a_cube_stands_on_it() {
        let surface = Vec3::new(3.0, 5.0, 7.0);
        // Une icône : haute et large, mince en profondeur.
        let mut flat = [part(Vec3::new(0.0, 0.25, 0.0), Vec3::new(1.0, 0.5, 0.1))];
        rest_on(&mut flat, surface);
        assert_eq!(flat[0].size, [1.0, 0.1, 0.5]);
        assert!((flat[0].center[1] - 5.05).abs() < 1e-5);
        let mut cube = [part(Vec3::ZERO, Vec3::splat(0.4))];
        rest_on(&mut cube, surface);
        assert_eq!(cube[0].size, [0.4; 3]);
        assert!((cube[0].center[1] - 5.2).abs() < 1e-5);
    }
}
