//! Modifier une structure détachée : ce qui a changé (pour n'envoyer que cela sur le réseau), la
//! découpe en morceaux quand on la scie, ses chevilles et son ancre.

use std::collections::VecDeque;

use glam::{IVec3, Vec3};
use rustc_hash::FxHashSet as HashSet;

use crate::block::BlockId;
use crate::chunk::{BlockEntity, WireError};
use crate::grid::{BlockAccess as _, GridId};
use crate::motion::air::Flight;
use crate::motion::pegs::{Peg, between, other_end};
use crate::motion::subgrid::{SubGrid, SubGrids};
use crate::tech::circuits::FACINGS;
use crate::world::World;

/// Combien de changements une structure retient ; au-delà, elle repart entière sur le réseau.
const JOURNAL: usize = 256;
/// La longueur de la chaîne d'une ancre : le sol doit être à cette distance au plus.
pub const ANCHOR_REACH: i32 = 32;

/// Les dernières cases changées, avec la révision que chaque changement a donnée.
#[derive(Debug, Clone, Default)]
pub(super) struct Journal {
    entries: VecDeque<(u64, IVec3)>,
    /// Depuis cette révision, rien ne manque.
    floor: u64,
}

impl Journal {
    pub(super) fn starting_at(revision: u64) -> Self {
        Self {
            entries: VecDeque::new(),
            floor: revision,
        }
    }

    pub(super) fn note(&mut self, revision: u64, cell: IVec3) {
        self.entries.push_back((revision, cell));
        while self.entries.len() > JOURNAL {
            if let Some((dropped, _)) = self.entries.pop_front() {
                self.floor = dropped;
            }
        }
    }
}

/// Une case telle qu'elle passe sur le réseau : sa place, son bloc, son état.
type WireCell = (IVec3, u16, Option<BlockEntity>);

impl SubGrid {
    /// Les cases bâties sur le dessus de `pivot` et reliées entre elles. `None` : il n'y en a pas,
    /// ou elles touchent aussi le reste de la structure.
    pub(crate) fn arm_above(&self, pivot: IVec3) -> Option<Vec<IVec3>> {
        let foot = pivot + IVec3::Y;
        if self.block(foot).is_air() {
            return None;
        }
        let mut arm = vec![foot];
        let mut seen: HashSet<IVec3> = [foot].into_iter().collect();
        let mut next = 0;
        while next < arm.len() {
            let cell = arm[next];
            next += 1;
            for step in [
                IVec3::X,
                IVec3::NEG_X,
                IVec3::Y,
                IVec3::NEG_Y,
                IVec3::Z,
                IVec3::NEG_Z,
            ] {
                let beside = cell + step;
                if beside == pivot || self.block(beside).is_air() || !seen.insert(beside) {
                    continue;
                }
                // Le bras contourne le pivot et rejoint la structure : il ne peut pas tourner.
                if beside.y <= pivot.y {
                    return None;
                }
                arm.push(beside);
            }
        }
        arm.sort_by_key(|c| c.to_array());
        Some(arm)
    }

    /// Les cases changées depuis la révision `since` ; `None` si la structure ne s'en souvient
    /// plus.
    pub fn changed_since(&self, since: u64) -> Option<Vec<IVec3>> {
        if since < self.journal.floor || since > self.revision {
            return None;
        }
        let mut seen: HashSet<IVec3> = HashSet::default();
        Some(
            self.journal
                .entries
                .iter()
                .filter(|(revision, cell)| *revision > since && seen.insert(*cell))
                .map(|(_, cell)| *cell)
                .collect(),
        )
    }

    /// Les octets de ces cases telles qu'elles sont, avec la révision atteinte.
    pub fn patch(&self, cells: &[IVec3]) -> Vec<u8> {
        let cells: Vec<WireCell> = cells
            .iter()
            .map(|&c| (c, self.block(c).0, self.block_entity(c).cloned()))
            .collect();
        postcard::to_allocvec(&(self.revision, cells)).expect("des cases se sérialisent toujours")
    }

