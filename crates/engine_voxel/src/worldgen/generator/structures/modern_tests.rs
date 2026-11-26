//! Les hameaux et les tours des mondes v4 : on vérifie sur leur plan qu'un joueur à pied
//! atteint bien chaque coffre, chaque habitant et la cave cachée.

use std::collections::{HashMap, HashSet, VecDeque};

use glam::IVec3;

use super::hamlet::LotKind;
use super::tower::{TowerDef, TowerEntry};
use super::*;
use crate::shaped::{Link, Piece, Shaped};
use crate::tech::capabilities::Face;
use crate::worldgen::generator::GenerationVersion;

fn generator(version: GenerationVersion) -> TerrainGenerator {
    TerrainGenerator::new(42).with_version(version).unwrap()
}

fn sites(generator: &TerrainGenerator, key: &str) -> Vec<StructureSite> {
    let set = generator.structures().unwrap();
    generator
        .structure_sites_in((-3000, -3000), (3000, 3000))
        .into_iter()
        .filter(|s| set.defs()[s.def].key == key)
        .collect()
}

/// Ce qu'un joueur rencontre dans une case.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    /// On la traverse.
    Open,
    /// Une marche ou une dalle basse : on s'y tient.
    Half,
    Solid,
    /// Barrière, muret, vitre : on ne passe pas, et on ne monte pas dessus.
    Fence,
}

struct Walk<'a> {
    generator: &'a TerrainGenerator,
    cells: HashMap<IVec3, Kind>,
}

impl<'a> Walk<'a> {
    fn new(generator: &'a TerrainGenerator, plan: &Blueprint) -> Self {
        let registry = generator.registry();
        let mut cells: HashMap<IVec3, Kind> = plan
            .blocks()
            .iter()
            .map(|&(p, block)| {
                let def = registry.def(block);
                let door = crate::blocks::door::is_door(def);
                let kind = if block.is_air() || !def.solid || door {
                    Kind::Open
                } else {
                    Kind::Solid
                };
                (p, kind)
            })
            .collect();
        let shaped = registry.id("core:shaped").unwrap();
        let blocks: HashMap<IVec3, BlockId> = plan.blocks().iter().copied().collect();
        for (p, _, data) in &plan.shapes {
            if blocks.get(p) != Some(&shaped) {
                continue;
            }
            let content = Shaped::decode(data).expect("une forme lisible");
            let kind = match content.parts[0].piece {
                Piece::Stairs { .. } | Piece::Slope { .. } => Kind::Half,
                Piece::Layer {
                    face: Face::NegY, ..
                } => Kind::Half,
                Piece::Connected {
                    kind: Link::Gate, ..
                } => Kind::Open,
                Piece::Connected { .. } => Kind::Fence,
                _ => Kind::Solid,
            };
            cells.insert(*p, kind);
        }
        for (p, _) in plan.chests() {
            cells.insert(*p, Kind::Solid);
        }
        Self { generator, cells }
    }

    fn kind(&self, p: IVec3) -> Kind {
        self.cells.get(&p).copied().unwrap_or_else(|| {
            if p.y <= self.generator.column(p.x, p.z).height {
                Kind::Solid
            } else {
                Kind::Open
            }
        })
    }

    fn passable(&self, p: IVec3) -> bool {
        matches!(self.kind(p), Kind::Open | Kind::Half)
    }

    /// Un joueur peut-il se tenir les pieds dans cette case ?
    fn stands(&self, p: IVec3) -> bool {
        self.passable(p)
            && self.passable(p + IVec3::Y)
            && (self.kind(p) == Kind::Half
                || matches!(self.kind(p - IVec3::Y), Kind::Solid | Kind::Half))
    }

