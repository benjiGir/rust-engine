use std::{fs::File, io::BufReader, path::Path};

use anyhow::{Context, Result, ensure};

use super::{Pixel, SIDE};

/// Ordre des échantillons de l'atlas, de gauche à droite et de haut en bas.
#[derive(Clone, Copy)]
pub(super) enum Surface {
    Stone,
    Masonry,
    Earth,
    Grass,
    Moss,
    Sand,
    Timber,
    Bark,
    Leaves,
    Iron,
    Copper,
    Weave,
    Calcite,
    Slate,
    Pewter,
    Clay,
}

struct Tile {
    pixels: Vec<Pixel>,
    mean: [f32; 3],
    relief: Vec<f32>,
}

pub(super) struct Atlas {
    tiles: [Tile; 16],
}

impl Atlas {
    pub(super) fn load(path: &Path) -> Result<Self> {
        let scan = Scan::read(path, 4)?;
        let tiles = std::array::from_fn(|tile| {
            let pixels = scan.tile(tile);
            let mean = mean(&pixels);
            let luminance =
                |x: usize, y: usize| luminance(pixels[x % SIDE + y % SIDE * SIDE].map(f32::from));
            let relief = (0..SIDE * SIDE)
                .map(|i| {
                    let (x, y) = (i % SIDE, i / SIDE);
                    let nearby = luminance(x + SIDE - 3, y)
                        + luminance(x + 3, y)
                        + luminance(x, y + SIDE - 3)
                        + luminance(x, y + 3);
                    (luminance(x, y) - nearby * 0.25).clamp(-24.0, 24.0) / 128.0
                })
                .collect();
            Tile {
                pixels,
                mean,
                relief,
            }
        });
        Ok(Self { tiles })
    }

    /// La couleur moyenne de chaque espèce est conservée ; le scan apporte ses détails.
    pub(super) fn detail(
        &self,
        pixel: Pixel,
        surface: Surface,
        x: usize,
        y: usize,
        amount: f32,
    ) -> Pixel {
        let tile = &self.tiles[surface as usize];
        let index = x % SIDE + y % SIDE * SIDE;
        let variation: [f32; 3] =
            std::array::from_fn(|i| (f32::from(tile.pixels[index][i]) - tile.mean[i]) / 128.);
        let relief = variation[0] * 0.25 + variation[1] * 0.60 + variation[2] * 0.15;
        let detail = tile.relief[index] * 0.32;
        // Le scan fournit le relief. Son éclairage coloré ne teinte pas la matière.
        // Limiter le gain commun évite de décolorer les pigments dans les hautes lumières.
        let peak = f32::from(pixel[0].max(pixel[1]).max(pixel[2])).max(1.0);
        let gain = (1.0 + amount * (relief + detail)).clamp(0.0, 255.0 / peak);
        let rgb = std::array::from_fn(|i| f32::from(pixel[i]) * gain);
        rgba(rgb, pixel[3])
    }
}

pub(super) struct Scan {
    bytes: Vec<u8>,
    width: usize,
    height: usize,
    channels: usize,
    grid: usize,
}

impl Scan {
    pub(super) fn read(path: &Path, grid: usize) -> Result<Self> {
        let mut decoder = png::Decoder::new(BufReader::new(
            File::open(path).with_context(|| path.display().to_string())?,
        ));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info()?;
        let mut bytes = vec![0; reader.output_buffer_size().context("taille de l'atlas")?];
        let info = reader.next_frame(&mut bytes)?;
        let channels = match info.color_type {
            png::ColorType::Rgb => 3,
            png::ColorType::Rgba => 4,
            _ => anyhow::bail!("atlas de matières RGB ou RGBA attendu"),
        };
        let (width, height) = (info.width as usize, info.height as usize);
        ensure!(
            width >= grid * SIDE && height >= grid * SIDE,
            "atlas {grid} × {grid} trop petit"
        );
        Ok(Self {
            bytes,
            width,
            height,
            channels,
            grid,
        })
    }

    pub(super) fn tile(&self, index: usize) -> Vec<Pixel> {
        periodic_tile(|x, y| self.sample(index, x, y))
    }

