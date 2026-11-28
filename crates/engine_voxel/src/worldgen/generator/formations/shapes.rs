//! Les formes des formations : à partir du pied et d'une graine, elles énumèrent leurs blocs.

use std::collections::BTreeMap;
use std::f32::consts::TAU;

use glam::IVec3;

use super::{Body, Cover, Kind};
use crate::block::BlockId;
use crate::worldgen::trees::Rng64;

/// Ce qu'un bloc de formation a le droit de remplacer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Layer {
    /// Il remplace tout : le sol, l'eau, les plantes.
    Solid,
    /// L'intérieur d'un tronc creux : de l'air.
    Air,
    /// Un tapis posé dessus : seulement dans l'air.
    Decor,
}

/// Un nombre entre 0 et 1 pour deux entiers et la graine d'un site.
fn noise(seed: u64, a: i32, b: i32) -> f32 {
    let mix = (a as u64).wrapping_mul(0x9E37_79B9_7F4A_7C15)
        ^ (b as u64).wrapping_mul(0xC2B2_AE3D_27D4_EB4F);
    Rng64::new(seed ^ mix).next_f32()
}

pub(super) fn build(
    kind: &Kind,
    body: Body,
    base: IVec3,
    seed: u64,
    put: &mut impl FnMut(IVec3, BlockId, Layer),
) {
    match (kind, body) {
        (
            &Kind::Spire {
                taper,
                lean,
                companions,
                rock,
                patch,
                patch_share,
                cap,
                ..
            },
            Body::Spire { height, radius },
        ) => {
            let mut rng = Rng64::new(seed ^ 0x5919);
            let mut blocks = BTreeMap::new();
            let stone = Stone {
                rock,
                patch,
                share: patch_share,
            };
            spire(&mut blocks, base, height, radius, taper, lean, seed, stone);
            let count = if companions == 0 {
                0
            } else {
                rng.below(companions + 1)
            };
            for k in 0..count {
                let angle = rng.next_f32() * TAU;
                let distance = radius + 1.0 + rng.next_f32() * 3.0;
                let at = base
                    + IVec3::new(
                        (angle.cos() * distance).round() as i32,
                        0,
                        (angle.sin() * distance).round() as i32,
                    );
                let small = (height as f32 * (0.2 + 0.3 * rng.next_f32())).round() as i32;
                let thin = (radius * (0.35 + 0.2 * rng.next_f32())).max(1.0);
                let seed = seed.rotate_left(7 + k);
                spire(&mut blocks, at, small, thin, taper, lean * 1.5, seed, stone);
            }
            emit(blocks, cap, base.y + 2, 1.0, seed, put);
        }
        (
            &Kind::Boulder {
                stack,
                rock,
                patch,
                patch_share,
                cap,
                ..
            },
            Body::Boulder { radius },
        ) => {
            let stone = Stone {
                rock,
                patch,
                share: patch_share,
            };
            let mut blocks = boulder(base, radius, seed, stone);
            if stack > 0 {
                pile(&mut blocks, base, radius, stack, seed, stone);
            }
            // Un tapis ne couvre pas tout le dessus ; une couverture pleine, si.
            let share = if cap.thin { 0.55 } else { 0.8 };
            emit(blocks, cap, base.y, share, seed, put);
        }
        (
            &Kind::Blade {
                companions,
                lean,
                rock,
                patch,
                patch_share,
                cap,
                ..
            },
            Body::Blade {
                height,
                length,
                thickness,
                angle,
            },
        ) => {
            let mut rng = Rng64::new(seed ^ 0xB1AD);
            let mut blocks = BTreeMap::new();
            let stone = Stone {
                rock,
                patch,
                share: patch_share,
            };
            let main = Blade {
                base,
                height,
                length,
                thickness,
                angle,
                lean,
                seed,
            };
            main.add(&mut blocks, stone);
            let count = if companions == 0 {
                0
            } else {
                1 + rng.below(companions)
            };
            for k in 0..count {
                // De part et d'autre, à peu près parallèle.
                let side = if k % 2 == 0 { 1.0 } else { -1.0 };
                let across = side * (2.8 + rng.next_f32() * 2.0 + thickness);
                let along = (rng.next_f32() - 0.5) * length;
                let (cos, sin) = (angle.cos(), angle.sin());
                let at = base
                    + IVec3::new(
                        (cos * along - sin * across).round() as i32,
                        0,
                        (sin * along + cos * across).round() as i32,
                    );
                Blade {
                    base: at,
                    height: (height as f32 * (0.35 + 0.35 * rng.next_f32())).round() as i32,
                    length: length * (0.45 + 0.3 * rng.next_f32()),
                    thickness: thickness * 0.75,
                    // Des lames penchées restent presque parallèles.
                    angle: angle + (rng.next_f32() - 0.5) * if lean > 0.0 { 0.15 } else { 0.5 },
                    lean,
                    seed: seed.rotate_left(9 + k),
                }
                .add(&mut blocks, stone);
            }
            emit(blocks, cap, base.y + 2, 0.75, seed, put);
        }
        (
            &Kind::Arch {
                rock,
                patch,
                patch_share,
                cap,
                ..
            },
            Body::Arch {
                half,
                height,
                thickness,
                angle,
            },
        ) => {
            let stone = Stone {
                rock,
                patch,
                share: patch_share,
            };
            let blocks = arch(base, (half, height, thickness), angle, seed, stone);
            emit(blocks, cap, base.y + 2, 0.5, seed, put);
        }
        (
            Kind::Trunk {
                woods,
                moss,
                carpet,
                roots,
                mossy,
                segments,
                ..
            },
            Body::Trunk {
                along_x,
                length,
                radius,
                wood,
            },
        ) => {
            let log = if along_x {
                woods[wood].0
            } else {
                woods[wood].1
            };
            let blocks = Trunk {
                base,
                along_x,
                length,
                radius,
                seed,
                mossy: *mossy,
                segments: *segments,
            };
            blocks.build(log, *moss, *carpet, *roots, put);
        }
        (
            Kind::Snag { logs, .. },
            Body::Snag {
                height,
                log,
                radius,
            },
        ) if radius > 0.0 => stump(base, height, radius, logs[log].0, seed, put),
        (Kind::Snag { logs, .. }, Body::Snag { height, log, .. }) => {
            let (upright, along_x, along_z) = logs[log];
            for dy in -2..height {
                put(base + IVec3::Y * dy, upright, Layer::Solid);
            }
            // Un moignon de branche, parfois.
            let mut rng = Rng64::new(seed ^ 0x5A46);
            if height >= 4 && rng.below(5) < 3 {
                let (step, lying) = match rng.below(4) {
                    0 => (IVec3::X, along_x),
                    1 => (-IVec3::X, along_x),
                    2 => (IVec3::Z, along_z),
                    _ => (-IVec3::Z, along_z),
                };
                let from = base + IVec3::Y * (height - 2);
                for k in 1..=rng.range(1, 2) {
                    put(from + step * k, lying, Layer::Decor);
                }
            }
        }
        (
            &Kind::Oasis {
                rim,
                water,
                shore,
                soil,
                bed,
                reed,
                tuft,
                ..
            },
            Body::Oasis { radius },
        ) => {
            let pool = Pool {
                base,
                radius,
                rim,
                seed,
            };
            for dz in -pool.reach()..=pool.reach() {
                for dx in -pool.reach()..=pool.reach() {
                    let d = ((dx * dx + dz * dz) as f32).sqrt();
                    let edge = pool.edge(dx, dz);
                    if d > edge + rim {
                        continue;
                    }
                    // Le niveau de l'eau et du sol de la couronne : le plus bas du tour.
                    let at = |y: i32| base + IVec3::new(dx, y - 1, dz);
                    // Le terrain plus haut est dégagé.
                    for y in 1..=7 {
                        put(at(y), BlockId::AIR, Layer::Air);
                    }
                    if d <= edge {
                        let depth = if d < edge - 3.0 {
                            3
                        } else if d < edge - 1.5 {
                            2
                        } else {
                            1
                        };
                        for y in -depth - 3..=0 {
                            let block = if y > -depth { water } else { bed };
                            put(at(y), block, Layer::Solid);
                        }
                        continue;
                    }
                    let dry = d > edge + rim - 1.3 && noise(seed ^ 0x0A51, dx, dz) < 0.5;
                    for y in -5..0 {
                        put(at(y), soil, Layer::Solid);
                    }
                    put(at(0), if dry { bed } else { shore }, Layer::Solid);
                    let growth = noise(seed ^ 0x2EED, dx, dz);
                    // La bordure sèche reste nue.
                    if !dry && d < edge + 1.6 && growth < 0.35 {
                        put(at(1), reed.0, Layer::Decor);
                        put(at(2), reed.1, Layer::Decor);
                    } else if !dry && growth > 0.7 {
                        put(at(1), tuft, Layer::Decor);
                    }
                }
            }
        }
        // Le corps vient toujours de la forme.
        _ => {}
    }
}

