//! Les roues : une suspension qui cherche le sol sous elles, une adhérence de côté, un moteur si
//! un arbre les entraîne, et les roues avant qui braquent.
//!
//! La raideur suit le poids : chaque roue s'enfonce d'autant sous une charrette et sous un
//! chariot lourd. Le sol est cherché à la verticale sous la roue et un peu en avant, ce qui lui
//! fait gravir dalles et escaliers.

use glam::{IVec3, Vec3};

use crate::motion::ship::GRAVITY;
use crate::world::World;

/// La distance du centre de la roue au sol à laquelle la suspension commence à porter.
pub const REACH: f32 = 1.1;
/// L'enfoncement d'une suspension qui porte sa part du poids.
const SAG: f32 = 0.35;
/// L'amortissement de la suspension, en part de l'amortissement critique.
const DAMPING: f32 = 0.7;
/// Ce qui annule la glissade de côté, en 1/s, et la limite, en part du poids porté.
const GRIP: f32 = 8.0;
const GRIP_LIMIT: f32 = 1.5;
/// La vitesse visée à pleine allure, un arbre à 64 tr/min.
pub const TOP_SPEED: f32 = 12.0;
/// La vivacité du moteur, en 1/s.
const DRIVE: f32 = 1.5;
/// Le frein, allure à zéro : d'un véhicule, puis d'un appareil à ailes qui doit rouler.
const BRAKE: f32 = 2.0;
const COASTING: f32 = 0.15;
/// Le braquage des roues avant, en radians.
pub const STEERING: f32 = 0.5;
/// À quelle distance devant la roue elle cherche aussi le sol.
const LOOKAHEAD: f32 = 0.55;

/// Une roue vue par la physique, dans le monde.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Wheel {
    pub center: Vec3,
    pub velocity: Vec3,
    /// Le sens de roulement, à plat.
    pub forward: Vec3,
    /// Devant le centre de masse : elle braque.
    pub front: bool,
    /// La rotation que lui donne son arbre, en tr/min.
    pub speed: f32,
}

/// Ce que fait le conducteur, et ce que porte chaque roue.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Drive {
    pub steer: f32,
    /// L'allure, de -1 à 1.
    pub throttle: f32,
    /// La masse portée par chaque roue.
    pub share: f32,
    pub winged: bool,
}

/// Le dessus de ce qui arrête un corps sous `from`, à `depth` blocs au plus.
fn ground_below(world: &World, from: Vec3, depth: f32) -> Option<f32> {
    let (x, z) = (from.x.floor() as i32, from.z.floor() as i32);
    let (fx, fz) = (from.x - x as f32, from.z - z as f32);
    let lowest = (from.y - depth).floor() as i32;
    for y in (lowest..=from.y.floor() as i32).rev() {
        let cell = IVec3::new(x, y, z);
        if !world.is_solid(cell) {
            continue;
        }
        let top = match world.collision_boxes(cell) {
            Some(boxes) if !boxes.is_empty() => boxes
                .iter()
                .filter(|b| b.min.x <= fx && fx <= b.max.x && b.min.z <= fz && fz <= b.max.z)
                .map(|b| b.max.y)
                .fold(f32::MIN, f32::max),
            _ => 1.0,
        };
        let top = y as f32 + top;
        if top <= from.y && from.y - top <= depth {
            return Some(top);
        }
    }
    None
}

/// Le sol sous la roue ou un peu devant elle, comme pour le contact de suspension.
pub fn ground_contact(world: &World, center: Vec3, forward: Vec3, velocity: Vec3) -> Option<f32> {
    let ahead = forward * (LOOKAHEAD * velocity.dot(forward).signum());
    [center, center + ahead]
        .into_iter()
        .filter_map(|from| ground_below(world, from, REACH))
        .reduce(f32::max)
}

/// Les forces à appliquer à la roue et au châssis.
pub(crate) fn wheel_forces(world: &World, wheel: Wheel, drive: Drive) -> Option<(Vec3, Vec3)> {
    let ground = ground_contact(world, wheel.center, wheel.forward, wheel.velocity)?;
    let squeeze = (REACH - (wheel.center.y - ground)).max(0.0);
    let stiffness = drive.share * GRAVITY / SAG;
    let damper = 2.0 * DAMPING * (stiffness * drive.share).sqrt();
    let load = (stiffness * squeeze - damper * wheel.velocity.y).max(0.0);
    let forward = if wheel.front && drive.steer != 0.0 {
        let right = wheel.forward.cross(Vec3::Y);
        let angle = drive.steer * STEERING;
        wheel.forward * angle.cos() + right * angle.sin()
    } else {
        wheel.forward
    };
    let side = forward.cross(Vec3::Y);
    let grip = (-wheel.velocity.dot(side) * GRIP * drive.share)
        .clamp(-GRIP_LIMIT * load, GRIP_LIMIT * load);
    let rolling = wheel.velocity.dot(forward);
    let push = if drive.throttle != 0.0 && wheel.speed != 0.0 {
        let target = drive.throttle * TOP_SPEED * (wheel.speed.abs() / 64.0);
        (target - rolling) * DRIVE * drive.share
    } else if drive.throttle == 0.0 {
        -rolling * drive.share * if drive.winged { COASTING } else { BRAKE }
    } else {
        0.0
    };
    Some((
        Vec3::Y * load,
        side * grip + forward * push.clamp(-load, load),
    ))
}

#[cfg(test)]
mod tests;
