//! La **courroie** (`behavior: "core:belt"`) : un bloc est un segment qui porte une pile d'objets
//! vers son avant, à la vitesse de sa rotation, puis la passe au segment suivant. Les segments
//! voisins se transmettent la rotation par leurs arbres (`kinetic:`).
//!
//! Rien n'est écrit à chaque tick : l'entité garde la progression de la pile **à une date donnée**
//! et ce qu'elle avance par tick ([`BeltMotion`]), et la courroie ne programme qu'un tick, à
//! l'arrivée au bout. Le client en déduit la place de l'objet à chaque image. Mille courroies
//! chargées ne coûtent donc rien entre deux passages.

use std::collections::HashMap;
use std::rc::Rc;

use glam::IVec3;
use serde::Deserialize;

use crate::block::BlockId;
use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::registry::{BlockRegistry, InventoryPorts, StateKind};
use crate::tech::capabilities::{Inventory, ItemStack, Kinetic, Sides};
use crate::tech::funnel::{FUNNEL, front_of};
use crate::tech::kinetics::def::KineticDef;
use crate::tech::machines::{BlockBehavior, MachineContext};
use crate::tech::processor::carrier::Workers;

/// Les noms des comportements dans `blocks.ron`.
pub const BELT: &str = "core:belt";
/// L'**établi de pose** : une pile immobile sur son dessus, à portée des machines et des clics.
pub const DEPOT: &str = "core:depot";
/// La marge qui absorbe les arrondis : une pile si près de son but y est.
const NEAR: f32 = 1.0e-3;
/// Où s'arrête une pile quand aucune courroie ne la prend devant : au milieu, sans dépasser.
const END_OF_LINE: f32 = 0.5;
/// Les ticks entre deux regards d'une courroie qui retient une pile sous une machine.
const HELD_CHECK: u32 = 16;
/// Où entre une pile : à l'arrière en ligne droite, au milieu par le côté.
const FROM_BEHIND: f32 = 0.0;
const FROM_SIDE: f32 = 0.5;
const FLAT_SIDES: [IVec3; 4] = [IVec3::NEG_Z, IVec3::X, IVec3::Z, IVec3::NEG_X];

/// Le réglage d'une courroie (`belt:`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct BeltDef {
    /// La vitesse de rotation (tr/min) à laquelle une pile parcourt un segment par seconde.
    #[serde(default = "reference_speed")]
    pub speed: f32,
}

fn reference_speed() -> f32 {
    16.0
}

impl BeltDef {
    /// Ce qui va avec `belt:` dans la définition d'un bloc.
    pub(crate) fn check(
        &self,
        behavior: Option<&str>,
        kinetic: Option<&KineticDef>,
        states: &[StateKind],
        ports: bool,
    ) -> Result<(), &'static str> {
        if behavior != Some(BELT) {
            return Err("`belt:` demande `behavior: \"core:belt\"`");
        }
        if kinetic.is_none_or(|k| k.impact <= 0.0) {
            return Err("une courroie demande un `kinetic:` avec un `impact`");
        }
        if states != [StateKind::Facing4] {
            return Err("une courroie demande `states: [Facing4]` (le sens)");
        }
        if ports {
            return Err("une courroie n'a pas de `ports`");
        }
        if !(self.speed.is_finite() && self.speed > 0.0) {
            return Err("`speed` doit être positive");
        }
        Ok(())
    }
}

/// Le mouvement de la pile portée, rangé dans les octets libres de l'entité.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BeltMotion {
    /// De 0 (à l'arrière) à 1 (à l'avant), à la date `since`.
    pub progress: f32,
    /// Ce que la pile avance par tick de jeu.
    pub rate: f32,
    /// Le tick de machines de cette mesure.
    pub since: u64,
}

/// Ce que les réseaux d'objets voient d'un établi de pose : son unique case.
pub(crate) fn depot_ports(behavior: Option<&str>) -> Option<InventoryPorts> {
    (behavior == Some(DEPOT)).then(|| InventoryPorts {
        inputs: vec![0],
        outputs: vec![0],
        ..InventoryPorts::default()
    })
}

impl BeltMotion {
    /// La pile est-elle arrêtée au milieu, sous la machine qui la travaille ?
    pub(crate) fn centered(&self) -> bool {
        self.rate == 0.0 && (self.progress - END_OF_LINE).abs() <= NEAR
    }
}

/// La pile portée par une courroie ou un établi de pose.
pub fn belt_load(entity: &BlockEntity) -> Option<&ItemStack> {
    entity
        .caps
        .as_ref()?
        .inventory
        .as_ref()?
        .slots
        .first()?
        .as_ref()
}

/// Le mouvement noté sur cette courroie (`None` : jamais mis en route depuis que la pile est là).
pub fn belt_motion(entity: &BlockEntity) -> Option<BeltMotion> {
    let data: &[u8; 16] = entity.data.as_slice().try_into().ok()?;
    let word = |at: usize| [data[at], data[at + 1], data[at + 2], data[at + 3]];
    let since = [8, 12].map(|at| u64::from(u32::from_le_bytes(word(at))));
    Some(BeltMotion {
        progress: f32::from_le_bytes(word(0)),
        rate: f32::from_le_bytes(word(4)),
        since: since[0] | since[1] << 32,
    })
}