    /// Un sprite détouré conserve sa silhouette et ses marges dans la case de l'atlas.
    pub(super) fn sprite(&self, index: usize) -> Vec<Pixel> {
        let cell_width = self.width / self.grid;
        let cell_height = self.height / self.grid;
        (0..SIDE * SIDE)
            .map(|i| {
                let u = (i % SIDE) as f32 + 0.5;
                let v = (i / SIDE) as f32 + 0.5;
                let u = (u * cell_width as f32 / SIDE as f32 - 0.5).max(0.0);
                let v = (v * cell_height as f32 / SIDE as f32 - 0.5).max(0.0);
                let mut rgb = [0.0; 3];
                let mut alpha = 0.0;
                for (dx, wx) in [(0, 1.0 - u.fract()), (1, u.fract())] {
                    for (dy, wy) in [(0, 1.0 - v.fract()), (1, v.fract())] {
                        let x =
                            index % self.grid * cell_width + (u as usize + dx).min(cell_width - 1);
                        let y = index / self.grid * cell_height
                            + (v as usize + dy).min(cell_height - 1);
                        let at = (x + y * self.width) * self.channels;
                        let opacity = if self.channels == 4 {
                            // Les résidus presque transparents du détourage ne teintent pas la roche.
                            let alpha = self.bytes[at + 3];
                            if alpha < 8 {
                                0.0
                            } else {
                                f32::from(alpha) / 255.0
                            }
                        } else {
                            1.0
                        };
                        let weight = wx * wy * opacity;
                        alpha += weight;
                        for (c, channel) in rgb.iter_mut().enumerate() {
                            *channel += f32::from(self.bytes[at + c]) * weight;
                        }
                    }
                }
                if alpha == 0.0 {
                    return [0; 4];
                }
                rgba(rgb.map(|c| c / alpha), (alpha * 255.0).round() as u8)
            })
            .collect()
    }

    pub(super) fn sample(&self, index: usize, u: f32, v: f32) -> Pixel {
        let location = |cell: usize, p: f32, dimension: usize| {
            ((cell as f32 + 0.09 + 0.82 * p) * dimension as f32 / self.grid as f32 - 0.5)
                .clamp(0.0, (dimension - 1) as f32)
        };
        let u = location(index % self.grid, u, self.width);
        let v = location(index / self.grid, v, self.height);
        let (x, y) = (u as usize, v as usize);
        let at = |x: usize, y: usize, channel: usize| {
            let i = (x.min(self.width - 1) + y.min(self.height - 1) * self.width) * self.channels;
            f32::from(self.bytes[i + channel])
        };
        let mix = |a: f32, b: f32, t: f32| a + (b - a) * t;
        rgba(
            std::array::from_fn(|c| {
                let top = mix(at(x, y, c), at(x + 1, y, c), u.fract());
                let bottom = mix(at(x, y + 1, c), at(x + 1, y + 1, c), u.fract());
                mix(top, bottom, v.fract())
            }),
            255,
        )
    }
}

/// Recouvre les extrémités opposées du scan sur une petite largeur. La couleur et
/// sa pente traversent le bord de la tuile sans encadrement.
fn periodic_tile(scan: impl Fn(f32, f32) -> Pixel) -> Vec<Pixel> {
    const OVERLAP: usize = 18;
    let samples = |i: usize| {
        let t = (i as f32 / OVERLAP as f32).min(1.);
        let a = t * t * (3. - 2. * t);
        let divisor = (SIDE + OVERLAP) as f32;
        [
            ((i as f32 + 0.5) / divisor, a),
            (
                ((i + SIDE).min(SIDE + OVERLAP - 1) as f32 + 0.5) / divisor,
                1. - a,
            ),
        ]
    };
    (0..SIDE * SIDE)
        .map(|i| {
            let mut result = [0.; 3];
            for (u, a) in samples(i % SIDE) {
                for (v, b) in samples(i / SIDE) {
                    let pixel = scan(u, v);
                    for c in 0..3 {
                        result[c] += pixel[c] as f32 * a * b;
                    }
                }
            }
            rgba(result, 255)
        })
        .collect()
}

pub(super) fn rgba(rgb: [f32; 3], alpha: u8) -> Pixel {
    let [r, g, b] = rgb.map(|v| v.round().clamp(0., 255.) as u8);
    [r, g, b, alpha]
}

fn luminance([r, g, b, _]: [f32; 4]) -> f32 {
    r * 0.25 + g * 0.60 + b * 0.15
}

