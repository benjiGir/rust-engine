//! Machines et mobilier peints comme des assemblages réels : briques maçonnées, planches
//! chevillées, fer riveté, verre épais. Chaque élément a une hauteur ; l'éclairage et les
//! ombres de contact sont calculés ensuite à partir de ce relief.
use super::{
    Pixel, SIDE,
    material::{Atlas, Surface},
};
use crate::textures::{periodic_noise, texel_hash};

type Rgb = [f32; 3];

pub(super) fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t.clamp(0.0, 1.0))
}

pub(super) fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

pub(super) fn hash(x: usize, y: usize, seed: u64) -> f32 {
    (texel_hash(x, y, seed) & 0xffff) as f32 / 65536.0
}

pub(super) fn noise(x: f32, y: f32, cells: i32, seed: u64) -> f32 {
    periodic_noise(
        x / SIDE as f32 * cells as f32,
        y / SIDE as f32 * cells as f32,
        cells,
        seed,
    )
}

/// Couleur, hauteur et opacité de chaque pixel.
pub(super) struct Scene {
    pub(super) color: Vec<Rgb>,
    pub(super) height: Vec<f32>,
    pub(super) alpha: Vec<f32>,
}

impl Scene {
    pub(super) fn new(base: impl Fn(usize, usize) -> Rgb) -> Self {
        Self {
            color: (0..SIDE * SIDE).map(|i| base(i % SIDE, i / SIDE)).collect(),
            height: vec![0.0; SIDE * SIDE],
            alpha: vec![1.0; SIDE * SIDE],
        }
    }

    /// Scène vide et transparente, pour les silhouettes (rails, plantes…).
    pub(super) fn blank() -> Self {
        let mut scene = Self::new(|_, _| [0.0; 3]);
        scene.alpha.fill(0.0);
        scene
    }

    /// Pose une forme. `inside` donne la distance (en pixels) à l'intérieur de la forme,
    /// négative dehors. Le bord est biseauté sur `bevel` pixels jusqu'à la hauteur `raise`.
    pub(super) fn shape(
        &mut self,
        inside: impl Fn(f32, f32) -> f32,
        bevel: f32,
        raise: f32,
        paint: impl Fn(usize, usize, f32) -> Rgb,
    ) {
        for y in 0..SIDE {
            for x in 0..SIDE {
                let d = inside(x as f32 + 0.5, y as f32 + 0.5);
                let cover = (d + 0.5).clamp(0.0, 1.0);
                if cover <= 0.0 {
                    continue;
                }
                let i = x + y * SIDE;
                let profile = smooth(d / bevel.max(0.01)) * raise;
                self.color[i] = mix(self.color[i], paint(x, y, d), cover);
                self.height[i] += profile * cover;
                self.alpha[i] += cover * (1.0 - self.alpha[i]);
            }
        }
    }

    pub(super) fn rect(
        &mut self,
        [x0, y0, x1, y1]: [f32; 4],
        bevel: f32,
        raise: f32,
        paint: impl Fn(usize, usize, f32) -> Rgb,
    ) {
        self.shape(
            move |x, y| (x - x0).min(x1 - x).min(y - y0).min(y1 - y),
            bevel,
            raise,
            paint,
        );
    }

    pub(super) fn dome(
        &mut self,
        c: [f32; 2],
        r: f32,
        raise: f32,
        paint: impl Fn(usize, usize, f32) -> Rgb,
    ) {
        self.shape(move |x, y| r - (x - c[0]).hypot(y - c[1]), r, raise, paint);
    }