fn write_motion(entity: &mut BlockEntity, motion: BeltMotion) {
    let mut data = Vec::with_capacity(16);
    data.extend(motion.progress.to_le_bytes());
    data.extend(motion.rate.to_le_bytes());
    data.extend(motion.since.to_le_bytes());
    entity.data = data;
}

/// La pile est-elle arrivée tout au bout, devant ce qui la prend ?
pub(crate) fn belt_arrived(entity: &BlockEntity) -> bool {
    belt_motion(entity).is_some_and(|m| m.progress >= 1.0 - NEAR)
}

/// Pose une pile au milieu d'une courroie libre ; elle partira au prochain réveil du bloc
/// ([`crate::Machines::wake`]). Rend la pile si la place est prise.
pub fn belt_put(entity: &mut BlockEntity, stack: ItemStack) -> Result<(), ItemStack> {
    let inventory = entity
        .caps_mut()
        .inventory
        .get_or_insert_with(|| Inventory::new(1));
    if inventory.slots.is_empty() {
        inventory.slots.resize(1, None);
    }
    if inventory.slots[0].is_some() {
        return Err(stack);
    }
    inventory.slots[0] = Some(stack);
    write_motion(
        entity,
        BeltMotion {
            progress: FROM_SIDE,
            rate: 0.0,
            since: 0,
        },
    );
    Ok(())
}

/// Retire la pile d'une courroie.
pub fn belt_take(entity: &mut BlockEntity) -> Option<ItemStack> {
    let slot = entity
        .caps
        .as_mut()?
        .inventory
        .as_mut()?
        .slots
        .first_mut()?;
    let stack = slot.take()?;
    entity.data.clear();
    Some(stack)
}

/// Dans combien de ticks une pile atteint `goal`.
fn arrival(progress: f32, goal: f32, rate: f32) -> u32 {
    ((goal - progress) / rate - NEAR).ceil().max(1.0) as u32
}

/// Une variante de bloc courroie.
#[derive(Debug, Clone, Copy)]
struct Segment {
    speed: f32,
    forward: IVec3,
    impact: f32,
}

/// Le comportement commun à toutes les courroies.
pub(crate) struct Belt {
    segments: HashMap<BlockId, Segment>,
    /// Les trémies, avec le sens de leur bouche : elles prennent ce qu'une courroie leur apporte.
    mouths: HashMap<BlockId, IVec3>,
    /// Les machines qui travaillent sur une courroie.
    workers: Option<Rc<Workers>>,
}

impl Belt {
    pub(crate) fn new(blocks: &BlockRegistry) -> Self {
        let segments = blocks
            .iter()
            .filter_map(|(id, def)| {
                let segment = Segment {
                    speed: def.belt.as_ref()?.speed,
                    forward: def.flow?,
                    impact: def.kinetic.as_ref()?.impact,
                };
                Some((id, segment))
            })
            .collect();
        let mouths = blocks
            .iter()
            .filter(|(_, def)| def.behavior.as_deref() == Some(FUNNEL))
            .map(|(id, def)| (id, front_of(def.facing_turns())))
            .collect();
        Self {
            segments,
            mouths,
            workers: None,
        }
    }

    pub(crate) fn with_workers(mut self, workers: Rc<Workers>) -> Self {
        self.workers = Some(workers);
        self
    }

    /// La courroie en `at`, s'il y en a une.
    fn segment(&self, ctx: &MachineContext, at: GridPos) -> Option<Segment> {
        self.segments.get(&ctx.block(at)).copied()
    }

