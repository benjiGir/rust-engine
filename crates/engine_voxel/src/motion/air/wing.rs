//! Ce qui vole sans air chaud : les ailes, les dérives, les gouvernes, le gyroscope et
//! l'aérolithe.
//!
//! # Une surface
//!
//! Aile, dérive et gouverne sont des **plaques**. Toute vitesse (par rapport au vent) qui les
//! frappe de face est freinée : un nez qui se lève prend de la portance, une dérive empêche de
//! glisser de côté, une aile freine la chute. L'**aile** porte en plus dès qu'elle avance, et ne
//! fait ni piquer ni cabrer : on n'a pas à équilibrer un avion au bloc près. C'est la queue
//! (dérive et gouvernes derrière le centre) qui tient le nez dans le vent.
//!
//! # La gouverne
//!
//! Elle est une plaque, et la manche du pilote (cabrer ou piquer) n'agit que par elle, d'autant
//! plus que l'avion va vite.
//!
//! # L'aérolithe
//!
//! Un cristal qui porte jusqu'à [`AEROLITH_LIFT`] blocs de masse 1 et se tient à sa hauteur
//! consigne (voir `Flight::hold`).

use glam::{IVec3, Quat, Vec3};

use crate::motion::ship::GRAVITY;

/// La traînée d'une plaque, par bloc/s de face et par bloc/s de vitesse.
pub const PLATE_DRAG: f32 = 0.6;
/// La portance d'une aile par (bloc/s)² vers l'avant.
pub const WING_LIFT: f32 = 0.2;
/// Au-delà de cette vitesse, une aile ne porte pas davantage.
pub const LIFT_SPEED: f32 = 12.0;
/// L'accélération angulaire de la manche, avec assez de gouvernes à pleine vitesse, en rad/s².
pub const PITCH_ACCEL: f32 = 1.8;
/// La vitesse où une gouverne répond à plein.
const CONTROL_SPEED: f32 = 8.0;
/// Le nombre de gouvernes qui donnent la pleine autorité.
const FULL_ELEVATORS: f32 = 2.0;
/// Le rappel des ailes vers l'horizontale, en rad/s² couché sur le flanc.
const WING_LEVEL: f32 = 3.0;
/// Ce qu'un gyroscope ajoute de rappel à l'horizontale et d'amortissement.
pub const GYRO_RIGHTING: f32 = 2.0;
pub const GYRO_DAMPING: f32 = 1.5;
/// Au-delà, un gyroscope de plus ne change rien.
pub const MAX_GYROS: usize = 2;
/// La masse que porte un aérolithe, en blocs de masse 1.
pub const AEROLITH_LIFT: f32 = 6.0;
/// L'écart de hauteur sur lequel un aérolithe passe de rien à toute sa portance.
const AEROLITH_RANGE: f32 = 4.0;
/// Son amortissement vertical, en 1/s.
const AEROLITH_DAMPING: f32 = 3.0;
/// Sous cette vitesse horizontale, il retient aussi la dérive.
const AEROLITH_STILL: f32 = 2.0;

/// La sorte d'une surface.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SurfaceKind {
    Wing,
    Fin,
    Elevator,
}

/// Une surface posée sur la structure, dans son repère.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surface {
    pub kind: SurfaceKind,
    /// Vers le bord d'attaque.
    pub forward: IVec3,
}

impl Surface {
    /// La perpendiculaire à la plaque : le dessus d'une aile, le flanc d'une dérive.
    pub fn normal(self) -> IVec3 {
        match self.kind {
            SurfaceKind::Wing | SurfaceKind::Elevator => IVec3::Y,
            SurfaceKind::Fin => IVec3::new(-self.forward.z, 0, self.forward.x),
        }
    }
}

/// La traînée et la portance d'une surface qui voit passer l'air à `flow` (sa vitesse moins le
/// vent, dans le monde). La seconde part est la portance de profil, qui ne doit pas faire piquer.
pub(crate) fn surface_forces(surface: Surface, attitude: Quat, flow: Vec3) -> (Vec3, Vec3) {
    let normal = attitude * surface.normal().as_vec3();
    let plate = -normal * (PLATE_DRAG * flow.dot(normal) * flow.length());
    let camber = if surface.kind == SurfaceKind::Wing {
        let ahead = flow
            .dot(attitude * surface.forward.as_vec3())
            .clamp(0.0, LIFT_SPEED);
        normal * (WING_LIFT * ahead * ahead)
    } else {
        Vec3::ZERO
    };
    (plate, camber)
}

/// L'accélération angulaire que la manche (`pitch`, 1 pour cabrer) obtient des gouvernes, chacune
/// donnée par son avant dans le monde et la vitesse de l'air le long de lui.
pub(crate) fn elevator_accel(pitch: f32, elevators: &[(Vec3, f32)], up: Vec3) -> Vec3 {
    let mut axis = Vec3::ZERO;
    for &(forward, speed) in elevators {
        axis += forward.cross(up) * ((speed / CONTROL_SPEED).clamp(0.0, 1.0) / FULL_ELEVATORS);
    }
    axis.clamp_length_max(1.0) * (pitch.clamp(-1.0, 1.0) * PITCH_ACCEL)
}

/// L'accélération angulaire des gyroscopes : redresser, et freiner roulis et tangage.
pub(crate) fn gyro_accel(gyros: usize, up: Vec3, spin: Vec3) -> Vec3 {
    let gyros = gyros.min(MAX_GYROS) as f32;
    let tumbling = spin - Vec3::Y * spin.y;
    (up.cross(Vec3::Y) * GYRO_RIGHTING - tumbling * GYRO_DAMPING) * gyros
}

/// Ce qui ramène les ailes à plat autour de l'axe `spine`, en plus du rappel de toute structure.
pub(crate) fn level_accel(spine: Vec3, up: Vec3) -> Vec3 {
    spine * (up.cross(Vec3::Y).dot(spine) * WING_LEVEL)
}

/// La force d'un aérolithe : `error` est ce qui lui manque pour être à sa hauteur, `velocity` sa
/// vitesse.
pub(crate) fn aerolith_force(error: f32, velocity: Vec3) -> Vec3 {
    let share = (0.5 + error / AEROLITH_RANGE).clamp(0.0, 1.0);
    let mut force = Vec3::Y * (AEROLITH_LIFT * (GRAVITY * share - AEROLITH_DAMPING * velocity.y));
    let level = Vec3::new(velocity.x, 0.0, velocity.z);
    if level.length() < AEROLITH_STILL {
        force -= level * (AEROLITH_LIFT * 0.5);
    }
    force
}

#[cfg(test)]
mod tests;