fn mean(pixels: &[Pixel]) -> [f32; 3] {
    let mut colors = [0.; 3];
    let mut count = 0.;
    for p in pixels.iter().filter(|p| p[3] > 128) {
        for c in 0..3 {
            colors[c] += p[c] as f32;
        }
        count += 1.;
    }
    colors.map(|channel| channel / f32::max(count, 1.))
}

/// Reconstruit les couleurs selon leur contraste, en conservant le masque et les petits traits.
pub(super) fn source_pixel(source: &[Pixel], native: usize, x: usize, y: usize) -> Pixel {
    if native == SIDE {
        let color = source[x + y * SIDE];
        return if color[3] == 0 { [0; 4] } else { color };
    }
    let scale = native as f32 / SIDE as f32;
    let at = |x: i32, y: i32| {
        source[x.rem_euclid(native as i32) as usize + y.rem_euclid(native as i32) as usize * native]
    };
    let (u, v) = (
        (x as f32 + 0.5) * scale - 0.5,
        (y as f32 + 0.5) * scale - 0.5,
    );
    let nearest = at(u.round() as i32, v.round() as i32);
    if nearest[3] == 0 {
        return [0; 4];
    }
    let (a, b) = (u - u.floor(), v - v.floor());
    let mut rgb = [0.; 3];
    let mut total = 0.;
    for (dx, ax) in [(0, 1. - a), (1, a)] {
        for (dy, by) in [(0, 1. - b), (1, b)] {
            let p = at(u.floor() as i32 + dx, v.floor() as i32 + dy);
            if p[3] == nearest[3] {
                let jump = (0..3).map(|c| p[c].abs_diff(nearest[c])).max().unwrap();
                let w = ax * by / (1.0 + (f32::from(jump) / 70.0).powi(2));
                total += w;
                for c in 0..3 {
                    rgb[c] += p[c] as f32 * w;
                }
            }
        }
    }
    rgba(rgb.map(|c| c / total), nearest[3])
}

/// Scans qui définissent toute la surface d'un bloc naturel. Les autres textures
/// utilisent les scans comme grain sur leur dessin.
fn photo(name: &str) -> Option<(Surface, f32)> {
    use Surface::*;
    Some(match name {
        "stone" => (Stone, 0.73),
        "deepstone" => (Slate, 0.77),
        "cobblestone" | "mossy_cobblestone" => (Masonry, 1.10),
        "dirt" | "coarse_dirt" | "podzol_top" => (Earth, 1.20),
        "grass_top" => (Grass, 0.88),
        "mud" => (Earth, 0.75),
        "sand" | "red_sand" => (Sand, 0.56),
        "moss_block" => (Moss, 1.08),
        "chalk" | "limestone" => (Calcite, 0.9),
        "terracotta" | "terracotta_dark" | "terracotta_pale" => (Clay, 0.76),
        _ => return None,
    })
}

fn metal_surface(name: &str) -> Option<Surface> {
    name.split('_').find_map(|part| match part {
        "copper" | "bronze" => Some(Surface::Copper),
        "iron" | "steel" | "silver" | "gold" | "golden" | "lead" | "tin" | "nickel"
        | "tinplate" => Some(Surface::Pewter),
        _ => None,
    })
}

fn finish(name: &str, is_item: bool) -> (Surface, f32) {
    use Surface::*;
    if name.ends_with("_leaves") || name.contains("grass") || name.contains("sapling") {
        (Leaves, 0.64)
    } else if name.ends_with("_log") || name.ends_with("_log_h") || name.ends_with("_roots") {
        (Bark, 0.84)
    } else if let Some(metal) = metal_surface(name) {
        (metal, 0.19)
    } else if name.ends_with("_log_top")
        || name.contains("wooden")
        || name.contains("chest")
        || name.contains("bookshelf")
    {
        (Timber, 0.58)
    } else if name.contains("slate") || name.contains("basalt") || name.contains("deepslate") {
        (Slate, 0.77)
    } else if name.contains("calcite")
        || name.contains("salt")
        || name.contains("sandstone")
        || name.contains("limestone")
    {
        (Calcite, 0.86)
    } else if name.contains("anvil") || name.contains("rail") {
        (Iron, 0.24)
    } else if name.contains("wool")
        || name.contains("leather")
        || name.contains("carpet")
        || name.starts_with("mob_")
    {
        (Weave, 0.40)
    } else if is_item {
        (Pewter, 0.30)
    } else {
        (Stone, 0.38)
    }
}

