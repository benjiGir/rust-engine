//! Finitions propres aux packs. Les motifs travaillent en coordonnées de tuile ; le masque
//! alpha, les silhouettes et les morceaux de surface qui se raccordent gardent leur repère.

use crate::textures::texel_hash;

type Pixel = [u8; 4];

#[derive(Clone, Copy)]
pub(crate) enum Style {
    Slate,
    Kiln,
    Raw,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Material {
    Ground,
    Rock,
    Wood,
    Leaf,
    Mineral,
    Metal,
    Cloth,
    Liquid,
    Glass,
    Creature,
    Crafted,
    Organic,
}

fn contains(name: &str, words: &[&str]) -> bool {
    words.iter().any(|word| name.contains(word))
}

fn material(namespace: &str, kind: &str, name: &str) -> Material {
    use Material::*;
    if name.starts_with("mob_") {
        return Creature;
    }
    if kind == "textures" && name.ends_with("_ore") {
        // La roche hôte reçoit exactement le même traitement sur les deux tuiles.
        return Rock;
    }
    if contains(name, &["furnace", "smelter", "kiln", "shale", "slate"]) {
        return Rock;
    }
    if contains(
        name,
        &["iron_chest", "gold_chest", "copper_chest", "sapphire_chest"],
    ) {
        return Metal;
    }
    if contains(
        name,
        &[
            "_log",
            "planks",
            "bookshelf",
            "chest",
            "fence",
            "wooden",
            "bamboo",
            "torch",
            "ladder",
        ],
    ) {
        return Wood;
    }
    if contains(
        name,
        &[
            "dirt",
            "grass_top",
            "grass_side",
            "podzol",
            "mycelium",
            "farmland",
            "mud",
            "clay",
            "sand",
            "gravel",
        ],
    ) {
        return Ground;
    }
    if contains(
        name,
        &[
            "leaves",
            "sapling",
            "fronds",
            "vines",
            "moss",
            "lichen",
            "fern",
            "cactus",
            "petals",
            "lily_pad",
            "reed",
            "wheat",
            "barley",
            "lavender",
            "tulip",
            "sunflower",
            "wild_",
        ],
    ) {
        return Leaf;
    }
    if contains(
        name,
        &[
            "wool", "carpet", "banner", "cloth", "blanket", "leather", "sail", "balloon", "linen",
            "cape", "bed_",
        ],
    ) {
        return Cloth;
    }
    if matches!(name, "lava" | "water")
        || contains(name, &["oil_bucket", "fertilizer", "milk", "water_bucket"])
    {
        return Liquid;
    }
    if contains(name, &["glass", "ice", "bottle", "potion", "lens"]) {
        return Glass;
    }
    if kind == "items"
        && contains(
            name,
            &[
                "diamond",
                "ruby",
                "emerald",
                "quartz",
                "sapphire",
                "jade",
                "cinnabar",
                "malachite",
                "gem",
                "amethyst",
            ],
        )
    {
        return Mineral;
    }
    if contains(
        name,
        &[
            "stone",
            "basalt",
            "obsidian",
            "granite",
            "andesite",
            "chalk",
            "limestone",
            "marble",
            "brick",
            "cobble",
            "terracotta",
            "deepslate",
        ],
    ) {
        return Rock;
    }
    if matches!(
        namespace,
        "mecanique" | "courant" | "savoir" | "cuisine" | "forge" | "fonderie"
    ) || contains(
        name,
        &[
            "iron", "copper", "bronze", "gold", "steel", "lead", "tin_", "nickel", "silver",
            "lead_", "_ingot", "_plate", "rail", "boiler", "shaft", "pipe", "anvil", "piston",
            "gear", "wire", "pickaxe", "sword", "drill", "blade", "armor",
        ],
    ) {
        return Metal;
    }
    if contains(
        name,
        &[
            "leaf",
            "_flower",
            "roots",
            "bush",
            "leaf_litter",
            "mushroom",
            "crops",
            "_seeds",
            "bread",
            "fruit",
            "apple",
            "meat",
            "fish",
            "carrot",
            "potato",
            "berries",
            "beef",
        ],
    ) {
        return Organic;
    }
    Crafted
}

/// Les faces composées doivent garder leurs pixels de raccord, y compris dans les répétitions.
pub(crate) fn shares_pixels(namespace: &str, kind: &str, name: &str) -> bool {
    kind == "textures"
        && namespace == "core"
        && (matches!(
            name,
            "dirt" | "stone" | "grass_top" | "grass_side" | "podzol_top" | "podzol_side"
        ) || name.ends_with("_ore")
            || contains(name, &["chest", "furnace"]))
}

fn vari(x: usize, y: usize, seed: u64) -> f32 {
    (texel_hash(x, y, seed) & 255) as f32 / 255.0 - 0.5
}

fn wave(cycles: f32) -> f32 {
    (std::f32::consts::TAU * cycles).sin()
}

fn smooth_grain(u: f32, v: f32, columns: usize, rows: usize) -> f32 {
    let (u, v) = (u * columns as f32, v * rows as f32);
    let (x, y) = (u as usize, v as usize);
    let fade = |t: f32| t * t * (3.0 - 2.0 * t);
    let (a, b) = (fade(u.fract()), fade(v.fract()));
    let sample = |dx, dy| vari((x + dx) % columns, (y + dy) % rows, 0xab16);
    let top = sample(0, 0) * (1.0 - a) + sample(1, 0) * a;
    let bottom = sample(0, 1) * (1.0 - a) + sample(1, 1) * a;
    top * (1.0 - b) + bottom * b
}

impl Style {
    /// La plage et la direction des motifs changent aussi à l'échelle d'un bloc.
    fn finish(self, mat: Material, x: usize, y: usize, side: usize) -> f32 {
        use Material::*;
        let u = (x as f32 + 0.5) / side as f32;
        let v = (y as f32 + 0.5) / side as f32;
        match self {
            Self::Slate => {
                let (columns, rows) = match mat {
                    Wood => (14, 4),
                    Rock | Ground => (7, 11),
                    Cloth => (11, 12),
                    Leaf | Organic | Creature => (7, 7),
                    Metal | Mineral | Crafted => (5, 12),
                    Liquid | Glass => (3, 10),
                };
                let row = (v * rows as f32) as usize;
                let offset = if row.is_multiple_of(2) { 0.0 } else { 0.46 };
                let column = ((u * columns as f32 + offset) as usize) % columns;
                // Des plages mates, décalées d'une rangée à l'autre, et une lèvre courte.
                let cell = vari(column, row, 0x9c5e) * 28.0;
                let ledge = if (v * rows as f32).fract() < 0.22 {
                    4.5
                } else {
                    -1.5
                };
                cell + ledge
            }
            Self::Kiln => {
                let track = match mat {
                    Wood => 8.0 * u + 0.24 * wave(2.0 * v),
                    Metal | Crafted => 7.0 * v + 0.19 * wave(2.0 * u),
                    Cloth => 9.0 * u + 0.17 * wave(9.0 * v),
                    Rock | Ground => 6.0 * v + 0.65 * wave(2.0 * u) + 2.0 * u,
                    Leaf | Organic | Creature => 4.0 * u + 3.0 * v + 0.38 * wave(2.0 * v),
                    Glass | Liquid | Mineral => 5.0 * (v + u),
                };
                let patina = wave(track) * 6.5 + wave(3.0 * u - 2.0 * v) * 4.0;
                let pore = vari(x / 2, y / 2, 0x2d0b);
                patina + pore.signum() * pore.abs().powi(2) * 27.0
            }
            Self::Raw => {
                let (columns, rows) = match mat {
                    Wood => (14, 53),
                    Metal | Mineral => (9, 64),
                    Cloth => (43, 42),
                    Glass | Liquid => (9, 11),
                    _ => (26, 29),
                };
                let grain = smooth_grain(u, v, columns, rows);
                let patina = smooth_grain(v, u, 5, 6);
                grain * (8.0 + patina * 3.0) + patina * 5.0 + vari(x, y, 0x791c) * 2.0
            }
        }
    }

