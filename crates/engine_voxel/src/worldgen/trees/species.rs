//! Les essences de la vague 2 de la génération v5 (`docs/plan-biomes-3.md`, lot L3).

use glam::IVec3;

use super::{Part, Rng64, Wood};
use crate::block::BlockId;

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
    put: &mut impl FnMut(IVec3, BlockId, Part),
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
    put: &mut impl FnMut(IVec3, BlockId, Part),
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

/// Le pin tordu : un tronc court qui zigzague, couché par le vent d'un côté, un plateau d'aiguilles au
/// bout et un second, plus bas, au bout d'une branche.
pub(super) fn twisted_pine(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    let side = rng.below(4) as usize * 2;
    let (lx, lz) = DIRECTIONS[side];
    let (ax, az) = DIRECTIONS[(side + if rng.below(2) == 0 { 2 } else { 6 }) % 8];
    let branch = height / 2;
    let mut fork = base;
    let mut top = base;
    for y in 0..height {
        // Un coude tous les deux blocs, surtout sous le vent, parfois de côté.
        if y > 0 && y % 2 == 0 {
            let (dx, dz) = if rng.below(3) == 0 {
                (ax, az)
            } else {
                (lx, lz)
            };
            top += IVec3::new(dx, 0, dz);
            put(top, wood.log, Part::Log);
        }
        top = IVec3::new(top.x, base.y + y, top.z);
        put(top, wood.log, Part::Log);
        if y == branch {
            fork = top;
        }
    }
    let radius = 2.4 + rng.below(3) as f32 * 0.3;
    let head = top + IVec3::new(lx, 1, lz);
    put(head, wood.log, Part::Log);
    tuft(head, radius, wood, put);
    // La branche basse, à l'opposé du coude.
    let mut end = fork;
    for _ in 0..2 {
        end -= IVec3::new(ax, 0, az);
        put(end, wood.log, Part::Log);
    }
    tuft(end + IVec3::Y, radius - 0.8, wood, put);
}

/// Le saule pleureur : un tronc court qui fait un coude, des charpentières en biais, un dôme large
/// et bas, et des rideaux de rameaux (`fronds`) qui pendent de son bord presque jusqu'au sol.
pub(super) fn willow(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    fronds: Option<BlockId>,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    let (lx, lz) = DIRECTIONS[(rng.below(4) * 2) as usize];
    let mut top = base;
    for y in 0..height {
        if y == height / 2 {
            // Le bloc de coude relie les deux segments par une face.
            top += IVec3::new(lx, 0, lz);
            put(top, wood.log, Part::Log);
        }
        top = IVec3::new(top.x, base.y + y, top.z);
        put(top, wood.log, Part::Log);
    }
    // Deux ou trois racines apparentes au pied.
    let root = rng.below(4);
    for k in 0..rng.range(2, 3) as u32 {
        let (dx, dz) = DIRECTIONS[((root + k) % 4 * 2) as usize];
        put(base + IVec3::new(dx, 0, dz), wood.log, Part::Log);
    }
    let first = rng.below(8) as usize;
    let limbs = rng.range(3, 4) as usize;
    for k in 0..limbs {
        let (dx, dz) = DIRECTIONS[(first + k * 8 / limbs) % 8];
        let mut p = top - IVec3::Y;
        for _ in 0..2 {
            p += IVec3::new(dx, 1, dz);
            put(p, wood.log, Part::Log);
        }
    }
    let radius = 4.0 + rng.below(4) as f32 * 0.3;
    let n = radius.ceil() as i32;
    let crown = top + IVec3::Y;
    for dx in -n..=n {
        for dz in -n..=n {
            let flat = ((dx * dx + dz * dz) as f32).sqrt() / radius;
            if flat > 1.0 {
                continue;
            }
            // Un dôme : haut au milieu, une seule couche au bord.
            let rise = (3.0 * (1.0 - flat * flat).sqrt()).round() as i32;
            for dy in 0..=rise {
                if (flat > 0.8 || (dy == rise && dy > 0)) && rng.below(5) == 0 && dy > 0 {
                    continue;
                }
                put(crown + IVec3::new(dx, dy, dz), wood.leaves, Part::Leaves);
            }
            let rim = flat > 0.68;
            let chance = if rim { 7 } else { 2 };
            let hang = rng.below(10) < chance;
            let Some(fronds) = fronds.filter(|_| hang && (dx, dz) != (0, 0)) else {
                continue;
            };
            // Le rideau s'arrête un ou deux blocs au-dessus du pied ; à l'intérieur, il est court.
            let room = crown.y - base.y - 2;
            let length = if rim {
                rng.range((room / 2).max(1), room.max(1))
            } else {
                rng.range(1, 2)
            };
            for k in 1..=length {
                put(crown + IVec3::new(dx, -k, dz), fronds, Part::Leaves);
            }
        }
    }
}

