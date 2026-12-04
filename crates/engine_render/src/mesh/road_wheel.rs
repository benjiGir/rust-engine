use glam::{Vec2, Vec3};

use super::Vertex;

const SEGMENTS: usize = 32;

#[derive(Default)]
struct WheelMesh {
    vertices: Vec<Vertex>,
    indices: Vec<u16>,
}

impl WheelMesh {
    fn quad(&mut self, positions: [Vec3; 4], normals: [Vec3; 4], tread: Option<[Vec2; 4]>) {
        let start = self.vertices.len() as u16;
        for (i, (p, n)) in positions.into_iter().zip(normals).enumerate() {
            let uv = tread.map_or([p.x, 1.0 - p.y, 2.0], |uv| [uv[i].x, uv[i].y, 1.0]);
            self.vertices.push(Vertex {
                position: p.to_array(),
                normal: n.to_array(),
                uv_surface: uv,
            });
        }
        if positions[0] != positions[1] {
            self.indices.extend([start, start + 1, start + 2]);
        }
        if positions[2] != positions[3] {
            self.indices.extend([start, start + 2, start + 3]);
        }
    }

    /// Le profil (rayon, profondeur) va de l'arrière à l'avant par l'extérieur, puis revient
    /// par l'intérieur. Les UV de la bande de roulement font le tour de la roue.
    fn turned(&mut self, profile: &[(f32, f32)], crown: Option<usize>) {
        for (band, pair) in profile.windows(2).enumerate() {
            let [(r0, z0), (r1, z1)] = [pair[0], pair[1]];
            let n = Vec2::new(z1 - z0, r0 - r1).normalize();
            for i in 0..SEGMENTS {
                let t = i as f32 / SEGMENTS as f32;
                let next = (i + 1) as f32 / SEGMENTS as f32;
                let direction = |t: f32| Vec2::from_angle(t * std::f32::consts::TAU);
                let a = direction(t);
                let b = direction(next);
                let p = |d: Vec2, r: f32, z: f32| (Vec2::splat(0.5) + d * r).extend(z);
                let na = (n.x * a).extend(n.y);
                let nb = (n.x * b).extend(n.y);
                let tread = (crown == Some(band)).then(|| {
                    [
                        Vec2::new(0., t),
                        Vec2::new(0., next),
                        Vec2::new(1., next),
                        Vec2::new(1., t),
                    ]
                });
                self.quad(
                    [p(a, r0, z0), p(b, r0, z0), p(b, r1, z1), p(a, r1, z1)],
                    [na, nb, nb, na],
                    tread,
                );
            }
        }
    }

    fn spoke(&mut self, direction: Vec2) {
        let across = direction.perp();
        let at = |r, width| Vec2::splat(0.5) + direction * r + across * width;
        let section = [
            at(0.108, -0.053),
            at(0.335, -0.033),
            at(0.335, 0.033),
            at(0.108, 0.053),
        ];
        let front = section.map(|p| p.extend(0.64));
        let back = section.map(|p| p.extend(0.36));
        self.quad(front, [Vec3::Z; 4], None);
        self.quad([back[3], back[2], back[1], back[0]], [Vec3::NEG_Z; 4], None);
        for i in 0..4 {
            let j = (i + 1) % 4;
            let n = (section[j] - section[i]).perp().normalize().extend(0.);
            self.quad([front[i], back[i], back[j], front[j]], [-n; 4], None);
        }
    }
}

/// Bandage plein, jante, six rayons moulés et moyeu étagé sur l'axe Z local.
pub(crate) fn road_wheel() -> (Vec<Vertex>, Vec<u16>) {
    let mut mesh = WheelMesh::default();
    mesh.turned(
        &[
            (0.382, 0.08),
            (0.448, 0.105),
            (0.485, 0.17),
            (0.50, 0.27),
            (0.50, 0.73),
            (0.485, 0.83),
            (0.448, 0.895),
            (0.382, 0.92),
            (0.382, 0.08),
        ],
        Some(3),
    );
    mesh.turned(
        &[
            (0.313, 0.155),
            (0.374, 0.155),
            (0.386, 0.20),
            (0.386, 0.80),
            (0.374, 0.845),
            (0.313, 0.845),
            (0.304, 0.76),
            (0.304, 0.24),
            (0.313, 0.155),
        ],
        None,
    );
    mesh.turned(
        &[
            (0., 0.),
            (0.076, 0.),
            (0.092, 0.055),
            (0.092, 0.25),
            (0.134, 0.30),
            (0.146, 0.35),
            (0.146, 0.65),
            (0.134, 0.70),
            (0.092, 0.75),
            (0.092, 0.945),
            (0.076, 1.),
            (0., 1.),
        ],
        None,
    );
    for spoke in 0..6 {
        let angle = std::f32::consts::TAU * spoke as f32 / 6. + 0.16;
        mesh.spoke(Vec2::from_angle(angle));
    }
    (mesh.vertices, mesh.indices)
}
