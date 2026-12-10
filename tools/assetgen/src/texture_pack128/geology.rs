//! Roches évaluées sur la grille 128, avec un relief et un grain propres à chaque matière.
use std::f32::consts::TAU;

use super::{
    Pixel, SIDE,
    material::{Atlas, Surface, rgba},
};
use crate::textures::{periodic_noise, texel_hash};

fn noise(u: f32, v: f32, frequency: i32, seed: u64) -> f32 {
    periodic_noise(
        u.rem_euclid(1.0) * frequency as f32,
        v.rem_euclid(1.0) * frequency as f32,
        frequency,
        seed,
    )
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t.clamp(0.0, 1.0))
}

struct Grain {
    distance: f32,
    joint: f32,
    dx: f32,
    dy: f32,
    id: u64,
}

/// Cellules périodiques : les grains minéraux et les cassures passent d'une tuile à l'autre.
fn grain(u: f32, v: f32, frequency: i32, seed: u64) -> Grain {
    let (u, v) = (
        u.rem_euclid(1.0) * frequency as f32,
        v.rem_euclid(1.0) * frequency as f32,
    );
    let (ix, iy) = (u.floor() as i32, v.floor() as i32);
    let mut result = Grain {
        distance: f32::MAX,
        joint: 0.0,
        dx: 0.0,
        dy: 0.0,
        id: 0,
    };
    let mut second = f32::MAX;
    for y in iy - 1..=iy + 1 {
        for x in ix - 1..=ix + 1 {
            let id = texel_hash(
                x.rem_euclid(frequency) as usize,
                y.rem_euclid(frequency) as usize,
                seed,
            );
            let dx = u - x as f32 - 0.18 - (id & 255) as f32 / 400.0;
            let dy = v - y as f32 - 0.18 - ((id >> 8) & 255) as f32 / 400.0;
            let distance = dx * dx + dy * dy;
            if distance < result.distance {
                second = result.distance;
                result = Grain {
                    distance,
                    joint: 0.0,
                    dx,
                    dy,
                    id,
                };
            } else {
                second = second.min(distance);
            }
        }
    }
    result.joint = second.sqrt() - result.distance.sqrt();
    result.distance = result.distance.sqrt();
    result
}

fn family(name: &str) -> Option<(&str, [f32; 3])> {
    Some(match name {
        "stone" | "cobblestone" | "mossy_cobblestone" => ("stone", [132.0, 132.0, 127.0]),
        "deepstone" | "bedrock" => ("slate", [68.0, 72.0, 75.0]),
        "volcanic_rock" => ("volcanic", [55.0, 55.0, 53.0]),
        "ash" => ("ash", [157.0, 154.0, 148.0]),
        "basalt" | "basalt_top" | "basalt_bricks" => ("basalt", [69.0, 74.0, 77.0]),
        "blue_slate" | "blue_slate_top" | "blue_slate_tiles" => ("slate", [85.0, 99.0, 111.0]),
        "granite" | "granite_bricks" => ("granite", [156.0, 139.0, 129.0]),
        "chalk" | "chalk_bricks" => ("chalk", [222.0, 218.0, 205.0]),
        "limestone" | "limestone_bricks" => ("limestone", [185.0, 174.0, 146.0]),
        "sandstone" | "sandstone_top" => ("sandstone", [202.0, 183.0, 141.0]),
        "pink_sandstone" | "pink_sandstone_top" | "pink_sandstone_bricks" => {
            ("sandstone", [189.0, 137.0, 112.0])
        }
        "petrified_log" | "petrified_log_h" | "petrified_log_top" => {
            ("petrified", [151.0, 118.0, 86.0])
        }
        "terracotta" => ("sandstone", [173.0, 108.0, 75.0]),
        "terracotta_pale" => ("sandstone", [208.0, 166.0, 129.0]),
        "terracotta_dark" => ("sandstone", [117.0, 79.0, 62.0]),
        _ => return None,
    })
}

