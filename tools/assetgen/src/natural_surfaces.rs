//! Matières périodiques dessinées à leur résolution native (16, 32 et 64).
use crate::Rng;
use std::f32::consts::TAU;

type Pixel = [u8; 4];

pub fn draw(name: &str, side: usize) -> Option<Vec<Pixel>> {
    match name {
        "moss_block" | "moss_carpet" => Some(moss(side, name == "moss_carpet")),
        "lava" => Some(lava(side)),
        _ => None,
    }
}

fn mix(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t.clamp(0., 1.))
}

fn pixel(c: [f32; 3]) -> Pixel {
    [c[0] as u8, c[1] as u8, c[2] as u8, 255]
}

fn moss(side: usize, carpet: bool) -> Vec<Pixel> {
    let mut rng = Rng::new(6111);
    let tufts: Vec<_> = (0..52)
        .map(|_| (rng.next_f32(), rng.next_f32(), rng.next_f32()))
        .collect();
    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let (u, v) = (x as f32 / side as f32, y as f32 / side as f32);
            let mut nearest = (f32::MAX, 0., 0., 0.);
            for &(tx, ty, tone) in &tufts {
                let dx = (u - tx + 0.5).rem_euclid(1.) - 0.5;
                let dy = (v - ty + 0.5).rem_euclid(1.) - 0.5;
                let d = dx * dx + dy * dy;
                if d < nearest.0 {
                    nearest = (d, dx, dy, tone);
                }
            }
            let (d, dx, dy, tone) = nearest;
            // Des coussinets avec des creux humides, jamais des bandes de gazon.
            let cushion = (1. - d.sqrt() * 8.).clamp(0., 1.);
            let broad = ((u * TAU).sin() * (v * (2. * TAU) + 0.8).cos() + 1.) * 0.5;
            let shade = (0.16 + 0.54 * cushion + 0.16 * broad + 0.12 * tone - dy * 1.5 - dx * 0.45)
                .clamp(0., 1.);
            let mut c = mix([28., 48., 23.], [120., 151., 57.], shade);
            let grain = rng.next_f32();
            // À haute résolution, de minuscules rameaux rayonnent depuis chaque touffe.
            let angle = dy.atan2(dx);
            let frond = (angle * 7. + d.sqrt() * 90.).sin();
            if frond > 0.70 && cushion > 0.25 {
                c = mix(c, [148., 169., 76.], 0.28 + grain * 0.16);
            } else if grain < 0.14 {
                c = mix(c, [22., 45., 25.], 0.35);
            }
            let mut p = pixel(c);
            if carpet && cushion < 0.09 && tone < 0.32 {
                p[3] = 0;
            }
            pixels.push(p);
        }
    }
    pixels
}

fn lava(side: usize) -> Vec<Pixel> {
    let mut pixels = Vec::with_capacity(side * side);
    for y in 0..side {
        for x in 0..side {
            let p = [x as f32 / side as f32 * 4., y as f32 / side as f32 * 4.];
            let material = crate::lava_material::sample(p, 0., 1. / side as f32, 4);
            let srgb = material.color.map(|c| {
                let c = if c <= 0.0031308 {
                    c * 12.92
                } else {
                    1.055 * c.powf(1. / 2.4) - 0.055
                };
                c.clamp(0., 1.) * 255.
            });
            // Le générateur de PNG n'a pas besoin du relief ; l'aperçu l'utilise.
            let _ = (material.crust, material.slope);
            pixels.push(pixel(srgb));
        }
    }
    pixels
}
