//! Ce que les cellules de fluide d'un chunk contenaient juste avant son dernier changement.
//!
//! La simulation avance par pas (10 par seconde) : sans rien de plus, la surface d'une eau qui
//! coule monte et descend par à-coups. La réplique du client compare le chunk qu'elle reçoit à
//! celui qu'elle avait, et le maillage en tire, pour chaque coin de surface, d'où il part. Le
//! shader le fait glisser de là à sa nouvelle hauteur.

use std::time::{Duration, Instant};

use rustc_hash::FxHashMap;

use crate::chunk::Chunk;

/// Au-delà, le changement est trop vieux pour être rejoué : un remaillage tardif (pour la
/// lumière, par exemple) ne doit pas faire revenir la surface en arrière.
const LIFE: Duration = Duration::from_millis(80);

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
        self.at.elapsed() < LIFE
    }
}
