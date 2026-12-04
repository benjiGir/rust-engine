//! L'approche des **heurtoirs** : un train qui arrive sur un heurtoir ralentit avant de le
//! toucher, au lieu de s'arrêter net à pleine vitesse. Le contact lui-même reste celui de tout
//! bloc (voir `drive_train`).

use engine_voxel::{ChunkStreamer, Consist, GridId, SubGrid, SubGrids};
use glam::{IVec3, Vec3};

use super::driving::Pull;

/// Le comportement d'un heurtoir.
pub const BUFFER_STOP: &str = "core:buffer_stop";
/// Jusqu'où on le cherche devant le bogie de tête, en blocs.
const LOOK: f32 = 40.0;
/// La part du freinage possible que prend l'approche.
const SLOWING: f32 = 0.4;
/// La vitesse la plus lente de l'approche : celle du contact.
const CREEP: f32 = 0.8;
/// Le pas de la recherche le long de la voie.
const STRIDE: f32 = 0.5;

/// La vitesse `speed` (positive vers la tête) du train, limitée s'il approche d'un heurtoir.
pub(crate) fn approach(
    streamer: &ChunkStreamer,
    grids: &SubGrids,
    train: &Consist,
    pull: Pull,
    speed: f32,
) -> f32 {
    if speed == 0.0 {
        return speed;
    }
    let toward_head = speed > 0.0;
    let leader = if toward_head {
        train.cars.first()
    } else {
        train.cars.last()
    };
    let Some(&(leader, flipped)) = leader else {
        return speed;
    };
    match gap(streamer, grids, leader, toward_head != flipped) {
        Some(gap) => {
            let slowing = SLOWING * pull.braking(speed);
            let cap = (2.0 * slowing * gap.max(0.0)).sqrt().max(CREEP);
            speed.signum() * speed.abs().min(cap)
        }
        None => speed,
    }
}

/// La distance entre le bout de la voiture `car`, qui roule vers son avant (`ahead`) ou son
/// arrière, et la traverse du premier heurtoir devant.
fn gap(streamer: &ChunkStreamer, grids: &SubGrids, car: GridId, ahead: bool) -> Option<f32> {
    let grid = grids.get(car)?.borrow();
    let (mut run, done) = grid.rail.as_ref()?.head(ahead)?;
    let (from, toward) = run.point(done);
    let sections = |cell| engine_voxel::section_at(streamer, cell);
    // La distance parcourue depuis le bogie jusqu'au début du morceau.
    let mut base = -done;
    let mut s = done;
    while base + s < LOOK {
        if s > run.length() {
            base += run.length();
            s -= run.length();
            run = run.next(&sections, 0.0)?;
            continue;
        }
        let (at, _) = run.point(s);
        let found = [1.5, 2.5].into_iter().find_map(|height| {
            let cell = (at + Vec3::Y * height).floor().as_ivec3();
            is_buffer(streamer, cell).then_some(cell)
        });
        if let Some(cell) = found {
            // La traverse est au milieu de la case du heurtoir.
            let beam = cell.as_vec3() + Vec3::splat(0.5);
            let flat = (beam - from) * Vec3::new(1.0, 0.0, 1.0);
            let along = base + s;
            let to_beam = flat.length().min(along + STRIDE);
            return Some(to_beam - overhang(&grid, from, toward));
        }
        s += STRIDE;
    }
    None
}

fn is_buffer(streamer: &ChunkStreamer, cell: IVec3) -> bool {
    let world = streamer.world();
    world.registry().def(world.block(cell)).behavior.as_deref() == Some(BUFFER_STOP)
}

/// De combien la caisse dépasse du bogie en `from`, dans le sens `toward`.
fn overhang(grid: &SubGrid, from: Vec3, toward: Vec3) -> f32 {
    grid.cells()
        .map(|cell| (grid.to_world(cell.as_vec3() + Vec3::splat(0.5)) - from).dot(toward) + 0.5)
        .fold(0.0, f32::max)
}
