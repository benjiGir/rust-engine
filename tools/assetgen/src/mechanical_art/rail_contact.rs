//! Fonte noire, surfaces frottées et repères émaillés pour les bouts de voiture.

use super::{Canvas, Mat::*, Pixel};

pub(super) const FACES: &[&str] = &[
    "auto_coupler",
    "auto_coupler_top",
    "auto_coupler_front",
    "auto_coupler_closed",
    "auto_coupler_closed_top",
    "auto_coupler_closed_front",
    "buffer",
    "buffer_top",
    "buffer_front",
];

fn coupler(c: &mut Canvas, name: &str) {
    let closed = name.contains("_closed");
    if name.ends_with("_front") {
        c.rect([0., 0., 16., 16.], CastIron, 0.96);
        c.panel([2.1, 5., 11.8, 6.], Steel);
        c.rect([3.2, 6.35, 9.6, 3.3], Steel, 1.17);
        c.line((3.2, 6.65), (12.7, 7.30), 0.31, Iron, 0.94);
        c.line((4., 9.62), (9.5, 9.85), 0.31, CastIron, 0.85);
        for x in [3.15, 12.85] {
            c.bolt(x, 8.0);
        }
    } else if name.ends_with("_top") {
        c.panel([4., 11.85, 8., 4.15], CastIron);
        c.panel([5.8, 5.85, 4.4, 6.1], Steel);
        c.rect([6.7, 6.3, 0.7, 5.6], Iron, 1.07);
        c.panel([10.1, 12.5, 1.14, 2.45], if closed { Brass } else { Oxide });
        for x in [4.85, 11.15] {
            c.bolt(x, 14.15);
        }
    } else {
        c.panel([3.9, 4.9, 8.2, 6.2], CastIron);
        c.rect([6.8, 5.42, 2.38, 5.1], Steel, 1.14);
        c.line((4.9, 10.2), (7.2, 9.35), 0.41, Iron, 1.04);
        c.line((8.8, 9.35), (11.1, 10.2), 0.41, Iron, 1.04);
        for x in [4.9, 11.1] {
            c.bolt(x, 8.);
        }
    }
}

fn buffer(c: &mut Canvas, name: &str) {
    if name.ends_with("_front") {
        // La face est échantillonnée à l'échelle entière par les deux heurtoirs.
        c.disk(8., 8., 8., CastIron, 0.79);
        c.disk(8., 8., 7.4, Iron, 0.91);
        c.disk(8., 8., 6.6, Steel, 0.88);
        c.disk(8., 8., 4.7, Steel, 1.05);
        for (u, v, length) in [
            (2.8, 5.3, 4.),
            (3.4, 9.8, 4.1),
            (6.2, 7.6, 5.8),
            (9.2, 10.8, 3.2),
        ] {
            c.line((u, v), (u + length, v + 0.31), 0.26, Iron, 1.13);
        }
    } else if name.ends_with("_top") {
        c.panel([1., 12.7, 14., 3.3], CastIron);
        c.rect([1.7, 13.2, 12.6, 1.1], Oxide, 0.87);
        for x in [4., 12.] {
            c.panel([x - 2., 9., 4., 4.], Steel);
            c.bolt(x, 14.33);
        }
    } else {
        c.panel([1., 5., 14., 6.], CastIron);
        c.rect([1.6, 9.26, 12.8, 1.05], Oxide, 0.93);
        for x in [4., 12.] {
            c.disk(x, 7.9, 1.9, Steel, 0.94);
            c.bolt(x, 7.9);
        }
    }
}

pub(super) fn draw(name: &str, side: usize) -> Vec<Pixel> {
    let mut c = Canvas::new(side, CastIron);
    if name.starts_with("buffer") {
        buffer(&mut c, name);
    } else {
        coupler(&mut c, name);
    }
    c.pixels
}
