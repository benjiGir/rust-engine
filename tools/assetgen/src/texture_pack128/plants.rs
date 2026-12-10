//! Plantes en croix peintes sur la grille 128 : lames d'herbe effilées, frondes de
//! fougère, roseaux et fleurs. Chaque lame est une courbe de Bézier dont la nervure,
//! l'éclairage latéral et l'ombre à la base sont calculés pixel par pixel.
use std::f32::consts::TAU;

use super::{Pixel, SIDE};
use crate::textures::texel_hash;

type Rgb = [f32; 3];
type Point = [f32; 2];
type Head = fn(&mut Canvas, Point, f32, Point, u64);

fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t.clamp(0.0, 1.0))
}

/// Nombre pseudo-aléatoire stable dans [0, 1).
fn rnd(seed: u64, i: usize) -> f32 {
    (texel_hash(i, 17, seed) & 0xffff) as f32 / 65536.0
}

/// Image en RGB droit avec alpha, de largeur 128 et de hauteur libre.
struct Canvas {
    height: usize,
    px: Vec<[f32; 4]>,
}

impl Canvas {
    fn new(height: usize) -> Self {
        Self {
            height,
            px: vec![[0.0; 4]; SIDE * height],
        }
    }

    fn over(&mut self, x: usize, y: usize, rgb: Rgb, alpha: f32) {
        let dst = &mut self.px[x + y * SIDE];
        let out = alpha + dst[3] * (1.0 - alpha);
        if out <= 0.0 {
            return;
        }
        for c in 0..3 {
            dst[c] = (rgb[c] * alpha + dst[c] * dst[3] * (1.0 - alpha)) / out;
        }
        dst[3] = out;
    }

    /// Découpe la bande `first..first + 128`. Le vide garde la couleur moyenne
    /// de la plante, pour que le filtrage ne l'assombrisse pas aux contours.
    fn crop(&self, first: usize) -> Vec<Pixel> {
        let rows = &self.px[first * SIDE..(first + SIDE) * SIDE];
        let (mut sum, mut weight) = ([0.0f32; 3], 0.0f32);
        for p in rows.iter().filter(|p| p[3] > 0.5) {
            for c in 0..3 {
                sum[c] += p[c];
            }
            weight += 1.0;
        }
        let mean = sum.map(|c| c / weight.max(1.0));
        rows.iter()
            .map(|p| {
                let rgb = if p[3] < 0.004 {
                    mean
                } else {
                    [p[0], p[1], p[2]]
                };
                [
                    rgb[0].clamp(0.0, 255.0) as u8,
                    rgb[1].clamp(0.0, 255.0) as u8,
                    rgb[2].clamp(0.0, 255.0) as u8,
                    (p[3].clamp(0.0, 1.0) * 255.0).round() as u8,
                ]
            })
            .collect()
    }
}

struct Blade {
    root: Point,
    ctrl: Point,
    tip: Point,
    width: f32,
    base: Rgb,
    top: Rgb,
    seed: u64,
}

fn bezier(b: &Blade, t: f32) -> Point {
    let (a, m, c) = ((1.0 - t) * (1.0 - t), 2.0 * (1.0 - t) * t, t * t);
    [
        a * b.root[0] + m * b.ctrl[0] + c * b.tip[0],
        a * b.root[1] + m * b.ctrl[1] + c * b.tip[1],
    ]
}

/// Une lame effilée : nervure sombre au centre, flanc éclairé à droite, base dans l'ombre.
fn blade(canvas: &mut Canvas, b: &Blade) {
    const STEPS: usize = 40;
    let pts: Vec<Point> = (0..=STEPS)
        .map(|i| bezier(b, i as f32 / STEPS as f32))
        .collect();
    let pad = b.width + 2.0;
    let (mut lo, mut hi) = ([f32::MAX; 2], [f32::MIN; 2]);
    for p in &pts {
        for k in 0..2 {
            lo[k] = lo[k].min(p[k]);
            hi[k] = hi[k].max(p[k]);
        }
    }
    let x0 = (lo[0] - pad).floor().max(0.0) as usize;
    let x1 = ((hi[0] + pad).ceil() as usize).min(SIDE - 1);
    let y0 = (lo[1] - pad).floor().max(0.0) as usize;
    let y1 = ((hi[1] + pad).ceil() as usize).min(canvas.height - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let p = [x as f32 + 0.5, y as f32 + 0.5];
            let (mut dist, mut along, mut side) = (f32::MAX, 0.0, 1.0);
            for i in 0..STEPS {
                let (a, c) = (pts[i], pts[i + 1]);
                let ab = [c[0] - a[0], c[1] - a[1]];
                let len2 = (ab[0] * ab[0] + ab[1] * ab[1]).max(1e-6);
                let h = (((p[0] - a[0]) * ab[0] + (p[1] - a[1]) * ab[1]) / len2).clamp(0.0, 1.0);
                let d = (p[0] - a[0] - ab[0] * h).hypot(p[1] - a[1] - ab[1] * h);
                if d < dist {
                    dist = d;
                    along = (i as f32 + h) / STEPS as f32;
                    side = (ab[0] * (p[1] - a[1]) - ab[1] * (p[0] - a[0])).signum();
                }
            }
            let half = b.width * 0.5 * (1.0 - along).powf(0.85) + 0.12;
            let cover = (half - dist + 0.5).clamp(0.0, 1.0);
            if cover <= 0.0 {
                continue;
            }
            let s = side * dist / half;
            let rib = (-(s / 0.22).powi(2)).exp();
            let streak = (along * 55.0 + b.seed as f32).sin() * 0.025;
            let light = 1.0 + 0.17 * s - 0.20 * rib - 0.16 * s.abs().powi(3) + streak;
            let shadow = 0.80 + 0.20 * (along * 3.5).min(1.0);
            let color = mix(b.base, b.top, along.powf(0.8)).map(|c| c * light * shadow);
            canvas.over(x, y, color, cover);
        }
    }
}

