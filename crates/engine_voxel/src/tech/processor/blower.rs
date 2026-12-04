//! La **soufflerie** (`behavior: "core:blower"`) : elle souffle devant elle à travers un bloc, le
//! **passage**, et son souffle travaille les piles des courroies et des établis de pose situés
//! au-delà, à sa hauteur. Ce que le souffle traverse décide de ce qu'il fait (`winds`) : de l'eau
//! lave, de la lave cuit comme un four, un foyer allumé fume.
//!
//! Chaque pile de son souffle avance à part ; sa durée est celle d'une recette par lot de `batch`
//! objets.

use glam::{IVec3, Vec3};
use serde::Deserialize;

use super::carrier::{self, Workers};
use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::items::ItemId;
use crate::registry::{BlockDef, StateKind};
use crate::tech::belt::belt_load;
use crate::tech::capabilities::{ItemStack, Kinetic, Sides};
use crate::tech::crafting::MachineRecipe;
use crate::tech::crafting::sequence::Stage;
use crate::tech::funnel::front_of;
use crate::tech::kinetics::def::KineticDef;
use crate::tech::machines::{
    BlockBehavior, MachineAction, MachineContext, WorkshopAir, WorkshopEffect,
};

/// Le nom du comportement dans `blocks.ron`.
pub const BLOWER: &str = "core:blower";
/// La plus longue portée d'un souffle, en cases au-delà du passage.
pub(super) const MAX_RANGE: i32 = 8;

/// Le réglage d'une soufflerie (`blower:`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BlowerDef {
    /// Les cases que le souffle atteint au-delà du passage.
    #[serde(default = "default_range")]
    pub range: i32,
    /// Les objets travaillés dans le temps d'une recette.
    #[serde(default = "default_batch")]
    pub batch: u32,
    /// La vitesse (tr/min) à laquelle un tick de jeu avance une recette d'un tick.
    #[serde(default = "default_speed")]
    pub speed: f32,
    /// Ce que fait le souffle selon ce qu'il traverse ; le premier qui convient l'emporte.
    pub winds: Vec<WindDef>,
}

/// Un effet du souffle.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindDef {
    /// Ce que le souffle doit traverser.
    pub through: Catalyst,
    /// Le type de recette. Sans lui : les recettes du four.
    #[serde(default)]
    pub recipes: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Deserialize)]
pub enum Catalyst {
    /// Un liquide, par son identifiant (`core:water`).
    Fluid(String),
    /// Un bloc qui chauffe (`heat:`), comme un foyer allumé.
    Heat,
    /// Un bloc précis (`core:snow`), quel que soit son état.
    Block(String),
    /// Un support qui tient un échantillon : chaque recette dit lequel (`sample:`).
    Sample,
}

impl Catalyst {
    pub(super) fn found_in(&self, block: &BlockDef) -> bool {
        match self {
            Self::Fluid(fluid) => block.fluid.as_deref() == Some(fluid),
            Self::Heat => block.heat > 0,
            Self::Block(key) => block.key.split('[').next() == Some(key),
            // Dépend de ce que le support tient, pas du bloc.
            Self::Sample => false,
        }
    }
}

fn default_range() -> i32 {
    4
}

fn default_batch() -> u32 {
    16
}

fn default_speed() -> f32 {
    16.0
}

impl BlowerDef {
    /// Ce qui va avec `blower:` dans la définition d'un bloc.
    pub(crate) fn check(
        &self,
        behavior: Option<&str>,
        kinetic: Option<&KineticDef>,
        states: &[StateKind],
        ports: bool,
    ) -> Result<(), &'static str> {
        if behavior != Some(BLOWER) {
            return Err("`blower:` demande `behavior: \"core:blower\"`");
        }
        if kinetic.is_none_or(|k| k.impact <= 0.0) {
            return Err("une soufflerie demande un `kinetic:` avec un `impact`");
        }
        if states != [StateKind::Facing4] {
            return Err("une soufflerie demande `states: [Facing4]` (le sens du souffle)");
        }
        if ports {
            return Err("une soufflerie n'a pas de `ports`");
        }
        if !(1..=MAX_RANGE).contains(&self.range) || self.batch == 0 {
            return Err("`blower:` : `range` de 1 à 8, `batch` d'au moins 1");
        }
        if self.winds.is_empty() {
            return Err("`blower:` demande au moins un souffle (`winds`)");
        }
        super::check_speed(self.speed)
    }
}

