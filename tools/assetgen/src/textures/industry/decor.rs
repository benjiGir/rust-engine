//! Finitions du décor d'atelier, dans les repères des modèles de blocks.ron.

use crate::mechanical_art::{Canvas, Mat, Mat::*};

#[derive(Clone, Copy)]
struct Finish {
    frame: Mat,
    wear: Mat,
    stripe: Mat,
    textile: Mat,
    ribs: usize,
}

fn finish(side: usize) -> Finish {
    let (frame, wear, stripe, textile, ribs) = match side {
        32 => (Uniform, Iron, Signal, Enamel, 4),
        64 => (GreenEnamel, Brass, Signal, Oxide, 6),
        128 => (CastIron, Steel, Signal, Belt, 7),
        _ => (Enamel, Iron, Signal, Oxide, 4),
    };
    Finish {
        frame,
        wear,
        stripe,
        textile,
        ribs,
    }
}

fn rivets(c: &mut Canvas, xs: &[f32], ys: &[f32]) {
    for &y in ys {
        for &x in xs {
            c.bolt(x, y);
        }
    }
}

fn border(c: &mut Canvas, width: f32, mat: Mat) {
    c.rect([0., 0., 16., width], mat, 1.14);
    c.rect([0., 16. - width, 16., width], mat, 0.68);
    c.rect([0., 0., width, 16.], mat, 0.88);
    c.rect([16. - width, 0., width, 16.], mat, 0.91);
}

fn hazard(c: &mut Canvas, v: f32, h: f32, side: usize, color: Mat) {
    c.rect([0., v, 16., h], color, 0.96);
    let pitch = if side == 32 { 4.0 } else { 3.2 };
    c.paint(CastIron, 0.72, |x, y| {
        (v..v + h).contains(&y) && (x + (y - v) * 0.85).rem_euclid(pitch) < pitch * 0.34
    });
    c.rect([0., v, 16., 0.22], color, 1.13);
}

fn catwalk(c: &mut Canvas, name: &str, side: usize, f: Finish) {
    if name == "catwalk_edge" {
        c.rect([0., 14.14, 16., 1.84], f.frame, 0.87);
        if side == 32 {
            hazard(c, 14.77, 1.23, side, f.stripe);
        } else {
            c.rect([0., 14.12, 16., 0.26], f.wear, 1.28);
            rivets(c, &[1.1, 5.2, 10.8, 14.9], &[15.15]);
            c.rect([0., 15.65, 16., 0.35], Steel, 0.68);
        }
        return;
    }
    c.paint(CastIron, 0.92, |_, _| true);
    for x in [4.0, 7.5, 11.0] {
        c.rect([x, 2., 1., 12.], Steel, 0.92);
        c.rect([x, 2., 0.25, 12.], f.wear, 1.23);
    }
    for y in [4., 7.6, 11.2] {
        c.rect([2., y, 12., 0.80], Steel, 0.83);
        c.rect([2., y, 12., 0.19], f.wear, 1.19);
    }
    border(c, 2., f.frame);
    if side != 32 {
        border(c, 0.38, f.wear);
    }
    rivets(c, &[1., 15.], &[1., 15.]);
}

fn railing(c: &mut Canvas, side: usize, name: &str, f: Finish) {
    if name == "railing_cap" {
        c.rect([0., 0., 16., 2.], f.wear, 1.12);
        c.rect([0., 0., 16., 0.42], f.frame, 1.23);
        c.rect([0., 1.55, 16., 0.45], Steel, 0.73);
        c.rect([0., 13.95, 16., 2.05], f.wear, 0.88);
        return;
    }
    for x in [0.35, 14.25] {
        c.rect([x, 1.45, 1.45, 13.9], f.frame, 0.97);
        c.rect([x + 0.18, 1.7, 0.36, 12.9], f.wear, 0.98);
    }
    c.rect(
        [0., 0.02, 16., 1.61],
        if side == 32 { f.stripe } else { f.wear },
        1.05,
    );
    c.rect([0., 1.08, 16., 0.47], f.frame, 0.90);
    c.rect([0., 6.43, 16., 1.16], f.wear, 0.91);
    c.rect([0., 6.46, 16., 0.22], Iron, 1.29);
    c.rect([0., 14.9, 16., 1.1], Steel, 0.82);
    rivets(c, &[1.0, 15.0], &[1., 15.33]);
}

