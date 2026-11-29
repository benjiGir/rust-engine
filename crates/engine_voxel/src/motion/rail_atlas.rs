//! La carte des rails d'une dimension : où sont les rails, les gares et les sémaphores, même
//! dans les chunks déchargés. Un train cherche son chemin dedans quand la gare est loin.
//!
//! La carte se tient à jour en **observant** des cases du monde chargé ([`RailAtlas::observe`]) :
//! à la pose et à la casse, quand un voisin change, et au chargement d'un chunk. Elle est écrite
//! dans `rails.bin`, à côté de `carts.bin`.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result};
use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use super::rail_graph;
use super::rails::{Rail, RailKind, RailShape, SIDES, rail_at};
use crate::grid::BlockAccess;

/// Le comportement d'une **gare** : un bloc posé contre un rail, qui porte un nom.
pub const STATION: &str = "core:station";
/// Le comportement d'un **sémaphore** : un bloc posé contre un rail, qui sépare deux cantons.
pub const SEMAPHORE: &str = "core:semaphore";
/// La longueur d'un nom de gare, en caractères.
pub const STATION_NAME_MAX: usize = 24;

const FILE: &str = "rails.bin";

/// Le nom rangé dans les données du bloc d'une gare (vide : pas encore nommée).
pub fn station_name(grid: &(impl BlockAccess + ?Sized), pos: IVec3) -> String {
    grid.block_entity(pos)
        .and_then(|e| std::str::from_utf8(&e.data).ok())
        .unwrap_or_default()
        .to_string()
}

/// Un nom de gare tel qu'on le garde : sans caractères de contrôle ni espaces autour, borné.
pub fn clean_station_name(name: &str) -> String {
    let name: String = name.chars().filter(|c| !c.is_control()).collect();
    let short: String = name.trim().chars().take(STATION_NAME_MAX).collect();
    short.trim_end().to_string()
}

/// La carte des rails d'une dimension.
#[derive(Debug, Default)]
pub struct RailAtlas {
    rails: FxHashMap<IVec3, Rail>,
    /// Les gares et leur nom.
    stations: FxHashMap<IVec3, String>,
    semaphores: FxHashSet<IVec3>,
    /// Monte quand la voie change (un rail, une gare ou un sémaphore apparaît ou disparaît) :
    /// les chemins et les cantons calculés sont alors à refaire.
    revision: u64,
    dirty: bool,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    /// Position, sorte, forme, alimenté.
    rails: Vec<([i32; 3], u8, u8, bool)>,
    stations: Vec<([i32; 3], String)>,
    semaphores: Vec<[i32; 3]>,
}

const KINDS: [RailKind; 6] = [
    RailKind::Normal,
    RailKind::Booster,
    RailKind::Detector,
    RailKind::Activator,
    RailKind::Stop,
    RailKind::Assembler,
];

impl RailAtlas {
    pub fn revision(&self) -> u64 {
        self.revision
    }

    pub fn rail(&self, pos: IVec3) -> Option<Rail> {
        self.rails.get(&pos).copied()
    }

    pub fn is_empty(&self) -> bool {
        self.rails.is_empty() && self.stations.is_empty() && self.semaphores.is_empty()
    }

    /// Lit la case `pos` d'un monde chargé et met la carte à jour.
    pub fn observe(&mut self, grid: &(impl BlockAccess + ?Sized), pos: IVec3) {
        let def = grid.registry().def(grid.block(pos));
        let behavior = def.behavior.as_deref();
        match rail_at(grid, pos) {
            Some(rail) => {
                let old = self.rails.insert(pos, rail);
                if old != Some(rail) {
                    self.dirty = true;
                    // La forme d'un aiguillage change à chaque passage : seul un rail neuf, ou
                    // d'une autre sorte, change la voie. La forme d'un autre rail ne change qu'avec
                    // ses voisins, qui sont alors nouveaux ou disparus.
                    if old.map(|r| r.kind) != Some(rail.kind) {
                        self.revision += 1;
                    }
                }
            }
            None => {
                if self.rails.remove(&pos).is_some() {
                    self.changed();
                }
            }
        }
        if behavior == Some(STATION) {
            let name = station_name(grid, pos);
            if self.stations.get(&pos) != Some(&name) {
                self.stations.insert(pos, name);
                self.changed();
            }
        } else if self.stations.remove(&pos).is_some() {
            self.changed();
        }
        if behavior == Some(SEMAPHORE) {
            if self.semaphores.insert(pos) {
                self.changed();
            }
        } else if self.semaphores.remove(&pos) {
            self.changed();
        }
    }

    fn changed(&mut self) {
        self.revision += 1;
        self.dirty = true;
    }

