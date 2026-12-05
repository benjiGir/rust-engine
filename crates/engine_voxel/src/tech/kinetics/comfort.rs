//! Les pièces de confort de la rotation : le bloc qui **change avec le courant** (`powered:`,
//! `unpowered:` : le frein), la **goupille de rupture** (`fuse:`) et le **ressort moteur**.

use glam::IVec3;

use crate::block::BlockId;
use crate::grid::{BlockAccess, GridPos};
use crate::registry::BlockRegistry;
use crate::tech::capabilities::{Kinetic, Sides};
use crate::tech::circuits::restyle;
use crate::tech::machines::{BlockBehavior, MachineContext, received_power};

/// Les noms des comportements dans `blocks.ron`.
pub const SWITCHED: &str = "core:switched";
pub const SPRING: &str = "core:spring";

/// Ce que garde un ressort au plus, en tours par minute × secondes : une minute à
/// [`RELEASE_SPEED`].
pub const SPRING_CAPACITY: f32 = RELEASE_SPEED * 60.0;
/// La vitesse d'un ressort qui se détend.
pub const RELEASE_SPEED: f32 = 32.0;
/// Les ticks entre deux comptes d'un ressort.
const SPRING_PERIOD: u32 = 10;
const TICKS_PER_SECOND: f32 = 20.0;

/// La même variante (mêmes états) d'un autre bloc.
pub(crate) fn same_state(
    registry: &BlockRegistry,
    current: BlockId,
    other: &str,
) -> Option<BlockId> {
    let target = registry.id(other)?;
    Some(registry.variant(target, &registry.def(current).state_values))
}

/// Le bloc que celui en `at` doit devenir d'après le courant qu'il reçoit.
fn wanted(ctx: &MachineContext, at: GridPos) -> Option<BlockId> {
    let registry = ctx.registry()?;
    let block = ctx.block(at);
    let def = registry.def(block);
    let powered = ctx
        .grids
        .get(at.grid)
        .is_some_and(|g| received_power(&*g.borrow(), at.pos) > 0);
    let other = if powered {
        def.powered.as_deref()
    } else {
        def.unpowered.as_deref()
    }?;
    same_state(&registry, block, other)
}

/// Remplace le bloc en `at` par sa variante du moment, avec la rotation de sa nouvelle fiche
/// (son état est gardé). `true` s'il a changé.
fn follow_power(ctx: &mut MachineContext, at: GridPos) -> bool {
    let Some(next) = wanted(ctx, at) else {
        return false;
    };
    let kinetic = ctx.registry().and_then(|r| r.def(next).kinetic.clone());
    restyle(ctx, at, next, |entity| {
        if let Some(def) = kinetic
            && (def.capacity > 0.0 || def.impact > 0.0)
        {
            entity.caps_mut().kinetic = Some(Kinetic {
                speed: 0.0,
                stress_capacity: def.capacity,
                stress_impact: def.impact,
                sides: Sides::ALL,
            });
        } else if let Some(caps) = entity.caps.as_mut() {
            caps.kinetic = None;
        }
    });
    ctx.notify_neighbors(at);
    ctx.mark_network_dirty(at);
    true
}

/// Un bloc qui change avec le courant, sans rien d'autre à faire.
pub(crate) struct Switched;

impl BlockBehavior for Switched {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        self.neighbor_changed(ctx, positions);
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            follow_power(ctx, at);
        }
    }

    fn speed_changed(&self, _ctx: &mut MachineContext, _positions: &[GridPos]) {}
}

/// Ce que garde un ressort : sa charge, le sens du dernier remontage et le tick du dernier compte.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SpringState {
    pub charge: f32,
    backward: bool,
    since: u64,
}

impl SpringState {
    pub fn read(data: &[u8]) -> Self {
        if data.len() < 13 {
            return Self::default();
        }
        let charge = f32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let mut since = [0; 8];
        since.copy_from_slice(&data[5..13]);
        Self {
            charge: if charge.is_finite() {
                charge.clamp(0.0, SPRING_CAPACITY)
            } else {
                0.0
            },
            backward: data[4] != 0,
            since: u64::from_le_bytes(since),
        }
    }

    fn write(self) -> Vec<u8> {
        let mut data = self.charge.to_le_bytes().to_vec();
        data.push(u8::from(self.backward));
        data.extend_from_slice(&self.since.to_le_bytes());
        data
    }
}

/// Le ressort moteur : sans courant, il se remonte tant que son arbre tourne (il pèse sur le
/// réseau) ; sous tension, il se détend et entraîne le réseau jusqu'au bout de sa charge.
pub(crate) struct Spring;

impl Spring {
    fn count(ctx: &mut MachineContext, at: GridPos) {
        let Some(registry) = ctx.registry() else {
            return;
        };
        let releasing = registry
            .def(ctx.block(at))
            .kinetic
            .as_ref()
            .is_some_and(|k| k.capacity > 0.0);
        let now = ctx.tick();
        let Some(entity) = ctx.block_entity(at) else {
            return;
        };
        let mut state = SpringState::read(&entity.data);
        // Un chunk rechargé repart de zéro : on ne compte jamais plus d'une période.
        let elapsed = now
            .saturating_sub(state.since)
            .min(u64::from(SPRING_PERIOD)) as f32
            / TICKS_PER_SECOND;
        state.since = now;
        let speed = entity
            .caps
            .as_ref()
            .and_then(|c| c.kinetic.as_ref())
            .map_or(0.0, |k| k.speed);
        let next_speed = if releasing {
            if speed != 0.0 {
                state.charge = (state.charge - speed.abs() * elapsed).max(0.0);
            }
            match (state.charge > 0.0, state.backward) {
                (false, _) => 0.0,
                (true, false) => RELEASE_SPEED,
                (true, true) => -RELEASE_SPEED,
            }
        } else {
            if speed != 0.0 {
                state.charge = (state.charge + speed.abs() * elapsed).min(SPRING_CAPACITY);
                state.backward = speed < 0.0;
            }
            speed
        };
        let data = state.write();
        ctx.with_block_entity(at, |e| {
            e.data = data;
            if let Some(k) = e.caps.as_mut().and_then(|c| c.kinetic.as_mut()) {
                k.speed = next_speed;
            }
        });
    }
}

impl BlockBehavior for Spring {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.ensure_block_entity(at);
            follow_power(ctx, at);
            ctx.schedule(at, SPRING_PERIOD);
        }
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            if follow_power(ctx, at) {
                ctx.reschedule(at, 1);
            }
        }
    }

    fn speed_changed(&self, _ctx: &mut MachineContext, _positions: &[GridPos]) {}

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            Self::count(ctx, at);
            ctx.schedule(at, SPRING_PERIOD);
        }
    }
}

/// La charge du ressort en `pos`, de 0 à 1.
pub fn spring_charge(grid: &(impl BlockAccess + ?Sized), pos: IVec3) -> f32 {
    grid.block_entity(pos)
        .map_or(0.0, |e| SpringState::read(&e.data).charge / SPRING_CAPACITY)
}