    /// Applique les cases reçues du réseau à la copie d'une structure.
    pub fn apply_patch(&mut self, bytes: &[u8]) -> Result<(), WireError> {
        let (revision, cells): (u64, Vec<WireCell>) =
            postcard::from_bytes(bytes).map_err(|e| WireError(e.to_string()))?;
        let known = self.registry().len();
        if cells
            .iter()
            .any(|(_, block, _)| usize::from(*block) >= known)
        {
            return Err(WireError("bloc inconnu dans une structure".to_string()));
        }
        for (cell, block, entity) in cells {
            self.put(cell, BlockId(block), entity);
        }
        self.revision = revision;
        self.journal = Journal::starting_at(revision);
        Ok(())
    }

    /// Range une case telle quelle, sans les règles de la pose (l'autre moitié d'une porte).
    fn put(&mut self, cell: IVec3, block: BlockId, entity: Option<BlockEntity>) {
        self.world.set_block(cell, block);
        let (chunk, [x, y, z]) = World::split(cell);
        self.world
            .chunk_mut(chunk)
            .set_block_entity(x, y, z, entity);
        self.touch(cell, block);
    }

    /// Le centre de masse, en coordonnées locales.
    pub fn mass_center(&self) -> Vec3 {
        let (mut sum, mut total) = (Vec3::ZERO, 0.0);
        for &cell in &self.cells {
            let mass = self.registry().def(self.block(cell)).mass;
            sum += (cell.as_vec3() + Vec3::splat(0.5)) * mass;
            total += mass;
        }
        if total > 0.0 { sum / total } else { self.pivot }
    }

    /// Les morceaux qui ne se touchent plus par aucune face, le plus gros d'abord.
    pub fn components(&self) -> Vec<Vec<IVec3>> {
        let mut cells: Vec<IVec3> = self.cells.iter().copied().collect();
        cells.sort_by_key(|c| c.to_array());
        let mut seen: HashSet<IVec3> = HashSet::default();
        let mut parts = Vec::new();
        for seed in cells {
            if !seen.insert(seed) {
                continue;
            }
            let mut part = vec![seed];
            let mut next = 0;
            while next < part.len() {
                let cell = part[next];
                next += 1;
                for d in FACINGS {
                    let n = cell + d;
                    if self.cells.contains(&n) && seen.insert(n) {
                        part.push(n);
                    }
                }
            }
            parts.push(part);
        }
        // Tri stable : à taille égale, l'ordre des cases décide.
        parts.sort_by_key(|part| std::cmp::Reverse(part.len()));
        parts
    }

    /// Les chevilles de la structure, en coordonnées locales.
    pub fn pegs(&self) -> &[Peg] {
        &self.pegs
    }

    /// Cheville deux cases voisines.
    pub fn peg(&mut self, a: IVec3, b: IVec3) {
        if let Some(peg) = between(a, b)
            && !self.pegs.contains(&peg)
        {
            self.pegs.push(peg);
        }
    }

    /// Le bloc de cette case a été remplacé : ses chevilles et son ancre partent avec lui.
    pub(super) fn unfasten(&mut self, cell: IVec3) {
        self.pegs
            .retain(|&peg| peg.0 != cell && other_end(peg) != cell);
        if self.anchor == Some(cell) {
            self.anchor = None;
        }
    }

    /// La case de l'ancre jetée, s'il y en a une.
    pub fn anchor(&self) -> Option<IVec3> {
        self.anchor
    }

    /// Jette l'ancre en `cell` (la structure s'immobilise là où elle est) ou la relève.
    pub fn set_anchor(&mut self, cell: Option<IVec3>) {
        self.anchor = cell;
        if cell.is_some() {
            self.velocity = Vec3::ZERO;
            self.yaw_rate = 0.0;
            self.tumble = glam::Vec2::ZERO;
        }
    }

    /// À combien de blocs sous cette case se trouve le sol, si la chaîne d'une ancre l'atteint.
    pub fn anchor_depth(&self, ground: &World, cell: IVec3) -> Option<i32> {
        let from = self.cell_center_in_world(cell);
        (0..=ANCHOR_REACH)
            .find(|&down| ground.is_solid((from - Vec3::Y * down as f32).floor().as_ivec3()))
    }

    /// Remet le pivot au milieu des blocs sans que la structure bouge dans le monde.
    fn recenter_in_place(&mut self) {
        let mut moved = self.clone();
        moved.recenter();
        self.position = self.to_world(moved.pivot);
        self.pivot = moved.pivot;
    }
}

