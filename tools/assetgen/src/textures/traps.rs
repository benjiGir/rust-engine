//! Les pièges : le tonnelet de poudre (des douves cerclées de fer, une rune de cinabre, une
//! mèche) et la serrure cuivrée de cinabre du coffre à déclencheur.

use std::path::{Path, PathBuf};

use super::{INK, Image, SIZE, scale, workstations::rect};

const OAK: [f32; 3] = [0.47, 0.29, 0.14];
const HOOP: [f32; 3] = [0.25, 0.27, 0.3];
const CINNABAR: [f32; 3] = [0.76, 0.15, 0.09];
const CORD: [f32; 3] = [0.82, 0.7, 0.46];
const EMBER: [f32; 3] = [1.0, 0.56, 0.1];

/// La rune peinte sur le flanc : une flamme dans un losange.
const RUNE: [(usize, usize); 12] = [
    (7, 6),
    (8, 6),
    (6, 7),
    (9, 7),
    (5, 8),
    (7, 8),
    (8, 8),
    (10, 8),
    (6, 9),
    (9, 9),
    (7, 10),
    (8, 10),
];

#[derive(Clone, Copy, PartialEq)]
enum Fuse {
    Idle,
    Lit,
    Flash,
}

/// Le flanc : le haut (deux rangées) est la mèche, le reste les douves et deux cercles.
fn side(fuse: Fuse) -> Image {
    let (wood, seam, rune) = match fuse {
        Fuse::Idle => (OAK, scale(OAK, 0.6), CINNABAR),
        Fuse::Lit => (scale(OAK, 0.85), EMBER, [1.0, 0.82, 0.25]),
        Fuse::Flash => ([0.93, 0.55, 0.24], [1.0, 0.85, 0.4], [1.0, 0.97, 0.82]),
    };
    let mut image = Image::filled(wood).noise(wood, 0.08, 1201);
    for x in [1, 4, 7, 10, 13] {
        rect(&mut image, [x, 0, x + 1, SIZE], seam);
    }
    for y in [3, 12] {
        rect(&mut image, [0, y, SIZE, y + 2], HOOP);
        rect(&mut image, [0, y, SIZE, y + 1], scale(HOOP, 1.35));
        for x in [3, 8, 12] {
            image.set(x, y + 1, scale(HOOP, 1.7));
        }
    }
    rect(&mut image, [5, 6, 11, 11], scale(wood, 0.82));
    for (x, y) in RUNE {
        image.set(x, y, rune);
    }
    let tip = if fuse == Fuse::Idle { CORD } else { EMBER };
    rect(&mut image, [7, 0, 9, 1], tip);
    rect(&mut image, [7, 1, 9, 2], CORD);
    image
}

/// Le couvercle : un cercle de fer, des planches, et la mèche au milieu.
fn lid(fused: bool) -> Image {
    let wood = scale(OAK, if fused { 1.08 } else { 0.78 });
    let mut image = Image::filled(wood).noise(wood, 0.08, 1217);
    for x in [5, 10] {
        rect(&mut image, [x, 0, x + 1, SIZE], scale(wood, 0.65));
    }
    for (x0, y0, x1, y1) in [
        (1, 1, 15, 2),
        (1, 14, 15, 15),
        (1, 1, 2, 15),
        (14, 1, 15, 15),
    ] {
        rect(&mut image, [x0, y0, x1, y1], HOOP);
    }
    if fused {
        rect(&mut image, [6, 6, 10, 10], INK);
        rect(&mut image, [7, 7, 9, 9], CORD);
        image.set(8, 7, scale(CORD, 0.6));
    }
    image
}

/// La face avant du coffre à déclencheur : celle du coffre, la serrure en cinabre.
fn trigger_front() -> Image {
    let mut image = super::workstations::draw("chest_side");
    rect(&mut image, [6, 4, 10, 8], scale(CINNABAR, 0.55));
    rect(&mut image, [7, 5, 9, 7], CINNABAR);
    image.set(7, 5, [1.0, 0.55, 0.38]);
    for x in [3, 12] {
        image.set(x, 8, CINNABAR);
    }
    image
}

pub(super) fn generate(textures: &Path) -> Vec<(PathBuf, Image)> {
    [
        ("powder_keg_side", side(Fuse::Idle)),
        ("powder_keg_lit", side(Fuse::Lit)),
        ("powder_keg_flash", side(Fuse::Flash)),
        ("powder_keg_top", lid(true)),
        ("powder_keg_bottom", lid(false)),
        ("trigger_chest_front", trigger_front()),
    ]
    .into_iter()
    .map(|(name, image)| (textures.join(format!("{name}.png")), image))
    .collect()
}
