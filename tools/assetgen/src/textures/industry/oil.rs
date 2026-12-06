//! Faces des machines à pétrole. Les repères des tôles suivent les boîtes de blocks.ron.

use crate::mechanical_art::{Canvas, Mat, Mat::*};
use crate::textures::texel_hash;

#[derive(Clone, Copy)]
struct Finish {
    casing: Mat,
    trim: Mat,
    vessel: Mat,
}

fn finish(side: usize) -> Finish {
    let (casing, trim, vessel) = match side {
        32 => (Uniform, Signal, Steel),
        64 => (GreenEnamel, Brass, Copper),
        128 => (CastIron, Copper, Steel),
        _ => (Enamel, Brass, Steel),
    };
    Finish {
        casing,
        trim,
        vessel,
    }
}

fn bolts(c: &mut Canvas, xs: &[f32], ys: &[f32]) {
    for &y in ys {
        for &x in xs {
            c.bolt(x, y);
        }
    }
}

fn socket(c: &mut Canvas, x: f32, y: f32, radius: f32, trim: Mat) {
    c.disk(x, y, radius, Black, 0.94);
    c.disk(x, y, radius * 0.86, trim, 1.07);
    c.disk(x, y, radius * 0.61, CastIron, 0.82);
    c.disk(x, y, radius * 0.31, Steel, 1.3);
}

fn seam(c: &mut Canvas, y: f32, trim: Mat) {
    c.rect([0., y, 16., 0.78], trim, 0.94);
    c.rect([0., y, 16., 0.20], Iron, 1.16);
    c.rect([0., y + 0.59, 16., 0.19], CastIron, 0.60);
}

fn panel_glass(c: &mut Canvas, rect: [f32; 4], trim: Mat) {
    let [x, y, w, h] = rect;
    c.panel([x - 0.45, y - 0.37, w + 0.90, h + 0.74], trim);
    c.rect(rect, Black, 0.72);
    c.rect([x + 0.05, y + 0.04, 0.24, h - 0.08], Steel, 0.84);
    c.rect([x + w - 0.32, y + 0.14, 0.22, h - 0.28], Steel, 0.62);
}

fn pump(c: &mut Canvas, side: usize, f: Finish, top: bool) {
    if top {
        c.panel([0.45, 1.35, 15.1, 13.3], f.casing);
        c.panel([1.04, 6.05, 13.85, 3.9], Steel);
        c.rect([1.08, 6.37, 13.40, 0.38], f.trim, 1.17);
        c.rect([1.08, 9.04, 13.40, 0.36], f.trim, 0.74);
        c.panel([5.75, 5.65, 4.1, 4.70], f.casing);
        bolts(c, &[1.70, 14.30], &[2.33, 13.74]);
        return;
    }
    c.rect([0., 14.01, 16., 1.99], CastIron, 0.78);
    c.rect([0., 14.12, 16., 0.31], Iron, 0.95);
    c.panel([4.32, 12.02, 5.7, 1.94], f.casing);
    c.panel([6.56, 4.95, 2.4, 7.12], f.casing);
    c.rect([7.38, 5.12, 0.51, 6.62], f.trim, 0.9);
    c.panel(
        [2.08, 2.65, 12.07, 1.65],
        if side == 64 { f.casing } else { Steel },
    );
    c.rect([3.35, 2.68, 9.10, 0.44], f.trim, 1.26);
    c.panel([0.88, 1.64, 2.70, 3.60], f.trim);
    c.panel([12.40, 3.6, 1.91, 2.97], CastIron);
    c.rect([2.04, 5.12, 0.65, 6.95], Iron, 1.27);
    socket(c, 7.78, 4.00, 1.00, f.trim);
    bolts(c, &[1.58, 13.46], &[3.96]);
    if side == 32 {
        c.paint(Signal, 1.12, |x, y| {
            y > 14.62 && (x + y).rem_euclid(3.2) < 1.25
        });
    } else {
        c.rect([1.2, 15.01, 13.6, 0.34], f.trim, 0.72);
    }
}