#[derive(Clone, Copy)]
struct Stone {
    rock: BlockId,
    patch: BlockId,
    share: f32,
}

impl Stone {
    /// La roche ou sa tache, en strates et en points.
    fn at(self, p: IVec3, seed: u64) -> BlockId {
        let band = noise(seed ^ 0x57A7, p.y.div_euclid(2), 0);
        let spot = noise(seed ^ 0x5907, p.x * 31 + p.z, p.y);
        if (band < self.share && spot < 0.75) || spot < self.share * 0.4 {
            self.patch
        } else {
            self.rock
        }
    }
}

/// Les blocs d'une forme pleine, rangés pour trouver ses dessus (ordre stable).
type Blocks = BTreeMap<(i32, i32, i32), BlockId>;

/// Écrit les blocs, puis la couverture sur les dessus au-dessus de `from`.
fn emit(
    mut blocks: Blocks,
    cap: Cover,
    from: i32,
    share: f32,
    seed: u64,
    put: &mut impl FnMut(IVec3, BlockId, Layer),
) {
    let mut tops = BTreeMap::new();
    for &(x, y, z) in blocks.keys() {
        let top = tops.entry((x, z)).or_insert(y);
        *top = (*top).max(y);
    }
    for ((x, z), y) in tops {
        if y < from || noise(seed ^ 0xCA9, x, z) >= share {
            continue;
        }
        if cap.thin {
            put(IVec3::new(x, y + 1, z), cap.block, Layer::Decor);
        } else {
            blocks.insert((x, y, z), cap.block);
        }
    }
    for ((x, y, z), block) in blocks {
        put(IVec3::new(x, y, z), block, Layer::Solid);
    }
}