/// L'avancement de la pile à `slot` cases au-delà du passage : (fait, durée), rangé dans les
/// octets libres de l'entité de la soufflerie.
fn read_slot(entity: &BlockEntity, slot: usize) -> (f32, f32) {
    let number = |i: usize| match entity.data.get(i * 4..i * 4 + 4) {
        Some(&[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
        _ => 0.0,
    };
    (number(slot * 2), number(slot * 2 + 1))
}

fn write_slot(ctx: &mut MachineContext, at: GridPos, slot: usize, done: f32, total: f32) {
    // Ne rien écrire quand rien ne change : écrire fait renvoyer le chunk.
    if ctx.grids.read(at, |e| read_slot(e, slot)) == Some((done, total)) {
        return;
    }
    ctx.grids.write(at, |e| {
        if e.data.len() < slot * 8 + 8 {
            e.data.resize(slot * 8 + 8, 0);
        }
        e.data[slot * 8..slot * 8 + 4].copy_from_slice(&done.to_le_bytes());
        e.data[slot * 8 + 4..slot * 8 + 8].copy_from_slice(&total.to_le_bytes());
    });
}

/// Une soufflerie posée : sa place, le sens de son souffle et ses réglages.
#[derive(Clone, Copy)]
pub(super) struct Placed<'a> {
    pub at: GridPos,
    pub front: IVec3,
    pub def: &'a BlowerDef,
}

impl Placed<'_> {
    /// Le passage, juste devant elle.
    pub(super) fn passage(&self) -> GridPos {
        self.at.offset(self.front)
    }
}

/// Ce que le souffle ferait d'une pile : (l'effet, l'objet obtenu et son `damage`, la durée en
/// ticks).
type Job = (usize, (String, u32), u32);

