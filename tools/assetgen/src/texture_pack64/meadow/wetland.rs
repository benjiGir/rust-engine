//! La saulaie et la bambouseraie en 64 pixels : rameaux, cannes, feuilles, pousses et roseaux.
use super::{Pixel, Plant, Point, Rgb, SIDE, mix, shade};
use crate::Rng;
use std::f32::consts::TAU;

const WILLOW: Rgb = [128, 164, 66];
const BAMBOO: Rgb = [112, 154, 50];
const REED: Rgb = [112, 142, 62];

pub(super) fn draw(name: &str) -> Option<Vec<Pixel>> {
    if matches!(name, "reed" | "reed_top") {
        let mut p = Plant::new(2 * SIDE);
        reed(&mut p);
        // Les deux cartes partagent la ligne de pixels à leur jonction.
        let (upper, lower) = p.pixels.split_at_mut(SIDE * SIDE);
        lower[..SIDE].copy_from_slice(&upper[(SIDE - 1) * SIDE..]);
        return Some(if name.ends_with("_top") { upper } else { lower }.to_vec());
    }
    let mut p = Plant::new(SIDE);
    match name {
        "willow_fronds" => fronds(&mut p),
        "bamboo" => cane(&mut p),
        "bamboo_top" => cut(&mut p),
        "bamboo_leaves" => leaves(&mut p),
        "bamboo_shoot" => shoot(&mut p),
        _ => return None,
    }
    Some(p.pixels)
}

/// De longs brins qui pendent, couverts de feuilles étroites ; le haut et le bas se raccordent.
fn fronds(p: &mut Plant) {
    for (i, (x, bend)) in [(7., 3.), (20., -4.), (33., 4.), (45., -3.), (57., 2.)]
        .into_iter()
        .enumerate()
    {
        let at = p.stem((x, -1.0), (x, 65.0), 0.95, bend, [112, 124, 52]);
        for j in 0..12 {
            let a = at((j as f32 + 0.3 * (i % 3) as f32) / 12.0);
            let side = if (i + j) % 2 == 0 { 1.0 } else { -1.0 };
            let tint = shade(WILLOW, 0.8 + 0.12 * ((i + 2 * j) % 4) as f32);
            p.blade(a, (a.0 + side * 5.4, a.1 + 8.6), 1.7, side * 1.1, tint, 0.0);
        }
    }
    let (first, remaining) = p.pixels.split_at_mut(SIDE);
    remaining[(SIDE - 2) * SIDE..].copy_from_slice(first);
}

/// La canne : un cylindre brillant centré sur les colonnes visibles (24 à 39), avec deux nœuds.
fn cane(p: &mut Plant) {
    p.paint((0., 0.), (63., 63.), |x, y, grain| {
        let across = ((x - 24.0) / 16.0).rem_euclid(1.0);
        let round = 0.7
            + 0.46 * (across * std::f32::consts::PI).sin()
            + 0.2 * (1.0 - ((across - 0.33) * 6.0).abs()).max(0.0);
        let level = y.rem_euclid(32.0);
        let node = if level >= 29.0 {
            0.62
        } else if level < 3.0 {
            1.24
        } else if level >= 27.0 {
            0.86
        } else {
            0.95 + 0.08 * grain
        };
        let streak = 1.0 - 0.07 * f32::from((x as u32 * 7) % 11 < 2);
        let tint = mix(BAMBOO, [166, 170, 70], (level / 64.0).clamp(0.0, 1.0));
        Some(shade(tint, round * node * streak))
    });
}

fn cut(p: &mut Plant) {
    p.paint((0., 0.), (63., 63.), |x, y, grain| {
        let radius = (x - 32.0).hypot(y - 32.0);
        let tint = if radius < 3.6 {
            [86, 74, 34]
        } else if radius < 7.4 {
            mix([204, 190, 118], [170, 160, 88], grain)
        } else {
            shade(BAMBOO, 0.9 + 0.2 * grain)
        };
        Some(tint)
    });
}

/// Des feuilles en fer de lance autour de quelques rameaux fins.
fn leaves(p: &mut Plant) {
    let mut rng = Rng::new(1601);
    for i in 0..7 {
        let a = TAU * i as f32 / 7.0 + 0.3;
        let end: Point = (32.0 + a.cos() * 16.0, 33.0 + a.sin() * 14.0);
        let at = p.stem((32.0, 36.0), end, 0.85, rng.signed() * 3.0, [134, 140, 62]);
        for j in 0..3 {
            let root = at(0.4 + 0.3 * j as f32);
            let turn = a + (j as f32 - 1.0) * 0.9 + rng.signed() * 0.35;
            let length = 14.0 + rng.next_f32() * 7.0;
            let tip = (
                root.0 + turn.cos() * length,
                root.1 + turn.sin() * length + 4.0,
            );
            let tint = shade(BAMBOO, 0.82 + rng.next_f32() * 0.42);
            p.blade(root, tip, 2.5, rng.signed() * 2.0, tint, 0.0);
        }
    }
}

fn shoot(p: &mut Plant) {
    for j in 0..6 {
        let y = 62.0 - j as f32 * 8.0;
        let width = 11.0 - j as f32 * 1.5;
        for side in [-1.0f32, 1.0] {
            let tint = shade([162, 128, 66], 0.88 + 0.07 * j as f32);
            p.blade(
                (32.0 + side * width * 0.7, y + 2.0),
                (32.0 - side * 1.5, y - 15.0),
                width * 0.55,
                side * 2.2,
                tint,
                0.0,
            );
        }
    }
    for (x, y, s) in [(30., 18., -1.0f32), (34., 24., 1.0), (31., 11., -0.4)] {
        p.blade(
            (32.0, y + 8.0),
            (x + s * 10.0, y - 6.0),
            2.4,
            s * 2.0,
            BAMBOO,
            0.0,
        );
    }
}

/// Des tiges droites sur deux blocs, des feuilles en ruban et trois massettes brunes.
fn reed(p: &mut Plant) {
    let mut rng = Rng::new(1613);
    for (i, (x, top)) in [(10., 50.), (21., 14.), (31., 30.), (42., 8.), (54., 38.)]
        .into_iter()
        .enumerate()
    {
        let foot = (x + (32.0 - x) * 0.2, 129.0);
        let lean = rng.signed() * 2.5;
        let at = p.stem(
            foot,
            (x, top),
            1.35,
            lean,
            shade(REED, 0.9 + 0.06 * i as f32),
        );
        for (t, side) in [(0.12f32, -1.0f32), (0.3, 1.0), (0.5, -1.0)] {
            let a = at(t + 0.04 * (i % 3) as f32);
            let tip = (
                a.0 + side * (8.0 + rng.next_f32() * 9.0),
                a.1 - 26.0 - rng.next_f32() * 20.0,
            );
            let tint = shade(REED, 0.82 + rng.next_f32() * 0.45);
            p.blade(a, tip, 1.8, side * 3.4, tint, 0.0);
        }
        if i % 2 == 1 {
            let head = at(0.9);
            p.ellipse((head.0, head.1), (3.0, 9.5), 0.0, [122, 78, 40]);
        }
    }
}