fn column(c: &mut Canvas, f: Finish, name: &str, side: usize) {
    if name == "distiller_top" {
        c.panel([1.25, 1.25, 13.5, 13.5], f.casing);
        socket(c, 8., 8., 4.23, f.trim);
        c.disk(8., 8., 2.27, f.vessel, 0.96);
        c.disk(8., 8., 1.25, Black, 0.79);
        bolts(c, &[4.52, 11.48], &[4.52, 11.48]);
        return;
    }
    c.panel([3.85, 1.25, 8.3, 12.32], f.vessel);
    c.rect([4.52, 1.81, 0.85, 11.52], f.vessel, 1.23);
    c.rect([10.82, 1.82, 0.79, 11.52], f.vessel, 0.72);
    c.rect([5.27, 1.85, 0.22, 11.39], Iron, 1.11);
    for y in [2.46, 6.55, 10.71] {
        seam(c, y, f.trim);
        bolts(c, &[4.25, 11.75], &[y + 0.37]);
    }
    c.rect([0., 13.52, 16., 2.48], f.casing, 0.86);
    c.rect([2.0, 14.08, 12., 0.39], f.trim, 0.94);
    bolts(c, &[2.5, 13.5], &[14.8]);
    if name == "distiller_front" {
        // Des repères de hauteur dans le modèle, pas des approximations de π.
        #[allow(clippy::approx_constant)]
        let rows = [3.14, 7.24, 11.34];
        for (i, y) in rows.into_iter().enumerate() {
            panel_glass(c, [5.61, y, 4.83, 1.75], f.trim);
            let mark = [Linen, Brass, Oxide][i];
            c.rect([10.64, y + 0.68, 0.67, 0.40], mark, 1.05);
        }
    } else {
        if side == 64 {
            c.rect([5.63, 2.1, 0.32, 10.68], Iron, 0.9);
        }
        socket(c, 8., 8., 2.0, f.trim);
    }
}

fn vat(c: &mut Canvas, f: Finish, name: &str, side: usize) {
    if name == "tar_vat_top" {
        c.panel([1.5, 2., 13., 12.], f.casing);
        c.disk(8., 8., 4.45, Black, 0.93);
        c.disk(8., 8., 3.97, f.trim, 0.86);
        c.disk(8., 8., 3.45, CastIron, 0.90);
        c.panel([6.96, 5.60, 2.08, 4.72], Iron);
        bolts(c, &[4.72, 11.28], &[4.72, 11.28]);
        return;
    }
    c.panel([1.9, 4.65, 12.2, 9.44], f.casing);
    c.rect([0., 4.02, 16., 1.24], f.trim, 0.93);
    c.rect([0., 4.03, 16., 0.24], Iron, 1.13);
    c.rect([0., 14., 16., 2.], CastIron, 0.73);
    seam(c, 12.92, f.trim);
    if name == "tar_vat_front" {
        panel_glass(c, [5.92, 6.93, 4.15, 5.22], f.trim);
        for y in [7.6, 9.4, 11.3] {
            c.rect([10.31, y, 0.67, 0.24], Linen, 0.84);
        }
        bolts(c, &[3.38, 12.62], &[6.13, 12.17]);
    } else {
        if side == 32 {
            c.paint(Signal, 0.99, |x, y| {
                (10.13..11.24).contains(&y) && (x + y).rem_euclid(3.) < 1.25
            });
        } else {
            c.panel([3.15, 6., 9.75, 5.94], CastIron);
        }
        socket(c, 8., 8., 2.02, f.trim);
    }
}

