//! Silhouettes et garnitures propres aux aliments, avec un service différent par pack.

use crate::mechanical_art::{Canvas, Mat, Mat::*};

fn oval(c: &mut Canvas, at: [f32; 2], radii: [f32; 2], mat: Mat, shade: f32) {
    c.paint(mat, shade, |x, y| {
        ((x - at[0]) / radii[0]).powi(2) + ((y - at[1]) / radii[1]).powi(2) <= 1.
    });
}

fn dice(c: &mut Canvas, x: f32, y: f32, r: f32, mat: Mat) {
    c.polygon(
        &[
            (x - r, y - r * 0.36),
            (x, y - r),
            (x + r, y - r * 0.36),
            (x + r, y + r * 0.58),
            (x, y + r),
            (x - r, y + r * 0.58),
        ],
        mat,
        0.80,
    );
    c.polygon(
        &[
            (x - r, y - r * 0.36),
            (x, y - r),
            (x + r, y - r * 0.36),
            (x, y + r * 0.16),
        ],
        mat,
        1.16,
    );
    c.line((x, y + r * 0.28), (x, y + r * 0.9), r * 0.25, mat, 1.02);
}

fn leaf(c: &mut Canvas, x: f32, y: f32, r: f32, dir: f32, mat: Mat) {
    c.polygon(
        &[
            (x - r, y + 0.18 * r),
            (x - r * 0.45, y - r * 0.67 * dir),
            (x + r, y - r * 0.35 * dir),
            (x + r * 0.62, y + r * 0.53 * dir),
            (x, y + r * 0.55 * dir),
        ],
        mat,
        0.99,
    );
    c.line(
        (x - r * 0.7, y + 0.06 * r),
        (x + r * 0.72, y - r * 0.22 * dir),
        0.25,
        mat,
        1.29,
    );
}

fn fish(c: &mut Canvas, x: f32, y: f32, r: f32) {
    c.polygon(
        &[
            (x - r, y + r * 0.30),
            (x - r * 0.7, y - r * 0.08),
            (x + r * 0.61, y - r * 0.51),
            (x + r, y - r * 0.14),
            (x + r * 0.49, y + r * 0.36),
            (x - r * 0.56, y + r * 0.62),
        ],
        Skin,
        1.17,
    );
    c.line(
        (x - r * 0.75, y + r * 0.41),
        (x + r * 0.60, y + r * 0.15),
        r * 0.13,
        Steel,
        1.03,
    );
    for a in [-0.48, 0.0, 0.48] {
        c.line(
            (x + r * a, y + r * 0.29),
            (x + r * (a + 0.24), y - r * 0.19),
            r * 0.083,
            Linen,
            1.14,
        );
    }
}

fn mushroom(c: &mut Canvas, x: f32, y: f32, r: f32) {
    oval(c, [x, y], [r, r * 0.61], Wood, 0.88);
    oval(
        c,
        [x - 0.09 * r, y + 0.10 * r],
        [r * 0.82, r * 0.45],
        Linen,
        0.95,
    );
    c.rect([x - 0.22 * r, y + 0.25 * r, r * 0.46, r * 0.5], Linen, 1.1);
    c.line(
        (x - 0.53 * r, y + 0.11 * r),
        (x + 0.53 * r, y + 0.11 * r),
        r * 0.12,
        Wood,
        0.83,
    );
}

fn fruit(c: &mut Canvas, x: f32, y: f32, r: f32, peel: Mat) {
    oval(c, [x, y], [r, r * 0.66], peel, 1.03);
    oval(
        c,
        [x - 0.16 * r, y - 0.08 * r],
        [r * 0.77, r * 0.52],
        Linen,
        1.1,
    );
    c.line(
        (x - 0.25 * r, y + r * 0.16),
        (x + 0.25 * r, y - r * 0.10),
        r * 0.19,
        Wood,
        0.85,
    );
}

fn berry(c: &mut Canvas, x: f32, y: f32, r: f32, mat: Mat) {
    oval(c, [x, y], [r, 0.82 * r], mat, 0.72);
    oval(
        c,
        [x - 0.25 * r, y - 0.24 * r],
        [0.62 * r, 0.47 * r],
        mat,
        1.14,
    );
}

