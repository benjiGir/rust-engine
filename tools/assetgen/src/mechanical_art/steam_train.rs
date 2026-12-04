//! Les faces de la grande chaudière et la silhouette du cric de voie.

use super::{Canvas, Mat::*, Pixel};

pub(super) const FACES: &[&str] = &[
    "firebox",
    "firebox_top",
    "firebox_front",
    "boiler_drum",
    "boiler_drum_top",
    "boiler_drum_front",
    "safety_valve",
    "safety_valve_top",
    "safety_valve_front",
    "water_column",
    "water_column_top",
    "water_column_front",
];

fn firebox(c: &mut Canvas, name: &str) {
    if name.ends_with("_front") {
        c.panel([0.6, 0.7, 14.8, 14.6], CastIron);
        c.panel([3.2, 4.8, 9.6, 6.7], Oxide);
        c.panel([4., 5.45, 8.0, 5.5], CastIron);
        c.rect([4.75, 6.15, 6.50, 0.34], Iron, 0.86);
        c.rect([4.55, 9.9, 6.85, 0.57], Steel, 1.08);
        for x in [2.4, 13.6] {
            for y in [2.8, 5.4, 10.3, 13.55] {
                c.bolt(x, y);
            }
        }
        c.rect([4., 13.05, 8., 1.2], Oxide, 0.78);
    } else {
        c.panel([0.55, 0.55, 14.9, 14.9], CastIron);
        for y in [3.05, 12.0] {
            c.rect([1.3, y, 13.4, 0.63], Steel, 1.08);
            for x in [2.8, 6.1, 10.0, 13.2] {
                c.bolt(x, y + 0.93);
            }
        }
        c.panel([5.0, 7.0, 6.0, 1.9], Oxide);
    }
}

fn drum(c: &mut Canvas, name: &str) {
    if name.ends_with("_front") {
        c.disk(8., 8., 7.9, CastIron, 0.92);
        c.disk(8., 8., 7.0, Steel, 1.10);
        c.disk(8., 8., 6.38, Enamel, 0.87);
        c.disk(8., 8., 3.0, CastIron, 1.09);
        c.disk(8., 8., 1.95, Brass, 0.88);
        c.disk(8., 8., 1.2, Steel, 1.02);
        for i in 0..8 {
            let (s, k) = (i as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
            c.bolt(8. + s * 6.92, 8. + k * 6.92);
        }
    } else {
        c.rect([0., 0., 16., 16.], Enamel, 0.84);
        for x in [1.32, 13.82] {
            c.rect([x, 0., 0.92, 16.], CastIron, 0.9);
            c.rect([x + 0.14, 0., 0.29, 16.], Brass, 1.08);
            for y in [2.1, 6.0, 10.0, 13.9] {
                c.bolt(x + 0.51, y);
            }
        }
        c.line((3.2, 7.1), (12.8, 7.1), 0.38, Steel, 0.94);
        if name.ends_with("_top") {
            c.panel([6.5, 6.2, 3.0, 3.6], Steel);
            c.bolt(8., 8.);
        }
    }
}

fn valve(c: &mut Canvas) {
    c.panel([0.75, 0.75, 14.5, 14.5], CastIron);
    c.disk(8., 8., 5.73, Steel, 0.9);
    c.disk(8., 8., 4.70, Brass, 0.99);
    c.disk(8., 8., 3.57, Brass, 1.15);
    c.disk(8., 8., 2.62, CastIron, 0.91);
    for (x, y) in [(3.1, 3.2), (12.9, 3.2), (3.1, 12.8), (12.9, 12.8)] {
        c.bolt(x, y);
    }
}

fn column(c: &mut Canvas, name: &str) {
    c.panel([0.7, 0.7, 14.6, 14.6], Enamel);
    c.panel([2.35, 2.4, 11.3, 11.2], CastIron);
    for (x, y) in [(3.2, 3.25), (12.8, 3.25), (3.2, 12.6), (12.8, 12.6)] {
        c.bolt(x, y);
    }
    c.rect([4.2, 12.7, 7.6, 0.71], Brass, 0.91);
    if name.ends_with("_front") {
        c.panel([5.3, 6.25, 5.4, 3.5], Enamel);
    }
}

pub(super) fn draw(name: &str, side: usize) -> Vec<Pixel> {
    let mut c = Canvas::new(side, CastIron);
    if name.starts_with("firebox") {
        firebox(&mut c, name);
    } else if name.starts_with("boiler_drum") {
        drum(&mut c, name);
    } else if name.starts_with("safety_valve") {
        valve(&mut c);
    } else {
        column(&mut c, name);
    }
    c.pixels
}

pub(super) fn jack(side: usize) -> Vec<Pixel> {
    let mut c = Canvas::transparent(side);
    c.polygon(
        &[
            (1.6, 12.1),
            (9.8, 11.5),
            (13.8, 13.0),
            (6.1, 15.2),
            (1.6, 13.9),
        ],
        CastIron,
        1.03,
    );
    c.line((2.2, 12.5), (6.1, 14.2), 0.81, Steel, 1.17);
    c.line((6.1, 14.2), (13.4, 13.0), 0.63, Iron, 0.89);
    c.polygon(
        &[
            (4.4, 6.3),
            (9.5, 5.5),
            (10.9, 7.2),
            (10.9, 12.4),
            (6.0, 13.6),
            (4.4, 12.0),
        ],
        Oxide,
        1.02,
    );
    c.rect([5.4, 7.3, 1.28, 5.2], Oxide, 1.41);
    c.rect([7.03, 4.0, 2.6, 3.88], Iron, 0.94);
    c.rect([7.44, 4.35, 0.92, 2.78], Iron, 1.30);
    c.polygon(
        &[
            (4.95, 3.2),
            (9.6, 2.22),
            (11.64, 3.12),
            (11.6, 4.5),
            (6.15, 5.38),
            (4.95, 4.6),
        ],
        Steel,
        1.03,
    );
    c.line((5.56, 3.68), (9.50, 2.80), 0.64, Iron, 1.26);
    c.line((10.1, 10.3), (13.1, 5.30), 1.18, Steel, 1.19);
    c.line((12.77, 5.8), (14.05, 3.3), 1.78, CastIron, 1.26);
    c.bolt(9.92, 10.2);
    c.pixels
}
