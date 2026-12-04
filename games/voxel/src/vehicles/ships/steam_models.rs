//! Les tuyaux, la porte du foyer, les viroles et la soupape de la grande chaudière.

use std::f32::consts::FRAC_PI_2;

use engine_render::CubeInstance;
use engine_voxel::BlockDef;
use glam::{Quat, Vec3};

use super::train_cab::{BRASS, CAST, Fitting, OXIDE, STEEL};

type Parts = Vec<CubeInstance>;

const BLUE: Vec3 = Vec3::new(0.083, 0.187, 0.235);

fn skin(part: CubeInstance, def: &BlockDef) -> CubeInstance {
    part.with_surface(def.face_textures, Vec3::ZERO, Vec3::ONE, false, 1.0)
        .with_ends(def.face_texture(2, false), def.face_texture(2, true))
}

pub(super) fn firebox(f: &Fitting, def: &BlockDef, heat: f32, door: f32, out: &mut Parts) {
    let q = Quat::IDENTITY;
    out.push(skin(
        f.piece(
            Vec3::new(8., 1.5, 8.),
            Vec3::new(15.6, 3.0, 15.6),
            Vec3::ONE,
            q,
        ),
        def,
    ));
    out.push(skin(
        f.piece(
            Vec3::new(8., 13.9, 8.),
            Vec3::new(15.5, 3.8, 15.3),
            Vec3::ONE,
            q,
        ),
        def,
    ));
    out.push(skin(
        f.piece(
            Vec3::new(8., 8., 11.6),
            Vec3::new(14., 9.0, 7.3),
            Vec3::ONE,
            q,
        ),
        def,
    ));
    for x in [2.67, 13.33] {
        out.push(skin(
            f.piece(
                Vec3::new(x, 7.8, 5.),
                Vec3::new(3.2, 9.8, 8.0),
                Vec3::ONE,
                q,
            ),
            def,
        ));
        for y in [4.1, 11.4] {
            out.push(
                f.piece(Vec3::new(x, y, 0.91), Vec3::new(0.89, 0.89, 0.48), BRASS, q)
                    .with_cylinder(),
            );
        }
    }
    let glow = Vec3::new(heat * 1.56, heat * 0.33, heat * 0.036);
    out.push(f.piece(
        Vec3::new(8., 7.45, 5.3),
        Vec3::new(8.9, 6.6, 0.24),
        Vec3::new(0.055, 0.034, 0.025),
        q,
    ));
    for (x, y, z, shade) in [
        (5.9, 5.1, 4.7, 1.),
        (8.4, 5.9, 4.9, 0.82),
        (10.1, 5.1, 4.6, 1.15),
        (7.3, 4.8, 4.3, 0.78),
        (9.05, 4.25, 4.0, 0.92),
    ] {
        let c = Vec3::new(0.067, 0.046, 0.029) + glow * shade;
        out.push(
            f.piece(Vec3::new(x, y, z), Vec3::new(2.4, 1.06, 1.1), c, q)
                .with_light(0.05, heat * 0.93),
        );
    }
    let pivot = Vec3::new(3.42, 7.85, 1.42);
    let swing = Quat::from_rotation_y(door * 1.55);
    let at = |x, y, z| pivot + swing * Vec3::new(x, y, z);
    out.push(skin(
        f.piece(
            at(4.5, 0.14, 0.),
            Vec3::new(8.95, 6.3, 0.65),
            Vec3::ONE,
            swing,
        ),
        def,
    ));
    out.push(f.piece(
        at(4.5, -3.50, -0.05),
        Vec3::new(8.85, 0.56, 0.57),
        CAST,
        swing,
    ));
    for x in [1.05, 3.35, 5.65, 7.95] {
        out.push(
            f.piece(
                at(x, -3.06, 0.18),
                Vec3::new(0.64, 0.26, 0.39),
                glow + Vec3::splat(0.045),
                swing,
            )
            .with_light(0.1, heat * 0.92),
        );
    }
    for y in [-2.4, 2.4] {
        out.push(
            f.piece(
                Vec3::new(pivot.x, pivot.y + y, pivot.z),
                Vec3::new(1.05, 1.05, 1.83),
                STEEL,
                Quat::from_rotation_x(FRAC_PI_2),
            )
            .with_cylinder(),
        );
    }
    out.push(f.piece(
        at(7.7, 0.2, -0.81),
        Vec3::new(2.25, 0.61, 0.53),
        BRASS,
        swing,
    ));
}

pub(super) fn drum(f: &Fitting, def: &BlockDef, out: &mut Parts) {
    let axis = Quat::from_rotation_y(FRAC_PI_2);
    out.push(
        skin(
            f.piece(
                Vec3::splat(8.),
                Vec3::new(14.1, 14.1, 15.78),
                Vec3::ONE,
                axis,
            ),
            def,
        )
        .with_ends(def.face_texture(2, false), def.face_texture(2, false))
        .with_cylinder(),
    );
    for x in [1.55, 14.45] {
        out.push(
            f.piece(
                Vec3::new(x, 8., 8.),
                Vec3::new(14.65, 14.65, 0.75),
                CAST,
                axis,
            )
            .with_cylinder(),
        );
        out.push(
            f.piece(
                Vec3::new(x + 0.38, 8., 8.),
                Vec3::new(14.68, 14.68, 0.18),
                BRASS * 0.64,
                axis,
            )
            .with_cylinder(),
        );
        for i in 0..8 {
            let (sin, cos) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            out.push(f.piece(
                Vec3::new(x, 8. + 6.89 * sin, 8. + 6.89 * cos),
                Vec3::splat(0.67),
                STEEL,
                Quat::from_rotation_x(i as f32 * std::f32::consts::FRAC_PI_4),
            ));
        }
    }
}