fn plate(c: &mut Canvas, side: usize, wide: bool, fill: Mat) {
    let (vessel, bright) = match side {
        32 => (Enamel, 1.21),
        64 => (Oxide, 1.05),
        _ => (Linen, 0.95),
    };
    let (bottom, mouth) = if wide { (12.25, 7.92) } else { (14.2, 7.8) };
    let lower = if wide {
        4.7
    } else if side == 64 {
        3.5
    } else {
        4.2
    };
    c.polygon(
        &[
            (0.65, mouth),
            (15.35, mouth),
            (11.95, bottom),
            (lower, bottom),
        ],
        vessel,
        0.70,
    );
    c.line(
        (lower + 0.3, bottom - 0.39),
        (11.95, bottom - 0.39),
        0.62,
        vessel,
        bright,
    );
    oval(
        c,
        [8., mouth],
        [7.46, if wide { 4.25 } else { 3.68 }],
        vessel,
        bright,
    );
    if side == 64 {
        oval(c, [8., mouth], [6.68, 3.38], Brass, 0.94);
    } else if side >= 128 {
        oval(c, [8., mouth], [6.92, 3.54], Iron, 0.94);
    }
    oval(
        c,
        [8., mouth + 0.13],
        [5.98, if wide { 3.23 } else { 2.73 }],
        fill,
        0.92,
    );
    oval(
        c,
        [7.62, mouth - 0.13],
        [5.34, if wide { 2.80 } else { 2.31 }],
        fill,
        1.12,
    );
}

