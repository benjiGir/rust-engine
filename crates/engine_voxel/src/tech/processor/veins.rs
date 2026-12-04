//! Les **veines** (`veins.ron`) : des gisements inépuisables, un au plus par colonne de chunks.
//!
//! Une veine ne se voit pas dans le terrain : elle se **calcule** depuis la graine du monde et la
//! position de la colonne. Rien n'est ajouté à la génération ni aux sauvegardes, et les mondes
//! existants en ont aussi. Une recette de machine à données qui porte `vein:` ne se fait que sur
//! la veine de ce nom (voir [`super`]).

use anyhow::{Context as _, Result, bail};
use glam::IVec3;
use serde::Deserialize;

use crate::chunk::CHUNK_SIZE;
use crate::tech::crafting::qualify;

/// Les chances sont données en millièmes : une colonne sur mille.
const SCALE: u32 = 1000;

/// Une sorte de veine.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Vein {
    pub key: String,
    pub name: String,
    /// La part des colonnes qui la portent, en millièmes.
    pub chance: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VeinEntry {
    id: String,
    name: String,
    chance: u32,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct VeinFile {
    veins: Vec<VeinEntry>,
}

/// Les veines déclarées par les mods, dans l'ordre de chargement.
#[derive(Debug, Clone, Default)]
pub struct Veins {
    list: Vec<Vein>,
}

impl Veins {
    pub fn add_source(&mut self, namespace: &str, source: &str, origin: &str) -> Result<()> {
        let file: VeinFile =
            ron::from_str(source).with_context(|| format!("{origin} : RON invalide"))?;
        for entry in file.veins {
            let key = qualify(&entry.id, namespace);
            if self.get(&key).is_some() {
                bail!("{origin} : la veine « {key} » est déclarée deux fois");
            }
            if !(1..=SCALE).contains(&entry.chance) {
                bail!("{origin} : « {key} » : `chance` va de 1 à {SCALE} (en millièmes)");
            }
            self.list.push(Vein {
                key,
                name: entry.name,
                chance: entry.chance,
            });
        }
        Ok(())
    }

    pub fn get(&self, key: &str) -> Option<&Vein> {
        self.list.iter().find(|v| v.key == key)
    }

    pub fn is_empty(&self) -> bool {
        self.list.is_empty()
    }
}

/// Les veines d'un monde : les sortes déclarées, placées d'après sa graine.
#[derive(Debug, Clone, Default)]
pub struct VeinField {
    seed: u32,
    veins: Veins,
}

impl VeinField {
    pub fn new(seed: u32, veins: Veins) -> Self {
        Self { seed, veins }
    }

    pub fn veins(&self) -> &Veins {
        &self.veins
    }

    /// La colonne de chunks qui contient ce bloc.
    pub fn column_of(pos: IVec3) -> (i32, i32) {
        let size = CHUNK_SIZE as i32;
        (pos.x.div_euclid(size), pos.z.div_euclid(size))
    }

    /// La veine de cette colonne de chunks, si elle en a une. Quand les chances réunies dépassent
    /// mille, elles se partagent toutes les colonnes en proportion.
    pub fn at_column(&self, (x, z): (i32, i32)) -> Option<&Vein> {
        let total: u32 = self.veins.list.iter().map(|v| v.chance).sum();
        if total == 0 {
            return None;
        }
        let mut roll = (hash(self.seed, x, z) % u64::from(total.max(SCALE))) as u32;
        self.veins.list.iter().find(|vein| {
            if roll < vein.chance {
                return true;
            }
            roll -= vein.chance;
            false
        })
    }

    /// La veine sous (ou sur) ce bloc.
    pub fn at(&self, pos: IVec3) -> Option<&Vein> {
        self.at_column(Self::column_of(pos))
    }

    /// Les veines à `radius` colonnes au plus de ce bloc, les plus proches d'abord : la veine et
    /// le milieu de sa colonne, à la hauteur de `pos`.
    pub fn around(&self, pos: IVec3, radius: i32) -> Vec<(&Vein, IVec3)> {
        let size = CHUNK_SIZE as i32;
        let (cx, cz) = Self::column_of(pos);
        let mut found: Vec<(&Vein, IVec3)> = (cx - radius..=cx + radius)
            .flat_map(|x| (cz - radius..=cz + radius).map(move |z| (x, z)))
            .filter_map(|(x, z)| {
                let middle = IVec3::new(x * size + size / 2, pos.y, z * size + size / 2);
                Some((self.at_column((x, z))?, middle))
            })
            .collect();
        found.sort_by_key(|(_, at)| {
            let d = *at - pos;
            (i64::from(d.x).pow(2) + i64::from(d.z).pow(2), at.x, at.z)
        });
        found
    }
}

/// Un mélange (splitmix64) de la graine et de la colonne.
fn hash(seed: u32, x: i32, z: i32) -> u64 {
    let mut h = u64::from(seed) ^ 0x5645_494E_4553_0001;
    for part in [x, z] {
        h = h
            .wrapping_add(u64::from(part as u32))
            .wrapping_add(0x9E37_79B9_7F4A_7C15);
        h = (h ^ (h >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
        h = (h ^ (h >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
        h ^= h >> 31;
    }
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    const FILE: &str = r#"(veins: [
        (id: "iron", name: "Fer", chance: 100),
        (id: "lava", name: "Lave", chance: 50),
    ])"#;

    fn field(seed: u32) -> VeinField {
        let mut veins = Veins::default();
        veins.add_source("test", FILE, "essai").unwrap();
        VeinField::new(seed, veins)
    }

    fn census(field: &VeinField) -> Vec<Option<String>> {
        (-50..50)
            .flat_map(|x| (-50..50).map(move |z| (x, z)))
            .map(|column| field.at_column(column).map(|v| v.key.clone()))
            .collect()
    }

    #[test]
    fn veins_depend_only_on_the_seed_and_the_column() {
        assert_eq!(census(&field(7)), census(&field(7)));
        assert_ne!(census(&field(7)), census(&field(8)));
        // Deux blocs d'une même colonne, à n'importe quelle hauteur.
        let f = field(7);
        assert_eq!(f.at(IVec3::new(-1, 0, -1)), f.at(IVec3::new(-32, 120, -32)));
    }

    #[test]
    fn veins_are_about_as_frequent_as_declared() {
        let columns = census(&field(42));
        let share = |key: &str| {
            let n = columns.iter().filter(|v| v.as_deref() == Some(key)).count();
            n as f32 / columns.len() as f32
        };
        assert!((share("test:iron") - 0.10).abs() < 0.02);
        assert!((share("test:lava") - 0.05).abs() < 0.015);
    }

    #[test]
    fn the_nearest_vein_comes_first() {
        let f = field(3);
        let from = IVec3::new(5, 70, 5);
        let found = f.around(from, 8);
        assert!(!found.is_empty());
        let far = |at: IVec3| (at - from).as_vec3().length();
        assert!(found.windows(2).all(|w| far(w[0].1) <= far(w[1].1)));
        assert!(found.iter().all(|(v, at)| f.at(*at) == Some(*v)));
    }

    #[test]
    fn a_bad_vein_file_is_refused() {
        let mut veins = Veins::default();
        let none = r#"(veins: [(id: "a", name: "A", chance: 0)])"#;
        assert!(veins.add_source("test", none, "essai").is_err());
        veins.add_source("test", FILE, "essai").unwrap();
        assert!(veins.add_source("test", FILE, "essai").is_err());
    }
}
