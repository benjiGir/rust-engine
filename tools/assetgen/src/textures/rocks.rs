//! Les roches de la génération v5, brutes et en briques : la craie et le calcaire blond des côtes
//! (lot L3), le basalte des orgues (lot L4).
use super::{Image, SIZE, scale, texel_hash};

const CHALK: [f32; 3] = [0.98, 0.97, 0.93];
const LIMESTONE: [f32; 3] = [0.83, 0.69, 0.45];
const BASALT: [f32; 3] = [0.28, 0.30, 0.33];

fn base_of(name: &str) -> [f32; 3] {
    if name.starts_with("chalk") {
        CHALK
    } else if name.starts_with("basalt") {
        BASALT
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

/// Le flanc d'une colonne de basalte : des pans verticaux, des joints sombres, quelques cassures.
pub(super) fn basalt_side() -> Image {
    let mut image = Image::filled(BASALT);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // Trois pans de largeurs inégales, le deuxième plus clair.
            let (face, from, to) = match x {
                0..=5 => (0, 0, 5),
                6..=10 => (1, 6, 10),
                _ => (2, 11, 15),
            };
            let mut tone =
                [0.94, 1.08, 0.99][face] + (texel_hash(face, y / 3, 175) % 4) as f32 * 0.025;
            if x == from {
                tone = 0.68;
            } else if x == to {
                tone *= 0.9;
            }
            if y == [4, 11, 14][face] && x != from {
                tone *= 0.76;
            }
            image.set(x, y, scale(BASALT, tone));
        }
    }
    image
}

/// Le dessus : les polygones des colonnes, cernés d'un joint, la tuile se raccordant à elle-même.
pub(super) fn basalt_top() -> Image {
    const CENTERS: [(i32, i32); 5] = [(2, 2), (10, 1), (6, 8), (14, 9), (1, 12)];
    let nearest = |x: usize, y: usize| {
        let size = SIZE as i32;
        let mut distances = CENTERS.iter().enumerate().map(|(i, &(cx, cy))| {
            let wrap = |d: i32| d.rem_euclid(size).min(size - d.rem_euclid(size));
            let (dx, dy) = (wrap(x as i32 - cx), wrap(y as i32 - cy));
            (((dx * dx + dy * dy) as f32).sqrt(), i)
        });
        let first = distances.next().expect("des centres");
        distances.fold((first, f32::MAX), |((best, cell), second), (d, i)| {
            if d < best {
                ((d, i), best)
            } else {
                ((best, cell), second.min(d))
            }
        })
    };
    let mut image = Image::filled(BASALT);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let ((distance, cell), second) = nearest(x, y);
            let tone = if second - distance < 0.9 {
                0.68
            } else {
                0.96 + (cell % 3) as f32 * 0.06 + (texel_hash(x, y, 176) % 3) as f32 * 0.02
            };
            image.set(x, y, scale(BASALT, tone));
        }
    }
    image
}
