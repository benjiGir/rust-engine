//! La mine abandonnée des mondes v4 : une entrée posée sur un sol plat, une rampe qui
//! s'enfonce **sous** le terrain, un couloir étayé et deux branches.
//!
//! La mine d'origine (`Builder::mine`) partait dans une direction tirée au hasard sans
//! regarder le relief : sur une falaise, ses cadres de bois restaient suspendus dans le
//! vide. Ici la direction se choisit d'après le terrain, un site sans bonne direction est
//! abandonné, et un cadre n'est posé que s'il y a de la terre au-dessus de lui.

use glam::IVec3;

use super::{Builder, TerrainGenerator};
use crate::LAVA_LEVEL;
use crate::block::BlockId;
use crate::worldgen::generator::SEA_LEVEL;

/// De combien la rampe descend.
const DROP: i32 = 24;
/// La longueur du couloir principal, après la rampe.
const LENGTH: i32 = 26;
/// Les branches : (distance depuis le bas de la rampe, côté).
const BRANCHES: [(i32, i32); 2] = [(9, 1), (18, -1)];
/// La longueur d'une branche.
const BRANCH: i32 = 11;
/// Un pas sur combien est examiné quand on choisit la direction.
const SAMPLE: usize = 3;

/// Le tracé d'une mine : sa direction (en quarts de tour) et ses hauteurs.
#[derive(Debug, Clone, Copy)]
pub(super) struct MineRoute {
    x: i32,
    z: i32,
    turn: u32,
    entrance_y: i32,
    depth_y: i32,
}

impl MineRoute {
    /// La position (x, z) à `along` blocs de l'entrée et `side` blocs de côté.
    fn column(&self, along: i32, side: i32) -> (i32, i32) {
        let (dx, dz) = match self.turn % 4 {
            0 => (along, side),
            1 => (-side, along),
            2 => (-along, -side),
            _ => (side, -along),
        };
        (self.x + dx, self.z + dz)
    }

    fn at(&self, along: i32, y: i32, side: i32) -> IVec3 {
        let (x, z) = self.column(along, side);
        IVec3::new(x, y, z)
    }

    /// La longueur de la rampe (un bloc de descente par bloc avancé).
    fn ramp(&self) -> i32 {
        self.entrance_y - self.depth_y
    }

    /// Le sol à `along` blocs de l'entrée.
    fn floor(&self, along: i32) -> i32 {
        self.entrance_y - along.min(self.ramp())
    }

    /// Ce terrain convient-il à ce tracé ? Si oui, une note : plus la rampe entre dans un
    /// relief qui monte, meilleure elle est.
    fn score(&self, height: &mut impl FnMut(i32, i32) -> i32) -> Option<i32> {
        let mut h = |along, side| {
            let (x, z) = self.column(along, side);
            height(x, z)
        };
        // L'entrée : un sol à peu près plat, hors de l'eau.
        for along in -1..=2 {
            for side in -2..=2 {
                let ground = h(along, side);
                if ground < SEA_LEVEL || (ground - self.entrance_y).abs() > 1 + along.max(0) {
                    return None;
                }
            }
        }
        // La rampe : le terrain ne tombe jamais plus vite qu'elle.
        let ramp = self.ramp();
        let mut score = 0;
        for along in (3..=ramp).step_by(SAMPLE).chain([ramp]) {
            for side in [-3, 0, 3] {
                let ground = h(along, side);
                if ground < SEA_LEVEL || ground < self.floor(along) + 2 {
                    return None;
                }
                score += ground - self.entrance_y;
            }
        }
        // Le couloir et ses branches restent bien sous terre.
        let covered = self.depth_y + 8;
        let corridor = (ramp + 1..=ramp + LENGTH)
            .step_by(SAMPLE)
            .chain([ramp + LENGTH + 2])
            .flat_map(|along| [-3, 0, 3].map(|side| (along, side)));
        let branches = BRANCHES
            .iter()
            .flat_map(|&(start, side)| [4, 8, BRANCH + 2].map(|step| (ramp + start, side * step)));
        for (along, side) in corridor.chain(branches) {
            if h(along, side) < covered {
                return None;
            }
        }
        Some(score)
    }

    /// Quelques points du tracé, pour savoir s'il passe sous un village.
    fn footprint(&self) -> Vec<(i32, i32)> {
        let ramp = self.ramp();
        (0..=ramp + LENGTH)
            .step_by(8)
            .chain([ramp + LENGTH])
            .map(|along| self.column(along, 0))
            .chain(
                BRANCHES
                    .iter()
                    .map(|&(start, side)| self.column(ramp + start, side * BRANCH)),
            )
            .collect()
    }
}

impl TerrainGenerator {
    /// Le tracé de la mine en (x, z), ou `None` si aucune direction ne convient.
    pub(super) fn mine_route(&self, x: i32, z: i32) -> Option<MineRoute> {
        let entrance_y = self.column(x, z).height;
        let depth_y = (entrance_y - DROP).max(LAVA_LEVEL + 8);
        if entrance_y - depth_y < 6 {
            return None;
        }
        let mut height = |x, z| self.column(x, z).height;
        let (_, route) = (0..4)
            .filter_map(|turn| {
                let route = MineRoute {
                    x,
                    z,
                    turn,
                    entrance_y,
                    depth_y,
                };
                route.score(&mut height).map(|score| (score, route))
            })
            .max_by_key(|&(score, _)| score)?;
        (!self.near_village(&route.footprint(), 4)).then_some(route)
    }
}