fn dish(name: &str, side: usize) -> Option<Canvas> {
    let (mat, wide) = match name {
        "vegetable_soup" => (Signal, false),
        "mushroom_soup" => (Skin, false),
        "meat_stew" => (Oxide, false),
        "fish_soup" => (Brass, false),
        "nut_porridge" => (Linen, false),
        "barley_pot" => (Brass, false),
        "berry_compote" => (Red, false),
        "fruit_compote" => (Hot, false),
        "red_broth" => (Red, false),
        "mash" => (Linen, true),
        "dumplings" => (Skin, true),
        "fish_and_potatoes" => (Iron, true),
        "salad" => (GreenEnamel, true),
        "stuffed_cabbage" => (GreenEnamel, true),
        _ => return None,
    };
    let mut c = Canvas::transparent(side);
    plate(&mut c, side, wide, mat);
    let factor = if side == 32 { 1.13 } else { 1.0 };
    let points = if side >= 128 {
        [
            (5.6, 6.2),
            (10.4, 8.8),
            (5.35, 9.18),
            (8.3, 7.55),
            (10.7, 6.18),
        ]
    } else {
        [
            (5.1, 7.2),
            (9.9, 8.7),
            (6.2, 9.2),
            (8.25, 6.35),
            (11.45, 7.0),
        ]
    };
    match name {
        "vegetable_soup" | "meat_stew" | "barley_pot" => {
            let garnish = match name {
                "meat_stew" => [Wood, Brass, Hot, Oxide, Skin],
                "barley_pot" => [Linen, Skin, Brass, Linen, Wood],
                _ => [Hot, GreenEnamel, Brass, Hot, Green],
            };
            for ((x, y), m) in points.into_iter().zip(garnish) {
                dice(&mut c, x, y, 0.91 * factor, m);
            }
            leaf(&mut c, 8.2, 8.45, 1.45, 1.0, GreenEnamel);
        }
        "mushroom_soup" => {
            for ((x, y), r) in points.into_iter().take(3).zip([1.65, 1.35, 1.05]) {
                mushroom(&mut c, x, y, r * factor);
            }
        }
        "fish_soup" | "fish_and_potatoes" => {
            fish(
                &mut c,
                7.55,
                if wide { 7.05 } else { 7.65 },
                if wide { 4.25 } else { 3.35 },
            );
            for (x, y) in if wide {
                [(5.15, 10.05), (10.75, 9.3), (11.55, 7.75)]
            } else {
                [(5.8, 6.1), (8.9, 9.36), (11.85, 7.3)]
            } {
                dice(&mut c, x, y, 0.82, Brass);
            }
        }
        "nut_porridge" => {
            for ((x, y), r) in points.into_iter().zip([0.87, 1.05, 0.73, 1.24, 0.9]) {
                oval(&mut c, [x, y], [r, r * 0.62], Wood, 1.12);
                c.line(
                    (x - 0.5 * r, y + 0.2 * r),
                    (x + 0.55 * r, y - 0.16 * r),
                    r * 0.24,
                    Brass,
                    1.13,
                );
            }
        }
        "berry_compote" | "fruit_compote" => {
            for (i, (x, y)) in points.into_iter().enumerate() {
                if name == "berry_compote" {
                    berry(
                        &mut c,
                        x,
                        y,
                        1.16 * factor,
                        if i % 3 == 0 { Uniform } else { Red },
                    );
                } else {
                    fruit(
                        &mut c,
                        x,
                        y,
                        1.36 * factor,
                        if i % 3 == 0 { Red } else { Hot },
                    );
                }
            }
            leaf(&mut c, 8.0, 5.25, 1.15, 1., GreenEnamel);
        }
        "red_broth" => {
            c.line((4.25, 7.85), (7.7, 8.93), 0.46, Hot, 1.18);
            c.line((8.86, 7.96), (11.35, 6.93), 0.39, Linen, 1.06);
            leaf(&mut c, 8.22, 7.1, 1.4, -1.0, GreenEnamel);
        }
        "mash" => {
            for (i, (x, y)) in [(6.0, 8.9), (9.7, 8.6), (8.05, 6.75)]
                .into_iter()
                .enumerate()
            {
                oval(&mut c, [x, y], [2.65, 1.7], Linen, 0.91 + i as f32 * 0.12);
            }
            c.line((6.0, 7.4), (9.25, 6.6), 0.42, Linen, 1.32);
            leaf(&mut c, 8.2, 7.2, 0.88, 1.0, GreenEnamel);
        }
        "dumplings" => {
            for (x, y) in [(5.1, 7.1), (10.15, 6.85), (8.3, 9.55)] {
                oval(&mut c, [x, y], [2.18, 1.36], Linen, 1.02);
                oval(&mut c, [x + 0.13, y - 0.25], [1.37, 0.73], Brass, 1.16);
                for dx in [-0.88, -0.41, 0.05, 0.51, 0.99] {
                    c.line(
                        (x + dx, y + 0.48),
                        (x + 1.12 * dx, y + 1.0),
                        0.22,
                        Linen,
                        0.77,
                    );
                }
            }
        }
        "salad" => {
            for (i, (x, y)) in points.into_iter().enumerate() {
                leaf(
                    &mut c,
                    x,
                    y,
                    2.18,
                    if i % 2 == 0 { 1.0 } else { -1.0 },
                    if i % 2 == 0 { Green } else { GreenEnamel },
                );
                if i % 2 == 1 {
                    oval(&mut c, [x - 0.3, y - 0.16], [0.59, 0.41], Wood, 1.23);
                }
            }
        }
        "stuffed_cabbage" => {
            for (x, y) in [(5.75, 8.45), (9.95, 7.15)] {
                oval(&mut c, [x, y], [2.5, 1.9], GreenEnamel, 1.21);
                oval(&mut c, [x + 1.33, y + 0.29], [0.95, 1.14], Oxide, 0.94);
                c.line((x - 1.6, y - 0.85), (x + 1.4, y + 0.61), 0.45, Linen, 0.88);
                c.line((x - 1.4, y + 0.78), (x + 0.94, y - 1.1), 0.31, Green, 0.94);
            }
        }
        _ => unreachable!("plat déclaré"),
    }
    Some(c)
}

