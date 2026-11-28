//! Les essences de la vague 2 de la génération v5 (`docs/plan-biomes-3.md`, lot L3).

use glam::IVec3;

use super::{Part, Rng64, Wood};

const DIRECTIONS: [(i32, i32); 8] = [
    (1, 0),
    (1, 1),
    (0, 1),
    (-1, 1),
    (-1, 0),
    (-1, -1),
    (0, -1),
    (1, -1),
];

/// Le mélèze : un tronc droit et haut, des étages de rameaux aérés, un sur deux en retrait, qui
/// s'élargissent vers le bas, des brins qui retombent à leur bout et une flèche au sommet.
pub(super) fn larch(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, crate::block::BlockId, Part),
) {
    for y in 0..height {
        put(base + IVec3::Y * y, wood.log, Part::Log);
    }
    for y in height..height + 2 {
        put(base + IVec3::Y * y, wood.leaves, Part::Leaves);
    }
    let lowest = (height / 4).max(2) + rng.range(0, 1);
    for y in (lowest..height).rev() {
        let depth = height - y;
        let wide = (1.0 + depth as f32 * 0.22).min(3.2);
        // Un étage sur deux ne garde qu'un manchon autour du tronc : les étages se détachent.
        let r = if depth % 2 == 0 { 1.0 } else { wide };
        let n = r.ceil() as i32;
        for dx in -n..=n {
            for dz in -n..=n {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                // Le bord est troué : le ciel passe entre les rameaux.
                if (dx, dz) == (0, 0) || d > r + 0.25 || (d > r - 0.9 && rng.below(4) == 0) {
                    continue;
                }
                put(base + IVec3::new(dx, y, dz), wood.leaves, Part::Leaves);
                if d > 2.0 && d > r - 0.7 && rng.below(5) == 0 {
                    put(base + IVec3::new(dx, y - 1, dz), wood.leaves, Part::Leaves);
                }
            }
        }
    }
}

/// Le pin parasol : un long tronc nu qui penche un peu, deux ou trois charpentières en biais au sommet
/// et une couronne large et plate.
pub(super) fn umbrella_pine(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, crate::block::BlockId, Part),
) {
    let (lx, lz) = DIRECTIONS[(rng.below(4) * 2) as usize];
    // Le tronc se décale d'un bloc au tiers, parfois encore aux deux tiers.
    let bends = [height / 3, height * 2 / 3];
    let twice = rng.below(2) == 0;
    let mut top = base;
    for y in 0..height {
        if y == bends[0] || (twice && y == bends[1]) {
            // Le bloc de coude relie les deux segments par une face.
            put(top + IVec3::new(lx, 0, lz), wood.log, Part::Log);
            top += IVec3::new(lx, 0, lz);
        }
        top = IVec3::new(top.x, base.y + y, top.z);
        put(top, wood.log, Part::Log);
    }
    let first = rng.below(8) as usize;
    let limbs = rng.range(2, 3) as usize;
    for k in 0..limbs {
        let (dx, dz) = DIRECTIONS[(first + k * 8 / limbs) % 8];
        let mut p = top;
        for _ in 0..rng.range(1, 2) {
            p += IVec3::new(dx, 1, dz);
            put(p, wood.log, Part::Log);
        }
    }
    let radius = 3.5 + rng.below(4) as f32 * 0.3;
    // De bas en haut : un dessous un peu en retrait, la couche la plus large, puis un dôme très bas.
    for (dy, shrink) in [(1, 1.3), (2, 0.0), (3, 1.2), (4, 3.0)] {
        let r = radius - shrink;
        let n = r.ceil() as i32;
        for dx in -n..=n {
            for dz in -n..=n {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d > r || (d > r - 0.8 && rng.below(3) == 0) {
                    continue;
                }
                put(top + IVec3::new(dx, dy, dz), wood.leaves, Part::Leaves);
            }
        }
    }
}
