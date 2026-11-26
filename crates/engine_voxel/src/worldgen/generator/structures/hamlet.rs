//! Les hameaux des mondes v4 : une place, des chemins sinueux qui suivent le relief, et des
//! bâtiments variés tournés vers eux.
//!
//! Le **plan** ([`HamletPlan`]) ne dépend que de la graine du site et du relief : il sert au
//! dessin des blocs (ici et dans `houses.rs`) et aux silhouettes du terrain lointain.

use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

use glam::IVec3;

use super::styles::{Region, Style};
use super::{Builder, Frame, SEA_LEVEL, Spot, StructureSite, TerrainGenerator};
use crate::worldgen::plants::LEAF_REACH;
use crate::worldgen::trees::Rng64;

/// Le rayon de la place.
const PLAZA: i32 = 6;
/// Aucune colonne d'un bâtiment ou d'un chemin au-delà de cette distance du centre.
const LIMIT: i32 = 43;

/// La forme d'un bâtiment vu de loin.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Silhouette {
    /// Le centre de l'emprise.
    pub x: f32,
    pub z: f32,
    pub half_x: f32,
    pub half_z: f32,
    /// La hauteur où commence le bâtiment.
    pub floor: i32,
    /// La hauteur de ses murs.
    pub walls: i32,
    pub wall_color: [f32; 3],
    /// `None` : un toit en terrasse.
    pub roof_color: Option<[f32; 3]>,
}

/// Les bâtiments d'un hameau.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum LotKind {
    Cottage,
    TallHouse,
    Hall,
    Forge,
    Barn,
    Field,
    Garden,
}

impl LotKind {
    /// Largeur (le long du chemin) et profondeur.
    fn size(self) -> (i32, i32) {
        match self {
            Self::Cottage => (7, 6),
            Self::TallHouse => (7, 7),
            Self::Hall => (11, 7),
            Self::Forge => (7, 6),
            Self::Barn => (9, 7),
            Self::Field => (9, 7),
            Self::Garden => (5, 5),
        }
    }

    /// La hauteur des murs (0 : sans bâtiment).
    pub(super) fn walls(self) -> i32 {
        match self {
            Self::Cottage | Self::Forge => 4,
            Self::Hall | Self::Barn => 5,
            Self::TallHouse => 7,
            Self::Field | Self::Garden => 0,
        }
    }
}

/// Un emplacement bâti.
#[derive(Debug, Clone, Copy)]
pub(super) struct Lot {
    pub kind: LotKind,
    pub frame: Frame,
    /// La hauteur où l'on marche à l'intérieur.
    pub floor: i32,
    /// La hauteur du sol du chemin devant la porte.
    pub path: i32,
}

impl Lot {
    /// Le centre de l'emprise (x, z) et ses demi-largeurs.
    pub fn footprint(&self) -> ((f32, f32), (f32, f32)) {
        let (ex, ez) = self.frame.extent();
        let half = (ex as f32 / 2.0, ez as f32 / 2.0);
        let origin = self.frame.origin;
        ((origin.x as f32 + half.0, origin.z as f32 + half.1), half)
    }
}

/// Le plan d'un hameau.
#[derive(Debug, Clone, Default)]
pub(super) struct HamletPlan {
    /// Le centre de la place, à la hauteur de son pavage.
    pub center: IVec3,
    /// Les colonnes de la place, pavées à la hauteur du centre.
    pub plaza: Vec<(i32, i32)>,
    /// Les colonnes des chemins et la hauteur de leur sol (triées : le dessin est stable).
    pub paths: BTreeMap<(i32, i32), i32>,
    pub lots: Vec<Lot>,
    /// Le pied des réverbères.
    pub lamps: Vec<IVec3>,
    /// L'étal du marchand, au bord de la place.
    pub stall: Option<Frame>,
}

/// Le calcul d'un plan : les hauteurs déjà lues et les colonnes prises.
struct Planner<'a> {
    world: &'a TerrainGenerator,
    heights: HashMap<(i32, i32), i32>,
    taken: HashSet<(i32, i32)>,
    rng: Rng64,
    plan: HamletPlan,
}

