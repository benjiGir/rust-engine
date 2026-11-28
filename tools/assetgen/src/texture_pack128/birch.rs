use std::{f32::consts::TAU, path::Path};

use anyhow::Result;

use super::{
    Pixel, SIDE,
    material::{Scan, rgba},
    tree_paint::{Foliage, luma, offset},
};
use crate::textures::texel_hash;

pub(super) struct Birch {
    scan: Scan,
    bark: Vec<Pixel>,
    wood: Vec<Pixel>,
    leaf: Vec<Pixel>,
}

impl Birch {
    pub(super) fn load(path: &Path) -> Result<Self> {
        let scan = Scan::read(path, 2)?;
        let bark = scan
            .tile(0)
            .into_iter()
            .map(|pixel| {
                let value = luma(pixel);
                let shade = (value - 200.) * if value < 200. { 0.98 } else { 0.55 };
                rgba([227. + shade, 224. + shade, 216. + shade], 255)
            })
            .collect();
        let wood = scan.tile(2);
        let leaf = scan.tile(3);
        Ok(Self {
            scan,
            bark,
            wood,
            leaf,
        })
    }

    pub(super) fn draw(&self, name: &str) -> Option<Vec<Pixel>> {
        Some(match name {
            "birch_log" => self.bark.clone(),
            "birch_log_h" => (0..SIDE * SIDE)
                .map(|i| self.bark[i / SIDE + (SIDE - 1 - i % SIDE) * SIDE])
                .collect(),
            "birch_log_top" => self.end_grain(),
            "birch_planks" => self.planks(),
            "birch_leaves" => self.canopy(),
            "birch_sapling" => self.sapling(),
            "leaf_litter_birch" => self.litter(),
            _ => return None,
        })
    }

    fn end_grain(&self) -> Vec<Pixel> {
        (0..SIDE * SIDE)
            .map(|i| {
                let (x, y) = (i % SIDE, i / SIDE);
                let edge = x.min(y).min(SIDE - 1 - x).min(SIDE - 1 - y);
                let bark = self.bark[i];
                let border = 2 + usize::from(luma(bark) < 211.);
                if edge < border {
                    return bark;
                }
                if edge == border {
                    return rgba([133., 110., 84.], 255);
                }
                let unit = |p| (p as f32 + 0.5) / SIDE as f32;
                // La moelle du scan est décentrée. Recadrer autour d'elle conserve
                // les cernes au milieu de la bûche et garde leur courbure naturelle.
                let scan = self
                    .scan
                    .sample(1, 0.67 + 0.38 * unit(x), 0.25 + 0.38 * unit(y));
                let fiber = (luma(scan) - 180.) * 0.72;
                rgba([210. + fiber, 184. + fiber, 145. + fiber], 255)
            })
            .collect()
    }

    fn planks(&self) -> Vec<Pixel> {
        (0..SIDE * SIDE)
            .map(|i| {
                let (x, y) = (i % SIDE, i / SIDE);
                let row = y / 32;
                let joint = (x + [17, 78, 43, 104][row]) % SIDE;
                let board = self.wood[(x + row * 27) % SIDE + SIDE * y];
                let fiber = (luma(board) - 189.) * 0.55;
                let bevel = match (y % 32, joint) {
                    (0, _) | (_, 0) => -66.,
                    (1, _) | (_, 1) => -19.,
                    (31, _) | (_, 127) => 15.,
                    _ => 0.,
                };
                let tone =
                    fiber + bevel + [3., -6., 6., -1.][row] + (joint as f32 / 128. - 0.5) * 6.;
                rgba([211. + tone, 190. + tone, 155. + tone], 255)
            })
            .collect()
    }

    fn foliage(&self) -> Foliage<'_> {
        Foliage {
            pixels: vec![[0; 4]; SIDE * SIDE],
            grain: &self.leaf,
            wrap: true,
        }
    }

    fn canopy(&self) -> Vec<Pixel> {
        let mut paint = self.foliage();
        for layer in 0..2 {
            for n in 0..24 {
                let i = layer * 24 + n;
                let root = [
                    (n % 6) as f32 * (SIDE as f32 / 6.) + random(i, 0) * 27.,
                    (n / 6) as f32 * 32. + random(i, 1) * 31.,
                ];
                let angle = random(i, 2) * TAU;
                let reach = 18. + random(i, 3) * 12.;
                paint.stem(root, offset(root, angle, reach), 0.8, [80., 82., 53.]);
                for j in 0..6 {
                    let k = i * 6 + j;
                    let start = offset(root, angle, reach * (j as f32 + 1.) / 6.);
                    let turn = if j % 2 == 0 { -1. } else { 1. };
                    let direction = angle + turn * (0.45 + random(k, 4) * 0.9);
                    let length = 11.5 + random(k, 5) * 9.;
                    let light = layer as f32 * 24. + random(k, 6) * 43.;
                    paint.leaf(
                        start,
                        direction,
                        [length, length * 0.28],
                        [57. + light, 86. + light, 36. + light * 0.62],
                    );
                }
            }
        }
        paint.pixels
    }

    fn sapling(&self) -> Vec<Pixel> {
        let mut paint = self.foliage();
        let bark = [151., 126., 100.];
        let base = [63., 128.];
        let top = [67., 21.];
        paint.stem(base, top, 2.7, bark);
        for i in 0..9 {
            let t = i as f32 / 9.;
            let root = [64. + 4. * t, 98. - 77. * t];
            let direction = -1.57 + if i % 2 == 0 { -1. } else { 1. } * (0.71 + 0.56 * (1. - t));
            let reach = (30. + random(i, 8) * 13.) * (1. - 0.61 * t);
            paint.stem(root, offset(root, direction, reach), 1.45, bark);
            for j in 0..4 {
                let start = offset(root, direction, reach * (0.32 + j as f32 * 0.225));
                let angle = direction + if j % 2 == 0 { -0.66 } else { 0.57 };
                let light = random(i * 4 + j, 9) * 46.;
                paint.leaf(
                    start,
                    angle,
                    [12. + random(i * 4 + j, 12) * 7., 4.5],
                    [81. + light, 116. + light, 43. + light * 0.54],
                );
            }
        }
        paint.pixels
    }

    fn litter(&self) -> Vec<Pixel> {
        let mut paint = self.foliage();
        for i in 0..29 {
            let root = [random(i, 14) * SIDE as f32, random(i, 15) * SIDE as f32];
            let angle = random(i, 16) * TAU;
            let length = 9. + 13. * random(i, 17);
            let color = match i % 3 {
                0 => [151., 106., 59.],
                1 => [181., 145., 68.],
                _ => [122., 126., 62.],
            };
            paint.stem(offset(root, angle, -3.2), root, 0.55, [109., 81., 53.]);
            paint.leaf(root, angle, [length, length * 0.26], color);
        }
        paint.pixels
    }
}

fn random(index: usize, stream: usize) -> f32 {
    (texel_hash(index, stream, 14_603) >> 48) as f32 / 65_536.
}
