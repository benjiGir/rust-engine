//! Sols meubles peints à la main sur la grille 128 : gravier, argile et sables.
//! Chaque matière a sa structure propre (cailloux distincts, fissures de séchage,
//! grains de quartz). Le relief est calculé ici, le moteur n'ayant pas de normales.
use super::{
    Pixel, SIDE,
    material::{Atlas, Surface, rgba},
};
use crate::textures::{periodic_noise, texel_hash};

fn noise(u: f32, v: f32, frequency: i32, seed: u64) -> f32 {
    periodic_noise(
        u.rem_euclid(1.0) * frequency as f32,
        v.rem_euclid(1.0) * frequency as f32,
        frequency,
        seed,
    )
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|c| a[c] + (b[c] - a[c]) * t.clamp(0.0, 1.0))
}

fn hash01(x: usize, y: usize, seed: u64) -> f32 {
    (texel_hash(x, y, seed) & 0xffff) as f32 / 65535.0
}

/// Cellule de Voronoï périodique : distance au centre, distance au bord et identité.
struct Cell {
    distance: f32,
    edge: f32,
    dx: f32,
    dy: f32,
    id: u64,
}

fn cell(u: f32, v: f32, frequency: i32, seed: u64) -> Cell {
    let (u, v) = (
        u.rem_euclid(1.0) * frequency as f32,
        v.rem_euclid(1.0) * frequency as f32,
    );
    let (ix, iy) = (u.floor() as i32, v.floor() as i32);
    let mut best = Cell {
        distance: f32::MAX,
        edge: 0.0,
        dx: 0.0,
        dy: 0.0,
        id: 0,
    };
    let mut second = f32::MAX;
    for y in iy - 1..=iy + 1 {
        for x in ix - 1..=ix + 1 {
            let id = texel_hash(
                x.rem_euclid(frequency) as usize,
                y.rem_euclid(frequency) as usize,
                seed,
            );
            let dx = u - x as f32 - 0.15 - (id & 255) as f32 / 300.0;
            let dy = v - y as f32 - 0.15 - ((id >> 8) & 255) as f32 / 300.0;
            let distance = dx.hypot(dy);
            if distance < best.distance {
                second = best.distance;
                best = Cell {
                    distance,
                    edge: 0.0,
                    dx,
                    dy,
                    id,
                };
            } else {
                second = second.min(distance);
            }
        }
    }
    best.edge = second - best.distance;
    best
}

/// Couleur, échantillon d'atlas et force du grain d'un pixel.
type Shade = ([f32; 3], Surface, f32);

pub(super) fn draw(name: &str, atlas: &Atlas) -> Option<Vec<Pixel>> {
    let make: fn(f32, f32, usize, usize) -> Shade = match name {
        "gravel" => gravel,
        "clay" => clay,
        "sand" => |u, v, x, y| sand(u, v, x, y, [219.0, 197.0, 150.0]),
        "red_sand" => |u, v, x, y| sand(u, v, x, y, [186.0, 112.0, 70.0]),
        _ => return None,
    };
    Some(
        (0..SIDE * SIDE)
            .map(|i| {
                let (x, y) = (i % SIDE, i / SIDE);
                let (u, v) = (x as f32 / SIDE as f32, y as f32 / SIDE as f32);
                let (color, surface, amount) = make(u, v, x, y);
                atlas.detail(rgba(color, 255), surface, x, y, amount)
            })
            .collect(),
    )
}

