use std::{f32::consts::TAU, path::Path};

use anyhow::Result;

use super::{
    Pixel, SIDE,
    material::{Scan, rgba},
    tree_paint::luma,
};

#[path = "tree_foliage.rs"]
mod foliage;

pub(super) struct Trees {
    bark: [Vec<Pixel>; 15],
    grain: [Vec<Pixel>; 2],
    leaves: Vec<Pixel>,
}

struct Wood {
    bark: [f32; 3],
    finished: [f32; 3],
    rings: f32,
    contrast: f32,
}

// L'ordre des écorces suit les deux planches de scans.
const WOODS: [Wood; 15] = [
    Wood {
        bark: [106., 88., 69.],
        finished: [169., 130., 85.],
        rings: 21.,
        contrast: 1.00,
    }, // chêne
    Wood {
        bark: [112., 103., 91.],
        finished: [181., 111., 65.],
        rings: 17.,
        contrast: 0.94,
    }, // acacia
    Wood {
        bark: [112., 77., 64.],
        finished: [188., 133., 111.],
        rings: 26.,
        contrast: 0.90,
    }, // cerisier
    Wood {
        bark: [147., 128., 105.],
        finished: [179., 143., 110.],
        rings: 13.,
        contrast: 0.85,
    }, // baobab
    Wood {
        bark: [133., 125., 113.],
        finished: [188., 151., 112.],
        rings: 24.,
        contrast: 0.99,
    }, // jacaranda
    Wood {
        bark: [97., 77., 58.],
        finished: [172., 117., 78.],
        rings: 15.,
        contrast: 1.06,
    }, // bois tropical
    Wood {
        bark: [105., 76., 62.],
        finished: [156., 99., 76.],
        rings: 19.,
        contrast: 0.94,
    }, // palétuvier
    Wood {
        bark: [103., 100., 76.],
        finished: [183., 157., 112.],
        rings: 12.,
        contrast: 0.96,
    }, // saule
    Wood {
        bark: [143., 120., 91.],
        finished: [164., 119., 77.],
        rings: 0.,
        contrast: 0.87,
    }, // palmier
    Wood {
        bark: [91., 75., 64.],
        finished: [149., 114., 78.],
        rings: 29.,
        contrast: 0.96,
    }, // épicéa
    Wood {
        bark: [131., 93., 67.],
        finished: [188., 149., 102.],
        rings: 22.,
        contrast: 1.02,
    }, // pin
    Wood {
        bark: [116., 82., 64.],
        finished: [177., 122., 78.],
        rings: 26.,
        contrast: 1.09,
    }, // mélèze
    Wood {
        bark: [122., 74., 51.],
        finished: [155., 93., 64.],
        rings: 30.,
        contrast: 0.95,
    }, // séquoia
    Wood {
        bark: [124., 116., 110.],
        finished: [126., 108., 91.],
        rings: 23.,
        contrast: 1.04,
    }, // bois pétrifié
    Wood {
        bark: [126., 139., 72.],
        finished: [183., 165., 97.],
        rings: 0.,
        contrast: 0.76,
    }, // bambou
];

impl Trees {
    pub(super) fn load(art: &Path) -> Result<Self> {
        let broadleaf = Scan::read(&art.join("arbres-feuillus-128.png"), 3)?;
        let conifer = Scan::read(&art.join("arbres-coniferes-128.png"), 3)?;
        let bark = std::array::from_fn(|i| {
            let (scan, slot) = if i < 9 {
                (&broadleaf, i)
            } else {
                (&conifer, i - 9)
            };
            let pixels = scan.tile(slot);
            let average = mean(&pixels);
            let wood = &WOODS[i];
            pixels
                .into_iter()
                .map(|p| {
                    let relief = (luma(p) - average) * wood.contrast;
                    let rgb = std::array::from_fn(|c| {
                        wood.bark[c] + relief + (f32::from(p[c]) - luma(p)) * 0.18
                    });
                    rgba(rgb, 255)
                })
                .collect()
        });
        Ok(Self {
            bark,
            grain: [conifer.tile(6), conifer.tile(7)],
            leaves: conifer.tile(8),
        })
    }

    pub(super) fn draw(&self, name: &str, source: &[Pixel], native: usize) -> Option<Vec<Pixel>> {
        if let Some(pixels) = foliage::draw(name, &self.leaves) {
            return Some(pixels);
        }
        let (species, part) = name.split_once('_').unwrap_or((name, "log"));
        let i = match species {
            "oak" => 0,
            "acacia" => 1,
            "cherry" => 2,
            "baobab" => 3,
            "jacaranda" => 4,
            "jungle" => 5,
            "mangrove" => 6,
            "willow" => 7,
            "palm" => 8,
            "spruce" => 9,
            "pine" => 10,
            "larch" => 11,
            "redwood" => 12,
            "petrified" => 13,
            "bamboo" => 14,
            _ => return None,
        };
        let bark = &self.bark[i];
        Some(match part {
            "log" => bark.clone(),
            "log_h" => (0..SIDE * SIDE)
                .map(|p| bark[p / SIDE + (SIDE - 1 - p % SIDE) * SIDE])
                .collect(),
            "log_top" | "top" => self.end_grain(i),
            "planks" => self.planks(i),
            "roots" if species == "mangrove" => {
                // La silhouette ajourée reste raccord avec les autres faces du bloc.
                bark.iter()
                    .enumerate()
                    .map(|(p, &pixel)| {
                        let base =
                            super::material::source_pixel(source, native, p % SIDE, p / SIDE);
                        if base[3] == 0 {
                            [0; 4]
                        } else {
                            rgba(
                                std::array::from_fn(|c| {
                                    f32::from(pixel[c]) * 0.78 + f32::from(base[c]) * 0.22
                                }),
                                base[3],
                            )
                        }
                    })
                    .collect()
            }
            _ => return None,
        })
    }

