//! La mangrove et le bois de jacarandas (génération v5, lot L4).
use super::{Image, SIZE, scale, texel_hash};

/// Les trois violets des pétales tombés des jacarandas.
pub(super) const JACARANDA_PETALS: [[f32; 3]; 3] =
    [[0.66, 0.5, 0.92], [0.52, 0.36, 0.82], [0.78, 0.66, 0.96]];

/// La vase : une pâte brune et lisse, de larges taches humides et quelques reflets.
pub(super) fn mud() -> Image {
    let base = [0.27, 0.215, 0.17];
    let mut image = Image::filled(base);
    for y in 0..SIZE {
        for x in 0..SIZE {
            // Des taches de quelques pixels, dont les bords tombent en biais.
            let patch = texel_hash((x + y / 3) % SIZE / 4, (y + x / 4) % SIZE / 3, 176) % 5;
            let grain = 0.97 + (texel_hash(x, y, 177) % 3) as f32 * 0.03;
            let wet = [0.88, 0.95, 1.0, 1.04, 1.1][patch as usize];
            image.set(x, y, scale(base, wet * grain));
        }
    }
    for (x, y) in [(2, 3), (3, 3), (11, 6), (12, 6), (6, 12), (14, 13)] {
        image.set(x, y, scale(base, 1.32));
    }
    image
}

/// Les racines du palétuvier : des tiges brunes qui se croisent, le vide entre elles.
pub(super) fn roots() -> Image {
    let bark = [0.4, 0.24, 0.15];
    let mut image = Image::transparent();
    // Chaque tige : sa colonne en haut, son écart en descendant et sa largeur.
    for (i, (top, sway, wide)) in [(1, 2, 2), (6, -3, 2), (10, 3, 1), (13, -2, 2)]
        .into_iter()
        .enumerate()
    {
        for y in 0..SIZE as i32 {
            // La tige part vers un côté puis revient : elle se raccorde d'un bloc à l'autre.
            let bend = sway * (8 - (y - 8).abs()) / 8;
            for k in 0..wide {
                let x = (top + bend + k).rem_euclid(SIZE as i32) as usize;
                let grain = 0.92 + (texel_hash(x, y as usize, 178) % 4) as f32 * 0.05;
                let side = if k == 0 { 1.12 } else { 0.86 };
                image.set(x, y as usize, scale(bark, side * grain - i as f32 * 0.03));
            }
        }
    }
    // Deux traverses qui lient les tiges.
    for x in 0..SIZE {
        for (row, step) in [(4, 5), (12, 7)] {
            let y = (row + x / step) % SIZE;
            image.set(x, y, scale(bark, 0.8));
        }
    }
    image
}
