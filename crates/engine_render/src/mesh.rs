//! Le maillage d'un cube unité, de (0,0,0) à (1,1,1).
//!
//! Chaque face a ses 4 propres sommets (24 au total) pour porter sa normale :
//! un sommet partagé entre trois faces ne pourrait avoir qu'une seule normale.

mod road_wheel;
pub(crate) use road_wheel::road_wheel;

use bytemuck::{Pod, Zeroable};

/// `#[repr(C)]` garantit la disposition mémoire attendue par le GPU,
/// et `Pod` (« plain old data ») permet de le copier en octets sans `unsafe`.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct Vertex {
    pub position: [f32; 3],
    pub normal: [f32; 3],
    /// Pour les UV explicites, z choisit la bande de roulement (1) ou le flanc (2).
    pub uv_surface: [f32; 3],
}

impl Vertex {
    fn new(position: [f32; 3], normal: [f32; 3]) -> Self {
        Self {
            position,
            normal,
            uv_surface: [0.0; 3],
        }
    }
}

/// Un sommet de maillage coloré et éclairé, pour les chunks, en 24 octets. Le même
/// format que `engine_voxel::MeshVertex` (le shader `chunk_shader.wgsl` le décode) :
/// - position relative au chunk, `(p + 8) × 1024` en `u16` ; w : pivot d'animation ;
/// - normale de -127 à 127 (w : vitesse × 8) ; couleur et lumière de 0 à 255 (w : axe) ;
/// - couche de texture et drapeaux.
#[repr(C)]
#[derive(Debug, Clone, Copy, Pod, Zeroable)]
pub struct ColorVertex {
    pub position: [u16; 4],
    pub normal: [i8; 4],
    pub color: [u8; 4],
    pub light: [u8; 4],
    pub texture: u32,
}

/// Pour chaque face : sa normale et ses 4 coins, dans l'ordre anti-horaire vu de l'extérieur.
const FACES: [([f32; 3], [[f32; 3]; 4]); 6] = [
    // +X
    (
        [1.0, 0.0, 0.0],
        [
            [1.0, 0.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 1.0, 1.0],
            [1.0, 0.0, 1.0],
        ],
    ),
    // -X
    (
        [-1.0, 0.0, 0.0],
        [
            [0.0, 0.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 1.0, 0.0],
            [0.0, 0.0, 0.0],
        ],
    ),
    // +Y (dessus)
    (
        [0.0, 1.0, 0.0],
        [
            [0.0, 1.0, 1.0],
            [1.0, 1.0, 1.0],
            [1.0, 1.0, 0.0],
            [0.0, 1.0, 0.0],
        ],
    ),
    // -Y (dessous)
    (
        [0.0, -1.0, 0.0],
        [
            [0.0, 0.0, 0.0],
            [1.0, 0.0, 0.0],
            [1.0, 0.0, 1.0],
            [0.0, 0.0, 1.0],
        ],
    ),
    // +Z
    (
        [0.0, 0.0, 1.0],
        [
            [1.0, 0.0, 1.0],
            [1.0, 1.0, 1.0],
            [0.0, 1.0, 1.0],
            [0.0, 0.0, 1.0],
        ],
    ),
    // -Z
    (
        [0.0, 0.0, -1.0],
        [
            [0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0],
            [1.0, 1.0, 0.0],
            [1.0, 0.0, 0.0],
        ],
    ),
];

pub fn cube() -> (Vec<Vertex>, Vec<u16>) {
    let mut vertices = Vec::with_capacity(24);
    let mut indices = Vec::with_capacity(36);
    for (normal, corners) in FACES {
        let base = vertices.len() as u16;
        vertices.extend(corners.map(|position| Vertex::new(position, normal)));
        // Deux triangles par face : 0-1-2 et 0-2-3.
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    (vertices, indices)
}

/// Cylindre à 20 pans, inscrit dans le cube unité et orienté sur Z.
pub(crate) fn cylinder() -> (Vec<Vertex>, Vec<u16>) {
    const SIDES: usize = 20;
    let rim: [[f32; 2]; SIDES] = std::array::from_fn(|i| {
        let angle = std::f32::consts::TAU * i as f32 / SIDES as f32;
        let (sin, cos) = angle.sin_cos();
        [0.5 + cos * 0.5, 0.5 + sin * 0.5]
    });
    let mut vertices = Vec::with_capacity(SIDES * 6 + 2);
    let mut indices = Vec::with_capacity(SIDES * 12);
    for (z, normal) in [(0.0, [0.0, 0.0, -1.0]), (1.0, [0.0, 0.0, 1.0])] {
        let center = vertices.len() as u16;
        vertices.push(Vertex::new([0.5, 0.5, z], normal));
        vertices.extend(rim.map(|[x, y]| Vertex::new([x, y, z], normal)));
        for i in 0..SIDES {
            let a = center + 1 + i as u16;
            let b = center + 1 + ((i + 1) % SIDES) as u16;
            indices.extend(if z == 0.0 {
                [center, b, a]
            } else {
                [center, a, b]
            });
        }
    }
    for i in 0..SIDES {
        let [ax, ay] = rim[i];
        let [bx, by] = rim[(i + 1) % SIDES];
        let n = glam::Vec2::new(by - ay, ax - bx).normalize();
        let normal = [n.x, n.y, 0.0];
        let base = vertices.len() as u16;
        vertices.extend(
            [[ax, ay, 0.0], [bx, by, 0.0], [bx, by, 1.0], [ax, ay, 1.0]]
                .map(|position| Vertex::new(position, normal)),
        );
        indices.extend([0, 1, 2, 0, 2, 3].map(|i| base + i));
    }
    (vertices, indices)
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn cube_has_24_vertices_and_12_triangles() {
        let (v, i) = cube();
        assert_eq!(v.len(), 24);
        assert_eq!(i.len(), 36);
    }

    /// Les triangles doivent tourner dans le sens anti-horaire vu de l'extérieur,
    /// sinon le « backface culling » les cache.
    #[test]
    fn triangles_face_outwards() {
        for (v, i) in [cube(), cylinder()] {
            for tri in i.chunks(3) {
                let [a, b, c] =
                    [tri[0], tri[1], tri[2]].map(|k| Vec3::from(v[k as usize].position));
                let geometric = (b - a).cross(c - a).normalize();
                let declared = Vec3::from(v[tri[0] as usize].normal);
                assert!(
                    geometric.dot(declared) > 0.99,
                    "triangle {tri:?} mal orienté"
                );
            }
        }
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::*;
    use glam::Vec3;

    #[test]
    fn wheel_surfaces_face_outward_and_the_tread_wraps_once() {
        let (vertices, indices) = road_wheel();
        let mut tread = Vec::new();
        for triangle in indices.chunks_exact(3) {
            let [a, b, c] =
                [triangle[0], triangle[1], triangle[2]].map(|index| vertices[index as usize]);
            let [p, q, r] = [a, b, c].map(|v| Vec3::from(v.position));
            let outward = (q - p).cross(r - p).normalize();
            assert!(outward.dot(Vec3::from(a.normal)) > 0.99);
            if a.uv_surface[2] == 1. {
                tread.extend([a, b, c].map(|v| v.uv_surface[1]));
                assert!((a.uv_surface[1] - b.uv_surface[1]).abs() <= 1. / 32.);
            }
        }
        assert!(tread.contains(&0.) && tread.contains(&1.));
    }
}