    /// Ce que sa rotation fait avancer une pile par tick (au plus un segment).
    fn rate(ctx: &MachineContext, at: GridPos, segment: Segment) -> f32 {
        let rpm = ctx
            .grids
            .read(at, |e| e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed))
            .flatten()
            .unwrap_or(0.0);
        (rpm.abs() / segment.speed / crate::MACHINE_TICKS_PER_SECOND as f32).min(1.0)
    }

    /// Jusqu'où va la pile : le bout si une courroie continue devant (même occupée) ou si une
    /// trémie l'y attend, sinon le milieu.
    fn goal(&self, ctx: &MachineContext, at: GridPos, forward: IVec3) -> f32 {
        let ahead = at.offset(forward);
        let leads_on = self
            .segment(ctx, ahead)
            .is_some_and(|next| next.forward != -forward)
            || self.mouths.get(&ctx.block(ahead)) == Some(&-forward);
        if leads_on { 1.0 } else { END_OF_LINE }
    }

    /// Met la courroie à jour : passe la pile arrivée au bout, note son mouvement s'il a changé,
    /// et programme son arrivée. Une pile qui attend est notée à l'arrêt.
    fn sync(&self, ctx: &mut MachineContext, at: GridPos) {
        let Some(segment) = self.segment(ctx, at) else {
            return;
        };
        let Some((loaded, stored)) = ctx
            .grids
            .read(at, |e| (belt_load(e).is_some(), belt_motion(e)))
        else {
            return;
        };
        if !loaded {
            if stored.is_some() {
                ctx.grids.write(at, |e| e.data.clear());
            }
            self.wake_feeders(ctx, at);
            return;
        }
        let now = ctx.tick();
        let rate = Self::rate(ctx, at, segment);
        let start = stored.map_or(FROM_BEHIND, |m| m.progress);
        let reached = start + stored.map_or(0.0, |m| m.rate * now.saturating_sub(m.since) as f32);
        // Retenue au milieu par la machine du dessus, tant qu'elle n'est pas passée.
        let worker = self
            .workers
            .as_ref()
            .filter(|_| reached <= END_OF_LINE + 2.0 * rate + NEAR)
            .and_then(|w| w.wanting(ctx, at));
        let held = worker.is_some();
        if !held
            && reached >= 1.0 - NEAR
            && rate > 0.0
            && self.hand_over(ctx, at, segment.forward, reached - 1.0)
        {
            self.wake_feeders(ctx, at);
            return;
        }
        // Une pile déjà plus loin (la courroie de devant vient d'être retirée) ne recule pas.
        let goal = if held {
            END_OF_LINE
        } else {
            self.goal(ctx, at, segment.forward).max(start)
        };
        let arrived = reached >= goal - NEAR;
        let motion = BeltMotion {
            progress: if arrived { goal } else { reached },
            rate: if arrived { 0.0 } else { rate },
            since: now,
        };
        // Écrire fait sauvegarder et renvoyer le chunk : seulement quand le mouvement change.
        // Une date dans le futur vient d'une session précédente.
        let changed = stored.is_none_or(|m| {
            m.rate != motion.rate || m.since > now || (arrived && m.progress < goal - NEAR)
        });
        if changed {
            ctx.grids.write(at, |e| write_motion(e, motion));
            if let Some(worker) = worker.filter(|_| arrived) {
                ctx.reschedule(worker, 1);
            }
        }
        if motion.rate > 0.0 {
            ctx.reschedule(at, arrival(motion.progress, goal, rate));
        } else if held {
            // La machine peut disparaître sans toucher la courroie : elle regarde de temps en
            // temps si elle est toujours là.
            ctx.reschedule(at, HELD_CHECK);
        }
    }

    /// Passe la pile au segment de devant, s'il est libre et ne vient pas en sens inverse.
    /// `excess` : ce qu'elle avait déjà fait au-delà du bout.
    fn hand_over(
        &self,
        ctx: &mut MachineContext,
        from: GridPos,
        forward: IVec3,
        excess: f32,
    ) -> bool {
        let to = from.offset(forward);
        let Some(next) = self.segment(ctx, to) else {
            return false;
        };
        if next.forward == -forward || ctx.grids.read(to, |e| belt_load(e).is_none()) != Some(true)
        {
            return false;
        }
        let rate = Self::rate(ctx, to, next);
        let entry = if next.forward == forward {
            FROM_BEHIND
        } else {
            FROM_SIDE
        };
        let motion = BeltMotion {
            progress: entry + excess.clamp(0.0, rate),
            rate,
            since: ctx.tick(),
        };
        let Some(stack) = ctx.grids.write(from, belt_take).flatten() else {
            return false;
        };
        ctx.grids.write(to, |e| {
            if belt_put(e, stack).is_ok() {
                write_motion(e, motion);
            }
        });
        // Son propre tick fixera son but et son arrivée.
        ctx.reschedule(to, 1);
        true
    }

    /// La place est libre : les courroies chargées qui mènent ici réessaient.
    fn wake_feeders(&self, ctx: &mut MachineContext, at: GridPos) {
        for offset in FLAT_SIDES {
            let from = at.offset(offset);
            if self
                .segment(ctx, from)
                .is_some_and(|s| s.forward == -offset)
                && ctx.grids.read(from, |e| belt_load(e).is_some()) == Some(true)
            {
                ctx.schedule(from, 1);
            }
        }
    }
}

impl BlockBehavior for Belt {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            let Some(Segment { impact, .. }) = self.segment(ctx, at) else {
                continue;
            };
            ctx.grids.write_or_create(at, |e| {
                let caps = e.caps_mut();
                let inventory = caps.inventory.get_or_insert_with(|| Inventory::new(1));
                if inventory.slots.is_empty() {
                    inventory.slots.resize(1, None);
                }
                let kinetic = caps.kinetic.get_or_insert(Kinetic {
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
            self.sync(ctx, at);
        }
    }

    fn speed_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            self.sync(ctx, at);
        }
    }
}

/// L'établi de pose : il ne fait que garder sa pile.
pub(crate) struct Depot;

impl BlockBehavior for Depot {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.grids.write_or_create(at, |e| {
                let inventory = e
                    .caps_mut()
                    .inventory
                    .get_or_insert_with(|| Inventory::new(1));
                if inventory.slots.is_empty() {
                    inventory.slots.resize(1, None);
                }
            });
        }
    }
}

#[cfg(test)]
mod tests;