impl Planner<'_> {
    fn height(&mut self, x: i32, z: i32) -> i32 {
        let world = self.world;
        *self
            .heights
            .entry((x, z))
            .or_insert_with(|| world.column(x, z).height)
    }

    fn near(&self, x: i32, z: i32) -> bool {
        (x - self.plan.center.x).abs() <= LIMIT && (z - self.plan.center.z).abs() <= LIMIT
    }

    fn plaza(&mut self) {
        let c = self.plan.center;
        let wobble = [self.rng.next_f32() * 6.3, self.rng.next_f32() * 6.3];
        for dz in -PLAZA - 2..=PLAZA + 2 {
            for dx in -PLAZA - 2..=PLAZA + 2 {
                let angle = (dz as f32).atan2(dx as f32);
                let edge = PLAZA as f32
                    + 0.7 * (3.0 * angle + wobble[0]).sin()
                    + 0.5 * (5.0 * angle + wobble[1]).sin();
                let distance = (dx as f32).hypot(dz as f32);
                if distance <= edge {
                    self.plan.plaza.push((c.x + dx, c.z + dz));
                }
                if distance <= edge + 0.5 {
                    self.taken.insert((c.x + dx, c.z + dz));
                }
            }
        }
    }

    /// Trois ou quatre chemins qui partent de la place en serpentant. Renvoie leurs axes :
    /// (x, z, direction en x, direction en z).
    fn paths(&mut self) -> Vec<Vec<(i32, i32, f32, f32)>> {
        let c = self.plan.center;
        let count = 3 + self.rng.below(2);
        let first = self.rng.next_f32() * std::f32::consts::TAU;
        let mut axes = Vec::new();
        for i in 0..count {
            let heading = first
                + i as f32 * std::f32::consts::TAU / count as f32
                + (self.rng.next_f32() - 0.5) * 0.5;
            let mut angle = heading;
            let (mut x, mut z) = (
                c.x as f32 + 0.5 + heading.cos() * (PLAZA - 1) as f32,
                c.z as f32 + 0.5 + heading.sin() * (PLAZA - 1) as f32,
            );
            let mut level = c.y;
            let mut axis = Vec::new();
            let length = 28 + self.rng.below(12);
            for _ in 0..length {
                angle = (angle + (self.rng.next_f32() - 0.5) * 0.45)
                    .clamp(heading - 0.7, heading + 0.7);
                x += angle.cos();
                z += angle.sin();
                let (px, pz) = (x.floor() as i32, z.floor() as i32);
                if !self.near(px, pz) {
                    break;
                }
                let ground = self.height(px, pz);
                if ground <= SEA_LEVEL {
                    break;
                }
                level = ground.clamp(level - 1, level + 1);
                // Une falaise : le chemin s'arrête là.
                if (ground - level).abs() > 3 {
                    break;
                }
                axis.push((px, pz, angle.cos(), angle.sin()));
                for dz in -1..=1 {
                    for dx in -1..=1 {
                        // Un chemin de trois de large, aux coins parfois rognés.
                        if dx != 0 && dz != 0 && self.rng.next_f32() < 0.6 {
                            continue;
                        }
                        let cell = (px + dx, pz + dz);
                        if !self.taken.contains(&cell) {
                            self.plan.paths.entry(cell).or_insert(level);
                        }
                    }
                }
            }
            axes.push(axis);
        }
        self.taken.extend(self.plan.paths.keys().copied());
        axes
    }

    /// Les colonnes d'un repère, élargi de `margin`.
    fn cells(frame: Frame, margin: i32) -> impl Iterator<Item = (i32, i32)> {
        let (ex, ez) = frame.extent();
        let o = frame.origin;
        (o.z - margin..o.z + ez + margin)
            .flat_map(move |z| (o.x - margin..o.x + ex + margin).map(move |x| (x, z)))
    }

    fn free(&self, frame: Frame, margin: i32) -> bool {
        Self::cells(frame, margin).all(|(x, z)| self.near(x, z) && !self.taken.contains(&(x, z)))
    }

    /// Un repère de `kind` au bord d'un chemin : la porte regarde le point (`x`, `z`) de son
    /// axe, du côté `side`.
    fn beside(kind: LotKind, (x, z, dx, dz): (i32, i32, f32, f32), side: i32) -> Frame {
        const GAP: i32 = 3;
        let (w, d) = kind.size();
        let along_x = dx.abs() >= dz.abs();
        let (k, origin) = match (along_x, side > 0) {
            (true, true) => (0, IVec3::new(x - w / 2, 0, z + GAP)),
            (true, false) => (2, IVec3::new(x - w / 2, 0, z - GAP - d + 1)),
            (false, true) => (1, IVec3::new(x + GAP, 0, z - w / 2)),
            (false, false) => (3, IVec3::new(x - GAP - d + 1, 0, z - w / 2)),
        };
        Frame { origin, k, w, d }
    }

    /// Le niveau du plancher qui convient à ce terrain, près de la hauteur `path` du chemin.
    fn floor(&mut self, frame: Frame, path: i32) -> Option<i32> {
        let heights: Vec<i32> = Self::cells(frame, 0)
            .map(|(x, z)| self.height(x, z))
            .collect();
        let (low, high) = (
            heights.iter().copied().min()?,
            heights.iter().copied().max()?,
        );
        let mean = heights.iter().sum::<i32>() / heights.len() as i32;
        let floor = (mean + 1).clamp(path + 1, path + 2);
        (low > SEA_LEVEL && high - (floor - 1) <= 3 && (floor - 1) - low <= 4).then_some(floor)
    }

    fn try_lot(&mut self, kind: LotKind, point: (i32, i32, f32, f32), side: i32) -> Option<()> {
        let frame = Self::beside(kind, point, side);
        if !self.free(frame, 1) {
            return None;
        }
        let path = *self.plan.paths.get(&(point.0, point.1))?;
        let floor = self.floor(frame, path)?;
        self.taken.extend(Self::cells(frame, 1));
        self.plan.lots.push(Lot {
            kind,
            frame,
            floor,
            path,
        });
        Some(())
    }

    fn lots(&mut self, axes: &[Vec<(i32, i32, f32, f32)>]) {
        use LotKind::*;
        let mut wanted: VecDeque<LotKind> = VecDeque::from([
            Hall, Forge, TallHouse, Field, Cottage, Barn, Cottage, TallHouse, Field, Garden,
            Cottage, Cottage,
        ]);
        let longest = axes.iter().map(Vec::len).max().unwrap_or(0);
        for step in (3..longest).step_by(2) {
            for axis in axes {
                let Some(&point) = axis.get(step) else {
                    continue;
                };
                let first = if self.rng.next_f32() < 0.5 { 1 } else { -1 };
                for side in [first, -first] {
                    let Some(&next) = wanted.front() else {
                        return;
                    };
                    if self.try_lot(next, point, side).is_some() {
                        wanted.pop_front();
                    } else if matches!(next, Hall | Barn) {
                        // Une grande bâtisse n'entre pas ici : une chaumière, peut-être.
                        let _ = self.try_lot(Cottage, point, side);
                    }
                }
            }
        }
    }

    /// L'étal : sur la place, tourné vers son milieu, là où aucun chemin n'arrive.
    fn stall(&mut self) {
        let c = self.plan.center;
        let spots = [
            (0, IVec3::new(c.x - 2, 0, c.z + 3)),
            (2, IVec3::new(c.x - 2, 0, c.z - 5)),
            (1, IVec3::new(c.x + 3, 0, c.z - 2)),
            (3, IVec3::new(c.x - 5, 0, c.z - 2)),
        ];
        let (k, origin) = spots[self.rng.below(spots.len() as u32) as usize];
        self.plan.stall = Some(Frame {
            origin,
            k,
            w: 5,
            d: 3,
        });
    }

    fn lamps(&mut self, axes: &[Vec<(i32, i32, f32, f32)>]) {
        for axis in axes {
            for (i, &(x, z, dx, dz)) in axis.iter().enumerate().skip(5).step_by(8) {
                let side = if i % 16 < 8 { 2.0 } else { -2.0 };
                let (px, pz) = (
                    x + (-dz * side).round() as i32,
                    z + (dx * side).round() as i32,
                );
                if self.near(px, pz) && !self.taken.contains(&(px, pz)) {
                    let ground = self.height(px, pz);
                    if ground > SEA_LEVEL {
                        self.taken.insert((px, pz));
                        self.plan.lamps.push(IVec3::new(px, ground, pz));
                    }
                }
            }
        }
    }
}