    /// Les cases atteintes à pied depuis `start` : un pas de côté, en montant d'un bloc au
    /// plus ou en descendant de deux au plus.
    fn reach(&self, start: IVec3, radius: i32) -> HashSet<IVec3> {
        assert!(self.stands(start), "départ impraticable en {start}");
        let mut seen = HashSet::from([start]);
        let mut queue = VecDeque::from([start]);
        while let Some(p) = queue.pop_front() {
            for side in [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z] {
                for dy in -2..=1 {
                    let n = p + side + IVec3::Y * dy;
                    let clear = match dy {
                        1 => self.passable(p + IVec3::Y * 2),
                        0 => true,
                        _ => (n.y + 2..=p.y + 1).all(|y| self.passable(IVec3::new(n.x, y, n.z))),
                    };
                    let near = (n - start).abs().max_element() <= radius;
                    if near && clear && self.stands(n) && seen.insert(n) {
                        queue.push_back(n);
                    }
                }
            }
        }
        seen
    }

    /// Peut-on toucher `target` depuis une des cases atteintes ?
    fn touches(reached: &HashSet<IVec3>, target: IVec3) -> bool {
        [IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
            .iter()
            .any(|&side| (-1..=1).any(|dy| reached.contains(&(target + side + IVec3::Y * dy))))
    }
}

#[test]
fn modern_worlds_get_hamlets_and_towers_and_old_ones_keep_their_villages() {
    let modern = generator(GenerationVersion::V4);
    assert!(sites(&modern, "core:hamlet").len() >= 5);
    assert!(sites(&modern, "core:abandoned_tower").len() >= 5);
    assert!(sites(&modern, "core:village").is_empty());
    let old = generator(GenerationVersion::V3);
    assert!(!sites(&old, "core:village").is_empty());
    assert!(sites(&old, "core:hamlet").is_empty());
    assert!(sites(&old, "core:abandoned_tower").is_empty());
}

#[test]
fn a_hamlet_has_varied_buildings_that_do_not_overlap() {
    let generator = generator(GenerationVersion::V4);
    let mut total = 0;
    let found = sites(&generator, "core:hamlet");
    for site in found.iter().take(12) {
        let plan = generator.hamlet_plan(site);
        total += plan.lots.len();
        let kinds: HashSet<_> = plan.lots.iter().map(|l| format!("{:?}", l.kind)).collect();
        assert!(kinds.len() >= 3, "{} sortes en {site:?}", kinds.len());
        assert!(plan.paths.len() > 60, "des chemins");
        let mut used: HashSet<(i32, i32)> = plan.paths.keys().copied().collect();
        used.extend(plan.plaza.iter().copied());
        let mut built = HashSet::new();
        for lot in &plan.lots {
            let (ex, ez) = lot.frame.extent();
            for z in 0..ez {
                for x in 0..ex {
                    let cell = (lot.frame.origin.x + x, lot.frame.origin.z + z);
                    assert!(built.insert(cell), "deux bâtiments en {cell:?}");
                    assert!(!used.contains(&cell), "un bâtiment sur le chemin");
                }
            }
        }
    }
    let mean = total as f32 / found.len().min(12) as f32;
    assert!(mean >= 6.0, "{mean} bâtiments par hameau");
}

#[test]
fn every_chest_and_villager_of_a_hamlet_can_be_reached_on_foot() {
    let generator = generator(GenerationVersion::V4);
    let (mut targets, mut missed, mut styles) = (0, Vec::new(), HashSet::new());
    // Des hameaux de pays différents.
    for site in sites(&generator, "core:hamlet") {
        let biome = generator.column(site.x, site.z).biome;
        let region = super::styles::Style::of(&generator.biomes().get(biome).key).region;
        if !styles.insert((format!("{region:?}"), site.x.rem_euclid(3))) {
            continue;
        }
        let layout = generator.hamlet_plan(&site);
        let plan = generator.blueprint(&site).unwrap();
        let walk = Walk::new(&generator, &plan);
        let start = layout
            .plaza
            .iter()
            .map(|&(x, z)| IVec3::new(x, layout.center.y + 1, z))
            .find(|&p| walk.stands(p))
            .expect("une place praticable");
        let reached = walk.reach(start, 60);
        let chests = plan.chests().iter().map(|(p, _)| *p);
        for target in chests.chain(plan.spots.iter().map(|s| s.pos)) {
            targets += 1;
            if !Walk::touches(&reached, target) {
                let kind = layout
                    .lots
                    .iter()
                    .find(|l| {
                        let (ex, ez) = l.frame.extent();
                        let d = target - l.frame.origin;
                        (0..ex).contains(&d.x) && (0..ez).contains(&d.z)
                    })
                    .map(|l| l.kind);
                missed.push((region, kind.unwrap_or(LotKind::Garden), target));
            }
        }
    }
    assert!(styles.len() >= 4, "{styles:?}");
    assert!(targets > 40, "{targets}");
    assert!(
        missed.is_empty(),
        "{} sur {targets} : {missed:?}",
        missed.len()
    );
}

fn tower_plan(generator: &TerrainGenerator, text: &str) -> (IVec3, Blueprint) {
    let set = generator.structures().unwrap();
    let entry: TowerEntry = ron::Options::default()
        .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME)
        .from_str(text)
        .unwrap();
    let def: TowerDef = entry
        .resolve("core", Some(generator.registry()), &set.loot)
        .unwrap();
    let site = sites(generator, "core:abandoned_tower")[0].clone();
    let loot = &set.loot["ruin"];
    let mut builder = Builder {
        world: generator,
        b: generator.structure_blocks.as_ref().unwrap(),
        rng: Rng64::new(site.seed),
        bp: Blueprint::default(),
        heights: HashMap::new(),
        loot,
    };
    builder.tower(site.x, site.z, &def, set);
    let y = generator.column(site.x, site.z).height + 1;
    (IVec3::new(site.x, y, site.z), builder.bp)
}

