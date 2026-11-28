//! La saulaie et la bambouseraie (génération v5, lot L3) : rameaux, cannes et roseaux.
use super::{Image, scale, texel_hash};

/// Des rameaux de saule : des brins verticaux continus d'une case à l'autre, bordés de petites
/// feuilles.
pub(super) fn willow_fronds() -> Image {
    let stem = [0.42, 0.52, 0.2];
    let leaf = [0.55, 0.74, 0.3];
    let mut image = Image::transparent();
    for (i, x) in [1i32, 4, 8, 11, 14].into_iter().enumerate() {
        for y in 0..16i32 {
            // Une ondulation qui reboucle sur la hauteur de la case.
            let sway = i32::from((y + 3 * i as i32) % 16 >= 8);
            image.plot(x + sway, y, stem);
            let h = texel_hash(i, y as usize, 158);
            if !h.is_multiple_of(3) {
                let side = if (y + i as i32) % 2 == 0 { -1 } else { 1 };
                let tone = 0.82 + (h >> 8) as f32 % 4.0 * 0.1;
                image.plot(x + sway + side, y, scale(leaf, tone));
            }
        }
    }
    image
}

/// La canne : un cylindre vert (seules les colonnes 6 à 9 se voient) avec deux nœuds.
pub(super) fn bamboo() -> Image {
    let base = [0.47, 0.66, 0.2];
    let mut image = Image::filled(base);
    for y in 0..16 {
        for x in 0..16 {
            let round = [0.74, 1.12, 1.0, 0.82][(x + 2) % 4];
            let node = match y % 8 {
                7 => 0.6,
                0 => 1.28,
                _ => 0.95 + (texel_hash(x, y, 163) % 5) as f32 * 0.025,
            };
            image.set(x, y, scale(base, round * node));
        }
    }
    image
}

/// Le bout coupé d'une canne : une paroi claire autour d'un creux sombre.
pub(super) fn bamboo_top() -> Image {
    let mut image = Image::filled([0.47, 0.66, 0.2]);
    for y in 6..10 {
        for x in 6..10 {
            let heart = (7..9).contains(&x) && (7..9).contains(&y);
            let color = if heart {
                [0.34, 0.3, 0.12]
            } else {
                [0.8, 0.76, 0.46]
            };
            image.set(x, y, color);
        }
    }
    image
}

/// Un bouquet de longues feuilles en fer de lance, qui partent du milieu de la case.
pub(super) fn bamboo_leaves() -> Image {
    let leaf = [0.46, 0.72, 0.2];
    let mut image = Image::transparent();
    let blades = [
        (-7, -3),
        (-6, 3),
        (-3, -7),
        (2, -7),
        (6, -4),
        (7, 1),
        (4, 6),
        (-3, 6),
    ];
    for (i, (dx, dy)) in blades.into_iter().enumerate() {
        let tone = 0.8 + (i % 4) as f32 * 0.13;
        for t in 1..=7 {
            let (x, y) = (8 + dx * t / 7, 8 + dy * t / 7);
            image.plot(x, y, scale(leaf, tone));
            if (2..6).contains(&t) {
                // L'épaisseur de la feuille, en travers de sa direction.
                let (ox, oy) = if dx.abs() > dy.abs() { (0, 1) } else { (1, 0) };
                image.plot(x + ox, y + oy, scale(leaf, tone * 0.84));
            }
        }
    }
    image
}

/// La pousse : un cône d'écailles qui sort de terre.
pub(super) fn bamboo_shoot() -> Image {
    let sheath = [0.62, 0.5, 0.26];
    let tip = [0.5, 0.74, 0.22];
    let mut image = Image::transparent();
    for y in 3..16i32 {
        let half = (y - 3) / 4;
        for x in 7 - half..=8 + half {
            let ring = if (y + (x - 7).abs()) % 4 == 0 {
                0.7
            } else {
                1.0
            };
            let color = if y < 7 { tip } else { sheath };
            image.plot(x, y, scale(color, ring));
        }
    }
    for (x, y) in [(5, 8), (10, 10), (4, 7), (11, 9)] {
        image.plot(x, y, tip);
    }
    image
}

/// Le roseau : des tiges droites et des feuilles étroites ; la tête porte des massettes brunes.
pub(super) fn reed(top: bool) -> Image {
    let stem = [0.5, 0.66, 0.26];
    let head = [0.46, 0.28, 0.12];
    let mut image = Image::transparent();
    for (i, x) in [2i32, 5, 8, 10, 13].into_iter().enumerate() {
        let from = if top { [5, 1, 3, 7, 2][i] } else { 0 };
        for y in from..16 {
            image.plot(x, y, scale(stem, 0.84 + (i % 3) as f32 * 0.13));
        }
        // Une feuille qui s'écarte de la tige.
        let side = if i % 2 == 0 { -1 } else { 1 };
        let base = if top { 15 } else { 12 - i as i32 };
        for k in 0..5 {
            image.plot(x + side * (1 + k / 3), base - k, scale(stem, 0.9));
        }
        if top && i % 2 == 1 {
            for y in from + 1..from + 6 {
                image.plot(x, y, head);
                image.plot(x + 1, y, scale(head, 0.8));
            }
        }
    }
    image
}