/// Ellipse tournée ; la couleur dépend de la position locale (u, v) et du rayon normalisé r.
fn ellipse(
    canvas: &mut Canvas,
    center: Point,
    radii: Point,
    angle: f32,
    paint: impl Fn(f32, f32, f32) -> Rgb,
) {
    let reach = radii[0].max(radii[1]) + 2.0;
    let (sin, cos) = angle.sin_cos();
    let x0 = (center[0] - reach).floor().max(0.0) as usize;
    let x1 = ((center[0] + reach).ceil() as usize).min(SIDE - 1);
    let y0 = (center[1] - reach).floor().max(0.0) as usize;
    let y1 = ((center[1] + reach).ceil() as usize).min(canvas.height - 1);
    for y in y0..=y1 {
        for x in x0..=x1 {
            let (dx, dy) = (x as f32 + 0.5 - center[0], y as f32 + 0.5 - center[1]);
            let (u, v) = (
                (dx * cos + dy * sin) / radii[0],
                (dy * cos - dx * sin) / radii[1],
            );
            let r = u.hypot(v);
            let cover = ((1.0 - r) * radii[0].min(radii[1]) + 0.5).clamp(0.0, 1.0);
            if cover > 0.0 {
                canvas.over(x, y, paint(u, v, r), cover);
            }
        }
    }
}

struct Tuft {
    seed: u64,
    count: usize,
    span: [f32; 2],
    ground: f32,
    height: [f32; 2],
    lean: f32,
    width: f32,
    dark: Rgb,
    light: Rgb,
}

/// Touffe de lames qui partent du sol, s'écartent du centre et se courbent à la pointe.
fn tuft(canvas: &mut Canvas, t: &Tuft) {
    let mid = (t.span[0] + t.span[1]) * 0.5;
    let mut blades: Vec<(f32, Blade)> = (0..t.count)
        .map(|i| {
            let r = |k: usize| rnd(t.seed, i * 8 + k);
            let x = t.span[0] + (t.span[1] - t.span[0]) * r(0);
            let dir = (x - mid) / ((t.span[1] - t.span[0]) * 0.5);
            let height =
                (t.height[0] + (t.height[1] - t.height[0]) * r(1)) * (1.0 - 0.3 * dir.abs());
            let tip = [
                x + dir * t.lean * height * 0.55 + (r(2) - 0.5) * height * 0.35,
                t.ground - height,
            ];
            let ctrl = [
                x + dir * t.lean * height * 0.08 + (r(3) - 0.5) * 5.0,
                t.ground - height * 0.62,
            ];
            let depth = r(5);
            let tone = mix(t.dark, t.light, r(4) * 0.55 + depth * 0.15);
            (
                depth,
                Blade {
                    root: [x, t.ground + 3.0],
                    ctrl,
                    tip,
                    width: t.width * (0.75 + 0.5 * r(6)),
                    base: tone.map(|c| c * 0.78),
                    top: tone.map(|c| c * (0.95 + 0.3 * depth)),
                    seed: (r(7) * 100.0) as u64,
                },
            )
        })
        .collect();
    blades.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (_, b) in &blades {
        blade(canvas, b);
    }
}

