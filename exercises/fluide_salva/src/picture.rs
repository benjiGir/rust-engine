//! Un petit rendu au processeur, pour voir le résultat sans toucher au jeu : la surface est
//! reconstruite à l'écran (sphères, profondeur lissée, normales), comme il faudrait le faire sur
//! la carte graphique.

use std::io::Write;

use crate::scene::{CUBE, HALF, Scene, WALL};

const WIDTH: usize = 960;
const HEIGHT: usize = 540;
const EYE: [f32; 3] = [1.7, 2.7, 3.9];
const TARGET: [f32; 3] = [-0.1, 0.45, 0.0];
const SKY: [f32; 3] = [0.62, 0.74, 0.86];

type V = [f32; 3];

fn add(a: V, b: V) -> V {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn sub(a: V, b: V) -> V {
    [a[0] - b[0], a[1] - b[1], a[2] - b[2]]
}
fn scale(a: V, s: f32) -> V {
    [a[0] * s, a[1] * s, a[2] * s]
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn cross(a: V, b: V) -> V {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}
fn unit(a: V) -> V {
    scale(a, 1.0 / dot(a, a).sqrt().max(1e-9))
}

struct Camera {
    forward: V,
    right: V,
    up: V,
    /// La distance focale, en pixels.
    focal: f32,
}

impl Camera {
    fn new() -> Self {
        let forward = unit(sub(TARGET, EYE));
        let right = unit(cross(forward, [0.0, 1.0, 0.0]));
        Self {
            forward,
            right,
            up: cross(right, forward),
            focal: HEIGHT as f32 / 2.0 / (18.0_f32.to_radians()).tan(),
        }
    }

    fn ray(&self, x: f32, y: f32) -> V {
        unit(add(
            scale(self.forward, self.focal),
            add(
                scale(self.right, x - WIDTH as f32 / 2.0),
                scale(self.up, HEIGHT as f32 / 2.0 - y),
            ),
        ))
    }

    /// Le pixel où tombe un point, et sa profondeur le long de l'axe de vue.
    fn project(&self, p: V) -> (f32, f32, f32) {
        let d = sub(p, EYE);
        let z = dot(d, self.forward);
        (
            WIDTH as f32 / 2.0 + dot(d, self.right) / z * self.focal,
            HEIGHT as f32 / 2.0 - dot(d, self.up) / z * self.focal,
            z,
        )
    }
}

/// Le décor opaque vu par un rayon : (couleur, distance).
fn backdrop(ray: V, cube: &(V, [V; 3])) -> (V, f32) {
    let mut best = (SKY, f32::MAX);
    // Le fond et les deux parois du côté opposé à l'œil : (axe, position).
    for (axis, at) in [(1, 0.0), (0, -HALF), (2, -HALF)] {
        let t = (at - EYE[axis]) / ray[axis];
        let p = add(EYE, scale(ray, t));
        let inside = (0..3).all(|k| {
            k == axis
                || if k == 1 {
                    (0.0..=WALL).contains(&p[1])
                } else {
                    p[k].abs() <= HALF
                }
        });
        if t > 0.0 && t < best.1 && inside {
            let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
            let tile = ((p[u] * 3.0).floor() + (p[v] * 3.0).floor()) as i32;
            let grey = if tile.rem_euclid(2) == 0 { 0.62 } else { 0.5 };
            let shade = [1.0, 1.0, 0.82][if axis == 1 { 0 } else { axis.max(1) }]
                * if axis == 0 { 0.7 } else { 1.0 };
            best = (scale([grey, grey * 0.96, grey * 0.88], shade), t);
        }
    }
    // Le cube : intersection avec ses trois paires de faces.
    let (center, axes) = cube;
    let (mut near, mut far, mut normal) = (0.0_f32, f32::MAX, [0.0, 1.0, 0.0]);
    for axis in axes {
        let o = dot(sub(EYE, *center), *axis);
        let d = dot(ray, *axis);
        let (mut a, mut b) = ((-CUBE - o) / d, (CUBE - o) / d);
        let mut face = scale(*axis, -1.0);
        if a > b {
            std::mem::swap(&mut a, &mut b);
            face = *axis;
        }
        if a > near {
            near = a;
            normal = face;
        }
        far = far.min(b);
    }
    if near < far && near < best.1 {
        let light = 0.45 + 0.55 * dot(normal, unit([0.3, 1.0, 0.5])).max(0.0);
        best = (scale([0.66, 0.45, 0.22], light), near);
    }
    best
}

/// Lisse la profondeur de la surface sans mêler le premier plan et le fond.
fn smooth(depth: &mut [f32], radius: f32) {
    let reach = 6_isize;
    for _ in 0..3 {
        for (dx, dy) in [(1_isize, 0_isize), (0, 1)] {
            let before = depth.to_vec();
            for y in 0..HEIGHT as isize {
                for x in 0..WIDTH as isize {
                    let here = before[(y as usize) * WIDTH + x as usize];
                    if here == f32::MAX {
                        continue;
                    }
                    let (mut sum, mut weight) = (0.0, 0.0);
                    for k in -reach..=reach {
                        let (u, v) = (x + dx * k, y + dy * k);
                        if u < 0 || v < 0 || u >= WIDTH as isize || v >= HEIGHT as isize {
                            continue;
                        }
                        let other = before[(v as usize) * WIDTH + u as usize];
                        if other == f32::MAX {
                            continue;
                        }
                        let apart = (other - here) / (radius * 3.0);
                        let w = (-(k * k) as f32 / 18.0 - apart * apart).exp();
                        sum += other * w;
                        weight += w;
                    }
                    depth[(y as usize) * WIDTH + x as usize] = sum / weight;
                }
            }
        }
    }
}

pub fn save(scene: &Scene, path: &str) {
    let camera = Camera::new();
    let cube = scene.cube();
    let mut depth = vec![f32::MAX; WIDTH * HEIGHT];
    let mut thickness = vec![0.0_f32; WIDTH * HEIGHT];
    // Des sphères un peu plus grosses que les particules, pour que la surface se referme.
    let radius = scene.radius * 1.7;
    for p in scene.particles() {
        let (cx, cy, z) = camera.project(p);
        if z <= radius {
            continue;
        }
        let reach = radius / z * camera.focal * 1.2;
        let x_range =
            (cx - reach).max(0.0) as usize..(cx + reach).clamp(0.0, WIDTH as f32) as usize;
        for y in (cy - reach).max(0.0) as usize..(cy + reach).clamp(0.0, HEIGHT as f32) as usize {
            for x in x_range.clone() {
                let ray = camera.ray(x as f32 + 0.5, y as f32 + 0.5);
                let to = sub(p, EYE);
                let along = dot(to, ray);
                let inside = radius * radius - (dot(to, to) - along * along);
                if inside > 0.0 {
                    let i = y * WIDTH + x;
                    depth[i] = depth[i].min(along - inside.sqrt());
                    thickness[i] += inside.sqrt() * 0.45;
                }
            }
        }
    }
    smooth(&mut depth, radius);

    let behind: Vec<(V, f32)> = (0..WIDTH * HEIGHT)
        .map(|i| {
            let ray = camera.ray((i % WIDTH) as f32 + 0.5, (i / WIDTH) as f32 + 0.5);
            backdrop(ray, &cube)
        })
        .collect();
    let point = |x: usize, y: usize| {
        let d = depth[y * WIDTH + x];
        (d != f32::MAX).then(|| add(EYE, scale(camera.ray(x as f32 + 0.5, y as f32 + 0.5), d)))
    };
    let sun = unit([0.3, 1.0, 0.5]);
    let mut pixels = Vec::with_capacity(WIDTH * HEIGHT * 3);
    for y in 0..HEIGHT {
        for x in 0..WIDTH {
            let i = y * WIDTH + x;
            let (mut color, far) = behind[i];
            if let Some(here) = point(x, y).filter(|_| depth[i] < far) {
                // La normale : d'après les voisins les plus proches en profondeur.
                let tangent = |a: Option<V>, b: Option<V>| {
                    let ahead = a.map(|a| sub(a, here));
                    let back = b.map(|b| sub(here, b));
                    match (ahead, back) {
                        (Some(a), Some(b)) => Some(if dot(a, a) < dot(b, b) { a } else { b }),
                        (a, b) => a.or(b),
                    }
                };
                let right = tangent(
                    point((x + 1).min(WIDTH - 1), y),
                    point(x.saturating_sub(1), y),
                );
                let down = tangent(
                    point(x, (y + 1).min(HEIGHT - 1)),
                    point(x, y.saturating_sub(1)),
                );
                let normal = match (right, down) {
                    (Some(r), Some(d)) => unit(cross(d, r)),
                    _ => [0.0, 1.0, 0.0],
                };
                let view = unit(sub(EYE, here));
                let thick = thickness[i].min(1.5);
                // Le fond vu à travers l'eau est décalé selon la pente.
                let shift = 60.0 * thick.min(0.5);
                let u = (x as f32 + dot(normal, camera.right) * shift)
                    .clamp(0.0, WIDTH as f32 - 1.0) as usize;
                let v = (y as f32 - dot(normal, camera.up) * shift).clamp(0.0, HEIGHT as f32 - 1.0)
                    as usize;
                let through = behind[v * WIDTH + u].0;
                let absorbed = [
                    (-thick * 2.6).exp(),
                    (-thick * 1.0).exp(),
                    (-thick * 0.65).exp(),
                ];
                let body = [0.05, 0.22, 0.30];
                let facing = dot(normal, view).max(0.0);
                let mirror = 0.03 + 0.97 * (1.0 - facing).powi(5);
                let bounce = sub(scale(normal, 2.0 * dot(normal, view)), view);
                let glint = dot(bounce, sun).max(0.0).powi(90) * 0.9;
                color = std::array::from_fn(|k| {
                    let seen = through[k] * absorbed[k] + body[k] * (1.0 - absorbed[k]);
                    seen * (1.0 - mirror) + SKY[k] * mirror + glint
                });
            }
            pixels.extend(color.map(|c| (c.clamp(0.0, 1.0) * 255.0) as u8));
        }
    }
    let mut file = std::fs::File::create(path).expect("image");
    write!(file, "P6\n{WIDTH} {HEIGHT}\n255\n").expect("image");
    file.write_all(&pixels).expect("image");
}
