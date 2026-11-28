//! Les roches de la génération v5, brutes et en briques : la craie et le calcaire blond des côtes
//! (lot L3), le basalte, le granit, le sel, le bois pétrifié, le grès rose et l'ardoise bleue (lot L4).
use super::{Image, SIZE, scale, texel_hash};

const CHALK: [f32; 3] = [0.98, 0.97, 0.93];
const LIMESTONE: [f32; 3] = [0.83, 0.69, 0.45];
const BASALT: [f32; 3] = [0.28, 0.30, 0.33];
const GRANITE: [f32; 3] = [0.63, 0.51, 0.47];
const SALT: [f32; 3] = [0.88, 0.87, 0.85];
const PETRIFIED: [f32; 3] = [0.50, 0.40, 0.34];
const PINK: [f32; 3] = [0.82, 0.55, 0.49];
const SLATE: [f32; 3] = [0.33, 0.40, 0.50];

fn base_of(name: &str) -> [f32; 3] {
    if name.starts_with("chalk") {
        CHALK
    } else if name.starts_with("basalt") {
        BASALT
    } else if name.starts_with("granite") {
        GRANITE
    } else if name.starts_with("pink_sandstone") {
        PINK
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

/// Le grès rose vu de côté : des lits ondulés, clairs et soutenus, séparés de traits fins.
pub(super) fn pink_sandstone_side() -> Image {
    let mut image = Image::filled(PINK);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let bend = usize::from((4..11).contains(&x));
            let row = (y + bend) % SIZE;
            let bed = [
                1.08, 1.04, 0.96, 0.84, 1.0, 1.1, 1.12, 0.98, 0.9, 0.93, 0.82, 1.02, 1.06, 0.95,
                0.9, 0.86,
            ][row];
            let grain = (texel_hash(x, y, 191) % 4) as f32 * 0.022;
            image.set(x, y, scale(PINK, bed - 0.03 + grain));
        }
    }
    image
}

/// Le dessus : un grain uni, quelques grains clairs et sombres.
pub(super) fn pink_sandstone_top() -> Image {
    let mut image = Image::filled(PINK);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let tone = match texel_hash(x, y, 192) % 14 {
                0 => 0.86,
                1 => 1.12,
                other => 0.97 + (other % 4) as f32 * 0.016,
            };
            let patch = 0.97 + (texel_hash(x / 4, y / 4, 193) % 3) as f32 * 0.028;
            image.set(x, y, scale(PINK, tone * patch));
        }
    }
    image
}

/// L'ardoise vue de côté : des feuillets minces et obliques, certains luisants.
pub(super) fn blue_slate_side() -> Image {
    let mut image = Image::filled(SLATE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // Un cran tous les quatre pixels : la pente se raccorde d'une tuile à l'autre.
            let leaf = (y + x / 4) % SIZE;
            let tone = [
                1.16, 0.98, 0.72, 1.04, 0.94, 0.9, 0.7, 1.1, 1.0, 0.74, 1.2, 0.96, 0.92, 0.7, 1.02,
                0.86,
            ][leaf];
            let grain = (texel_hash(x / 2, y, 194) % 4) as f32 * 0.025;
            image.set(x, y, scale(SLATE, tone - 0.035 + grain));
        }
    }
    image
}

/// Le dessus : de grandes plaques cassées, à plat.
pub(super) fn blue_slate_top() -> Image {
    const CENTERS: [(i32, i32); 4] = [(2, 3), (11, 2), (6, 11), (14, 10)];
    let size = SIZE as i32;
    let mut image = Image::filled(SLATE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let wrap = |d: i32| d.rem_euclid(size).min(size - d.rem_euclid(size));
            let mut near = [(f32::MAX, 0); 2];
            for (i, (cx, cy)) in CENTERS.into_iter().enumerate() {
                // Des plaques plus larges que hautes.
                let (dx, dy) = (wrap(x as i32 - cx), wrap(y as i32 - cy));
                let d = ((dx * dx) as f32 * 0.7 + (dy * dy) as f32 * 1.3).sqrt();
                if d < near[0].0 {
                    near = [(d, i), near[0]];
                } else if d < near[1].0 {
                    near[1] = (d, i);
                }
            }
            let tone = if near[1].0 - near[0].0 < 0.8 {
                0.74
            } else {
                0.93 + (near[0].1 % 3) as f32 * 0.075 + (texel_hash(x, y, 195) % 3) as f32 * 0.018
            };
            image.set(x, y, scale(SLATE, tone));
        }
    }
    image
}