/// Une touffe de bambous : la canne du milieu et deux à cinq voisines, à un ou deux blocs.
pub(super) fn bamboo_clump(
    base: IVec3,
    rng: &mut Rng64,
    tall: bool,
    wood: Wood,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    let (low, high) = if tall { (7, 14) } else { (5, 9) };
    let middle = rng.range(low + 2, high);
    bamboo_stalk(base, middle, rng, wood, put);
    let first = rng.below(8) as usize;
    for k in 0..rng.range(2, 5) as usize {
        // Une direction sur deux ou trois, pour que les cannes ne se touchent pas toutes.
        let (dx, dz) = DIRECTIONS[(first + k * 3) % 8];
        let reach = rng.range(1, 2);
        let root = base + IVec3::new(dx * reach, 0, dz * reach);
        let height = rng.range(low, high - 1);
        bamboo_stalk(root, height, rng, wood, put);
        // Là où le sol est plus bas qu'au milieu, la canne descend le rejoindre.
        for y in 1..=3 {
            put(root - IVec3::Y * y, wood.log, Part::Foot);
        }
    }
}

/// Une canne de bambou : sa tige, un plumet au sommet et quelques feuilles dans sa moitié haute.
pub(super) fn bamboo_stalk(
    root: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    for y in 0..height {
        put(root + IVec3::Y * y, wood.log, Part::Log);
    }
    put(root + IVec3::Y * height, wood.leaves, Part::Leaves);
    for y in height / 2..height {
        let near_top = y >= height - 2;
        for _ in 0..if near_top { 2 } else { 1 } {
            if !near_top && rng.below(3) != 0 {
                continue;
            }
            let (dx, dz) = DIRECTIONS[(rng.below(4) * 2) as usize];
            put(root + IVec3::new(dx, y, dz), wood.leaves, Part::Leaves);
        }
    }
}

/// Le palmier : un tronc fin qui se courbe, un cœur élargi sous la gerbe, et huit palmes qui montent
/// puis retombent.
pub(super) fn palm(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    let (lx, lz) = DIRECTIONS[(rng.below(4) * 2) as usize];
    // Un à trois coudes, plus rapprochés vers le haut : le tronc se courbe.
    let bends = [height / 3, height * 3 / 5, height - 2];
    let count = rng.range(1, 3) as usize;
    let mut top = base;
    for y in 0..height {
        if bends[..count].contains(&y) {
            top += IVec3::new(lx, 0, lz);
            put(top, wood.log, Part::Log);
        }
        top = IVec3::new(top.x, base.y + y, top.z);
        put(top, wood.log, Part::Log);
    }
    // Le cœur : les palmes en partent, assez près du bois pour ne pas faner.
    for (dx, dz) in DIRECTIONS.into_iter().step_by(2) {
        put(top + IVec3::new(dx, 0, dz), wood.log, Part::Log);
    }
    let mut leaf =
        |x: i32, y: i32, z: i32| put(top + IVec3::new(x, y, z), wood.leaves, Part::Leaves);
    leaf(0, 1, 0);
    leaf(0, 2, 0);
    for (dx, dz) in DIRECTIONS.into_iter().step_by(2) {
        leaf(dx, 1, dz);
        leaf(2 * dx, 1, 2 * dz);
        leaf(2 * dx, 0, 2 * dz);
        leaf(3 * dx, 0, 3 * dz);
        leaf(3 * dx, -1, 3 * dz);
    }
    // Entre les grandes palmes, de courtes : vue de haut, la couronne reste étoilée.
    for (dx, dz) in DIRECTIONS.into_iter().skip(1).step_by(2) {
        leaf(dx, 0, dz);
        leaf(dx, 1, dz);
    }
}

