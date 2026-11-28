//! Sols, roches et végétation redessinés en 32 : volumes, inclusions et brins lisibles.
use super::draw::{Canvas, INK, mix, noise, rgb, seed, shade};
use super::{Pixel, hash};

fn earth(name: &str) -> Canvas {
    let mut c = Canvas::new([111, 79, 53]);
    let wet = name.contains("wet");
    for y in 0..32 {
        for x in 0..32 {
            let (u, v) = ((x % 31) as f32 / 31.0, (y % 31) as f32 / 31.0);
            let n = noise(u, v, 5, 710);
            let clod = noise(u, v, 11, 713);
            let mut color = shade([114, 81, 55], 0.78 + n * 0.30 + clod * 0.17);
            // Petits cailloux aplatis, de plusieurs pixels, dans un limon groupé.
            let (a, b) = (x % 31, y % 31);
            for (i, (cx, cy)) in [(4, 6), (19, 10), (12, 24), (28, 22), (2, 29)]
                .iter()
                .enumerate()
            {
                let (dx, dy) = ((a - cx) as f32, (b - cy) as f32);
                if dx * dx * 0.48 + dy * dy < 4.8 {
                    color = shade([132, 117, 91], if dy < 0.0 { 1.22 } else { 0.78 });
                    if i % 2 == 0 {
                        color = mix(color, [108, 80, 52], 0.35);
                    }
                }
            }
            if name.starts_with("farmland") {
                let lane = (x % 8) as f32;
                color = shade(
                    color,
                    [0.55, 0.68, 0.9, 1.22, 1.24, 1.12, 1.0, 0.78][lane as usize],
                );
                if wet {
                    color = shade(color, 0.72);
                }
            }
            c.put(x, y, color);
        }
    }
    // Brins de racines fins, décalés par rapport aux cailloux.
    for (x, y) in [(8, 12), (23, 27), (20, 2)] {
        c.line((x, y), (x + 3, y + 1), [84, 61, 42]);
        c.line((x + 2, y + 1), (x + 3, y + 3), [143, 103, 67]);
    }
    c.periodic(true);
    c
}

fn turf() -> Canvas {
    let mut c = Canvas::new([95, 132, 59]);
    for y in 0..32 {
        for x in 0..32 {
            let (u, v) = ((x % 31) as f32 / 31.0, (y % 31) as f32 / 31.0);
            c.put(
                x,
                y,
                shade([99, 138, 63], 0.72 + noise(u, v, 5, 720) * 0.42),
            );
        }
    }
    // Touffes de 3 à 7 pixels : les brins ont une ombre et une face éclairée.
    for i in 0..48 {
        let h = hash(i, 0, 725);
        let (cx, cy) = ((h % 31) as i32, ((h >> 8) % 31) as i32);
        let len = 2 + ((h >> 16) % 4) as i32;
        let color = if i % 3 == 0 {
            [133, 160, 75]
        } else {
            [105, 145, 63]
        };
        for t in 0..len {
            let (x, y) = ((cx + t / 3).rem_euclid(31), (cy - t).rem_euclid(31));
            c.put(x, y, shade(color, 1.05 + t as f32 * 0.035));
            c.put((x + 1) % 31, y, shade(color, 0.72));
            if t == 1 {
                c.put((x + 30) % 31, y, shade(color, 0.92));
            }
        }
    }
    c.periodic(true);
    crate::textures::ground_top_edges(&mut c.0, 32);
    c
}

/// Distance sur le tore : un éclat traversant le bord se poursuit sur le bloc voisin.
fn delta(a: f32, b: f32) -> f32 {
    (a - b + 15.5).rem_euclid(31.0) - 15.5
}

