//! Les flammes d'un bloc en feu : des panneaux sans texture, dessinés et animés par le shader.

use glam::{IVec3, Vec3};

use super::{ChunkMesh, FLAG_TORCH_FLAME, Neighbourhood};

/// La marque dans l'alpha de la couleur : le shader distingue ainsi le brasier de la torche.
const BLAZE: f32 = 0.5;
/// Les flammes dépassent un peu la case : un feu voisin se mêle au suivant.
const HEIGHT: f32 = 1.4;

/// Un feu : deux panneaux en croix s'il est posé sur quelque chose, et une nappe contre chaque
/// face voisine qui brûle (la flamme lèche le mur, même sans rien dessous).
pub(super) fn block_fire(hood: &Neighbourhood, mesh: &mut ChunkMesh, p: IVec3, base: Vec3) {
    let def_at = |offset: IVec3| hood.registry.def(hood.cell(p + offset).0);
    let cell = base.as_ivec3();
    // Chaque feu danse à son propre rythme.
    let phase = (cell.x.wrapping_mul(31) ^ cell.y.wrapping_mul(43) ^ cell.z.wrapping_mul(73))
        .rem_euclid(256) as f32
        / 255.0;
    let walls: Vec<IVec3> = [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
        .into_iter()
        .filter(|&side| def_at(side).flammable && def_at(side).solid)
        .collect();
    for (index, side) in walls.iter().enumerate() {
        let out = side.as_vec3();
        // La nappe se tient juste devant la face, pour ne pas se confondre avec elle.
        let middle = base + Vec3::new(0.5, 0.0, 0.5) + out * 0.47;
        let along = Vec3::new(out.z, 0.0, out.x) * 0.55;
        let shifted = (phase + 0.23 * (index + 1) as f32).fract();
        panel(mesh, middle, along, (-out).to_array(), shifted);
    }
    if walls.is_empty() || def_at(IVec3::NEG_Y).solid {
        let middle = base + Vec3::new(0.5, 0.0, 0.5);
        let n = std::f32::consts::FRAC_1_SQRT_2;
        panel(
            mesh,
            middle,
            Vec3::new(0.55, 0.0, 0.55),
            [-n, 0.0, n],
            phase,
        );
        let other = (phase + 0.5).fract();
        panel(
            mesh,
            middle,
            Vec3::new(0.55, 0.0, -0.55),
            [n, 0.0, n],
            other,
        );
    }
}

/// Un panneau vertical vu des deux côtés. La couleur porte les coordonnées du dessin (u, v), la
/// phase de l'animation et la marque du brasier.
fn panel(mesh: &mut ChunkMesh, foot: Vec3, half: Vec3, normal: [f32; 3], phase: f32) {
    let up = Vec3::Y * HEIGHT;
    let start = mesh.vertices.len() as u32;
    for (offset, u, v) in [
        (-half, 0.0, 1.0),
        (half, 1.0, 1.0),
        (half + up, 1.0, 0.0),
        (-half + up, 0.0, 0.0),
    ] {
        mesh.push_vertex(
            foot + offset,
            normal,
            [u, v, phase, BLAZE],
            [1.0; 3],
            FLAG_TORCH_FLAME,
        );
    }
    mesh.indices
        .extend([0, 1, 2, 0, 2, 3, 0, 2, 1, 0, 3, 2].map(|i| start + i));
}