impl Builder<'_> {
    /// La mine abandonnée des mondes v4.
    pub(super) fn mine_v4(&mut self, x: i32, z: i32) {
        let Some(route) = self.world.mine_route(x, z) else {
            return;
        };
        let (ramp, depth_y) = (route.ramp(), route.depth_y);
        let end = ramp + LENGTH;
        // Les galeries : (distance, côté, sol) de chaque colonne creusée.
        let mut cells: Vec<(i32, i32, i32)> = Vec::new();
        for along in 0..=end {
            cells.extend((-2..=2).map(|side| (along, side, route.floor(along))));
        }
        for (start, side) in BRANCHES {
            for step in 3..=BRANCH {
                cells.extend((-1..=1).map(|w| (ramp + start + w, side * step, depth_y)));
            }
        }
        // 1. Une gaine de roche : une grotte qui croise la mine est comblée autour d'elle.
        // Elle s'arrête sous la surface, et passe avant tout le creusement.
        if self.world.encases_buried_structures() {
            let stone = self.id("core:stone");
            for &(along, side, floor) in &cells {
                for margin in -2..=2 {
                    let p = route.at(along, floor, side + margin);
                    let top = (floor + 5).min(self.height(p.x, p.z) - 3);
                    for y in floor - 2..=top {
                        self.put(IVec3::new(p.x, y, p.z), stone);
                    }
                }
            }
        }
        // 2. Le creusement : un sol continu et trois blocs de vide.
        let gravel = self.id("core:gravel");
        for &(along, side, floor) in &cells {
            self.put(route.at(along, floor, side), gravel);
            for dy in 1..=3 {
                self.air(route.at(along, floor + dy, side));
            }
        }
        // 3. Les cadres de bois, seulement là où le terrain les recouvre.
        let (planks, torch) = (self.id("core:oak_planks"), self.id("core:torch"));
        let at = |along: i32, y: i32, side: i32| route.at(along, y, side);
        for along in (4..=end).step_by(4) {
            let floor = route.floor(along);
            if self.covered(&route, along, floor + 3) {
                self.support(&at, along, floor, planks, torch);
            }
        }
        // 4. Du minerai dans les parois du couloir.
        let ores = [
            self.id("core:coal_ore"),
            self.id("core:iron_ore"),
            self.id("core:copper_ore"),
        ];
        for along in ramp + 1..=end {
            if self.rng.next_f32() < 0.12 {
                let side = if self.rng.next_f32() < 0.5 { -3 } else { 3 };
                let ore: BlockId = ores[self.rng.below(3) as usize];
                let dy = 1 + self.rng.below(3) as i32;
                self.put(at(along, depth_y + dy, side), ore);
            }
        }
        // 5. L'entrée : un portique en rondins, les pieds sur le sol, deux torches dessus.
        let log = self.id("core:oak_log");
        let top = route.entrance_y + 4;
        for side in [-3, 3] {
            let foot = route.at(0, 0, side);
            let ground = self.height(foot.x, foot.z);
            for y in ground.min(route.entrance_y) + 1..=top {
                self.put(IVec3::new(foot.x, y, foot.z), log);
            }
            self.put(route.at(0, top + 1, side), torch);
        }
        for side in -2..=2 {
            self.put(route.at(0, top, side), log);
        }
        // 6. Les coffres, au bout du couloir et de chaque branche.
        self.chest(at(end, depth_y + 1, 0));
        for (start, side) in BRANCHES {
            self.chest(at(ramp + start, depth_y + 1, side * BRANCH));
        }
    }

    /// Le terrain recouvre-t-il toute la largeur de la galerie, au-dessus de `y` ?
    fn covered(&mut self, route: &MineRoute, along: i32, y: i32) -> bool {
        (-2..=2).all(|side| {
            let (x, z) = route.column(along, side);
            self.height(x, z) > y
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{StructureKind, StructureSite};
    use super::*;

    fn v4() -> TerrainGenerator {
        TerrainGenerator::new(7)
            .with_version(crate::GenerationVersion::V4)
            .expect("la génération v4")
    }

    fn mines(generator: &TerrainGenerator) -> Vec<StructureSite> {
        generator
            .structure_sites_in((-1500, -1500), (1500, 1500))
            .into_iter()
            .filter(|s| s.kind == StructureKind::Mine)
            .collect()
    }

    #[test]
    fn v4_mines_never_hang_in_the_air() {
        let generator = v4();
        let sites = mines(&generator);
        assert!(sites.len() >= 5, "{} mines", sites.len());
        let planks = generator.registry().id("core:oak_planks").unwrap();
        for site in sites {
            let plan = generator.blueprint(&site).unwrap();
            assert!(plan.chests().len() >= 3);
            for &(p, b) in plan.blocks() {
                if b == planks {
                    let ground = generator.column(p.x, p.z).height;
                    assert!(p.y <= ground, "cadre en l'air en {p} (sol {ground})");
                }
            }
        }
    }

    #[test]
    fn v4_mines_stay_out_of_villages() {
        let generator = v4();
        for site in mines(&generator) {
            let route = generator.mine_route(site.x, site.z).expect("un tracé");
            assert!(!generator.near_village(&route.footprint(), 4));
        }
    }
}