pub(super) fn draw(name: &str, atlas: &Atlas) -> Option<Vec<Pixel>> {
    if let Some(pixels) = super::soils::draw(name, atlas) {
        return Some(pixels);
    }
    if name == "crystal_cluster" {
        return Some(crystal_cluster());
    }
    let (family, base) = family(name)?;
    let masonry = matches!(name, "cobblestone" | "mossy_cobblestone")
        || name.ends_with("_bricks")
        || name.ends_with("_tiles");
    let seed = family.bytes().fold(5821u64, |s, b| {
        s.wrapping_mul(31).wrapping_add(u64::from(b))
    });
    Some(
        (0..SIDE * SIDE)
            .map(|i| {
                let (x, y) = (i % SIDE, i / SIDE);
                let (u, v) = (x as f32 / (SIDE - 1) as f32, y as f32 / (SIDE - 1) as f32);
                let broad = noise(u, v, 4, seed);
                let medium = noise(u, v, 17, seed + 1);
                let fine = noise(u, v, 53, seed + 2);
                let dust =
                    (texel_hash(x % (SIDE - 1), y % (SIDE - 1), seed + 3) & 255) as f32 / 255.0;
                let warp = (broad - 0.5) * 0.045;
                let mut color = base;
                let mut light =
                    0.93 + (broad - 0.5) * 0.20 + (medium - 0.5) * 0.12 + (fine - 0.5) * 0.10;
                match family {
                    "volcanic" => {
                        let plates = grain(u + warp, v - warp, 5, seed + 5);
                        let cracks = (plates.joint / 0.035).clamp(0.0, 1.0);
                        let pores = grain(u, v, 27, seed + 6);
                        let radius = 0.08 + ((pores.id >> 20) & 31) as f32 * 0.004;
                        let pit = (1.0 - pores.distance / radius).clamp(0.0, 1.0);
                        light = (0.90 + broad * 0.20 + (fine - 0.5) * 0.16)
                            * (0.60 + cracks * 0.40)
                            - pit * 0.42
                            + (pores.dy - pores.dx) * pit * 0.16;
                        light += (plates.distance * 48.0 + broad * 2.0).sin() * 0.035
                            + (0.5 - plates.dx - plates.dy) * 0.09;
                    }
                    "ash" => {
                        // Des rides diffuses et des particules fines dans une poudre mate.
                        let drift = (TAU * (v * 3.0 + (broad - 0.5) * 0.24)).sin();
                        light = 0.96
                            + drift * 0.035
                            + (medium - 0.5) * 0.07
                            + (fine - 0.5) * 0.09
                            + (dust - 0.5) * 0.07;
                        if dust < 0.012 && medium > 0.60 {
                            light *= 0.63;
                        }
                    }
                    "granite" => {
                        let crystal = grain(u, v, 30, seed + 5);
                        color = match crystal.id % 10 {
                            0..=1 => [76.0, 76.0, 73.0],
                            2..=4 => [201.0, 194.0, 179.0],
                            5..=7 => [177.0, 149.0, 131.0],
                            _ => [143.0, 139.0, 129.0],
                        };
                        light = 0.98 + (fine - 0.5) * 0.13 - crystal.dy * 0.10 + crystal.dx * 0.05;
                    }
                    "slate" => {
                        let layer = (v * 11.0 + u + warp * 7.0).rem_euclid(1.0);
                        light += (layer / 0.12).clamp(0.0, 1.0) * 0.10 - 0.09;
                    }
                    "basalt" => {
                        let column = if name == "basalt_top" {
                            grain(u, v, 4, seed + 5).joint
                        } else {
                            let line = (u * 5.0 + (medium - 0.5) * 0.14).rem_euclid(1.0);
                            line.min(1.0 - line)
                        };
                        light *= 0.70 + (column / 0.045).clamp(0.0, 1.0) * 0.30;
                    }
                    "sandstone" | "limestone" | "chalk" => {
                        let strata = (TAU * (v * 6.0 + (broad - 0.5) * 0.25)).sin();
                        light += strata * if family == "chalk" { 0.015 } else { 0.04 };
                        if family == "sandstone" {
                            // Lits de sédiments de largeurs inégales, plus ocre ou plus pâles,
                            // avec des grains de quartz épars.
                            let bed = noise(u * 0.02, v + (medium - 0.5) * 0.03, 11, seed + 8);
                            color = mix(color, [172.0, 128.0, 82.0], (bed - 0.5) * 1.3);
                            light += (TAU * (v * 17.0 + broad * 0.6)).sin() * 0.025;
                            if dust > 0.96 {
                                light *= 1.10;
                            } else if dust < 0.03 {
                                light *= 0.93;
                            }
                        }
                        if family == "limestone" {
                            let fossil = grain(u, v, 19, seed + 5);
                            light -= (1.0 - fossil.distance / 0.13).max(0.0) * 0.10;
                        }
                    }
                    "petrified" => {
                        let (a, b) = if name == "petrified_log_h" {
                            (v, u)
                        } else {
                            (u, v)
                        };
                        let band = if name.ends_with("_top") {
                            ((a - 0.5).hypot(b - 0.5) + warp) * 25.0
                        } else {
                            a * 16.0 + (TAU * b * 2.0).sin() * 0.3 + broad
                        };
                        let layer = band.rem_euclid(1.0);
                        color = mix([111.0, 86.0, 65.0], [195.0, 160.0, 113.0], layer);
                        light *= 0.86 + (layer / 0.10).clamp(0.0, 1.0) * 0.14;
                    }
                    _ => {
                        let fracture = grain(u + warp, v - warp, 4, seed + 5);
                        light -= (1.0 - fracture.joint / 0.018).clamp(0.0, 1.0) * 0.22;
                        if family == "stone" {
                            // Fissures secondaires, plages plus claires ou rouillées,
                            // veines de quartz et éclats de mica.
                            let small = grain(u - warp, v + warp, 9, seed + 9);
                            let hairline = (1.0 - small.joint / 0.010).clamp(0.0, 1.0);
                            light -= hairline
                                * 0.10
                                * (noise(u, v, 5, seed + 10) - 0.30).clamp(0.0, 1.0);
                            color = mix(
                                color,
                                [150.0, 133.0, 112.0],
                                (noise(u, v, 3, seed + 11) - 0.58).clamp(0.0, 0.3) * 0.8,
                            );
                            let vein = (noise(u, v, 6, seed + 12) - 0.5).abs();
                            if vein < 0.012 && noise(u, v, 3, seed + 13) > 0.55 {
                                light += 0.10;
                            }
                            if dust > 0.985 {
                                light *= 1.22;
                            } else if dust < 0.012 {
                                light *= 0.72;
                            }
                        }
                    }
                }
                if masonry {
                    let joint = if name.contains("cobblestone") {
                        grain(u + warp, v - warp, 4, seed + 40).joint * 0.25
                    } else {
                        let row = (v * 4.0).floor();
                        let a = (u * 2.0 + row * 0.5).rem_euclid(1.0);
                        let b = (v * 4.0).rem_euclid(1.0);
                        (a.min(1.0 - a) * 0.5).min(b.min(1.0 - b) * 0.25)
                    };
                    let width = if name.contains("cobblestone") {
                        0.027
                    } else {
                        0.012
                    };
                    let bevel = (joint / width).clamp(0.0, 1.0);
                    light *= 0.52 + bevel * 0.48;
                    if (0.012..0.021).contains(&joint) {
                        light += 0.06;
                    }
                }
                if name == "mossy_cobblestone" {
                    let moss = ((noise(u, v, 9, seed + 60) - 0.54) * 5.0).clamp(0.0, 0.85);
                    color = mix(color, [75.0, 91.0, 48.0], moss);
                }
                let pixel = rgba(color.map(|c| c * light), 255);
                let (surface, amount) = match family {
                    "ash" => (Surface::Stone, 0.0),
                    "volcanic" | "basalt" | "slate" => (Surface::Slate, 0.30),
                    "chalk" | "limestone" => (Surface::Calcite, 0.24),
                    "sandstone" => (Surface::Sand, 0.32),
                    _ => (Surface::Stone, 0.44),
                };
                atlas.detail(pixel, surface, x, y, amount)
            })
            .collect(),
    )
}