/// Les tuiles d'ardoise : quatre rangs d'écailles qui se recouvrent, au bas arrondi.
pub(super) fn blue_slate_tiles() -> Image {
    let mut image = Image::filled(SLATE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let row = y / 4;
            let along = (x + row % 2 * 4) % 8;
            let tile = (x + row % 2 * 4) % SIZE / 8;
            let (line, corner) = (y % 4, along == 0 || along == 7);
            let tone = if (line == 3 && !corner) || (line == 2 && corner) {
                // Le bord bas, qui accroche la lumière.
                1.22
            } else if line == 3 {
                0.6
            } else if along == 7 || line == 0 {
                0.76
            } else {
                0.94 + (texel_hash(tile, row, 196) % 4) as f32 * 0.04
            };
            image.set(x, y, scale(SLATE, tone));
        }
    }
    image
}

/// Le granit : un grain serré de feldspath rose, de quartz clair et de mica noir.
pub(super) fn granite() -> Image {
    let mut image = Image::filled(GRANITE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let tone = match texel_hash(x, y, 181) % 16 {
                0 | 1 => [0.50, 0.46, 0.46],
                2..=4 => [1.22, 1.24, 1.24],
                5..=7 => [1.08, 0.90, 0.86],
                _ => [1.0, 1.0, 1.0],
            };
            let patch = 0.95 + (texel_hash(x / 3, y / 3, 182) % 3) as f32 * 0.05;
            image.set(x, y, std::array::from_fn(|c| GRANITE[c] * tone[c] * patch));
        }
    }
    image
}

/// La croûte de sel : un blanc grenu, fendu de crêtes claires en polygones qui se raccordent.
pub(super) fn salt() -> Image {
    const CENTERS: [(i32, i32); 4] = [(3, 3), (12, 2), (7, 10), (15, 12)];
    let size = SIZE as i32;
    let mut image = Image::filled(SALT);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let wrap = |d: i32| d.rem_euclid(size).min(size - d.rem_euclid(size));
            let mut near = [f32::MAX; 2];
            for (cx, cy) in CENTERS {
                let (dx, dy) = (wrap(x as i32 - cx), wrap(y as i32 - cy));
                let d = ((dx * dx + dy * dy) as f32).sqrt();
                if d < near[0] {
                    near = [d, near[0]];
                } else if d < near[1] {
                    near[1] = d;
                }
            }
            let tone = if near[1] - near[0] < 0.8 {
                1.1
            } else {
                0.93 + (texel_hash(x, y, 183) % 5) as f32 * 0.018
            };
            image.set(x, y, scale(SALT, tone));
        }
    }
    image
}

/// L'écorce pétrifiée : des fibres devenues pierre, en bandes rousses, grises et brunes.
pub(super) fn petrified_side() -> Image {
    const BANDS: [[f32; 3]; 4] = [
        [1.0, 1.0, 1.0],
        [1.26, 1.02, 0.86],
        [0.92, 1.05, 1.22],
        [0.72, 0.70, 0.74],
    ];
    let mut image = Image::filled(PETRIFIED);
    for x in 0..SIZE {
        let band = BANDS[[0, 0, 3, 1, 1, 0, 2, 3, 0, 1, 3, 2, 2, 0, 3, 1][x]];
        for y in 0..SIZE {
            let broken = (texel_hash(x, y / 4, 184) % 7) as f32;
            let tone = if broken == 0.0 {
                0.78
            } else {
                0.94 + broken * 0.02
            };
            image.set(x, y, std::array::from_fn(|c| PETRIFIED[c] * band[c] * tone));
        }
    }
    image
}

/// La coupe : des cernes colorés comme de l'agate, cernés d'écorce.
pub(super) fn petrified_top() -> Image {
    const RINGS: [[f32; 3]; 5] = [
        [1.55, 1.35, 1.15],
        [1.25, 0.90, 0.70],
        [1.00, 1.05, 1.18],
        [1.40, 1.10, 0.80],
        [0.85, 0.72, 0.70],
    ];
    let mut image = Image::filled(PETRIFIED);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
            let edge = x.min(y).min(SIZE - 1 - x).min(SIZE - 1 - y);
            let tone = if edge == 0 {
                [0.66, 0.62, 0.62]
            } else {
                let wobble = (texel_hash(x / 2, y / 2, 185) % 3) as f32 * 0.35;
                RINGS[((dx.hypot(dy) + wobble) / 1.6) as usize % RINGS.len()]
            };
            image.set(x, y, std::array::from_fn(|c| PETRIFIED[c] * tone[c]));
        }
    }
    image
}
