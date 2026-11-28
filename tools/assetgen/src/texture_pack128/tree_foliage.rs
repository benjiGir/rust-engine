use std::f32::consts::{FRAC_PI_2, PI, TAU};

use crate::textures::texel_hash;

use super::super::{
    Pixel, SIDE,
    tree_paint::{Foliage, LeafShape, Point, offset},
};
use LeafShape::{Birch, Lance, Lobed, Maple, Needle, Oval};

type Color = [f32; 3];

struct Sprig {
    leaf: LeafShape,
    size: Point,
    shade: Color,
    bloom: Option<Color>,
    seed: u64,
}

fn species(name: &str) -> Option<Sprig> {
    let (leaf, size, shade, seed) = match name {
        "oak" => (Lobed, [17., 5.3], [49., 76., 31.], 8781),
        "acacia" => (Oval, [10., 2.9], [78., 97., 42.], 3871),
        "cherry" => (Birch, [15., 4.2], [58., 87., 46.], 8039),
        "blossom" => (Oval, [16., 4.8], [58., 89., 49.], 7943),
        "baobab" => (Oval, [18., 4.4], [67., 90., 41.], 1561),
        "jacaranda" => (Lance, [11., 2.6], [51., 82., 49.], 2109),
        "jungle" => (Oval, [22., 6.5], [42., 81., 49.], 3109),
        "mangrove" => (Oval, [18., 5.3], [48., 88., 46.], 6661),
        "willow" => (Lance, [18., 2.3], [64., 98., 50.], 3329),
        "olive" => (Lance, [14., 2.9], [76., 92., 68.], 7179),
        "bamboo" => (Lance, [24., 3.2], [64., 99., 40.], 1431),
        "palm" => (Lance, [20., 2.5], [53., 92., 51.], 2791),
        "spruce" => (Needle, [9., 0.85], [37., 68., 48.], 6219),
        "pine" => (Needle, [15., 0.70], [48., 76., 46.], 3631),
        "larch" => (Needle, [10., 0.69], [115., 99., 29.], 5219),
        "fir" => (Needle, [10., 0.94], [39., 71., 62.], 7019),
        "redwood" => (Needle, [12., 1.04], [44., 75., 56.], 8939),
        "maple" => (Maple, [21., 9.], [137., 62., 28.], 1069),
        "maple_yellow" => (Maple, [21., 9.], [155., 123., 31.], 1069),
        "maple_gold" => (Maple, [21., 9.], [171., 108., 27.], 1069),
        "maple_red" => (Maple, [21., 9.], [144., 43., 27.], 1069),
        "maple_crimson" => (Maple, [21., 9.], [92., 27., 25.], 1069),
        _ => return None,
    };
    let bloom = match name {
        "cherry" => Some([207., 128., 151.]),
        "blossom" => Some([228., 164., 180.]),
        "jacaranda" => Some([129., 98., 182.]),
        _ => None,
    };
    Some(Sprig {
        leaf,
        size,
        shade,
        bloom,
        seed,
    })
}

