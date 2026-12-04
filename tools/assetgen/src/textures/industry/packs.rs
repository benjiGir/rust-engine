//! Deux constructions d’atelier, avec la même enveloppe UV que le modèle du bloc.

use crate::mechanical_art::{Canvas, Mat, Mat::*};

fn rivets(c: &mut Canvas, points: &[(f32, f32)]) {
    for &(x, y) in points {
        c.bolt(x, y);
    }
}

fn slots(c: &mut Canvas, plate: [f32; 4], mat: Mat, count: u32) {
    c.panel(plate, mat);
    let [x, y, w, h] = plate;
    for i in 0..count {
        let v = y + 0.9 + (h - 1.65) * i as f32 / count as f32;
        c.rect([x + 0.8, v, w - 1.6, 0.48], Black, 0.85);
        c.rect([x + 0.9, v + 0.48, w - 1.8, 0.42], mat, 1.22);
    }
}

fn stripes(c: &mut Canvas, bounds: [f32; 4]) {
    let [u, v, w, h] = bounds;
    c.rect(bounds, Black, 1.15);
    c.paint(Signal, 1.02, |x, y| {
        x >= u && x < u + w && y >= v && y < v + h && (x - y).rem_euclid(4.0) < 1.85
    });
}

fn bearing(c: &mut Canvas, pos: (f32, f32), radius: f32, mount: Mat, insert: Mat) {
    let (x, y) = pos;
    for (r, mat, shade) in [
        (radius, Black, 0.83),
        (radius - 0.47, mount, 0.95),
        (radius * 0.53, Black, 1.30),
        (radius * 0.40, insert, 1.14),
    ] {
        c.disk(x, y, r, mat, shade);
    }
}