fn engine(c: &mut Canvas, side: usize, f: Finish, top: bool) {
    if top {
        c.panel([1.50, 3.15, 13.0, 9.65], f.casing);
        for x in [1.50, 5.88, 10.33] {
            c.panel([x, 4., 4.24, 8.], f.vessel);
            c.rect([x + 0.8, 4.45, 0.39, 7.1], f.trim, 0.86);
            c.rect([x + 2.0, 4.45, 0.29, 7.1], CastIron, 0.74);
        }
        socket(c, 8., 8., 1.92, f.trim);
        return;
    }
    c.panel([1.0, 5.44, 14.0, 7.67], f.casing);
    for x in [1.55, 5.97, 10.36] {
        c.panel([x, 2.03, 4.23, 3.49], f.vessel);
        for y in [2.63, 3.57, 4.50] {
            c.rect([x + 0.20, y, 3.77, 0.41], CastIron, 0.58);
            c.rect([x + 0.20, y + 0.42, 3.77, 0.18], Iron, 1.13);
        }
    }
    c.panel(
        [2.63, 9.31, 10.74, 1.18],
        if side == 64 { Copper } else { f.trim },
    );
    c.rect([0., 13.01, 16., 1.61], CastIron, 0.76);
    c.rect([1.30, 13.05, 13.4, 0.30], Iron, 0.86);
    c.panel([10.45, 6.4, 3.83, 2.55], Steel);
    socket(c, 12.28, 7.64, 0.98, f.trim);
    for x in if side == 32 {
        [2.05, 3.22, 4.38]
    } else {
        [4.1, 6.14, 8.18]
    } {
        c.rect([x, 10.97, 0.72, 1.08], CastIron, 0.67);
    }
    bolts(c, &[2.3, 13.7], &[7.63, 12.33]);
}

fn asphalt(side: usize) -> Canvas {
    let (cells, tint, contrast) = match side {
        32 => (12, [43., 49., 57.], 0.82),
        64 => (18, [51., 48., 43.], 0.96),
        128 => (28, [46., 47., 48.], 1.15),
        _ => (10, [44., 48., 51.], 0.72),
    };
    let mut c = Canvas::transparent(side);
    let hash = |x: i32, y: i32, seed| {
        let n = texel_hash(
            x.rem_euclid(cells) as usize,
            y.rem_euclid(cells) as usize,
            seed,
        );
        (n & 255) as f32 / 255.
    };
    for (i, px) in c.pixels.iter_mut().enumerate() {
        let (x, y) = (i % side, i / side);
        let (u, v) = (
            (x as f32 + 0.5) / side as f32,
            (y as f32 + 0.5) / side as f32,
        );
        let (a, b) = (u * cells as f32, v * cells as f32);
        let mut chip: f32 = 0.0;
        for dy in -1..=1 {
            for dx in -1..=1 {
                let (gx, gy) = (a as i32 + dx, b as i32 + dy);
                let px = gx as f32 + 0.12 + 0.76 * hash(gx, gy, 0x941);
                let py = gy as f32 + 0.10 + 0.80 * hash(gx, gy, 0x51b);
                let (sx, sy) = (a - px, b - py);
                let radius = 0.18 + 0.27 * hash(gx, gy, 0xa92);
                let distance = sx.abs().max(sy.abs()) + 0.37 * sx.abs().min(sy.abs());
                let edge = ((radius - distance) * 9.0 + 0.45).clamp(0.0, 1.0);
                let slope = (0.63 - 0.42 * (sx + sy) / radius).clamp(0.18, 1.0);
                chip = chip.max(edge * slope * (6.2 + 19.0 * hash(gx, gy, 0xfa2)));
            }
        }
        let variation = (std::f32::consts::TAU * (2.0 * u + v)).sin()
            * (std::f32::consts::TAU * (u - 3.0 * v)).cos();
        let fine = (texel_hash(x, y, 0xbaf) & 255) as f32 / 255. - 0.5;
        let grain = (chip - 5.5) * contrast + 2.5 * variation + 4.8 * fine;
        *px = [
            (tint[0] + grain) as u8,
            (tint[1] + grain) as u8,
            (tint[2] + grain) as u8,
            255,
        ];
    }
    c
}

