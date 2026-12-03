//! Les textures d'Envol : toile cousue, brasero, moteur, moyeu, pales et instruments.
use std::path::{Path, PathBuf};

use super::{COPPER, INK, IRON, Image, planks, scale, workstations::rect};

const LINEN: [f32; 3] = [0.82, 0.76, 0.58];
const WOOD: [f32; 3] = [0.52, 0.37, 0.25];
const SLATE: [f32; 3] = [0.28, 0.35, 0.38];
const EMBER: [f32; 3] = [0.93, 0.55, 0.22];

pub const NAMES: [&str; 12] = [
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
];

fn draw(name: &str) -> Image {
    let mut image = match name {
        "canvas" => Image::filled(LINEN).noise(LINEN, 0.05, 801),
        "blade" | "flight_deck" | "flight_deck_top" => planks(WOOD, 802),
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
        .collect()
}