fn lamp(c: &mut Canvas, name: &str, side: usize, f: Finish) {
    if name == "caged_lamp_cap" {
        c.panel([3.8, 3.8, 8.4, 8.4], f.frame);
        c.disk(8., 8., 3.42, f.wear, 0.97);
        c.disk(8., 8., 2.74, CastIron, 0.86);
        c.disk(
            8.,
            8.,
            1.83,
            if side == 128 { Copper } else { f.wear },
            0.84,
        );
        rivets(c, &[4.7, 11.3], &[4.7, 11.3]);
        return;
    }
    c.panel([3.8, 3.35, 8.4, 1.91], f.frame);
    c.panel([3.8, 14.55, 8.4, 1.45], f.frame);
    c.rect([3.8, 4.10, 8.4, 0.49], f.wear, 0.96);
    c.rect([3.8, 14.68, 8.4, 0.36], f.wear, 1.16);
    c.rect([5.8, 5.64, 4.4, 7.58], Brass, 0.78);
    c.rect([5.83, 6.13, 4.34, 6.30], Hot, 1.08);
    c.rect([6.12, 6.45, 3.76, 5.64], Signal, 1.28);
    c.rect([6.48, 7.1, 3.02, 4.1], Linen, 1.38);
    c.rect([6.96, 7.72, 2.08, 2.86], Linen, 1.54);
    for x in [4.31, 7.72, 10.90] {
        c.rect([x, 5.2, 0.62, 9.55], Steel, 0.77);
        c.rect([x, 5.5, 0.15, 8.95], Iron, 1.16);
    }
}

fn sheet(c: &mut Canvas, side: usize, name: &str, f: Finish) {
    match name {
        "sheet_corrugated" => {
            let period = 16.0 / f.ribs as f32;
            for x in (0..f.ribs).map(|i| i as f32 * period) {
                c.rect([x, 0., period, 16.], Steel, 0.70);
                c.rect([x + period * 0.12, 0., period * 0.64, 16.], Iron, 0.86);
                c.rect([x + period * 0.17, 0., period * 0.18, 16.], Iron, 1.20);
                c.rect([x + period * 0.67, 0., period * 0.15, 16.], Steel, 0.82);
            }
            if side == 64 {
                c.rect([0., 14.81, 16., 0.52], f.wear, 0.78);
            }
        }
        "sheet_riveted" => {
            c.panel(
                [0.3, 0.3, 15.4, 15.4],
                if side == 64 { f.frame } else { Steel },
            );
            border(c, 0.50, CastIron);
            c.rect([0.72, 0.74, 14.56, 0.42], Iron, 1.16);
            c.rect([1.13, 14.14, 13.74, 0.78], f.wear, 0.77);
            let fasteners: &[f32] = if side == 32 {
                &[1.7, 8.0, 14.3]
            } else {
                &[1.72, 5.85, 10.15, 14.28]
            };
            rivets(c, fasteners, &[1.72, 14.28]);
            rivets(c, &[1.72, 14.28], &[5.85, 10.15]);
            if side == 32 {
                c.rect([1.72, 7.75, 12.56, 0.51], Iron, 0.82);
            }
        }
        _ => {
            c.paint(Steel, 0.92, |_, _| true);
            let count = if side == 32 {
                6
            } else if side == 64 {
                8
            } else {
                10
            };
            let pitch = 16. / count as f32;
            for y in 0..count {
                for x in 0..count {
                    let cx = (x as f32 + 0.5) * pitch;
                    let cy = (y as f32 + 0.5) * pitch;
                    let direction = if (x + y) % 2 == 0 { 1. } else { -1. };
                    let r = 0.29 * pitch;
                    c.line(
                        (cx - r, cy - r * direction + 0.12),
                        (cx + r, cy + r * direction + 0.12),
                        pitch * 0.34,
                        CastIron,
                        0.74,
                    );
                    c.line(
                        (cx - r, cy - r * direction - 0.11),
                        (cx + r, cy + r * direction - 0.11),
                        pitch * 0.22,
                        Iron,
                        1.18,
                    );
                }
            }
        }
    }
}