    /// Éclairage par le haut gauche, ombre de contact dans les creux.
    pub(super) fn render(&self, relief: f32) -> Vec<Pixel> {
        let at = |x: i32, y: i32| {
            self.height
                [x.clamp(0, SIDE as i32 - 1) as usize + y.clamp(0, SIDE as i32 - 1) as usize * SIDE]
        };
        // Flou de la hauteur : ce qui est plus bas que son voisinage est dans l'ombre.
        let blur = |x: i32, y: i32| {
            let mut sum = 0.0;
            for dy in -4..=4 {
                for dx in -4..=4 {
                    sum += at(x + dx, y + dy);
                }
            }
            sum / 81.0
        };
        (0..SIDE * SIDE)
            .map(|i| {
                let (x, y) = ((i % SIDE) as i32, (i / SIDE) as i32);
                let slope = (at(x + 1, y) - at(x - 1, y)) + (at(x, y + 1) - at(x, y - 1));
                let cavity = (blur(x, y) - at(x, y)).max(0.0);
                let light =
                    (1.0 + slope * 0.11 * relief - cavity * 0.055 * relief).clamp(0.35, 1.6);
                let c = self.color[i].map(|v| (v * light).clamp(0.0, 255.0) as u8);
                [c[0], c[1], c[2], (self.alpha[i] * 255.0).round() as u8]
            })
            .collect()
    }
}

pub(super) fn from_pixel(p: Pixel) -> Rgb {
    [f32::from(p[0]), f32::from(p[1]), f32::from(p[2])]
}

/// Fer brossé : le grain du scan et de longues rayures horizontales.
pub(super) fn iron(atlas: &Atlas, x: usize, y: usize, base: Rgb) -> Rgb {
    let streak = 1.0 + (noise(x as f32 * 0.15, y as f32 * 6.0, 64, 3) - 0.5) * 0.12;
    let p = atlas.detail(
        super::material::rgba(base.map(|c| c * streak), 255),
        Surface::Pewter,
        x,
        y,
        0.30,
    );
    from_pixel(p)
}

pub(super) fn copper(atlas: &Atlas, x: usize, y: usize) -> Rgb {
    from_pixel(atlas.detail(
        super::material::rgba([176.0, 104.0, 62.0], 255),
        Surface::Copper,
        x,
        y,
        0.35,
    ))
}

/// Chêne : fibres le long de `along_y`, cernes ondulés, pores sombres.
pub(super) fn oak(atlas: &Atlas, x: usize, y: usize, along_y: bool, base: Rgb, seed: u64) -> Rgb {
    let (a, b) = if along_y { (x, y) } else { (y, x) };
    let sway = noise(a as f32 * 0.4, b as f32 * 0.2, 16, seed);
    let rings = ((a as f32 * 0.42 + sway * 7.0).sin()) * 0.07;
    let fibre = (hash(a / 2, b / 18, seed + 1) - 0.5) * 0.12;
    let pore = if hash(a, b, seed + 2) < 0.035 {
        0.78
    } else {
        1.0
    };
    let wood = base.map(|c| c * (1.0 + rings + fibre) * pore);
    from_pixel(atlas.detail(super::material::rgba(wood, 255), Surface::Timber, x, y, 0.4))
}

pub(super) fn rivets(scene: &mut Scene, atlas: &Atlas, points: &[[f32; 2]], radius: f32) {
    for &p in points {
        scene.dome(p, radius, 3.0, |x, y, d| {
            let c = copper(atlas, x, y);
            mix(c.map(|v| v * 0.7), c.map(|v| v * 1.15), d / radius)
        });
    }
}

pub(super) fn bricks(stone: &[Pixel]) -> Scene {
    let mut scene = Scene::new(|x, y| {
        let (row, offset) = (y / 21, if (y / 21) % 2 == 0 { 0 } else { 21 });
        let col = (x + offset) / 42;
        let tone = 0.82 + 0.3 * hash(col, row, 91);
        let warm = mix([1.0, 1.0, 1.0], [1.08, 1.0, 0.88], hash(col, row, 92));
        let p = from_pixel(stone[x + y * SIDE]);
        [
            p[0] * tone * warm[0],
            p[1] * tone * warm[1],
            p[2] * tone * warm[2],
        ]
    });
    // Joints creusés entre les briques, avec un biseau de chaque côté.
    for y in 0..SIDE {
        for x in 0..SIDE {
            let offset = if (y / 21) % 2 == 0 { 0 } else { 21 };
            let (bx, by) = (((x + offset) % 42) as f32, (y % 21) as f32);
            let d = bx.min(41.0 - bx).min(by).min(20.0 - by);
            let i = x + y * SIDE;
            scene.height[i] = smooth(d / 3.0) * 2.4;
            if d < 1.6 {
                scene.color[i] = scene.color[i].map(|c| c * 0.42);
            }
        }
    }
    scene
}