    fn planks(&self, i: usize) -> Vec<Pixel> {
        let wood = &WOODS[i];
        let scan = &self.grain[usize::from(matches!(i, 2..=4 | 7 | 9..=12))];
        let center = mean(scan);
        let offset = (i * 37) % SIDE;
        (0..SIDE * SIDE)
            .map(|p| {
                let (x, y) = (p % SIDE, p / SIDE);
                let row = y / 32;
                let ox = (x + offset + row * 29) % SIDE;
                let oy = (y + i * 17 + row * 9) % SIDE;
                let joint = (x + [13, 81, 39, 101][row] + offset) % SIDE;
                let fiber = (luma(scan[ox + oy * SIDE]) - center) * 0.67;
                let bevel = match (y % 32, joint) {
                    (0, _) | (_, 0) => -46.,
                    (1, _) | (_, 1) => -12.,
                    (31, _) | (_, 127) => 10.,
                    _ => 0.,
                };
                let board_tone = [3., -6., 8., -2.][row] + (joint as f32 / SIDE as f32 - 0.5) * 7.;
                rgba(wood.finished.map(|c| c + fiber + bevel + board_tone), 255)
            })
            .collect()
    }

    fn end_grain(&self, i: usize) -> Vec<Pixel> {
        let wood = &WOODS[i];
        let grain = &self.grain[usize::from(matches!(i, 2..=4 | 7 | 9..=12))];
        let center = mean(grain);
        let seed = 13_801 + i as u64 * 619;
        (0..SIDE * SIDE)
            .map(|p| {
                let (x, y) = (p % SIDE, p / SIDE);
                let (u, v) = (unit(x), unit(y));
                let (dx, dy) = (u - 0.49 - (i % 4) as f32 * 0.016, v - 0.52);
                let r = dx.hypot(dy);
                let a = dy.atan2(dx);
                let edge = u.min(v).min(1. - u).min(1. - v);
                let grain = (luma(grain[p]) - center) * 0.22;
                if i == 14 {
                    // Le chaume est creux à l'intérieur de sa paroi ligneuse.
                    let wall = ((r - 0.33) * 45. + 0.5).clamp(0., 1.);
                    let skin = ((r - 0.45) * 46.).clamp(0., 1.) * 30.;
                    return rgba(
                        wood.finished
                            .map(|c| c * (0.33 + wall * 0.67) + grain - skin),
                        255,
                    );
                }
                let rind = 0.022 + 0.013 * noise(u, v, 9, seed);
                if edge < rind {
                    return self.bark[i][p];
                }
                if edge < rind + 0.011 {
                    return rgba(wood.finished.map(|c| c * 0.76 + grain), 255);
                }
                let pale = (r * 1.9).clamp(0., 1.);
                let figure = if i == 8 {
                    // Le palmier présente des faisceaux de fibres au lieu de cernes.
                    let spot = noise(u, v, 51, seed).powi(5) * (35. + 32. * pale);
                    -spot + 8. * (1. - pale)
                } else {
                    let wave = noise(u, v, 4, seed);
                    let ring = (r * wood.rings
                        + wave * 0.48
                        + (a * (3 + i % 4) as f32 + i as f32).sin() * r * 0.62
                        + (r * 15.).sin() * 0.14)
                        .rem_euclid(1.);
                    let latewood = 30. * (-((ring - 0.20) / 0.145).powi(2)).exp();
                    let angle = (a / TAU + 1.).rem_euclid(1.);
                    let split =
                        if (angle * 3. + wave * 0.018).fract() < 0.009 && r > 0.32 + wave * 0.09 {
                            28.
                        } else {
                            0.
                        };
                    8. + pale * 19. + (wave - 0.5) * 14. - latewood - split
                };
                let minerals = if i == 13 {
                    30. * (noise(u, v, 8, seed + 15) - 0.5)
                } else {
                    0.
                };
                rgba(
                    std::array::from_fn(|c| {
                        wood.finished[c] + figure + grain + minerals * [1.2, 0.3, -0.6][c]
                    }),
                    255,
                )
            })
            .collect()
    }
}

fn mean(pixels: &[Pixel]) -> f32 {
    pixels.iter().copied().map(luma).sum::<f32>() / pixels.len() as f32
}

fn unit(p: usize) -> f32 {
    (p as f32 + 0.5) / SIDE as f32
}

fn noise(u: f32, v: f32, frequency: i32, seed: u64) -> f32 {
    let f = frequency as f32;
    crate::textures::periodic_noise(u * f, v * f, frequency, seed)
}
