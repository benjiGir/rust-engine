//! Les chevilles d'assemblage : ce qui lie deux blocs voisins pour qu'un vérin ou un pivot les
//! emporte ensemble. Sans cheville, une structure ne prend que le bloc que pousse l'actionneur :
//! la maison ne part jamais avec la porte.
//!
//! Une cheville n'appartient à aucun des deux blocs : elle est rangée à part (`pegs.bin`), et
//! disparaît quand un joueur ou une machine change l'un d'eux.

use std::path::Path;

use anyhow::{Context as _, Result};
use glam::IVec3;
use rustc_hash::FxHashSet as HashSet;

use crate::block::BlockId;
use crate::motion::track::TRACK;
use crate::registry::BlockRegistry;
use crate::streaming::ChunkStreamer;
use crate::tech::circuits::FACINGS;
use crate::world::World;

/// Une cheville : une case et l'axe (0 = x, 1 = y, 2 = z) vers sa voisine du côté positif.
pub type Peg = (IVec3, u8);

/// Au plus tant de cases dans la boîte qu'on cheville d'un coup.
pub const MAX_PEG_BOX: i64 = 4_096;

const FILE: &str = "pegs.bin";

/// La cheville entre deux cases, si elles se touchent par une face.
pub fn between(a: IVec3, b: IVec3) -> Option<Peg> {
    let delta = b - a;
    let axis = (0..3).find(|&i| delta == axis_unit(i) || delta == -axis_unit(i))?;
    Some((a.min(b), axis as u8))
}

fn axis_unit(axis: usize) -> IVec3 {
    let mut v = IVec3::ZERO;
    v[axis] = 1;
    v
}

/// L'autre bout d'une cheville.
pub fn other_end((cell, axis): Peg) -> IVec3 {
    cell + axis_unit(usize::from(axis) % 3)
}

/// Un bloc qu'on peut cheviller et emporter : ni l'air, ni un liquide, ni l'incassable, ni une
/// grande voie (ses liaisons ne la suivraient pas).
pub fn movable(registry: &BlockRegistry, block: BlockId) -> bool {
    let def = registry.def(block);
    !block.is_air() && !def.liquid && def.hardness >= 0.0 && def.behavior.as_deref() != Some(TRACK)
}

/// Ce qu'a fait une boîte de chevilles.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PegChange {
    Added(usize),
    /// Tout était déjà chevillé : tout a été retiré.
    Removed(usize),
    /// La boîte ne contient aucune paire de blocs voisins.
    Nothing,
    /// La boîte est trop grande, ou hors du monde chargé.
    Refused,
}

/// Les chevilles d'un monde.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Pegs {
    set: HashSet<Peg>,
}

impl Pegs {
    pub fn len(&self) -> usize {
        self.set.len()
    }

    pub fn is_empty(&self) -> bool {
        self.set.is_empty()
    }