/// Fibres longues, cernes ondulés et un nœud par planche, par-dessus le grain du scan.
fn plank_grain(pixel: Pixel, x: usize, y: usize, row: usize, joint: usize) -> Pixel {
    use crate::textures::{periodic_noise, texel_hash};
    let seed = 700 + row as u64 * 13;
    let (fx, fy) = (joint as f32 / 128.0, (y % 32) as f32);
    let sway = periodic_noise(fx * 6.0, fy / 32.0 * 2.0, 6, seed);
    let rings = (fy * 0.55 + sway * 5.0 + row as f32 * 3.0).sin() * 0.055;
    let streak = (texel_hash(joint / 24, y, seed + 1) & 255) as f32 / 255.0 - 0.5;
    let pore = texel_hash(joint, y, seed + 2) & 255;
    // Le nœud : anneaux serrés autour d'un point, qui dévient les cernes alentour.
    let (kx, ky) = ([40.0, 96.0, 18.0, 70.0][row], 12.0 + (seed % 9) as f32);
    let d = ((joint as f32 - kx) / 1.7).hypot(fy - ky);
    let knot = if d < 7.0 {
        (d * 1.6).sin() * 0.10 - (1.0 - d / 7.0) * 0.20
    } else {
        0.0
    };
    let mut gain = 1.0 + rings + streak * 0.10 + knot;
    if pore < 5 {
        gain *= 0.78;
    }
    let _ = x;
    [
        (f32::from(pixel[0]) * gain).clamp(0.0, 255.0) as u8,
        (f32::from(pixel[1]) * gain).clamp(0.0, 255.0) as u8,
        (f32::from(pixel[2]) * gain).clamp(0.0, 255.0) as u8,
        pixel[3],
    ]
}