pub(super) fn valve(f: &Fitting, def: &BlockDef, opened: f32, out: &mut Parts) {
    let vertical = Quat::from_rotation_x(FRAC_PI_2);
    for (y, r, h, material) in [
        (1.2, 4.65, 2.4, CAST),
        (3.1, 3.25, 1.35, BRASS),
        (6.1, 1.62, 5.5, BRASS),
        (8.5, 2.75, 1.38, STEEL),
        (9.8 + opened, 2.22, 1.23, BRASS),
    ] {
        let p = f
            .piece(
                Vec3::new(8., y, 8.),
                Vec3::new(2. * r, 2. * r, h),
                material,
                vertical,
            )
            .with_cylinder();
        out.push(if y < 1.5 { skin(p, def) } else { p });
    }
    for i in 0..5 {
        let y = 4.2 + i as f32 * (0.62 + opened * 0.16);
        out.push(
            f.piece(
                Vec3::new(8., y, 8.),
                Vec3::new(4.25, 4.25, 0.31),
                CAST,
                vertical,
            )
            .with_cylinder(),
        );
    }
    out.push(f.piece(
        Vec3::new(8., 11.0 + opened, 8.),
        Vec3::new(9.2, 0.61, 1.18),
        STEEL,
        Quat::from_rotation_z(opened * 0.27),
    ));
    out.push(
        f.piece(
            Vec3::new(12.6, 11.0 + opened * 1.35, 8.),
            Vec3::splat(1.03),
            BRASS,
            vertical,
        )
        .with_cylinder(),
    );
}

#[derive(Clone, Copy)]
pub(super) struct Spout {
    pub yaw: f32,
    pub length: f32,
    pub height: f32,
}

impl Default for Spout {
    fn default() -> Self {
        Self {
            yaw: 0.0,
            length: 11.0,
            height: 15.2,
        }
    }
}

pub(super) fn column(f: &Fitting, def: &BlockDef, spout: Spout, out: &mut Parts) {
    let q = Quat::IDENTITY;
    let vertical = Quat::from_rotation_x(FRAC_PI_2);
    out.push(skin(
        f.piece(
            Vec3::new(8., 1.30, 8.),
            Vec3::new(11.8, 2.60, 11.8),
            Vec3::ONE,
            q,
        ),
        def,
    ));
    for (y, r, h, material) in [
        (3.2, 3.42, 1.55, CAST),
        (7.7, 2.42, 8.0, BLUE),
        (11.8, 3.25, 1.4, CAST),
        ((12.5 + spout.height) * 0.5, 1.8, spout.height - 10.0, STEEL),
        (spout.height, 2.9, 1.77, BRASS),
    ] {
        out.push(
            f.piece(
                Vec3::new(8., y, 8.),
                Vec3::new(2. * r, 2. * r, h),
                material,
                vertical,
            )
            .with_cylinder(),
        );
    }
    for i in 0..4 {
        let rot = Quat::from_rotation_z(i as f32 * std::f32::consts::FRAC_PI_4);
        out.push(f.piece(
            Vec3::new(8., 8.4, 5.25),
            Vec3::new(5.2, 0.42, 0.43),
            BRASS,
            rot,
        ));
    }
    out.push(
        f.piece(
            Vec3::new(8., 8.4, 5.55),
            Vec3::new(1.75, 1.75, 0.59),
            OXIDE,
            q,
        )
        .with_cylinder(),
    );
    let turn = Quat::from_rotation_y(spout.yaw);
    let top = Vec3::new(8., spout.height, 8.);
    let at = |depth: f32, y: f32| top + turn * Vec3::new(0., y, -depth);
    for (depth, r, length, material) in [
        (spout.length * 0.37, 1.43, spout.length * 0.74, BLUE),
        (spout.length * 0.69, 1.16, spout.length * 0.61, BLUE),
        (spout.length * 0.56, 1.67, 0.75, BRASS),
    ] {
        out.push(
            f.piece(
                at(depth, 0.),
                Vec3::new(2. * r, 2. * r, length),
                material,
                turn,
            )
            .with_cylinder(),
        );
    }
    out.push(
        f.piece(
            at(spout.length, -0.61),
            Vec3::new(2.8, 2.8, 2.7),
            CAST,
            vertical,
        )
        .with_cylinder(),
    );
    out.push(
        f.piece(
            at(spout.length, -2.14),
            Vec3::new(2.42, 2.42, 0.62),
            BRASS,
            vertical,
        )
        .with_cylinder(),
    );
}
