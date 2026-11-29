//! Le ciseau : les **familles** de blocs qu'un outil transforme les uns en les autres, et les
//! **modes** (quels blocs un seul clic touche). Voir `docs/plan-ciseau.md`.
//!
//! Une famille est une liste ordonnée de blocs d'une même matière (« Pierre » : la pierre, son
//! parement lisse, son dallage...), lue dans les `chisel.ron` des mods :
//!
//! ```ron
//! (groups: [(id: "ciseau:stone", name: "Pierre", blocks: ["core:stone", "ciseau:stone_smooth"])])
//! ```
//!
//! Plusieurs mods peuvent compléter la même famille en citant son identifiant complet. Seuls les
//! blocs que l'établi de taille accepte (des cubes pleins sans comportement ni états) y entrent : la
//! conversion ne peut donc rien perdre.
//!
//! Tout est ici en fonctions pures, testées sans fenêtre ; le jeu les appelle depuis
//! `voxel_sim::chisel`.

use std::collections::{HashSet, VecDeque};

use anyhow::{Context as _, Result, bail};
use glam::{IVec3, Vec3};
use serde::{Deserialize, Serialize};

use crate::block::BlockId;
use crate::registry::BlockRegistry;
use crate::shaped;

/// Jusqu'où vont la ligne et la colonne, de chaque côté du bloc cliqué.
pub const LINE_REACH: i32 = 8;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    groups: Vec<Entry>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    id: String,
    #[serde(default)]
    name: Option<String>,
    blocks: Vec<String>,
}

/// Une famille de variantes.
#[derive(Debug, Clone, PartialEq)]
pub struct ChiselGroup {
    pub id: String,
    pub name: String,
    /// Dans l'ordre de défilement.
    pub blocks: Vec<BlockId>,
}

/// Toutes les familles du jeu.
#[derive(Debug, Clone, Default)]
pub struct ChiselGroups {
    groups: Vec<ChiselGroup>,
}

impl ChiselGroups {
    /// Ajoute le `chisel.ron` d'un mod (`origin` sert aux messages d'erreur).
    pub fn add_source(
        &mut self,
        namespace: &str,
        source: &str,
        origin: &str,
        registry: &BlockRegistry,
    ) -> Result<()> {
        let options = ron::Options::default()
            .with_default_extension(ron::extensions::Extensions::IMPLICIT_SOME);
        let file: File = options
            .from_str(source)
            .with_context(|| format!("{origin} : RON invalide"))?;
        for entry in file.groups {
            let id = qualify(&entry.id, namespace);
            let mut blocks = Vec::with_capacity(entry.blocks.len());
            for name in &entry.blocks {
                let key = qualify(name, namespace);
                let block = registry.id(&key).with_context(|| {
                    format!("{origin} : famille « {id} » : bloc inconnu « {key} »")
                })?;
                if let Some(reason) = shaped::why_not_shapeable(registry.def(block)) {
                    bail!("{origin} : famille « {id} » : « {key} » est refusé : {reason}");
                }
                if let Some(other) = self.group_with(block) {
                    bail!(
                        "{origin} : « {key} » est déjà dans la famille « {} »",
                        self.groups[other].id
                    );
                }
                if blocks.contains(&block) {
                    bail!("{origin} : famille « {id} » : « {key} » est cité deux fois");
                }
                blocks.push(block);
            }
            match self.groups.iter_mut().find(|g| g.id == id) {
                Some(group) => group.blocks.extend(blocks),
                None => {
                    let name = entry.name.with_context(|| {
                        format!("{origin} : la famille « {id} » n'a pas de nom")
                    })?;
                    self.groups.push(ChiselGroup { id, name, blocks });
                }
            }
        }
        Ok(())
    }

    fn group_with(&self, block: BlockId) -> Option<usize> {
        self.groups.iter().position(|g| g.blocks.contains(&block))
    }

    /// La famille de ce bloc, s'il en a une.
    pub fn group_of(&self, block: BlockId) -> Option<&ChiselGroup> {
        self.group_with(block).map(|i| &self.groups[i])
    }

    pub fn get(&self, id: &str) -> Option<&ChiselGroup> {
        self.groups.iter().find(|g| g.id == id)
    }

    pub fn iter(&self) -> impl Iterator<Item = &ChiselGroup> {
        self.groups.iter()
    }

