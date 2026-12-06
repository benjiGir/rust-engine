use engine_render::CubeInstance;
use engine_voxel::{BlockBox, BlockDef};
use glam::{Quat, Vec3};

pub(super) fn pump(
    def: &BlockDef,
    origin: Vec3,
    shaft: f32,
    light: [f32; 2],
    out: &mut Vec<CubeInstance>,
) {
    let Some(parts) = def.boxes.get(7..12) else {
        return;
    };
    let pivot = Vec3::new(7.75, 12.45, 8.0) / 16.0;
    let rocking = Quat::from_rotation_z(0.223 * shaft.sin());
    let point = |p: Vec3| pivot + rocking * (p - pivot);
    let piece = |bounds: BlockBox, centre: Vec3, size: Vec3, orientation| {
        CubeInstance::new(origin + centre, size, Vec3::ONE)
            .with_orientation(orientation)
            .with_surface(
                def.face_textures,
                bounds.min,
                bounds.max,
                def.cutout,
                def.alpha,
            )
            .with_ends(def.face_texture(2, false), def.face_texture(2, true))
            .with_light(light[0], light[1])
    };
    for &b in &parts[..3] {
        out.push(piece(
            b,
            point(b.min.midpoint(b.max)),
            b.max - b.min,
            rocking,
        ));
    }

    let rod = parts[3];
    let rod_centre = rod.min.midpoint(rod.max);
    let head = rod_centre.with_y(rod.max.y);
    // La tige verticale traverse le presse-étoupe même quand la tête monte.
    let height = point(head).y - rod.min.y;
    out.push(piece(
        rod,
        rod_centre.with_y(rod.min.y + height * 0.5),
        (rod.max - rod.min).with_y(height),
        Quat::IDENTITY,
    ));

    let link = parts[4];
    let link_centre = link.min.midpoint(link.max);
    let top = point(link_centre.with_y(link.max.y));
    let axle = Vec3::new(link_centre.x, 0.5, 0.5);
    let crank = axle + Quat::from_rotation_x(shaft) * Vec3::new(0.0, -0.75, 0.0) / 16.0;
    let delta = top - crank;
    let span = link.max - link.min;
    out.push(piece(
        link,
        top.midpoint(crank),
        span.with_y(delta.length()),
        Quat::from_rotation_arc(Vec3::Y, delta.normalize()),
    ));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn both_couplings_spin_and_the_pump_rod_moves_with_the_beam() {
        let registry = crate::test_registry();
        let def = registry.def(registry.id("hydrocarbures:pumpjack").unwrap());
        let spin = engine_voxel::spin_shape(def, 0).unwrap();
        assert_eq!(spin.vertices.len(), 48);
        assert!(spin.vertices.iter().any(|v| v.position.x == -0.5));
        assert!(spin.vertices.iter().any(|v| v.position.x == 0.5));

        let mut raised = Vec::new();
        let mut lowered = Vec::new();
        let side = std::f32::consts::FRAC_PI_2;
        pump(def, Vec3::ZERO, -side, [1.0, 0.0], &mut raised);
        pump(def, Vec3::ZERO, side, [1.0, 0.0], &mut lowered);
        assert_eq!((raised.len(), lowered.len()), (5, 5));
        for i in [1, 3] {
            assert!(raised[i].center[1] > lowered[i].center[1] + 0.04);
        }
        for rod in [&raised[3], &lowered[3]] {
            let bottom = rod.center[1] - rod.size[1] * 0.5;
            assert!((bottom - def.boxes[10].min.y).abs() < 0.0001);
        }
    }
}
