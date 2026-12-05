//! Les pièces de confort gardent leur silhouette et changent d'habillage selon le pack.

use crate::mechanical_art::{Canvas, Mat, Mat::*};

fn rivets(c: &mut Canvas, xs: &[f32], ys: &[f32]) {
    for &y in ys {
        for &x in xs {
            c.bolt(x, y);
        }
    }
}

fn hub(c: &mut Canvas, housing: Mat, ring: Mat) {
    c.panel([2.10, 2.10, 11.8, 11.8], housing);
    c.disk(8., 8., 4.68, Black, 0.96);
    c.disk(8., 8., 4.12, ring, 0.96);
    c.disk(8., 8., 2.84, CastIron, 0.78);
    c.disk(8., 8., 2.02, Iron, 1.18);
    c.line((8., 6.8), (8., 8.6), 0.54, Steel, 0.78);
    rivets(c, &[3.4, 12.6], &[3.4, 12.6]);
}

fn vents(c: &mut Canvas, left: f32, width: f32, ys: &[f32], trim: Mat) {
    for &y in ys {
        c.rect([left, y, width, 0.55], Black, 0.88);
        c.rect([left + 0.25, y + 0.56, width - 0.5, 0.21], trim, 1.14);
    }
}

pub(super) fn draw(name: &str, side: usize) -> Option<Canvas> {
    let (paint, trim) = match side {
        32 => (Uniform, Iron),
        64 => (GreenEnamel, Brass),
        _ => (CastIron, Copper),
    };
    let mut c = Canvas::new(side, paint);
    match name {
        "brake" | "brake_on" => {
            let on = name == "brake_on";
            c.panel([3., 2.9, 10., 10.1], paint);
            c.rect([2.0, 6.1, 12., 3.79], CastIron, 0.76);
            c.line((2.1, 7.08), (13.9, 7.08), 0.47, Steel, 1.36);
            c.line((2.1, 8.79), (13.9, 8.79), 0.47, Steel, 0.79);
            if side == 32 {
                c.paint(Signal, 1.03, |x, y| {
                    (10.4..12.45).contains(&y) && (x - y).rem_euclid(4.0) < 1.75
                });
            } else {
                vents(&mut c, 4.15, 7.7, &[9.7, 11.18, 12.44], trim);
            }
            for x in if on { [2.12, 12.] } else { [1.12, 13.] } {
                c.panel([x, 4.25, 1.87, 5.55], if on { Red } else { trim });
                c.rect([x + 0.50, 5.3, 0.67, 2.9], CastIron, 0.89);
            }
            c.panel([6.15, 9.35, 3.70, 2.2], Black);
            c.rect(
                [6.68, 9.95, 2.62, 0.72],
                if on { Hot } else { GreenEnamel },
                1.15,
            );
            rivets(&mut c, &[4.0, 12.0], &[4.5, 11.9]);
        }
        "brake_top" | "brake_on_top" => {
            hub(
                &mut c,
                paint,
                if name == "brake_on_top" { Red } else { trim },
            );
            if side == 32 {
                for x in [2.65, 12.35] {
                    c.rect([x, 5., 0.84, 6.], Signal, 1.03);
                }
            }
        }
        "shear_pin" | "shear_pin_broken" => {
            let broken = name == "shear_pin_broken";
            c = Canvas::new(side, Steel);
            for y in [0.85, 3.4, 11.8, 14.35] {
                c.rect([5.4, y, 5.2, 0.52], Iron, 0.87);
            }
            c.panel([4.75, 5.95, 6.5, 4.12], if broken { Oxide } else { trim });
            if broken {
                c.polygon(
                    &[
                        (0., 4.9),
                        (5.5, 6.0),
                        (7.7, 7.3),
                        (9., 7.04),
                        (11., 9.12),
                        (16., 9.4),
                        (16., 11.1),
                        (10.3, 10.5),
                        (7.8, 9.25),
                        (6.1, 9.7),
                        (4.5, 8.21),
                        (0., 7.5),
                    ],
                    Black,
                    1.,
                );
                c.line((4., 7.75), (5.8, 8.8), 0.48, Copper, 1.2);
                c.line((8.9, 8.89), (12., 10.25), 0.42, Oxide, 1.28);
            } else {
                c.line(
                    (3.1, 8.),
                    (12.9, 8.),
                    1.43,
                    if side == 32 { Signal } else { Brass },
                    1.18,
                );
                c.disk(8., 8., 1.04, Black, 0.82);
                c.disk(8., 8., 0.62, Iron, 1.17);
            }
        }
        "shear_pin_top" | "shear_pin_broken_top" => {
            let broken = name == "shear_pin_broken_top";
            hub(&mut c, Steel, if broken { Oxide } else { trim });
            if broken {
                c.line((6.3, 6.1), (9.5, 9.9), 0.61, Black, 1.);
                c.line((6.6, 6.1), (9.8, 9.9), 0.25, Oxide, 1.2);
            }
        }
        "spring" | "spring_release" => {
            let easing = name == "spring_release";
            c = Canvas::new(side, Steel);
            c.rect([6.24, 1.3, 3.52, 13.42], Steel, 0.84);
            c.line((6.9, 0.), (6.9, 16.), 0.47, Iron, 1.28);
            for y in [2., 12.] {
                c.panel([2.85, y, 10.3, 2.3], paint);
                c.rect(
                    [3.2, y + 0.61, 9.6, 0.60],
                    if easing { Signal } else { trim },
                    1.05,
                );
            }
            for y in [4.1, 6.3, 8.4, 10.4] {
                c.line((3.55, y + 0.6), (12.4, y - 0.3), 0.87, Steel, 1.12);
            }
        }
        "spring_top" | "spring_release_top" => {
            hub(
                &mut c,
                paint,
                if name == "spring_release_top" {
                    Signal
                } else {
                    trim
                },
            );
            for a in 0..6 {
                let (y, x) = (a as f32 * std::f32::consts::TAU / 6.).sin_cos();
                c.line(
                    (8. + 3.05 * x, 8. + 3.05 * y),
                    (8. + 4.37 * x, 8. + 4.37 * y),
                    0.38,
                    trim,
                    0.82,
                );
            }
        }
        "radio_transmitter" => {
            c.panel([2.7, 12.1, 10.6, 3.9], paint);
            c.rect([4.7, 13.30, 6.6, 1.24], Black, 1.0);
            for x in [5.4, 6.52, 7.64, 8.76, 9.88] {
                c.rect([x, 13.58, 0.44, 0.64], trim, 1.04);
            }
            c.panel([5.0, 9.75, 6.0, 3.45], trim);
            c.rect([6.8, 1.8, 2.4, 8.23], Steel, 1.04);
            for y in [3.1, 5.15, 7.45] {
                c.rect(
                    [6.6, y, 2.8, 0.60],
                    if side == 64 { Linen } else { trim },
                    1.08,
                );
            }
            c.panel([5.6, 0., 4.8, 2.5], paint);
            c.disk(8., 0.9, 0.7, Signal, 1.02);
        }
        "radio_transmitter_top" => {
            hub(&mut c, paint, trim);
            c.disk(
                8.,
                8.,
                1.25,
                if side == 32 { Signal } else { GreenEnamel },
                1.25,
            );
        }
        "radio_receiver" | "radio_receiver_on" => {
            let on = name == "radio_receiver_on";
            c.panel([2.85, 0.75, 10.3, 7.1], paint);
            c.panel(
                [3.55, 1.42, 8.9, 5.62],
                if side == 64 { Brass } else { Steel },
            );
            c.rect([4.39, 2.0, 7.25, 4.28], Black, 0.87);
            if side == 32 {
                for (i, h) in [1.18, 1.95, 2.65].into_iter().enumerate() {
                    c.rect(
                        [5.27 + i as f32 * 1.55, 5.28 - h, 0.8, h],
                        if on { Green } else { Enamel },
                        0.91,
                    );
                }
            } else {
                for r in [1.68, 2.82] {
                    c.paint(if on { Green } else { Steel }, 0.85, |x, y| {
                        y > 2.1
                            && y < 5.05
                            && y < 5.40 - (x - 8.).abs() * 0.22
                            && ((x - 8.).hypot(y - 5.5) - r).abs() < 0.31
                    });
                }
                c.disk(8., 5.45, 0.49, if on { Green } else { Enamel }, 1.22);
            }
            c.panel([2.7, 12.85, 10.6, 3.15], paint);
            vents(&mut c, 4.9, 6.2, &[13.62, 14.48], trim);
            c.rect([7.28, 8.1, 1.44, 4.9], Steel, 1.07);
        }
        "radio_receiver_top" | "radio_receiver_on_top" => {
            c.panel([2.8, 7.65, 10.4, 2.75], paint);
            c.rect([3.5, 8.55, 9., 0.50], trim, 1.05);
            c.rect(
                [7.2, 8.52, 1.6, 0.82],
                if name == "radio_receiver_on_top" {
                    Green
                } else {
                    Black
                },
                1.02,
            );
        }
        "restock_gauge" => {
            c.panel([2.9, 2.2, 10.2, 8.8], paint);
            c.panel([4., 3., 8., 7.17], trim);
            c.disk(8., 6.58, 3.85, Black, 0.86);
            c.disk(8., 6.58, 3.48, Linen, if side == 32 { 0.91 } else { 1.04 });
            for k in 0..7 {
                let a = std::f32::consts::PI * (1. + k as f32 / 6.);
                let (y, x) = a.sin_cos();
                c.line(
                    (8. + 2.63 * x, 6.58 + 2.63 * y),
                    (8. + 3.11 * x, 6.58 + 3.11 * y),
                    0.29,
                    CastIron,
                    0.85,
                );
            }
            c.disk(8., 6.58, 0.59, Steel, 0.92);
            rivets(&mut c, &[4.4, 11.6], &[3.65, 9.53]);
        }
        "restock_gauge_top" => {
            c.panel([2.5, 6.55, 11.0, 4.65], paint);
            c.rect([3.3, 7.3, 9.40, 0.42], trim, 1.08);
            vents(&mut c, 5.08, 5.9, &[8.28, 9.37], trim);
            rivets(&mut c, &[3.6, 12.4], &[8.72]);
        }
        "lying_tank" => {
            c = Canvas::new(side, if side == 64 { Copper } else { paint });
            for x in [1.70, 12.32] {
                c.panel([x, 2.51, 2.03, 11.5], trim);
                c.rect([x + 0.69, 3.45, 0.52, 9.9], trim, 1.25);
            }
            if side == 32 {
                c.paint(Signal, 1.0, |x, y| {
                    (12.4..14.02).contains(&y) && (x + y).rem_euclid(4.) < 1.6
                });
            } else {
                c.rect([3.75, 11.12, 8.5, 1.40], paint, 0.76);
            }
            c.panel([4.6, 5.42, 6.8, 5.90], trim);
            c.rect([5.82, 6.04, 4.36, 4.67], Black, 0.90);
            for y in [6.82, 8.29, 9.74] {
                c.rect([9.79, y, 0.40, 0.24], Linen, 0.81);
            }
            rivets(&mut c, &[5.1, 10.9], &[6.09, 10.60]);
        }
        "lying_tank_end" => {
            c.panel([2., 4., 12., 10.6], paint);
            c.disk(8., 8.79, 4.73, trim, 0.87);
            c.disk(8., 8.79, 3.91, CastIron, 0.81);
            c.disk(8., 8.79, 2.53, Steel, 1.09);
            c.disk(8., 8.79, 1.41, Black, 1.05);
            rivets(&mut c, &[4.6, 11.4], &[7.1, 11.23]);
        }
        "lying_tank_top" => {
            c = Canvas::new(side, if side == 64 { Copper } else { paint });
            for x in [1.7, 12.3] {
                c.panel([x, 1.65, 2.0, 12.7], trim);
            }
            c.panel([5.9, 5.9, 4.2, 4.2], trim);
            c.disk(8., 8., 1.61, Black, 0.89);
            c.disk(8., 8., 0.93, Iron, 1.12);
        }
        "lying_chest" | "lying_chest_side" | "lying_chest_top" => {
            let top = name == "lying_chest_top";
            let (body, band) = match side {
                32 => (Uniform, Iron),
                64 => (Wood, GreenEnamel),
                _ => (Wood, trim),
            };
            c = Canvas::new(side, body);
            let boards = if top {
                [1., 5.5, 10.1, 14.8]
            } else {
                [6.1, 8.72, 12.32, 15.46]
            };
            if side == 32 {
                c.panel(
                    [
                        0.45,
                        if top { 2.0 } else { 6.15 },
                        15.1,
                        if top { 12.0 } else { 9.35 },
                    ],
                    body,
                );
                c.rect(
                    [4.75, if top { 7.72 } else { 8.78 }, 6.5, 0.48],
                    Signal,
                    0.92,
                );
            } else {
                for (i, y) in boards.into_iter().enumerate() {
                    c.rect([0., y, 16., 0.23], Black, 0.90);
                    c.rect(
                        [0., y + 0.26, 16., 0.37],
                        Wood,
                        1.10 + 0.05 * (i % 2) as f32,
                    );
                }
            }
            for x in if name == "lying_chest_side" {
                [1.16, 12.4]
            } else {
                [2.54, 11.55]
            } {
                c.panel(
                    [
                        x,
                        if top { 1. } else { 5.96 },
                        1.92,
                        if top { 14.0 } else { 10.0 },
                    ],
                    band,
                );
                if name == "lying_chest" {
                    c.panel([x + 0.34, 8.11, 1.28, 3.8], trim);
                    c.rect([x + 0.71, 10., 0.50, 1.16], Black, 1.0);
                }
                rivets(
                    &mut c,
                    &[x + 0.96],
                    if top { &[2.33, 13.7] } else { &[7.08, 14.58] },
                );
            }
        }
        "lying_chest_inside" => {
            c = Canvas::new(side, Wood);
            c.panel([1.5, 1.5, 13., 13.], Wood);
            for y in [4.37, 8.02, 11.70] {
                c.rect([1.95, y, 12.10, 0.28], Black, 0.88);
            }
            c.rect([0., 0., 16., 1.33], trim, 0.83);
        }
        _ => return None,
    }
    Some(c)
}