pub(super) fn planks_scene(atlas: &Atlas, vertical: bool, base: Rgb, seed: u64) -> Scene {
    let mut scene = Scene::new(|x, y| {
        let board = if vertical { x / 26 } else { y / 26 };
        let tone = 0.9 + 0.2 * hash(board, 0, seed);
        oak(
            atlas,
            x,
            y,
            vertical,
            base.map(|c| c * tone),
            seed + board as u64,
        )
    });
    for y in 0..SIDE {
        for x in 0..SIDE {
            let along = if vertical { x } else { y };
            let d = (along % 26).min(25 - along % 26) as f32;
            let i = x + y * SIDE;
            scene.height[i] = smooth(d / 2.5) * 1.8;
            if d < 1.2 {
                scene.color[i] = scene.color[i].map(|c| c * 0.5);
            }
        }
    }
    scene
}

fn furnace_front(atlas: &Atlas, stone: &[Pixel]) -> Vec<Pixel> {
    let mut scene = bricks(stone);
    let mouth = |x: f32, y: f32| {
        let rect = (x - 30.0).min(98.0 - x).min(124.0 - y);
        let arch = 34.0 - (x - 64.0).hypot(y - 56.0);
        if y < 56.0 {
            arch
        } else {
            rect.min(98.0 - x).min(x - 30.0)
        }
    };
    // Anneau de fer riveté autour de la bouche.
    scene.shape(
        |x, y| mouth(x, y) + 7.0,
        3.0,
        5.0,
        |x, y, _| iron(atlas, x, y, [70.0, 74.0, 78.0]),
    );
    // La bouche : creusée, noircie, avec de la suie qui monte.
    scene.shape(mouth, 7.0, -11.0, |x, y, d| {
        let depth = smooth(d / 14.0);
        let soot = noise(x as f32, y as f32, 8, 12);
        let ember = (y as f32 - 108.0).max(0.0) / 16.0 * hash(x / 3, y / 3, 13);
        let base = mix(
            [42.0, 36.0, 34.0],
            [8.0, 7.0, 8.0],
            depth * 0.9 + soot * 0.1,
        );
        mix(base, [200.0, 82.0, 24.0], ember * 0.5)
    });
    // Linteau de fer avec ses rivets.
    scene.rect([14.0, 8.0, 114.0, 24.0], 3.0, 6.0, |x, y, _| {
        iron(atlas, x, y, [76.0, 80.0, 84.0])
    });
    rivets(
        &mut scene,
        atlas,
        &[
            [22.0, 16.0],
            [42.0, 16.0],
            [64.0, 16.0],
            [86.0, 16.0],
            [106.0, 16.0],
        ],
        3.4,
    );
    rivets(
        &mut scene,
        atlas,
        &[[8.0, 8.0], [120.0, 8.0], [8.0, 120.0], [120.0, 120.0]],
        4.0,
    );
    scene.render(1.0)
}