pub(super) fn rock(name: &str) -> Canvas {
    let base = match name {
        "deepstone" | "bedrock" => [56, 64, 70],
        "volcanic_rock" => [65, 60, 65],
        "sandstone" | "sandstone_top" => [187, 163, 114],
        "crypt_brick" => [92, 103, 104],
        _ => [119, 132, 135],
    };
    let seed = seed(name);
    let mut c = Canvas::new(base);
    let cobble = name.contains("cobble") || name == "crypt_brick";
    for y in 0..32 {
        for x in 0..32 {
            let (u, v) = ((x % 31) as f32, (y % 31) as f32);
            let mut nearest = (f32::MAX, 0);
            let mut second = f32::MAX;
            for i in 0..if cobble { 12 } else { 8 } {
                let h = hash(i, 0, seed);
                let (cx, cy) = ((h % 310) as f32 / 10.0, ((h >> 12) % 310) as f32 / 10.0);
                let (dx, dy) = (delta(u, cx), delta(v, cy));
                let dist = dx.abs() * 0.82 + dy.abs() * 1.18 + (dx + dy * 0.4).abs() * 0.25;
                if dist < nearest.0 {
                    second = nearest.0;
                    nearest = (dist, i);
                } else {
                    second = second.min(dist);
                }
            }
            let ridge = second - nearest.0;
            let value = (hash(nearest.1, 1, seed) % 100) as f32 / 100.0;
            let grain = noise(u / 31.0, v / 31.0, 12, seed + 2);
            let factor = if ridge < 0.65 {
                if cobble { 0.48 } else { 0.70 }
            } else if ridge < 1.35 {
                1.17
            } else {
                0.82 + value * 0.26 + grain * 0.12
            };
            let mut color = shade(base, factor);
            // Petites strates interrompues, sans encadrement de chaque tuile.
            if !cobble && (v + u * 0.35 + grain * 1.5).rem_euclid(10.0) < 0.6 {
                color = shade(color, 0.87);
            }
            c.put(x, y, color);
        }
    }
    c.periodic(true);
    c
}

/// La craie et le calcaire blond, bruts ou en briques.
fn coast(name: &str) -> Canvas {
    let chalk = name.starts_with("chalk");
    let base = if chalk {
        [244, 241, 230]
    } else {
        [209, 178, 118]
    };
    let seed = seed(name);
    let mut c = Canvas::new(base);
    for y in 0..32 {
        for x in 0..32 {
            let (u, v) = ((x % 31) as f32 / 31.0, (y % 31) as f32 / 31.0);
            let grain = noise(u, v, 13, seed + 1);
            let factor = if name.ends_with("_bricks") {
                let row = y / 8;
                let along = (x + row % 2 * 8) % 16;
                if y % 8 == 7 || along == 15 {
                    0.74
                } else if y % 8 == 0 || along == 0 {
                    1.08
                } else {
                    0.9 + grain * 0.18
                }
            } else {
                let soft = noise(u, v, 4, seed);
                let bed = (v * 4.0 + soft * 0.8).fract();
                let line = if bed < 0.1 && grain > 0.4 { 0.9 } else { 1.0 };
                let spread = if chalk { 0.6 } else { 1.0 };
                (0.96 + (soft * 0.14 + grain * 0.08 - 0.05) * spread) * line
            };
            c.put(x, y, shade(base, factor));
        }
    }
    if !name.ends_with("_bricks") {
        // Des rognons de silex dans la craie, des trous dans le calcaire.
        for i in 0..if chalk { 4 } else { 14 } {
            let h = hash(i, 3, seed);
            let (x, y) = ((h % 29) as i32, ((h >> 9) % 29) as i32);
            let (dark, light) = if chalk {
                ([158, 157, 156], [190, 188, 182])
            } else {
                (shade(base, 0.72), shade(base, 1.13))
            };
            c.put(x, y, dark);
            c.put(x + 1, y, dark);
            c.put(x + 1, y + 1, light);
        }
    }
    c.periodic(true);
    c
}

