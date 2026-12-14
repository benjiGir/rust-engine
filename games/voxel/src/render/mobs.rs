//! Les boîtes d'une créature à dessiner, posées et animées (les données du modèle sont dans
//! `mobs/model.rs`, côté simulation).

use engine_render::CubeInstance;
use glam::Vec3;

use voxel_sim::mobs::model::{Bone, MobPart};

/// Les extrémités de la pièce principale définissent épaule et coude (ou hanche et genou).
/// Les ornements tournent autour des mêmes points, même décalés vers l'avant.
#[derive(Clone, Copy)]
pub struct Limb {
    root: Vec3,
    joint: Vec3,
    angle: f32,
    bend: f32,
}

impl Limb {
    pub fn point(self, mut pos: Vec3, distal: bool) -> Vec3 {
        if distal {
            pos = self.joint + glam::Quat::from_rotation_z(self.bend) * (pos - self.joint);
        }
        self.root + glam::Quat::from_rotation_z(self.angle) * (pos - self.root)
    }

    pub fn angle(self, distal: bool) -> f32 {
        self.angle + if distal { self.bend } else { 0.0 }
    }
}

pub fn limb(
    parts: &[MobPart],
    arm: bool,
    right: bool,
    phase: f32,
    stride: f32,
    raise: f32,
) -> Option<Limb> {
    let bone = if arm { Bone::UpperArm } else { Bone::Thigh };
    let p = parts
        .iter()
        .filter(|p| p.bone == bone && (p.offset.2 > 0.0) == right)
        .max_by(|a, b| a.size.1.total_cmp(&b.size.1))?;
    let center = Vec3::from(p.offset);
    let half = Vec3::Y * (0.5 * p.size.1);
    let swing = phase.sin() * stride * if right == arm { 1.0 } else { -1.0 };
    let (angle, bend) = if arm {
        (
            0.54 * swing + if right { raise } else { 0.0 },
            0.12 + 0.26 * swing.max(0.0),
        )
    } else {
        (0.62 * swing, -0.48 * (-swing).max(0.0))
    };
    Some(Limb {
        root: center + half,
        joint: center - half,
        angle,
        bend,
    })
}