fn face(name: &str, side: usize, chantier: bool) -> Option<Canvas> {
    let enamel = if chantier { Uniform } else { GreenEnamel };
    let fitting = if chantier { Iron } else { Brass };
    let case = if chantier { CastIron } else { Enamel };
    let ceramic = if chantier { Enamel } else { Oxide };
    let mut c = Canvas::new(side, case);
    match name {
        "derrick" => {
            for x in [1.0, 13.0] {
                c.panel(
                    [x, 0., 2.0, 16.],
                    if chantier { Signal } else { GreenEnamel },
                );
                for y in [2., 9.5, 14.] {
                    c.bolt(x + 1., y);
                }
            }
            c.panel([6., 1., 4., 13.], Steel);
            c.rect([7.0, 2.6, 0.68, 11.6], Iron, 1.26);
            c.rect([0., 11.5, 16., 1.2], enamel, 0.84);
            if chantier {
                stripes(&mut c, [0., 13., 16., 3.]);
                stripes(&mut c, [0., 5., 4., 1.]);
                stripes(&mut c, [12., 5., 4., 1.]);
            } else {
                for y in [2.4, 9.3, 13.1] {
                    c.panel([5.7, y, 4.6, 1.2], Brass);
                    c.line((6.4, y + 0.5), (9.6, y + 0.5), 0.42, Copper, 0.83);
                }
                c.rect([0., 14.5, 16., 0.42], Brass, 0.92);
            }
        }
        "derrick_top" => {
            c.panel([1., 1., 14., 14.], enamel);
            if chantier {
                stripes(&mut c, [2., 2., 3., 12.]);
                stripes(&mut c, [11., 2., 3., 12.]);
                c.panel([5., 4., 6., 8.], Steel);
                c.panel([6., 6., 4., 4.], fitting);
                c.bolt(8., 8.);
            } else {
                c.disk(8., 8., 5.35, CastIron, 0.92);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    c.line(
                        (8., 8.),
                        (8. + a.cos() * 5., 8. + a.sin() * 5.),
                        0.58,
                        Brass,
                        0.91,
                    );
                }
                bearing(&mut c, (8., 8.), 2.65, Brass, Iron);
            }
            rivets(&mut c, &[(2., 2.), (14., 2.), (2., 14.), (14., 14.)]);
        }
        "sprinkler" => {
            c.rect([4., 0., 8., 11.5], fitting, 0.95);
            if chantier {
                c.panel([5., 0., 6., 3.], Steel);
                c.panel([2.6, 6.0, 10.8, 2.7], Enamel);
                for x in [4.6, 8., 11.4] {
                    c.bolt(x, 8.);
                }
                c.rect([3.2, 8.7, 9.6, 0.60], Iron, 1.18);
                c.rect([4., 9.7, 8., 0.7], Signal, 0.94);
            } else {
                c.rect([4., 3.6, 8., 6.2], Copper, 0.95);
                for y in [2.4, 5.7, 8.9, 10.2] {
                    c.rect([3., y, 10., 0.72], Brass, 1.15);
                }
                for x in [5.4, 8., 10.6] {
                    c.disk(x, 7.3, 0.49, Oxide, 0.63);
                }
            }
        }
        "sprinkler_bottom" => {
            if chantier {
                c.panel([3.2, 3.2, 9.6, 9.6], fitting);
                for x in [5.5, 8., 10.5] {
                    for y in [5.5, 8., 10.5] {
                        c.disk(x, y, 0.53, Enamel, 0.65);
                    }
                }
            } else {
                bearing(&mut c, (8., 8.), 5.3, Copper, Brass);
                for i in 0..12 {
                    let a = i as f32 * std::f32::consts::TAU / 12.0;
                    c.disk(8. + a.cos() * 3.53, 8. + a.sin() * 3.53, 0.43, Black, 0.92);
                }
            }
        }
        "dynamo" => {
            c.panel([2.5, 2.1, 11., 11.2], enamel);
            if chantier {
                slots(&mut c, [3., 3.1, 10., 7.4], Steel, 5);
                stripes(&mut c, [2.5, 11.3, 11., 1.9]);
            } else {
                c.panel([3.15, 3.2, 9.7, 8.4], Brass);
                c.paint(Black, 0.92, |x, y| {
                    ((x - 8.) / 4.15).hypot((y - 7.4) / 3.34) < 1.
                });
                for x in [5.6, 6.8, 8., 9.2, 10.4] {
                    let h = 2.74 - (x - 8.0_f32).abs() * 0.44;
                    c.line((x, 7.4 - h), (x, 7.4 + h), 0.52, Copper, 1.14);
                }
                c.rect([4.3, 12.0, 7.4, 0.55], Brass, 0.99);
            }
            c.rect([0., 13.2, 16., 2.8], case, 0.83);
        }
        "dynamo_end" => {
            c.panel([1.5, 3., 13., 10.], enamel);
            if chantier {
                c.panel([3.8, 3.8, 8.4, 8.4], Steel);
                c.panel([5.5, 5.5, 5., 5.], CastIron);
                c.panel([6.2, 6.2, 3.6, 3.6], Iron);
                rivets(
                    &mut c,
                    &[(4.8, 4.8), (11.2, 4.8), (4.8, 11.2), (11.2, 11.2)],
                );
            } else {
                bearing(&mut c, (8., 8.), 4.7, Brass, Iron);
                for x in [5., 11.] {
                    for y in [5., 11.] {
                        c.bolt(x, y);
                    }
                }
            }
        }
        "dynamo_top" => {
            c.panel([2.3, 1., 11.4, 14.], enamel);
            if chantier {
                slots(&mut c, [4.7, 4.7, 6.6, 6.6], CastIron, 5);
                stripes(&mut c, [2.7, 2., 1.4, 12.]);
            } else {
                c.panel([4., 3., 8., 10.], fitting);
                c.panel([5., 5., 6., 6.], Copper);
                rivets(&mut c, &[(6.4, 6.3), (9.6, 6.3), (6.4, 9.7), (9.6, 9.7)]);
            }
        }
        "insulator" => {
            c.rect([0., 2.5, 16., 11.5], ceramic, 1.13);
            for y in [4.3, 11.3] {
                c.rect([0., y, 16., 0.78], ceramic, 1.43);
                c.rect([0., y + 0.87, 16., 0.60], ceramic, 0.76);
            }
            c.rect(
                [0., 7., 16., 2.],
                fitting,
                if chantier { 1.2 } else { 0.83 },
            );
            c.rect([0., 7.35, 16., 0.50], fitting, 1.23);
            if chantier {
                c.rect([4., 5.2, 8., 0.6], Linen, 0.88);
            } else {
                c.rect([4., 12., 8., 0.43], Copper, 1.05);
            }
        }
        "insulator_top" => {
            c = Canvas::new(side, ceramic);
            bearing(&mut c, (8., 8.), 3.4, ceramic, fitting);
            if chantier {
                c.rect([6.7, 7.65, 2.6, 0.7], Iron, 1.25);
            } else {
                c.disk(8., 8., 0.53, Copper, 1.03);
            }
        }
        "wire_strand" => {
            c = Canvas::new(side, if chantier { CastIron } else { Oxide });
            for y in [-8., -4., 0., 4., 8., 12., 16.] {
                c.line(
                    (0., y),
                    (16., y + 8.),
                    1.35,
                    if chantier { Iron } else { Copper },
                    0.71,
                );
            }
            c.line(
                (0., 0.35),
                (16., 0.35),
                0.30,
                if chantier { Iron } else { Brass },
                0.69,
            );
        }
        "accumulator" => {
            c = Canvas::new(side, enamel);
            if chantier {
                c.panel([1., 1., 14., 14.], Uniform);
                stripes(&mut c, [0., 12., 16., 2.5]);
                c.panel([2.5, 2.7, 11., 4.2], Steel);
                slots(&mut c, [4., 7.45, 8., 3.85], CastIron, 3);
            } else {
                c.panel([1., 1., 14., 14.], GreenEnamel);
                c.panel([2.8, 2.7, 10.4, 4.45], Brass);
                for (u, w) in [(2.1, 3.7), (6., 4.), (10.2, 3.7)] {
                    c.panel([u, 8.2, w, 5.45], Enamel);
                    c.rect([u + 0.61, 8.8, 0.55, 4.1], Brass, 0.82);
                }
            }
            // Derrière les huit segments dynamiques de la jauge de charge.
            c.rect([3.75, 3.77, 8.5, 1.92], Black, 0.78);
            rivets(
                &mut c,
                &[(1.7, 1.6), (14.3, 1.6), (1.7, 14.4), (14.3, 14.4)],
            );
        }
        "accumulator_top" => {
            c.panel([0.8, 0.8, 14.4, 14.4], enamel);
            if chantier {
                for (x, mat) in [(3.1, Signal), (9.3, Uniform)] {
                    c.panel([x, 4.2, 3.6, 7.6], mat);
                    c.panel([x + 0.8, 6.5, 2., 3.], Iron);
                }
            } else {
                c.panel([2., 4.5, 12., 7.], fitting);
                bearing(&mut c, (4.7, 8.), 2.65, Oxide, Copper);
                bearing(&mut c, (11.3, 8.), 2.65, Enamel, Iron);
            }
        }
        "coil" => {
            c.rect(
                [3., 3.8, 10., 8.6],
                if chantier { Enamel } else { Copper },
                0.88,
            );
            if chantier {
                for y in [4.3, 5.8, 7.3, 8.8, 10.3, 11.8] {
                    c.rect([3., y, 10., 0.63], fitting, 1.10);
                }
                stripes(&mut c, [3., 13., 10., 2.3]);
            } else {
                for i in 0..9 {
                    let y = 4.35 + i as f32 * 0.87;
                    c.line((4., y + 0.25), (12., y), 0.44, Copper, 1.32);
                    c.line((4., y + 0.65), (12., y + 0.4), 0.38, Oxide, 0.78);
                }
                for y in [3.1, 11.3, 13.3] {
                    c.panel([3., y, 10., 1.3], Brass);
                }
                c.rect([3., 14.65, 10., 1.35], Linen, 0.94);
            }
        }
        "coil_top" => {
            c.panel([2., 2., 12., 12.], enamel);
            if chantier {
                slots(&mut c, [4.2, 4.2, 7.6, 7.6], Iron, 5);
            } else {
                c.panel([3.1, 3.1, 9.8, 9.8], Brass);
                bearing(&mut c, (8., 8.), 3.1, GreenEnamel, Copper);
            }
            rivets(&mut c, &[(3., 3.), (13., 3.), (3., 13.), (13., 13.)]);
        }
        "coil_bottom" => {
            if chantier {
                c.panel([3., 3., 10., 10.], Iron);
                c.panel([5., 5., 6., 6.], Enamel);
                c.panel([6.2, 6.2, 3.6, 3.6], Iron);
            } else {
                bearing(&mut c, (8., 8.), 4.6, Linen, Copper);
                c.disk(8., 8., 0.68, Brass, 1.21);
            }
        }
        "mill" | "mill_top" => {
            c.panel([0., 0., 16., 16.], enamel);
            c.panel([3.5, 2., 9., 12.], if chantier { Iron } else { Steel });
            if chantier {
                for x in [5., 6.8, 9.2, 11.] {
                    c.line((x - 1.1, 2.3), (x + 1.1, 13.7), 0.58, Steel, 0.87);
                }
            } else {
                for y in [3.6, 5.4, 7.2, 9., 10.8, 12.6] {
                    c.rect([4., y, 8., 0.55], Iron, 0.98);
                }
            }
        }
        "mill_end" => {
            c.panel([1.8, 2., 12.4, 12.2], enamel);
            for y in [5.1, 10.6] {
                if chantier {
                    c.panel([5.0, y - 2.15, 6., 4.3], Iron);
                    c.panel([6.8, y - 1.1, 2.4, 2.2], CastIron);
                } else {
                    bearing(&mut c, (8., y), 2.68, Brass, Iron);
                }
            }
            if chantier {
                stripes(&mut c, [2.3, 3.0, 1.6, 9.9]);
            } else {
                rivets(
                    &mut c,
                    &[(3.1, 3.0), (12.9, 3.0), (3.1, 12.4), (12.9, 12.4)],
                );
            }
        }
        _ => return None,
    }
    Some(c)
}

