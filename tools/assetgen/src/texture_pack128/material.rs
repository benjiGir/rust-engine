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
            Tile { pixels, mean }
        });
        Ok(Self { tiles })
    }

    fn scan(&self, surface: Surface, x: usize, y: usize) -> (Pixel, [f32; 3]) {
        let tile = &self.tiles[surface as usize];
        (tile.pixels[x % SIDE + y % SIDE * SIDE], tile.mean)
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
        let (sample, center) = self.scan(surface, x, y);
        let variation: [f32; 3] = std::array::from_fn(|i| (sample[i] as f32 - center[i]) / 128.);
        let relief = variation[0] * 0.25 + variation[1] * 0.60 + variation[2] * 0.15;
        let rgb = std::array::from_fn(|i| {
            let local = pixel[i] as f32;
            local + amount * (local * relief + 30. * (variation[i] - relief))
        });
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

    pub(super) fn sample(&self, index: usize, u: f32, v: f32) -> Pixel {
        let location = |cell: usize, p: f32, dimension: usize| {
            ((cell as f32 + 0.09 + 0.82 * p) * dimension as f32 / self.grid as f32) as usize
        };
        let x = location(index % self.grid, u, self.width);
        let y = location(index / self.grid, v, self.height);
        let i = (x + y * self.width) * self.channels;
        [self.bytes[i], self.bytes[i + 1], self.bytes[i + 2], 255]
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

/// Redessine les dégradés proches sans adoucir les marquages, la transparence ou les rivets.
pub(super) fn source_pixel(source: &[Pixel], native: usize, x: usize, y: usize) -> Pixel {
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
            let jump = (0..3).map(|c| p[c].abs_diff(nearest[c])).max().unwrap();
            if p[3] == nearest[3] && jump <= 32 {
                let w = ax * by;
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
        "stone" => (Stone, 0.53),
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
    if core && !item && name == "lava" {
        return crate::natural_surfaces::draw(name, SIDE).unwrap();
    }
    if core
        && !item
        && let Some(panel) = super::metal::block(name)
    {
        return panel;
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
                let mut wood = atlas.detail(wood, Surface::Timber, x + row * 41, y, 1.1);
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