/// Modèle local, +X vers l'avant. Les textures restent attachées aux boîtes animées.
pub fn instances<'a>(
    parts: &'a [MobPart],
    layers: &'a [MobPart],
    phase: f32,
    stride: f32,
    look: f32,
    raise: f32,
) -> impl Iterator<Item = CubeInstance> + 'a {
    let mut limbs = [None; 4];
    for p in parts {
        if matches!(p.bone, Bone::UpperArm | Bone::Thigh) {
            let arm = p.bone == Bone::UpperArm;
            let right = p.offset.2 > 0.0;
            let slot = &mut limbs[2 * arm as usize + right as usize];
            if slot.is_none() {
                *slot = limb(parts, arm, right, phase, stride, raise);
            }
        }
    }
    let volume = |p: &MobPart| p.size.0 * p.size.1 * p.size.2;
    let neck = parts
        .iter()
        .filter(|p| p.bone == Bone::Head)
        .max_by(|a, b| volume(a).total_cmp(&volume(b)))
        .map(|p| {
            (
                p.offset.0
                    - if p.offset.0 > 0.3 {
                        p.size.0 * 0.4
                    } else {
                        0.0
                    },
                p.offset.2,
            )
        });
    let tail = parts
        .iter()
        .filter(|p| p.bone == Bone::Tail)
        .max_by(|a, b| volume(a).total_cmp(&volume(b)))
        .map(|p| (p.offset.0 + p.size.0 * 0.4, p.offset.2));
    parts.iter().chain(layers).map(move |part| {
        let (mut x, mut y, mut z) = part.offset;
        let mut yaw = 0.0;
        let mut swing = [part.pitch, 0.0];
        match part.bone {
            Bone::Fixed => {}
            Bone::Head => {
                if let Some((nx, nz)) = neck {
                    let (rx, rz) = (x - nx, z - nz);
                    x = nx + rx * look.cos() - rz * look.sin();
                    z = nz + rx * look.sin() + rz * look.cos();
                    yaw = look;
                }
            }
            Bone::Tail => {
                if let Some((nx, nz)) = tail {
                    let angle = (0.18 + stride * 0.45) * (phase * 1.7).sin();
                    let (rx, rz) = (x - nx, z - nz);
                    x = nx + rx * angle.cos() - rz * angle.sin();
                    z = nz + rx * angle.sin() + rz * angle.cos();
                    yaw = angle;
                }
            }
            Bone::UpperArm | Bone::Forearm | Bone::Thigh | Bone::Shin => {
                let arm = matches!(part.bone, Bone::UpperArm | Bone::Forearm);
                let distal = matches!(part.bone, Bone::Forearm | Bone::Shin);
                if let Some(chain) = limbs[2 * arm as usize + (z > 0.0) as usize] {
                    (x, y, z) = chain.point(Vec3::from(part.offset), distal).into();
                    swing[0] += chain.angle(distal);
                }
            }
            Bone::Leg | Bone::Arm => {
                let left = part.offset.2 > 0.0;
                let opposite = if part.bone == Bone::Leg {
                    (part.offset.0 > 0.01) ^ left
                } else {
                    !left
                };
                let offset = if opposite { std::f32::consts::PI } else { 0.0 };
                let hip = parts
                    .iter()
                    .filter(|q| {
                        q.bone == part.bone
                            && (q.offset.0 - part.offset.0).abs() < 0.02
                            && (q.offset.2 - part.offset.2).abs() < 0.02
                    })
                    .map(|q| q.offset.1 + q.size.1 * 0.5)
                    .fold(f32::MIN, f32::max);
                let angle = 0.65 * stride * (phase + offset).sin();
                if part.pitch == 0.0 {
                    swing = [angle, hip - y];
                } else {
                    // Le membre pivote d'abord au repos sur sa boîte, puis à la hanche.
                    let (sin, cos) = angle.sin_cos();
                    x -= (y - hip) * sin;
                    y = hip + (y - hip) * cos;
                    swing = [angle + part.pitch, 0.0];
                }
            }
        }
        let tint = if part.texture_layer == 0 {
            Vec3::new(part.color.0, part.color.1, part.color.2)
        } else {
            Vec3::ONE
        };
        let mut cube = CubeInstance::new(
            Vec3::new(x, y, z),
            Vec3::new(part.size.0, part.size.1, part.size.2),
            tint,
        )
        .with_yaw(yaw);
        cube.textures = [part.texture_layer; 3];
        cube.cutout = u32::from(part.cutout);
        cube.swing = swing;
        cube
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use engine_voxel::BlockRegistry;
    use voxel_sim::mobs::model::{MobPart, bind_textures};

    #[test]
    fn raised_arm_keeps_the_elbow_connected_and_the_cuff_on_the_wrist() {
        let parts: Vec<MobPart> =
            ron::from_str(include_str!("../../../../assets/core/explorer.ron")).unwrap();
        for phase in [0.0, 1.57, 4.71] {
            let arm = limb(&parts, true, true, phase, 1.0, 1.35).unwrap();
            assert!(
                arm.point(arm.joint, true)
                    .distance(arm.point(arm.joint, false))
                    < 1e-5
            );
            let rest = instances(&parts, &[], phase, 1.0, 0.0, 0.0);
            let raised = instances(&parts, &[], phase, 1.0, 0.0, 1.35);
            let mut moved = 0;
            for ((p, a), b) in parts.iter().zip(rest).zip(raised) {
                if p.offset.2 > 0.0 && matches!(p.bone, Bone::UpperArm | Bone::Forearm) {
                    assert!((b.swing[0] - a.swing[0] - 1.35).abs() < 1e-5);
                    assert!(
                        Vec3::from_array(b.center)
                            .distance(arm.point(p.offset.into(), p.bone == Bone::Forearm))
                            < 1e-5
                    );
                    moved += 1;
                } else {
                    assert_eq!(a.center, b.center);
                }
            }
            assert!(moved >= 5);
        }
    }

    #[test]
    fn sloped_hoof_keeps_its_hip_pivot_and_mark_accepts_transparency() {
        let parts: Vec<MobPart> = ron::from_str(
            r#"[
                (offset: (0.4, 0.46, 0.2), size: (0.2, 0.8, 0.2), color: (1.0, 1.0, 1.0), bone: Leg),
                (offset: (0.4, 0.05, 0.2), size: (0.2, 0.1, 0.2), color: (1.0, 1.0, 1.0), bone: Leg, pitch: 0.12),
                (offset: (0.7, 1.3, 0.0), size: (0.3, 0.01, 0.15), color: (1.0, 1.0, 1.0), bone: Head, pitch: -0.53, cutout: true),
            ]"#,
        )
        .unwrap();
        let posed: Vec<_> = instances(&parts, &[], 1.0, 0.8, 0.2, 0.0).collect();
        let angle = posed[0].swing[0];
        let hip = Vec3::new(0.4, 0.86, 0.2);
        let hoof = hip + glam::Quat::from_rotation_z(angle) * Vec3::new(0.0, -0.81, 0.0);
        assert!(hoof.distance(Vec3::from_array(posed[1].center)) < 1e-5);
        assert_eq!(posed[1].swing, [angle + 0.12, 0.0]);
        assert_eq!(posed[2].swing, [-0.53, 0.0]);
        assert_eq!(posed[2].cutout, 1);
    }

    #[test]
    fn tail_and_caudal_fin_keep_a_common_pivot_during_the_swim() {
        let parts: Vec<MobPart> = ron::from_str(
            r#"[
          (offset: (-0.25,0.22,0.0),size: (0.22,0.15,0.1),color: (0.3,0.4,0.2),bone: Tail),
          (offset: (-0.40,0.22,0.0),size: (0.13,0.28,0.045),color: (0.4,0.3,0.1),bone: Tail)
        ]"#,
        )
        .unwrap();
        let a: Vec<_> = instances(&parts, &[], 0.0, 0.8, 0.0, 0.0).collect();
        let b: Vec<_> = instances(&parts, &[], 1.0, 0.8, 0.0, 0.0).collect();
        assert_eq!(b[0].yaw, b[1].yaw);
        assert!(b[0].yaw.abs() > 0.1);
        assert!(
            (Vec3::from_array(a[0].center).distance(Vec3::from_array(a[1].center))
                - Vec3::from_array(b[0].center).distance(Vec3::from_array(b[1].center)))
            .abs()
                < 1e-5
        );
    }
    #[test]
    fn textured_hoof_and_leg_share_their_hip_and_head_details_share_the_neck() {
        let mut parts: Vec<MobPart> = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME).from_str(r#"[
            (offset: (0.3, 0.3, 0.2), size: (0.2, 0.6, 0.2), color: (0.4, 0.2, 0.1), bone: Leg, texture: "coat"),
            (offset: (0.3, 0.05, 0.2), size: (0.2, 0.1, 0.2), color: (0.1, 0.1, 0.1), bone: Leg),
            (offset: (0.7, 1.0, 0.0), size: (0.5, 0.4, 0.5), color: (0.4, 0.2, 0.1), bone: Head),
            (offset: (1.0, 1.0, 0.15), size: (0.05, 0.04, 0.04), color: (0.1, 0.1, 0.1), bone: Head)
        ]"#).unwrap();
        let mut blocks = BlockRegistry::empty();
        bind_textures(&mut parts, "test", &mut blocks);
        let posed: Vec<_> = instances(&parts, &[], 1.0, 1.0, 0.6, 0.0).collect();
        assert_eq!(posed[0].textures, [1; 3]);
        assert_eq!(posed[0].color, [1.0; 3]);
        assert_eq!(posed[1].textures, [0; 3]);
        assert_eq!(posed[0].swing[0], posed[1].swing[0]);
        assert!(
            (posed[0].center[1] + posed[0].swing[1] - posed[1].center[1] - posed[1].swing[1]).abs()
                < 1e-5
        );
        assert_eq!(posed[2].yaw, posed[3].yaw);
        let distance = |a: [f32; 3], b: [f32; 3]| Vec3::from_array(a).distance(Vec3::from_array(b));
        assert!(
            (distance(posed[2].center, posed[3].center) - Vec3::new(0.3, 0.0, 0.15).length()).abs()
                < 1e-5
        );
    }
}
