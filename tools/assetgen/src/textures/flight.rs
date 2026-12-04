//! Les faces d'Envol, dessinées à la définition de chaque pack.
use std::path::{Path, PathBuf};

use crate::mechanical_art::{Canvas, Mat::*};

use super::{Image, SIZE};

pub const NAMES: [&str; 33] = [
    "canvas",
    "brazier",
    "brazier_top",
    "ember_engine",
    "ember_engine_top",
    "rotor",
    "rotor_front",
    "blade",
    "flight_deck",
    "flight_deck_top",
    "altimeter",
    "altimeter_top",
    "wing",
    "fin",
    "elevator",
    "gyroscope",
    "gyroscope_top",
    "aerolith",
    "aerolith_ore",
    "wheel",
    "wheel_side",
    "winch",
    "winch_top",
    "swivel",
    "swivel_top",
    "mooring_out",
    "mooring_out_top",
    "mooring_out_front",
    "mooring_out_back",
    "mooring_in",
    "mooring_in_top",
    "mooring_in_front",
    "mooring_in_back",
];
const SHARD: &str = "aerolith_shard";

fn cloth(c: &mut Canvas, name: &str) {
    for y in [0., 8.] {
        c.rect([0., y, 16., 0.9], Linen, 0.77);
        for x in 0..8 {
            c.rect([x as f32 * 2. + 0.5, y + 0.9, 0.9, 0.65], Linen, 1.18);
        }
    }
    if name == "canvas" {
        c.rect([0., 0., 0.85, 16.], Linen, 0.84);
        return;
    }
    for x in [2., 7., 13.] {
        c.line((x, 0.), (x + 1., 16.), 1.15, Linen, 0.88);
        c.line((x + 0.55, 0.), (x + 1.55, 16.), 0.48, Linen, 1.12);
    }
    match name {
        "wing" => {
            c.rect([0., 0., 16., 2.5], Enamel, 1.);
            c.rect([0., 6., 16., 1.], Wood, 0.76);
        }
        "fin" => {
            c.line((0., 14.), (16., 1.), 2.4, Enamel, 1.04);
            c.rect([0., 0., 2.25, 16.], Wood, 0.76);
        }
        _ => {
            c.rect([0., 10.5, 16., 5.5], Oxide, 1.06);
            c.rect([0., 10.5, 16., 0.7], CastIron, 0.7);
            c.rect([0., 6., 16., 1.2], Oxide, 0.92);
            for x in [2.5, 8.5, 13.5] {
                c.bolt(x, 11.6);
            }
        }
    }
}

fn bearing(c: &mut Canvas, x: f32, y: f32, r: f32) {
    c.disk(x, y, r, Black, 1.);
    c.disk(x, y, r - 0.45, Brass, 1.03);
    c.disk(x, y + 0.2, r - 1.1, Steel, 0.69);
    c.disk(x - 0.08, y - 0.08, r * 0.46, Iron, 0.99);
    c.disk(x, y, r * 0.24, Black, 0.94);
}

fn dial(c: &mut Canvas, x: f32, y: f32, r: f32) {
    c.disk(x, y, r, Black, 1.);
    c.disk(x, y, r - 0.35, Brass, 1.12);
    c.disk(x, y + 0.15, r - 0.95, Linen, 1.03);
    for step in 0..9 {
        let angle = (25. + 33. * step as f32).to_radians();
        let (s, a) = angle.sin_cos();
        c.line(
            (x + a * (r - 1.15), y - s * (r - 1.15)),
            (x + a * (r - 1.8), y - s * (r - 1.8)),
            0.38,
            CastIron,
            0.9,
        );
    }
    c.line((x, y), (x + r * 0.43, y - r * 0.48), 0.7, Oxide, 0.96);
    c.disk(x, y, 0.48, Black, 1.);
}

