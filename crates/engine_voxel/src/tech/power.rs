//! Le **courant** au-delà du câble : la génératrice qui change de la rotation en énergie, les
//! fils tendus entre deux isolateurs et les accumulateurs en banc.
//!
//! Un isolateur est un conduit d'énergie ordinaire dont l'état retient ses fils, chacun par le
//! décalage jusqu'à l'autre bout. Le réseau suit un fil comme un voisin, à condition que
//! l'autre bout le note aussi : un isolateur cassé puis reposé ne raccorde rien.

use glam::IVec3;

use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::tech::capabilities::Io;
use crate::tech::machines::{BlockBehavior, MachineContext};

/// Le comportement d'un isolateur dans `blocks.ron` : un conduit d'énergie, comme `core:cable`.
pub const INSULATOR: &str = "core:insulator";
/// Le nom du comportement d'une génératrice : un bloc avec `kinetic:`, dont la charge
/// (`impact`) fixe la puissance.
pub const DYNAMO: &str = "core:dynamo";
/// Le nom du comportement d'un accumulateur : ceux qui se touchent forment un banc.
pub const ACCUMULATOR: &str = "core:accumulator";
/// La partie d'un `damage` qui compte l'usure ; le reste porte les enchantements.
pub const ITEM_WEAR_MASK: u32 = 0xFFFF;
/// Le plus de fils sur un même isolateur.
pub const MAX_WIRES: usize = 6;

/// La charge de rotation (impact × vitesse) qui rend une unité d'énergie par tick. Un moteur en
/// dépense une pour 64 : la boucle moteur et génératrice perd toujours.
const STRESS_PER_ENERGY: f32 = 96.0;
const DYNAMO_PERIOD: u32 = 20;
const DYNAMO_BUFFER: u64 = 4_000;
const CELL: u64 = 100_000;
const CELL_RATE: u64 = 2_000;
const BANK_PERIOD: u32 = 5;
/// Ce qu'un accumulateur passe à un voisin à chaque égalisation.
const BANK_RATE: u64 = 5_000;
const MAGIC: &[u8] = b"fils";

/// Les fils notés dans cet état : le décalage jusqu'à chaque autre bout.
pub fn wire_ends(entity: Option<&BlockEntity>) -> Vec<IVec3> {
    let Some(data) = entity.and_then(|e| e.data.strip_prefix(MAGIC)) else {
        return Vec::new();
    };
    data.as_chunks::<3>()
        .0
        .iter()
        .take(MAX_WIRES)
        .map(|c| IVec3::new(c[0] as i8 as i32, c[1] as i8 as i32, c[2] as i8 as i32))
        .collect()
}

/// Note ces fils dans l'état d'un isolateur. Un décalage de plus de 127 cases est écarté.
pub fn set_wire_ends(entity: &mut BlockEntity, ends: &[IVec3]) {
    entity.data = MAGIC.to_vec();
    for end in ends.iter().take(MAX_WIRES) {
        if end.abs().max_element() <= i32::from(i8::MAX) {
            entity
                .data
                .extend([end.x as i8 as u8, end.y as i8 as u8, end.z as i8 as u8]);
        }
    }
}

/// Les objets qu'un fil de cette portée coûte : un par tranche de huit cases commencée.
pub fn wire_cost(end: IVec3) -> u32 {
    (end.as_vec3().length() / 8.0).ceil().max(1.0) as u32
}

/// L'énergie qu'une génératrice rend en `ticks`, pour sa charge et la vitesse de son arbre.
fn output(impact: f32, speed: f32, ticks: u32) -> u64 {
    (impact * speed.abs() * ticks as f32 / STRESS_PER_ENERGY) as u64
}

pub(crate) struct Dynamo;

impl BlockBehavior for Dynamo {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            // La rotation a déjà créé les capacités : l'énergie s'y ajoute.
            ctx.grids.write_or_create(at, |e| {
                e.caps_mut()
                    .energy
                    .get_or_insert_with(|| super::energy(DYNAMO_BUFFER, 400, Io::Out));
            });
            ctx.schedule(at, DYNAMO_PERIOD);
        }
    }

    fn speed_changed(&self, _ctx: &mut MachineContext, _positions: &[GridPos]) {}

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        let Some(registry) = ctx.registry() else {
            return;
        };
        for &at in positions {
            ctx.schedule(at, DYNAMO_PERIOD);
            let Some(kinetic) = registry.def(ctx.block(at)).kinetic.as_ref() else {
                continue;
            };
            let impact = kinetic.impact;
            ctx.grids.write(at, |e| {
                let Some(caps) = e.caps.as_mut() else {
                    return;
                };
                let speed = caps.kinetic.as_ref().map_or(0.0, |k| k.speed);
                let made = output(impact, speed, DYNAMO_PERIOD);
                if made > 0
                    && let Some(store) = caps.energy.as_mut()
                {
                    store.insert(None, made, false);
                }
            });
        }
    }
}

pub(crate) struct Accumulator;

impl BlockBehavior for Accumulator {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            super::ensure_caps(ctx, at, |c| {
                c.energy = Some(super::energy(CELL, CELL_RATE, Io::Both))
            });
            ctx.schedule(at, BANK_PERIOD);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, BANK_PERIOD);
            let block = ctx.block(at);
            for offset in crate::tech::circuits::FACINGS {
                let other = at.offset(offset);
                if ctx.block(other) != block {
                    continue;
                }
                let amount = |ctx: &MachineContext, p| {
                    ctx.grids
                        .read(p, |e| e.caps.as_ref()?.energy.as_ref().map(|s| s.amount))
                        .flatten()
                };
                let (Some(mine), Some(theirs)) = (amount(ctx, at), amount(ctx, other)) else {
                    continue;
                };
                let moved = (mine.saturating_sub(theirs) / 2).min(BANK_RATE);
                if moved == 0 {
                    continue;
                }
                for (p, give) in [(at, true), (other, false)] {
                    ctx.grids.write(p, |e| {
                        if let Some(store) = e.caps.as_mut().and_then(|c| c.energy.as_mut()) {
                            if give {
                                store.amount -= moved;
                            } else {
                                store.amount += moved;
                            }
                        }
                    });
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wires_are_read_back_and_foreign_data_has_none() {
        let mut entity = BlockEntity::default();
        let ends = [IVec3::new(12, -3, 0), IVec3::new(-20, 1, 7)];
        set_wire_ends(&mut entity, &ends);
        assert_eq!(wire_ends(Some(&entity)), ends);
        entity.data = vec![1, 2, 3, 4, 5, 6];
        assert!(wire_ends(Some(&entity)).is_empty());
        assert_eq!(wire_cost(IVec3::new(8, 0, 0)), 1);
        assert_eq!(wire_cost(IVec3::new(9, 0, 0)), 2);
    }

    #[test]
    fn a_dynamo_always_gives_back_less_than_a_motor_spends() {
        let motor = super::super::MOTOR_COST * u64::from(DYNAMO_PERIOD);
        // Toute la capacité d'un moteur passée dans des génératrices.
        assert!(output(super::super::MOTOR_CAPACITY, 1.0, DYNAMO_PERIOD) < motor);
        assert_eq!(output(32.0, 0.0, DYNAMO_PERIOD), 0);
        assert_eq!(
            output(32.0, -16.0, DYNAMO_PERIOD),
            output(32.0, 16.0, DYNAMO_PERIOD)
        );
    }
}