/// Le baobab : un tronc énorme, un peu renflé, quelques grosses branches au sommet et, au bout de
/// chacune, un bouquet plat.
pub(super) fn baobab(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    let girth = 1.5 + rng.below(4) as f32 * 0.25;
    let belly = height / 3;
    for y in -3..height {
        // Renflé au tiers, resserré sous les branches.
        let r = if y >= height - 2 {
            girth - 0.4
        } else if (y - belly).abs() <= 1 && y >= 0 {
            girth + 0.35
        } else {
            girth
        };
        let n = r.ceil() as i32;
        for dx in -n..=n {
            for dz in -n..=n {
                if ((dx * dx + dz * dz) as f32).sqrt() <= r {
                    // Sous la base, le tronc rejoint le sol là où il est plus bas.
                    let part = if y < 0 { Part::Foot } else { Part::Log };
                    put(base + IVec3::new(dx, y, dz), wood.log, part);
                }
            }
        }
    }
    let top = base + IVec3::Y * (height - 1);
    let first = rng.below(8) as usize;
    let branches = rng.range(4, 6) as usize;
    for k in 0..branches {
        let (dx, dz) = DIRECTIONS[(first + k * 8 / branches) % 8];
        // Le départ est au bord du tronc.
        let mut p = top + IVec3::new(dx, 0, dz);
        put(p, wood.log, Part::Log);
        let reach = rng.range(2, 3);
        for step in 0..reach {
            p += IVec3::new(dx, 1, dz);
            // En diagonale, la branche ne dépasse pas la portée d'un arbre.
            if step < 2 || dx == 0 || dz == 0 {
                put(p, wood.log, Part::Log);
            }
        }
        tuft(p, 2.0 + rng.below(3) as f32 * 0.25, wood, put);
    }
    tuft(top + IVec3::Y * 2, 2.0, wood, put);
    put(top + IVec3::Y, wood.log, Part::Log);
}

/// Un bouquet plat : une couche large et une petite au-dessus.
fn tuft(at: IVec3, radius: f32, wood: Wood, put: &mut impl FnMut(IVec3, BlockId, Part)) {
    for (dy, r) in [(0, radius), (1, radius - 1.0)] {
        let n = r.ceil() as i32;
        for dx in -n..=n {
            for dz in -n..=n {
                if ((dx * dx + dz * dz) as f32).sqrt() <= r + 0.2 {
                    put(at + IVec3::new(dx, dy, dz), wood.leaves, Part::Leaves);
                }
            }
        }
    }
}

/// Le jacaranda : un tronc court qui s'ouvre en quelques charpentières montantes, chacune sous un
/// nuage de fleurs ; ensemble, une large couronne arrondie et aérée.
pub(super) fn jacaranda(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    for y in 0..height {
        put(base + IVec3::Y * y, wood.log, Part::Log);
    }
    let top = base + IVec3::Y * (height - 1);
    let first = rng.below(8) as usize;
    let limbs = rng.range(3, 4) as usize;
    for k in 0..limbs {
        let (dx, dz) = DIRECTIONS[(first + k * 8 / limbs) % 8];
        let mut p = top;
        for _ in 0..rng.range(2, 3) {
            // En diagonale, un bloc de coude relie les deux pas par une face.
            if dx != 0 && dz != 0 {
                put(p + IVec3::new(dx, 0, 0), wood.log, Part::Log);
            }
            p += IVec3::new(dx, 1, dz);
            put(p, wood.log, Part::Log);
        }
        cloud(p, 2.5 + rng.below(3) as f32 * 0.25, rng, wood, put);
    }
    let head = top + IVec3::Y * rng.range(2, 3);
    for y in top.y..head.y {
        put(IVec3::new(top.x, y, top.z), wood.log, Part::Log);
    }
    cloud(head + IVec3::Y, 3.0, rng, wood, put);
}

/// Un nuage de fleurs : un dôme large et peu épais, au bord troué, d'où pendent quelques grappes.
fn cloud(
    at: IVec3,
    radius: f32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    let n = radius.ceil() as i32;
    for (dy, r) in [(0, radius), (1, radius - 0.4), (2, radius - 1.6)] {
        for dx in -n..=n {
            for dz in -n..=n {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                if d > r || (d > r - 0.9 && rng.below(3) == 0) {
                    continue;
                }
                put(at + IVec3::new(dx, dy, dz), wood.leaves, Part::Leaves);
                if dy == 0 && d > r - 1.1 && rng.below(4) == 0 {
                    put(at + IVec3::new(dx, -1, dz), wood.leaves, Part::Leaves);
                }
            }
        }
    }
}

