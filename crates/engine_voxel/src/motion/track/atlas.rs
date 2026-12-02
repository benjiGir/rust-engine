//! La **carte de la grande voie** : les tronçons, les panneaux de gare et les signaux d'une
//! dimension, retenus même quand leurs chunks sont déchargés, pour chercher un chemin vers une
//! gare lointaine.
//!
//! Un **panneau de gare** est un bloc posé près de la voie : il porte un nom, et le tronçon le
//! plus proche de lui est le point d'arrêt. Un **signal** se pose de même : son tronçon sépare
//! deux cantons (`cantons.rs`).

use std::collections::BTreeMap;
use std::path::Path;

use anyhow::{Context as _, Result};
use glam::IVec3;
use rustc_hash::{FxHashMap, FxHashSet};
use serde::{Deserialize, Serialize};

use super::cantons::Cantons;
use super::route::{Section, section_at};
use super::{Gauge, Switch, TrackLink};
use crate::grid::BlockAccess;
use crate::motion::rail_atlas::station_name;
use crate::streaming::ChunkStreamer;
use crate::world::World;

/// Un panneau de gare de la grande voie.
pub const HALT: &str = "core:halt";
/// Un signal de la grande voie.
pub const SIGNAL: &str = "core:signal";
/// Jusqu'où un panneau ou un signal cherche sa voie : à plat, et en dessous de lui.
const REACH: i32 = 3;
const DEPTH: i32 = 2;
const FILE: &str = "tracks.bin";
/// Les bits de l'axe sauvegardé qui marquent un tronçon étroit, large ou de monorail.
const NARROW_BIT: u8 = 0x80;
const WIDE_BIT: u8 = 0x40;
const MONO_BIT: u8 = 0x08;
/// Les bits qui restent à l'axe lui-même (quatre directions).
const AXIS_BITS: u8 = 0x03;
/// Les bits de l'axe sauvegardé qui notent le choix d'un aiguilleur (0 : tout droit).
const SWITCH_SHIFT: u8 = 4;
const SWITCH_BITS: u8 = 0x30;

#[derive(Debug, Default)]
pub struct TrackAtlas {
    sections: FxHashMap<IVec3, Section>,
    /// Les panneaux de gare et leur nom.
    halts: FxHashMap<IVec3, String>,
    signals: FxHashSet<IVec3>,
    /// Monte quand la voie ou les signaux changent : les cantons sont alors à refaire.
    revision: u64,
    dirty: bool,
}

#[derive(Serialize, Deserialize)]
struct Saved {
    version: u32,
    sections: Vec<([i32; 3], u8, Vec<TrackLink>)>,
    halts: Vec<([i32; 3], String)>,
    signals: Vec<[i32; 3]>,
}

fn switch_code(switch: Switch) -> u8 {
    match switch {
        Switch::Straight => 0,
        Switch::Left => 1,
        Switch::Right => 2,
    }
}

fn switch_from(code: u8) -> Switch {
    match code {
        1 => Switch::Left,
        2 => Switch::Right,
        _ => Switch::Straight,
    }
}

fn known(streamer: &ChunkStreamer, cell: IVec3) -> bool {
    streamer.is_generated(World::chunk_containing(cell.as_vec3()))
}

impl TrackAtlas {
    pub fn is_empty(&self) -> bool {
        self.sections.is_empty() && self.halts.is_empty() && self.signals.is_empty()
    }

    pub fn revision(&self) -> u64 {
        self.revision
    }

    /// Les signaux connus.
    pub fn signals(&self) -> impl Iterator<Item = IVec3> {
        self.signals.iter().copied()
    }

    /// La voie découpée en cantons par les signaux.
    pub fn cantons(&self, streamer: &ChunkStreamer) -> Cantons {
        let boundaries = self
            .signals()
            .filter_map(|signal| self.platform(streamer, signal))
            .collect();
        Cantons::build(&self.sections, &boundaries)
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
        self.sections.contains_key(&cell)
            || self.halts.contains_key(&cell)
            || self.signals.contains(&cell)
    }

    /// Les cases dont la carte retient quelque chose.
    pub fn cells(&self) -> impl Iterator<Item = IVec3> {
        self.sections
            .keys()
            .chain(self.halts.keys())
            .chain(self.signals.iter())
            .copied()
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
        let mut changed = match section_at(streamer, cell) {
            Some(section) => {
                let new = self.sections.get(&cell) != Some(&section);
                if new {
                    self.sections.insert(cell, section);
                }
                new
            }
            None => self.sections.remove(&cell).is_some(),
        };
        let world = streamer.world();
        let behavior = world
            .registry()
            .def(streamer.block(cell))
            .behavior
            .as_deref();
        changed |= if behavior == Some(HALT) {
            let name = station_name(streamer, cell);
            let new = self.halts.get(&cell) != Some(&name);
            if new {
                self.halts.insert(cell, name);
            }
            new
        } else {
            self.halts.remove(&cell).is_some()
        };
        changed |= if behavior == Some(SIGNAL) {
            self.signals.insert(cell)
        } else {
            self.signals.remove(&cell)
        };
        if changed {
            self.revision += 1;
            self.dirty = true;
        }
    }

    /// Le tronçon du panneau ou du signal en `halt` : le plus proche à plat, à sa hauteur ou un
    /// peu plus bas.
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
        let mut signals: Vec<[i32; 3]> = self.signals.iter().map(|p| p.to_array()).collect();
        signals.sort_unstable();
        let saved = Saved {
            version: 2,
            signals,
            sections: sections
                .into_iter()
                .map(|(p, s)| {
                    (
                        p,
                        s.axis
                            | match s.gauge {
                                Gauge::Narrow => NARROW_BIT,
                                Gauge::Wide => WIDE_BIT,
                                Gauge::Mono => MONO_BIT,
                                Gauge::Standard => 0,
                            }
                            | (switch_code(s.switch) << SWITCH_SHIFT),
                        s.links.clone(),
                    )
                })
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
        anyhow::ensure!(saved.version == 2, "version de tracks.bin inconnue");
        Ok(Self {
            sections: saved
                .sections
                .into_iter()
                .map(|(p, axis, links)| {
                    let section = Section {
                        axis: axis & AXIS_BITS,
                        links,
                        gauge: if axis & NARROW_BIT != 0 {
                            Gauge::Narrow
                        } else if axis & WIDE_BIT != 0 {
                            Gauge::Wide
                        } else if axis & MONO_BIT != 0 {
                            Gauge::Mono
                        } else {
                            Gauge::Standard
                        },
                        switch: switch_from((axis & SWITCH_BITS) >> SWITCH_SHIFT),
                    };
                    (IVec3::from_array(p), section)
                })
                .collect(),
            halts: saved
                .halts
                .into_iter()
                .map(|(p, n)| (IVec3::from_array(p), n))
                .collect(),
            signals: saved.signals.into_iter().map(IVec3::from_array).collect(),
            revision: 1,
            dirty: false,
        })
    }
}