fn container(c: &mut Canvas, side: usize, name: &str, f: Finish) {
    if name == "container_top" {
        c.paint(Steel, 0.88, |_, _| true);
        for at in [2.4, 5.9, 9.65, 13.3] {
            c.rect([1.0, at, 14., 0.72], Iron, 0.92);
            c.rect([1.0, at, 14., 0.21], Iron, 1.12);
        }
    } else {
        let paint = match name {
            "container_red" | "container_red_doors" => Oxide,
            "container_blue" | "container_blue_doors" => Enamel,
            _ => GreenEnamel,
        };
        c.paint(paint, 0.85, |_, _| true);
        let doors = name.ends_with("_doors");
        let pitch = (if doors { 6.92 } else { 16.0 }) / f.ribs as f32;
        let section = |c: &mut Canvas, start| {
            for j in 0..f.ribs {
                let x = start + j as f32 * pitch;
                c.rect([x, 0.8, 0.65 * pitch, 14.4], paint, 1.09);
                c.rect([x, 0.88, 0.22 * pitch, 14.24], paint, 1.26);
                c.rect([x + 0.60 * pitch, 0.88, 0.27 * pitch, 14.24], paint, 0.72);
            }
        };
        if doors {
            section(c, 1.0);
            section(c, 8.08);
            c.rect([7.76, 1.0, 0.48, 14.0], Black, 0.80);
            for x in [5.50, 10.50] {
                c.line((x, 1.45), (x, 14.55), 0.44, Iron, 1.11);
                c.line((x + 0.13, 1.5), (x + 0.13, 14.5), 0.18, Steel, 0.83);
                c.panel([x - 0.51, 7.2, 1.02, 1.52], Iron);
                let end = if x < 8. { x + 1.7 } else { x - 1.7 };
                c.line((x, 8.), (end, 8.22), 0.47, Steel, 1.19);
            }
            rivets(c, &[1.36, 14.63], &[3.2, 12.8]);
        } else {
            section(c, 0.);
            let plate = if side == 32 {
                [2.0, 10.4, 4.10, 1.67]
            } else {
                [1.73, 10.95, 3.2, 1.70]
            };
            c.panel(plate, CastIron);
            for i in 0..3 {
                c.rect(
                    [
                        plate[0] + 0.68 + i as f32 * 0.60,
                        plate[1] + 0.56,
                        0.34,
                        0.55,
                    ],
                    Linen,
                    0.89,
                );
            }
        }
    }
    border(c, if side == 32 { 1.10 } else { 0.86 }, f.frame);
    let trim = if side == 128 { Iron } else { f.wear };
    for x in [0.15, 14.25] {
        for y in [0.13, 14.26] {
            c.panel([x, y, 1.60, 1.59], trim);
            c.disk(x + 0.8, y + 0.79, 0.33, Black, 0.76);
        }
    }
}

fn platform(c: &mut Canvas, side: usize, name: &str, f: Finish) {
    c.paint(Stone, if side == 64 { 1.13 } else { 1.02 }, |_, _| true);
    if matches!(name, "platform_top" | "platform_edge_top") {
        if side == 32 {
            c.rect([0., 7.82, 16., 0.52], Stone, 0.72);
            c.rect([0., 8.32, 16., 0.31], Stone, 1.20);
        } else {
            c.rect([0., 15.67, 16., 0.33], Stone, 0.72);
        }
        if name == "platform_edge_top" {
            c.rect([0., 0., 16., 3.45], Steel, 0.69);
            let yellow = if side == 64 { Brass } else { f.stripe };
            if side == 32 {
                hazard(c, 0.42, 2.48, side, yellow);
            } else {
                c.rect([0., 0.34, 16., 2.58], yellow, 1.02);
                let pitch = if side == 64 { 2.0 } else { 1.6 };
                for i in 0..(16.0 / pitch) as usize {
                    let x = (i as f32 + 0.5) * pitch;
                    for y in [0.98, 2.27] {
                        c.disk(x, y + 0.13, 0.40, Steel, 0.62);
                        c.disk(x, y, 0.31, yellow, 1.24);
                    }
                }
            }
            c.rect([0., 3.28, 16., 0.22], Steel, 0.84);
        }
    } else {
        c.rect([0., 8.05, 16., 0.68], Stone, 1.23);
        c.rect([0., 8.73, 16., 0.41], Stone, 0.80);
        c.rect([0., 15.47, 16., 0.53], Stone, 0.73);
        if name == "platform_edge_front" {
            c.rect([0., 8., 16., 0.55], f.stripe, 0.95);
            c.rect([0., 8.55, 16., 1.04], Steel, 0.79);
            rivets(c, &[2., 6., 10., 14.], &[9.15]);
        }
    }
}