/// Le grès rose et l'ardoise bleue.
fn strata(name: &str) -> Canvas {
    let slate = name.starts_with("blue_slate");
    let base = if slate {
        [82, 101, 127]
    } else {
        [209, 141, 126]
    };
    let seed = seed(name);
    let mut c = Canvas::new(base);
    for y in 0..32 {
        for x in 0..32 {
            let (u, v) = ((x % 31) as f32 / 31.0, (y % 31) as f32 / 31.0);
            let grain = noise(u, v, 13, seed + 1);
            let speckle = (grain - 0.5) * 0.14;
            let brick = |dark: f32| {
                let row = y / 8;
                let along = (x + row % 2 * 8) % 16;
                if y % 8 == 7 || along == 15 {
                    dark
                } else if y % 8 == 0 || along == 0 {
                    1.1
                } else {
                    0.96 + speckle
                }
            };
            let factor = match name {
                "pink_sandstone" => {
                    let bend = i32::from((8..22).contains(&x));
                    let row = (y + bend).rem_euclid(32);
                    let bed = [1.07, 0.93, 1.03, 1.12, 0.9, 1.0, 0.95, 1.05][row as usize / 4];
                    bed * if row % 4 == 3 { 0.88 } else { 1.0 } + speckle
                }
                "pink_sandstone_top" => 0.95 + noise(u, v, 5, seed) * 0.1 + speckle * 1.3,
                "blue_slate" => {
                    // Un cran tous les huit pixels : la pente se raccorde.
                    let leaf = (y + x / 8).rem_euclid(32);
                    let own = [0.14, -0.02, 0.1, -0.08, 0.05, 0.16, -0.05, 0.0][leaf as usize / 4];
                    (1.0 + own) * if leaf % 4 == 3 { 0.72 } else { 1.0 } + speckle
                }
                "blue_slate_top" => {
                    const CENTERS: [(i32, i32); 4] = [(4, 6), (23, 4), (12, 22), (29, 20)];
                    let mut near = [(f32::MAX, 0), (f32::MAX, 0)];
                    for (i, (cx, cy)) in CENTERS.into_iter().enumerate() {
                        let wrap = |d: i32| d.rem_euclid(32).min(32 - d.rem_euclid(32));
                        let (dx, dy) = (wrap(x - cx), wrap(y - cy));
                        let d = ((dx * dx) as f32 * 0.7 + (dy * dy) as f32 * 1.3).sqrt();
                        if d < near[0].0 {
                            near = [(d, i), near[0]];
                        } else if d < near[1].0 {
                            near[1] = (d, i);
                        }
                    }
                    if near[1].0 - near[0].0 < 1.2 {
                        0.74
                    } else {
                        0.94 + (near[0].1 % 3) as f32 * 0.08 + speckle
                    }
                }
                "blue_slate_tiles" => {
                    let row = y / 8;
                    let along = (x + row % 2 * 8) % 16;
                    // Le bas arrondi : plus haut près des côtés.
                    let low = 7 - match along {
                        0 | 15 => 2,
                        1 | 2 | 13 | 14 => 1,
                        _ => 0,
                    };
                    let line = y % 8;
                    if line > low {
                        0.6
                    } else if line == low {
                        1.22
                    } else if along == 15 || line == 0 {
                        0.76
                    } else {
                        0.9 + line as f32 * 0.02 + speckle
                    }
                }
                _ => brick(0.76),
            };
            c.put(x, y, shade(base, factor));
        }
    }
    c.periodic(true);
    c
}

/// Le basalte : des pans verticaux, le dessus en polygones, et ses briques.
fn basalt(name: &str) -> Canvas {
    let base = [74, 79, 88];
    let seed = seed(name);
    let mut c = Canvas::new(base);
    for y in 0..32 {
        for x in 0..32 {
            let (u, v) = ((x % 31) as f32 / 31.0, (y % 31) as f32 / 31.0);
            let grain = noise(u, v, 13, seed + 1);
            let factor = match name {
                "basalt_bricks" => {
                    let row = y / 8;
                    let along = (x + row % 2 * 8) % 16;
                    if y % 8 == 7 || along == 15 {
                        0.68
                    } else if y % 8 == 0 || along == 0 {
                        1.14
                    } else {
                        0.92 + grain * 0.18
                    }
                }
                "basalt_top" => {
                    const CENTERS: [(i32, i32); 5] = [(4, 4), (20, 2), (12, 16), (28, 18), (2, 25)];
                    let mut near = [(f32::MAX, 0), (f32::MAX, 0)];
                    for (i, (cx, cy)) in CENTERS.into_iter().enumerate() {
                        let wrap = |d: i32| d.rem_euclid(32).min(32 - d.rem_euclid(32));
                        let (dx, dy) = (wrap(x - cx), wrap(y - cy));
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        if d < near[0].0 {
                            near = [(d, i), near[0]];
                        } else if d < near[1].0 {
                            near[1] = (d, i);
                        }
                    }
                    if near[1].0 - near[0].0 < 1.3 {
                        0.66
                    } else {
                        0.94 + (near[0].1 % 3) as f32 * 0.07 + grain * 0.1
                    }
                }
                _ => {
                    let (face, from, to) = match x {
                        0..=11 => (0, 0, 11),
                        12..=21 => (1, 12, 21),
                        _ => (2, 22, 31),
                    };
                    let tone = [0.94, 1.1, 1.0][face] + grain * 0.12 - 0.05;
                    if x == from || y == [8, 22, 28][face] {
                        0.66
                    } else if x == to {
                        tone * 0.88
                    } else {
                        tone
                    }
                }
            };
            c.put(x, y, shade(base, factor));
        }
    }
    c.periodic(true);
    c
}