impl Workers {
    /// La soufflerie en `at`, s'il y en a une.
    pub(super) fn blower(&self, ctx: &MachineContext, at: GridPos) -> Option<Placed<'_>> {
        let (turns, def) = self.blowers.get(&ctx.block(at))?;
        Some(Placed {
            at,
            front: front_of(*turns),
            def,
        })
    }

    /// Les supports que son souffle atteint, avec leur rang au-delà du passage (à partir de 0).
    /// Un bloc plein qui n'est pas un support l'arrête.
    pub(super) fn stream(&self, ctx: &MachineContext, blower: Placed) -> Vec<(usize, GridPos)> {
        let mut found = Vec::new();
        for rank in 0..blower.def.range {
            let at = blower.at.offset(blower.front * (rank + 2));
            let block = ctx.block(at);
            if self.blocks.def(block).is_carrier() {
                found.push((rank as usize, at));
            } else if block != crate::block::BlockId::AIR {
                break;
            }
        }
        found
    }

    /// Ce que le premier effet qui convient à `passes` ferait de cette pile.
    fn blown(
        &self,
        def: &BlowerDef,
        stack: &ItemStack,
        passes: impl Fn(&Catalyst) -> bool,
        sample: Option<ItemId>,
    ) -> Option<Job> {
        let item = self.items.id(&stack.item)?;
        def.winds
            .iter()
            .enumerate()
            .filter(|(_, wind)| match wind.through {
                Catalyst::Sample => sample.is_some(),
                _ => passes(&wind.through),
            })
            .find_map(|(index, wind)| {
                let (output, damage, ticks) = match &wind.recipes {
                    Some(kind) => {
                        let recipe = if wind.through == Catalyst::Sample {
                            self.sampled(kind, stack, sample?)?
                        } else {
                            self.recipe(kind, stack)?
                        };
                        let damage = recipe.stage.map_or(0, Stage::made);
                        (recipe.outputs[0].0, damage, recipe.ticks)
                    }
                    None => {
                        let recipe = self.smelting.recipe(item).filter(|_| stack.damage == 0)?;
                        (recipe.output, 0, recipe.ticks)
                    }
                };
                // Un traitement qui rendrait la pile telle quelle ne la retient pas.
                let changes = output != item || damage != stack.damage;
                let output = self.items.get(output);
                (changes && stack.count <= output.max_stack).then(|| {
                    let total = ticks.max(1) * stack.count.div_ceil(def.batch);
                    (index, (output.key.clone(), damage), total)
                })
            })
    }

    /// La recette de ce type qui, devant cet échantillon, change cette pile en autre chose.
    fn sampled(&self, kind: &str, stack: &ItemStack, sample: ItemId) -> Option<&MachineRecipe> {
        let item = self.items.id(&stack.item)?;
        self.on_load(kind, stack).find(|r| {
            r.sample == Some(sample)
                && matches!(r.inputs[..], [(_, 1)])
                && matches!(r.outputs[..], [(made, 1)] if made != item)
        })
    }

    /// L'échantillon que tient le passage, si c'est un support chargé.
    fn sample(&self, ctx: &MachineContext, blower: Placed) -> Option<ItemId> {
        let passage = blower.passage();
        if !self.blocks.def(ctx.block(passage)).is_carrier() {
            return None;
        }
        Self::load(ctx, passage).and_then(|s| self.items.id(&s.item))
    }

    /// Le passage convient-il tel qu'il est ?
    fn open(&self, ctx: &MachineContext, blower: Placed) -> impl Fn(&Catalyst) -> bool {
        let block = self.blocks.def(ctx.block(blower.passage()));
        move |catalyst| catalyst.found_in(block)
    }

    /// Le passage est-il un foyer éteint qui a de quoi s'allumer ?
    fn fuelled_burner(&self, ctx: &MachineContext, at: GridPos) -> bool {
        let def = self.blocks.def(ctx.block(at));
        def.burner.as_ref().is_some_and(|b| b.lit.is_some())
            && ctx.grids.read(at, |e| belt_load(e).is_some()) == Some(true)
    }

    fn load(ctx: &MachineContext, at: GridPos) -> Option<ItemStack> {
        ctx.grids.read(at, |e| belt_load(e).cloned()).flatten()
    }

    /// Ce que la soufflerie fait, ou fera une fois le foyer allumé, de la pile en `at`.
    fn pending(&self, ctx: &MachineContext, blower: Placed, at: GridPos) -> bool {
        let Some(stack) = Self::load(ctx, at) else {
            return false;
        };
        if self
            .blown(
                blower.def,
                &stack,
                self.open(ctx, blower),
                self.sample(ctx, blower),
            )
            .is_some()
        {
            return true;
        }
        self.fuelled_burner(ctx, blower.passage())
            && self
                .blown(blower.def, &stack, |c| *c == Catalyst::Heat, None)
                .is_some()
    }

    /// La soufflerie en marche dont le souffle atteint le support `at` et veut sa pile.
    pub(super) fn blowing_on(&self, ctx: &MachineContext, at: GridPos) -> Option<GridPos> {
        if self.blowers.is_empty() {
            return None;
        }
        carrier::FLAT_SIDES.into_iter().find_map(|front| {
            (2..=MAX_RANGE + 1).find_map(|distance| {
                let blower = self.blower(ctx, at.offset(-front * distance))?;
                let reaches = blower.front == front
                    && carrier::speed(ctx, blower.at) != 0.0
                    && self.stream(ctx, blower).iter().any(|(_, p)| *p == at);
                (reaches && self.pending(ctx, blower, at)).then_some(blower.at)
            })
        })
    }

    /// Une soufflerie en marche attend-elle que le foyer en `at` s'allume ?
    pub(super) fn wants_heat(&self, ctx: &MachineContext, at: GridPos) -> bool {
        carrier::FLAT_SIDES.into_iter().any(|front| {
            self.blower(ctx, at.offset(-front)).is_some_and(|blower| {
                blower.front == front
                    && carrier::speed(ctx, blower.at) != 0.0
                    && self.stream(ctx, blower).into_iter().any(|(_, p)| {
                        Self::load(ctx, p).is_some_and(|s| {
                            self.blown(blower.def, &s, |c| *c == Catalyst::Heat, None)
                                .is_some()
                        })
                    })
            })
        })
    }

    /// Un tick de souffle ; rend dans combien de ticks revenir (`None` : sans rotation).
    fn blow(&self, ctx: &mut MachineContext, blower: Placed) -> Option<u32> {
        let rpm = carrier::speed(ctx, blower.at).abs();
        let stream = self.stream(ctx, blower);
        if rpm == 0.0 {
            for (rank, at) in stream {
                write_slot(ctx, blower.at, rank, 0.0, 0.0);
                // La courroie n'a plus à retenir sa pile.
                if carrier::belt_loaded(self, ctx, at) {
                    ctx.reschedule(at, 1);
                }
            }
            return None;
        }
        let mut working = false;
        for (rank, at) in stream {
            let Some(stack) = Self::load(ctx, at) else {
                write_slot(ctx, blower.at, rank, 0.0, 0.0);
                continue;
            };
            let Some((wind, made, total)) = self.blown(
                blower.def,
                &stack,
                self.open(ctx, blower),
                self.sample(ctx, blower),
            ) else {
                write_slot(ctx, blower.at, rank, 0.0, 0.0);
                if self.pending(ctx, blower, at) {
                    // Le foyer regarde s'il doit s'allumer.
                    ctx.reschedule(blower.passage(), 1);
                    if carrier::belt_loaded(self, ctx, at) {
                        ctx.reschedule(at, 1);
                    }
                }
                continue;
            };
            // Sur une courroie, la pile ne se travaille qu'arrêtée au milieu.
            if !carrier::settled(self, ctx, at) {
                ctx.reschedule(at, 1);
                continue;
            }
            let total = total as f32;
            let (done, before) = ctx
                .grids
                .read(blower.at, |e| read_slot(e, rank))
                .unwrap_or_default();
            let done = if before == total { done } else { 0.0 } + rpm / blower.def.speed;
            if ctx.tick().is_multiple_of(5) || done >= total {
                let kind = match blower.def.winds[wind].recipes.as_deref() {
                    Some("freeze") => Some(WorkshopAir::Frost),
                    Some("sand") => Some(WorkshopAir::Grit),
                    Some("dye") => self
                        .items
                        .id(&made.0)
                        .map(|id| WorkshopAir::Dye(self.items.get(id).color)),
                    _ => None,
                };
                let vent = Vec3::splat(0.5) + blower.front.as_vec3() * 1.05 + Vec3::Y * 0.25;
                if let (Some(kind), Some(from), Some(to)) = (
                    kind,
                    ctx.grids.point_in_world(blower.at, vent),
                    ctx.grids.point_in_world(at, Vec3::new(0.5, 0.8, 0.5)),
                ) {
                    ctx.act(MachineAction::Workshop(WorkshopEffect::Air {
                        from,
                        to,
                        kind,
                    }));
                }
            }
            if done < total {
                write_slot(ctx, blower.at, rank, done, total);
                working = true;
                continue;
            }
            write_slot(ctx, blower.at, rank, 0.0, 0.0);
            carrier::replace_load(self, ctx, at, made);
        }
        Some(if working { 1 } else { carrier::IDLE })
    }
}

/// Le comportement commun à toutes les souffleries.
pub(super) struct Blowers {
    pub workers: std::rc::Rc<Workers>,
}

impl BlockBehavior for Blowers {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            let Some(impact) = self.workers.impact(ctx.block(at)) else {
                continue;
            };
            ctx.grids.write_or_create(at, |e| {
                let kinetic = e.caps_mut().kinetic.get_or_insert(Kinetic {
                    speed: 0.0,
                    stress_capacity: 0.0,
                    stress_impact: impact,
                    sides: Sides::ALL,
                });
                kinetic.stress_capacity = 0.0;
                kinetic.stress_impact = impact;
            });
            ctx.schedule(at, 1);
        }
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at, 1);
        }
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            if let Some(blower) = self.workers.blower(ctx, at)
                && let Some(delay) = self.workers.blow(ctx, blower)
            {
                ctx.schedule(at, delay);
            }
        }
    }
}