fn drive(c: &mut Canvas, name: &str) {
    match name {
        "brazier" => {
            c.panel([2., 2., 12., 5.7], CastIron);
            for x in [3.5, 6.5, 9.5, 12.5] {
                c.rect([x - 0.7, 3.2, 1.4, 3.4], Black, 1.);
                c.rect([x - 0.55, 5.2, 1.1, 0.7], Hot, 0.65);
                c.bolt(x, 7.);
            }
            c.panel([3., 13., 10., 3.], Copper);
        }
        "brazier_top" => {
            c.panel([2., 2., 12., 12.], Iron);
            c.rect([4., 4., 8., 8.], Black, 0.78);
            for (x, y, r) in [
                (5.4, 6.6, 1.2),
                (7.2, 5.7, 1.3),
                (9.5, 6.9, 1.45),
                (6.6, 9.8, 1.35),
                (9., 9.35, 1.2),
                (10.4, 10.5, 0.85),
            ] {
                c.disk(x, y, r, Oxide, 0.77);
                c.line(
                    (x - r / 2., y + 0.15),
                    (x + r * 0.45, y - 0.35),
                    0.65,
                    Hot,
                    0.78,
                );
            }
        }
        "ember_engine" => {
            c.panel([1., 1., 14., 14.], CastIron);
            c.panel([3.5, 4.5, 9., 7.], Black);
            for i in 0..6 {
                let x = 4.1 + i as f32 * 1.4;
                c.line((x, 10.4), (x + 0.9, 5.6), 1.25, Copper, 1.05);
                c.line((x, 10.), (x + 0.75, 5.8), 0.4, Brass, 1.03);
            }
            for y in [2.2, 13.8] {
                c.panel([1.5, y - 0.8, 13., 1.6], Steel);
                c.bolt(3., y);
                c.bolt(13., y);
            }
        }
        "ember_engine_top" | "rotor_front" => {
            bearing(c, 8., 8., 4.);
            for (x, y) in [(5., 5.), (11., 5.), (5., 11.), (11., 11.)] {
                c.bolt(x, y);
            }
        }
        "rotor" => {
            c.panel([3.8, 3.8, 8.4, 8.4], CastIron);
            for y in [4.5, 10.5] {
                c.rect([3.8, y, 8.4, 1.], Brass, 0.92);
            }
            c.panel([5.75, 5.75, 4.5, 4.5], Steel);
            c.bolt(8., 8.);
        }
        _ => {
            for y in [3.6, 7.1, 11.8] {
                c.line((0., y), (16., y + 0.35), 0.55, Wood, 0.68);
                c.line((0., y + 0.55), (16., y + 0.9), 0.4, Wood, 1.16);
            }
            c.rect([6., 0., 4., 16.], Wood, 1.13);
            for y in [0., 13.8] {
                c.panel([0., y, 16., 2.2], Copper);
                c.bolt(7.5, y + 0.75);
                c.bolt(11.5, y + 1.25);
            }
        }
    }
}

fn instruments(c: &mut Canvas, name: &str) {
    match name {
        "flight_deck" => {
            c.panel([1., 4., 14., 3.1], Brass);
            c.panel([5., 7., 6., 9.], Wood);
            c.line((6., 8.), (10., 14.), 1.05, Steel, 0.84);
            c.bolt(3.5, 5.5);
            c.bolt(12.5, 5.5);
        }
        "flight_deck_top" => {
            c.panel([1., 3., 14., 10.], Enamel);
            dial(c, 8., 7., 3.2);
            for x in [4., 12.] {
                c.panel([x - 1., 5.9, 2., 2.2], Brass);
                c.disk(x, 10.5, 0.67, Oxide, 1.24);
            }
        }
        "altimeter" => {
            c.panel([3., 6., 10., 10.], Brass);
            dial(c, 8., 10.4, 3.55);
        }
        "altimeter_top" => dial(c, 8., 8., 4.85),
        "gyroscope" => {
            c.panel([2., 2., 12., 14.], Enamel);
            for (mat, shade, width) in [(Black, 1., 1.65), (Brass, 1.12, 0.75)] {
                c.paint(mat, shade, |x, y| {
                    let x = x - 8.;
                    let y = y - 8.5;
                    ((x / 4.8).hypot((y - x * 0.43) / 2.7) - 1.).abs() < width / 4.
                });
            }
            c.disk(8., 8.5, 2.1, Steel, 0.98);
            c.disk(7.65, 8.15, 1.27, Brass, 1.16);
        }
        _ => {
            c.panel([2., 2., 12., 12.], Enamel);
            bearing(c, 8., 8., 5.);
            c.line((4., 8.), (12., 8.), 1., Brass, 1.05);
            c.disk(8., 8., 1.6, Iron, 1.05);
        }
    }
}