    /// Toutes les positions connues (rails, gares, sémaphores) : de quoi les revérifier.
    pub fn positions(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.rails
            .keys()
            .chain(self.stations.keys())
            .chain(self.semaphores.iter())
            .copied()
    }

    /// Le nom de la gare posée en `pos`.
    pub fn station(&self, pos: IVec3) -> Option<&str> {
        self.stations.get(&pos).map(String::as_str)
    }

    /// Les noms des gares, triés, sans doublon.
    pub fn station_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .stations
            .values()
            .filter(|n| !n.is_empty())
            .cloned()
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// Les gares et leur position.
    pub fn stations(&self) -> impl Iterator<Item = (IVec3, &str)> {
        self.stations.iter().map(|(p, n)| (*p, n.as_str()))
    }

    /// Les rails à quai d'une gare de ce nom : ceux qu'une de ces gares touche par un côté.
    pub fn platforms(&self, name: &str) -> FxHashSet<IVec3> {
        self.stations
            .iter()
            .filter(|(_, n)| n.as_str() == name)
            .flat_map(|(&p, _)| SIDES.into_iter().map(move |s| p + s))
            .filter(|p| self.rails.contains_key(p))
            .collect()
    }

    /// Un sémaphore touche-t-il le rail en `pos` ?
    pub fn is_boundary(&self, pos: IVec3) -> bool {
        SIDES
            .into_iter()
            .any(|s| self.semaphores.contains(&(pos + s)))
    }

    pub fn semaphores(&self) -> impl Iterator<Item = IVec3> + '_ {
        self.semaphores.iter().copied()
    }

    /// Les cantons de toute la voie connue (voir [`rail_graph::cantons`]).
    pub fn cantons(&self) -> FxHashMap<IVec3, u32> {
        rail_graph::cantons(self.rails.keys().copied(), &|p| self.rail(p), &|p| {
            self.is_boundary(p)
        })
    }

    // ----- La sauvegarde -----

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Écrit la carte dans `dir/rails.bin` (le fichier disparaît si elle est vide).
    pub fn save(&mut self, dir: &Path) -> Result<()> {
        let path = dir.join(FILE);
        if self.is_empty() {
            if path.exists() {
                std::fs::remove_file(&path)?;
            }
            self.dirty = false;
            return Ok(());
        }
        // Des listes triées : le même contenu donne le même fichier.
        let mut rails: Vec<([i32; 3], u8, u8, bool)> = self
            .rails
            .iter()
            .map(|(p, r)| {
                let kind = KINDS.iter().position(|k| *k == r.kind).unwrap_or(0) as u8;
                (p.to_array(), kind, r.shape.index(), r.powered)
            })
            .collect();
        rails.sort_unstable();
        let stations: BTreeMap<[i32; 3], String> = self
            .stations
            .iter()
            .map(|(p, n)| (p.to_array(), n.clone()))
            .collect();
        let mut semaphores: Vec<[i32; 3]> = self.semaphores.iter().map(|p| p.to_array()).collect();
        semaphores.sort_unstable();
        let saved = Saved {
            version: 1,
            rails,
            stations: stations.into_iter().collect(),
            semaphores,
        };
        let bytes = postcard::to_allocvec(&saved).context("encodage de la carte des rails")?;
        crate::write_atomic(&path, &bytes)?;
        self.dirty = false;
        Ok(())
    }

    /// Relit la carte d'un monde (vide si le fichier n'existe pas).
    pub fn load(dir: &Path) -> Result<Self> {
        let path = dir.join(FILE);
        if !path.exists() {
            return Ok(Self::default());
        }
        let bytes =
            std::fs::read(&path).with_context(|| format!("lecture de {}", path.display()))?;
        let saved: Saved =
            postcard::from_bytes(&bytes).context("décodage de la carte des rails")?;
        anyhow::ensure!(saved.version == 1, "version de rails.bin inconnue");
        Ok(Self {
            rails: saved
                .rails
                .into_iter()
                .map(|(p, kind, shape, powered)| {
                    let rail = Rail {
                        kind: KINDS
                            .get(kind as usize)
                            .copied()
                            .unwrap_or(RailKind::Normal),
                        shape: RailShape::from_index(shape),
                        powered,
                    };
                    (IVec3::from_array(p), rail)
                })
                .collect(),
            stations: saved
                .stations
                .into_iter()
                .map(|(p, n)| (IVec3::from_array(p), n))
                .collect(),
            semaphores: saved
                .semaphores
                .into_iter()
                .map(IVec3::from_array)
                .collect(),
            revision: 1,
            dirty: false,
        })
    }
}
