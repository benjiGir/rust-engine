//! Les forces d'un vaisseau : ce que l'eau, les ballons, les hélices et la barre exercent sur
//! une structure mobile. La gravité, les chocs et les rotations sont l'affaire du corps rigide
//! (voir `motion/body.rs`).
//!
//! # Les forces
//!
//! Chaque force s'applique **à l'endroit de son bloc** : une structure chargée ou portée d'un
//! seul côté penche.
//! - **flottaison** : un bloc immergé déplace 1,6 de masse d'eau (un bloc de bois, qui pèse 1,
//!   flotte à moitié enfoncé), au prorata de sa hauteur sous la surface, que la houle monte et
//!   descend sous chaque bloc (voir `fluids/swell.rs`) ;
//! - **le courant** : une eau qui coule entraîne ce qui y trempe ;
//! - **ballons** : chacun ajoute une portance de 4 ;
//! - **hélices** : la poussée suit la vitesse de rotation reçue par leur réseau
//!   (`Kinetic::speed`), dans le sens où elles regardent ;
//! - **l'air chaud** : la poche retenue au-dessus des braseros porte en son centre, moins en
//!   altitude (voir `motion/air.rs`) ; le vent la pousse ;
//! - **rotors** : la poussée suit leurs pales, leur rotation et les manettes ;
//! - **ailes, dérives, gouvernes, gyroscopes et aérolithes** (voir `motion/air/wing.rs`) ;
//! - **roues** : suspension, adhérence, moteur et braquage (voir `motion/air/wheel.rs`) ;
//! - **la barre** : un couple de lacet choisi par le pilote ;
//! - **le redresseur** : un léger rappel vers l'horizontale, pour qu'un vaisseau un peu
//!   déséquilibré penche sans se retourner ;
//! - **frottements** : faibles dans l'air, forts dans l'eau.

use glam::{IVec3, Mat3, Quat, Vec3};

use crate::fluids::swell::Swell;
use crate::motion::air::wheel::{self, Drive, Wheel};
use crate::motion::air::wing::{self, Surface, SurfaceKind};
use crate::motion::air::{self, Pocket};
use crate::motion::subgrid::SubGrid;
use crate::physics::flow_at;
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
/// Le frottement d'un appareil qui a des ailes : il file mieux qu'une barge.
pub(crate) const WINGED_DRAG: f32 = 0.1;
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
    /// La manche, de -1 (piquer) à 1 (cabrer).
    pub pitch: f32,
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
    pub surface: Option<Surface>,
    pub aerolith: bool,
    /// Le sens de roulement d'une roue.
    pub wheel: Option<IVec3>,
}

/// Ce que porte une structure pour voler, hors de ses cases une à une.
pub(crate) struct Fittings<'a> {
    pub parts: &'a [Part],
    pub pocket: &'a Pocket,
    pub gyros: usize,
    pub wheels: usize,
    pub mass: f32,
    pub winged: bool,
    /// La houle du moment, si le monde en a une.
    pub swell: Option<Swell>,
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