/// Fronde : une nervure courbe avec des folioles qui rapetissent vers la pointe.
fn frond(canvas: &mut Canvas, root: Point, angle: f32, length: f32, seed: u64, tone: Rgb) {
    let (sin, cos) = angle.sin_cos();
    let tip = [root[0] + sin * length, root[1] - cos * length * 0.95];
    let ctrl = [root[0] + sin * length * 0.35, root[1] - cos * length * 0.75];
    let rachis = Blade {
        root,
        ctrl,
        tip,
        width: 3.2,
        base: tone.map(|c| c * 0.7),
        top: tone.map(|c| c * 0.95),
        seed,
    };
    const LEAFLETS: usize = 15;
    for k in 2..LEAFLETS {
        let t = k as f32 / LEAFLETS as f32;
        let at = bezier(&rachis, t);
        let ahead = bezier(&rachis, (t + 0.03).min(1.0));
        let heading = (ahead[0] - at[0]).atan2(-(ahead[1] - at[1]));
        let size = length
            * 0.30
            * (std::f32::consts::PI * (0.12 + 0.88 * (1.0 - t)))
                .sin()
                .max(0.12);
        for side in [-1.0f32, 1.0] {
            let jitter = rnd(seed, k * 2 + usize::from(side > 0.0));
            let out = heading + side * (1.15 - 0.35 * t + (jitter - 0.5) * 0.2);
            let (ds, dc) = out.sin_cos();
            let end = [at[0] + ds * size, at[1] - dc * size + size * 0.18];
            let shade = 0.82 + 0.3 * jitter + 0.1 * side;
            blade(
                canvas,
                &Blade {
                    root: at,
                    ctrl: [
                        at[0] + ds * size * 0.55,
                        at[1] - dc * size * 0.55 - size * 0.05,
                    ],
                    tip: end,
                    width: 5.2 * (0.55 + 0.45 * (1.0 - t)),
                    base: tone.map(|c| c * 0.76 * shade),
                    top: tone.map(|c| c * shade),
                    seed: seed + k as u64,
                },
            );
        }
    }
    blade(canvas, &rachis);
}

fn stem(canvas: &mut Canvas, root: Point, ctrl: Point, tip: Point, width: f32, seed: u64) {
    blade(
        canvas,
        &Blade {
            root,
            ctrl,
            tip,
            width,
            base: [54.0, 92.0, 36.0],
            top: [120.0, 158.0, 66.0],
            seed,
        },
    );
}

fn poppy(canvas: &mut Canvas, center: Point, radius: f32, stem_root: Point, seed: u64) {
    let tilt = rnd(seed, 1) - 0.5;
    stem(
        canvas,
        stem_root,
        [
            stem_root[0] + (center[0] - stem_root[0]) * 0.1 + tilt * 6.0,
            (stem_root[1] + center[1]) * 0.5,
        ],
        [center[0], center[1] + radius * 0.5],
        3.4,
        seed,
    );
    for k in 0..5 {
        let a = k as f32 * TAU / 5.0 + tilt;
        let c = [
            center[0] + a.cos() * radius * 0.38,
            center[1] + a.sin() * radius * 0.34,
        ];
        let shade = 0.88 + 0.22 * rnd(seed, 10 + k);
        ellipse(
            canvas,
            c,
            [radius * 0.62, radius * 0.56],
            a,
            move |u, v, r| {
                let ripple = ((u * 5.0 + v * 3.0 + k as f32).sin()) * 0.05;
                let fade = mix(
                    [128.0, 14.0, 16.0],
                    [214.0, 36.0, 28.0],
                    (1.0 - r) * 1.2 + 0.25,
                );
                let rim = mix(fade, [236.0, 78.0, 56.0], (r - 0.8).max(0.0) * 3.0);
                rim.map(|c| c * (shade + ripple))
            },
        );
    }
    ellipse(
        canvas,
        center,
        [radius * 0.24, radius * 0.22],
        0.0,
        |_, _, r| mix([60.0, 70.0, 34.0], [24.0, 20.0, 22.0], 1.0 - r * 0.6),
    );
    for k in 0..14 {
        let a = k as f32 * TAU / 14.0 + 0.2;
        let (s, c) = a.sin_cos();
        let reach = radius * (0.26 + 0.1 * rnd(seed, 40 + k));
        ellipse(
            canvas,
            [center[0] + c * reach, center[1] + s * reach],
            [1.6, 1.6],
            0.0,
            |_, _, _| [26.0, 22.0, 24.0],
        );
    }
}

fn dandelion(canvas: &mut Canvas, center: Point, radius: f32, stem_root: Point, seed: u64) {
    stem(
        canvas,
        stem_root,
        [
            stem_root[0] + (center[0] - stem_root[0]) * 0.2,
            (stem_root[1] + center[1]) * 0.5,
        ],
        [center[0], center[1] + radius * 0.4],
        3.0,
        seed,
    );
    for ring in 0..3 {
        let petals = 22 + ring * 4;
        let reach = radius * (1.0 - ring as f32 * 0.22);
        for k in 0..petals {
            let a = (k as f32 + ring as f32 * 0.5) * TAU / petals as f32 + rnd(seed, k) * 0.2;
            let r = reach * (0.85 + 0.3 * rnd(seed, 60 + k + ring * 30));
            let tone = [250.0, 200.0, 22.0].map(|c| c * (0.9 + 0.2 * rnd(seed, 120 + k)));
            blade(
                canvas,
                &Blade {
                    root: center,
                    ctrl: [center[0] + a.cos() * r * 0.5, center[1] + a.sin() * r * 0.5],
                    tip: [center[0] + a.cos() * r, center[1] + a.sin() * r],
                    width: 7.0 - ring as f32 * 0.9,
                    base: mix(tone, [214.0, 140.0, 12.0], 0.3),
                    top: tone.map(|c| c * (1.0 + 0.1 * ring as f32)),
                    seed: k as u64,
                },
            );
        }
    }
}

