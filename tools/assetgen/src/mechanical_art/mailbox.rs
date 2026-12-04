//! Fonte émaillée, fente de dépôt et porte de levée d'une boîte à courrier de gare.

use super::{Canvas, Mat::*, Pixel};

pub(super) const FACES: &[&str] = &["mailbox", "mailbox_front", "mailbox_back", "mailbox_top"];

fn shell(c: &mut Canvas) {
    c.panel([2.0, 1.75, 11., 7.30], GreenEnamel);
    c.rect([2.45, 2.25, 10.1, 0.50], Iron, 0.80);
    c.rect([2.5, 8.45, 9.95, 0.41], Brass, 0.76);
    c.rect([6., 9., 4., 5.1], CastIron, 1.10);
    c.rect([6.7, 9.3, 0.56, 4.65], Iron, 0.83);
    c.panel([4., 14.0, 8., 2.0], CastIron);
    c.rect([4.75, 14.7, 6.5, 0.58], Brass, 0.76);
}

fn front(c: &mut Canvas) {
    c.panel([3., 3., 9., 5.0], GreenEnamel);
    // Le volet épais abrite la fente. Celle-ci coupe le reflet du laiton.
    c.panel([3.68, 3.40, 7.66, 1.88], Brass);
    c.rect([4.12, 4.22, 6.78, 0.70], Black, 0.71);
    c.rect([4.16, 4.92, 6.72, 0.28], Brass, 0.87);
    for x in [3.99, 11.02] {
        c.disk(x, 3.92, 0.28, Iron, 1.14);
    }
    // Plaque frappée d'une enveloppe, dans le panneau de levée.
    c.panel([5.31, 5.68, 4.43, 2.00], Brass);
    c.rect([5.91, 6.06, 3.23, 1.26], CastIron, 0.92);
    c.line((6.01, 6.13), (7.52, 6.89), 0.30, Linen, 1.02);
    c.line((7.52, 6.89), (9.04, 6.13), 0.30, Linen, 1.02);
    c.disk(10.65, 6.87, 0.40, Brass, 1.09);
    c.disk(10.67, 6.93, 0.16, Black, 1.0);
}

fn back(c: &mut Canvas) {
    c.panel([3.17, 3.12, 8.65, 5.52], GreenEnamel);
    for y in [4.1, 7.55] {
        c.panel([3.45, y - 0.44, 1.09, 0.90], Brass);
        c.bolt(4.05, y);
    }
    c.panel([9.75, 5.05, 1.3, 1.72], Brass);
    c.disk(10.4, 5.87, 0.21, Black, 0.9);
}

fn roof(c: &mut Canvas) {
    c.panel([2., 3., 11., 10.], GreenEnamel);
    for z in [3.85, 11.49] {
        c.rect([2.8, z, 9.35, 0.53], Brass, 0.83);
    }
    c.rect([6.93, 4.2, 0.68, 7.65], GreenEnamel, 1.31);
    c.rect([7.61, 4.2, 0.3, 7.65], CastIron, 0.71);
    for (x, z) in [(3.1, 4.2), (11.9, 4.2), (3.1, 11.8), (11.9, 11.8)] {
        c.bolt(x, z);
    }
}

pub(super) fn draw(name: &str, side: usize) -> Vec<Pixel> {
    let mut c = Canvas::new(side, GreenEnamel);
    if name == "mailbox_top" {
        roof(&mut c);
    } else {
        shell(&mut c);
        match name {
            "mailbox_front" => front(&mut c),
            "mailbox_back" => back(&mut c),
            _ => {
                for (u, y) in [(4.35, 3.55), (10.92, 3.55), (4.35, 7.64), (10.92, 7.64)] {
                    c.bolt(u, y);
                }
                c.line((4.8, 7.78), (10.4, 7.99), 0.22, Iron, 0.93);
            }
        }
        // La vignette fixe conserve la couleur du fanion replié à côté de la caisse.
        c.rect([12.95, 3.0, 1.17, 3.0], Oxide, 1.28);
    }
    c.pixels
}