fn wheel(c: &mut Canvas, side: usize, tread: bool) {
    // The side UVs are planar; the tread wraps once around the tyre.
    let scale = 16. / side as f32;
    let soft = |distance: f32, edge: f32| ((edge - distance) / scale + 0.5).clamp(0., 1.);
    for y in 0..side {
        for x in 0..side {
            let u = (x as f32 + 0.5) * scale;
            let v = (y as f32 + 0.5) * scale;
            let px = &mut c.pixels[x + y * side];
            let grain = (f32::from(px[0]) - 60.) * 0.24;
            let [r, g, b] = if tread {
                let lateral = u - 8.;
                let stagger = 1.5 + lateral.abs() * 0.34;
                let channel = (v - stagger + 2.).rem_euclid(4.) - 2.;
                let groove = soft(channel.abs(), 0.46) * soft(lateral.abs(), 7.55);
                let shoulder = soft((lateral.abs() - 6.85).abs(), 0.25);
                let abrasion = soft((channel - 0.67).abs(), 0.20);
                let dust = (u * 0.34).cos() * (v * std::f32::consts::TAU / 16.).cos() * 3.;
                let value = 66. + grain + abrasion * 9. - groove * 34. - shoulder * 12. + dust;
                [value, value + 1., value + 2.]
            } else {
                let (dx, dy) = (u - 8., v - 8.);
                let radius = dx.hypot(dy);
                let angle = dy.atan2(dx);
                if radius >= 6.10 {
                    let grooves =
                        soft((radius - 6.66).abs(), 0.14) + soft((radius - 7.55).abs(), 0.13);
                    let shoulder = ((radius - 7.1) / 0.9).clamp(0., 1.);
                    let value = 59. + grain + shoulder * 13. - grooves * 11.;
                    [value, value + 1., value + 2.]
                } else if radius >= 4.64 {
                    let lip = soft((radius - 5.12).abs(), 0.23) + soft((radius - 5.91).abs(), 0.22);
                    let tool_marks = (radius * 37.).sin() * 2.5;
                    let value = 108. + grain + lip * 32. + tool_marks;
                    [value - 5., value + 2., value + 5.]
                } else if radius < 2.35 {
                    // Laiton patiné, niveau du capuchon, puis rondelle d'acier.
                    let lip = soft((radius - 1.34).abs(), 0.17) * 22.;
                    if radius < 1.46 {
                        [137. + lip + grain, 106. + lip + grain, 64. + lip + grain]
                    } else {
                        let value = 99. + lip + grain;
                        [value - 3., value + 3., value + 6.]
                    }
                } else {
                    // Rayons de la même largeur que ceux du modèle, pour la vignette du bloc.
                    let spoke_angle = (angle - 0.16 + std::f32::consts::FRAC_PI_6)
                        .rem_euclid(std::f32::consts::FRAC_PI_3)
                        - std::f32::consts::FRAC_PI_6;
                    let width = 0.85 - (radius - 1.73) * 0.086;
                    let on_spoke = soft(spoke_angle.sin().abs() * radius, width);
                    let value = 41. + grain + on_spoke * 69.;
                    [value - 3., value + 1., value + 4.]
                }
            };
            *px = [r as u8, g as u8, b as u8, 255];
        }
    }
    if !tread {
        for i in 0..6 {
            let (s, a) = (i as f32 * std::f32::consts::FRAC_PI_3 + 0.16).sin_cos();
            c.bolt(8. + a * 1.86, 8. + s * 1.86);
        }
    }
}