pub(super) fn draw(name: &str, grain: &[Pixel]) -> Option<Vec<Pixel>> {
    let paint = |wrap| Foliage {
        pixels: vec![[0; 4]; SIDE * SIDE],
        grain,
        wrap,
    };
    let pixels = match name {
        "leaf_litter_maple" => {
            let mut p = paint(true);
            let maple = species("maple").unwrap();
            for i in 0..21 {
                let at = maple.scatter(i);
                let color = [[155., 83., 37.], [173., 118., 45.], [130., 51., 27.]][i % 3];
                let size = 9. + maple.random(i, 19) * 12.;
                p.blade(
                    at,
                    maple.random(i, 11) * TAU,
                    [size, size * 0.41],
                    color,
                    Maple,
                );
            }
            p.pixels
        }
        "pink_petals" | "jacaranda_petals" => {
            let flower = species(if name == "pink_petals" {
                "cherry"
            } else {
                "jacaranda"
            })
            .unwrap();
            let color = flower.bloom.unwrap();
            let mut p = paint(true);
            for i in 0..36 {
                let at = flower.scatter(i);
                let angle = flower.random(i, 11) * TAU;
                let span = 4. + flower.random(i, 13) * 4.5;
                if i % 4 == 0 {
                    blossom(&mut p, at, angle, span * 0.78, color);
                } else {
                    p.blade(at, angle, [span, span * 0.32], color, Oval);
                }
            }
            p.pixels
        }
        "palm_leaves" | "palm_sapling" => {
            let canopy = name == "palm_leaves";
            let mut p = paint(canopy);
            let palm = species("palm").unwrap();
            if canopy {
                for i in 0..15 {
                    let root = [
                        ((i % 5) as f32 + palm.random(i, 1)) * 25.6,
                        ((i / 5) as f32 + palm.random(i, 2)) * (128. / 3.),
                    ];
                    let angle = palm.random(i, 3) * TAU;
                    palm_frond(&mut p, root, angle, 37. + palm.random(i, 4) * 22., i, &palm);
                    palm_frond(
                        &mut p,
                        root,
                        angle + 1.7,
                        33. + palm.random(i, 7) * 20.,
                        i + 15,
                        &palm,
                    );
                }
            } else {
                p.stem([64., 128.], [64., 68.], 3.8, [131., 107., 72.]);
                for i in 0..7 {
                    let angle = -FRAC_PI_2 + (i as f32 - 3.) * 0.43;
                    palm_frond(
                        &mut p,
                        [64., 69.],
                        angle,
                        43. + palm.random(i, 4) * 12.,
                        i,
                        &palm,
                    );
                }
            }
            p.pixels
        }
        "willow_fronds" | "bamboo_leaves" => {
            let tree = species(if name == "willow_fronds" {
                "willow"
            } else {
                "bamboo"
            })
            .unwrap();
            let mut p = paint(false);
            for i in 0..5 {
                let spread = i as f32 - 2.;
                let (root, angle) = if name == "willow_fronds" {
                    ([64. + spread * 15., 1.], FRAC_PI_2 - spread * 0.083)
                } else {
                    ([64., 95.], -FRAC_PI_2 + spread * 0.57)
                };
                let reach = if name == "willow_fronds" { 112. } else { 62. };
                tree.paint_sprig(&mut p, root, angle, reach - spread.abs() * 7., i, 0.92);
            }
            p.pixels
        }
        _ => {
            let (tree, canopy) = if let Some(kind) = name.strip_suffix("_leaves") {
                (species(kind)?, true)
            } else if let Some(kind) = name.strip_suffix("_sapling") {
                (species(kind)?, false)
            } else if name == "bamboo_shoot" {
                (species("bamboo")?, false)
            } else {
                return None;
            };
            let mut p = paint(canopy);
            if canopy {
                tree.canopy(&mut p);
            } else {
                tree.sapling(&mut p);
            }
            p.pixels
        }
    };
    Some(pixels)
}

impl Sprig {
    fn random(&self, index: usize, stream: usize) -> f32 {
        (texel_hash(index, stream, self.seed) >> 48) as f32 / 65_536.
    }

    fn scatter(&self, i: usize) -> Point {
        [
            self.random(i, 1) * SIDE as f32,
            self.random(i, 2) * SIDE as f32,
        ]
    }

    fn slender(&self) -> bool {
        matches!(self.leaf, Needle | Lance)
    }

    fn paint_sprig(
        &self,
        p: &mut Foliage,
        root: Point,
        angle: f32,
        reach: f32,
        i: usize,
        scale: f32,
    ) {
        let needles = matches!(self.leaf, Needle);
        let count = if needles {
            (reach / 1.25) as usize
        } else if self.slender() {
            (reach / 3.1) as usize
        } else {
            (reach / 4.7) as usize
        };
        p.stem(
            root,
            offset(root, angle, reach),
            1.12 * scale,
            [90., 77., 52.],
        );
        for j in 0..count {
            let k = i * 53 + j;
            let t = (j as f32 + 1.) / count as f32;
            let at = offset(root, angle, reach * t);
            let sign = if j % 2 == 0 { -1. } else { 1. };
            let slope = 0.62 + self.random(k, 5) * 0.64;
            let direction = angle + sign * slope;
            let taper = if needles {
                1.0 - t * 0.42
            } else {
                1.0 - t * 0.23
            };
            let size = (0.75 + self.random(k, 6) * 0.52) * taper * scale;
            let light = self.random(k, 7) * 48. + (scale - 0.78) * 46.;
            let color = std::array::from_fn(|c| self.shade[c] + light * [1., 0.88, 0.56][c]);
            p.blade(at, direction, self.size.map(|v| v * size), color, self.leaf);
            if let Some(bloom) = self.bloom
                && self.random(k, 9) > 0.45
            {
                let center = offset(at, direction, self.size[0] * size * 0.5);
                let tint = bloom.map(|c| c + self.random(k, 8) * 22. - 12.);
                blossom(p, center, direction, 3.1 + self.random(k, 10) * 2., tint);
            }
        }
    }