#[test]
fn a_mage_tower_can_be_climbed_to_its_laboratory() {
    let generator = generator(GenerationVersion::V4);
    let (base, plan) = tower_plan(&generator, r#"(style: Mage, inhabitant: "core:merchant")"#);
    let walk = Walk::new(&generator, &plan);
    let reached = walk.reach(base + IVec3::new(0, 0, -6), 24);
    assert_eq!(plan.chests().len(), 3);
    for (chest, _) in plan.chests() {
        assert!(
            Walk::touches(&reached, *chest),
            "coffre en {}",
            *chest - base
        );
    }
    assert!(reached.contains(&plan.spots[0].pos), "le mage");
}

#[test]
fn the_abandoned_tower_hides_a_trapped_treasure_under_its_floor() {
    let generator = generator(GenerationVersion::V4);
    let (base, mut plan) = tower_plan(&generator, r#"(style: Abandoned, treasure: "treasure")"#);
    let id = |key: &str| generator.registry().id(key).unwrap();
    let &(chest, block) = plan.chest_blocks.first().expect("le coffre piégé");
    assert_eq!(generator.registry().base(block), id("core:trigger_chest"));
    let cells: HashMap<_, _> = plan.blocks().iter().copied().collect();
    // Le coffre touche le câble, qui court jusqu'au-dessus du tonnelet.
    assert_eq!(cells[&(chest + IVec3::X)], id("core:wire"));
    assert_eq!(cells[&(chest + 2 * IVec3::X)], id("core:wire"));
    assert_eq!(
        cells[&(chest + IVec3::new(2, -1, 0))],
        id("core:powder_keg")
    );
    assert_eq!(plan.chests().len(), 2, "le leurre et le trésor");

    let door = base + IVec3::new(0, 0, -6);
    let closed = Walk::new(&generator, &plan).reach(door, 24);
    let decoy = plan
        .chests()
        .iter()
        .map(|(p, _)| *p)
        .find(|&p| p != chest)
        .unwrap();
    assert!(Walk::touches(&closed, decoy), "le coffre de l'étage");
    assert!(!Walk::touches(&closed, chest), "la cave est cachée");
    // On casse les trois dalles sombres : l'escalier apparaît.
    for dx in -2..=0 {
        let slab = base + IVec3::new(dx, -1, 1);
        assert_eq!(cells[&slab], id("core:terracotta_dark"));
        plan.ops.push((slab, BlockId::AIR));
    }
    let opened = Walk::new(&generator, &plan).reach(door, 24);
    assert!(Walk::touches(&opened, chest), "le trésor");
}