fn pie(side: usize, sweet: bool) -> Canvas {
    let mut c = Canvas::transparent(side);
    if side >= 128 && !sweet {
        // Une part, avec la farce apparente sous le bord feuilleté.
        c.polygon(
            &[
                (1.55, 10.36),
                (13.73, 4.12),
                (14.1, 10.08),
                (11.32, 12.85),
                (1.72, 13.4),
            ],
            Skin,
            1.02,
        );
        c.polygon(
            &[(2.29, 11.26), (11.62, 8.67), (11.26, 11.75), (2.43, 12.55)],
            Oxide,
            0.87,
        );
        c.line((1.95, 10.66), (11.84, 8.23), 0.54, Linen, 1.02);
        c.line((1.8, 12.99), (11.35, 12.12), 0.51, Brass, 1.19);
        c.polygon(
            &[
                (1.6, 10.34),
                (11.45, 4.1),
                (13.74, 4.12),
                (14.1, 6.05),
                (11.52, 8.5),
            ],
            Brass,
            1.10,
        );
        c.line((11.67, 4.48), (13.72, 5.85), 0.63, Linen, 1.03);
        for (x, y) in [(7.33, 7.53), (9.05, 6.45), (10.73, 5.86)] {
            c.line((x - 0.64, y + 0.19), (x + 0.6, y - 0.15), 0.33, Oxide, 0.84);
        }
        return c;
    }
    let tin = if side == 64 { Oxide } else { Steel };
    c.polygon(
        &[(0.8, 8.0), (15.2, 8.0), (12.8, 13.55), (3.2, 13.55)],
        tin,
        0.81,
    );
    oval(&mut c, [8., 8.12], [7.25, 4.12], Skin, 1.18);
    oval(
        &mut c,
        [8., 8.0],
        [6.34, 3.43],
        if sweet { Oxide } else { Brass },
        if sweet { 1.05 } else { 1.15 },
    );
    if sweet {
        for (x, y) in [
            (5.5, 7.6),
            (8.75, 6.6),
            (10.25, 9.35),
            (7.45, 9.68),
            (11.6, 7.46),
        ] {
            berry(&mut c, x, y, 0.95, Red);
        }
        if side == 64 {
            for (x, y) in [(5.4, 8.9), (8.2, 6.1), (8.8, 9.3), (11.3, 8.25)] {
                berry(&mut c, x, y, 0.83, if x < 8.5 { Red } else { Uniform });
            }
            leaf(&mut c, 8.1, 7.9, 1.05, 1., GreenEnamel);
        } else {
            c.paint(Linen, 0.92, |x, y| {
                let inside = ((x - 8.) / 6.31).powi(2) + ((y - 8.) / 3.39).powi(2) < 1.;
                let spacing = if side >= 128 { 3.55 } else { 4.4 };
                let width = if side >= 128 { 0.48 } else { 0.73 };
                inside
                    && ((x + y * 1.6).rem_euclid(spacing) < width
                        || (x - y * 1.6).rem_euclid(spacing) < width)
            });
        }
    } else {
        for (x, y) in [(6.4, 7.25), (8.5, 6.45), (9.85, 8.45)] {
            c.line((x - 0.7, y + 0.51), (x + 1.18, y - 0.33), 0.54, Oxide, 0.78);
        }
        c.line((4.2, 8.55), (5.5, 6.91), 0.38, Linen, 1.1);
    }
    for i in 0..16 {
        let (y, x) = (i as f32 * std::f32::consts::TAU / 16.).sin_cos();
        oval(
            &mut c,
            [8. + x * 6.92, 8.12 + y * 3.92],
            [0.48, 0.31],
            Brass,
            0.95,
        );
    }
    c
}

