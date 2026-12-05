//! Les machines du savoir. Les repères des outils et de la jauge suivent les boîtes du jeu.

use crate::mechanical_art::{Canvas, Mat, Mat::*};

fn rivet_row(c: &mut Canvas, xs: &[f32], y: f32) {
    for &x in xs {
        c.bolt(x, y);
    }
}

fn slots(c: &mut Canvas, ys: &[f32], x: f32, width: f32, trim: Mat) {
    for &y in ys {
        c.rect([x, y, width, 0.46], Black, 0.9);
        c.rect([x + 0.18, y + 0.5, width - 0.36, 0.28], trim, 1.18);
    }
}

fn ornament(c: &mut Canvas, x: f32, y: f32, size: f32, trim: Mat) {
    c.polygon(
        &[(x - size, y), (x, y - size), (x + size, y), (x, y + size)],
        trim,
        1.1,
    );
    c.disk(x, y, size * 0.47, GreenEnamel, 1.45);
}

pub(super) fn draw(name: &str, side: usize) -> Option<Canvas> {
    let (paint, trim, mount) = match side {
        32 => (Uniform, Iron, Signal),
        64 => (GreenEnamel, Brass, Wood),
        _ => (CastIron, Copper, Steel),
    };
    let mut c = Canvas::new(side, paint);
    match name {
        "lore_siphon" => {
            c.panel([2.0, 0.6, 12.0, 3.8], mount);
            c.panel([2.1, 4.7, 11.8, 8.3], paint);
            if side == 64 {
                c.panel([3.2, 5., 9.6, 7.7], Copper);
                rivet_row(&mut c, &[4.7, 11.3], 8.4);
            } else {
                for x in [2.4, 11.2] {
                    slots(&mut c, &[6.0, 7.2, 8.4, 9.6, 10.8], x, 2.4, trim);
                }
            }
            c.panel([5.15, 5.2, 5.7, 6.35], trim);
            // Le niveau du réservoir se dessine dans cette fenêtre.
            c.rect([5.85, 5.80, 4.30, 5.25], Black, 0.88);
            for y in [6.8, 8.5, 10.1] {
                c.rect([9.64, y, 0.53, 0.26], GreenEnamel, 1.28);
            }
            c.panel(
                [0.0, 13.0, 16.0, 3.0],
                if side == 64 { Wood } else { Steel },
            );
            rivet_row(&mut c, &[2.6, 13.4], 14.6);
        }
        "lore_siphon_top" => {
            c.panel([1.0, 1.0, 14.0, 14.0], paint);
            if side == 32 {
                c.panel([4., 4., 8., 8.], Iron);
                c.panel([5.1, 5.1, 5.8, 5.8], Black);
                c.polygon(
                    &[(8., 5.9), (10.3, 8.4), (8., 10.2), (5.7, 8.4)],
                    GreenEnamel,
                    1.55,
                );
            } else {
                c.disk(8., 8., 5.2, trim, 0.88);
                c.disk(8., 8., 4.15, Black, 0.94);
                c.disk(8., 8., 3.00, GreenEnamel, 1.4);
                c.line((6.3, 8.), (7.7, 6.5), 0.52, GreenEnamel, 1.68);
                c.disk(8., 8.45, 0.91, trim, 1.16);
            }
            for y in [2.7, 13.3] {
                rivet_row(&mut c, &[2.7, 13.3], y);
            }
        }
        "lore_grinder" => {
            c.panel(
                [0.4, 11.95, 15.2, 3.65],
                if side == 64 { Wood } else { Steel },
            );
            c.panel([1.0, 2.4, 2.9, 9.55], paint);
            c.panel([12.1, 2.4, 2.9, 9.55], paint);
            for y in [4.1, 10.9] {
                rivet_row(&mut c, &[2.2, 13.8], y);
            }
            c.rect([4.75, 0.8, 6.5, 10.4], Stone, 0.72);
            for x in [5.0, 6.2, 8.9, 10.7] {
                c.line(
                    (x, 1.2),
                    (x + 0.55, 11.),
                    if side == 32 { 0.64 } else { 0.27 },
                    Steel,
                    1.05,
                );
            }
            for y in [5.9, 8.5, 11.0] {
                c.rect([4.75, y, 6.5, 0.25], Stone, 1.04);
            }
        }
        "lore_grinder_end" => {
            c.panel([1.9, 2.1, 12.2, 11.8], paint);
            let stone = if side == 32 { Steel } else { Stone };
            c.disk(8., 6., 4.84, Black, 0.89);
            c.disk(8., 6., 4.43, stone, if side == 32 { 1.33 } else { 0.79 });
            for i in 0..if side == 32 { 6 } else { 11 } {
                let (y, x) = (i as f32 * std::f32::consts::TAU / if side == 32 { 6. } else { 11. })
                    .sin_cos();
                c.line(
                    (8. + 2.2 * x, 6. + 2.2 * y),
                    (8. + 4.2 * x, 6. + 4.2 * y),
                    0.40,
                    Steel,
                    0.94,
                );
            }
            c.disk(8., 6., 2.36, Black, 0.93);
            c.disk(8., 6., 1.98, trim, 1.06);
            c.bolt(8., 6.);
            rivet_row(&mut c, &[3.1, 12.9], 10.7);
        }
        "lore_grinder_top" => {
            c.panel([1., 1., 14., 14.], mount);
            c.rect([4.7, 2., 6.6, 12.], Stone, 0.80);
            for y in [3.1, 5.5, 9.7, 12.9] {
                c.line((4.8, y), (11.2, y + 0.30), 0.6, Steel, 0.99);
            }
            rivet_row(&mut c, &[2.4, 13.6], 4.3);
            rivet_row(&mut c, &[2.4, 13.6], 11.7);
        }
        "lore_enchanter" => {
            c.panel([0., 0., 16., 3.8], mount);
            c.panel([1., 3.3, 3.15, 10.0], paint);
            c.panel([11.85, 3.3, 3.15, 10.0], paint);
            for x in [2.5, 13.5] {
                c.line((x, 4.5), (x, 10.4), 0.58, trim, 1.00);
                c.bolt(x, 11.35);
            }
            c.panel([5., 3.75, 6., 4.25], Steel);
            ornament(&mut c, 8., 5.75, 1.53, trim);
            c.rect([7.05, 8., 1.90, 4.4], trim, 1.07);
            c.rect([5., 11.0, 6., 1.15], GreenEnamel, 1.41);
        }
        "lore_enchanter_top" => {
            c.panel([1., 1., 14., 14.], paint);
            if side == 64 {
                c.panel([3., 3., 10., 10.], Wood);
                c.panel([4.3, 4.3, 7.4, 7.4], Brass);
            } else {
                slots(&mut c, &[4.0, 6.6, 9.2, 11.8], 2.2, 3.15, trim);
                slots(&mut c, &[4.0, 6.6, 9.2, 11.8], 10.65, 3.15, trim);
            }
            ornament(&mut c, 8., 8., 3.1, trim);
            for y in [2.1, 13.9] {
                rivet_row(&mut c, &[2.1, 13.9], y);
            }
        }
        "lore_enchanter_bottom" => {
            c.panel([1., 1., 14., 14.], Steel);
            c.disk(8., 8., 3.9, trim, 1.12);
            c.disk(8., 8., 3.05, Black, 1.05);
            if side == 32 {
                ornament(&mut c, 8., 8., 2.32, Iron);
            } else {
                c.disk(8., 8., 2.24, GreenEnamel, 1.55);
                c.disk(8., 8., 1.12, Green, 0.81);
            }
        }
        "lore_press" => {
            c.panel([0.5, 10., 15., 5.65], mount);
            if side == 32 {
                c.paint(Signal, 1.0, |x, y| {
                    y > 13.6 && (x + y).rem_euclid(4.0) < 1.7
                });
                c.panel([4.65, 10.45, 6.7, 2.3], Uniform);
            } else {
                c.panel([4.0, 10.65, 8.0, 2.95], trim);
                c.rect([4.85, 11.45, 6.3, 1.10], Linen, 1.03);
                slots(&mut c, &[11.68, 12.18, 12.70], 5.75, 4.5, trim);
            }
            for x in [1.1, 12.9] {
                c.panel([x, 1.4, 2.0, 8.8], paint);
                c.bolt(x + 1., 8.75);
            }
            c.rect([6.7, 1.7, 2.6, 3.62], trim, 1.15);
            c.panel([3.0, 5.05, 10.0, 1.95], Iron);
            rivet_row(&mut c, &[2.15, 13.85], 12.0);
        }
        "lore_press_top" => {
            c.panel([0.8, 1.0, 14.4, 14.0], paint);
            if side == 64 {
                c.panel([3.0, 3.5, 10.0, 9.0], Wood);
            } else {
                c.panel([3.1, 3.1, 9.8, 9.8], Steel);
            }
            c.panel([4.35, 4.75, 7.3, 6.5], if side == 32 { Iron } else { trim });
            c.line((8., 5.1), (8., 10.9), 0.37, Black, 0.97);
            for y in [6.3, 7.65, 9.0] {
                c.line((5.15, y), (7.32, y), 0.41, Linen, 0.88);
                c.line((8.68, y), (10.85, y), 0.41, Linen, 0.88);
            }
            for y in [2.6, 13.4] {
                rivet_row(&mut c, &[2.6, 13.4], y);
            }
        }
        _ => return None,
    }
    Some(c)
}
