//! La savane aux baobabs en 64 pixels : l'herbe dorée, haute de deux blocs.
use super::{Plant, Rgb, SIDE, mix};
use crate::Rng;

const STRAW: Rgb = [204, 160, 58];

pub(super) fn draw(name: &str) -> Option<Vec<super::Pixel>> {
    if !matches!(name, "golden_grass" | "golden_grass_top") {
        return None;
    }
    let mut p = Plant::new(2 * SIDE);
    golden(&mut p);
    // Les deux cartes partagent la ligne de pixels à leur jonction.
    let (upper, lower) = p.pixels.split_at_mut(SIDE * SIDE);
    lower[..SIDE].copy_from_slice(&upper[(SIDE - 1) * SIDE..]);
    Some(if name.ends_with("_top") { upper } else { lower }.to_vec())
}

/// Une touffe serrée de brins blonds, dominée par des tiges à épis clairs.
fn golden(p: &mut Plant) {
    let mut rng = Rng::new(1619);
    for _ in 0..24 {
        let root = (18.0 + rng.next_f32() * 28.0, 129.0);
        let tip = (3.0 + rng.next_f32() * 58.0, 30.0 + rng.next_f32() * 76.0);
        let tint = mix([146, 106, 36], [228, 188, 82], rng.next_f32());
        let width = 1.0 + rng.next_f32() * 0.9;
        p.blade(root, tip, width, rng.signed() * 7.0, tint, 0.0);
    }
    for (x, top) in [
        (7., 34.),
        (18., 12.),
        (29., 24.),
        (39., 6.),
        (49., 18.),
        (58., 44.),
    ] {
        let foot = (x + (32.0 - x) * 0.4, 129.0);
        let at = p.stem(foot, (x, top), 0.9, rng.signed() * 4.0, STRAW);
        for j in 0..8 {
            let pos = at(0.83 + j as f32 * 0.024);
            let side = if j % 2 == 0 { -1.6 } else { 1.6 };
            p.ellipse(
                (pos.0 + side, pos.1),
                (1.4, 2.8),
                side * 0.22,
                [244, 212, 122],
            );
        }
    }
}