fn workbench_top(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = planks_scene(atlas, true, [168.0, 124.0, 76.0], 40);
    // Cadre de chêne sombre, cloué.
    for bar in [
        [0.0, 0.0, 128.0, 12.0],
        [0.0, 116.0, 128.0, 128.0],
        [0.0, 0.0, 12.0, 128.0],
        [116.0, 0.0, 128.0, 128.0],
    ] {
        scene.rect(bar, 3.0, 4.0, |x, y, _| {
            oak(atlas, x, y, bar[2] - bar[0] < 20.0, [112.0, 78.0, 46.0], 50)
        });
    }
    // Équerres de fer aux angles.
    for (cx, cy) in [(0.0, 0.0), (128.0, 0.0), (0.0, 128.0), (128.0, 128.0)] {
        let (sx, sy) = (
            if cx == 0.0 { 1.0 } else { -1.0 },
            if cy == 0.0 { 1.0 } else { -1.0 },
        );
        let corner = move |x: f32, y: f32| {
            let (u, v) = ((x - cx) * sx, (y - cy) * sy);
            (34.0 - u)
                .min(34.0 - v)
                .min(u.max(v).min(10.0).min(u.min(v) + 20.0))
                .min(10.5 - u.min(v) + 12.0)
        };
        scene.shape(corner, 2.5, 3.5, |x, y, _| {
            iron(atlas, x, y, [66.0, 70.0, 74.0])
        });
        rivets(
            &mut scene,
            atlas,
            &[
                [cx + sx * 6.0, cy + sy * 6.0],
                [cx + sx * 24.0, cy + sy * 6.0],
                [cx + sx * 6.0, cy + sy * 24.0],
            ],
            3.0,
        );
    }
    // Entailles d'outil et taches d'usage.
    for y in 0..SIDE {
        for x in 0..SIDE {
            let i = x + y * SIDE;
            let stain = ((noise(x as f32, y as f32, 5, 77) - 0.62) * 2.5).clamp(0.0, 0.16);
            scene.color[i] = scene.color[i].map(|c| c * (1.0 - stain));
            let cut =
                ((x as f32 * 0.8 + y as f32 * 0.6 + hash(x / 40, y / 40, 5) * 30.0).sin()).abs();
            if (30..100).contains(&x)
                && (30..100).contains(&y)
                && cut < 0.012
                && noise(x as f32, y as f32, 6, 79) > 0.55
            {
                scene.color[i] = scene.color[i].map(|c| c * 0.55);
            }
        }
    }
    scene.render(1.0)
}

fn glass(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| {
        let grain = noise(x as f32, y as f32, 12, 8);
        mix([196.0, 232.0, 224.0], [172.0, 214.0, 208.0], grain * 0.8)
    });
    // Épais bord biseauté, plus vert que la vitre.
    scene.rect([0.0, 0.0, 128.0, 128.0], 9.0, 5.0, |x, y, d| {
        let edge = 1.0 - smooth(d / 9.0);
        let c = mix([196.0, 232.0, 224.0], [112.0, 156.0, 150.0], edge * 0.9);
        mix(
            c,
            from_pixel(atlas.detail(super::material::rgba(c, 255), Surface::Calcite, x, y, 0.2)),
            0.5,
        )
    });
    // Reflets en diagonale, plus francs au centre, et bulles d'air.
    for y in 0..SIDE {
        for x in 0..SIDE {
            let i = x + y * SIDE;
            let diag = (x + y) as f32;
            let streak = |c: f32, w: f32| (1.0 - ((diag - c).abs() / w)).clamp(0.0, 1.0);
            let shine =
                streak(62.0, 5.0) * 0.55 + streak(80.0, 2.0) * 0.35 + streak(150.0, 4.0) * 0.40;
            let inner = smooth(((x.min(127 - x).min(y).min(127 - y)) as f32 - 9.0) / 6.0);
            scene.color[i] = mix(scene.color[i], [252.0, 255.0, 250.0], shine * inner);
            // Vitre claire au centre : seuls le cadre, les reflets et les bulles restent opaques.
            scene.alpha[i] = (1.0 - 0.6 * inner + shine * inner * 0.7).clamp(0.0, 1.0);
            if hash(x, y, 31) > 0.997 && inner > 0.5 {
                scene.color[i] = mix(scene.color[i], [255.0, 255.0, 255.0], 0.8);
                scene.alpha[i] = 0.85;
            }
        }
    }
    rivets(
        &mut scene,
        atlas,
        &[[11.0, 11.0], [117.0, 11.0], [11.0, 117.0], [117.0, 117.0]],
        3.8,
    );
    scene.render(0.8)
}

/// Matière d'un coffre : bois cerclé de fer, ou coffre entièrement métallique.
pub(super) struct Chest {
    pub(super) wood: bool,
    pub(super) body: Rgb,
    pub(super) strap: Rgb,
    pub(super) lock: Rgb,
}