/// Cailloux arrondis de teintes variées, posés sur un fond de sable sombre.
fn gravel(u: f32, v: f32, x: usize, y: usize) -> Shade {
    const PALETTE: [[f32; 3]; 8] = [
        [128.0, 126.0, 120.0],
        [98.0, 97.0, 95.0],
        [160.0, 154.0, 140.0],
        [141.0, 118.0, 92.0],
        [112.0, 108.0, 102.0],
        [178.0, 168.0, 148.0],
        [86.0, 88.0, 90.0],
        [150.0, 132.0, 108.0],
    ];
    let warp = (noise(u, v, 6, 11) - 0.5) * 0.03;
    // Deux couches : de gros galets, puis des graviers qui comblent les creux.
    let big = cell(u + warp, v - warp, 7, 101);
    let small = cell(u - warp, v + warp, 17, 202);
    let bed = mix(
        [74.0, 68.0, 58.0],
        [112.0, 100.0, 82.0],
        noise(u, v, 41, 5) * 0.8 + hash01(x, y, 9) * 0.2,
    );
    let (mut color, mut light) = (bed, 1.0);
    for (layer, size, min_edge) in [(&small, 0.34, 0.06), (&big, 0.5, 0.10)] {
        let pebble = PALETTE[(layer.id >> 17) as usize % PALETTE.len()];
        // Chaque caillou a son propre éclat, sa taille et un dôme éclairé par le haut gauche.
        let reach = size * (0.70 + ((layer.id >> 28) & 7) as f32 * 0.05);
        let inside = ((reach - layer.distance) / 0.05).clamp(0.0, 1.0);
        let body = (layer.edge / min_edge).clamp(0.0, 1.0);
        let cover = inside * body.sqrt();
        if cover <= 0.0 {
            continue;
        }
        let dome = (1.0 - (layer.distance / reach).powi(2)).max(0.0).sqrt();
        let lit = 0.62 + dome * 0.38 - (layer.dx + layer.dy) * 0.32;
        let speck = hash01(x, y, layer.id) * 0.14 - 0.07;
        color = mix(color, pebble, cover);
        light = light * (1.0 - cover) + (lit + speck) * cover;
        // Le dessous d'un caillou porte une ombre sur le fond.
        if std::ptr::eq(layer, &big) && cover < 1.0 {
            light *= 1.0 - (1.0 - cover) * 0.25;
        }
    }
    (color.map(|c| c * light), Surface::Stone, 0.20)
}

/// Argile compacte : teintes grises qui virent à l'ocre, traînées de lissage
/// et fines fissures de séchage.
fn clay(u: f32, v: f32, x: usize, y: usize) -> Shade {
    let warp = (noise(u, v, 5, 31) - 0.5) * 0.06;
    let patch = noise(u, v, 4, 33);
    let smear = noise(u + warp, v * 0.35, 9, 34);
    let mut color = mix(
        [151.0, 150.0, 148.0],
        [178.0, 160.0, 136.0],
        patch * 0.8 + smear * 0.2,
    );
    color = mix(
        color,
        [138.0, 146.0, 152.0],
        ((noise(u, v, 3, 36) - 0.6) * 3.0).clamp(0.0, 0.35),
    );
    let mut light = 0.96 + (smear - 0.5) * 0.14 + (noise(u, v, 29, 35) - 0.5) * 0.07;
    // Plaques de séchage : seules certaines arêtes se fendent.
    let plate = cell(u + warp, v - warp, 4, 303);
    let crack_here = noise(u, v, 8, 37) > 0.42;
    let crack = if crack_here {
        (1.0 - plate.edge / 0.045).clamp(0.0, 1.0)
    } else {
        0.0
    };
    light *= 1.0 - crack * 0.38;
    // Bord relevé de la plaque, du côté éclairé.
    light +=
        (1.0 - (plate.edge - 0.06).abs() / 0.05).clamp(0.0, 1.0) * 0.03 * (plate.dy - plate.dx);
    let grit = hash01(x, y, 38);
    if grit > 0.985 {
        light *= 1.18;
    } else if grit < 0.012 {
        light *= 0.78;
    }
    (color.map(|c| c * light), Surface::Clay, 0.34)
}

/// Sable de quartz : ondulations très douces et grains clairs, sombres ou rouillés.
fn sand(u: f32, v: f32, x: usize, y: usize, base: [f32; 3]) -> Shade {
    let warp = (noise(u, v, 4, 51) - 0.5) * 0.18;
    let ripple = ((v * 7.0 + warp * 3.0 + u * 1.0) * std::f32::consts::TAU).sin();
    let patch = noise(u, v, 5, 52);
    let mut color = mix(
        base.map(|c| c * 0.94),
        base.map(|c| (c * 1.05).min(250.0)),
        patch,
    );
    let grain = hash01(x, y, 53);
    let mut light = 0.98 + ripple * 0.03 + (noise(u, v, 37, 54) - 0.5) * 0.08;
    match grain {
        g if g < 0.05 => {
            color = mix(color, [92.0, 70.0, 50.0], 0.55);
        }
        g if g < 0.09 => {
            color = mix(color, [120.0, 105.0, 90.0], 0.40);
        }
        g if g > 0.96 => {
            color = mix(color, [248.0, 244.0, 232.0], 0.35);
        }
        g if g > 0.90 => light *= 1.05,
        _ => {}
    }
    (color.map(|c| c * light), Surface::Sand, 0.22)
}