fn item(name: &str, side: usize) -> Option<Canvas> {
    let mut c = Canvas::transparent(side);
    match name {
        "seal" => {
            let f = finish(side);
            c.disk(8., 8.28, 6.05, Black, 0.86);
            c.disk(8., 7.82, 5.91, if side == 64 { Brass } else { Steel }, 0.93);
            c.disk(8., 7.82, 5.08, CastIron, 0.73);
            c.disk(8., 7.82, 3.84, f.trim, 0.77);
            c.disk(8., 7.82, 3.24, Black, 0.67);
            for (x, y) in [(8., 2.99), (3.18, 7.82), (12.82, 7.82), (8., 12.66)] {
                c.disk(x, y, 0.52, Black, 0.72);
            }
            for (i, px) in c.pixels.iter_mut().enumerate() {
                let u = (i % side) as f32 * 16. / side as f32 + 8. / side as f32;
                let v = (i / side) as f32 * 16. / side as f32 + 8. / side as f32;
                if (u - 8.).hypot(v - 7.82) < 3.0 {
                    *px = [0; 4];
                }
            }
        }
        "bitumen" => {
            let mat = CastIron;
            c.polygon(
                &[
                    (1.54, 10.18),
                    (3.38, 6.99),
                    (7.98, 6.29),
                    (11.49, 8.06),
                    (10.9, 12.76),
                    (7.89, 14.4),
                    (2.65, 13.13),
                ],
                Black,
                0.9,
            );
            c.polygon(
                &[
                    (2.13, 10.28),
                    (3.44, 7.19),
                    (8.2, 6.64),
                    (11.11, 8.36),
                    (8.9, 11.02),
                    (4.94, 11.7),
                ],
                mat,
                0.90,
            );
            c.polygon(
                &[
                    (5.33, 6.39),
                    (7.30, 3.38),
                    (10.94, 2.29),
                    (14.26, 4.79),
                    (14.49, 9.79),
                    (11.09, 12.49),
                    (7.15, 11.21),
                ],
                Black,
                1.05,
            );
            c.polygon(
                &[
                    (5.33, 6.39),
                    (7.3, 3.38),
                    (10.94, 2.29),
                    (14.26, 4.79),
                    (11.59, 7.34),
                    (8.13, 7.73),
                ],
                mat,
                if side == 64 { 1.02 } else { 1.20 },
            );
            c.polygon(
                &[
                    (8.13, 7.73),
                    (11.59, 7.34),
                    (14.25, 4.79),
                    (14.21, 9.25),
                    (11.14, 11.5),
                    (9.05, 10.67),
                ],
                CastIron,
                0.74,
            );
            let glint = if side == 64 { Copper } else { Steel };
            c.line((8.1, 4.18), (10.52, 3.38), 0.38, glint, 0.91);
            c.line((9.18, 6.98), (12.69, 5.25), 0.24, Iron, 0.82);
        }
        _ => return None,
    }
    Some(c)
}

pub(super) fn draw(name: &str, side: usize, is_item: bool) -> Option<Canvas> {
    if is_item {
        return item(name, side);
    }
    let f = finish(side);
    let paint: fn(&mut Canvas, &str, usize, Finish) = match name {
        "asphalt" => return Some(asphalt(side)),
        "pumpjack" | "pumpjack_top" => |c, name, side, f| pump(c, side, f, name == "pumpjack_top"),
        "distiller" | "distiller_front" | "distiller_top" => {
            |c, name, side, f| column(c, f, name, side)
        }
        "tar_vat" | "tar_vat_front" | "tar_vat_top" => |c, name, side, f| vat(c, f, name, side),
        "fuel_engine" | "fuel_engine_top" => {
            |c, name, side, f| engine(c, side, f, name == "fuel_engine_top")
        }
        _ => return None,
    };
    let mut c = Canvas::new(side, f.casing);
    paint(&mut c, name, side, f);
    Some(c)
}