/// Une colonne irrégulière : à chaque niveau un disque dont le rayon ondule selon l'angle, qui
/// s'amincit vers le haut et se décale pour pencher. Elle s'enfonce de 5 blocs.
#[allow(clippy::too_many_arguments)]
fn spire(
    blocks: &mut Blocks,
    base: IVec3,
    height: i32,
    radius: f32,
    taper: f32,
    lean: f32,
    seed: u64,
    stone: Stone,
) {
    const SECTORS: i32 = 7;
    let heading = noise(seed, 1, 2) * TAU;
    for dy in -5..height {
        let t = dy.max(0) as f32 / height.max(1) as f32;
        let mut r = radius * (1.0 - (1.0 - taper) * t.powf(1.3));
        // Le haut s'arrondit.
        if dy >= height - 2 {
            r *= if dy == height - 1 { 0.55 } else { 0.8 };
        }
        let r = r.max(0.7);
        let shift = lean * dy.max(0) as f32;
        let (ox, oz) = (heading.cos() * shift, heading.sin() * shift);
        let reach = (r * 1.25).ceil() as i32 + 1;
        let (cx, cz) = (ox.round() as i32, oz.round() as i32);
        for dz in cz - reach..=cz + reach {
            for dx in cx - reach..=cx + reach {
                let (fx, fz) = (dx as f32 - ox, dz as f32 - oz);
                let sector = (fz.atan2(fx) / TAU).rem_euclid(1.0) * SECTORS as f32;
                let (a, f) = (sector.floor() as i32, sector.fract());
                // Les creux et les bosses changent tous les 4 niveaux.
                let level = dy.div_euclid(4);
                let wave = noise(seed, a % SECTORS, level) * (1.0 - f)
                    + noise(seed, (a + 1) % SECTORS, level) * f;
                if (fx * fx + fz * fz).sqrt() <= r * (0.75 + 0.5 * wave) {
                    let p = base + IVec3::new(dx, dy, dz);
                    blocks.insert((p.x, p.y, p.z), stone.at(p, seed));
                }
            }
        }
    }
}

/// Une lame de pierre : une paroi mince dans la direction `angle`, qui s'amincit vers une crête en
/// dents. Elle s'enfonce de 6 blocs.
struct Blade {
    base: IVec3,
    height: i32,
    length: f32,
    thickness: f32,
    angle: f32,
    /// Le décalage de côté, en blocs par bloc de haut.
    lean: f32,
    seed: u64,
}

