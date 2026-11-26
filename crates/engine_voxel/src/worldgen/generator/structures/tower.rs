//! Les tours des mondes v4 : celle qu'habite un mage, et la tour abandonnée qui cache sous son
//! sol une cave au coffre piégé.

use std::collections::HashMap;

use anyhow::{Context as _, Result, bail};
use glam::IVec3;
use serde::Deserialize;

use super::{
    Builder, ChestLoot, SEA_LEVEL, Spot, StructureSet, StructureSite, TerrainGenerator,
    qualify_block, scoped,
};
use crate::registry::BlockRegistry;

/// La hauteur d'un étage, plancher compris.
const STOREY: i32 = 5;
/// L'escalier en colimaçon : les cases qui longent le mur, dans l'ordre de la montée.
const RING: [(i32, i32); 32] = [
    (-1, -4),
    (0, -4),
    (1, -4),
    (2, -4),
    (2, -3),
    (3, -3),
    (3, -2),
    (4, -2),
    (4, -1),
    (4, 0),
    (4, 1),
    (4, 2),
    (3, 2),
    (3, 3),
    (2, 3),
    (2, 4),
    (1, 4),
    (0, 4),
    (-1, 4),
    (-2, 4),
    (-2, 3),
    (-3, 3),
    (-3, 2),
    (-4, 2),
    (-4, 1),
    (-4, 0),
    (-4, -1),
    (-4, -2),
    (-3, -2),
    (-3, -3),
    (-2, -3),
    (-2, -4),
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
pub(super) enum TowerStyle {
    /// Habitée : trois étages meublés sous un toit en pointe.
    Mage,
    /// En ruine, au-dessus d'une cave cachée au coffre piégé.
    Abandoned,
}

/// Une tour telle qu'écrite dans `structures.ron`.
#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TowerEntry {
    style: TowerStyle,
    /// La créature qui l'habite (style `Mage`).
    #[serde(default)]
    inhabitant: Option<String>,
    /// Des blocs d'un mod, posés dans le laboratoire (style `Mage`).
    #[serde(default)]
    furniture: Vec<String>,
    /// La table de butin du coffre piégé (style `Abandoned`).
    #[serde(default)]
    treasure: Option<String>,
}

/// Une tour résolue.
#[derive(Debug, Clone)]
pub(super) struct TowerDef {
    style: TowerStyle,
    inhabitant: Option<String>,
    furniture: Vec<crate::block::BlockId>,
    treasure: Option<String>,
}

impl TowerEntry {
    pub(super) fn resolve(
        &self,
        namespace: &str,
        blocks: Option<&BlockRegistry>,
        loot: &HashMap<String, ChestLoot>,
    ) -> Result<TowerDef> {
        let furniture = self
            .furniture
            .iter()
            .map(|name| {
                let key = qualify_block(name, namespace);
                blocks
                    .and_then(|b| b.id(&key))
                    .with_context(|| format!("meuble « {key} » inconnu"))
            })
            .collect::<Result<Vec<_>>>()?;
        let treasure = self.treasure.as_deref().map(|name| scoped(name, namespace));
        if let Some(missing) = treasure.as_ref().filter(|t| !loot.contains_key(*t)) {
            bail!("la table de butin « {missing} » n'existe pas");
        }
        if self.style == TowerStyle::Abandoned && treasure.is_none() {
            bail!("une tour abandonnée a besoin d'un `treasure`");
        }
        Ok(TowerDef {
            style: self.style,
            inhabitant: self
                .inhabitant
                .as_deref()
                .map(|name| qualify_block(name, namespace)),
            furniture,
            treasure,
        })
    }
}

impl TerrainGenerator {
    /// La silhouette de la tour d'un site, pour le terrain lointain : la hauteur de ses murs, et
    /// celle de son toit (0 : en ruine).
    pub(crate) fn tower_silhouette(&self, site: &StructureSite) -> Option<(f32, f32)> {
        let def = self.structures()?.defs.get(site.def)?.tower.as_ref()?;
        Some(match def.style {
            TowerStyle::Mage => (15.0, 15.0),
            TowerStyle::Abandoned => (14.0, 0.0),
        })
    }

    /// Le terrain autour de (x, z) peut-il porter une tour ?
    pub(super) fn tower_ground(&self, x: i32, z: i32, height: i32) -> bool {
        height > SEA_LEVEL + 1
            && [
                (7, 0),
                (-7, 0),
                (0, 7),
                (0, -7),
                (5, 5),
                (-5, 5),
                (5, -5),
                (-5, -5),
            ]
            .iter()
            .all(|&(dx, dz)| {
                let h = self.column(x + dx, z + dz).height;
                h > SEA_LEVEL && (h - height).abs() <= 5
            })
    }
}