impl SubGrids {
    /// Une structure neuve faite des cases `part` de `whole`, avec son attitude et la vitesse
    /// qu'avait cet endroit. `whole` n'est pas touchée.
    fn piece_of(&mut self, whole: &SubGrid, part: &[IVec3]) -> GridId {
        let center = whole.to_world(whole.mass_center());
        // La rotation dans le monde (le lacet du jeu tourne à l'envers autour de +Y).
        let spin = Vec3::new(whole.tumble.x, -whole.yaw_rate, whole.tumble.y);
        let velocity_of = |grid: &SubGrid| {
            whole.velocity + spin.cross(grid.to_world(grid.mass_center()) - center)
        };
        let new = self.create();
        let mut piece = self.remove(new).expect("grille créée");
        piece.position = whole.position;
        piece.pivot = whole.pivot;
        piece.yaw = whole.yaw;
        piece.axis = whole.axis;
        piece.tilt = whole.tilt;
        piece.yaw_rate = whole.yaw_rate;
        piece.tumble = whole.tumble;
        // Le combustible reste au plus gros morceau.
        piece.flight = Flight {
            fuel: 0.0,
            ..whole.flight
        };
        let inside: HashSet<IVec3> = part.iter().copied().collect();
        for &c in part {
            piece.put(c, whole.block(c), whole.block_entity(c).cloned());
        }
        for &peg in &whole.pegs {
            if inside.contains(&peg.0) && inside.contains(&other_end(peg)) {
                piece.pegs.push(peg);
            }
        }
        piece.velocity = velocity_of(&piece);
        if whole.anchor.is_some_and(|a| inside.contains(&a)) {
            piece.set_anchor(whole.anchor);
        } else if whole.anchor.is_some() {
            piece.velocity = Vec3::ZERO;
        }
        piece.recenter_in_place();
        self.insert(piece);
        new
    }

    /// Détache les cases `part` de la structure `id` en une structure à part, au même endroit.
    pub(crate) fn carve(&mut self, id: GridId, part: &[IVec3]) -> Option<GridId> {
        let whole = {
            let grid = self.get(id)?.borrow();
            if grid.drive.is_some() || grid.rail.is_some() {
                return None;
            }
            grid.clone()
        };
        let new = self.piece_of(&whole, part);
        self.links.follow(id, part, new);
        let mut kept = self.get(id)?.borrow_mut();
        for &c in part {
            kept.unfasten(c);
            kept.put(c, BlockId::AIR, None);
        }
        Some(new)
    }