impl Blade {
    fn add(&self, blocks: &mut Blocks, stone: Stone) {
        let (cos, sin) = (self.angle.cos(), self.angle.sin());
        let tilt = self.lean * self.height as f32 * 1.1;
        let reach = (self.length + self.thickness + tilt).ceil() as i32 + 1;
        for dz in -reach..=reach {
            for dx in -reach..=reach {
                let (fx, fz) = (dx as f32, dz as f32);
                let along = fx * cos + fz * sin;
                let across = fz * cos - fx * sin;
                let t = along.abs() / self.length;
                if t > 1.0 {
                    continue;
                }
                // La crête baisse vers les bouts, découpée en dents de deux blocs environ.
                let tooth = noise(self.seed, (along / 1.7).floor() as i32, 3);
                let top = self.height as f32 * (1.0 - 0.45 * t * t) * (0.68 + 0.4 * tooth);
                for dy in -6..top.round() as i32 {
                    let up = dy.max(0) as f32 / self.height.max(1) as f32;
                    // Des cannelures : l'épaisseur change surtout d'une colonne à l'autre.
                    let rough = noise(self.seed ^ 0x40C4, dx * 31 + dz, dy.div_euclid(7));
                    let half = self.thickness * (1.0 - 0.6 * up) * (0.82 + 0.36 * rough);
                    // Jamais plus fine qu'un bloc, même en biais.
                    if (across - self.lean * dy.max(0) as f32).abs() <= half.max(0.72) {
                        let p = self.base + IVec3::new(dx, dy, dz);
                        blocks.insert((p.x, p.y, p.z), stone.at(p, self.seed));
                    }
                }
            }
        }
    }
}

/// Au pied, une arche est cette fois plus épaisse qu'à la clé.
pub(super) const ARCH_FOOT: f32 = 1.6;

/// `count + 1` points d'une arche, d'un pied à l'autre : (distance au centre le long de l'arche,
/// hauteur, rayon de la pierre autour).
pub(super) fn arch_curve(
    half: f32,
    height: i32,
    thickness: f32,
    count: u32,
) -> impl Iterator<Item = (f32, f32, f32)> {
    (0..=count).map(move |k| {
        let t = std::f32::consts::PI * k as f32 / count as f32;
        let rise = t.sin();
        (
            half * t.cos(),
            height as f32 * rise,
            thickness * (ARCH_FOOT - (ARCH_FOOT - 1.0) * rise),
        )
    })
}

/// Une arche : la pierre à moins d'un rayon de la courbe, cabossée ; les pieds s'enfoncent de 5 blocs.
fn arch(
    base: IVec3,
    (half, height, thickness): (f32, i32, f32),
    angle: f32,
    seed: u64,
    stone: Stone,
) -> Blocks {
    let curve: Vec<_> = arch_curve(half, height, thickness, 40).collect();
    let (cos, sin) = (angle.cos(), angle.sin());
    let foot = thickness * ARCH_FOOT;
    let reach = (half + foot).ceil() as i32 + 1;
    let top = height + thickness.ceil() as i32 + 1;
    let mut blocks = Blocks::new();
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            let (fx, fz) = (dx as f32, dz as f32);
            let along = fx * cos + fz * sin;
            let across = fz * cos - fx * sin;
            if along.abs() > half + foot || across.abs() > foot {
                continue;
            }
            for dy in -5..=top {
                let up = dy.max(0) as f32;
                // Des creux et des bosses de deux ou trois blocs.
                let bump = 0.8
                    + 0.4
                        * noise(
                            seed ^ 0xA2C4,
                            dx.div_euclid(2) * 97 + dz.div_euclid(2),
                            dy.div_euclid(3),
                        );
                let inside = curve.iter().any(|&(u, y, radius)| {
                    let flat = (along - u).powi(2) + (up - y).powi(2);
                    // Un peu aplatie d'une face à l'autre.
                    flat + (across * 1.15).powi(2) <= radius * radius * bump
                });
                if inside {
                    let p = base + IVec3::new(dx, dy, dz);
                    blocks.insert((p.x, p.y, p.z), stone.at(p, seed));
                }
            }
        }
    }
    blocks
}

