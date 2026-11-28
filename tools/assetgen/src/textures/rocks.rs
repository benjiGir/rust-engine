//! La craie et le calcaire blond des côtes (génération v5, lot L3), bruts et en briques.
use super::{Image, SIZE, scale, texel_hash};

const CHALK: [f32; 3] = [0.98, 0.97, 0.93];
const LIMESTONE: [f32; 3] = [0.83, 0.69, 0.45];

fn base_of(name: &str) -> [f32; 3] {
    if name.starts_with("chalk") {
        CHALK
    } else {
        LIMESTONE
    }
}

/// La roche en place : des taches douces, quelques lits horizontaux interrompus ; la craie porte des
/// rognons de silex, le calcaire de petits trous.
pub(super) fn raw(name: &str) -> Image {
    let chalk = name == "chalk";
    let base = base_of(name);
    let mut image = Image::filled(base);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // Des taches de 3 × 2 pixels, décalées d'une rangée à l'autre.
            let patch = texel_hash((x + y / 2 * 2) % SIZE / 3, y / 2, 171) % 5;
            let spread = if chalk { 0.012 } else { 0.022 };
            let mut tone = 0.95 + patch as f32 * spread;
            if (y == 5 || y == 12) && !texel_hash(x / 4, y, 172).is_multiple_of(3) {
                tone *= 0.9;
            }
            image.set(x, y, scale(base, tone));
        }
    }
    let marks: &[(usize, usize)] = if chalk {
        &[(3, 2), (11, 9), (6, 14)]
    } else {
        &[(2, 3), (9, 1), (13, 7), (5, 9), (11, 13), (1, 14)]
    };
    for &(x, y) in marks {
        if chalk {
            image.set(x, y, [0.62, 0.62, 0.62]);
            image.set(x + 1, y, [0.76, 0.75, 0.73]);
        } else {
            image.set(x, y, scale(base, 0.72));
            image.set(x + 1, y + 1, scale(base, 1.12));
        }
    }
    image
}

/// Quatre assises de briques en quinconce, les joints plus sombres.
pub(super) fn bricks(name: &str) -> Image {
    let base = base_of(name);
    let mut image = Image::filled(base);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let row = y / 4;
            let along = (x + row % 2 * 4) % 8;
            let brick = (x + row % 2 * 4) % SIZE / 8;
            let tone = if y % 4 == 3 || along == 7 {
                0.74
            } else if y % 4 == 0 {
                1.07
            } else {
                0.94 + (texel_hash(brick, row, 173) % 4) as f32 * 0.025
                    + (texel_hash(x, y, 174) % 3) as f32 * 0.012
            };
            image.set(x, y, scale(base, tone));
        }
    }
    image
}
