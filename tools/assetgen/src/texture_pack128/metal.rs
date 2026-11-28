//! Métaux coulés puis rectifiés : aplats doux, grain de brossage et chants biseautés.
use crate::textures::texel_hash;

use super::{Pixel, SIDE};

pub(super) fn block(name: &str) -> Option<Vec<Pixel>> {
    let (face, sheen, seed) = match name {
        "iron_block" => ([151., 166., 172.], [222., 232., 232.], 691),
        "copper_block" => ([169., 91., 57.], [243., 170., 113.], 692),
        "gold_block" => ([216., 161., 49.], [255., 230., 147.], 693),
        _ => return None,
    };
    let mix = |base: [f32; 3], bevel: [f32; 3], amount: f32| {
        std::array::from_fn(|c| base[c] + (bevel[c] - base[c]) * amount)
    };
    let dark = face.map(|c| c * 0.62);
    let plate = (0..SIDE * SIDE)
        .map(|i| {
            let (x, y) = (i % SIDE, i / SIDE);
            let rim = x.min(y).min(SIDE - 1 - x).min(SIDE - 1 - y);
            let light_edge = x.min(y) <= (SIDE - 1 - x).min(SIDE - 1 - y);
            let (u, v) = (x as f32 / SIDE as f32, y as f32 / SIDE as f32);
            let reflection = (1.0 - (v - 0.34 + 0.19 * u).abs() * 1.65).max(0.0).powi(3);
            // Les rayures suivent la même direction, avec un contraste inférieur au reflet.
            let brush_at = |col| (texel_hash(col, y, seed) % 17) as f32 - 8.;
            let t = (x % 32) as f32 / 32.;
            let brush = brush_at(x / 32) * (1. - t) + brush_at(x / 32 + 1) * t;
            let mut rgb = match rim {
                0 => dark,
                1..=4 if light_edge => mix(face, sheen, (5 - rim) as f32 * 0.20),
                1..=4 => mix(face, dark, (5 - rim) as f32 * 0.18),
                _ => mix(face, sheen, 0.09 + reflection * 0.29).map(|c| c + brush * 0.43),
            };
            // De petits rivets affleurent aux quatre coins.
            let dx = x.min(SIDE - 1 - x) as f32 - 11.5;
            let dy = y.min(SIDE - 1 - y) as f32 - 11.5;
            let distance = dx.hypot(dy);
            if distance < 5.4 {
                let nx = if x < SIDE / 2 { dx } else { -dx };
                let ny = if y < SIDE / 2 { dy } else { -dy };
                rgb = if distance > 4.0 {
                    mix(dark, rgb, (distance - 4.0) / 1.4)
                } else {
                    mix(face, sheen, (0.48 - (nx + ny) * 0.11).clamp(0.0, 1.0))
                };
            }
            let [r, g, b] = rgb.map(|c| c.round().clamp(0., 255.) as u8);
            [r, g, b, 255]
        })
        .collect();
    Some(plate)
}
