//! Les forces d'un vaisseau : ce que l'eau, les ballons, les hélices et la barre exercent sur
//! une structure mobile. La gravité, les chocs et les rotations sont l'affaire du corps rigide
//! (voir `motion/body.rs`).
//!
//! # Les forces
//!
//! Chaque force s'applique **à l'endroit de son bloc** : une structure chargée ou portée d'un
//! seul côté penche.
//! - **flottaison** : un bloc immergé déplace 1,6 de masse d'eau (un bloc de bois, qui pèse 1,
//!   flotte à moitié enfoncé), au prorata de sa hauteur sous la surface ;
//! - **ballons** : chacun ajoute une portance de 4 ;
//! - **hélices** : la poussée suit la vitesse de rotation reçue par leur réseau
//!   (`Kinetic::speed`), dans le sens où elles regardent ;
//! - **l'air chaud** : la poche retenue au-dessus des braseros porte en son centre, moins en
//!   altitude (voir `motion/air.rs`) ; le vent la pousse ;
//! - **rotors** : la poussée suit leurs pales, leur rotation et les manettes ;
//! - **la barre** : un couple de lacet choisi par le pilote ;
//! - **le redresseur** : un léger rappel vers l'horizontale, pour qu'un vaisseau un peu
//!   déséquilibré penche sans se retourner ;
//! - **frottements** : faibles dans l'air, forts dans l'eau.

use glam::{IVec3, Mat3, Quat, Vec3};

use crate::motion::air::{self, Pocket};
use crate::motion::subgrid::SubGrid;
use crate::world::World;

pub const GRAVITY: f32 = 24.0;
/// La masse d'eau déplacée par un bloc immergé (un bloc de bois pèse 1).
pub const WATER_DISPLACEMENT: f32 = 1.6;
/// La portance d'un ballon.
pub const BALLOON_LIFT: f32 = 4.0;
/// La poussée d'une hélice à 64 tr/min.
pub const THRUST_AT_64: f32 = 60.0;
/// L'accélération angulaire de la barre à fond, en rad/s².
pub const STEER_ACCEL: f32 = 1.2;
/// Le rappel vers l'horizontale, en rad/s² pour une structure couchée sur le flanc.
pub const RIGHTING_ACCEL: f32 = 2.0;
pub(crate) const AIR_DRAG: f32 = 0.25;
pub(crate) const WATER_DRAG: f32 = 1.8;
pub(crate) const YAW_DRAG: f32 = 1.4;
/// L'amortissement du roulis et du tangage, dans l'air et dans l'eau.
pub(crate) const TUMBLE_DRAG: (f32, f32) = (1.0, 2.5);
/// Au-delà, Rapier finit par laisser passer une coque à travers un sol d'un bloc.
pub const MAX_SPEED: f32 = 24.0;
/// La rotation la plus rapide, en rad/s.
pub(crate) const MAX_SPIN: f32 = 3.0;

/// Ce que fait le pilote.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ShipInput {
    /// De -1 (à gauche) à 1 (à droite).
    pub steer: f32,
    /// La vitesse du vent, en blocs par seconde.
    pub wind: Vec3,
}

/// Ce qui s'est passé pendant un pas.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct StepReport {
    /// Le déplacement de la structure et sa rotation autour de la verticale pendant ce pas.
    pub moved: Vec3,
    pub turned: f32,
    /// Combien de blocs sont dans l'eau.
    pub submerged: usize,
    /// La structure attend que le terrain autour d'elle soit chargé.
    pub frozen: bool,
}

/// La force et le couple (autour du centre de masse), dans le repère du monde, sans la gravité.
#[derive(Debug, Clone, Copy, Default)]
pub(crate) struct Forces {
    pub force: Vec3,
    pub torque: Vec3,
    pub submerged: usize,
}

/// Une case qui reçoit des forces : son centre dans le repère local.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Part {
    pub cell: IVec3,
    pub lift: f32,
    pub propeller: bool,
    pub rotor: Option<air::Rotor>,
}

/// Le bloc est-il de l'eau ?
fn is_water(world: &World, pos: IVec3) -> bool {
    world.registry().def(world.block(pos)).fluid.as_deref() == Some("core:water")
}