/// Les feuilles basses communes à toutes les fleurs, puis chaque tête avec sa tige.
fn bouquet(canvas: &mut Canvas, seed: u64, heads: &[(Point, f32, Point)], head: Head) {
    tuft(
        canvas,
        &Tuft {
            seed,
            count: 8,
            span: [30.0, 98.0],
            ground: 124.0,
            height: [20.0, 36.0],
            lean: 1.0,
            width: 8.0,
            dark: [58.0, 98.0, 38.0],
            light: [136.0, 172.0, 70.0],
        },
    );
    for (i, &(center, radius, root)) in heads.iter().enumerate() {
        head(canvas, center, radius, root, seed + 3 + i as u64 * 2);
    }
}

fn flower_stem(canvas: &mut Canvas, center: Point, radius: f32, root: Point, seed: u64) {
    stem(
        canvas,
        root,
        [
            root[0] + (center[0] - root[0]) * 0.15 + (rnd(seed, 2) - 0.5) * 6.0,
            (root[1] + center[1]) * 0.5,
        ],
        [center[0], center[1] + radius * 0.4],
        3.2,
        seed,
    );
}

/// Couronne de pétales effilés autour d'un cœur.
#[allow(clippy::too_many_arguments)]
fn ray_flower(
    canvas: &mut Canvas,
    center: Point,
    radius: f32,
    petals: usize,
    width: f32,
    tone: Rgb,
    shade: Rgb,
    seed: u64,
) {
    for ring in 0..2 {
        let count = petals - ring * 3;
        for k in 0..count {
            let a = (k as f32 + ring as f32 * 0.5) * TAU / count as f32 + rnd(seed, k) * 0.12;
            let r =
                radius * (1.0 - ring as f32 * 0.14) * (0.9 + 0.2 * rnd(seed, 50 + k + ring * 30));
            let t = tone.map(|c| c * (0.92 + 0.16 * rnd(seed, 90 + k)));
            blade(
                canvas,
                &Blade {
                    root: center,
                    ctrl: [center[0] + a.cos() * r * 0.5, center[1] + a.sin() * r * 0.5],
                    tip: [center[0] + a.cos() * r, center[1] + a.sin() * r],
                    width,
                    base: shade,
                    top: t,
                    seed: k as u64,
                },
            );
        }
    }
}

fn daisy(canvas: &mut Canvas, center: Point, radius: f32, root: Point, seed: u64) {
    flower_stem(canvas, center, radius, root, seed);
    ray_flower(
        canvas,
        center,
        radius,
        17,
        6.5,
        [250.0, 248.0, 240.0],
        [198.0, 196.0, 176.0],
        seed,
    );
    ellipse(
        canvas,
        center,
        [radius * 0.32, radius * 0.32],
        0.0,
        |u, v, r| {
            mix(
                [246.0, 196.0, 30.0],
                [186.0, 120.0, 14.0],
                r * 0.9 + (u - v) * 0.12,
            )
        },
    );
}

fn cornflower(canvas: &mut Canvas, center: Point, radius: f32, root: Point, seed: u64) {
    flower_stem(canvas, center, radius, root, seed);
    ray_flower(
        canvas,
        center,
        radius,
        13,
        5.0,
        [78.0, 108.0, 224.0],
        [38.0, 52.0, 140.0],
        seed,
    );
    ellipse(
        canvas,
        center,
        [radius * 0.26, radius * 0.26],
        0.0,
        |_, _, r| mix([112.0, 56.0, 150.0], [40.0, 30.0, 96.0], r),
    );
}

fn marigold(canvas: &mut Canvas, center: Point, radius: f32, root: Point, seed: u64) {
    flower_stem(canvas, center, radius, root, seed);
    for ring in 0..3 {
        let count = 11 - ring * 2;
        let reach = radius * (0.95 - ring as f32 * 0.24);
        for k in 0..count {
            let a = (k as f32 + ring as f32 * 0.4) * TAU / count as f32 + ring as f32;
            let c = [
                center[0] + a.cos() * reach * 0.55,
                center[1] + a.sin() * reach * 0.55,
            ];
            let lift = ring as f32 * 0.12;
            ellipse(canvas, c, [reach * 0.5, reach * 0.3], a, move |u, _, r| {
                let t = mix(
                    [186.0, 78.0, 10.0],
                    [252.0, 164.0, 24.0],
                    (1.0 + u) * 0.5 * 0.7 + lift,
                );
                t.map(|c| c * (0.86 + 0.22 * (1.0 - r)))
            });
        }
    }
    ellipse(
        canvas,
        center,
        [radius * 0.14, radius * 0.14],
        0.0,
        |_, _, _| [200.0, 96.0, 12.0],
    );
}

