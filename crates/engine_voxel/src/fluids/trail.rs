//! Ce que les cellules de fluide d'un chunk contenaient juste avant son dernier changement.
//!
//! La simulation avance par pas (10 par seconde) : sans rien de plus, la surface d'une eau qui
//! coule monte et descend par à-coups. La réplique du client compare le chunk qu'elle reçoit à
//! celui qu'elle avait, et le maillage en tire, pour chaque coin de surface, d'où il part. Le
//! shader le fait glisser de là à sa nouvelle hauteur.

use std::time::{Duration, Instant};

use rustc_hash::FxHashMap;

use crate::chunk::Chunk;

/// Au-delà, le changement d'une eau est trop vieux pour être rejoué : un remaillage tardif (pour
/// la lumière, par exemple) ne doit pas faire revenir la surface en arrière.
const LIFE: Duration = Duration::from_millis(80);
/// La lave n'avance qu'un pas sur six : elle glisse pendant toute cette durée (la même que dans
/// `chunk_shader.wgsl`). Un remaillage en cours de route reprend là où elle en est.
const LAVA_GLIDE: Duration = Duration::from_millis(600);

#[derive(Debug)]
pub struct FluidTrail {
    /// Par position ([`Chunk::index`]) : la quantité d'avant, 0 pour une cellule qui ne
    /// contenait pas ce fluide.
    previous: FxHashMap<u16, u16>,
    at: Instant,
}

impl FluidTrail {
    /// Les cellules de fluide qui ont changé entre `old` (`None` : un chunk vide) et `new`.
    pub(crate) fn between(old: Option<&Chunk>, new: &Chunk) -> Option<Self> {
        let previous: FxHashMap<u16, u16> = new
            .fluid_amounts()
            .filter_map(|(index, amount)| {
                let (x, y, z) = (index % 32, index / 1024, (index / 32) % 32);
                let before = match old {
                    Some(old) if old.get(x, y, z) == new.get(x, y, z) => old
                        .fluid_amount(x, y, z)
                        .unwrap_or(crate::fluids::sim::FULL as u16),
                    _ => 0,
                };
                (before != amount).then_some((index as u16, before))
            })
            .collect();
        (!previous.is_empty()).then(|| Self {
            previous,
            at: Instant::now(),
        })
    }

    pub(crate) fn previous(&self, x: usize, y: usize, z: usize) -> Option<u16> {
        self.previous.get(&(Chunk::index(x, y, z) as u16)).copied()
    }

    pub(crate) fn fresh(&self) -> bool {
        self.at.elapsed() < LAVA_GLIDE
    }

    /// La part du chemin qu'il reste à faire, de 1 (le changement vient d'arriver) à 0.
    pub(crate) fn remaining(&self, lava: bool) -> f32 {
        let age = self.at.elapsed();
        if lava {
            (1.0 - age.as_secs_f32() / LAVA_GLIDE.as_secs_f32()).max(0.0)
        } else if age < LIFE {
            1.0
        } else {
            0.0
        }
    }
}
