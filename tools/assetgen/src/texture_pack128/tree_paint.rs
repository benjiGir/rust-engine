use super::{Pixel, SIDE, material::rgba};

pub(super) fn luma([r, g, b, _]: Pixel) -> f32 {
    0.24 * f32::from(r) + 0.64 * f32::from(g) + 0.12 * f32::from(b)
}

pub(super) type Point = [f32; 2];

pub(super) fn offset([x, y]: Point, angle: f32, distance: f32) -> Point {
    let (dy, dx) = angle.sin_cos();
    [x + dx * distance, y + dy * distance]
}

pub(super) struct Foliage<'a> {
    pub(super) pixels: Vec<Pixel>,
    pub(super) grain: &'a [Pixel],
    pub(super) wrap: bool,
}

#[derive(Clone, Copy)]
pub(super) enum LeafShape {
    Birch,
    Lobed,
    Maple,
    Oval,
    Lance,
    Needle,
}

impl Foliage<'_> {
    fn index(&self, x: i32, y: i32) -> Option<usize> {
        let size = SIDE as i32;
        (self.wrap || ((0..size).contains(&x) && (0..size).contains(&y)))
            .then(|| x.rem_euclid(size) as usize + y.rem_euclid(size) as usize * SIDE)
    }

    pub(super) fn stem(&mut self, a: Point, b: Point, width: f32, color: [f32; 3]) {
        let dx = b[0] - a[0];
        let dy = b[1] - a[1];
        let length = dx.hypot(dy);
        for y in (a[1].min(b[1]) - width) as i32..=(a[1].max(b[1]) + width) as i32 {
            for x in (a[0].min(b[0]) - width) as i32..=(a[0].max(b[0]) + width) as i32 {
                let (u, v) = (x as f32 + 0.5 - a[0], y as f32 + 0.5 - a[1]);
                let along = (u * dx + v * dy) / length;
                let across = (u * dy - v * dx) / length;
                let radius = width * (1. - 0.6 * along / length);
                if (0. ..length).contains(&along)
                    && across.abs() <= radius
                    && let Some(i) = self.index(x, y)
                {
                    let light = 0.93 + 0.18 * across / radius;
                    self.pixels[i] = rgba(color.map(|c| c * light), 255);
                }
            }
        }
    }

    /// Une feuille triangulaire-ovale, avec un bord denté et des nervures en biais.
    pub(super) fn leaf(
        &mut self,
        root: Point,
        angle: f32,
        [length, width]: Point,
        color: [f32; 3],
    ) {
        self.blade(root, angle, [length, width], color, LeafShape::Birch);
    }

    pub(super) fn blade(
        &mut self,
        root: Point,
        angle: f32,
        [length, width]: Point,
        color: [f32; 3],
        shape: LeafShape,
    ) {
        let (dy, dx) = angle.sin_cos();
        let tip = offset(root, angle, length);
        for y in (root[1].min(tip[1]) - width) as i32..=(root[1].max(tip[1]) + width) as i32 {
            for x in (root[0].min(tip[0]) - width) as i32..=(root[0].max(tip[0]) + width) as i32 {
                let (u, v) = (x as f32 + 0.5 - root[0], y as f32 + 0.5 - root[1]);
                let along = (u * dx + v * dy) / length;
                if !(0. ..1.).contains(&along) {
                    continue;
                }
                let across = v * dx - u * dy;
                let lens = (4. * along * (1. - along)).sqrt();
                let edge = match shape {
                    LeafShape::Birch => {
                        let rib = (along * 9.).fract();
                        width * (along / 0.33).min((1. - along) / 0.67).sqrt() * (0.81 + 0.19 * rib)
                    }
                    LeafShape::Lobed => width * lens * (0.77 + 0.23 * (along * 25.).cos()),
                    LeafShape::Maple => {
                        let wing = [0., 0.29, 0.77, 0.44, 1., 0.33, 0.63, 0.31, 0.12, 0.15, 0.];
                        let segment = along * 10.;
                        let n = (segment as usize).min(9);
                        width * (wing[n] + (wing[n + 1] - wing[n]) * (segment - n as f32))
                    }
                    LeafShape::Oval => width * lens,
                    LeafShape::Lance => width * lens * (1.10 - 0.55 * along),
                    LeafShape::Needle => width * (1. - along).sqrt(),
                };
                if across.abs() > edge {
                    continue;
                }
                let Some(i) = self.index(x, y) else {
                    continue;
                };
                let vein = match across.abs() {
                    distance if distance < 0.38 => 16.,
                    distance if (along * 5. - distance / width * 0.46).fract() < 0.12 => 6.,
                    _ => 0.,
                };
                let grain = (luma(self.grain[i]) - 115.).clamp(-44., 44.) * 0.24;
                let light = grain + vein + (1. - along) * 11. - across / width * 11.;
                self.pixels[i] = rgba(color.map(|c| c + light), 255);
            }
        }
    }
}
