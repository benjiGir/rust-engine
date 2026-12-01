//! Le geste des bras de quai, à partir des transferts acceptés par le serveur.

use engine_render::CubeInstance;
use engine_voxel::BlockDef;
use glam::{IVec3, Vec3};

use super::smooth;

pub(super) const DURATION: f64 = 0.64;
const PICK_UP: f32 = 0.14;
const PUT_DOWN: f32 = 0.47;
const REST: Vec3 = Vec3::new(0.5, 0.48, 0.21);

pub(super) struct DockMotion {
    pub source: Vec3,
    pub target: Vec3,
    pub item: String,
    pub start: f64,
}

pub(super) struct Pose {
    pub grip: Vec3,
    pub holding: bool,
    spread: f32,
}

// Le transfert peut atteindre n'importe quel coffre de la voiture. Pour un coffre
// éloigné, le geste s'arrête sur le côté accessible de la caisse.
fn reachable(cell: IVec3, top: Vec3) -> Vec3 {
    let center = cell.as_vec3() + Vec3::splat(0.5);
    let offset = top + Vec3::Y * 0.16 - center;
    center + offset.clamp_length_max(2.85)
}

pub(super) fn pose(cell: IVec3, motion: Option<&DockMotion>, now: f64) -> Pose {
    let rest = cell.as_vec3() + REST;
    let Some(motion) = motion else {
        return Pose {
            grip: rest,
            holding: false,
            spread: 0.13,
        };
    };
    let age = (now - motion.start) as f32;
    let source = reachable(cell, motion.source);
    let target = reachable(cell, motion.target);
    if age < PICK_UP {
        let t = smooth(age / PICK_UP);
        Pose {
            grip: rest.lerp(source, t) + Vec3::Y * (0.18 * t * (1. - t) * 4.),
            holding: false,
            spread: 0.13 + 0.1 * t,
        }
    } else if age < PUT_DOWN {
        let t = smooth((age - PICK_UP) / (PUT_DOWN - PICK_UP));
        Pose {
            grip: source.lerp(target, t) + Vec3::Y * (0.38 * t * (1. - t) * 4.),
            holding: true,
            spread: 0.16,
        }
    } else {
        let t = smooth((age - PUT_DOWN) / (DURATION as f32 - PUT_DOWN));
        Pose {
            grip: target.lerp(rest, t) + Vec3::Y * (0.16 * t * (1. - t) * 4.),
            holding: false,
            spread: 0.23 - 0.1 * t,
        }
    }
}

pub(super) fn draw(
    def: &BlockDef,
    cell: IVec3,
    pose: &Pose,
    light: [f32; 2],
    out: &mut Vec<CubeInstance>,
) {
    let shoulder = cell.as_vec3() + Vec3::new(0.5, 0.65, 0.6875);
    let wrist = pose.grip + Vec3::Y * 0.19;
    let elbow = shoulder.lerp(wrist, 0.45) + Vec3::Y * 0.27;
    let forward = (wrist - shoulder)
        .with_y(0.0)
        .try_normalize()
        .unwrap_or(Vec3::NEG_Z);
    let side = Vec3::Y.cross(forward);
    let yaw = forward.z.atan2(forward.x);
    let [sky, block] = light;
    let mut beam = |from: Vec3, to: Vec3, width: f32, texture: [u32; 3], tint: Vec3| {
        let d = to - from;
        let size = Vec3::new(d.length() + 0.06, width, width);
        out.push(
            CubeInstance::new((from + to) * 0.5, size, tint)
                .with_yaw(d.z.atan2(d.x))
                .with_swing(d.y.atan2(d.x.hypot(d.z)), 0.0)
                .with_surface(texture, Vec3::ZERO, Vec3::ONE, false, 1.0)
                .with_light(sky, block),
        );
    };
    beam(shoulder, elbow, 0.21, def.face_textures, Vec3::ONE);
    beam(elbow, wrist, 0.14, def.face_textures, Vec3::splat(0.95));
    let steel = Vec3::new(0.24, 0.27, 0.29);
    for joint in [shoulder, elbow, wrist] {
        out.push(
            CubeInstance::new(joint, Vec3::new(0.20, 0.20, 0.25), steel)
                .with_yaw(yaw)
                .with_cylinder()
                .with_light(sky, block),
        );
    }
    out.push(
        CubeInstance::new(wrist, Vec3::new(0.17, 0.10, 2. * pose.spread + 0.06), steel)
            .with_yaw(yaw)
            .with_light(sky, block),
    );
    for sign in [-1., 1.] {
        let at = pose.grip + side * (sign * pose.spread);
        out.push(
            CubeInstance::new(at + Vec3::Y * 0.08, Vec3::new(0.09, 0.22, 0.065), steel)
                .with_yaw(yaw)
                .with_light(sky, block),
        );
        out.push(
            CubeInstance::new(
                at - Vec3::Y * 0.03 - side * (sign * 0.029),
                Vec3::new(0.10, 0.06, 0.11),
                steel,
            )
            .with_yaw(yaw)
            .with_light(sky, block),
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_claw_only_holds_the_item_between_pickup_and_release() {
        let motion = DockMotion {
            source: -Vec3::Z,
            target: Vec3::X * 2.0,
            item: "core:stone".into(),
            start: 0.,
        };
        let sample = |t| pose(IVec3::ZERO, Some(&motion), t);
        assert!(sample(0.).grip.abs_diff_eq(REST, 1e-5));
        assert!(!sample(0.1).holding);
        let picked = sample(0.14 + 1e-5);
        assert!(picked.holding);
        assert!(
            picked
                .grip
                .abs_diff_eq(motion.source + Vec3::Y * 0.16, 1e-4)
        );
        let middle = sample(0.3);
        assert!(middle.holding && middle.grip.y > 0.47);
        let released = sample(0.47 + 1e-5);
        assert!(!released.holding);
        assert!(
            released
                .grip
                .abs_diff_eq(motion.target + Vec3::Y * 0.16, 1e-4)
        );
        assert!(sample(DURATION).grip.abs_diff_eq(REST, 1e-5));
    }
}
