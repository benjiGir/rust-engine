//! Les motifs du ciseau. Chaque motif est décrit sur une grille de **16 unités** et dessiné à la
//! résolution demandée (16, 32, 64 ou 128) : le même dessin dans tous les packs, avec des joints et
//! des biseaux plus fins quand la résolution monte.
//!
//! La matière vient de la texture de base du pack (le grain de la pierre) ou de sa couleur
//! dominante (le bois, le métal et le verre, dont le dessin de base gênerait le motif).

pub(super) type Pixel = [u8; 4];

/// Un motif.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Pattern {
    // Les pierres.
    Smooth,
    Flagstones,
    Briquettes,
    Paving,
    Fluted,
    Medallion,
    // Les bois.
    Strips,
    Basket,
    Herringbone,
    WoodCoffer,
    // Les métaux.
    Riveted,
    Grooves,
    MetalCoffer,
    Tread,
    // Le verre.
    Lattice,
    SmallPanes,
    Framed,
}

// Les clartés relatives d'un relief.
const JOINT: f32 = 0.62;
const LIGHT: f32 = 1.16;
const SHADE: f32 = 0.83;

fn hash(x: i32, y: i32, seed: u64) -> f32 {
    let mut n = seed
        ^ (x as u32 as u64).wrapping_mul(0x9e37_79b9)
        ^ (y as u32 as u64).wrapping_mul(0x85eb_ca6b);
    n = (n ^ (n >> 16)).wrapping_mul(0x7feb_352d);
    n = (n ^ (n >> 15)).wrapping_mul(0x846c_a68b);
    ((n ^ (n >> 16)) % 1024) as f32 / 1023.0
}

/// Un bruit lisse et périodique : `cells` cases par côté, `x` et `y` entre 0 et 1.
fn noise(x: f32, y: f32, cells: (i32, i32), seed: u64) -> f32 {
    let (x, y) = (x * cells.0 as f32, y * cells.1 as f32);
    let (ix, iy) = (x.floor() as i32, y.floor() as i32);
    let ease = |v: f32| v * v * (3.0 - 2.0 * v);
    let (u, v) = (ease(x - x.floor()), ease(y - y.floor()));
    let at = |dx: i32, dy: i32| {
        hash(
            (ix + dx).rem_euclid(cells.0),
            (iy + dy).rem_euclid(cells.1),
            seed,
        )
    };
    let top = at(0, 0) * (1.0 - u) + at(1, 0) * u;
    let bottom = at(0, 1) * (1.0 - u) + at(1, 1) * u;
    top * (1.0 - v) + bottom * v
}

/// La toile : sa résolution, l'épaisseur d'un trait et la matière.
struct Surface<'a> {
    side: usize,
    /// L'épaisseur d'un joint, en pixels.
    line: i32,
    base: &'a [Pixel],
    /// La couleur moyenne de la matière.
    mean: [f32; 3],
    seed: u64,
}

/// Une position dans un rectangle, en pixels : à `left` du bord gauche, etc.
#[derive(Clone, Copy)]
struct Inside {
    left: i32,
    top: i32,
    right: i32,
    bottom: i32,
}

impl Inside {
    /// La distance au bord le plus proche.
    fn depth(self) -> i32 {
        self.left.min(self.top).min(self.right).min(self.bottom)
    }

    /// Le bord le plus proche est-il en haut ou à gauche (côté éclairé) ?
    fn lit_side(self) -> bool {
        self.left.min(self.top) <= self.right.min(self.bottom)
    }
}