/// Le sel, le granit et le bois pétrifié.
fn mineral(name: &str) -> Canvas {
    let base = match name {
        "salt" => [232, 229, 222],
        "granite" | "granite_bricks" => [166, 134, 124],
        _ => [130, 106, 92],
    };
    let seed = seed(name);
    let mut c = Canvas::new(base);
    for y in 0..32 {
        for x in 0..32 {
            let (u, v) = ((x % 31) as f32 / 31.0, (y % 31) as f32 / 31.0);
            let soft = noise(u, v, 5, seed);
            let grain = noise(u, v, 19, seed + 1);
            let color = match name {
                "salt" => {
                    const CENTERS: [(i32, i32); 4] = [(6, 6), (24, 4), (14, 20), (30, 24)];
                    let mut near = [f32::MAX; 2];
                    for (cx, cy) in CENTERS {
                        let wrap = |d: i32| d.rem_euclid(32).min(32 - d.rem_euclid(32));
                        let (dx, dy) = (wrap(x - cx), wrap(y - cy));
                        let d = ((dx * dx + dy * dy) as f32).sqrt();
                        if d < near[0] {
                            near = [d, near[0]];
                        } else if d < near[1] {
                            near[1] = d;
                        }
                    }
                    let gap = near[1] - near[0];
                    let tone = if gap < 1.1 {
                        1.08
                    } else if gap < 2.2 {
                        0.91
                    } else {
                        0.95 + grain * 0.07
                    };
                    shade(base, tone)
                }
                "petrified_log" => {
                    let wave = x as f32 + noise(u, v, 4, seed + 2) * 3.0;
                    let band = (wave / 3.2) as usize % 5;
                    let colors = [
                        [130, 106, 92],
                        [166, 112, 82],
                        [120, 112, 114],
                        [90, 74, 70],
                        [156, 128, 106],
                    ];
                    let crack = (y + band as i32 * 7) % 13 == 0 && grain > 0.35;
                    shade(colors[band], if crack { 0.7 } else { 0.9 + grain * 0.2 })
                }
                "petrified_log_top" => {
                    let (dx, dy) = (x as f32 - 15.5, y as f32 - 15.5);
                    let edge = x.min(y).min(31 - x).min(31 - y);
                    let colors = [
                        [204, 168, 128],
                        [166, 92, 58],
                        [122, 108, 110],
                        [188, 128, 76],
                        [104, 70, 60],
                    ];
                    if edge < 2 {
                        shade([88, 66, 56], 0.9 + grain * 0.2)
                    } else {
                        let ring = (dx.hypot(dy) + soft * 4.0) / 2.6;
                        shade(colors[ring as usize % 5], 0.92 + grain * 0.16)
                    }
                }
                "granite_bricks" => {
                    let row = y / 8;
                    let along = (x + row % 2 * 8) % 16;
                    let tone = if y % 8 == 7 || along == 15 {
                        0.68
                    } else if y % 8 == 0 || along == 0 {
                        1.14
                    } else {
                        0.9 + grain * 0.22
                    };
                    shade(base, tone)
                }
                _ => {
                    let speck = noise(u, v, 15, seed + 3);
                    if speck < 0.3 {
                        shade([88, 74, 74], 0.9 + grain * 0.2)
                    } else if speck > 0.7 {
                        shade([206, 190, 184], 0.92 + grain * 0.14)
                    } else {
                        shade(base, 0.88 + soft * 0.12 + grain * 0.14)
                    }
                }
            };
            c.put(x, y, color);
        }
    }
    c.periodic(true);
    c
}

