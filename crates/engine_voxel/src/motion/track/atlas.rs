//! La **carte de la grande voie** : les tronçons et les panneaux de gare d'une dimension, retenus
//! même quand leurs chunks sont déchargés, pour chercher un chemin vers une gare lointaine.
//!
//! Un **panneau de gare** est un bloc posé près de la voie : il porte un nom, et le tronçon le
//! plus proche de lui est le point d'arrêt.

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result};
use glam::IVec3;
use rustc_hash::FxHashMap;
use serde::{Deserialize, Serialize};

use super::TrackLink;
use super::route::{Section, section_at};
use crate::grid::BlockAccess;
use crate::motion::rail_atlas::station_name;
use crate::streaming::ChunkStreamer;
use crate::world::World;

/// Un panneau de gare de la grande voie.
pub const HALT: &str = "core:halt";
/// Jusqu'où un panneau cherche sa voie : à plat, et en dessous de lui.
const REACH: i32 = 3;
const DEPTH: i32 = 2;
const FILE: &str = "tracks.bin";

#[derive(Debug, Default)]
pub struct TrackAtlas {
    sections: FxHashMap<IVec3, Section>,
    /// Les panneaux de gare et leur nom.
    halts: FxHashMap<IVec3, String>,
    dirty: bool,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    sections: Vec<([i32; 3], u8, Vec<TrackLink>)>,
    halts: Vec<([i32; 3], String)>,
}

fn known(streamer: &ChunkStreamer, cell: IVec3) -> bool {
    streamer.is_generated(World::chunk_containing(cell.as_vec3()))
}

impl TrackAtlas {
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty() && self.halts.is_empty()
    }

    pub fn is_dirty(&self) -> bool {
        self.dirty
    }

    /// Le tronçon en `cell` : celui du monde s'il est chargé, sinon celui qu'on a retenu.
    pub fn section(&self, streamer: &ChunkStreamer, cell: IVec3) -> Option<Section> {
        if known(streamer, cell) {
            section_at(streamer, cell)
        } else {
            self.sections.get(&cell).cloned()
        }
    }

    /// La carte retient-elle quelque chose de cette case ?
    pub fn knows(&self, cell: IVec3) -> bool {
        self.sections.contains_key(&cell) || self.halts.contains_key(&cell)
    }

    /// Les cases dont la carte retient quelque chose.
    pub fn cells(&self) -> impl Iterator<Item = IVec3> {
        self.sections.keys().chain(self.halts.keys()).copied()
    }

    /// Les panneaux de gare et leur nom.
    pub fn halts(&self) -> impl Iterator<Item = (IVec3, &str)> {
        self.halts.iter().map(|(p, n)| (*p, n.as_str()))
    }

    /// Les noms des gares, triés, chacun une fois.
    pub fn halt_names(&self) -> Vec<String> {
        let mut names: Vec<String> = self
            .halts
            .values()
            .filter(|n| !n.is_empty())
            .cloned()
            .collect();
        names.sort();
        names.dedup();
        names
    }

    /// Lit la case `cell` si elle est chargée, et met la carte à jour.
    pub fn observe(&mut self, streamer: &ChunkStreamer, cell: IVec3) {
        if !known(streamer, cell) {
            return;
        }
        match section_at(streamer, cell) {
            Some(section) => {
                if self.sections.get(&cell) != Some(&section) {
                    self.sections.insert(cell, section);
                    self.dirty = true;
                }
            }
            None => self.dirty |= self.sections.remove(&cell).is_some(),
        }
        let world = streamer.world();
        let def = world.registry().def(streamer.block(cell));
        if def.behavior.as_deref() == Some(HALT) {
            let name = station_name(streamer, cell);
            if self.halts.get(&cell) != Some(&name) {
                self.halts.insert(cell, name);
                self.dirty = true;
            }
        } else {
            self.dirty |= self.halts.remove(&cell).is_some();
        }
    }

    /// Le tronçon où s'arrêtent les trains du panneau en `halt` : le plus proche à plat, à sa
    /// hauteur ou un peu plus bas.
    pub fn platform(&self, streamer: &ChunkStreamer, halt: IVec3) -> Option<IVec3> {
        let mut best: Option<((i32, i32), IVec3)> = None;
        for down in 0..=DEPTH {
            for x in -REACH..=REACH {
                for z in -REACH..=REACH {
                    let cell = halt + IVec3::new(x, -down, z);
                    let rank = (x * x + z * z, down);
                    if best.is_none_or(|(known, _)| rank < known)
                        && self.section(streamer, cell).is_some()
                    {
                        best = Some((rank, cell));
                    }
                }
            }
        }
        best.map(|(_, cell)| cell)
    }

    /// Écrit la carte dans `dir/tracks.bin` (le fichier disparaît si elle est vide).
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
        let sections: BTreeMap<[i32; 3], &Section> = self
            .sections
            .iter()
            .map(|(p, s)| (p.to_array(), s))
            .collect();
        let halts: BTreeMap<[i32; 3], String> = self
            .halts
            .iter()
            .map(|(p, n)| (p.to_array(), n.clone()))
            .collect();
        let saved = Saved {
            version: 1,
            sections: sections
                .into_iter()
                .map(|(p, s)| (p, s.axis, s.links.clone()))
                .collect(),
            halts: halts.into_iter().collect(),
        };
        let bytes = postcard::to_allocvec(&saved).context("encodage de la carte des voies")?;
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
            postcard::from_bytes(&bytes).context("décodage de la carte des voies")?;
        anyhow::ensure!(saved.version == 1, "version de tracks.bin inconnue");
        Ok(Self {
            sections: saved
                .sections
                .into_iter()
                .map(|(p, axis, links)| (IVec3::from_array(p), Section { axis, links }))
                .collect(),
            halts: saved
                .halts
                .into_iter()
                .map(|(p, n)| (IVec3::from_array(p), n))
                .collect(),
            dirty: false,
        })
    }
}