/// Un rocher : un ellipsoïde cabossé, à demi enfoncé.
fn boulder(base: IVec3, radius: f32, seed: u64, stone: Stone) -> Blocks {
    let stretch = |k: i32| 0.85 + 0.35 * noise(seed, k, 7);
    let (rx, rz) = (radius * stretch(1), radius * stretch(2));
    let ry = radius * (0.65 + 0.3 * noise(seed, 3, 7));
    let middle = ry * 0.35 - 0.5;
    let mut blocks = Blocks::new();
    let (nx, nz) = (rx.ceil() as i32 + 1, rz.ceil() as i32 + 1);
    for dy in -3..=(middle + ry).ceil() as i32 {
        for dz in -nz..=nz {
            for dx in -nx..=nx {
                let flat = (dx as f32 / rx).powi(2) + (dz as f32 / rz).powi(2);
                // Sous le milieu, le rocher descend droit : rien ne flotte sur une pente.
                let up = (dy as f32 - middle).max(0.0) / ry;
                let bump = 0.8
                    + 0.4
                        * noise(
                            seed,
                            dx.div_euclid(2) * 97 + dz.div_euclid(2),
                            dy.div_euclid(2),
                        );
                if flat + up * up <= bump {
                    let p = base + IVec3::new(dx, dy, dz);
                    blocks.insert((p.x, p.y, p.z), stone.at(p, seed));
                }
            }
        }
    }
    blocks
}

/// Des rochers plus petits posés sur le premier, de plus en plus petits.
fn pile(blocks: &mut Blocks, base: IVec3, radius: f32, stack: u32, seed: u64, stone: Stone) {
    let mut rng = Rng64::new(seed ^ 0x911E);
    let count = rng.below(stack + 1);
    let (mut at, mut size) = (base, radius);
    for k in 0..count {
        let angle = rng.next_f32() * TAU;
        let shift = size * (0.15 + 0.25 * rng.next_f32());
        // Posé sur le dessus du précédent, un peu enfoncé.
        let x = at.x + (angle.cos() * shift).round() as i32;
        let z = at.z + (angle.sin() * shift).round() as i32;
        let top = blocks
            .keys()
            .filter(|&&(bx, _, bz)| bx == x && bz == z)
            .map(|&(_, y, _)| y)
            .max()
            .unwrap_or(at.y);
        size *= 0.5 + 0.16 * rng.next_f32();
        if size < 1.2 {
            break;
        }
        at = IVec3::new(x, top, z);
        blocks.extend(boulder(at, size, seed.rotate_left(11 + k), stone));
    }
}

/// Une souche de pierre : un fût épais, un peu évasé au pied, à la cassure déchiquetée.
fn stump(
    base: IVec3,
    height: i32,
    radius: f32,
    log: BlockId,
    seed: u64,
    put: &mut impl FnMut(IVec3, BlockId, Layer),
) {
    let reach = radius.ceil() as i32 + 1;
    for dz in -reach..=reach {
        for dx in -reach..=reach {
            let d = ((dx * dx + dz * dz) as f32).sqrt();
            // Un côté de la cassure monte plus haut que l'autre.
            let slant = noise(seed ^ 0x57B0, 1, 1) * TAU;
            let lean = (dx as f32 * slant.cos() + dz as f32 * slant.sin()) / radius;
            let jag = noise(seed ^ 0x57B1, dx, dz) * 2.5;
            let top = (height as f32 + lean * 1.6 - jag).round() as i32;
            for y in -4..top {
                let flare = if y < 1 { 0.6 } else { 0.0 };
                if d <= radius + flare + 0.2 {
                    put(base + IVec3::new(dx, y, dz), log, Layer::Solid);
                }
            }
        }
    }
}

/// Un tronc couché : `base` est au milieu de sa longueur, au niveau du premier bloc d'air.
struct Trunk {
    base: IVec3,
    along_x: bool,
    length: i32,
    radius: f32,
    seed: u64,
    mossy: f32,
    segments: i32,
}

impl Trunk {
    /// La position à `i` blocs du bout (le long du tronc) et `u` blocs de côté.
    fn at(&self, i: i32, u: i32, y: i32) -> IVec3 {
        let along = i - self.length / 2;
        let (x, z) = if self.along_x { (along, u) } else { (u, along) };
        IVec3::new(self.base.x + x, y, self.base.z + z)
    }