pub(super) fn stone() -> Canvas {
    let slate = [127, 131, 135];
    let quartz = [163, 158, 146];
    let mut canvas = Canvas::new(slate);
    for y in 0..32 {
        for x in 0..32 {
            let u = (x % 31) as f32 / 31.0;
            let v = (y % 31) as f32 / 31.0;
            // Les plans fins se plient et s'interrompent dans les grains de la roche.
            let layers = noise(u, v, 6, 1907);
            let relief = noise(u + v, v * 2.0, 7, 1919);
            let pores = noise(u, v, 19, 1931);
            let phase = (5.0 * v - 2.0 * u + (layers - 0.5) * 0.70).rem_euclid(1.0);
            let bevel = if relief > 0.49 && phase < 0.24 {
                if phase < 0.11 { 0.80 } else { 1.11 }
            } else {
                1.0
            };
            let shade_factor =
                (0.88 + layers * 0.22 + relief * 0.14 + (pores - 0.5) * 0.12) * bevel;
            let mut color = shade(slate, shade_factor);
            if pores > 0.69 && relief < 0.56 {
                color = mix(color, quartz, (pores - 0.69) * 1.7);
            }
            canvas.put(x, y, color);
        }
    }
    canvas
}

fn granular(name: &str) -> Canvas {
    let base = match name {
        "sand" => [207, 186, 139],
        "red_sand" => [180, 112, 72],
        "snow" => [224, 236, 237],
        "ice" => [138, 184, 199],
        "gravel" => [126, 123, 119],
        "clay" => [149, 155, 155],
        "mud" => [74, 61, 50],
        "lichen" => [178, 184, 146],
        "terracotta_pale" => [191, 164, 132],
        "terracotta_dark" => [111, 72, 64],
        _ => [168, 108, 79],
    };
    let mut c = Canvas::new(base);
    let seed = seed(name);
    for y in 0..32 {
        for x in 0..32 {
            let (u, v) = ((x % 31) as f32 / 31.0, (y % 31) as f32 / 31.0);
            let n = noise(u, v, 5, seed);
            let ripple =
                (v * 4.0 * std::f32::consts::TAU + n * 3.0 + u * std::f32::consts::TAU).sin();
            let factor = if name == "ice" {
                let line = (u * 3.0 + v * 2.0 + n * 0.18).fract();
                if line < 0.035 {
                    1.30
                } else if line < 0.07 {
                    0.82
                } else {
                    0.91 + n * 0.18
                }
            } else if name == "snow" {
                0.96 + ripple * 0.025 + n * 0.05
            } else {
                0.92 + ripple * 0.045 + noise(u, v, 15, seed + 2) * 0.13
            };
            c.put(x, y, shade(base, factor));
        }
    }
    if name == "sand" || name == "red_sand" || name == "gravel" {
        for i in 0..if name == "gravel" { 65 } else { 24 } {
            let h = hash(i, 2, seed);
            let (x, y) = ((h % 30) as i32, ((h >> 9) % 30) as i32);
            c.put(x, y, shade(base, 0.75));
            c.put((x + 1) % 31, y, shade(base, 1.18));
            if name == "gravel" {
                c.put(x, (y + 1) % 31, shade(base, 0.9));
            }
        }
    }
    c.periodic(true);
    c
}