/// Le courant au niveau d'un bloc centré en `center`, s'il trempe dans l'eau.
fn current(world: &World, center: Vec3) -> Vec3 {
    let low = (center - Vec3::Y * 0.45).floor().as_ivec3();
    [center.floor().as_ivec3(), low]
        .into_iter()
        .find(|&cell| is_water(world, cell))
        .map_or(Vec3::ZERO, |cell| flow_at(world, cell))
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

/// La rotation que reçoit le bloc en `cell`, en tr/min.
pub fn shaft_speed(grid: &SubGrid, cell: IVec3) -> f32 {
    let (chunk, [x, y, z]) = World::split(cell);
    grid.world()
        .chunk(chunk)
        .and_then(|c| c.block_entity(x, y, z))
        .and_then(|e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
        .unwrap_or(0.0)
}

/// La poussée locale du rotor en `cell`, selon sa rotation et les manettes.
fn rotor_thrust(grid: &SubGrid, cell: IVec3, rotor: air::Rotor) -> Vec3 {
    let speed = shaft_speed(grid, cell);
    let lever = if rotor.lifting() {
        air::ROTOR_LIFT * f32::from(grid.flight.flame) / f32::from(air::MAX_FLAME)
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
    fittings: Fittings<'_>,
    world: &World,
    attitude: Quat,
    center: Vec3,
    inertia: Mat3,
    input: ShipInput,
) -> Forces {
    let mut out = Forces::default();
    let Fittings {
        parts,
        pocket,
        gyros,
        wheels,
        mass,
        winged,
        swell,
    } = fittings;
    // La masse que le frottement de l'eau retient, par bloc : de quoi suivre le courant.
    let share = mass / parts.len().max(1) as f32;
    let mut grounded = false;
    // L'axe de roulis d'un appareil à ailes.
    let mut spine: Option<Vec3> = None;
    let up = attitude * Vec3::Y;
    let spin = Vec3::new(grid.tumble.x, -grid.yaw_rate, grid.tumble.y);
    let mut elevators: Vec<(Vec3, f32)> = Vec::new();
    for part in parts {
        let at = grid.position + attitude * (part.cell.as_vec3() + Vec3::splat(0.5) - grid.pivot);
        // Sous une vague, le bloc trempe comme s'il était plus bas.
        let wave = swell.map_or(0.0, |swell| swell.lift(world, at));
        let wet = wet_fraction(world, at - Vec3::Y * wave);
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
        if wet > 0.0 {
            force += current(world, at) * (share * WATER_DRAG * wet.min(1.0));
        }
        let arm = at - center;
        let velocity = grid.velocity + spin.cross(arm);
        if part.aerolith {
            // Chaque cristal vise sa propre place sous la consigne : l'îlot se remet d'aplomb.
            let hold = grid.flight.hold.unwrap_or(grid.position.y);
            let local = part.cell.as_vec3() + Vec3::splat(0.5) - grid.pivot;
            force += wing::aerolith_force(hold + local.y - at.y, velocity);
        }
        out.force += force;
        out.torque += arm.cross(force);
        if let Some(heading) = part.wheel {
            let rolling = attitude * heading.as_vec3();
            let flat = Vec3::new(rolling.x, 0.0, rolling.z).normalize_or_zero();
            let wheel = Wheel {
                center: at,
                velocity,
                forward: flat,
                front: arm.dot(flat) > 0.25,
                speed: shaft_speed(grid, part.cell),
            };
            let drive = Drive {
                steer: input.steer,
                throttle: f32::from(grid.flight.power) / f32::from(air::MAX_CRUISE),
                share: mass / wheels.max(1) as f32,
                winged,
            };
            if let Some((load, drag)) = wheel::wheel_forces(world, wheel, drive) {
                grounded = true;
                out.force += load + drag;
                out.torque += arm.cross(load) + (arm - up * arm.dot(up)).cross(drag);
            }
        }
        if let Some(surface) = part.surface {
            // Le lacet ne compte pas pour une aile : sinon celle de l'extérieur d'un virage, plus
            // rapide, ferait verser l'appareil en spirale.
            let point = if surface.kind == SurfaceKind::Wing {
                grid.velocity + (spin - up * spin.dot(up)).cross(arm)
            } else {
                velocity
            };
            let flow = point - input.wind;
            let (plate, camber) = wing::surface_forces(surface, attitude, flow);
            let thin = air::air_density(at.y);
            let ahead = attitude * surface.forward.as_vec3();
            out.force += (plate + camber) * thin;
            // Une aile ne fait ni cabrer ni piquer, où qu'elle soit posée : seules les dérives et
            // les gouvernes, à la queue, tiennent le nez dans le vent.
            let level = arm - ahead * arm.dot(ahead);
            let at_plate = if surface.kind == SurfaceKind::Wing {
                level
            } else {
                arm
            };
            out.torque += (at_plate.cross(plate) + level.cross(camber)) * thin;
            match surface.kind {
                SurfaceKind::Elevator => elevators.push((ahead, flow.dot(ahead))),
                SurfaceKind::Wing => spine = Some(ahead),
                SurfaceKind::Fin => {}
            }
        }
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
    // Posé sur ses roues, un véhicule tourne par elles et non par la barre.
    let helm = if grounded { 0.0 } else { STEER_ACCEL };
    let wanted = Vec3::Y * (-input.steer * helm)
        + up.cross(Vec3::Y) * RIGHTING_ACCEL
        + wing::elevator_accel(input.pitch, &elevators, up)
        + wing::gyro_accel(gyros, up, spin)
        + spine.map_or(Vec3::ZERO, |axis| wing::level_accel(axis, up));
    out.torque += world_inertia * wanted;
    out
}
