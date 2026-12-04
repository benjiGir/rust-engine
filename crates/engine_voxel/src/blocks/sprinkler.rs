//! L'**arroseur** (`behavior: "core:sprinkler"`) : alimenté par un tuyau, il pleut sur le carré
//! sous lui, dans le monde comme sur une structure mobile. Ce que fait sa pluie dépend du
//! fluide de son réservoir : l'eau humidifie la terre labourée, un fluide qui `fertilizes` fait
//! en plus pousser les cultures, un fluide à `potion` en répand l'effet sur les joueurs
//! ([`MachineAction::Mist`], le jeu s'en occupe).

use glam::{IVec3, Vec3};

use crate::blocks::farming::{FarmBlocks, is_farmland, next_stage};
use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::tech::capabilities::{FluidTank, Io, Sides};
use crate::tech::machines::{BlockBehavior, MachineAction, MachineContext, WorkshopEffect};
use crate::world::World;

/// Le nom du comportement dans `blocks.ron`.
pub const SPRINKLER: &str = "core:sprinkler";
/// La pluie couvre un carré de `2 × REACH + 1` de côté, jusqu'à `DROP` cases sous l'arroseur.
pub const SPRINKLER_REACH: i32 = 2;
pub const SPRINKLER_DROP: i32 = 4;
/// Les millibuckets d'une ondée sur les cultures, et d'une bouffée de potion.
const SHOWER: u32 = 50;
pub const MIST_USE: u32 = 100;
const PERIOD: u32 = 40;
const TANK: u32 = 4_000;
/// Une culture arrosée d'engrais gagne un stade à une ondée sur tant.
const GROWTH_CHANCE: u64 = 4;

fn fluid_of(ctx: &MachineContext, at: GridPos) -> Option<(String, u32)> {
    ctx.grids
        .read(at, |e| {
            let tank = e.caps.as_ref()?.tanks.first()?;
            Some((tank.fluid.clone()?, tank.amount))
        })
        .flatten()
}

fn drain(ctx: &mut MachineContext, at: GridPos, amount: u32) {
    ctx.grids.write(at, |e| {
        if let Some(caps) = e.caps.as_mut() {
            caps.drain(None, None, amount, false);
        }
    });
}

/// Un arroseur du monde qui a de quoi arroser couvre-t-il la case `pos` ?
pub(crate) fn sprinkled(world: &World, pos: IVec3) -> bool {
    let registry = world.registry();
    let reach = SPRINKLER_REACH;
    (1..=SPRINKLER_DROP).any(|dy| {
        (-reach..=reach).any(|dx| {
            (-reach..=reach).any(|dz| {
                let at = pos + IVec3::new(dx, dy, dz);
                registry.def(world.block(at)).behavior.as_deref() == Some(SPRINKLER)
                    && entity(world, at)
                        .and_then(|e| e.caps.as_ref()?.tanks.first())
                        .is_some_and(|t| {
                            let wets = t.fluid.as_deref().is_some_and(|f| {
                                f == "core:water"
                                    || world
                                        .fluids()
                                        .and_then(|r| r.get(f))
                                        .is_some_and(|d| d.fertilizes)
                            });
                            wets && t.amount >= SHOWER
                        })
            })
        })
    })
}

fn entity(world: &World, pos: IVec3) -> Option<&BlockEntity> {
    let (chunk, [x, y, z]) = World::split(pos);
    world.chunk(chunk)?.block_entity(x, y, z)
}

pub(crate) struct Sprinkler;

impl Sprinkler {
    /// Une ondée : humidifie la terre et, avec de l'engrais, fait pousser. Rend `false` s'il
    /// n'y avait rien à arroser.
    fn shower(ctx: &mut MachineContext, at: GridPos, fertilizes: bool) -> bool {
        let Some(registry) = ctx.registry() else {
            return false;
        };
        let farm = FarmBlocks::resolve(&registry);
        let mut served = false;
        let reach = SPRINKLER_REACH;
        for dy in 1..=SPRINKLER_DROP {
            for dx in -reach..=reach {
                for dz in -reach..=reach {
                    let cell = at.offset(IVec3::new(dx, -dy, dz));
                    let block = ctx.block(cell);
                    if is_farmland(&registry, block) {
                        served = true;
                        if let Some(farm) = farm
                            && block == farm.dry
                        {
                            ctx.set_block(cell, farm.wet);
                        }
                    } else if fertilizes && let Some(next) = next_stage(&registry, block) {
                        served = true;
                        if ctx.chance(GROWTH_CHANCE) {
                            ctx.set_block(cell, next);
                        }
                    }
                }
            }
        }
        served
    }
}

impl BlockBehavior for Sprinkler {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.grids.write_or_create(at, |e| {
                let caps = e.caps_mut();
                if caps.tanks.is_empty() {
                    let mut tank = FluidTank::new(TANK);
                    tank.sides = Sides::ALL.with_io(Io::In);
                    caps.tanks.push(tank);
                }
            });
            ctx.schedule(at, PERIOD);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, PERIOD);
            let Some((fluid, amount)) = fluid_of(ctx, at) else {
                continue;
            };
            let (fertilizes, potion, tint) = {
                let streamer = ctx.grids.world().borrow();
                let def = streamer.world().fluids().and_then(|r| r.get(&fluid));
                (
                    def.is_some_and(|d| d.fertilizes),
                    def.and_then(|d| d.potion.clone()),
                    def.map_or([0.24, 0.53, 0.91, 0.77], |d| d.color.into()),
                )
            };
            if let Some(potion) = potion {
                // Les joueurs ne sont cherchés que dans le monde.
                if at.grid == crate::grid::GridId::WORLD && amount >= MIST_USE {
                    ctx.act(MachineAction::Mist {
                        pos: at.pos,
                        potion,
                        tint,
                    });
                }
            } else if (fertilizes || fluid == "core:water")
                && amount >= SHOWER
                && Self::shower(ctx, at, fertilizes)
            {
                drain(ctx, at, SHOWER);
                let nozzle = Vec3::new(0.5, 0.31, 0.5);
                let point = |offset| ctx.grids.point_in_world(at, nozzle + offset);
                if let (Some(at), Some(right), Some(forward)) =
                    (point(Vec3::ZERO), point(Vec3::X), point(Vec3::Z))
                {
                    ctx.act(MachineAction::Workshop(WorkshopEffect::Spray {
                        at,
                        right: right - at,
                        forward: forward - at,
                        tint,
                        mist: false,
                    }));
                }
            }
        }
    }
}