    /// Les chevilles, dans un ordre quelconque.
    pub fn iter(&self) -> impl Iterator<Item = Peg> + '_ {
        self.set.iter().copied()
    }

    pub fn insert(&mut self, peg: Peg) -> bool {
        self.set.insert(peg)
    }

    pub fn linked(&self, a: IVec3, b: IVec3) -> bool {
        between(a, b).is_some_and(|peg| self.set.contains(&peg))
    }

    /// Les voisines chevillées à cette case.
    pub fn neighbours(&self, cell: IVec3) -> impl Iterator<Item = IVec3> + '_ {
        FACINGS
            .iter()
            .map(move |&d| cell + d)
            .filter(move |&n| self.linked(cell, n))
    }

    /// Retire toutes les chevilles d'une case (son bloc a changé). `true` s'il y en avait.
    pub fn remove_cell(&mut self, cell: IVec3) -> bool {
        if self.set.is_empty() {
            return false;
        }
        let before = self.set.len();
        for d in FACINGS {
            if let Some(peg) = between(cell, cell + d) {
                self.set.remove(&peg);
            }
        }
        self.set.len() != before
    }

    /// Détache les chevilles d'un groupe de cases qui s'en va : celles qui lient deux cases du
    /// groupe sont rendues, celles qui en sortent sont perdues.
    pub fn take_group(&mut self, cells: &HashSet<IVec3>) -> Vec<Peg> {
        let mut inside = Vec::new();
        for &cell in cells {
            for axis in 0..3 {
                let peg = (cell, axis);
                if cells.contains(&other_end(peg)) && self.set.contains(&peg) {
                    inside.push(peg);
                }
            }
        }
        for &cell in cells {
            self.remove_cell(cell);
        }
        inside.sort_by_key(|(c, axis)| (c.to_array(), *axis));
        inside
    }

    /// Cheville toutes les paires de blocs voisins de la boîte de coins `a` et `b` ; si elles le
    /// sont déjà toutes, les retire.
    pub fn peg_box(&mut self, streamer: &ChunkStreamer, a: IVec3, b: IVec3) -> PegChange {
        let (low, high) = (a.min(b), a.max(b));
        let size = (high - low).as_i64vec3() + 1;
        if size.x * size.y * size.z > MAX_PEG_BOX {
            return PegChange::Refused;
        }
        let registry = streamer.world().registry();
        let mut pairs = Vec::new();
        for x in low.x..=high.x {
            for y in low.y..=high.y {
                for z in low.z..=high.z {
                    let cell = IVec3::new(x, y, z);
                    if !streamer.is_generated(World::split(cell).0) {
                        return PegChange::Refused;
                    }
                    if !movable(registry, streamer.world().block(cell)) {
                        continue;
                    }
                    for axis in 0..3 {
                        let other = other_end((cell, axis));
                        if other.cmple(high).all()
                            && movable(registry, streamer.world().block(other))
                        {
                            pairs.push((cell, axis));
                        }
                    }
                }
            }
        }
        if pairs.is_empty() {
            return PegChange::Nothing;
        }
        let added = pairs.iter().filter(|&&p| self.set.insert(p)).count();
        if added > 0 {
            return PegChange::Added(added);
        }
        for peg in &pairs {
            self.set.remove(peg);
        }
        PegChange::Removed(pairs.len())
    }

    /// Écrit `dir/pegs.bin` (le fichier disparaît s'il n'y a plus de cheville).
    pub fn save(&self, dir: &Path) -> Result<()> {
        let path = dir.join(FILE);
        if self.set.is_empty() {
            if path.exists() {
                std::fs::remove_file(&path)?;
            }
            return Ok(());
        }
        let mut list: Vec<([i32; 3], u8)> = self
            .set
            .iter()
            .map(|(c, axis)| (c.to_array(), *axis))
            .collect();
        list.sort_unstable();
        let bytes = postcard::to_allocvec(&list).context("encodage des chevilles")?;
        crate::save::write_atomic(&path, &bytes)
    }

    /// Relit les chevilles d'un monde (aucune si le fichier n'existe pas).
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes =
            std::fs::read(&path).with_context(|| format!("lecture de {}", path.display()))?;
        let list: Vec<([i32; 3], u8)> =
            postcard::from_bytes(&bytes).context("décodage des chevilles")?;
        Ok(Self {
            set: list
                .into_iter()
                .map(|(c, axis)| (IVec3::from_array(c), axis))
                .collect(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::machines::tests::loaded_streamer;

    #[test]
    fn a_peg_joins_two_touching_cells_whichever_way_they_are_given() {
        let a = IVec3::new(3, 70, -2);
        assert_eq!(between(a, a + IVec3::X), Some((a, 0)));
        assert_eq!(between(a + IVec3::X, a), Some((a, 0)));
        assert_eq!(between(a, a - IVec3::Y), Some((a - IVec3::Y, 1)));
        assert_eq!(between(a, a + IVec3::new(1, 1, 0)), None);
        assert_eq!(between(a, a), None);
    }

    #[test]
    fn a_box_pegs_its_blocks_then_takes_the_pegs_back_and_ignores_air() {
        let s = loaded_streamer();
        let origin = IVec3::new(4, 110, 4);
        let planks = s.borrow().world().registry().id("core:oak_planks").unwrap();
        for p in [origin, origin + IVec3::X, origin + IVec3::new(1, 1, 0)] {
            s.borrow_mut().set_block(p, planks);
        }
        let mut pegs = Pegs::default();
        let far = origin + IVec3::new(1, 1, 0);
        let change = pegs.peg_box(&s.borrow(), origin, far);
        assert_eq!(change, PegChange::Added(2), "l'air n'a pas de cheville");
        assert!(pegs.linked(origin, origin + IVec3::X));
        assert!(pegs.linked(far, origin + IVec3::X));
        assert_eq!(
            pegs.peg_box(&s.borrow(), far, origin),
            PegChange::Removed(2)
        );
        assert!(pegs.is_empty());
        assert_eq!(
            pegs.peg_box(&s.borrow(), origin, origin),
            PegChange::Nothing
        );
        assert_eq!(
            pegs.peg_box(&s.borrow(), origin, origin + IVec3::splat(40)),
            PegChange::Refused
        );
    }

    #[test]
    fn a_group_keeps_its_inner_pegs_and_loses_the_others_and_they_are_saved() {
        let mut pegs = Pegs::default();
        let (a, b, c) = (IVec3::ZERO, IVec3::X, IVec3::X * 2);
        pegs.insert(between(a, b).unwrap());
        pegs.insert(between(b, c).unwrap());
        let dir = std::env::temp_dir().join(format!("voxel-pegs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        pegs.save(&dir).unwrap();
        assert_eq!(Pegs::load(&dir).unwrap(), pegs);
        let group: HashSet<IVec3> = [a, b].into_iter().collect();
        assert_eq!(pegs.take_group(&group), vec![(a, 0)]);
        assert!(
            pegs.is_empty(),
            "la cheville qui sortait du groupe est perdue"
        );
        pegs.save(&dir).unwrap();
        assert!(!dir.join(FILE).exists());
        let _ = std::fs::remove_dir_all(dir);
    }
}