    pub fn len(&self) -> usize {
        self.groups.len()
    }

    pub fn is_empty(&self) -> bool {
        self.groups.is_empty()
    }

    /// La variante `step` rangs plus loin dans la famille (négatif : en arrière), en bouclant.
    /// `None` : ce bloc n'est d'aucune famille, ou il y est seul.
    pub fn cycle(&self, block: BlockId, step: isize) -> Option<BlockId> {
        let group = self.group_of(block)?;
        let len = group.blocks.len() as isize;
        let at = group.blocks.iter().position(|&b| b == block)? as isize;
        let next = group.blocks[(at + step).rem_euclid(len) as usize];
        (next != block).then_some(next)
    }
}

fn qualify(name: &str, namespace: &str) -> String {
    if name.contains(':') {
        name.to_string()
    } else {
        format!("{namespace}:{name}")
    }
}

/// Quels blocs un clic touche. Toujours des blocs identiques au bloc cliqué.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum ChiselMode {
    /// Le bloc cliqué.
    #[default]
    Single,
    /// La ligne horizontale de la face visée.
    Row,
    /// La colonne de la face visée (sur un sol ou un plafond : vers l'avant).
    Column,
    /// 3 × 3 sur la face visée.
    Square,
    /// La nappe visible d'un seul tenant.
    Surface,
}

impl ChiselMode {
    pub const ALL: [ChiselMode; 5] = [
        ChiselMode::Single,
        ChiselMode::Row,
        ChiselMode::Column,
        ChiselMode::Square,
        ChiselMode::Surface,
    ];

    pub fn name(self) -> &'static str {
        match self {
            ChiselMode::Single => "Bloc",
            ChiselMode::Row => "Ligne",
            ChiselMode::Column => "Colonne",
            ChiselMode::Square => "Carré 3 × 3",
            ChiselMode::Surface => "Surface",
        }
    }

    /// Le nom court de la commande `ctl chisel mode`.
    pub fn short_name(self) -> &'static str {
        match self {
            ChiselMode::Single => "single",
            ChiselMode::Row => "row",
            ChiselMode::Column => "column",
            ChiselMode::Square => "square",
            ChiselMode::Surface => "surface",
        }
    }

    pub fn from_short_name(name: &str) -> Option<ChiselMode> {
        Self::ALL.into_iter().find(|m| m.short_name() == name)
    }

    /// Le mode d'après (en bouclant).
    pub fn next(self) -> ChiselMode {
        let at = Self::ALL.iter().position(|&m| m == self).unwrap_or(0);
        Self::ALL[(at + 1) % Self::ALL.len()]
    }
}

/// Le monde, vu par les modes.
pub trait ChiselWorld {
    fn block_at(&self, pos: IVec3) -> BlockId;
    /// Ce bloc cache-t-il entièrement la face de son voisin (un cube opaque) ?
    fn covers(&self, block: BlockId) -> bool;
}

impl ChiselWorld for crate::World {
    fn block_at(&self, pos: IVec3) -> BlockId {
        self.block(pos)
    }

    fn covers(&self, block: BlockId) -> bool {
        let def = self.registry().def(block);
        !def.transparent && def.shape == crate::Shape::Cube
    }
}

/// L'axe horizontal le plus proche d'une direction.
fn horizontal(direction: Vec3) -> IVec3 {
    if direction.x.abs() >= direction.z.abs() {
        IVec3::new(if direction.x < 0.0 { -1 } else { 1 }, 0, 0)
    } else {
        IVec3::new(0, 0, if direction.z < 0.0 { -1 } else { 1 })
    }
}

/// Les deux directions de la face de normale `normal` : (la « ligne », la « colonne »).
fn plane(normal: IVec3, forward: Vec3) -> (IVec3, IVec3) {
    if normal.y != 0 {
        // Sur un sol : la colonne part vers l'avant du joueur, la ligne la croise.
        let ahead = horizontal(forward);
        (IVec3::new(ahead.z.abs(), 0, ahead.x.abs()), ahead)
    } else if normal.x != 0 {
        (IVec3::Z, IVec3::Y)
    } else {
        (IVec3::X, IVec3::Y)
    }
}

