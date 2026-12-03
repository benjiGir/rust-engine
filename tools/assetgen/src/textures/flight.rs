//! Les textures d'Envol : toile cousue, brasero, moteur, moyeu, pales et instruments.
use std::path::{Path, PathBuf};

use super::{COPPER, INK, IRON, Image, planks, scale, workstations::rect};

const LINEN: [f32; 3] = [0.82, 0.76, 0.58];
const WOOD: [f32; 3] = [0.52, 0.37, 0.25];
const SLATE: [f32; 3] = [0.28, 0.35, 0.38];
const EMBER: [f32; 3] = [0.93, 0.55, 0.22];

pub const NAMES: [&str; 25] = [
    "canvas",
    "brazier",
    "brazier_top",
    "ember_engine",
    "ember_engine_top",
    "rotor",
    "rotor_front",
    "blade",
    "flight_deck",
    "flight_deck_top",
    "altimeter",
    "altimeter_top",
    "wing",
    "fin",
    "elevator",
    "gyroscope",
    "gyroscope_top",
    "aerolith",
    "aerolith_ore",
    "wheel",
    "wheel_side",
    "winch",
    "winch_top",
    "swivel",
    "swivel_top",
];
const CRYSTAL: [f32; 3] = [0.50, 0.82, 0.86];
const ROCK: [f32; 3] = [0.45, 0.45, 0.46];