impl TerrainGenerator {
    /// Le terrain autour de (x, z) peut-il porter un hameau ?
    pub(super) fn hamlet_ground(&self, x: i32, z: i32, height: i32) -> bool {
        height > SEA_LEVEL + 1
            && [(8, 4), (20, 8)].iter().all(|&(r, slack)| {
                let d = r * 7 / 10;
                [
                    (r, 0),
                    (-r, 0),
                    (0, r),
                    (0, -r),
                    (d, d),
                    (-d, d),
                    (d, -d),
                    (-d, -d),
                ]
                .iter()
                .all(|&(dx, dz)| {
                    let h = self.column(x + dx, z + dz).height;
                    h > SEA_LEVEL && (h - height).abs() <= slack
                })
            })
    }

    /// Le plan du hameau d'un site.
    pub(super) fn hamlet_plan(&self, site: &StructureSite) -> HamletPlan {
        let mut planner = Planner {
            world: self,
            heights: HashMap::new(),
            taken: HashSet::new(),
            rng: Rng64::new(site.seed ^ 0x4A41_4D4C),
            plan: HamletPlan::default(),
        };
        let height = planner.height(site.x, site.z).max(SEA_LEVEL + 1);
        planner.plan.center = IVec3::new(site.x, height, site.z);
        planner.plaza();
        planner.stall();
        let axes = planner.paths();
        planner.lots(&axes);
        planner.lamps(&axes);
        planner.plan
    }
}

