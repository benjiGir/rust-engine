//! Les faces d'origine des commandes de cabine, à la définition de chaque pack.
use super::{Canvas, Mat::*, Pixel};

pub(super) const FACES: &[&str] = &[
    "handbrake",
    "handbrake_top",
    "handbrake_on",
    "handbrake_on_top",
    "train_dial",
    "train_dial_top",
    "train_dial_front",
    "train_controls",
    "train_controls_top",
    "train_controls_front",
];

fn brake(c: &mut Canvas, name: &str) {
    let engaged = name.starts_with("handbrake_on");
    let indicator = if engaged { Oxide } else { Steel };
    if name.ends_with("_top") {
        c.panel([3., 3., 10., 11.], CastIron);
        c.rect([4., 4., 8., 0.85], Steel, 1.16);
        for x in [4.1, 11.9] {
            c.bolt(x, 4.3);
            c.bolt(x, 12.7);
        }
        c.rect([6.7, 4.6, 2.6, 7.8], Black, 0.87);
        c.panel([6.15, 12.2, 3.7, 1.37], indicator);
    } else {
        c.panel([3., 14., 10., 2.], CastIron);
        c.panel([4., 10., 8., 4.], CastIron);
        c.line((4., 13.2), (7.5, 10.1), 0.55, Steel, 1.15);
        c.line((8.5, 10.1), (12., 13.2), 0.55, Steel, 1.15);
        for x in [5.4, 10.6] {
            c.bolt(x, 12.2);
        }
        c.rect([5.8, 14.4, 4.4, 1.14], Brass, 0.86);
        c.rect([6.2, 14.55, 3.6, 0.8], indicator, 1.20);
    }
}

fn dial_face(c: &mut Canvas) {
    let (x, y) = (8., 5.4);
    c.disk(x, y, 4.9, Black, 0.91);
    c.disk(x, y, 4.65, Brass, 1.13);
    c.disk(x, y, 4.27, CastIron, 0.76);
    c.disk(x, y, 3.98, Linen, 1.02);
    // Même arc de 270° que l'aiguille. Vue de face, le zéro est à gauche.
    for tick in 0..21 {
        let angle = (-45.0_f32 + tick as f32 * 13.5).to_radians();
        let (s, a) = angle.sin_cos();
        let mark = |r| (x + a * r, y - s * r);
        let major = tick % 5 == 0;
        c.line(
            mark(3.66),
            mark(if major { 2.78 } else { 3.29 }),
            if major { 0.52 } else { 0.22 },
            if tick >= 18 { Oxide } else { CastIron },
            0.83,
        );
    }
    c.disk(x, y, 0.58, Brass, 0.94);
    c.rect([6.81, 7.54, 2.38, 0.74], Brass, 0.82);
    c.rect([7.21, 7.8, 1.58, 0.21], CastIron, 1.12);
}

fn dial(c: &mut Canvas, name: &str) {
    match name {
        "train_dial_front" => dial_face(c),
        "train_dial_top" => {
            c.panel([4., 4., 8., 8.], CastIron);
            for (x, y) in [(5.2, 5.3), (10.8, 5.3), (5.2, 10.7), (10.8, 10.7)] {
                c.bolt(x, y);
            }
            c.panel([6., 6.95, 4., 3.1], Brass);
        }
        _ => {
            c.panel([3.5, 0.7, 9., 9.4], Enamel);
            c.rect([4., 5.1, 8., 1.2], Brass, 0.87);
            c.panel([6., 9., 4., 5.6], Steel);
            c.rect([6.6, 9.8, 0.62, 3.65], Brass, 0.92);
            c.panel([4., 14., 8., 2.], CastIron);
        }
    }
}

fn controls(c: &mut Canvas, name: &str) {
    if name.ends_with("_top") {
        c.panel([1., 4., 14., 10.], Enamel);
        c.panel([5.35, 4., 2.5, 4.52], CastIron);
        c.rect([6.23, 4.5, 0.7, 3.6], Black, 0.86);
        c.panel([9.5, 5.1, 3.7, 2.6], Brass);
        for (x, y) in [(2.4, 5.), (13.7, 5.), (2.4, 12.9), (13.7, 12.9)] {
            c.bolt(x, y);
        }
        c.rect([2.5, 9.1, 11., 0.8], Brass, 0.93);
        for x in [5., 8., 11.] {
            c.disk(x, 11.8, 0.91, Black, 0.86);
            c.disk(x, 11.8, 0.55, Iron, 0.95);
        }
    } else {
        c.panel([1.3, 5., 13.4, 2.05], CastIron);
        c.rect([1.6, 5.1, 12.8, 0.6], Brass, 0.95);
        c.panel([5., 7.1, 6., 6.9], Enamel);
        c.rect([6., 8.4, 4., 1.02], Brass, 0.94);
        c.bolt(6.1, 12.5);
        c.bolt(9.9, 12.5);
        if name == "train_controls_front" {
            c.panel([2., 2., 12., 3.1], Enamel);
            for (x, needle) in [(4.3, -0.5), (8., 0.4), (11.7, 0.2)] {
                c.disk(x, 3.32, 1.24, Brass, 1.12);
                c.disk(x, 3.32, 0.92, Linen, 1.0);
                c.line((x, 3.57), (x + needle, 2.75), 0.30, CastIron, 0.85);
            }
        } else {
            c.panel([2., 2., 12., 3.1], CastIron);
            c.rect([5., 3.22, 6., 0.70], Brass, 0.93);
        }
    }
}

pub(super) fn draw(name: &str, side: usize) -> Vec<Pixel> {
    let mut c = Canvas::new(side, CastIron);
    if name.starts_with("handbrake") {
        brake(&mut c, name);
    } else if name.starts_with("train_dial") {
        dial(&mut c, name);
    } else {
        controls(&mut c, name);
    }
    c.pixels
}