fn crystal_cluster() -> Vec<Pixel> {
    let mut pixels = vec![[0; 4]; SIDE * SIDE];
    for (tip, root, width) in [
        ([18.0, 58.0], [42.0, 120.0], 11.0),
        ([103.0, 35.0], [80.0, 119.0], 13.0),
        ([61.0, 13.0], [67.0, 123.0], 17.0),
        ([39.0, 60.0], [47.0, 124.0], 13.0),
        ([85.0, 70.0], [82.0, 125.0], 11.0),
    ] {
        let dx: f32 = root[0] - tip[0];
        let dy: f32 = root[1] - tip[1];
        let length = dx.hypot(dy);
        for y in 0..SIDE {
            for x in 0..SIDE {
                let (u, v) = (x as f32 + 0.5 - tip[0], y as f32 + 0.5 - tip[1]);
                let along = (u * dx + v * dy) / (length * length);
                let across = (u * dy - v * dx) / length;
                let span = width * (along / 0.15).clamp(0.0, 1.0);
                if !(0.0..1.0).contains(&along) || across.abs() >= span {
                    continue;
                }
                let face = across / width;
                let mut color = if along < 0.15 {
                    mix(
                        [198.0, 172.0, 218.0],
                        [133.0, 98.0, 164.0],
                        face * 0.5 + 0.5,
                    )
                } else if face < -0.30 {
                    [123.0, 89.0, 157.0]
                } else if face < 0.25 {
                    [176.0, 145.0, 204.0]
                } else {
                    [91.0, 62.0, 124.0]
                };
                let light = 1.08 - along * 0.25 + (across * 1.7 + along * 8.0).sin() * 0.025;
                color = color.map(|c| c * light);
                if span - across.abs() < 0.7 || (face + 0.30).abs() < 0.035 {
                    color = mix(color, [225.0, 207.0, 238.0], 0.50);
                }
                pixels[x + y * SIDE] = rgba(color, 255);
            }
        }
    }
    pixels
}