fn tulip(canvas: &mut Canvas, center: Point, radius: f32, root: Point, seed: u64) {
    flower_stem(canvas, center, radius, root, seed);
    for (dx, rx, angle, shade) in [
        (-0.45f32, 0.52f32, -0.22f32, 0.78f32),
        (0.45, 0.52, 0.22, 0.86),
        (0.0, 0.58, 0.0, 1.0),
    ] {
        ellipse(
            canvas,
            [center[0] + dx * radius * 0.55, center[1] + radius * 0.08],
            [radius * rx * 0.8, radius * 0.78],
            angle,
            move |u, v, r| {
                let body = mix(
                    [142.0, 16.0, 52.0],
                    [232.0, 62.0, 98.0],
                    (1.0 - v) * 0.5 + 0.1,
                );
                let tip = mix(body, [250.0, 130.0, 150.0], (-v - 0.45).max(0.0) * 1.2);
                tip.map(|c| c * shade * (1.0 - 0.18 * u.abs().powi(2) - 0.05 * r))
            },
        );
    }
}

fn allium(canvas: &mut Canvas, center: Point, radius: f32, root: Point, seed: u64) {
    flower_stem(canvas, center, radius, root, seed);
    ellipse(
        canvas,
        center,
        [radius * 0.92, radius * 0.92],
        0.0,
        |_, _, _| [92.0, 56.0, 130.0],
    );
    for k in 0..70 {
        let a = rnd(seed, 200 + k) * TAU;
        let d = radius * 0.86 * rnd(seed, 300 + k).sqrt();
        let c = [center[0] + a.cos() * d, center[1] + a.sin() * d];
        let lit =
            0.7 + 0.5 * (1.0 - (c[1] - (center[1] - radius)) / (2.0 * radius)).clamp(0.0, 1.0);
        let tone = mix(
            [150.0, 100.0, 206.0],
            [214.0, 170.0, 244.0],
            rnd(seed, 400 + k),
        );
        ellipse(canvas, c, [3.4, 3.4], 0.0, move |u, v, _| {
            tone.map(|c| c * (lit + (-u - v) * 0.12))
        });
    }
}

fn lavender(canvas: &mut Canvas) {
    tuft(
        canvas,
        &Tuft {
            seed: 131,
            count: 22,
            span: [22.0, 106.0],
            ground: 124.0,
            height: [24.0, 52.0],
            lean: 1.0,
            width: 4.0,
            dark: [92.0, 112.0, 84.0],
            light: [168.0, 184.0, 150.0],
        },
    );
    for i in 0..9 {
        let f = i as f32 / 8.0 - 0.5;
        let root = [64.0 + f * 14.0, 122.0];
        let tip = [64.0 + f * 82.0, 14.0 + f.abs() * 40.0 + rnd(7, i) * 18.0];
        let stalk = Blade {
            root,
            ctrl: [root[0] + f * 22.0, 80.0],
            tip,
            width: 2.6,
            base: [60.0, 88.0, 50.0],
            top: [108.0, 132.0, 76.0],
            seed: i as u64,
        };
        blade(canvas, &stalk);
        for k in 0..30 {
            let t = 0.46 + 0.54 * k as f32 / 29.0;
            let at = bezier(&stalk, t);
            let size = 4.4 * (1.0 - (t - 0.46) * 0.9);
            for side in [-1.0f32, 1.0] {
                let tone = mix(
                    [118.0, 84.0, 186.0],
                    [180.0, 146.0, 232.0],
                    rnd(9, i * 60 + k * 2 + usize::from(side > 0.0)),
                );
                ellipse(
                    canvas,
                    [at[0] + side * 2.2, at[1] + (k % 2) as f32 * 1.4],
                    [size, size * 0.8],
                    0.5 * side,
                    move |u, v, r| {
                        tone.map(|c| c * (0.88 + 0.2 * (-v) * 0.5 + 0.1 * (1.0 - r) + u * 0.03))
                    },
                );
            }
        }
    }
}