fn fittings(c: &mut Canvas, name: &str) {
    match name {
        "winch" => {
            c.panel([2., 1., 12., 13.], CastIron);
            c.rect([4., 3., 8., 8.5], Linen, 0.76);
            for i in 0..6 {
                let y = 3.5 + i as f32 * 1.35;
                c.line((4., y + 0.5), (12., y), 1.05, Linen, 0.92);
                c.line((4., y + 0.22), (12., y - 0.28), 0.38, Linen, 1.13);
            }
            for x in [2., 12.] {
                c.panel([x, 2., 2., 11.5], Steel);
                c.bolt(x + 1., 4.);
                c.bolt(x + 1., 12.);
            }
        }
        "winch_top" | "swivel_top" => {
            c.panel(
                [2., 2., 12., 12.],
                if name == "winch_top" { Wood } else { Steel },
            );
            bearing(c, 8., 8., 4.15);
            for (x, y) in [(3.5, 3.5), (12.5, 3.5), (3.5, 12.5), (12.5, 12.5)] {
                c.bolt(x, y);
            }
        }
        _ => {
            c.panel([0., 1., 16., 14.], Steel);
            c.rect([0., 6., 16., 4.], Brass, 0.94);
            c.rect([0., 8.5, 16., 0.6], Black, 0.78);
            for x in [2., 8., 14.] {
                for y in [3.5, 12.5] {
                    c.bolt(x, y);
                }
            }
        }
    }
}

fn mooring(c: &mut Canvas, name: &str) {
    let output = name.starts_with("mooring_out");
    let enamel = if output { Oxide } else { Enamel };
    c.panel([0.3, 0.3, 15.4, 15.4], enamel);
    for (x, y) in [(1.8, 1.8), (14.2, 1.8), (1.8, 14.2), (14.2, 14.2)] {
        c.bolt(x, y);
    }
    if name.ends_with("_front") {
        c.panel([3., 3., 10., 10.], if output { Brass } else { Iron });
        if output {
            c.polygon(
                &[
                    (8., 4.),
                    (11.4, 6.),
                    (11.4, 10.),
                    (8., 12.),
                    (4.6, 10.),
                    (4.6, 6.),
                ],
                Brass,
                0.76,
            );
            c.polygon(
                &[
                    (8., 5.1),
                    (10.45, 6.65),
                    (10.45, 9.25),
                    (8., 10.85),
                    (5.55, 9.25),
                    (5.55, 6.65),
                ],
                Iron,
                1.09,
            );
            c.line((6., 7.), (8., 5.6), 0.62, Iron, 1.34);
            c.rect([7., 7.4, 2., 1.2], CastIron, 0.84);
        } else {
            c.disk(8., 8., 4.12, Steel, 0.82);
            c.disk(8., 8., 3.45, Black, 0.61);
            c.disk(8., 8.2, 2.35, Enamel, 0.58);
            c.line((6.9, 6.65), (9.1, 6.65), 0.65, Iron, 0.82);
        }
    } else if name.ends_with("_back") {
        c.panel([3., 4., 10., 8.], CastIron);
        for x in [5., 8., 11.] {
            c.disk(x, 8., 1.2, if output { Brass } else { Iron }, 0.93);
            c.disk(x, 8., 0.57, Black, 1.);
        }
    } else {
        c.panel([2., 4., 12., 8.], CastIron);
        let top = name.ends_with("_top");
        let (tail, tip) = if output { (11., 5.) } else { (5., 11.) };
        let barb = (tail + tip) * 0.5;
        let material = if output { Brass } else { Iron };
        let point = |depth, across| {
            if top {
                (across, depth)
            } else {
                (depth, across)
            }
        };
        let arrow = point(tip, 8.);
        c.line(point(tail, 8.), arrow, 1.3, material, 1.11);
        c.line(point(barb, 5.65), arrow, 1.2, material, 1.11);
        c.line(point(barb, 10.35), arrow, 1.2, material, 1.11);
        if top {
            c.rect([3., 13., 10., 0.85], material, 0.81);
        }
    }
}