fn leaves(source: &[Pixel], name: &str) -> Canvas {
    let base = source.iter().find(|p| p[3] > 0).map(|p| rgb(*p)).unwrap();
    let mut c = Canvas::new(shade(base, 0.65));
    for i in 0..38 {
        let h = hash(i, 0, seed(name));
        let (cx, cy) = ((h % 31) as i32, ((h >> 10) % 31) as i32);
        for dy in -3i32..=3 {
            for dx in -4i32..=4 {
                if dx.abs() + (dy + dx / 2).abs() > 4 {
                    continue;
                }
                let x = (cx + dx).rem_euclid(31);
                let y = (cy + dy).rem_euclid(31);
                let f = if dy == -dx / 2 {
                    1.3
                } else if dy < 0 {
                    1.12
                } else {
                    0.85
                };
                c.put(x, y, shade(base, f + (i % 4) as f32 * 0.06));
            }
        }
    }
    // Petites découpes entre les bouquets, conservant le rendu découpé du feuillage.
    for i in 0..10 {
        let h = hash(i, 5, seed(name));
        let (x, y) = ((h % 31) as usize, ((h >> 8) % 31) as usize);
        c.0[x + y * 32] = [0; 4];
        c.0[(x + 1) % 31 + y * 32] = [0; 4];
    }
    c.periodic(true);
    c
}

pub(super) fn draw(source: &[Pixel], name: &str) -> Option<Canvas> {
    Some(match name {
        "grass_top" => turf(),
        "water" => {
            let mut canvas = Canvas::transparent();
            for y in 0..32 {
                for x in 0..32 {
                    let color = crate::textures::water_tone(x as usize, y as usize, 32);
                    canvas.put(x, y, color.map(|c| (c * 255.0).round() as u8));
                }
            }
            canvas
        }
        "dirt" | "coarse_dirt" | "farmland_dry" | "farmland_wet" => earth(name),
        "podzol_top" => {
            let mut c = earth("dirt");
            for i in 0..25 {
                let h = hash(i, 2, 737);
                let (x, y) = ((h % 27) as i32, ((h >> 10) % 27) as i32);
                c.line((x, y), (x + 3, y + 2), [157, 104, 50]);
                c.line((x + 1, y), (x + 4, y + 2), [71, 67, 34]);
            }
            c.periodic(true);
            crate::textures::ground_top_edges(&mut c.0, 32);
            c
        }
        "stone" => stone(),
        "chalk" | "chalk_bricks" | "limestone" | "limestone_bricks" => coast(name),
        "basalt" | "basalt_top" | "basalt_bricks" => basalt(name),
        "pink_sandstone"
        | "pink_sandstone_top"
        | "pink_sandstone_bricks"
        | "blue_slate"
        | "blue_slate_top"
        | "blue_slate_tiles" => strata(name),
        "salt" | "granite" | "granite_bricks" | "petrified_log" | "petrified_log_top" => {
            mineral(name)
        }
        // Le fil couché : le même dessin, tourné d'un quart de tour.
        "petrified_log_h" => {
            let upright = mineral("petrified_log");
            let mut c = Canvas::new([130, 106, 92]);
            for y in 0..32 {
                for x in 0..32 {
                    let [r, g, b, _] = upright.at(y, x);
                    c.put(x, y, [r, g, b]);
                }
            }
            c.periodic(true);
            c
        }
        "cobblestone" | "bedrock" | "deepstone" | "volcanic_rock" | "sandstone"
        | "sandstone_top" | "crypt_brick" => rock(name),
        "sand" | "red_sand" | "snow" | "ice" | "gravel" | "clay" | "mud" | "lichen"
        | "terracotta" | "terracotta_dark" | "terracotta_pale" => granular(name),
        n if n.ends_with("_leaves") => leaves(source, name),
        "cactus_side" => {
            let mut c = Canvas::new([83, 121, 67]);
            for x in 0..32 {
                c.rect(
                    [x, 0, 1, 32],
                    shade(
                        [89, 126, 70],
                        [0.65, 0.8, 1.1, 1.25, 1.0, 0.9, 0.8, 0.65][x as usize % 8],
                    ),
                );
            }
            for (x, y) in [(4, 6), (12, 16), (20, 8), (28, 25)] {
                c.line((x, y), (x + 1, y - 2), [210, 208, 157]);
                c.put(x, y + 1, INK);
            }
            c
        }
        _ => return None,
    })
}