    fn canopy(&self, p: &mut Foliage) {
        let slender = self.slender();
        let columns = if slender {
            7
        } else if self.size[0] * self.size[1] > 125. {
            5
        } else {
            6
        };
        let rows = if slender { 6 } else { 5 };
        for layer in 0..2 {
            for n in 0..columns * rows {
                let i = layer * rows * columns + n;
                let at = [
                    ((n % columns) as f32 + self.random(i, 1)) * SIDE as f32 / columns as f32,
                    ((n / columns) as f32 + self.random(i, 2)) * SIDE as f32 / rows as f32,
                ];
                let angle = self.random(i, 3) * TAU;
                let reach = if slender { 24. } else { 19. } + self.random(i, 4) * 18.;
                self.paint_sprig(p, at, angle, reach, i, 0.86 + 0.26 * layer as f32);
            }
        }
    }

    fn sapling(&self, p: &mut Foliage) {
        let stem = [130., 102., 71.];
        let top = [65., 12.];
        p.stem([63., 128.], top, 2.7, stem);
        for i in 0..10 {
            let t = i as f32 / 10.;
            let root = [63.4 + 1.6 * t, 104. - 82. * t];
            let turn = if i % 2 == 0 { -1. } else { 1. };
            let spread = if matches!(self.leaf, Needle) {
                1.48
            } else {
                1.13
            };
            let angle = -FRAC_PI_2 + turn * (spread - t * 0.38);
            let reach = (29. + self.random(i, 3) * 12.) * (1. - 0.63 * t);
            self.paint_sprig(p, root, angle, reach, i, 0.98);
        }
    }
}

// Le rachis se courbe vers la pointe, et porte deux rangées de folioles.
fn palm_frond(p: &mut Foliage, root: Point, angle: f32, reach: f32, id: usize, palm: &Sprig) {
    let bend = 0.48 * (palm.random(id, 9) - 0.25);
    let at = |t: f32| offset(root, angle + t * bend, reach * t);
    for step in 0..6 {
        let t = step as f32 / 6.;
        p.stem(at(t), at(t + 1. / 6.), 1.15 - 0.53 * t, [111., 117., 56.]);
    }
    for i in 0..11 {
        let t = (i as f32 + 1.) / 12.;
        let span = (0.58 + 0.42 * (t * PI).sin()) * (1. - 0.59 * t);
        let leaf = reach * (0.39 * span + 0.018 * palm.random(id, i + 21));
        for sign in [-1., 1.] {
            let tint = palm
                .shade
                .map(|c| c + 39. * palm.random(id, i + 11) + 9. * sign);
            p.blade(
                at(t),
                angle + bend * t + sign * (0.89 - t * 0.47),
                [leaf, leaf * 0.11],
                tint,
                Lance,
            );
        }
    }
}

fn blossom(p: &mut Foliage, center: Point, angle: f32, span: f32, color: Color) {
    for i in 0..5 {
        let turn = angle + i as f32 * TAU / 5.;
        let root = offset(center, turn, -0.55);
        let tint = color.map(|c| c - 2.5 * i as f32);
        p.blade(root, turn, [span, span * 0.43], tint, Oval);
    }
    p.blade(
        offset(center, angle, -0.8),
        angle,
        [1.9, 0.82],
        [198., 150., 79.],
        Oval,
    );
}
