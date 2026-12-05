use engine_render::CubeInstance;
use glam::{Quat, Vec3};
use std::f32::consts::TAU;

pub(super) fn coil(
    out: &mut Vec<CubeInstance>,
    centre: Vec3,
    axis: u8,
    phase: f32,
    charge: f32,
    releasing: bool,
    light: [f32; 2],
) {
    const SEGMENTS: usize = 48;
    const WIRE: f32 = 0.057;
    let turns = 2.85 + charge.clamp(0.0, 1.0) * 0.90;
    let rotation = Quat::from_axis_angle(
        match axis {
            1 => Vec3::X,
            2 => Vec3::Z,
            _ => Vec3::Y,
        },
        phase,
    );
    let point = |t: f32| {
        let (s, c) = (t * turns * TAU).sin_cos();
        let (x, y, z) = (0.236 * c, (t - 0.5) * 0.53, 0.236 * s);
        centre
            + rotation
                * match axis {
                    1 => Vec3::new(y, x, z),
                    2 => Vec3::new(x, z, y),
                    _ => Vec3::new(x, y, z),
                }
    };
    let color = if releasing {
        Vec3::new(0.52, 0.34, 0.17)
    } else {
        Vec3::new(0.37, 0.42, 0.45)
    };
    let mut previous = point(0.0);
    for i in 1..=SEGMENTS {
        let next = point(i as f32 / SEGMENTS as f32);
        let delta = next - previous;
        out.push(
            CubeInstance::new(
                previous.midpoint(next),
                Vec3::new(WIRE, WIRE, delta.length() + WIRE * 0.38),
                color,
            )
            .with_cylinder()
            .with_orientation(Quat::from_rotation_arc(Vec3::Z, delta.normalize()))
            .with_light(light[0], light[1]),
        );
        previous = next;
    }
}