/// Branches de bois sec : le tronc se divise et s'amincit à chaque niveau.
fn twigs(
    canvas: &mut Canvas,
    root: Point,
    angle: f32,
    length: f32,
    width: f32,
    depth: usize,
    seed: u64,
) {
    let (sin, cos) = angle.sin_cos();
    let bend = (rnd(seed, depth) - 0.5) * 0.5;
    let tip = [root[0] + sin * length, root[1] - cos * length];
    blade(
        canvas,
        &Blade {
            root,
            ctrl: [
                root[0] + (sin + bend) * length * 0.55,
                root[1] - cos * length * 0.55,
            ],
            tip,
            width,
            base: [58.0, 42.0, 30.0],
            top: [138.0, 108.0, 78.0],
            seed,
        },
    );
    if depth == 0 || length < 8.0 {
        return;
    }
    for (k, side) in [-1.0f32, 1.0, 0.0].into_iter().enumerate() {
        let spread = 0.55 + 0.25 * rnd(seed, 10 + k);
        let fork = [root[0] + sin * length * 0.62, root[1] - cos * length * 0.62];
        let (a, l, w) = if k == 2 {
            (
                angle + (rnd(seed, 30) - 0.5) * 0.4,
                length * 0.5,
                width * 0.6,
            )
        } else {
            (angle + side * spread, length * 0.58, width * 0.62)
        };
        twigs(
            canvas,
            if k == 2 { tip } else { fork },
            a,
            l,
            w,
            depth - 1,
            seed * 3 + k as u64 + 1,
        );
    }
}

fn vine(canvas: &mut Canvas) {
    for (v, &(x, phase)) in [(38.0f32, 0.0f32), (92.0, 2.1)].iter().enumerate() {
        let wave = |y: f32| x + (y / 128.0 * TAU * 1.5 + phase).sin() * 7.0;
        for seg in 0..8 {
            let (y0, y1) = (seg as f32 * 16.5 - 1.0, seg as f32 * 16.5 + 17.5);
            blade(
                canvas,
                &Blade {
                    root: [wave(y0), y0],
                    ctrl: [wave((y0 + y1) * 0.5) + 2.0, (y0 + y1) * 0.5],
                    tip: [wave(y1), y1],
                    width: 3.4,
                    base: [48.0, 78.0, 32.0],
                    top: [48.0, 78.0, 32.0],
                    seed: 5,
                },
            );
        }
        for k in 0..9 {
            let y = 8.0 + k as f32 * 14.5;
            let side = if (k + v) % 2 == 0 { 1.0f32 } else { -1.0 };
            let size = 10.5 + 4.0 * rnd(150, k + v * 9);
            let at = [wave(y), y];
            let tone = mix(
                [62.0, 112.0, 40.0],
                [124.0, 166.0, 66.0],
                rnd(151, k + v * 9),
            );
            ellipse(
                canvas,
                [at[0] + side * size * 0.8, at[1] + size * 0.18],
                [size, size * 0.62],
                side * -0.5 + 0.3,
                move |u, v, r| {
                    let rib = (-(v / 0.12).powi(2)).exp();
                    tone.map(|c| c * (1.0 + 0.18 * v - 0.2 * rib + 0.05 * u - 0.12 * r.powi(3)))
                },
            );
        }
    }
}

fn lily_pad(canvas: &mut Canvas) {
    let center = [64.0, 66.0];
    ellipse(canvas, center, [52.0, 48.0], 0.0, |u, v, r| {
        let angle = v.atan2(u);
        let vein = ((angle * 18.0).sin() * 0.5 + 0.5).powi(8) * (1.0 - r);
        let tone = mix(
            [54.0, 102.0, 40.0],
            [112.0, 156.0, 72.0],
            (1.0 - r) * 0.8 + (-v) * 0.15,
        );
        tone.map(|c| c * (0.9 + vein * 0.35 - 0.2 * r.powi(4)))
    });
    // L'encoche, du bord vers la tige.
    for y in 0..SIDE {
        for x in 0..SIDE {
            let (dx, dy) = (x as f32 + 0.5 - center[0], y as f32 + 0.5 - center[1]);
            let angle = dy.atan2(dx) - 0.35;
            if angle.abs() < 0.16 * (dx.hypot(dy) / 52.0).clamp(0.0, 1.0) + 0.02
                && dx.hypot(dy) > 6.0
            {
                canvas.px[x + y * SIDE][3] = 0.0;
            }
        }
    }
}