fn seats(c: &mut Canvas, side: usize, name: &str, f: Finish) {
    if name.starts_with("passenger_seat") {
        c.paint(f.frame, 0.83, |_, _| true);
        let top = name.ends_with("_top");
        let (y, h) = if top { (2.12, 11.77) } else { (1.76, 8.44) };
        let face = [1.55, y, 12.9, h];
        c.panel(face, f.textile);
        if side == 128 {
            c.rect([2.02, y + 0.79, 11.90, h - 1.51], f.textile, 1.60);
        }
        let stitch = if side == 64 { Brass } else { Iron };
        if side == 32 {
            for x in [5.12, 10.84] {
                c.rect([x, y + 0.48, 0.44, h - 0.96], f.textile, 0.66);
            }
        } else {
            c.rect([2.50, y + 0.72, 11., 0.22], stitch, 0.81);
            let count = if side == 64 { 3 } else { 4 };
            for i in 1..count {
                let x = 1.64 + i as f32 * 12.72 / count as f32;
                let raised = if side == 128 { 1.82 } else { 1.16 };
                let seam = if side == 128 { 1.00 } else { 0.62 };
                c.rect([x - 0.39, y + 1.14, 0.36, h - 2.28], f.textile, raised);
                c.rect([x, y + 1.10, 0.20, h - 2.20], f.textile, seam);
            }
        }
        c.rect([0., 3.96, 1.6, 0.90], f.wear, 0.98);
        c.rect([14.40, 3.96, 1.60, 0.90], f.wear, 0.98);
        if !top {
            c.rect([1.2, 13.3, 13.6, 2.35], f.frame, 0.87);
            c.rect([1.8, 13.22, 12.4, 0.23], f.wear, 1.00);
            rivets(c, &[2.33, 13.66], &[14.61]);
        }
        return;
    }
    let top = name.ends_with("_top");
    let bench = name.starts_with("bench");
    c.paint(
        Wood,
        if side == 32 {
            0.95
        } else if side == 64 {
            1.14
        } else {
            1.00
        },
        |_, _| true,
    );
    if top && bench {
        for (i, start) in [3.0, 6.45, 9.95].into_iter().enumerate() {
            c.rect([0., start, 16., 3.05], Wood, [1.03, 0.93, 1.10][i]);
            c.rect([0., start + 0.05, 16., 0.23], Wood, 1.19);
            c.rect([0., start + 2.74, 16., 0.25], Wood, 0.72);
            rivets(c, &[1.78, 14.22], &[start + 1.55]);
        }
    } else if top {
        c.panel([3.0, 3.0, 10.0, 10.0], Wood);
        for y in [6.3, 9.65] {
            c.rect([3.45, y, 9.10, 0.28], Wood, 0.70);
            c.rect([3.45, y + 0.32, 9.10, 0.24], Wood, 1.17);
        }
    } else {
        c.rect([0., 7., 16., 0.26], Wood, 1.17);
        c.rect([0., 8.66, 16., 0.34], Wood, 0.66);
        if bench && side == 32 {
            c.rect([0., 9.1, 16., 6.9], f.frame, 0.92);
            c.rect([0., 11.78, 16., 0.35], f.wear, 1.13);
        }
        if !bench {
            c.rect([4.90, 0.50, 6.2, 1.60], Wood, 1.13);
            c.rect([4.90, 3.75, 6.2, 1.46], Wood, 0.97);
            rivets(c, &[4.07, 11.93], &[1.22, 4.62, 8.00]);
        }
    }
}

pub(super) fn draw(name: &str, side: usize) -> Option<Canvas> {
    let paint: fn(&mut Canvas, usize, &str, Finish) = match name {
        "catwalk" | "catwalk_edge" => |c, side, name, f| catwalk(c, name, side, f),
        "railing" | "railing_cap" => railing,
        "caged_lamp" | "caged_lamp_cap" => |c, side, name, f| lamp(c, name, side, f),
        "sheet_corrugated" | "sheet_riveted" | "sheet_checker" => sheet,
        "container_red"
        | "container_blue"
        | "container_green"
        | "container_top"
        | "container_red_doors"
        | "container_blue_doors"
        | "container_green_doors" => container,
        "platform_top" | "platform_side" | "platform_edge_top" | "platform_edge_front" => platform,
        "bench" | "chair" | "passenger_seat" | "bench_top" | "chair_top" | "passenger_seat_top" => {
            seats
        }
        _ => return None,
    };
    let f = finish(side);
    let mut c = Canvas::new(side, f.frame);
    paint(&mut c, side, name, f);
    Some(c)
}