pub(super) fn chest_style(prefix: &str) -> Chest {
    let (wood, body, strap, lock) = match prefix {
        "copper_" => (
            false,
            [176.0, 104.0, 62.0],
            [86.0, 112.0, 98.0],
            [208.0, 176.0, 84.0],
        ),
        "iron_" => (
            false,
            [118.0, 124.0, 128.0],
            [58.0, 62.0, 68.0],
            [190.0, 150.0, 70.0],
        ),
        "gold_" => (
            false,
            [214.0, 170.0, 58.0],
            [120.0, 84.0, 40.0],
            [236.0, 232.0, 220.0],
        ),
        "sapphire_" => (
            false,
            [52.0, 92.0, 176.0],
            [190.0, 196.0, 204.0],
            [236.0, 200.0, 90.0],
        ),
        _ => (
            true,
            [108.0, 70.0, 38.0],
            [64.0, 68.0, 72.0],
            [196.0, 150.0, 62.0],
        ),
    };
    Chest {
        wood,
        body,
        strap,
        lock,
    }
}

fn chest(atlas: &Atlas, style: &Chest, face: &str) -> Vec<Pixel> {
    let vertical = face != "top";
    let mut scene = if style.wood {
        planks_scene(atlas, vertical, style.body, 60)
    } else {
        plates_scene(atlas, vertical, style.body)
    };
    let strap_color = style.strap;
    let paint_strap = move |x: usize, y: usize, _: f32| iron(atlas, x, y, strap_color);
    let band = [0.0, 54.0, 128.0, 72.0];
    let mut straps = vec![[14.0, 0.0, 30.0, 128.0], [98.0, 0.0, 114.0, 128.0]];
    match face {
        "side" => straps.push(band),
        "side_panel" => straps = vec![band],
        _ => {}
    }
    for s in &straps {
        scene.rect(*s, 2.5, 4.0, paint_strap);
    }
    let mut studs = Vec::new();
    if face == "side_panel" {
        for k in 0..5 {
            studs.push([12.0 + k as f32 * 26.0, 63.0]);
        }
    } else {
        for k in 0..5 {
            let t = 12.0 + k as f32 * 26.0;
            studs.push([22.0, t]);
            studs.push([106.0, t]);
        }
    }
    rivets(&mut scene, atlas, &studs, 3.0);
    let lock = style.lock;
    match face {
        "side" => {
            scene.rect([48.0, 44.0, 80.0, 86.0], 3.0, 5.0, move |x, y, _| {
                from_pixel(atlas.detail(
                    super::material::rgba(lock, 255),
                    Surface::Copper,
                    x,
                    y,
                    0.3,
                ))
            });
            scene.dome([64.0, 62.0], 5.5, -3.0, |_, _, _| [20.0, 16.0, 14.0]);
            scene.rect([61.5, 62.0, 66.5, 76.0], 1.0, -3.0, |_, _, _| {
                [20.0, 16.0, 14.0]
            });
            rivets(
                &mut scene,
                atlas,
                &[[54.0, 50.0], [74.0, 50.0], [54.0, 80.0], [74.0, 80.0]],
                2.4,
            );
        }
        "back_panel" => {
            // Deux charnières à axe central.
            for x in [36.0, 76.0] {
                scene.rect([x, 38.0, x + 16.0, 66.0], 2.5, 4.5, move |px, py, _| {
                    from_pixel(atlas.detail(
                        super::material::rgba(lock, 255),
                        Surface::Copper,
                        px,
                        py,
                        0.3,
                    ))
                });
                scene.dome([x + 8.0, 52.0], 4.5, 3.0, |_, _, d| {
                    mix([70.0, 70.0, 72.0], [150.0, 150.0, 154.0], d / 4.5)
                });
            }
        }
        _ => {}
    }
    scene.render(1.0)
}

fn chest_inside(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = planks_scene(atlas, true, [66.0, 44.0, 26.0], 66);
    for h in scene.height.iter_mut() {
        *h *= 0.8;
    }
    scene.render(1.0)
}

/// Plaques métalliques jointives, comme les planches d'un coffre de bois.
pub(super) fn plates_scene(atlas: &Atlas, vertical: bool, base: Rgb) -> Scene {
    let mut scene = Scene::new(|x, y| {
        let plate = if vertical { x / 32 } else { y / 32 };
        iron(
            atlas,
            x,
            y,
            base.map(|c| c * (0.94 + 0.12 * hash(plate, 0, 17))),
        )
    });
    for y in 0..SIDE {
        for x in 0..SIDE {
            let along = if vertical { x } else { y };
            let d = (along % 32).min(31 - along % 32) as f32;
            let i = x + y * SIDE;
            scene.height[i] = smooth(d / 2.0) * 1.6;
            if d < 1.0 {
                scene.color[i] = scene.color[i].map(|c| c * 0.55);
            }
        }
    }
    scene
}