/// Buisson : branches ligneuses, dôme de feuilles ovales ombrées, puis les baies mûres.
fn bush(canvas: &mut Canvas, seed: u64, stage: usize, leaf: [Rgb; 2], berry: Option<Rgb>) {
    for k in 0..7 {
        let x = 30.0 + k as f32 * 11.0;
        let lean = (x - 64.0) / 64.0;
        blade(
            canvas,
            &Blade {
                root: [x, 131.0],
                ctrl: [x + lean * 6.0, 108.0],
                tip: [
                    64.0 + lean * 40.0 + (rnd(seed, k) - 0.5) * 8.0,
                    84.0 - stage as f32 * 6.0,
                ],
                width: 6.5,
                base: [58.0, 40.0, 28.0],
                top: [122.0, 90.0, 60.0],
                seed: k as u64,
            },
        );
    }
    let (count, center, radii) = match stage {
        0 => (80, [64.0, 80.0], [58.0, 36.0]),
        _ => (230, [64.0, 66.0], [64.0, 54.0]),
    };
    let mut leaves: Vec<(f32, Point, f32, f32)> = Vec::new();
    let mut i = 0;
    while leaves.len() < count && i < 4000 {
        i += 1;
        let (px, py) = (
            rnd(seed + 7, i * 3) * 2.0 - 1.0,
            rnd(seed + 7, i * 3 + 1) * 2.0 - 1.0,
        );
        if px * px + py * py > 1.0 {
            continue;
        }
        let at = [center[0] + px * radii[0], center[1] + py * radii[1]];
        leaves.push((at[1], at, rnd(seed + 7, i * 3 + 2) * TAU, px.hypot(py)));
    }
    leaves.sort_by(|a, b| a.0.total_cmp(&b.0));
    for (n, &(_, at, angle, edge)) in leaves.iter().enumerate() {
        let tone = mix(
            leaf[0],
            leaf[1],
            rnd(seed + 9, n) * 0.6 + (1.0 - at[1] / 128.0) * 0.3,
        );
        let size = 8.0 + 5.0 * rnd(seed + 11, n);
        ellipse(canvas, at, [size, size * 0.52], angle, move |_, v, r| {
            let rib = (-(v / 0.14).powi(2)).exp();
            tone.map(|c| {
                c * (0.62 + 0.4 * edge.min(1.0) + 0.14 * v - 0.16 * rib - 0.08 * r.powi(3))
            })
        });
    }
    if let Some(color) = berry {
        for k in 0..30 {
            let a = rnd(seed + 13, k * 2) * TAU;
            let d = rnd(seed + 13, k * 2 + 1).sqrt() * 0.8;
            let at = [
                center[0] + a.cos() * d * radii[0],
                center[1] + 8.0 + a.sin() * d * radii[1] * 0.8,
            ];
            ellipse(canvas, at, [4.6, 4.6], 0.0, move |u, v, _| {
                let gloss = (1.0 - ((u + 0.4).hypot(v + 0.4) / 0.4)).max(0.0);
                color.map(|c| c * (0.82 - 0.15 * v - 0.1 * u) + 120.0 * gloss)
            });
        }
    }
}