impl TerrainGenerator {
    /// Les bâtiments du hameau d'un site, pour le terrain lointain ; `None` pour les villages
    /// des anciens mondes.
    pub(crate) fn hamlet_silhouettes(&self, site: &StructureSite) -> Option<Vec<Silhouette>> {
        if !self.modern_structures() {
            return None;
        }
        let biome = self.column(site.x, site.z).biome;
        let (wall_color, roof_color) = Style::of(&self.biomes.get(biome).key).far_colors();
        let lots = self.hamlet_plan(site).lots;
        Some(
            lots.iter()
                .filter(|lot| lot.kind.walls() > 0)
                .map(|lot| {
                    let ((x, z), (half_x, half_z)) = lot.footprint();
                    Silhouette {
                        x,
                        z,
                        half_x,
                        half_z,
                        floor: lot.floor,
                        walls: lot.kind.walls(),
                        wall_color,
                        roof_color,
                    }
                })
                .collect(),
        )
    }
}

// ----- Le dessin -----

impl Builder<'_> {
    /// Le hameau des mondes v4.
    pub(super) fn hamlet(&mut self, site: &StructureSite, biome: &str) {
        let style = Style::of(biome);
        let plan = self.world.hamlet_plan(site);
        self.paths(&plan, &style);
        self.plaza(&plan, &style);
        for &lot in &plan.lots {
            self.lot(lot, &style);
        }
        if let Some(stall) = plan.stall {
            self.stall(stall, plan.center.y + 1, &style);
        }
        self.centerpiece(plan.center, &style);
        for &lamp in &plan.lamps {
            self.lamp_post(lamp, &style);
        }
    }

    /// Une colonne de sol au niveau `y` : comblée en dessous, dégagée au-dessus.
    pub(super) fn ground(&mut self, x: i32, z: i32, y: i32, surface: &str, clear: i32) {
        let h = self.height(x, z);
        let dirt = self.id("core:dirt");
        for under in (h + 1).max(y - 8)..y {
            self.put(IVec3::new(x, under, z), dirt);
        }
        self.set(IVec3::new(x, y, z), surface);
        for above in y + 1..=(y + clear).max(h) {
            self.air(IVec3::new(x, above, z));
        }
    }

    /// Un bloc au hasard parmi deux : le premier, trois fois sur quatre.
    pub(super) fn mix(&mut self, blocks: [&'static str; 2]) -> &'static str {
        blocks[usize::from(self.rng.next_f32() < 0.25)]
    }

    fn paths(&mut self, plan: &HamletPlan, style: &Style) {
        for (&(x, z), &y) in &plan.paths {
            let block = self.mix(style.path);
            self.ground(x, z, y, block, 3);
        }
        // Une dalle au pied de chaque marche : on monte sans sauter.
        for (&(x, z), &y) in &plan.paths {
            let step = [(1, 0), (-1, 0), (0, 1), (0, -1)]
                .iter()
                .any(|&(dx, dz)| plan.paths.get(&(x + dx, z + dz)) == Some(&(y + 1)));
            if step {
                self.slab(IVec3::new(x, y + 1, z), style.base);
            }
        }
    }

    fn plaza(&mut self, plan: &HamletPlan, style: &Style) {
        for &(x, z) in &plan.plaza {
            let block = self.mix(style.paving);
            self.ground(x, z, plan.center.y, block, 7);
        }
    }

    /// Au milieu de la place : un puits couvert, ou un grand arbre entouré de bancs.
    fn centerpiece(&mut self, c: IVec3, style: &Style) {
        let tree = match style.region {
            Region::Savanna => true,
            Region::Temperate => self.rng.next_f32() < 0.5,
            Region::Cold | Region::Desert => false,
        };
        if tree {
            self.great_tree(c, style);
        } else {
            self.covered_well(c, style);
        }
    }

    fn covered_well(&mut self, c: IVec3, style: &Style) {
        let (base, water) = (self.id(style.base), self.id("core:water"));
        for dz in -1..=1 {
            for dx in -1..=1 {
                let p = c + IVec3::new(dx, 0, dz);
                if (dx, dz) == (0, 0) {
                    self.fill(p - IVec3::Y * 3, p, water);
                    self.put(p - IVec3::Y * 4, base);
                } else {
                    self.fill(p - IVec3::Y * 4, p, base);
                    // La margelle.
                    if dx == 0 || dz == 0 {
                        self.low_wall(p + IVec3::Y, style.base);
                    } else {
                        self.put(p + IVec3::Y, base);
                        self.fence(p + IVec3::new(0, 2, 0), style.planks);
                        self.fence(p + IVec3::new(0, 3, 0), style.planks);
                    }
                }
            }
        }
        self.pyramid_roof(c + IVec3::Y * 4, 2, style.roofs[0]);
    }

    /// Un toit à quatre pans de rayon `radius`, son bord à la hauteur de `at`.
    pub(super) fn pyramid_roof(&mut self, at: IVec3, radius: i32, material: &str) {
        use super::shapes::face_toward;
        for k in 0..radius {
            let r = radius - k;
            for i in -r + 1..r {
                for (dx, dz) in [(i, -r), (i, r), (-r, i), (r, i)] {
                    let inward = if dx.abs() == r {
                        IVec3::new(-dx.signum(), 0, 0)
                    } else {
                        IVec3::new(0, 0, -dz.signum())
                    };
                    let p = at + IVec3::new(dx, k, dz);
                    self.slope(p, face_toward(inward), material);
                }
            }
            for (dx, dz) in [(-r, -r), (r, -r), (-r, r), (r, r)] {
                let p = at + IVec3::new(dx, k, dz);
                self.roof_corner(p, -dx.signum(), -dz.signum(), material);
            }
        }
        self.slab(at + IVec3::Y * radius, material);
    }

    /// Le grand arbre de la place : un tronc épais, des branches, une large couronne et des
    /// bancs autour.
    fn great_tree(&mut self, c: IVec3, style: &Style) {
        let savanna = style.region == Region::Savanna;
        let (log, beams, leaf) = if savanna {
            (
                "core:acacia_log",
                ["core:acacia_x_log", "core:acacia_z_log"],
                "core:acacia_leaves",
            )
        } else {
            (
                "core:oak_log",
                ["core:oak_x_log", "core:oak_z_log"],
                "core:oak_leaves",
            )
        };
        let top = c.y + if savanna { 7 } else { 8 };
        let crown = IVec3::new(c.x, top, c.z);
        let mut wood = Vec::new();
        for y in c.y + 1..=top {
            wood.push((IVec3::new(c.x, y, c.z), log));
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            let beam = beams[usize::from(dx == 0)];
            for reach in 1..=2 {
                wood.push((crown + IVec3::new(dx * reach, -1, dz * reach), beam));
            }
        }
        // La couronne : un dôme aplati, au bord irrégulier.
        let radius: i32 = if savanna { 6 } else { 5 };
        let mut crown_cells = HashSet::new();
        for dy in -2..=2 {
            let r = radius as f32 - (dy as f32).abs() * if dy > 0 { 1.8 } else { 1.2 };
            for dz in -radius..=radius {
                for dx in -radius..=radius {
                    let distance = (dx as f32).hypot(dz as f32);
                    if distance <= r && (distance < r - 0.8 || self.rng.next_f32() < 0.75) {
                        crown_cells.insert(crown + IVec3::new(dx, dy, dz));
                    }
                }
            }
        }
        // Seules les feuilles tenues par une branche restent : les autres mourraient.
        let mut reached: HashSet<IVec3> = wood.iter().map(|&(p, _)| p).collect();
        let mut edge: Vec<IVec3> = wood.iter().map(|&(p, _)| p).collect();
        for _ in 0..LEAF_REACH {
            let mut next = Vec::new();
            for p in edge {
                for step in [
                    IVec3::X,
                    IVec3::NEG_X,
                    IVec3::Y,
                    IVec3::NEG_Y,
                    IVec3::Z,
                    IVec3::NEG_Z,
                ] {
                    let q = p + step;
                    if crown_cells.contains(&q) && reached.insert(q) {
                        self.set(q, leaf);
                        next.push(q);
                    }
                }
            }
            edge = next;
        }
        for (p, block) in wood {
            self.set(p, block);
        }
        for (dx, dz) in [(1, 0), (-1, 0), (0, 1), (0, -1)] {
            // Un banc au pied, adossé au tronc.
            let seat = c + IVec3::new(2 * dx, 1, 2 * dz);
            self.stair(seat, IVec3::new(-dx, 0, -dz), style.planks);
        }
        for (dx, dz) in [(1, 1), (-1, 1), (1, -1), (-1, -1)] {
            let flower = self.flower();
            self.set(c + IVec3::new(dx, 0, dz), "core:grass");
            self.set(c + IVec3::new(dx, 1, dz), flower);
        }
    }

    /// L'étal du marchand : un comptoir, quatre poteaux et un auvent rayé.
    fn stall(&mut self, f: Frame, floor: i32, style: &Style) {
        for lx in [0, f.w - 1] {
            for lz in [0, f.d - 1] {
                for dy in 0..2 {
                    self.fence(f.map(lx, floor + dy, lz), style.planks);
                }
            }
        }
        for lx in 1..f.w - 1 {
            self.top_slab(f.map(lx, floor, 0), style.planks);
        }
        for lz in 0..f.d {
            for lx in 0..f.w {
                let stripe = if lx % 2 == 0 {
                    "core:terracotta"
                } else {
                    "core:terracotta_pale"
                };
                self.slab(f.map(lx, floor + 2, lz), stripe);
            }
        }
        // Des caisses de marchandises.
        let crate_block = self.id(style.planks);
        self.put(f.map(1, floor, f.d - 1), crate_block);
        self.set(f.map(f.w - 2, floor, f.d - 1), "core:workbench");
        self.bp.spots.push(Spot {
            pos: f.map(f.w / 2, floor, 1),
            mob: "core:merchant".to_string(),
        });
    }

    /// Un réverbère : un poteau de barrière et une pierre lumineuse.
    fn lamp_post(&mut self, foot: IVec3, style: &Style) {
        self.set(foot, style.base);
        for dy in 1..=2 {
            self.fence(foot + IVec3::Y * dy, style.planks);
        }
        self.set(foot + IVec3::Y * 3, "core:glowstone");
        self.slab(foot + IVec3::Y * 4, style.planks);
    }
}