pub(super) fn draw(name: &str, side: usize) -> Option<Canvas> {
    let mut c = Canvas::transparent(side);
    match name {
        "knife" => {
            let broad = side == 64;
            let grip = if side == 32 { Uniform } else { Wood };
            c.polygon(
                &[
                    (5.8, 8.65),
                    (13.85, 0.8),
                    (15.1, 2.45),
                    (14.6, if broad { 6.1 } else { 4.95 }),
                    (8.75, 11.42),
                    (6.1, 10.54),
                ],
                Steel,
                1.16,
            );
            c.polygon(
                &[
                    (8.55, 10.5),
                    (14.92, 3.62),
                    (14.6, if broad { 6.1 } else { 4.95 }),
                    (8.75, 11.42),
                ],
                Iron,
                1.21,
            );
            c.line((1.8, 14.25), (7.45, 9.11), 3.12, Black, 1.17);
            c.line(
                (1.9, 13.98),
                (6.45, 9.8),
                2.27,
                grip,
                if broad { 1.29 } else { 0.92 },
            );
            c.line((6.40, 10.26), (7.41, 9.33), 2.35, Iron, 1.01);
            for (x, y) in [(2.8, 13.07), (4.95, 11.38)] {
                c.bolt(x, y);
            }
        }
        "flour" if side >= 128 => {
            c.polygon(
                &[
                    (1.83, 12.47),
                    (3.8, 6.02),
                    (3.54, 4.29),
                    (5.16, 3.22),
                    (11.78, 3.28),
                    (13.13, 4.55),
                    (12.48, 6.1),
                    (14.16, 13.22),
                    (12.27, 14.66),
                    (3.71, 14.74),
                ],
                Linen,
                0.72,
            );
            c.line((12.17, 7.1), (13.02, 12.18), 0.43, Linen, 0.94);
            oval(&mut c, [8.14, 4.45], [4.52, 1.52], Wood, 0.89);
            oval(&mut c, [8.0, 4.36], [3.87, 1.19], Linen, 1.1);
            oval(&mut c, [8.2, 4.02], [2.26, 0.97], Linen, 1.32);
            c.line((3.75, 4.82), (7.7, 5.88), 0.49, Linen, 1.05);
            c.line((4.9, 7.4), (4.08, 12.72), 0.4, Linen, 0.82);
            c.panel([6.32, 8.49, 3.74, 3.69], Wood);
            c.line((7.2, 10.64), (9.08, 9.32), 0.5, Linen, 1.06);
        }
        "flour" => {
            let bag = if side == 32 { Linen } else { Skin };
            c.polygon(
                &[
                    (2.0, 13.0),
                    (3.8, 6.25),
                    (5.65, 4.95),
                    (4.95, 2.2),
                    (11.24, 1.96),
                    (10.45, 4.9),
                    (12.74, 7.02),
                    (14.1, 13.4),
                    (12.65, 14.75),
                    (3.75, 14.6),
                ],
                bag,
                0.87,
            );
            c.line((5.15, 4.6), (11.0, 4.6), 0.84, Wood, 0.95);
            c.line((4.15, 8.0), (3.45, 12.6), 0.39, Linen, 1.13);
            c.panel([5., 7.35, 6., 4.7], Linen);
            for (x, y) in [(7., 9.), (9.2, 8.5), (8.15, 10.8)] {
                oval(&mut c, [x, y], [0.48, 0.82], Brass, 1.03);
            }
        }
        "diced_carrot" | "diced_potato" | "minced_meat" | "shredded_cabbage"
        | "sliced_mushroom" | "sliced_fruit" => {
            let spots = if side >= 128 {
                [
                    (2.95, 10.8),
                    (6.2, 12.59),
                    (10.05, 11.73),
                    (12.57, 8.98),
                    (7.51, 8.1),
                    (9.55, 4.62),
                ]
            } else if side == 64 {
                [
                    (4.1, 10.9),
                    (7.3, 12.1),
                    (11.8, 11.3),
                    (4.6, 7.8),
                    (10.8, 7.95),
                    (8.25, 5.95),
                ]
            } else {
                [
                    (3.5, 11.6),
                    (7.85, 11.4),
                    (11.8, 12.2),
                    (6.0, 8.45),
                    (10.55, 8.25),
                    (7.05, 5.1),
                ]
            };
            for (i, (x, y)) in spots.into_iter().enumerate() {
                match name {
                    "sliced_mushroom" => mushroom(&mut c, x, y, 2.0),
                    "sliced_fruit" => {
                        fruit(&mut c, x, y, 2.45, if i % 3 == 0 { Green } else { Red })
                    }
                    "shredded_cabbage" => leaf(
                        &mut c,
                        x,
                        y,
                        2.6,
                        if i % 2 == 0 { 1.0 } else { -1.0 },
                        if i % 3 == 0 { GreenEnamel } else { Green },
                    ),
                    "minced_meat" => {
                        oval(&mut c, [x, y], [1.95, 1.47], Red, 0.78);
                        c.line((x - 1.1, y - 0.2), (x + 1.34, y + 0.17), 0.49, Skin, 1.09);
                        c.line((x - 0.57, y - 0.43), (x + 0.61, y + 0.24), 0.43, Red, 1.18);
                    }
                    "diced_carrot" => dice(&mut c, x, y, 1.65, Hot),
                    _ => dice(&mut c, x, y, 1.77, if i % 3 == 0 { Brass } else { Linen }),
                }
            }
        }
        "fish_fillet" if side >= 128 => {
            fish(&mut c, 9.22, 6.45, 5.76);
            fish(&mut c, 6.88, 9.61, 5.48);
        }
        "fish_fillet" => fish(&mut c, 8.18, 7.71, if side == 64 { 6.62 } else { 6.19 }),
        "meat_pie" | "fruit_pie" => return Some(pie(side, name == "fruit_pie")),
        _ => return dish(name, side),
    }
    Some(c)
}