    fn build(
        &self,
        log: BlockId,
        moss: BlockId,
        carpet: BlockId,
        roots: BlockId,
        put: &mut impl FnMut(IVec3, BlockId, Layer),
    ) {
        let r = self.radius;
        // Le tronc s'enfonce d'un tiers de son rayon.
        let middle = self.base.y as f32 + r * 0.65;
        let hollow = r >= 2.2;
        let reach = r.ceil() as i32 + 1;
        let (low, high) = (
            (middle - r - 1.0).floor() as i32,
            (middle + r + 1.0).ceil() as i32,
        );
        for i in 0..self.length {
            // La brisure entre deux tronçons.
            if self.segments > 0 && i % (self.segments + 1) == self.segments {
                continue;
            }
            // Le tronc s'amincit un peu vers la cime.
            let here = r * (1.0 - 0.12 * i as f32 / self.length as f32);
            for u in -reach..=reach {
                let mut top = None;
                for y in low..=high {
                    let v = y as f32 - middle;
                    let d = ((u * u) as f32 + v * v).sqrt();
                    if d > here + 0.25 {
                        continue;
                    }
                    if hollow && d < here - 1.15 {
                        if y >= self.base.y {
                            put(self.at(i, u, y), BlockId::AIR, Layer::Air);
                        }
                        continue;
                    }
                    // Les bouts sont cassés.
                    let broken = (noise(self.seed, u, y) * 3.0) as i32;
                    let far_end = (noise(self.seed ^ 0xE4D, u, y) * 4.0) as i32;
                    if i >= broken.min(1) && i < self.length - far_end {
                        put(self.at(i, u, y), log, Layer::Solid);
                        top = Some(y);
                    }
                }
                // La mousse sur le dos du tronc.
                let Some(y) = top else {
                    continue;
                };
                if y as f32 <= middle {
                    continue;
                }
                let roll = noise(self.seed ^ 0x30B, i, u);
                if roll < 0.16 * self.mossy {
                    put(self.at(i, u, y), moss, Layer::Solid);
                } else if roll < 0.5 * self.mossy {
                    put(self.at(i, u, y + 1), carpet, Layer::Decor);
                }
            }
        }
        // La motte de racines arrachées, au gros bout.
        let disc = r + 1.3;
        let n = disc.ceil() as i32;
        for u in -n..=n {
            for y in (middle - disc).floor() as i32..=(middle + disc).ceil() as i32 {
                let v = y as f32 - middle;
                let d = ((u * u) as f32 + v * v).sqrt();
                let edge = disc - 1.4 * noise(self.seed ^ 0x2007, u, y);
                if d > edge || (hollow && d < r - 1.15) || y < self.base.y - 2 {
                    continue;
                }
                let block = if noise(self.seed ^ 0x2008, u, y) < 0.35 {
                    log
                } else {
                    roots
                };
                put(self.at(-1, u, y), block, Layer::Solid);
            }
        }
    }
}

/// Le bassin d'une oasis : un disque au bord sinueux.
#[derive(Clone, Copy)]
struct Pool {
    base: IVec3,
    radius: f32,
    rim: f32,
    seed: u64,
}

impl Pool {
    fn reach(&self) -> i32 {
        oasis_reach(self.radius, self.rim)
    }

    /// Le rayon de l'eau dans la direction (dx, dz).
    fn edge(&self, dx: i32, dz: i32) -> f32 {
        let angle = (dz as f32).atan2(dx as f32);
        let turn = |k: i32| noise(self.seed ^ 0x0ED6, k, 0) * TAU;
        self.radius
            * (1.0 + 0.16 * (2.0 * angle + turn(1)).sin() + 0.08 * (5.0 * angle + turn(2)).sin())
    }
}

/// La demi-emprise d'une oasis : l'eau à son plus large, puis la couronne.
pub(super) fn oasis_reach(radius: f32, rim: f32) -> i32 {
    (radius * 1.25 + rim).ceil() as i32
}

/// Les pieds des palmiers d'une oasis (et la graine de chacun), répartis sur sa couronne.
pub(super) fn oasis_palms(
    base: IVec3,
    radius: f32,
    rim: f32,
    palms: (u32, u32),
    seed: u64,
) -> Vec<(IVec3, u64)> {
    let pool = Pool {
        base,
        radius,
        rim,
        seed,
    };
    let mut rng = Rng64::new(seed ^ 0x9A13);
    let count = palms.0 + rng.below(palms.1.saturating_sub(palms.0) + 1);
    let start = rng.next_f32() * TAU;
    (0..count)
        .map(|k| {
            let angle = start + (k as f32 + 0.6 * rng.next_f32()) * TAU / count as f32;
            let (sin, cos) = angle.sin_cos();
            let edge = pool.edge((cos * 100.0) as i32, (sin * 100.0) as i32);
            let distance = edge + 1.2 + rng.next_f32() * (rim - 1.8).max(0.0);
            let offset = IVec3::new(
                (cos * distance).round() as i32,
                0,
                (sin * distance).round() as i32,
            );
            (pool.base + offset, rng.next_u64())
        })
        .collect()
}