/// La part d'un bloc centré en `center` qui est dans l'eau, de 0 à 1.
fn wet_fraction(world: &World, center: Vec3) -> f32 {
    let (low, high) = (center.y - 0.5, center.y + 0.5);
    let (x, z) = (center.x.floor() as i32, center.z.floor() as i32);
    (low.floor() as i32..=high.floor() as i32)
        .filter(|&y| is_water(world, IVec3::new(x, y, z)))
        .map(|y| (high.min(y as f32 + 1.0) - low.max(y as f32)).max(0.0))
        .sum()
}

/// La poussée locale de l'hélice posée en `cell` (nulle si rien ne la fait tourner).
fn thrust(grid: &SubGrid, cell: IVec3) -> Vec3 {
    let (chunk, [x, y, z]) = World::split(cell);
    let entity = grid
        .world()
        .chunk(chunk)
        .and_then(|c| c.block_entity(x, y, z));
    let speed = entity
        .and_then(|e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
        .unwrap_or(0.0);
    crate::tech::circuits::facing_of(entity).as_vec3() * (speed / 64.0) * THRUST_AT_64
}

/// La poussée locale du rotor en `cell`, selon sa rotation et les manettes.
fn rotor_thrust(grid: &SubGrid, cell: IVec3, rotor: air::Rotor) -> Vec3 {
    let (chunk, [x, y, z]) = World::split(cell);
    let speed = grid
        .world()
        .chunk(chunk)
        .and_then(|c| c.block_entity(x, y, z))
        .and_then(|e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
        .unwrap_or(0.0);
    let lever = if rotor.lifting() {
        f32::from(grid.flight.flame) / f32::from(air::MAX_FLAME)
    } else {
        f32::from(grid.flight.power) / f32::from(air::MAX_CRUISE)
    };
    rotor.thrust.as_vec3()
        * (f32::from(rotor.blades) * air::BLADE_THRUST * (speed.abs() / 64.0) * lever)
}

/// Somme les forces d'une structure. `center` : son centre de masse dans le monde ;
/// `inertia` : son inertie dans le repère local.
pub(crate) fn forces(
    grid: &SubGrid,
    (parts, pocket): (&[Part], &Pocket),
    world: &World,
    attitude: Quat,
    center: Vec3,
    inertia: Mat3,
    input: ShipInput,
) -> Forces {
    let mut out = Forces::default();
    for part in parts {
        let at = grid.position + attitude * (part.cell.as_vec3() + Vec3::splat(0.5) - grid.pivot);
        let wet = wet_fraction(world, at);
        if wet >= 0.5 {
            out.submerged += 1;
        }
        // Un ballon porte comme `lift` blocs de masse 1 que la gravité tirerait vers le haut.
        let mut force = Vec3::Y * (GRAVITY * (WATER_DISPLACEMENT * wet + part.lift));
        if part.propeller {
            force += attitude * thrust(grid, part.cell);
        }
        if let Some(rotor) = part.rotor {
            force += attitude * rotor_thrust(grid, part.cell, rotor) * air::air_density(at.y);
        }
        out.force += force;
        out.torque += (at - center).cross(force);
    }
    // L'air chaud porte au centre de la poche, et offre sa surface au vent.
    let warm = grid.flight.heat.min(pocket.cells as f32);
    if warm > 0.0 {
        let at = grid.position + attitude * (pocket.center - grid.pivot);
        let drift = input.wind - grid.velocity;
        let surface = (pocket.cells as f32).powf(2.0 / 3.0) * (warm / pocket.cells as f32);
        // Un ballon monte et descend sans s'emballer : l'enveloppe freine à la verticale.
        let lift =
            GRAVITY * warm * air::air_density(at.y) - grid.velocity.y * air::BUOYANT_DAMPING * warm;
        let force = Vec3::Y * lift + Vec3::new(drift.x, 0.0, drift.z) * (air::WIND_DRAG * surface);
        out.force += force;
        out.torque += (at - center).cross(force);
    }
    // La barre et le redresseur sont des accélérations angulaires voulues : le couple qui les
    // donne dépend de l'inertie de la structure.
    let turn = Mat3::from_quat(attitude);
    let world_inertia = turn * inertia * turn.transpose();
    // `rotate_y` (le lacet du jeu) tourne à l'envers du sens direct autour de +Y.
    let wanted = Vec3::Y * (-input.steer * STEER_ACCEL)
        + (attitude * Vec3::Y).cross(Vec3::Y) * RIGHTING_ACCEL;
    out.torque += world_inertia * wanted;
    out
}