impl Surface<'_> {
    /// Une longueur en unités, en pixels.
    fn px(&self, units: i32) -> i32 {
        units * self.side as i32 / 16
    }

    /// La position du pixel dans le rectangle (en unités) qui peut déborder d'un bord de la case et
    /// revenir par l'autre ; `None` s'il est dehors.
    fn inside(&self, x: i32, y: i32, rect: (i32, i32, i32, i32)) -> Option<Inside> {
        let side = self.side as i32;
        let (w, h) = (self.px(rect.2), self.px(rect.3));
        let left = (x - self.px(rect.0)).rem_euclid(side);
        let top = (y - self.px(rect.1)).rem_euclid(side);
        (left < w && top < h).then(|| Inside {
            left,
            top,
            right: w - 1 - left,
            bottom: h - 1 - top,
        })
    }

    /// La couleur de la matière au pixel, décalée de (`dx`, `dy`) unités.
    fn grain(&self, x: i32, y: i32, dx: i32, dy: i32) -> [f32; 3] {
        let side = self.side as i32;
        let x = (x + self.px(dx)).rem_euclid(side) as usize;
        let y = (y + self.px(dy)).rem_euclid(side) as usize;
        let p = self.base[y * self.side + x];
        [p[0] as f32, p[1] as f32, p[2] as f32]
    }

    /// La même, rapprochée de la moyenne : une surface dressée.
    fn dressed(&self, x: i32, y: i32, keep: f32) -> [f32; 3] {
        let g = self.grain(x, y, 0, 0);
        std::array::from_fn(|i| self.mean[i] + (g[i] - self.mean[i]) * keep)
    }

    /// Une dalle en relief : un joint en haut et à gauche (un seul trait entre deux voisines), un
    /// biseau clair puis une ombre en bas et à droite.
    fn tile(&self, at: Inside) -> f32 {
        let line = self.line;
        if at.left < line || at.top < line {
            JOINT
        } else if at.left < 2 * line || at.top < 2 * line {
            LIGHT
        } else if at.right < line || at.bottom < line {
            SHADE
        } else {
            1.0
        }
    }

    /// La première dalle de la liste qui contient le pixel : (son rang, la position).
    fn find(&self, x: i32, y: i32, rects: &[(i32, i32, i32, i32)]) -> Option<(usize, Inside)> {
        rects
            .iter()
            .enumerate()
            .find_map(|(i, &r)| self.inside(x, y, r).map(|at| (i, at)))
    }

    fn pierced(&self, x: i32, y: i32, rects: &[(i32, i32, i32, i32)], spread: f32) -> [f32; 3] {
        let Some((index, at)) = self.find(x, y, rects) else {
            return scale(self.mean, JOINT);
        };
        let i = index as i32;
        let tone = 1.0 + (hash(i, 7, self.seed) - 0.5) * spread;
        // Chaque dalle prend sa matière ailleurs dans la texture : pas de motif répété.
        let g = self.grain(x, y, 5 * i + 3, 3 * i + 1);
        scale(g, tone * self.tile(at))
    }

    // ----- Les pierres -----

    fn smooth(&self, x: i32, y: i32) -> [f32; 3] {
        let at = self.inside(x, y, (0, 0, 16, 16)).expect("toute la case");
        scale(self.dressed(x, y, 0.35), self.tile(at))
    }

    fn briquettes(&self, x: i32, y: i32) -> [f32; 3] {
        let rects: Vec<_> = (0..4)
            .flat_map(|row| {
                let shift = (row % 2) * 4;
                [(shift, row * 4, 8, 4), (shift + 8, row * 4, 8, 4)]
            })
            .collect();
        self.pierced(x, y, &rects, 0.16)
    }

    fn paving(&self, x: i32, y: i32) -> [f32; 3] {
        // Un moulinet de cinq pavés, décalé pour que ses joints ne suivent pas les bords du bloc.
        const STONES: [(i32, i32, i32, i32); 5] = [
            (3, 2, 10, 6),
            (13, 2, 6, 10),
            (3, 8, 6, 10),
            (9, 12, 10, 6),
            (9, 8, 4, 4),
        ];
        let Some((index, at)) = self.find(x, y, &STONES) else {
            return scale(self.mean, JOINT);
        };
        let line = self.line;
        // Les coins arrondis : le joint mange l'angle de chaque pavé.
        if at.left.min(at.right) + at.top.min(at.bottom) < 2 * line - 1 {
            return scale(self.grain(x, y, 0, 0), JOINT);
        }
        let i = index as i32;
        let tone = 1.0 + (hash(i, 11, self.seed) - 0.5) * 0.24;
        scale(self.grain(x, y, 7 * i, 5 * i), tone * self.tile(at))
    }

    fn fluted(&self, x: i32, y: i32) -> [f32; 3] {
        // Un bandeau en haut et en bas, quatre cannelures entre les deux.
        for band in [(0, 0, 16, 3), (0, 13, 16, 3)] {
            if let Some(at) = self.inside(x, y, band) {
                let line = self.line;
                let light = if at.top < line {
                    LIGHT
                } else if at.bottom < line {
                    JOINT
                } else {
                    1.02
                };
                return scale(self.dressed(x, y, 0.55), light);
            }
        }
        let width = self.px(4);
        let t = ((x % width) as f32 + 0.5) / width as f32;
        // Un creux entre deux fûts, éclairé par la gauche.
        let round = (t * std::f32::consts::PI).sin();
        let light = 0.66 + 0.44 * round + 0.14 * (0.5 - t);
        let top = self.inside(x, y, (0, 3, 16, 10)).map_or(0, |at| at.top);
        let shadow = if top < self.line { 0.8 } else { 1.0 };
        scale(self.dressed(x, y, 0.6), light * shadow)
    }

    fn medallion(&self, x: i32, y: i32) -> [f32; 3] {
        let unit = 16.0 / self.side as f32;
        let (u, v) = ((x as f32 + 0.5) * unit, (y as f32 + 0.5) * unit);
        let edge = self.line as f32 * unit;
        let (du, dv) = (u - 8.0, v - 8.0);
        let diamond = du.abs() + dv.abs();
        let grain = self.dressed(x, y, 0.45);
        if du.abs().max(dv.abs()) < 1.0 {
            return scale(grain, if du + dv < 0.0 { JOINT } else { SHADE });
        }
        if diamond < 4.5 {
            let light = if diamond > 4.5 - edge {
                if du + dv < 0.0 { 1.22 } else { 0.74 }
            } else {
                1.07
            };
            return scale(grain, light);
        }
        if diamond < 4.5 + edge {
            return scale(grain, JOINT);
        }
        // Le fond en creux, dans son cadre.
        if let Some(at) = self.inside(x, y, (2, 2, 12, 12)) {
            let line = self.line;
            let light = if at.depth() < line {
                if at.lit_side() { JOINT } else { LIGHT }
            } else {
                0.9
            };
            return scale(grain, light);
        }
        let at = self.inside(x, y, (0, 0, 16, 16)).expect("toute la case");
        scale(grain, self.tile(at))
    }

    // ----- Les bois -----

    /// Une planche : son fil suit la longueur (`along`), chaque planche (`board`) a sa teinte.
    fn plank(&self, along: i32, across: i32, board: i32) -> [f32; 3] {
        let side = self.side as f32;
        let seed = self.seed ^ (board as u64).wrapping_mul(0x9e37_79b9_7f4a_7c15);
        let (a, c) = (along as f32 / side, across as f32 / side);
        let grain = noise(a, c, (3, 16), seed) - 0.5;
        let streak = noise(a, c, (2, 8), seed ^ 91) - 0.5;
        let tone = 1.0 + (hash(board, 3, self.seed) - 0.5) * 0.26;
        scale(self.mean, tone * (1.0 + 0.22 * grain + 0.14 * streak))
    }

    /// Le relief d'une planche posée contre d'autres : plus doux que celui d'une pierre.
    fn edge(&self, at: Inside) -> f32 {
        let line = self.line;
        if at.left < line || at.top < line {
            0.66
        } else if at.right < line || at.bottom < line {
            0.9
        } else if at.top < 2 * line {
            1.09
        } else {
            1.0
        }
    }

    fn strips(&self, x: i32, y: i32) -> [f32; 3] {
        const JOINTS: [i32; 4] = [3, 11, 6, 14];
        let column = x / self.px(4);
        let start = JOINTS[column as usize % 4];
        let at = self
            .inside(x, y, (column * 4, start, 4, 16))
            .expect("sa colonne");
        let mut colour = scale(self.plank(y, x, column), self.edge(at));
        // Un clou à chaque bout.
        let nail = self.line.max(1);
        let middle = self.px(2);
        if (at.left - middle).abs() < nail && (at.top - 2 * self.line).abs() < nail {
            colour = scale(self.mean, 0.45);
        }
        colour
    }

    fn basket(&self, x: i32, y: i32) -> [f32; 3] {
        let (cx, cy) = (x / self.px(8), y / self.px(8));
        let flat = (cx + cy) % 2 == 0;
        for half in 0..2 {
            let rect = if flat {
                (cx * 8, cy * 8 + half * 4, 8, 4)
            } else {
                (cx * 8 + half * 4, cy * 8, 4, 8)
            };
            if let Some(at) = self.inside(x, y, rect) {
                let board = cy * 4 + cx * 2 + half;
                let wood = if flat {
                    self.plank(x, y, board)
                } else {
                    self.plank(y, x, board)
                };
                return scale(wood, self.edge(at));
            }
        }
        self.mean
    }

    fn herringbone(&self, x: i32, y: i32) -> [f32; 3] {
        // Des planches de 8 × 4 en escalier : la case (i, j) de 4 unités appartient à une planche
        // couchée si (i - j) mod 4 vaut 0 ou 1, debout sinon.
        let cell = self.px(4);
        let (i, j) = (x / cell, y / cell);
        let k = (i - j).rem_euclid(4);
        let (rect, flat) = match k {
            0 => ((i * 4, j * 4, 8, 4), true),
            1 => (((i - 1) * 4, j * 4, 8, 4), true),
            3 => ((i * 4, j * 4, 4, 8), false),
            _ => ((i * 4, (j - 1) * 4, 4, 8), false),
        };
        let at = self.inside(x, y, rect).expect("sa planche");
        let board =
            (rect.0.rem_euclid(16) / 4) + 4 * (rect.1.rem_euclid(16) / 4) + i32::from(flat) * 16;
        let wood = if flat {
            self.plank(x, y, board)
        } else {
            self.plank(y, x, board)
        };
        scale(wood, self.edge(at))
    }

    fn wood_coffer(&self, x: i32, y: i32) -> [f32; 3] {
        let line = self.line;
        if let Some(at) = self.inside(x, y, (3, 3, 10, 10)) {
            // Le panneau : une gorge ombrée, puis la plate-bande bombée.
            if at.depth() < line {
                return scale(self.mean, if at.lit_side() { 0.55 } else { 1.12 });
            }
            if let Some(inner) = self.inside(x, y, (5, 5, 6, 6)) {
                let light = if inner.depth() < line {
                    if inner.lit_side() { LIGHT } else { 0.74 }
                } else {
                    1.05
                };
                return scale(self.plank(y, x, 7), light);
            }
            return scale(self.plank(y, x, 7), 0.88);
        }
        // Le cadre : quatre planches assemblées en onglet.
        let at = self.inside(x, y, (0, 0, 16, 16)).expect("toute la case");
        let depth = at.depth();
        let mitre = (at.left.min(at.right) - at.top.min(at.bottom)).abs() < line;
        let wood = if at.top.min(at.bottom) < at.left.min(at.right) {
            self.plank(x, y, i32::from(at.top > at.bottom))
        } else {
            self.plank(y, x, 2 + i32::from(at.left > at.right))
        };
        let light = if depth < line {
            if at.lit_side() { 1.12 } else { 0.7 }
        } else if mitre {
            0.72
        } else {
            1.0
        };
        scale(wood, light)
    }

    // ----- Les métaux -----

    /// Du métal brossé en travers.
    fn brushed(&self, x: i32, y: i32) -> [f32; 3] {
        let side = self.side as f32;
        let (u, v) = (x as f32 / side, y as f32 / side);
        let brush = noise(u, v, (2, 16), self.seed) - 0.5;
        let patina = noise(u, v, (4, 4), self.seed ^ 17) - 0.5;
        scale(self.mean, 1.0 + 0.12 * brush + 0.1 * patina)
    }

    fn riveted(&self, x: i32, y: i32) -> [f32; 3] {
        let (cx, cy) = (x / self.px(8), y / self.px(8));
        let at = self
            .inside(x, y, (cx * 8, cy * 8, 8, 8))
            .expect("sa plaque");
        let unit = 16.0 / self.side as f32;
        let (u, v) = ((at.left as f32 + 0.5) * unit, (at.top as f32 + 0.5) * unit);
        for (ru, rv) in [(2.5, 2.5), (6.0, 2.5), (2.5, 6.0), (6.0, 6.0)] {
            let (du, dv): (f32, f32) = (u - ru, v - rv);
            if du.hypot(dv) < 0.85 {
                let light = if du + dv < 0.0 { 1.34 } else { 0.66 };
                return scale(self.mean, light);
            }
        }
        scale(self.brushed(x, y), self.tile(at))
    }

    fn grooves(&self, x: i32, y: i32) -> [f32; 3] {
        let period = self.px(4);
        let t = ((y % period) as f32 + 0.5) / period as f32;
        let light = if y % period < self.line {
            0.58
        } else {
            1.24 - 0.42 * t
        };
        scale(self.brushed(x, y), light)
    }

    fn metal_coffer(&self, x: i32, y: i32) -> [f32; 3] {
        let line = self.line;
        for (rect, inner) in [((5, 5, 6, 6), 1.08), ((3, 3, 10, 10), 0.84)] {
            if let Some(at) = self.inside(x, y, rect) {
                let raised = inner > 1.0;
                let light = if at.depth() < line {
                    if at.lit_side() == raised { 1.3 } else { 0.64 }
                } else {
                    inner
                };
                return scale(self.brushed(x, y), light);
            }
        }
        let at = self.inside(x, y, (0, 0, 16, 16)).expect("toute la case");
        scale(self.brushed(x, y), self.tile(at))
    }

    fn tread(&self, x: i32, y: i32) -> [f32; 3] {
        let cell = self.px(8);
        let (i, j) = (x / cell, y / cell);
        let unit = 16.0 / self.side as f32;
        let u = ((x % cell) as f32 + 0.5) * unit - 4.0;
        let v = ((y % cell) as f32 + 0.5) * unit - 4.0;
        // Une larme en biais par case, tantôt dans un sens, tantôt dans l'autre.
        let diagonal = if (i + j) % 2 == 0 { 1.0 } else { -1.0 };
        let (along, across) = (u + v * diagonal, u - v * diagonal);
        let shape = (along / 4.4).powi(2) + (across / 1.8).powi(2);
        let light = if shape < 1.0 {
            if u + v < 0.0 { 1.3 } else { 1.08 }
        } else if shape < 1.9 && u + v > 0.0 {
            0.68
        } else {
            0.95
        };
        scale(self.brushed(x, y), light)
    }

    // ----- Le verre -----

    /// Le verre nu, avec un reflet.
    fn pane(&self, x: i32, y: i32) -> [f32; 3] {
        let side = self.side as f32;
        let slant = (x + y) as f32 / side;
        let shine = if (0.45..0.6).contains(&slant) {
            1.12
        } else {
            1.0
        };
        scale(self.mean, shine)
    }

    fn lead(&self) -> [f32; 3] {
        scale(self.mean, 0.5)
    }

    fn lattice(&self, x: i32, y: i32) -> [f32; 3] {
        let period = self.px(8);
        let frame = self.inside(x, y, (0, 0, 16, 16)).expect("toute la case");
        let rising = (x + y).rem_euclid(period);
        let falling = (x - y).rem_euclid(period);
        if frame.depth() < self.line || rising < self.line || falling < self.line {
            self.lead()
        } else {
            self.pane(x, y)
        }
    }

    fn small_panes(&self, x: i32, y: i32) -> [f32; 3] {
        let (cx, cy) = (x / self.px(4), y / self.px(4));
        let at = self
            .inside(x, y, (cx * 4, cy * 4, 4, 4))
            .expect("son carreau");
        if at.left < self.line || at.top < self.line {
            self.lead()
        } else {
            let tone = 1.0 + (hash(cx, cy, self.seed) - 0.5) * 0.16;
            scale(self.pane(x, y), tone)
        }
    }

    fn framed(&self, x: i32, y: i32) -> [f32; 3] {
        let at = self.inside(x, y, (0, 0, 16, 16)).expect("toute la case");
        let corner = at.left.min(at.right) < self.px(3) && at.top.min(at.bottom) < self.px(3);
        if at.depth() < self.line {
            self.lead()
        } else if corner {
            scale(self.mean, 0.72)
        } else if at.depth() < self.px(2) {
            scale(self.mean, 1.1)
        } else if at.depth() < self.px(2) + self.line {
            self.lead()
        } else {
            self.pane(x, y)
        }
    }
}

