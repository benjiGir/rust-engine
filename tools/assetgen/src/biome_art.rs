//! Relief et palette des nouvelles matières de la génération V5.
//! L'échelle des motifs est exprimée en blocs pour garder la même lecture dans les trois packs.

use crate::textures::texel_hash;

#[derive(Clone, Copy)]
enum Surface {
    Sediment,
    Basalt,
    Slate,
    Granite,
    Salt,
    Wood,
    Bark,
    Foliage,
    Flowers,
    Reeds,
    Mud,
    Lichen,
    DryGrass,
}

fn surface(name: &str) -> Option<Surface> {
    use Surface::*;
    let surface = match name {
        "chalk"
        | "chalk_bricks"
        | "limestone"
        | "limestone_bricks"
        | "pink_sandstone"
        | "pink_sandstone_top"
        | "pink_sandstone_bricks" => Sediment,
        "basalt" | "basalt_top" | "basalt_bricks" => Basalt,
        "blue_slate" | "blue_slate_top" | "blue_slate_tiles" => Slate,
        "granite" | "granite_bricks" => Granite,
        "salt" => Salt,
        "mud" => Mud,
        "lichen" | "lichen_tuft" => Lichen,
        "golden_grass" | "golden_grass_top" => DryGrass,
        "bamboo" | "bamboo_top" | "bamboo_shoot" | "reed" | "reed_top" => Reeds,
        "bamboo_leaves" | "willow_fronds" => Foliage,
        "jacaranda_petals" => Flowers,
        _ => {
            let (species, part) = name.split_once('_')?;
            if !matches!(
                species,
                "larch"
                    | "pine"
                    | "willow"
                    | "palm"
                    | "baobab"
                    | "jacaranda"
                    | "mangrove"
                    | "petrified"
            ) {
                return None;
            }
            match part {
                "log" | "log_h" | "roots" => Bark,
                "log_top" | "planks" => Wood,
                "leaves" | "sapling" => Foliage,
                _ => return None,
            }
        }
    };
    Some(surface)
}

pub fn covers(name: &str) -> bool {
    surface(name).is_some()
}

/// Bruit interpolé sur une grille bouclée, de -1 à 1. Les fissures et les taches des
/// roches traversent les bords sans former un quadrillage de blocs.
fn field(x: f32, y: f32, nx: usize, ny: usize, seed: u64) -> f32 {
    let (x, y) = (x * nx as f32, y * ny as f32);
    let smooth = |t: f32| t * t * (3. - 2. * t);
    let (u, v) = (smooth(x.fract()), smooth(y.fract()));
    let (ix, iy) = (x as usize, y as usize);
    let at = |dx, dy| (texel_hash((ix + dx) % nx, (iy + dy) % ny, seed) % 1024) as f32 / 511.5 - 1.;
    let mix = |a, b, t| a + (b - a) * t;
    mix(mix(at(0, 0), at(1, 0), u), mix(at(0, 1), at(1, 1), u), v)
}

/// Affine le relief des tuiles natives sans modifier leur silhouette ou leur transparence.
pub fn finish(name: &str, pixels: &mut [[u8; 4]], side: usize) {
    use Surface::*;
    let Some(surface) = surface(name) else {
        return;
    };
    for (i, p) in pixels.iter_mut().enumerate().filter(|(_, p)| p[3] != 0) {
        let (px, py) = (i % side, i / side);
        let (x, y) = if name.ends_with("_log_h") {
            (py, side - 1 - px)
        } else {
            (px, py)
        };
        let (x, y) = (
            (x as f32 + 0.5) / side as f32,
            (y as f32 + 0.5) / side as f32,
        );
        let broad = field(x, y, 4, 4, 781);
        let fine = field(x, y, 12, 12, 733);
        let grain = field(x, y, side / 2, side / 2, 912);
        let step = |value: f32| (value * 9.).round() / 9.;
        let band = |count: f32, warp: f32| ((y * count + broad * warp).rem_euclid(1.) - 0.5).abs();
        let (relief, warm) = match surface {
            Sediment => {
                let seam = band(5., 0.24);
                let ledge = if seam < 0.06 {
                    -0.07
                } else if seam < 0.14 {
                    0.035
                } else {
                    0.
                };
                (broad * 0.10 + fine * 0.06 + ledge, 0.7)
            }
            Basalt => (field(x, y, 8, 3, 857) * 0.14 + fine * 0.10, -0.8),
            Slate => {
                let flake = if band(7., 0.37) < 0.11 { -0.095 } else { 0. };
                (broad * 0.12 + fine * 0.09 + flake, -1.)
            }
            Granite => (broad * 0.12 + step(fine) * 0.14 + grain * 0.06, 0.55),
            Salt => (
                step(broad) * 0.09 + step(fine) * 0.11 + grain.max(0.) * 0.075,
                -0.35,
            ),
            Wood => (field(x, y, 10, 4, 662) * 0.10 + fine * 0.06, 0.55),
            Bark => (field(x, y, 12, 4, 892) * 0.17 + broad * 0.07, 0.25),
            Foliage => (step(broad) * 0.14 + step(fine) * 0.08, 0.35),
            Flowers => (step(fine) * 0.13 + (0.5 - y) * 0.04, 0.15),
            Reeds => (field(x, y, 10, 4, 414) * 0.13 + fine * 0.06, 0.45),
            Mud => (broad * 0.14 + fine * 0.08 + grain.max(0.) * 0.05, -0.3),
            Lichen => (step(broad) * 0.15 + step(fine) * 0.12, -0.45),
            DryGrass => (step(broad) * 0.13 + fine * 0.07, 0.9),
        };
        let gray = 0.25 * p[0] as f32 + 0.6 * p[1] as f32 + 0.15 * p[2] as f32;
        let temperature = (step(broad) * 0.6 + relief * 2.0 + warm * 0.44) * 9.;
        for (c, tint) in [1., 0.24, -1.].into_iter().enumerate() {
            let value = p[c] as f32 * 0.965 + gray * 0.035;
            p[c] = (value * (1. + relief) + temperature * tint)
                .round()
                .clamp(0., 255.) as u8;
        }
    }
}