/// Les cases à moins de `radius` de l'axe, avec leur distance.
fn disk(radius: f32) -> impl Iterator<Item = (i32, i32, f32)> {
    let reach = radius.ceil() as i32;
    (-reach..=reach)
        .flat_map(move |dz| (-reach..=reach).map(move |dx| (dx, dz, (dx as f32).hypot(dz as f32))))
        .filter(move |&(_, _, distance)| distance <= radius)
}

/// L'intérieur et le mur d'une tour.
const INSIDE: f32 = 4.5;
const OUTSIDE: f32 = 5.5;

fn wall() -> impl Iterator<Item = (i32, i32)> {
    disk(OUTSIDE)
        .filter(|&(_, _, distance)| distance > INSIDE)
        .map(|(dx, dz, _)| (dx, dz))
}

/// La case de rang `step` de l'escalier qui part de l'étage `storey`.
fn ring(storey: i32, step: i32) -> (i32, i32) {
    RING[(10 + 8 * storey + step).rem_euclid(RING.len() as i32) as usize]
}

impl Builder<'_> {
    pub(super) fn tower(&mut self, x: i32, z: i32, def: &TowerDef, set: &StructureSet) {
        let y = self.height(x, z) + 1;
        let base = IVec3::new(x, y, z);
        match def.style {
            TowerStyle::Mage => self.mage_tower(base, def),
            TowerStyle::Abandoned => {
                self.abandoned_tower(base);
                let table = def.treasure.as_deref().and_then(|name| set.loot.get(name));
                if let Some(table) = table {
                    self.hidden_cellar(base, table);
                }
            }
        }
    }

    /// Le sol de la tour, son soubassement, et la place nette autour et au-dessus.
    fn tower_footing(&mut self, base: IVec3, height: i32, floor: &str) {
        for (dx, dz, distance) in disk(OUTSIDE + 1.5) {
            let (x, z) = (base.x + dx, base.z + dz);
            let ground = self.height(x, z);
            if distance <= OUTSIDE {
                for y in (ground + 1).max(base.y - 10)..base.y - 1 {
                    self.set(IVec3::new(x, y, z), "core:cobblestone");
                }
                self.set(IVec3::new(x, base.y - 1, z), floor);
            } else if ground >= base.y {
                self.set(IVec3::new(x, base.y - 1, z), "core:grass");
            }
            for y in base.y..=(base.y + height).max(ground) {
                self.air(IVec3::new(x, y, z));
            }
        }
    }

    /// Le marchepied devant la porte, au sud de l'axe (-z).
    fn tower_step(&mut self, base: IVec3) {
        self.ground(base.x, base.z - 6, base.y - 1, "core:cobblestone", 3);
    }

    /// La volée de marches qui monte de l'étage `storey` au suivant.
    fn spiral(&mut self, base: IVec3, storey: i32, material: &str) {
        let floor = base.y + STOREY * storey;
        for step in 0..STOREY {
            let ((x, z), (px, pz)) = (ring(storey, step), ring(storey, step - 1));
            let p = IVec3::new(base.x + x, floor + step, base.z + z);
            // La haute marche est du côté opposé à celui par où l'on arrive.
            self.stair(p, IVec3::new(x - px, 0, z - pz), material);
        }
    }

    /// La case (dx, dz) du plancher de l'étage `storey` est-elle ouverte sur l'escalier ?
    fn stairwell(storey: i32, dx: i32, dz: i32) -> bool {
        (1..STOREY - 1).any(|step| ring(storey - 1, step) == (dx, dz))
    }

    fn mage_tower(&mut self, base: IVec3, def: &TowerDef) {
        const FLOORS: i32 = 3;
        let eaves = base.y + FLOORS * STOREY;
        self.tower_footing(base, FLOORS * STOREY + 15, "core:spruce_planks");
        for (dx, dz) in wall() {
            for y in base.y - 1..eaves {
                // Un soubassement et un bandeau sombres à chaque étage.
                let band = y < base.y + 1 || (y - base.y).rem_euclid(STOREY) == STOREY - 1;
                let block = if band {
                    "core:deepstone"
                } else {
                    "core:cobblestone"
                };
                self.set(IVec3::new(base.x + dx, y, base.z + dz), block);
            }
        }
        // Les contreforts.
        for (dx, dz) in [(-4, -4), (4, -4), (-4, 4), (4, 4)] {
            let (x, z) = (base.x + dx, base.z + dz);
            let ground = self.height(x, z);
            for y in (ground + 1).max(base.y - 8)..base.y + 3 {
                self.set(IVec3::new(x, y, z), "core:deepstone");
            }
            self.slab(IVec3::new(x, base.y + 3, z), "core:deepstone");
        }
        // Les planchers (le dernier ferme le toit), chacun éclairé par une pierre lumineuse.
        for storey in 1..=FLOORS {
            let y = base.y + storey * STOREY - 1;
            for (dx, dz, _) in disk(INSIDE) {
                if storey == FLOORS || !Self::stairwell(storey, dx, dz) {
                    self.set(
                        IVec3::new(base.x + dx, y, base.z + dz),
                        "core:spruce_planks",
                    );
                }
            }
            self.set(IVec3::new(base.x, y, base.z), "core:glowstone");
        }
        for storey in 0..FLOORS - 1 {
            self.spiral(base, storey, "core:spruce_planks");
        }
        for storey in 0..FLOORS {
            for (dx, dz) in [(5, 0), (-5, 0), (0, 5), (0, -5)] {
                if storey == 0 && dz == -5 {
                    continue;
                }
                for dy in 1..=2 {
                    let y = base.y + storey * STOREY + dy;
                    self.window(IVec3::new(base.x + dx, y, base.z + dz));
                }
            }
        }
        self.tower_step(base);
        self.door(base + IVec3::new(0, 0, -5), IVec3::Z);
        self.slab(base + IVec3::new(0, 2, -6), "core:terracotta_dark");
        self.mage_rooms(base, def);
        self.spire(IVec3::new(base.x, eaves, base.z));
    }

    /// L'entrée, la bibliothèque et le laboratoire.
    fn mage_rooms(&mut self, base: IVec3, def: &TowerDef) {
        let at = |dx: i32, storey: i32, dz: i32| base + IVec3::new(dx, storey * STOREY, dz);
        self.set(at(2, 0, 2), "core:workbench");
        self.top_slab(at(0, 0, 2), "core:spruce_planks");
        self.chest(at(-2, 0, 2));

        for dx in -2..=2 {
            for dy in 0..2 {
                self.set(at(dx, 1, 2) + IVec3::Y * dy, "core:shelf_oak");
            }
        }
        self.top_slab(at(-2, 1, 0), "core:spruce_planks");
        self.chest(at(2, 1, 0));

        for (&block, dx) in def.furniture.iter().zip([0, 1, -1]) {
            self.put(at(dx, 2, 2), block);
        }
        self.set(at(-2, 2, 1), "core:brewing_stand");
        self.set(at(2, 2, 1), "core:enchanting_table");
        self.set(at(2, 2, -1), "core:shelf_oak");
        self.chest(at(-2, 2, -1));
        if let Some(mob) = &def.inhabitant {
            self.bp.spots.push(Spot {
                pos: at(0, 2, 0),
                mob: mob.clone(),
            });
        }
    }

    /// Le toit en pointe, coiffé d'un cristal : un cône qui se resserre d'un demi-bloc par
    /// rang.
    fn spire(&mut self, at: IVec3) {
        const LAYERS: i32 = 11;
        for k in 0..LAYERS {
            let radius = 6.4 - 0.5 * k as f32;
            for (dx, dz, distance) in disk(radius) {
                // Une coque de deux blocs : le grenier reste creux.
                if distance > radius - 1.6 {
                    let p = at + IVec3::new(dx, k, dz);
                    self.set(p, "core:terracotta_dark");
                }
            }
        }
        self.set(at + IVec3::Y * LAYERS, "core:crystal_block");
        self.set(at + IVec3::Y * (LAYERS + 1), "core:glowstone");
        self.set(at + IVec3::Y * (LAYERS + 2), "core:crystal_cluster");
    }

    /// De la vieille pierre, plus ou moins moussue.
    fn old_stone(&mut self) -> &'static str {
        match self.rng.below(5) {
            0 | 1 => "core:mossy_cobblestone",
            2 | 3 => "core:cobblestone",
            _ => "core:stone",
        }
    }

    fn abandoned_tower(&mut self, base: IVec3) {
        self.tower_footing(base, 22, "core:cobblestone");
        // Le pan sud-est s'est effondré.
        let collapsed = |dx: i32, dz: i32| dx > 0 && dz > 0;
        for (dx, dz) in wall() {
            let top = if collapsed(dx, dz) {
                6 + self.rng.below(4) as i32
            } else {
                15 + self.rng.below(5) as i32
            };
            for dy in -1..top {
                // Des trous, de plus en plus hauts.
                if dy > 10 && self.rng.next_f32() < 0.12 {
                    continue;
                }
                let block = self.old_stone();
                self.set(base + IVec3::new(dx, dy, dz), block);
            }
        }
        // Des planchers percés.
        for storey in 1..=3 {
            let missing = if storey == 1 { 0.08 } else { 0.25 };
            for (dx, dz, _) in disk(INSIDE) {
                let gone = (storey > 1 && collapsed(dx, dz)) || self.rng.next_f32() < missing;
                if !gone && !(storey < 3 && Self::stairwell(storey, dx, dz)) {
                    let p = base + IVec3::new(dx, storey * STOREY - 1, dz);
                    self.set(p, "core:spruce_planks");
                }
            }
        }
        for storey in 0..2 {
            self.spiral(base, storey, "core:spruce_planks");
        }
        // L'entrée sans porte, et des meurtrières béantes.
        self.tower_step(base);
        for dy in 0..2 {
            self.air(base + IVec3::new(0, dy, -5));
        }
        for storey in 0..3 {
            for (dx, dz) in [(5, 0), (-5, 0), (0, 5)] {
                for dy in 1..=2 {
                    self.air(base + IVec3::new(dx, storey * STOREY + dy, dz));
                }
            }
        }
        // En bas, les restes d'un atelier ; un tonnelet oublié.
        self.top_slab(base + IVec3::new(0, 0, 2), "core:spruce_planks");
        self.set(base + IVec3::new(2, 0, 2), "core:powder_keg");
        self.set(base + IVec3::new(2, -1, -1), "core:moss_block");
        self.set(base + IVec3::new(-1, -1, -2), "core:moss_block");
        // À l'étage, le coffre que trouvent les pillards pressés.
        let shelf = base + IVec3::new(-2, STOREY, 2);
        for dx in 0..2 {
            self.set(shelf + IVec3::new(dx, -1, 0), "core:spruce_planks");
        }
        self.chest(shelf);
        self.set(shelf + IVec3::X, "core:shelf_oak");
        // Les éboulis au pied du pan tombé.
        for _ in 0..14 {
            let (dx, dz) = (3 + self.rng.below(6) as i32, 3 + self.rng.below(6) as i32);
            if (dx as f32).hypot(dz as f32) <= OUTSIDE {
                continue;
            }
            let (x, z) = (base.x + dx, base.z + dz);
            let y = self.height(x, z).min(base.y - 1) + 1;
            let block = self.old_stone();
            self.set(IVec3::new(x, y, z), block);
        }
    }

    /// La cave sous la tour : trois dalles sombres du sol cachent l'escalier. Au fond, un coffre
    /// à déclencheur relié par un câble à un tonnelet de poudre enterré.
    fn hidden_cellar(&mut self, base: IVec3, treasure: &ChestLoot) {
        for dz in -4..=4i32 {
            for dx in -4..=4i32 {
                for dy in -6..=-2 {
                    let p = base + IVec3::new(dx, dy, dz);
                    let shell = dx.abs() == 4 || dz.abs() == 4 || dy == -6 || dy == -2;
                    if shell {
                        let block = self.old_stone();
                        self.set(p, block);
                    } else {
                        self.air(p);
                    }
                }
            }
        }
        // La trappe et l'escalier, qui descend vers l'est.
        for dx in -1..=1 {
            self.air(base + IVec3::new(dx, -2, 1));
        }
        for step in 0..4 {
            let p = base + IVec3::new(step - 2, -2 - step, 1);
            self.stair(p, IVec3::NEG_X, "core:cobblestone");
        }
        for dx in -2..=0 {
            self.set(base + IVec3::new(dx, -1, 1), "core:terracotta_dark");
        }
        // Le piège, et son butin.
        let chest = base + IVec3::new(0, -5, -3);
        let trigger = self.id("core:trigger_chest");
        let facing_south = self.world.registry.variant(trigger, &[2]);
        self.chest_with(chest, treasure);
        self.bp.chest_blocks.push((chest, facing_south));
        for dx in 1..=2 {
            self.set(chest + IVec3::X * dx, "core:wire");
        }
        self.set(chest + IVec3::new(2, -1, 0), "core:powder_keg");
        self.set(chest - IVec3::X * 3, "core:torch");
    }
}