fn scale(colour: [f32; 3], light: f32) -> [f32; 3] {
    colour.map(|c| c * light)
}

/// Dessine `pattern` à la résolution `side`, sur la matière `base` (une texture de la même
/// résolution).
pub(super) fn draw(pattern: Pattern, base: &[Pixel], side: usize, seed: u64) -> Vec<Pixel> {
    assert_eq!(base.len(), side * side, "matière à la bonne résolution");
    let mean =
        std::array::from_fn(|c| base.iter().map(|p| p[c] as f32).sum::<f32>() / base.len() as f32);
    let surface = Surface {
        side,
        line: ((side as i32 + 12) / 24).max(1),
        base,
        mean,
        seed,
    };
    let mut out = Vec::with_capacity(side * side);
    for y in 0..side as i32 {
        for x in 0..side as i32 {
            let colour = match pattern {
                Pattern::Smooth => surface.smooth(x, y),
                Pattern::Flagstones => surface.pierced(
                    x,
                    y,
                    &[(0, 0, 8, 8), (8, 0, 8, 8), (0, 8, 8, 8), (8, 8, 8, 8)],
                    0.12,
                ),
                Pattern::Briquettes => surface.briquettes(x, y),
                Pattern::Paving => surface.paving(x, y),
                Pattern::Fluted => surface.fluted(x, y),
                Pattern::Medallion => surface.medallion(x, y),
                Pattern::Strips => surface.strips(x, y),
                Pattern::Basket => surface.basket(x, y),
                Pattern::Herringbone => surface.herringbone(x, y),
                Pattern::WoodCoffer => surface.wood_coffer(x, y),
                Pattern::Riveted => surface.riveted(x, y),
                Pattern::Grooves => surface.grooves(x, y),
                Pattern::MetalCoffer => surface.metal_coffer(x, y),
                Pattern::Tread => surface.tread(x, y),
                Pattern::Lattice => surface.lattice(x, y),
                Pattern::SmallPanes => surface.small_panes(x, y),
                Pattern::Framed => surface.framed(x, y),
            };
            let [r, g, b] = colour.map(|c| c.round().clamp(0.0, 255.0) as u8);
            out.push([r, g, b, 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ALL: [Pattern; 17] = [
        Pattern::Smooth,
        Pattern::Flagstones,
        Pattern::Briquettes,
        Pattern::Paving,
        Pattern::Fluted,
        Pattern::Medallion,
        Pattern::Strips,
        Pattern::Basket,
        Pattern::Herringbone,
        Pattern::WoodCoffer,
        Pattern::Riveted,
        Pattern::Grooves,
        Pattern::MetalCoffer,
        Pattern::Tread,
        Pattern::Lattice,
        Pattern::SmallPanes,
        Pattern::Framed,
    ];

    #[test]
    fn every_pattern_draws_a_distinct_opaque_tile_at_every_resolution() {
        for side in [16, 32, 64, 128] {
            let base: Vec<Pixel> = (0..side * side)
                .map(|i| {
                    let v = 100 + ((i * 37) % 41) as u8;
                    [v, v - 10, v - 20, 255]
                })
                .collect();
            let drawn: Vec<_> = ALL.iter().map(|&p| draw(p, &base, side, 5)).collect();
            for (i, image) in drawn.iter().enumerate() {
                assert!(image.iter().all(|p| p[3] == 255), "{:?} {side}", ALL[i]);
                for other in &drawn[i + 1..] {
                    assert_ne!(image, other, "{:?} {side}", ALL[i]);
                }
                assert_eq!(image, &draw(ALL[i], &base, side, 5), "reproductible");
            }
        }
    }
}