    /// Sépare en autant de structures les morceaux d'un vaisseau qui ne se touchent plus. Le plus
    /// gros garde son numéro et son pivot ; les autres sont rendus, avec le même penchant et la
    /// vitesse qu'avait leur endroit. Une structure entraînée ou une voiture ne se découpe pas.
    pub fn split(&mut self, id: GridId) -> Vec<GridId> {
        let Some(cell) = self.get(id) else {
            return Vec::new();
        };
        let (parts, whole) = {
            let grid = cell.borrow();
            if grid.drive.is_some() || grid.rail.is_some() {
                return Vec::new();
            }
            let parts = grid.components();
            if parts.len() < 2 {
                return Vec::new();
            }
            (parts, grid.clone())
        };
        let center = whole.to_world(whole.mass_center());
        // La rotation dans le monde (le lacet du jeu tourne à l'envers autour de +Y).
        let spin = Vec3::new(whole.tumble.x, -whole.yaw_rate, whole.tumble.y);
        let velocity_of = |grid: &SubGrid| {
            whole.velocity + spin.cross(grid.to_world(grid.mass_center()) - center)
        };
        let mut pieces = Vec::new();
        for part in &parts[1..] {
            let new = self.piece_of(&whole, part);
            self.links.follow(id, part, new);
            pieces.push(new);
        }
        let mut kept = self.get(id).expect("gardée").borrow_mut();
        for &c in parts[1..].iter().flatten() {
            kept.unfasten(c);
            kept.put(c, BlockId::AIR, None);
        }
        if kept.anchor.is_none() {
            kept.velocity = velocity_of(&kept);
        }
        drop(kept);
        pieces
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::motion::subgrid::tests::registry;

    /// Un pont de `length` planches le long de x, en l'air.
    fn plank_bridge(length: i32) -> (SubGrids, GridId) {
        let registry = registry();
        let planks = registry.id("core:oak_planks").unwrap();
        let mut grids = SubGrids::new(registry);
        let id = grids.create();
        {
            let mut grid = grids.get(id).unwrap().borrow_mut();
            for x in 0..length {
                grid.set_block(IVec3::new(x, 0, 0), planks);
            }
            grid.recenter();
            grid.position = Vec3::new(10.0, 80.0, 3.0);
        }
        (grids, id)
    }

    #[test]
    fn a_copy_catches_up_with_only_the_changed_cells() {
        let (grids, id) = plank_bridge(5);
        let mut grid = grids.get(id).unwrap().borrow_mut();
        let mut copy = grid.clone();
        let known = grid.revision();
        grid.set_block(IVec3::new(2, 0, 0), BlockId::AIR);
        let planks = grid.block(IVec3::ZERO);
        grid.set_block(IVec3::new(0, 1, 0), planks);
        let changed = grid.changed_since(known).unwrap();
        assert_eq!(changed, vec![IVec3::new(2, 0, 0), IVec3::new(0, 1, 0)]);
        copy.apply_patch(&grid.patch(&changed)).unwrap();
        assert_eq!(copy.revision(), grid.revision());
        assert_eq!(copy.len(), grid.len());
        assert!(copy.block(IVec3::new(2, 0, 0)).is_air());
        assert_eq!(copy.block(IVec3::new(0, 1, 0)), planks);
        assert_eq!(grid.changed_since(grid.revision()), Some(Vec::new()));
    }

    #[test]
    fn too_many_changes_are_not_remembered() {
        let (grids, id) = plank_bridge(2);
        let mut grid = grids.get(id).unwrap().borrow_mut();
        let planks = grid.block(IVec3::ZERO);
        let known = grid.revision();
        for y in 1..=JOURNAL as i32 + 1 {
            grid.set_block(IVec3::new(0, y, 0), planks);
        }
        assert_eq!(grid.changed_since(known), None);
        assert!(grid.changed_since(grid.revision() - 1).is_some());
    }

    #[test]
    fn a_sawn_ship_becomes_two_that_stay_where_they_were() {
        let (mut grids, id) = plank_bridge(7);
        let places: Vec<Vec3> = (0..7)
            .map(|x| {
                let grid = grids.get(id).unwrap().borrow();
                grid.cell_center_in_world(IVec3::new(x, 0, 0))
            })
            .collect();
        {
            let mut grid = grids.get(id).unwrap().borrow_mut();
            grid.peg(IVec3::new(5, 0, 0), IVec3::new(6, 0, 0));
            grid.yaw_rate = 1.0;
            grid.set_block(IVec3::new(4, 0, 0), BlockId::AIR);
        }
        let pieces = grids.split(id);
        assert_eq!(pieces.len(), 1);
        let kept = grids.get(id).unwrap().borrow();
        let cut = grids.get(pieces[0]).unwrap().borrow();
        assert_eq!((kept.len(), cut.len()), (4, 2));
        assert_eq!(cut.pegs().len(), 1);
        assert!(kept.pegs().is_empty());
        for x in [0, 3] {
            let now = kept.cell_center_in_world(IVec3::new(x, 0, 0));
            assert!(now.distance(places[x as usize]) < 1e-4);
        }
        for x in [5, 6] {
            let now = cut.cell_center_in_world(IVec3::new(x, 0, 0));
            assert!(now.distance(places[x as usize]) < 1e-4, "{now}");
        }
        // Elle tournait : les deux bouts s'écartent en sens opposés.
        assert!(
            kept.velocity.z * cut.velocity.z < 0.0,
            "{} {}",
            kept.velocity,
            cut.velocity
        );
    }

    #[test]
    fn replacing_a_block_takes_its_pegs_and_anchor_with_it() {
        let (grids, id) = plank_bridge(3);
        let mut grid = grids.get(id).unwrap().borrow_mut();
        grid.peg(IVec3::ZERO, IVec3::X);
        grid.velocity = Vec3::X;
        grid.set_anchor(Some(IVec3::X));
        assert_eq!(grid.velocity, Vec3::ZERO);
        grid.set_block(IVec3::X, BlockId::AIR);
        assert!(grid.pegs().is_empty());
        assert_eq!(grid.anchor(), None);
    }
}
