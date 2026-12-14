//! Matières à gros motifs lisibles sur de petites pièces articulées.
use super::{noise, shade};
use anyhow::Result;
use std::path::{Path, PathBuf};

const FABRICS: &[(&str, [u8; 3])] = &[
    ("mob_explorer_coat", [36, 96, 113]),
    ("mob_explorer_hair", [91, 48, 29]),
    ("mob_explorer_scarf", [192, 60, 21]),
    ("mob_explorer_trousers", [54, 53, 66]),
    ("mob_village_straw", [218, 164, 74]),
    ("mob_village_wicker", [153, 94, 44]),
    ("mob_village_linen", [235, 206, 166]),
    ("mob_village_canvas", [101, 105, 54]),
    ("mob_village_apron", [136, 60, 32]),
    ("mob_village_coal", [58, 46, 46]),
    ("mob_village_indigo", [51, 52, 83]),
    ("mob_village_velvet", [135, 39, 49]),
    ("mob_village_wool", [39, 102, 98]),
    ("mob_spore_rust", [190, 62, 29]),
];

pub fn draw(ns: &str, kind: &str, name: &str, side: usize) -> Option<Vec<[u8; 4]>> {
    if kind != "textures" {
        return None;
    }
    let base = match (ns, name) {
        ("core", "mob_prowler_leather") if side >= 64 => [103, 69, 46],
        ("core", "mob_prowler_cloth") if side >= 64 => [55, 78, 83],
        ("core", "mob_spore_stem") if side >= 64 => [204, 166, 107],
        ("core", "mob_spore_gills") if side >= 64 => [190, 125, 55],
        ("core", _) => FABRICS.iter().find(|(n, _)| *n == name)?.1,
        _ => return None,
    };
    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let (u, v) = (
                (x as f32 + 0.5) / side as f32,
                (y as f32 + 0.5) / side as f32,
            );
            let edge = u.min(1. - u).min(v.min(1. - v));
            // Grandes facettes et liserés, sans bruit chromatique au changement de résolution.
            let (a, b) = ((u * 16.).floor() / 16., (v * 16.).floor() / 16.);
            let grain = noise(a, b, 9, 4711) - 0.5;
            let wash = noise(a, b, 4, 91) - 0.5;
            let fiber = noise(a, b * 0.32, 12, 52) - 0.5;
            let rim = if edge < 0.064 {
                if v < 0.064 || u < 0.064 { 0.14 } else { -0.21 }
            } else {
                0.
            };
            let gain = match name {
                "mob_village_straw" => {
                    let band = noise(a * 0.3, b, 13, 61);
                    0.87 + band * 0.25 + grain * 0.22 + rim * 0.5
                }
                "mob_village_wicker" => {
                    let (x, y) = ((a * 16.) as usize, (b * 16.) as usize);
                    let weave = if (x / 2 + y / 2) % 2 == 0 {
                        x % 2
                    } else {
                        y % 2
                    };
                    0.87 + weave as f32 * 0.23 + wash * 0.25 + grain * 0.15 + rim
                }
                "mob_village_apron" => {
                    let seam = edge < 0.064 && ((a + b) * 16.) as usize % 3 != 0;
                    if seam {
                        1.36
                    } else {
                        1.05 - 0.14 * v + wash * 0.29 + grain * 0.16
                    }
                }
                "mob_village_velvet" | "mob_village_indigo" => {
                    1.14 - 0.22 * v + fiber * 0.32 + grain * 0.09 + rim * 0.7
                }
                "mob_explorer_hair" => 0.9 + fiber * 0.5 + wash * 0.2 + 0.22 * (1. - v),
                "mob_explorer_scarf" => {
                    1.0 + noise(b, a * 0.2, 6, 9) * 0.23 - 0.18 * v + grain * 0.19
                }
                "mob_spore_rust" => 1.13 - 0.27 * v + wash * 0.29 + grain * 0.22 + rim * 0.42,
                "mob_spore_gills" => {
                    if (a * 16.) as u32 % 2 == 0 {
                        1.13
                    } else {
                        0.87
                    }
                }
                "mob_spore_stem" => 0.99 + fiber * 0.21 + wash * 0.19,
                "mob_prowler_leather" => 1. + rim + wash * 0.20 + grain * 0.13,
                _ => 1.07 - 0.17 * v + fiber * 0.23 + wash * 0.19 + rim * 0.62,
            };
            let rgb = shade(base, gain + (noise(u, v, 24, 72) - 0.5) * 0.037);
            let [r, g, b] = if matches!(side, 32 | 64) {
                rgb.map(super::quantize)
            } else {
                rgb
            };
            pixels.push([r, g, b, 255]);
        }
    }
    Some(pixels)
}

pub fn generate(root: &Path, side: usize) -> Result<Vec<PathBuf>> {
    let mut written = Vec::new();
    for (ns, name) in FABRICS
        .iter()
        .map(|(n, _)| ("core", *n))
        .chain(super::SKINS.iter().copied())
    {
        if let Some(pixels) = draw(ns, "textures", name, side) {
            let base = if side == 16 {
                root.join("assets")
            } else {
                root.join(format!("texture_packs/earth-copper-{side}/assets"))
            };
            let path = base.join(ns).join("textures").join(format!("{name}.png"));
            crate::texture_pack32::save(&path, side as u32, &pixels)?;
            written.push(path);
        }
    }
    Ok(written)
}