/// Les cases qu'un clic touche : `pos` (toujours la première), puis ses semblables selon le mode,
/// les plus proches d'abord, `max` au plus. `normal` est la face cliquée, `forward` le regard.
pub fn area(
    world: &impl ChiselWorld,
    pos: IVec3,
    normal: IVec3,
    forward: Vec3,
    mode: ChiselMode,
    max: usize,
) -> Vec<IVec3> {
    let block = world.block_at(pos);
    let same = |p: IVec3| world.block_at(p) == block;
    let (row, column) = plane(normal, forward);
    let mut cells = vec![pos];
    match mode {
        ChiselMode::Single => {}
        ChiselMode::Row | ChiselMode::Column => {
            let along = if mode == ChiselMode::Row { row } else { column };
            // Les deux côtés avancent ensemble ; chacun s'arrête au premier bloc différent.
            let mut open = [true, true];
            for distance in 1..=LINE_REACH {
                for (side, sign) in [1, -1].into_iter().enumerate() {
                    let p = pos + along * (distance * sign);
                    open[side] &= same(p);
                    if open[side] {
                        cells.push(p);
                    }
                }
            }
        }
        ChiselMode::Square => {
            for (a, b) in [
                (1, 0),
                (-1, 0),
                (0, 1),
                (0, -1),
                (1, 1),
                (-1, 1),
                (1, -1),
                (-1, -1),
            ] {
                let p = pos + row * a + column * b;
                if same(p) {
                    cells.push(p);
                }
            }
        }
        ChiselMode::Surface => {
            let mut seen = HashSet::from([pos]);
            let mut queue = VecDeque::from([pos]);
            while let Some(at) = queue.pop_front() {
                if cells.len() >= max {
                    break;
                }
                for step in [row, -row, column, -column] {
                    let p = at + step;
                    // Visible : rien d'opaque ne le recouvre du côté de la face cliquée.
                    if seen.insert(p) && same(p) && !world.covers(world.block_at(p + normal)) {
                        cells.push(p);
                        queue.push_back(p);
                    }
                }
            }
        }
    }
    cells.truncate(max.max(1));
    cells
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashMap;

    /// Un monde de quelques blocs ; tout le reste est de l'air.
    #[derive(Default)]
    struct Blocks(HashMap<IVec3, BlockId>);

    const STONE: BlockId = BlockId(1);
    const DIRT: BlockId = BlockId(2);

    impl ChiselWorld for Blocks {
        fn block_at(&self, pos: IVec3) -> BlockId {
            self.0.get(&pos).copied().unwrap_or(BlockId::AIR)
        }

        fn covers(&self, block: BlockId) -> bool {
            !block.is_air()
        }
    }

    /// Un mur de pierre dans le plan z = 0, de `-r` à `r` en x et en y.
    fn wall(r: i32) -> Blocks {
        let mut world = Blocks::default();
        for x in -r..=r {
            for y in -r..=r {
                world.0.insert(IVec3::new(x, y, 0), STONE);
            }
        }
        world
    }

    fn cells(world: &Blocks, mode: ChiselMode, max: usize) -> Vec<IVec3> {
        area(world, IVec3::ZERO, IVec3::Z, Vec3::NEG_Z, mode, max)
    }

    #[test]
    fn single_touches_only_the_clicked_block() {
        assert_eq!(cells(&wall(2), ChiselMode::Single, 64), vec![IVec3::ZERO]);
    }

    #[test]
    fn row_and_column_follow_the_face_and_stop_at_a_different_block() {
        let mut world = wall(3);
        world.0.insert(IVec3::new(2, 0, 0), DIRT);
        let row = cells(&world, ChiselMode::Row, 64);
        // À droite, la terre arrête la ligne : la pierre derrière elle n'est pas touchée.
        let mut xs: Vec<i32> = row.iter().map(|p| p.x).collect();
        xs.sort();
        assert_eq!(xs, vec![-3, -2, -1, 0, 1]);
        assert!(row.iter().all(|p| p.y == 0 && p.z == 0));
        let column = cells(&world, ChiselMode::Column, 64);
        assert_eq!(column.len(), 7);
        assert!(column.iter().all(|p| p.x == 0 && p.z == 0));
    }

    #[test]
    fn a_line_stops_after_eight_blocks_on_each_side() {
        assert_eq!(cells(&wall(12), ChiselMode::Row, 64).len(), 17);
    }

    #[test]
    fn square_is_three_by_three_on_the_face() {
        let square = cells(&wall(3), ChiselMode::Square, 64);
        assert_eq!(square.len(), 9);
        assert_eq!(square[0], IVec3::ZERO);
        assert!(
            square
                .iter()
                .all(|p| p.z == 0 && p.x.abs() <= 1 && p.y.abs() <= 1)
        );
    }

    #[test]
    fn on_a_floor_the_column_goes_forward_and_the_row_crosses_it() {
        let mut world = Blocks::default();
        for x in -4..=4 {
            for z in -2..=2 {
                world.0.insert(IVec3::new(x, 0, z), STONE);
            }
        }
        let look = Vec3::new(0.9, -0.5, 0.1);
        let ahead = area(&world, IVec3::ZERO, IVec3::Y, look, ChiselMode::Column, 64);
        assert_eq!(ahead.len(), 9);
        assert!(ahead.iter().all(|p| p.z == 0));
        let across = area(&world, IVec3::ZERO, IVec3::Y, look, ChiselMode::Row, 64);
        assert_eq!(across.len(), 5);
        assert!(across.iter().all(|p| p.x == 0));
    }

    #[test]
    fn surface_spreads_over_visible_blocks_and_respects_the_limit() {
        let mut world = wall(6);
        // Un bloc posé devant le mur cache la case derrière lui.
        world.0.insert(IVec3::new(1, 0, 1), DIRT);
        let all = cells(&world, ChiselMode::Surface, 500);
        assert_eq!(all.len(), 13 * 13 - 1);
        assert!(!all.contains(&IVec3::new(1, 0, 0)));
        assert!(all.iter().all(|p| p.z == 0));
        let few = cells(&world, ChiselMode::Surface, 20);
        assert_eq!(few.len(), 20);
        // Les plus proches d'abord : tout reste près du clic.
        assert!(few.iter().all(|p| p.x.abs() + p.y.abs() <= 5));
    }

    #[test]
    fn modes_cycle_and_have_short_names() {
        let mut mode = ChiselMode::Single;
        for expected in ChiselMode::ALL {
            assert_eq!(mode, expected);
            assert_eq!(ChiselMode::from_short_name(mode.short_name()), Some(mode));
            mode = mode.next();
        }
        assert_eq!(mode, ChiselMode::Single);
    }

    #[test]
    fn groups_are_merged_cycled_and_checked() {
        let registry = BlockRegistry::builtin();
        let id = |key: &str| registry.id(key).unwrap();
        let mut groups = ChiselGroups::default();
        groups
            .add_source(
                "a",
                r#"(groups: [(id: "stone", name: "Pierre", blocks: ["core:stone", "core:chalk"])])"#,
                "a",
                &registry,
            )
            .unwrap();
        // Un second mod complète la famille, sans la renommer.
        groups
            .add_source(
                "b",
                r#"(groups: [(id: "a:stone", blocks: ["core:granite"])])"#,
                "b",
                &registry,
            )
            .unwrap();
        assert_eq!(groups.len(), 1);
        assert_eq!(groups.get("a:stone").unwrap().blocks.len(), 3);
        let stone = id("core:stone");
        assert_eq!(groups.cycle(stone, 1), Some(id("core:chalk")));
        assert_eq!(groups.cycle(stone, -1), Some(id("core:granite")));
        assert_eq!(groups.cycle(id("core:granite"), 1), Some(stone));
        assert_eq!(groups.cycle(id("core:dirt"), 1), None);
    }

    #[test]
    fn a_bad_family_is_refused_with_a_reason() {
        let registry = BlockRegistry::builtin();
        let refused = |blocks: &str| {
            let source = format!(r#"(groups: [(id: "g", name: "G", blocks: [{blocks}])])"#);
            ChiselGroups::default()
                .add_source("a", &source, "essai", &registry)
                .unwrap_err()
                .to_string()
        };
        assert!(refused(r#""core:nope""#).contains("inconnu"));
        assert!(refused(r#""core:water""#).contains("refusé"));
        assert!(refused(r#""core:grass""#).contains("refusé"));
        assert!(refused(r#""core:stone", "core:stone""#).contains("deux fois"));
        let nameless = ChiselGroups::default().add_source(
            "a",
            r#"(groups: [(id: "g", blocks: ["core:stone"])])"#,
            "essai",
            &registry,
        );
        assert!(nameless.unwrap_err().to_string().contains("nom"));
    }
}
