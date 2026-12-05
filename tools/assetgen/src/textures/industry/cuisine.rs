//! Les modèles de cuisine partagent leurs repères de texture dans les quatre définitions.

use crate::mechanical_art::{Canvas, Mat::*};

mod food;

fn block(name: &str, side: usize) -> Option<Canvas> {
    let (coat, trim) = match side {
        32 => (Enamel, Iron),
        64 => (GreenEnamel, Brass),
        _ => (CastIron, Copper),
    };
    let mut c = Canvas::new(side, coat);
    match name {
        "kitchen_board" => {
            c = Canvas::new(side, Wood);
            for x in [2., 11.] {
                c.panel([x, 6., 3., 10.], if side == 32 { Uniform } else { Wood });
                c.rect(
                    [x, 14.45, 3., 1.55],
                    trim,
                    if side == 64 { 0.62 } else { 0.71 },
                );
            }
            c.panel([0.85, 3., 14.3, 3.05], Wood);
            c.line(
                (1.2, 4.12),
                (14.8, 4.12),
                0.43,
                if side == 32 { Signal } else { Linen },
                0.75,
            );
            c.line((1.2, 5.3), (14.8, 5.3), 0.48, Wood, 0.71);
            for x in [2.4, 13.6] {
                c.bolt(x, 4.55);
            }
        }
        "kitchen_board_top" => {
            c = Canvas::new(side, Wood);
            c.panel([1., 1., 14., 14.], Wood);
            if side == 32 {
                for (i, y) in [2., 5., 8., 11.].into_iter().enumerate() {
                    c.rect([1.7, y, 12.6, 3.], Wood, [1.32, 0.92, 1.16, 0.91][i]);
                    c.line((1.8, y), (14.1, y), 0.42, Black, 0.85);
                }
            } else if side == 64 {
                for (i, x) in [1.7, 5.9, 10.1].into_iter().enumerate() {
                    c.rect([x, 1.7, 4.2, 12.6], Wood, [1.21, 0.98, 1.15][i]);
                    c.line((x, 2.), (x, 14.), 0.3, Black, 0.75);
                }
                for q in [2.5, 13.5] {
                    c.line((q, 2.55), (q, 13.45), 0.33, Wood, 0.61);
                    c.line((2.55, q), (13.45, q), 0.33, Wood, 0.61);
                }
            } else {
                for y in 0..6 {
                    for x in 0..6 {
                        c.rect(
                            [1.75 + 2.1 * x as f32, 1.75 + 2.1 * y as f32, 2.08, 2.08],
                            Wood,
                            0.91 + 0.085 * ((x * 3 + y * 5 + x * y) % 5) as f32,
                        );
                    }
                }
            }
            for (a, b) in [
                ((4., 7.3), (8.5, 5.9)),
                ((6., 9.6), (11.8, 7.15)),
                ((5.9, 10.8), (9.5, 9.3)),
            ] {
                c.line(a, b, if side == 32 { 0.38 } else { 0.21 }, Linen, 0.66);
            }
        }
        "kitchen_pot" => {
            c = Canvas::new(side, if side == 64 { Copper } else { coat });
            let body = if side == 64 { Copper } else { coat };
            c.rect([0., 4., 16., 0.72], trim, 1.12);
            c.rect([0., 4.72, 16., 0.47], Black, 1.0);
            if side == 64 {
                for x in 0..10 {
                    for y in 0..4 {
                        let shift = if y % 2 == 0 { 0.7 } else { 0.15 };
                        c.disk(
                            shift + 1.6 * x as f32,
                            6.1 + 1.74 * y as f32,
                            0.48,
                            Copper,
                            0.89 + 0.07 * ((x + 2 * y) % 3) as f32,
                        );
                    }
                }
            } else {
                c.rect([3.2, 5.2, 4.2, 7.5], body, 1.18);
                c.rect([7.4, 5.2, 6.3, 7.5], body, 0.87);
            }
            c.rect(
                [0., 12.8, 16., 2.2],
                CastIron,
                if side == 128 { 0.68 } else { 0.82 },
            );
            c.panel([5.7, 5.8, 4.6, 3.35], Steel);
            for x in [6.8, 9.25] {
                c.bolt(x, 7.4);
            }
        }
        "kitchen_pot_top" => {
            c = Canvas::new(side, trim);
            c.rect([1., 1., 14., 14.], trim, 1.08);
            c.rect([2.6, 2.6, 10.8, 10.8], Black, 0.84);
            c.rect([3., 3., 10., 10.], CastIron, 0.73);
            for y in [1.65, 14.0] {
                c.rect(
                    [2.0, y, 12.0, 0.37],
                    trim,
                    if y < 8.0 { 1.28 } else { 0.74 },
                );
            }
        }
        "kitchen_pot_bottom" => {
            c = Canvas::new(side, CastIron);
            for (r, mat, shade) in [
                (5.9, Steel, 0.63),
                (5.2, Black, 1.03),
                (4.4, trim, 0.57),
                (3.4, CastIron, 0.78),
            ] {
                c.disk(8., 8., r, mat, shade);
            }
            for x in [5.4, 10.6] {
                c.bolt(x, 8.);
            }
        }
        "kitchen_slicer" => {
            c.panel(
                [0.6, 0.56, 14.8, 2.67],
                if side == 32 { Uniform } else { coat },
            );
            for x in [2.0, 13.0] {
                c.panel([x - 0.65, 3., 2.3, 8.9], coat);
                c.bolt(x + 0.48, 5.15);
                c.bolt(x + 0.48, 9.5);
            }
            c.rect([4., 6., 8., 4.], Steel, 1.08);
            c.rect([5., 7.2, 6., 0.46], Iron, 1.22);
            if side == 32 {
                c.paint(Signal, 1.02, |x, y| {
                    y > 1.7 && y < 2.85 && (x - y).rem_euclid(4.0) < 1.6
                });
            } else {
                c.rect([1., 2.2, 14., 0.5], trim, 0.95);
            }
        }
        "kitchen_slicer_top" => {
            c.panel([0.75, 0.75, 14.5, 14.5], coat);
            if side == 64 {
                c.panel([3., 5.25, 10., 5.5], trim);
            } else {
                c.panel([3., 4.25, 10., 7.5], Steel);
            }
            for y in [5.9, 7.65, 9.4] {
                c.line((4., y), (12., y), 0.57, Black, 1.2);
            }
            for y in [2.15, 13.85] {
                for x in [2.15, 13.85] {
                    c.bolt(x, y);
                }
            }
        }
        "kitchen_slicer_blade" => {
            c = Canvas::new(side, Steel);
            c.disk(8., 8., 5.3, Iron, 1.25);
            c.disk(8., 8., 4.55, Steel, 1.20);
            c.paint(Steel, 0.77, |x, y| {
                let r = (x - 8.).hypot(y - 8.);
                r > 2.26 && r < 4.40 && (x + 0.6 * y) > 12.8
            });
            for r in [2.83, 3.88] {
                c.paint(Steel, 1.32, |x, y| {
                    ((x - 8.).hypot(y - 8.) - r).abs() < 0.15
                });
            }
            c.disk(8., 8., 1.85, Black, 1.03);
            c.disk(8., 8., 1.44, trim, 1.12);
            c.bolt(8., 8.);
        }
        _ => return None,
    }
    Some(c)
}

pub(super) fn draw(name: &str, side: usize, is_item: bool) -> Option<Canvas> {
    if is_item {
        food::draw(name, side)
    } else {
        block(name, side)
    }
}