pub(super) fn draw(
    atlas: &Atlas,
    namespace: &str,
    kind: &str,
    name: &str,
    source: &[Pixel],
    native: usize,
) -> Vec<Pixel> {
    let item = kind == "items";
    if namespace == "envol"
        && let Some(pixels) = crate::textures::flight::draw(name, SIDE, item)
    {
        return pixels;
    }
    if crate::textures::industry::contains(namespace, kind, name)
        && let Some(pixels) = crate::textures::industry::draw(name, SIDE, item)
    {
        return pixels;
    }
    let mechanics = namespace == "mecanique";
    let core = namespace == "core";
    if core
        && !item
        && let Some(pixels) = super::geology::draw(name, atlas)
    {
        return pixels;
    }
    if core
        && !item
        && let Some(pixels) = super::hardware::draw(name, atlas)
    {
        return pixels;
    }
    if core && !item && name == "lava" {
        return crate::natural_surfaces::draw(name, SIDE).unwrap();
    }
    let drawn = if core && item {
        crate::texture_pack64::draw_tool(name, SIDE)
    } else if mechanics {
        crate::mechanical_art::draw(name, SIDE, item)
    } else if core && !item {
        crate::texture_pack64::draw_cultivated(name, SIDE)
            .or_else(|| crate::creature_skins::draw_animal(name, SIDE))
            .or_else(|| {
                (name == "moss_carpet").then(|| crate::natural_surfaces::draw(name, SIDE).unwrap())
            })
    } else {
        None
    };
    let (base, side) = drawn.as_deref().map_or((source, native), |p| (p, SIDE));
    let tone = mean(base);
    let broad = (core && !item).then(|| photo(name)).flatten();
    let (surface, amount) = finish(name, item);
    let horizontal_bark = name.ends_with("_log_h");
    // Les gemmes coupées et les faces des cristaux tiennent leur lumière de leurs facettes.
    let facets = matches!(
        name,
        "diamond"
            | "emerald"
            | "sapphire"
            | "ruby"
            | "quartz"
            | "jade"
            | "malachite"
            | "crystal_block"
            | "crystal_cluster"
            | "sapphire_block"
            | "coal_block"
    ) || name.starts_with("gem_");
    let untouched = facets || matches!(name, "water" | "glass" | "grass_side_tint");
    let boards = !item && name.ends_with("_planks");
    (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            let pixel = source_pixel(base, side, x, y);
            if pixel[3] == 0 || untouched {
                return pixel;
            }
            if let Some((surface, contrast)) = broad {
                if name == "mossy_cobblestone" && pixel[1] > pixel[0].saturating_add(12) {
                    // Garde les plaques de mousse du modèle, en leur donnant le grain des frondes.
                    return atlas.detail(pixel, Surface::Moss, x, y, 1.1);
                }
                return atlas.detail(rgba(tone, pixel[3]), surface, x, y, contrast);
            }
            if boards {
                // Quatre planches, chants irréguliers et abouts décalés. Le grain reste horizontal.
                let row = y / 32;
                let edge = y % 32;
                let joint = (x + [73, 28, 95, 49][row]) % SIDE;
                let wood = rgba(tone.map(|c| c * [0.97, 1.06, 1.00, 0.94][row]), pixel[3]);
                let mut wood = atlas.detail(wood, Surface::Timber, x + row * 41, y, 0.7);
                wood = plank_grain(wood, x, y, row, joint);
                let bevel = match (edge, joint) {
                    (0, _) | (_, 0) => 0.49,
                    (1, _) | (_, 1) => 0.77,
                    (31, _) | (_, 127) => 1.15,
                    _ => 1.0,
                };
                wood[..3]
                    .iter_mut()
                    .for_each(|c| *c = (f32::from(*c) * bevel) as u8);
                return wood;
            }
            let (surface, amount) = if mechanics && !item {
                if name.starts_with("belt") {
                    (Surface::Weave, 0.7)
                } else if pixel[0] > pixel[2].saturating_add(48) {
                    (Surface::Copper, 0.32)
                } else if pixel[0] > pixel[2].saturating_add(14) {
                    (Surface::Timber, 0.72)
                } else {
                    (Surface::Iron, 0.22)
                }
            } else {
                (surface, amount)
            };
            let (u, v) = if horizontal_bark {
                (y, SIDE - 1 - x)
            } else {
                (x, y)
            };
            atlas.detail(pixel, surface, u, v, amount)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transparent_ore_edges_keep_their_color_when_resampled() {
        let scan = Scan {
            bytes: vec![255, 0, 0, 255, 0, 0, 255, 0, 255, 0, 0, 255, 0, 0, 255, 0],
            width: 2,
            height: 2,
            channels: 4,
            grid: 1,
        };
        let pixels = scan.sprite(0);
        assert!(pixels.iter().any(|p| p[3] > 0 && p[3] < 255));
        assert!(pixels.iter().any(|p| *p == [0; 4]));
        for pixel in pixels.iter().filter(|p| p[3] > 0) {
            assert_eq!(pixel[..3], [255, 0, 0]);
        }
    }

    #[test]
    fn scan_grain_preserves_the_pigment_of_neutral_and_warm_materials() {
        let art = Path::new(env!("CARGO_MANIFEST_DIR")).join("art/terres-materials.png");
        let atlas = Atlas::load(&art).unwrap();
        for surface in [
            Surface::Stone,
            Surface::Iron,
            Surface::Timber,
            Surface::Earth,
        ] {
            for y in 0..SIDE {
                for x in 0..SIDE {
                    let gray = atlas.detail([120, 120, 120, 255], surface, x, y, 1.0);
                    assert_eq!(gray[0], gray[1]);
                    assert_eq!(gray[1], gray[2]);
                    let warm = atlas.detail([140, 100, 70, 255], surface, x, y, 1.0);
                    assert!((f32::from(warm[0]) - f32::from(warm[1]) * 1.4).abs() < 1.3);
                    assert!((f32::from(warm[2]) - f32::from(warm[1]) * 0.7).abs() < 1.0);
                }
            }
        }
    }

    #[test]
    fn adjacent_colors_reconstruct_a_gradient_without_leaking_into_cutouts() {
        let source: Vec<_> = (0..16 * 16)
            .map(|i| match i % 16 {
                0..8 => [56, 56, 56, 255],
                8..14 => [120, 120, 120, 255],
                _ => [240, 0, 0, 0],
            })
            .collect();
        let dark_edge = source_pixel(&source, 16, 63, 64);
        let light_edge = source_pixel(&source, 16, 64, 64);
        assert!(56 < dark_edge[0] && light_edge[0] < 120);
        assert!(light_edge[0] - dark_edge[0] < 30);
        assert_eq!(source_pixel(&source, 16, 111, 64), [120, 120, 120, 255]);
        assert_eq!(source_pixel(&source, 16, 112, 64), [0; 4]);
    }
}