/// Plaque d'acier boulonnée, avec joint de tôle et rivets aux angles.
pub(super) fn steel_panel(atlas: &Atlas, base: Rgb, heavy: bool) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| iron(atlas, x, y, base));
    scene.rect([5.0, 5.0, 123.0, 123.0], 5.0, 3.0, |x, y, _| {
        iron(atlas, x, y, base.map(|c| c * 1.06))
    });
    scene.rect([16.0, 16.0, 112.0, 112.0], 4.0, -2.0, |x, y, _| {
        iron(atlas, x, y, base.map(|c| c * 0.92))
    });
    let mut bolts = vec![[10.0, 10.0], [118.0, 10.0], [10.0, 118.0], [118.0, 118.0]];
    if heavy {
        for k in 1..4 {
            let t = 16.0 + k as f32 * 24.0;
            bolts.extend([[t, 10.0], [t, 118.0], [10.0, t], [118.0, t]]);
        }
    }
    rivets(&mut scene, atlas, &bolts, 3.4);
    scene.render(1.0)
}

fn bench_panel(atlas: &Atlas, framed: bool) -> Vec<Pixel> {
    let mut scene = planks_scene(atlas, true, [168.0, 124.0, 76.0], 40);
    if framed {
        scene.rect([6.0, 6.0, 122.0, 122.0], 4.0, 4.0, |x, y, _| {
            oak(atlas, x, y, true, [120.0, 84.0, 50.0], 52)
        });
        scene.rect([22.0, 22.0, 106.0, 106.0], 4.0, -3.0, |x, y, _| {
            oak(atlas, x, y, false, [150.0, 108.0, 64.0], 53)
        });
    }
    for (x, y) in [(10.0, 10.0), (118.0, 10.0), (10.0, 118.0), (118.0, 118.0)] {
        scene.dome([x, y], 4.0, 3.0, |px, py, d| {
            let c = iron(atlas, px, py, [86.0, 90.0, 94.0]);
            mix(c.map(|v| v * 0.7), c.map(|v| v * 1.2), d / 4.0)
        });
    }
    scene.render(1.0)
}

fn furnace_panel(atlas: &Atlas, stone: &[Pixel], face: &str) -> Vec<Pixel> {
    let mut scene = bricks(stone);
    match face {
        "top" => {
            scene = Scene::new(|x, y| iron(atlas, x, y, [74.0, 78.0, 82.0]));
            scene.rect([6.0, 6.0, 122.0, 122.0], 4.0, 3.0, |x, y, _| {
                iron(atlas, x, y, [82.0, 86.0, 90.0])
            });
            // Grille circulaire de tirage.
            scene.shape(
                |x, y| 40.0 - (x - 64.0).hypot(y - 64.0),
                4.0,
                -6.0,
                |_, _, d| mix([14.0, 12.0, 12.0], [40.0, 36.0, 34.0], d / 40.0),
            );
            for k in 0..5 {
                let y = 40.0 + k as f32 * 12.0;
                scene.rect([28.0, y, 100.0, y + 5.0], 1.5, 4.0, |x, py, _| {
                    iron(atlas, x, py, [66.0, 70.0, 74.0])
                });
            }
            scene.shape(
                |x, y| 4.5 - ((x - 64.0).hypot(y - 64.0) - 42.0).abs(),
                2.0,
                3.0,
                |x, y, _| iron(atlas, x, y, [96.0, 100.0, 104.0]),
            );
        }
        "back_panel" => {
            scene.rect([30.0, 34.0, 98.0, 94.0], 4.0, 4.0, |x, y, _| {
                iron(atlas, x, y, [70.0, 74.0, 78.0])
            });
            for k in 0..4 {
                let y = 42.0 + k as f32 * 13.0;
                scene.rect([38.0, y, 90.0, y + 6.0], 1.5, -4.0, |_, _, _| {
                    [12.0, 11.0, 12.0]
                });
            }
        }
        _ => {}
    }
    rivets(
        &mut scene,
        atlas,
        &[[10.0, 10.0], [118.0, 10.0], [10.0, 118.0], [118.0, 118.0]],
        4.0,
    );
    scene.render(1.0)
}

