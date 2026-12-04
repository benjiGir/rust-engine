//! Le **déraillement** : la voiture quitte sa voie et devient une structure libre, que la physique
//! fait glisser, basculer et heurter le terrain ; puis la **remise sur rails**, qui la repose sur
//! un tronçon droit. Rien d'elle n'est défait : ses blocs, ses coffres et ses passagers restent.

use glam::{IVec3, Quat, Vec2, Vec3};

use super::{BOGIE, TRAIN_CONTROLS, TrainCar, TrainError, apply, behaves};
use crate::grid::BlockAccess;
use crate::motion::piston::block_facing;
use crate::motion::subgrid::{SubGrid, TurnAxis};
use crate::motion::track::Heading;
use crate::motion::track::route::Sections;

/// Les cases de la structure qui portent ce comportement.
fn parts(grid: &SubGrid, wanted: &str) -> Vec<IVec3> {
    let registry = grid.registry();
    let mut found: Vec<IVec3> = grid
        .cells()
        .filter(|&c| behaves(registry, grid.block(c), wanted))
        .collect();
    found.sort_by_key(IVec3::to_array);
    found
}

/// Une voiture déraillée : une structure libre qui porte un bogie.
pub fn is_wreck(grid: &SubGrid) -> bool {
    grid.rail.is_none() && grid.drive.is_none() && !parts(grid, BOGIE).is_empty()
}

/// Sort la voiture de sa voie : elle garde sa place et son penchant, et part à la vitesse
/// `velocity` en tournant de `tumble` (autour des axes x et z du monde).
pub fn derail_car(grid: &mut SubGrid, velocity: Vec3, tumble: Vec2) {
    let attitude = grid.attitude();
    grid.rail = None;
    grid.pitch = 0.0;
    grid.swivel = [0.0; 2];
    grid.set_attitude(attitude);
    grid.velocity = velocity;
    grid.tumble = tumble;
    grid.yaw_rate = 0.0;
}

/// L'avant de la voiture, dans son repère : celui qu'elle avait, sinon dos à son poste de
/// conduite, sinon d'un bogie vers l'autre.
fn local_nose(grid: &SubGrid, bogies: &[IVec3]) -> Vec3 {
    if grid.nose != Vec3::ZERO {
        return grid.nose;
    }
    let behind = parts(grid, TRAIN_CONTROLS)
        .first()
        .and_then(|&c| block_facing(grid.registry().def(grid.block(c))));
    match (behind, bogies) {
        (Some(facing), _) => -facing.as_vec3(),
        (None, [a, b]) => (*b - *a).as_vec3().normalize_or(Vec3::X),
        _ => Vec3::X,
    }
}

/// Repose la voiture déraillée `grid` sur le tronçon droit `track`, son milieu au-dessus de lui,
/// tournée du côté qu'elle regarde le plus. En cas d'échec, rien ne change.
pub fn rerail_car(grid: &mut SubGrid, track: IVec3, sections: Sections) -> Result<(), TrainError> {
    let bogies = parts(grid, BOGIE);
    let nose = local_nose(grid, &bogies);
    let nose = if nose.x.abs() >= nose.z.abs() {
        Vec3::X * nose.x.signum()
    } else {
        Vec3::Z * nose.z.signum()
    };
    let section = sections(track).ok_or(TrainError::OffTrack(track))?;
    let ahead = Heading::new(section.axis);
    let step = ahead.step();
    if step.x.abs() + step.z.abs() != 1 {
        return Err(TrainError::NotLinked);
    }
    let looking = grid.direction_to_world(nose);
    let against = step.as_vec3().dot(looking) < 0.0;
    let toward = if against { ahead.back() } else { ahead };
    let car = match *bogies.as_slice() {
        [] => return Err(TrainError::NoBogie),
        [_] => TrainCar::single(track, section.axis, toward),
        [a, b] => {
            if a.y != b.y {
                return Err(TrainError::Unlevel);
            }
            let apart = (b - a).abs();
            if apart.x != 0 && apart.z != 0 {
                return Err(TrainError::NotLinked);
            }
            let length = apart.x + apart.z;
            let rear = track - toward.step() * (length / 2);
            let front = rear + toward.step() * length;
            TrainCar::between(rear, front, sections).ok_or(TrainError::NotLinked)?
        }
        _ => return Err(TrainError::TooManyBogies),
    };
    grid.pivot = bogies
        .iter()
        .map(|b| b.as_vec3() + Vec3::new(0.5, 0.0, 0.5))
        .sum::<Vec3>()
        / bogies.len() as f32;
    grid.nose = nose;
    grid.axis = TurnAxis::Yaw;
    grid.tilt = Quat::IDENTITY;
    grid.tumble = Vec2::ZERO;
    grid.velocity = Vec3::ZERO;
    grid.yaw_rate = 0.0;
    let place = car.place(nose);
    apply(grid, &place);
    grid.rail = Some(Box::new(car));
    Ok(())
}