fn icon(name: &str, side: usize, chantier: bool) -> Option<Canvas> {
    let mut c = Canvas::transparent(side);
    let body = if chantier { Signal } else { GreenEnamel };
    let trim = if chantier { Iron } else { Brass };
    match name {
        "probe" => {
            c.line((1.7, 14.6), (10.0, 6.0), 1.45, Iron, 1.18);
            c.line(
                (3.1, 13.),
                (7.4, 8.7),
                2.25,
                if chantier { Uniform } else { Wood },
                1.08,
            );
            if chantier {
                c.panel([6.5, 2., 8.2, 6.8], body);
                c.panel([7.6, 3.1, 5.9, 4.2], CastIron);
                for (x, h) in [(8.2, 0.7), (9.45, 1.4), (10.7, 2.), (11.95, 2.7)] {
                    c.rect([x, 6.5 - h, 0.66, h], Green, 1.05);
                }
            } else {
                c.disk(10.55, 5.45, 4.35, Black, 1.);
                c.disk(10.55, 5.45, 3.9, Brass, 1.17);
                c.disk(10.55, 5.45, 3.08, Linen, 1.07);
                c.line((10.55, 5.55), (12.53, 4.1), 0.54, Red, 0.95);
                c.bolt(10.55, 5.55);
            }
        }
        "drill_bit" => {
            if chantier {
                c.panel([5.6, 1., 4.8, 5.1], Iron);
                c.polygon(
                    &[(3.5, 5.), (12.5, 5.), (11.8, 10.), (8., 15.), (4.2, 10.)],
                    Steel,
                    1.12,
                );
                c.line((3.8, 6.6), (11.7, 9.3), 1.03, Iron, 1.25);
                c.line((4.8, 10.3), (10.8, 12.1), 1.0, CastIron, 0.85);
            } else {
                c.panel([5.1, 0.9, 5.8, 6.5], CastIron);
                c.panel([4.7, 3.65, 6.6, 1.45], Brass);
                c.polygon(
                    &[
                        (3.4, 6.3),
                        (12.6, 6.3),
                        (11.9, 12.2),
                        (8., 14.9),
                        (4.1, 12.2),
                    ],
                    Steel,
                    1.14,
                );
                for x in [4.85, 8., 11.15] {
                    c.line((x, 6.7), (8. + (x - 8.) * 0.72, 12.3), 0.60, Iron, 1.22);
                }
            }
        }
        "wire" => {
            if chantier {
                c.line((10., 9.3), (15., 13.5), 1.78, Copper, 1.19);
                c.panel([3.7, 4.1, 8.6, 7.7], Oxide);
                for x in [5., 6.55, 8.1, 9.65, 11.2] {
                    c.line((x, 4.3), (x, 11.9), 0.64, Copper, 1.24);
                }
                c.panel([2.2, 3.5, 2.4, 9.4], Iron);
                c.panel([11.4, 3.5, 2.4, 9.4], Steel);
            } else {
                c.line((10.05, 10.2), (14.95, 13.9), 1.45, Copper, 1.16);
                for (r, mat) in [
                    (5.9, Wood),
                    (5.0, Oxide),
                    (4.23, Copper),
                    (3.22, Copper),
                    (2.38, Wood),
                    (0.95, Black),
                ] {
                    c.disk(7.5, 7.55, r, mat, if r > 3.5 { 1.08 } else { 0.85 });
                }
                c.paint(Brass, 1.04, |x, y| {
                    ((x - 7.5).hypot(y - 7.55) - 4.18).abs() < 0.28
                });
            }
        }
        "rod" => {
            if chantier {
                c.line((2.25, 12.8), (13.7, 2.7), 3.0, Uniform, 1.05);
                c.line((2.5, 12.25), (13.65, 2.4), 1.8, Iron, 1.34);
                c.disk(13.45, 2.82, 1.44, Steel, 0.89);
            } else {
                for x in [3.6, 7.3, 11.] {
                    c.line((x - 1.85, 13.8), (x + 0.77, 2.2), 2.37, Steel, 0.84);
                    c.line((x - 2.13, 13.26), (x + 0.48, 2.2), 0.88, Iron, 1.27);
                    c.disk(x + 0.77, 2.2, 1.03, Iron, 1.17);
                }
                c.line((2.1, 10.35), (10.2, 11.88), 1.05, Brass, 1.02);
            }
        }
        "electric_drill" => {
            c.line((4.15, 13.75), (5.85, 7.75), 3.6, CastIron, 0.86);
            if chantier {
                c.panel([2.2, 12.3, 6.2, 2.6], body);
                c.polygon(
                    &[(0.65, 4.), (10.7, 4.), (12., 8.2), (9., 10.1), (2., 9.6)],
                    body,
                    1.05,
                );
                c.rect([2.2, 6.0, 2.5, 2.2], Uniform, 1.02);
                stripes(&mut c, [6.6, 5.2, 3.4, 1.1]);
            } else {
                c.panel([2.6, 11.9, 5.4, 2.6], Wood);
                c.panel([1., 4.1, 10.3, 5.45], body);
                c.disk(4.85, 6.8, 2.12, Copper, 0.82);
                c.disk(4.85, 6.8, 1.32, Brass, 1.14);
            }
            c.panel([10.3, 5.2, 2.9, 3.1], trim);
            c.line((12.3, 6.74), (15.35, 6.74), 1.11, Steel, 1.2);
        }
        _ => return None,
    }
    Some(c)
}

pub(super) fn draw(name: &str, side: usize, item: bool) -> Option<Canvas> {
    let chantier = side == 32;
    if item {
        icon(name, side, chantier)
    } else {
        face(name, side, chantier)
    }
}