/// Le palétuvier : un tronc court perché à deux ou trois blocs, des racines en arceaux qui descendent
/// dans l'eau ou la vase, une couronne dense et basse d'où pendent des lianes. Au fond, les
/// racines sont en bûches ; depuis la surface de l'eau, en racines ajourées (`roots`).
pub(super) fn mangrove(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    roots: BlockId,
    vine: BlockId,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    // Les racines plongent sous la base jusqu'au fond, même au bord d'un chenal ; dans le sol, elles
    // ne remplacent rien.
    const DEPTH: i32 = 8;
    let lift = rng.range(2, 3);
    let mut root = |p: IVec3| {
        let block = if p.y < base.y - 1 { wood.log } else { roots };
        put(p, block, Part::Root);
    };
    // Le pivot, sous le tronc.
    for y in -DEPTH..lift {
        root(base + IVec3::Y * y);
    }
    let first = rng.below(8) as usize;
    let count = rng.range(4, 6) as usize;
    for k in 0..count {
        let (dx, dz) = DIRECTIONS[(first + k * 8 / count) % 8];
        // Un arceau : il part du tronc, s'écarte d'un bloc en descendant d'un, puis tombe droit.
        let reach = rng.range(1, if dx != 0 && dz != 0 { 2 } else { 3 });
        let start = lift - rng.range(0, 1);
        let mut p = base + IVec3::Y * start;
        for _ in 0..reach {
            if dx != 0 && dz != 0 {
                p.x += dx;
                root(p);
                p.z += dz;
            } else {
                p += IVec3::new(dx, 0, dz);
            }
            root(p);
            p.y -= 1;
            root(p);
        }
        for y in base.y - DEPTH..p.y {
            root(IVec3::new(p.x, y, p.z));
        }
    }
    for y in lift..lift + height {
        put(base + IVec3::Y * y, wood.log, Part::Log);
    }
    let top = base + IVec3::Y * (lift + height - 1);
    // Des charpentières cachées au cœur de la couronne : les feuilles du bord restent près du bois.
    for (dx, dz) in DIRECTIONS {
        put(top + IVec3::new(dx, 1, dz), wood.log, Part::Log);
    }
    put(top + IVec3::Y, wood.log, Part::Log);
    let radius = 3.0 + rng.below(4) as f32 * 0.3;
    let n = radius.ceil() as i32;
    for (dy, r) in [
        (0, radius - 0.6),
        (1, radius),
        (2, radius - 1.0),
        (3, radius - 2.4),
    ] {
        for dx in -n..=n {
            for dz in -n..=n {
                let d = ((dx * dx + dz * dz) as f32).sqrt();
                // Pas de trou au-dessus du bois caché.
                if d > r || (d > r - 0.9 && d > 1.5 && rng.below(3) == 0) {
                    continue;
                }
                put(top + IVec3::new(dx, dy, dz), wood.leaves, Part::Leaves);
                // Au bord, une liane pend parfois.
                if dy == 0 && d > r - 0.9 && rng.below(5) == 0 {
                    for k in 1..=rng.range(1, 3) {
                        put(top + IVec3::new(dx, -k, dz), vine, Part::Leaves);
                    }
                }
            }
        }
    }
}

/// L'épicéa noir : un fût maigre, des rameaux courts et clairsemés qui laissent voir le tronc, une
/// touffe serrée près de la cime et une flèche.
pub(super) fn black_spruce(
    base: IVec3,
    height: i32,
    rng: &mut Rng64,
    wood: Wood,
    put: &mut impl FnMut(IVec3, BlockId, Part),
) {
    for y in 0..height {
        put(base + IVec3::Y * y, wood.log, Part::Log);
    }
    for y in height..height + 2 {
        put(base + IVec3::Y * y, wood.leaves, Part::Leaves);
    }
    let sides = [(1, 0), (0, 1), (-1, 0), (0, -1)];
    for y in 2..height {
        // Sous la cime, trois couches pleines ; plus bas, deux ou trois rameaux par couche.
        let tuft = (2..=4).contains(&(height - y));
        let first = rng.below(4) as usize;
        let count = if tuft { 4 } else { rng.range(1, 3) as usize };
        for k in 0..count {
            let (dx, dz) = sides[(first + k) % 4];
            put(base + IVec3::new(dx, y, dz), wood.leaves, Part::Leaves);
            if tuft && rng.below(2) == 0 {
                let (ex, ez) = sides[(first + k + 1) % 4];
                put(
                    base + IVec3::new(dx + ex, y, dz + ez),
                    wood.leaves,
                    Part::Leaves,
                );
            }
        }
    }
}