fn rocks(c: &mut Canvas, side: usize, name: &str) {
    // Facets are defined in the same 0..16 space as the model faces.
    let slivers = [
        (3.2, 3.6, 1.4, 2.2),
        (11.9, 3., 1.1, 1.6),
        (9.15, 7.6, 1.6, 2.45),
        (3.8, 12.3, 1.45, 1.65),
        (12.7, 12.15, 1.2, 2.1),
    ];
    for y in 0..side {
        for x in 0..side {
            let u = (x as f32 + 0.5) * 16. / side as f32;
            let v = (y as f32 + 0.5) * 16. / side as f32;
            let p = &mut c.pixels[x + y * side];
            let (a, b) = if name == "aerolith_ore" {
                let Some((a, b)) = slivers.iter().find_map(|&(cx, cy, w, h)| {
                    let b = (v - cy) / h;
                    let a = (u - cx + (v - cy) * 0.33) / w;
                    (a.abs() + b.abs() * 0.7 < 1.).then_some((a, b))
                }) else {
                    continue;
                };
                (a, b)
            } else if name == SHARD {
                let b = (v - 7.8) / 6.4;
                let a = (u - 8. + (v - 8.) * 0.32) / 3.7;
                if a.abs() + b.abs() * 0.78 > 1. {
                    continue;
                }
                (a, b)
            } else {
                if v > 13. {
                    continue;
                }
                let b = (v - 7.5) / 6.;
                ((u - 8.) / 3.2 + b * 0.19, b)
            };
            let mut rgb = if b < a * 0.35 - 0.48 {
                [150., 218., 222.]
            } else if a < -0.36 {
                [76., 151., 164.]
            } else if a < 0.08 {
                [110., 197., 195.]
            } else if b > 0.54 + a * 0.21 {
                [46., 111., 126.]
            } else {
                [58., 139., 155.]
            };
            let wave = (u * 1.56 - v * 3.7).sin() * 3.;
            if (a - 0.08).abs() < 0.09 && b < 0.4 {
                rgb = [176., 226., 226.];
            }
            let [r, g, b] = rgb.map(|p| (p + wave) as u8);
            *p = [r, g, b, 255];
        }
    }
}

pub(crate) fn draw(name: &str, side: usize, item: bool) -> Option<Vec<[u8; 4]>> {
    let mut c = if item {
        if name != SHARD {
            return None;
        }
        Canvas::transparent(side)
    } else {
        Canvas::new(
            side,
            match name {
                "canvas" | "wing" | "fin" | "elevator" => Linen,
                "blade" | "flight_deck" | "flight_deck_top" | "winch" | "winch_top" => Wood,
                "aerolith" => Steel,
                "aerolith_ore" => Stone,
                "wheel" | "wheel_side" | "brazier" | "brazier_top" => CastIron,
                _ if NAMES.contains(&name) => Steel,
                _ => return None,
            },
        )
    };
    match name {
        "canvas" | "wing" | "fin" | "elevator" => cloth(&mut c, name),
        "brazier" | "brazier_top" | "ember_engine" | "ember_engine_top" | "rotor"
        | "rotor_front" | "blade" => drive(&mut c, name),
        "flight_deck" | "flight_deck_top" | "altimeter" | "altimeter_top" | "gyroscope"
        | "gyroscope_top" => instruments(&mut c, name),
        "wheel" | "wheel_side" => wheel(&mut c, side, name == "wheel"),
        "winch" | "winch_top" | "swivel" | "swivel_top" => fittings(&mut c, name),
        "aerolith" | "aerolith_ore" | SHARD => rocks(&mut c, side, name),
        _ => mooring(&mut c, name),
    }
    Some(c.pixels)
}

pub(super) fn generate(root: &Path) -> Vec<(PathBuf, Image)> {
    NAMES
        .into_iter()
        .map(|name| (name, "textures"))
        .chain([(SHARD, "items")])
        .map(|(name, kind)| {
            let pixels = draw(name, SIZE, kind == "items")
                .unwrap()
                .try_into()
                .unwrap();
            (
                root.join(format!("mods/envol/{kind}/{name}.png")),
                Image { pixels },
            )
        })
        .collect()
}