fn draw(name: &str) -> Image {
    let mut image = match name {
        "canvas" => Image::filled(LINEN).noise(LINEN, 0.05, 801),
        "blade" | "flight_deck" | "flight_deck_top" => planks(WOOD, 802),
        "wing" | "fin" | "elevator" => Image::filled(LINEN).noise(LINEN, 0.05, 804),
        "aerolith" => Image::filled(CRYSTAL).noise(CRYSTAL, 0.08, 805),
        "aerolith_ore" => Image::filled(ROCK).noise(ROCK, 0.08, 806),
        "wheel" | "wheel_side" => planks(scale(WOOD, 0.75), 807),
        "winch" | "winch_top" => planks(WOOD, 808),
        _ => Image::filled(SLATE).noise(SLATE, 0.05, 803),
    };
    match name {
        "canvas" => {
            // Deux coutures et leurs points.
            for k in [0, 8] {
                rect(&mut image, [0, k, 16, k + 1], scale(LINEN, 0.78));
                rect(&mut image, [k, 0, k + 1, 16], scale(LINEN, 0.84));
                for x in [2, 5, 10, 13] {
                    image.set(x, k + 1, scale(COPPER, 1.05));
                }
            }
        }
        "brazier" => {
            rect(&mut image, [0, 2, 16, 4], COPPER);
            rect(&mut image, [0, 12, 16, 14], scale(COPPER, 0.75));
            for x in [3, 7, 11] {
                rect(&mut image, [x, 6, x + 2, 11], INK);
                rect(&mut image, [x, 9, x + 2, 11], EMBER);
            }
        }
        "brazier_top" => {
            rect(&mut image, [3, 3, 13, 13], INK);
            rect(&mut image, [5, 5, 11, 11], scale(EMBER, 0.75));
            rect(&mut image, [6, 6, 10, 10], EMBER);
            for (x, y) in [(7, 7), (9, 8), (8, 9)] {
                image.set(x, y, [0.98, 0.84, 0.45]);
            }
        }
        "ember_engine" => {
            rect(&mut image, [1, 1, 15, 3], COPPER);
            rect(&mut image, [1, 13, 15, 15], scale(COPPER, 0.75));
            rect(&mut image, [4, 5, 12, 11], INK);
            for x in [5, 7, 9] {
                rect(&mut image, [x, 6, x + 1, 10], EMBER);
            }
        }
        "ember_engine_top" => {
            rect(&mut image, [3, 3, 13, 13], scale(COPPER, 0.8));
            rect(&mut image, [6, 6, 10, 10], IRON);
            rect(&mut image, [7, 7, 9, 9], INK);
        }
        "rotor" => {
            for y in [3, 12] {
                rect(&mut image, [0, y, 16, y + 1], COPPER);
            }
            rect(&mut image, [6, 6, 10, 10], IRON);
        }
        "rotor_front" => {
            rect(&mut image, [4, 4, 12, 12], COPPER);
            rect(&mut image, [6, 6, 10, 10], scale(IRON, 1.2));
            rect(&mut image, [7, 7, 9, 9], INK);
        }
        "blade" => {
            rect(&mut image, [0, 0, 16, 2], COPPER);
            rect(&mut image, [0, 14, 16, 16], scale(COPPER, 0.8));
            rect(&mut image, [7, 2, 9, 14], scale(WOOD, 1.3));
        }
        "flight_deck" => {
            rect(&mut image, [0, 4, 16, 6], COPPER);
            rect(&mut image, [6, 8, 10, 14], scale(WOOD, 0.7));
        }
        "flight_deck_top" => {
            rect(&mut image, [2, 4, 14, 12], SLATE);
            for (x, color) in [(3, EMBER), (7, IRON), (11, COPPER)] {
                rect(&mut image, [x, 6, x + 2, 10], color);
            }
        }
        "wing" => {
            // Les nervures vont du bord d'attaque à l'arrière.
            for x in [1, 5, 10, 14] {
                rect(&mut image, [x, 0, x + 1, 16], scale(WOOD, 1.1));
            }
            rect(&mut image, [0, 0, 16, 2], COPPER);
        }
        "fin" => {
            for k in 0..16 {
                image.set(k, 15 - k, scale(WOOD, 1.1));
            }
            rect(&mut image, [0, 0, 2, 16], COPPER);
        }
        "elevator" => {
            for x in [3, 8, 12] {
                rect(&mut image, [x, 0, x + 1, 16], scale(WOOD, 1.1));
            }
            rect(&mut image, [0, 10, 16, 11], INK);
            rect(&mut image, [0, 11, 16, 16], scale(EMBER, 0.8));
        }
        "gyroscope" => {
            rect(&mut image, [2, 7, 14, 9], COPPER);
            rect(&mut image, [3, 3, 4, 13], COPPER);
            rect(&mut image, [12, 3, 13, 13], COPPER);
            rect(&mut image, [6, 5, 10, 11], IRON);
        }
        "gyroscope_top" => {
            rect(&mut image, [3, 3, 13, 13], COPPER);
            rect(&mut image, [4, 4, 12, 12], SLATE);
            rect(&mut image, [6, 6, 10, 10], IRON);
            rect(&mut image, [7, 7, 9, 9], INK);
        }
        "aerolith" => {
            for k in 2..14 {
                image.set(k, k, scale(CRYSTAL, 1.2));
                image.set(15 - k, k, scale(CRYSTAL, 0.75));
            }
            rect(&mut image, [6, 6, 10, 10], [0.84, 0.97, 0.98]);
        }
        "aerolith_ore" => {
            for [x, y] in [[2, 3], [9, 1], [11, 8], [4, 10], [8, 12]] {
                rect(&mut image, [x, y, x + 3, y + 2], scale(CRYSTAL, 0.8));
                rect(&mut image, [x + 1, y, x + 2, y + 3], CRYSTAL);
            }
        }
        "wheel" => {
            // La bande de fer qui roule.
            for x in [0, 14] {
                rect(&mut image, [x, 0, x + 2, 16], IRON);
            }
            for y in [3, 8, 13] {
                rect(&mut image, [2, y, 14, y + 1], INK);
            }
        }
        "wheel_side" => {
            rect(&mut image, [1, 1, 15, 15], IRON);
            rect(&mut image, [3, 3, 13, 13], scale(WOOD, 0.9));
            rect(&mut image, [7, 3, 9, 13], WOOD);
            rect(&mut image, [3, 7, 13, 9], WOOD);
            rect(&mut image, [6, 6, 10, 10], COPPER);
        }
        "winch" => {
            // La corde enroulée sur son tambour.
            for y in [4, 6, 8, 10] {
                rect(&mut image, [3, y, 13, y + 1], scale(LINEN, 0.85));
            }
            for x in [1, 13] {
                rect(&mut image, [x, 2, x + 2, 13], IRON);
            }
        }
        "winch_top" => {
            rect(&mut image, [2, 2, 14, 14], scale(WOOD, 0.8));
            rect(&mut image, [6, 6, 10, 10], IRON);
            rect(&mut image, [7, 7, 9, 9], INK);
        }
        "swivel" => {
            rect(&mut image, [0, 6, 16, 10], IRON);
            rect(&mut image, [0, 7, 16, 8], INK);
            for x in [2, 7, 12] {
                image.set(x, 3, COPPER);
                image.set(x, 12, COPPER);
            }
        }
        "swivel_top" => {
            rect(&mut image, [2, 2, 14, 14], IRON);
            rect(&mut image, [4, 4, 12, 12], scale(COPPER, 0.9));
            rect(&mut image, [7, 4, 9, 12], INK);
            rect(&mut image, [6, 5, 10, 6], INK);
        }
        "altimeter" => {
            rect(&mut image, [3, 3, 13, 13], COPPER);
            rect(&mut image, [4, 4, 12, 12], LINEN);
            for y in [5, 7, 9, 11] {
                rect(&mut image, [5, y, 8, y + 1], INK);
            }
            rect(&mut image, [9, 6, 11, 7], EMBER);
        }
        _ => {
            rect(&mut image, [3, 3, 13, 13], COPPER);
            rect(&mut image, [5, 5, 11, 11], LINEN);
            rect(&mut image, [8, 5, 9, 9], INK);
            rect(&mut image, [8, 8, 11, 9], EMBER);
        }
    }
    image
}

pub(super) fn generate(root: &Path) -> Vec<(PathBuf, Image)> {
    NAMES
        .iter()
        .map(|name| {
            (
                root.join(format!("mods/envol/textures/{name}.png")),
                draw(name),
            )
        })
        .chain(std::iter::once((
            root.join("mods/envol/items/aerolith_shard.png"),
            shard(),
        )))
        .collect()
}

/// L'éclat d'aérolithe tel qu'on le tient.
fn shard() -> Image {
    let mut image = Image::transparent();
    for y in 2..14 {
        let half = if y < 6 { (y - 1) / 2 } else { (15 - y) / 3 + 1 };
        rect(
            &mut image,
            [8 - half, y, 8 + half, y + 1],
            scale(CRYSTAL, 0.85),
        );
        rect(&mut image, [8 - half, y, 8, y + 1], CRYSTAL);
    }
    image.set(7, 5, [0.9, 0.99, 1.0]);
    image
}
