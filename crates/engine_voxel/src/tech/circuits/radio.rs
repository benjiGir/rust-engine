//! La **radio** : un émetteur envoie sur son canal le courant qu'il reçoit, et chaque récepteur
//! du même canal l'émet à son tour. Les deux bouts doivent être dans des chunks chargés.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::block::BlockId;
use crate::grid::{BlockAccess, GridPos};
use crate::tech::kinetics::comfort::same_state;
use crate::tech::machines::{BlockBehavior, MachineContext, received_power};

use super::restyle;

/// Les noms des comportements dans `blocks.ron`.
pub const TRANSMITTER: &str = "core:transmitter";
pub const RECEIVER: &str = "core:receiver";
/// Le nombre de canaux.
pub const CHANNELS: u8 = 16;
/// Les ticks entre deux écoutes.
const PERIOD: u32 = 4;

/// Un émetteur entendu : son bloc, son canal et son courant.
#[derive(Debug, Clone, Copy)]
struct Station {
    block: BlockId,
    channel: u8,
    power: u8,
}

/// Les émetteurs entendus, rangés par grille et position.
type Stations = BTreeMap<(u32, [i32; 3]), (GridPos, Station)>;

/// Ce que les émetteurs chargés envoient.
#[derive(Default)]
pub struct Air {
    stations: RefCell<Stations>,
}

fn key(at: GridPos) -> (u32, [i32; 3]) {
    (at.grid.0, at.pos.to_array())
}

/// Le canal (0 à 15) d'un émetteur ou d'un récepteur.
pub fn channel_of(grid: &(impl BlockAccess + ?Sized), pos: glam::IVec3) -> u8 {
    grid.block_entity(pos)
        .and_then(|e| e.data.first().copied())
        .unwrap_or(0)
        % CHANNELS
}

fn channel(ctx: &MachineContext, at: GridPos) -> u8 {
    ctx.block_entity(at)
        .and_then(|e| e.data.first().copied())
        .unwrap_or(0)
        % CHANNELS
}

/// Passe au canal suivant.
fn tune(ctx: &mut MachineContext, at: GridPos) {
    let next = (channel(ctx, at) + 1) % CHANNELS;
    ctx.ensure_block_entity(at);
    ctx.with_block_entity(at, |e| e.data = vec![next]);
    ctx.reschedule(at, 1);
}

pub struct Transmitter(pub Rc<Air>);

impl BlockBehavior for Transmitter {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.ensure_block_entity(at);
            ctx.schedule(at, 1);
        }
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.reschedule(at, 1);
        }
    }

    fn used(&self, ctx: &mut MachineContext, at: GridPos) -> bool {
        tune(ctx, at);
        true
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            let power = ctx
                .grids
                .get(at.grid)
                .map_or(0, |g| received_power(&*g.borrow(), at.pos));
            let station = Station {
                block: ctx.block(at),
                channel: channel(ctx, at),
                power,
            };
            self.0.stations.borrow_mut().insert(key(at), (at, station));
            ctx.schedule(at, PERIOD);
        }
    }
}

pub struct Receiver(pub Rc<Air>);

impl Receiver {
    /// Le plus fort courant entendu sur ce canal ; les émetteurs disparus sont oubliés.
    fn heard(&self, ctx: &MachineContext, wanted: u8) -> u8 {
        let mut best = 0;
        self.0.stations.borrow_mut().retain(|_, (at, station)| {
            let there = ctx.block(*at) == station.block;
            if there && station.channel == wanted {
                best = best.max(station.power);
            }
            there
        });
        best
    }
}

impl BlockBehavior for Receiver {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.ensure_block_entity(at);
            ctx.schedule(at, 1);
        }
    }

    fn used(&self, ctx: &mut MachineContext, at: GridPos) -> bool {
        tune(ctx, at);
        true
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, PERIOD);
            let power = self.heard(ctx, channel(ctx, at));
            let Some(registry) = ctx.registry() else {
                continue;
            };
            let block = ctx.block(at);
            let def = registry.def(block);
            let other = if power > 0 {
                def.powered.as_deref()
            } else {
                def.unpowered.as_deref()
            };
            let next = other
                .and_then(|k| same_state(&registry, block, k))
                .unwrap_or(block);
            if next != block || ctx.power(at) != power {
                restyle(ctx, at, next, |e| e.power = power);
                ctx.notify_neighbors(at);
            }
        }
    }
}
