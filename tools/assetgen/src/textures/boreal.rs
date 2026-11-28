//! La taïga à lichen (génération v5, lot L4).
use super::{Image, SIZE, scale, texel_hash};

const PALE: [f32; 3] = [0.74, 0.77, 0.62];

/// Le tapis de lichen : de petites touffes pâles serrées, des creux plus sombres et verdâtres.
pub(super) fn lichen() -> Image {
    let mut image = Image::filled(PALE);
    for y in 0..SIZE {
        for x in 0..SIZE {
            let clump = texel_hash((x + y / 2) % SIZE / 2, y / 2, 180) % 6;
            let grain = 0.95 + (texel_hash(x, y, 181) % 5) as f32 * 0.025;
            let color = match clump {
                0 => [0.55, 0.61, 0.45],
                1 => [0.66, 0.7, 0.55],
                5 => [0.84, 0.85, 0.72],
                _ => PALE,
            };
            image.set(x, y, scale(color, grain));
        }
    }
    image
}

/// Une touffe de lichen des rennes : des rameaux pâles et ramifiés, bas sur le sol.
pub(super) fn lichen_tuft() -> Image {
    let mut image = Image::transparent();
    for (i, x) in [3, 6, 8, 11, 13].into_iter().enumerate() {
        let top = 9 + (texel_hash(i, 0, 182) % 4) as i32;
        for y in top..16 {
            image.plot(x, y, scale(PALE, 0.8 + (15 - y) as f32 * 0.035));
        }
        // Les fourches du rameau, de part et d'autre.
        for (dx, dy) in [(-1, 1), (-2, 0), (1, 2), (2, 1), (0, -1)] {
            let tone = 0.9 + (texel_hash(i, (dx + 2) as usize, 183) % 4) as f32 * 0.07;
            image.plot(x + dx, top + dy, scale(PALE, tone));
        }
    }
    image
}