fn lamp(atlas: &Atlas, lit: bool) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| iron(atlas, x, y, [74.0, 80.0, 84.0]));
    // Cadre de cuivre, croisillon central et deux vitres.
    scene.rect([8.0, 8.0, 120.0, 120.0], 4.0, 4.0, |x, y, _| {
        copper(atlas, x, y)
    });
    for pane in [[18.0, 18.0, 61.0, 110.0], [67.0, 18.0, 110.0, 110.0]] {
        scene.rect(pane, 4.0, -3.0, move |x, y, d| {
            let glow = smooth(d / 20.0);
            if lit {
                mix([255.0, 188.0, 70.0], [255.0, 244.0, 190.0], glow)
            } else {
                let n = noise(x as f32, y as f32, 9, 61);
                mix(
                    [108.0, 124.0, 98.0],
                    [150.0, 166.0, 128.0],
                    glow * 0.6 + n * 0.3,
                )
            }
        });
    }
    rivets(
        &mut scene,
        atlas,
        &[
            [13.0, 13.0],
            [115.0, 13.0],
            [13.0, 115.0],
            [115.0, 115.0],
            [64.0, 64.0],
        ],
        3.4,
    );
    let mut pixels = scene.render(1.0);
    if lit {
        // Les vitres allumées émettent leur lumière : pas d'ombre sur elles.
        for y in 18..110usize {
            for x in (18..110usize).filter(|x| !(61..67).contains(x)) {
                let i = x + y * SIDE;
                let edge = (x.min(127 - x).min(y).min(127 - y)) as f32;
                let d = (x as f32 - 18.0)
                    .min(110.0 - x as f32)
                    .min(y as f32 - 18.0)
                    .min(110.0 - y as f32);
                let _ = edge;
                if d > 2.0 {
                    let glow = smooth(d / 20.0);
                    let c = mix([255.0, 190.0, 76.0], [255.0, 246.0, 196.0], glow);
                    pixels[i] = [c[0] as u8, c[1] as u8, c[2] as u8, 255];
                }
            }
        }
    }
    pixels
}

/// Les machines et le mobilier peints ici, ou `None` pour les autres.
pub(super) fn draw(name: &str, atlas: &Atlas) -> Option<Vec<Pixel>> {
    if let Some((prefix, face)) = name.split_once("chest_") {
        if matches!(prefix, "" | "copper_" | "iron_" | "gold_" | "sapphire_")
            && matches!(face, "side" | "top" | "side_panel" | "back_panel")
        {
            return Some(chest(atlas, &chest_style(prefix), face));
        }
        if prefix.is_empty() && face == "inside" {
            return Some(chest_inside(atlas));
        }
        return super::appliances::draw(name, atlas);
    }
    Some(match name {
        "furnace_front" => {
            let stone = super::geology::draw("stone", atlas)?;
            furnace_front(atlas, &stone)
        }
        "furnace_side_panel" | "furnace_back_panel" | "furnace_top" => {
            let stone = super::geology::draw("stone", atlas)?;
            let face = name.trim_start_matches("furnace_");
            furnace_panel(atlas, &stone, face)
        }
        "workbench_top" => workbench_top(atlas),
        "workbench_side" => bench_panel(atlas, true),
        "bench_side_panel" | "bench_back_panel" => bench_panel(atlas, false),
        "machine_side_panel" | "machine_back_panel" => {
            steel_panel(atlas, [112.0, 122.0, 126.0], false)
        }
        "vault_side_panel" | "vault_back_panel" => steel_panel(atlas, [62.0, 67.0, 72.0], true),
        "lamp" => lamp(atlas, false),
        "lamp_lit" => lamp(atlas, true),
        "glass" => glass(atlas),
        _ => return super::appliances::draw(name, atlas),
    })
}
