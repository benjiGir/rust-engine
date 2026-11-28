//! La palmeraie et la savane aux baobabs (génération v5, lot L3).
use super::{Image, scale, texel_hash};

/// Le tronc du palmier : des anneaux de cicatrices, en travers.
pub(super) fn palm_bark() -> Image {
    let base = [0.5, 0.38, 0.24];
    let mut image = Image::filled(base);
    for y in 0..16 {
        for x in 0..16 {
            // Les anneaux ondulent d'un pixel.
            let level = (y + usize::from((x + 2) % 8 < 4)) % 4;
            let ring = [0.68, 1.2, 1.0, 0.94][level];
            let grain = 0.94 + (texel_hash(x, y, 168) % 5) as f32 * 0.03;
            image.set(x, y, scale(base, ring * grain));
        }
    }
    image
}

/// L'écorce du baobab : lisse et grise, de larges plis verticaux.
pub(super) fn baobab_bark() -> Image {
    let base = [0.55, 0.48, 0.42];
    let mut image = Image::filled(base);
    for y in 0..16 {
        for x in 0..16 {
            let fold = [1.0, 1.1, 1.14, 1.04, 0.92, 0.82, 0.9, 0.98][(x + y / 9) % 8];
            let grain = 0.95 + (texel_hash(x, y, 169) % 5) as f32 * 0.025;
            image.set(x, y, scale(base, fold * grain));
        }
    }
    image
}

/// L'herbe dorée, haute de deux blocs : une touffe de brins blonds, des épis clairs en tête.
pub(super) fn golden_grass(top: bool) -> Image {
    let straw = [0.82, 0.62, 0.22];
    let ear = [0.97, 0.85, 0.48];
    let mut image = Image::transparent();
    // Chaque brin : sa colonne au sol, son penchant et sa hauteur (sur les 32 pixels des deux blocs).
    let blades: [(i32, i32, i32); 8] = [
        (2, -1, 12),
        (3, -2, 24),
        (5, 0, 29),
        (7, 1, 18),
        (8, -1, 31),
        (10, 0, 22),
        (12, 2, 26),
        (14, 1, 9),
    ];
    for (i, &(x, lean, height)) in blades.iter().enumerate() {
        let tone = 0.8 + ((i * 3) % 5) as f32 * 0.09;
        let mut column = x;
        for h in 0..height {
            // Le brin se courbe de plus en plus en montant.
            column = x + (lean * h * h + 288 * lean.signum()) / 576;
            let y = if top { 31 - h } else { 15 - h };
            image.plot(column, y, scale(straw, tone * (0.8 + h as f32 * 0.011)));
        }
        if height >= 21 {
            for k in 0..4 {
                let h = height - k;
                let y = if top { 31 - h } else { 15 - h };
                image.plot(column, y, ear);
                if k % 2 == 1 {
                    image.plot(column + 1, y, scale(ear, 0.84));
                }
            }
        }
    }
    image
}