    fn color(self, mat: Material, _light: f32) -> ([f32; 3], f32) {
        use Material::*;
        // La dérive se concentre sur le support. Les couleurs très saturées, comme la laine,
        // les cristaux et les voyants, restent identifiables.
        match self {
            Self::Slate => match mat {
                Rock | Metal | Crafted | Glass => ([-5.0, 0.5, 8.0], 0.97),
                Ground | Leaf => ([-5.0, 4.5, 3.0], 1.03),
                _ => ([-2.0, 0.0, 4.0], 1.04),
            },
            Self::Kiln => match mat {
                Rock | Ground => ([14.0, 5.5, -12.0], 1.04),
                Wood | Metal | Crafted => ([16.0, 7.0, -13.0], 1.04),
                Leaf | Organic => ([10.0, 6.0, -10.0], 0.89),
                Liquid | Glass => ([3.0, 4.0, -5.0], 0.98),
                _ => ([12.0, 6.0, -8.0], 0.98),
            },
            Self::Raw => ([0.0; 3], 1.0),
        }
    }

    pub(crate) fn apply(
        self,
        namespace: &str,
        kind: &str,
        name: &str,
        pixels: &mut [Pixel],
        side: usize,
    ) {
        use Material::*;

        if namespace == "ciseau" && kind == "textures" && !name.starts_with("glass_")
            || name.ends_with("_tint")
        {
            return;
        }
        let mat = material(namespace, kind, name);
        // Les coffres doubles et les carters partagent des traits entre plusieurs images.
        let joined = kind == "textures" && contains(name, &["chest", "furnace", "door_", "fence_"]);
        let horizontal_bark = mat == Wood && name.ends_with("_log_h");
        let keep_mean = matches!(self, Self::Slate) && shares_pixels(namespace, kind, name);
        let grain = match mat {
            Creature | Glass | Liquid => 0.46,
            Cloth | Mineral => 0.63,
            _ => 1.0,
        };
        let mut rim = (side / 8).max(1);
        if matches!(mat, Leaf | Wood) {
            rim *= 2;
        }
        for (i, p) in pixels.iter_mut().enumerate() {
            if p[3] == 0 {
                continue;
            }
            let [r, g, b, _] = *p;
            let (mut r, mut g, mut b) = (f32::from(r), f32::from(g), f32::from(b));
            if matches!(self, Self::Raw) && matches!(mat, Rock | Metal | Crafted | Wood | Ground) {
                // Corrige aussi les dominantes héritées des dessins sources du pack 64.
                // Les pigments francs et la végétation gardent leurs propres couleurs.
                let light = r * 0.25 + g * 0.60 + b * 0.15;
                let saturation = (r.max(g).max(b) - r.min(g).min(b)) / light.max(1.0);
                let strength = ((0.40 - saturation) / 0.24).clamp(0.0, 1.0);
                let warmth = r - b;
                let green = (r + b) * 0.5 + warmth * 0.12;
                let correction = (green - g) * strength;
                // Conserve la luminance, y compris dans les joints et les ombres.
                r -= correction * 0.60;
                g += correction * 0.40;
                b -= correction * 0.60;
            }
            let light = (r * 0.25 + g * 0.60) + b * 0.15;
            let chroma = r.max(g).max(b) - r.min(g).min(b);
            let tint = (1.0 - chroma / 105.0).clamp(0.13, 1.0);
            let (palette, saturation) = if keep_mean {
                ([0.0; 3], 1.0)
            } else {
                self.color(mat, light)
            };
            let x = i % side;
            let y = i / side;
            let edge = x.min(side - 1 - x).min(y).min(side - 1 - y) as f32;
            let seam = if joined { (side / 8) as f32 } else { 0.0 };
            let interior = ((edge - seam) / rim as f32).clamp(0.0, 1.0);
            let bright = ((light - 27.0) / 78.0).clamp(0.0, 1.0);
            let (u, v) = if horizontal_bark {
                (y, side - 1 - x)
            } else {
                (x, y)
            };
            let motif = self.finish(mat, u, v, side) * interior * grain;
            for (i, value) in [r, g, b].into_iter().enumerate() {
                let delta = palette[i] * tint + (value - light) * (saturation - 1.0) + motif;
                let channel = (value + delta * bright).clamp(0.0, 255.0);
                p[i] = match self {
                    Self::Slate | Self::Kiln => {
                        crate::texture_pack32::quantize(channel.round() as i32)
                    }
                    Self::Raw => channel.round() as u8,
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn raw_metal_removes_green_and_purple_casts_from_neutral_surfaces() {
        let mut pixels = vec![
            [99, 110, 101, 255],
            [109, 99, 110, 255],
            [20, 130, 110, 255],
        ];
        Style::Raw.apply("core", "textures", "iron_block", &mut pixels, 2);
        for pixel in &pixels[..2] {
            let [r, g, b, _] = pixel.map(f32::from);
            assert!((g - (r + b) * 0.5).abs() <= 1.0, "{pixel:?}");
        }
        assert_eq!(pixels[2], [20, 130, 110, 255]);
    }
}