/// Les textures de plantes dessinées ici, ou `None` pour les autres.
pub(super) fn draw(name: &str) -> Option<Vec<Pixel>> {
    let green = ([62.0, 108.0, 40.0], [176.0, 210.0, 96.0]);
    Some(match name {
        "short_grass" => {
            let mut c = Canvas::new(SIDE);
            tuft(
                &mut c,
                &Tuft {
                    seed: 11,
                    count: 46,
                    span: [10.0, 118.0],
                    ground: 124.0,
                    height: [24.0, 46.0],
                    lean: 0.9,
                    width: 6.0,
                    dark: green.0,
                    light: green.1,
                },
            );
            c.crop(0)
        }
        "dry_grass" => {
            let mut c = Canvas::new(SIDE);
            tuft(
                &mut c,
                &Tuft {
                    seed: 21,
                    count: 36,
                    span: [12.0, 116.0],
                    ground: 124.0,
                    height: [30.0, 62.0],
                    lean: 1.1,
                    width: 5.0,
                    dark: [112.0, 88.0, 40.0],
                    light: [212.0, 182.0, 98.0],
                },
            );
            c.crop(0)
        }
        "tall_grass" => {
            let mut c = Canvas::new(SIDE);
            tuft(
                &mut c,
                &Tuft {
                    seed: 31,
                    count: 26,
                    span: [26.0, 108.0],
                    ground: 124.0,
                    height: [56.0, 96.0],
                    lean: 0.9,
                    width: 7.0,
                    dark: [62.0, 98.0, 38.0],
                    light: [178.0, 198.0, 90.0],
                },
            );
            c.crop(0)
        }
        // Les deux moitiés d'une grande herbe sont peintes d'un seul tenant : les lames se raccordent.
        "tall_grass_double" | "tall_grass_double_top" | "golden_grass" => {
            let golden = name == "golden_grass";
            let mut c = Canvas::new(SIDE * 2);
            tuft(
                &mut c,
                &Tuft {
                    seed: if golden { 41 } else { 51 },
                    count: 34,
                    span: [24.0, 110.0],
                    ground: 250.0,
                    height: [150.0, 232.0],
                    lean: 0.45,
                    width: 8.0,
                    dark: if golden {
                        [118.0, 92.0, 34.0]
                    } else {
                        [62.0, 98.0, 38.0]
                    },
                    light: if golden {
                        [226.0, 188.0, 84.0]
                    } else {
                        [178.0, 198.0, 90.0]
                    },
                },
            );
            c.crop(usize::from(name != "tall_grass_double_top" && !golden) * SIDE)
        }
        "fern" => {
            let mut c = Canvas::new(SIDE);
            for (i, (angle, length)) in [
                (-0.95f32, 70.0f32),
                (0.9, 72.0),
                (-0.45, 96.0),
                (0.4, 100.0),
                (0.0, 112.0),
            ]
            .into_iter()
            .enumerate()
            {
                frond(
                    &mut c,
                    [64.0 + angle * 8.0, 124.0],
                    angle,
                    length,
                    70 + i as u64,
                    [84.0 + i as f32 * 5.0, 140.0, 62.0],
                );
            }
            c.crop(0)
        }
        "reed" => {
            let mut c = Canvas::new(SIDE);
            tuft(
                &mut c,
                &Tuft {
                    seed: 81,
                    count: 15,
                    span: [18.0, 110.0],
                    ground: 124.0,
                    height: [92.0, 126.0],
                    lean: 0.55,
                    width: 8.5,
                    dark: [76.0, 106.0, 44.0],
                    light: [184.0, 194.0, 98.0],
                },
            );
            c.crop(0)
        }
        "poppy" => {
            let mut c = Canvas::new(SIDE);
            tuft(
                &mut c,
                &Tuft {
                    seed: 91,
                    count: 7,
                    span: [34.0, 94.0],
                    ground: 124.0,
                    height: [20.0, 34.0],
                    lean: 1.0,
                    width: 8.0,
                    dark: [58.0, 98.0, 38.0],
                    light: [136.0, 172.0, 70.0],
                },
            );
            poppy(&mut c, [34.0, 76.0], 13.0, [58.0, 124.0], 3);
            poppy(&mut c, [66.0, 34.0], 25.0, [64.0, 126.0], 5);
            c.crop(0)
        }
        "dandelion" => {
            let mut c = Canvas::new(SIDE);
            tuft(
                &mut c,
                &Tuft {
                    seed: 95,
                    count: 9,
                    span: [20.0, 106.0],
                    ground: 124.0,
                    height: [22.0, 40.0],
                    lean: 1.2,
                    width: 10.0,
                    dark: [62.0, 104.0, 40.0],
                    light: [140.0, 176.0, 72.0],
                },
            );
            dandelion(&mut c, [32.0, 74.0], 17.0, [52.0, 124.0], 7);
            dandelion(&mut c, [90.0, 56.0], 18.0, [76.0, 124.0], 9);
            dandelion(&mut c, [60.0, 30.0], 22.0, [66.0, 126.0], 13);
            c.crop(0)
        }
        "daisy" | "tulip" | "cornflower" | "allium" | "marigold" => {
            let mut c = Canvas::new(SIDE);
            let (seed, head): (u64, Head) = match name {
                "daisy" => (201, daisy),
                "tulip" => (211, tulip),
                "cornflower" => (221, cornflower),
                "allium" => (231, allium),
                _ => (241, marigold),
            };
            bouquet(
                &mut c,
                seed,
                &[
                    ([32.0, 76.0], 16.0, [52.0, 124.0]),
                    ([92.0, 56.0], 18.0, [76.0, 124.0]),
                    ([60.0, 30.0], 21.0, [66.0, 126.0]),
                ],
                head,
            );
            c.crop(0)
        }
        "lavender" => {
            let mut c = Canvas::new(SIDE);
            lavender(&mut c);
            c.crop(0)
        }
        "dead_bush" => {
            let mut c = Canvas::new(SIDE);
            twigs(&mut c, [64.0, 126.0], 0.05, 62.0, 7.0, 4, 3);
            c.crop(0)
        }
        "vine" => {
            let mut c = Canvas::new(SIDE);
            vine(&mut c);
            c.crop(0)
        }
        "lily_pad" => {
            let mut c = Canvas::new(SIDE);
            lily_pad(&mut c);
            c.crop(0)
        }
        "sweet_berry_bush_0" | "sweet_berry_bush_1" | "sweet_berry_bush_2" | "blueberry_bush_0"
        | "blueberry_bush_1" | "blueberry_bush_2" => {
            let sweet = name.starts_with("sweet");
            let stage = usize::from(name.ends_with('1')) + usize::from(name.ends_with('2')) * 2;
            let (leaf, berry) = if sweet {
                (
                    [[52.0, 96.0, 36.0], [132.0, 168.0, 68.0]],
                    [202.0, 28.0, 36.0],
                )
            } else {
                (
                    [[48.0, 88.0, 58.0], [118.0, 160.0, 98.0]],
                    [58.0, 78.0, 190.0],
                )
            };
            let mut c = Canvas::new(SIDE);
            bush(
                &mut c,
                300 + stage as u64 + u64::from(sweet) * 40,
                stage.min(1),
                leaf,
                (stage == 2).then_some(berry),
            );
            c.crop(0)
        }
        "seaweed" => {
            let mut c = Canvas::new(SIDE);
            tuft(
                &mut c,
                &Tuft {
                    seed: 331,
                    count: 11,
                    span: [20.0, 90.0],
                    ground: 124.0,
                    height: [70.0, 112.0],
                    lean: 0.7,
                    width: 10.0,
                    dark: [28.0, 96.0, 54.0],
                    light: [104.0, 176.0, 92.0],
                },
            );
            c.crop(0)
        }
        _ => return None,
    })
}
