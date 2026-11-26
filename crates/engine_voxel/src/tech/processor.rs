//! La **machine à données** (`behavior: "core:processor"`) : elle transforme le contenu de ses
//! cases d'entrée selon les recettes d'un type (`machine_recipes.ron`), d'autant plus vite que sa
//! rotation est rapide. Un mod n'a rien à scripter : il écrit `processor:` dans `blocks.ron`.
//!
//! La machine dort tant qu'elle n'a rien à faire. Une case modifiée, un transport d'objets ou un
//! changement de vitesse la réveillent.

use std::rc::Rc;
use std::sync::Arc;

use serde::Deserialize;

use crate::chunk::BlockEntity;
use crate::grid::GridPos;
use crate::items::{ItemId, ItemRegistry};
use crate::registry::{BlockRegistry, InventoryPorts};
use crate::tech::capabilities::{Inventory, ItemStack, Kinetic, Sides};
use crate::tech::crafting::{MachineRecipe, MachineRecipes};
use crate::tech::kinetics::def::KineticDef;
use crate::tech::machines::{BlockBehavior, MachineContext, Machines};

/// Le nom du comportement dans `blocks.ron`.
pub const PROCESSOR: &str = "core:processor";
/// Au plus ce nombre de cases d'entrée, et autant de sortie.
const MAX_SIDE: usize = 9;

/// Le réglage d'une machine à données.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessorDef {
    /// Le type de recette (`press` devient `mon_mod:press`).
    pub recipes: String,
    /// Les cases d'entrée, puis les cases de sortie, dans l'inventaire.
    #[serde(default = "one")]
    pub inputs: usize,
    #[serde(default = "one")]
    pub outputs: usize,
    /// La vitesse (tr/min) à laquelle un tick de jeu avance la recette d'un tick.
    #[serde(default = "reference_speed")]
    pub speed: f32,
}

fn one() -> usize {
    1
}

fn reference_speed() -> f32 {
    16.0
}

impl ProcessorDef {
    /// Ce qui va avec `processor:` dans la définition d'un bloc.
    pub(crate) fn check(
        &self,
        behavior: Option<&str>,
        kinetic: Option<&KineticDef>,
        ports: bool,
    ) -> Result<(), &'static str> {
        if behavior != Some(PROCESSOR) {
            return Err("`processor:` demande `behavior: \"core:processor\"`");
        }
        if kinetic.is_none_or(|k| k.impact <= 0.0) {
            return Err("une machine à données demande un `kinetic:` avec un `impact`");
        }
        if ports {
            return Err("les ports d'une machine à données viennent de `processor:`");
        }
        if !(1..=MAX_SIDE).contains(&self.inputs) || !(1..=MAX_SIDE).contains(&self.outputs) {
            return Err("`processor:` : de 1 à 9 cases d'entrée et de sortie");
        }
        if !self.speed.is_finite() || self.speed <= 0.0 {
            return Err("`processor:` : `speed` doit être positive");
        }
        Ok(())
    }

    /// Le nombre de cases de son inventaire.
    pub fn slots(&self) -> usize {
        self.inputs + self.outputs
    }

    /// Ce que les réseaux d'objets voient d'elle : seuls les ingrédients de ses recettes entrent,
    /// et chaque objet n'occupe qu'une case d'entrée, pour laisser les autres aux autres.
    pub(crate) fn ports(&self) -> InventoryPorts {
        InventoryPorts {
            inputs: (0..self.inputs).collect(),
            outputs: (self.inputs..self.slots()).collect(),
            accepts: Some(self.recipes.clone()),
            filter: None,
            distinct: self.inputs > 1,
        }
    }
}

/// L'avancement de la recette en cours, de 0 à 1 (rangé dans les octets libres de l'entité :
/// l'avancement puis la durée, en ticks de recette).
pub fn processor_progress(entity: &BlockEntity) -> f32 {
    let (done, total) = read_progress(entity);
    if total > 0.0 {
        (done / total).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

fn read_progress(entity: &BlockEntity) -> (f32, f32) {
    let number = |i: usize| match entity.data.get(i * 4..i * 4 + 4) {
        Some(&[a, b, c, d]) => f32::from_le_bytes([a, b, c, d]),
        _ => 0.0,
    };
    (number(0), number(1))
}

fn write_progress(entity: &mut BlockEntity, done: f32, total: f32) {
    entity.data = [done, total].iter().flat_map(|v| v.to_le_bytes()).collect();
}

/// Ce qu'une recette changera dans l'inventaire.
struct Job<'a> {
    recipe: &'a MachineRecipe,
    /// Dans les entrées : (case, nombre à retirer).
    takes: Vec<(usize, u32)>,
    /// Dans les sorties : (case, objet, nouveau nombre).
    puts: Vec<(usize, ItemId, u32)>,
}

struct Processor {
    def: Arc<ProcessorDef>,
    impact: f32,
    items: Arc<ItemRegistry>,
    recipes: Arc<MachineRecipes>,
}

impl Processor {
    /// La recette à faire : parmi celles que les entrées permettent et dont les produits tiennent
    /// dans les sorties, la plus exigeante (le plus d'ingrédients), la première déclarée à égalité.
    fn job(&self, slots: &[Option<ItemStack>]) -> Option<Job<'_>> {
        // Un objet usé ou inconnu ne sert d'ingrédient à rien.
        let held: Vec<Option<(ItemId, u32)>> = slots
            .iter()
            .take(self.def.inputs)
            .map(|slot| {
                let stack = slot.as_ref().filter(|s| s.damage == 0)?;
                Some((self.items.id(&stack.item)?, stack.count))
            })
            .collect();
        if held.iter().all(Option::is_none) {
            return None;
        }
        let mut best: Option<Job<'_>> = None;
        for recipe in self.recipes.recipes(&self.def.recipes) {
            if best
                .as_ref()
                .is_some_and(|b| b.recipe.inputs.len() >= recipe.inputs.len())
            {
                continue;
            }
            if let Some(takes) = recipe.take_from(&held)
                && let Some(puts) = self.stow(slots, &recipe.outputs)
            {
                best = Some(Job {
                    recipe,
                    takes,
                    puts,
                });
            }
        }
        best
    }

    /// Où ranger ces produits dans les cases de sortie (`None` : ils ne tiennent pas).
    fn stow(
        &self,
        slots: &[Option<ItemStack>],
        outputs: &[(ItemId, u32)],
    ) -> Option<Vec<(usize, ItemId, u32)>> {
        let mut puts: Vec<(usize, ItemId, u32)> = Vec::new();
        for &(item, count) in outputs {
            let limit = self.items.get(item).max_stack;
            let key = &self.items.get(item).key;
            let mut left = count;
            // Les piles du même objet d'abord, puis les cases vides.
            for empty in [false, true] {
                for index in self.def.inputs..self.def.slots() {
                    if left == 0 {
                        break;
                    }
                    let planned = puts.iter().position(|p| p.0 == index);
                    let have = match (planned, slots.get(index).and_then(Option::as_ref)) {
                        (Some(i), _) if !empty && puts[i].1 == item => puts[i].2,
                        (None, Some(s)) if !empty && s.damage == 0 && s.item == *key => s.count,
                        (None, None) if empty => 0,
                        _ => continue,
                    };
                    let added = left.min(limit.saturating_sub(have));
                    if added == 0 {
                        continue;
                    }
                    left -= added;
                    match planned {
                        Some(i) => puts[i].2 += added,
                        None => puts.push((index, item, have + added)),
                    }
                }
            }
            if left > 0 {
                return None;
            }
        }
        Some(puts)
    }

    /// Un tick de travail ; vrai si la machine doit continuer au tick suivant.
    fn step(&self, entity: &mut BlockEntity) -> bool {
        let speed = entity
            .caps
            .as_ref()
            .and_then(|c| c.kinetic.as_ref())
            .map_or(0.0, |k| k.speed.abs());
        let job = entity
            .caps
            .as_ref()
            .and_then(|c| c.inventory.as_ref())
            .and_then(|i| self.job(&i.slots));
        let Some(job) = job else {
            write_progress(entity, 0.0, 0.0);
            return false;
        };
        if speed == 0.0 {
            return false;
        }
        let total = job.recipe.ticks as f32;
        let (mut done, before) = read_progress(entity);
        // Une autre recette a pris la place de celle en cours : elle repart du début.
        if before > 0.0 && before != total {
            done = 0.0;
        }
        done += speed / self.def.speed;
        if done < total {
            write_progress(entity, done, total);
            return true;
        }
        write_progress(entity, 0.0, 0.0);
        let Some(inventory) = entity.caps.as_mut().and_then(|c| c.inventory.as_mut()) else {
            return false;
        };
        for (index, count) in job.takes {
            if let Some(slot) = inventory.slots.get_mut(index)
                && let Some(stack) = slot
            {
                stack.count = stack.count.saturating_sub(count);
                if stack.count == 0 {
                    *slot = None;
                }
            }
        }
        for (index, item, count) in job.puts {
            if let Some(slot) = inventory.slots.get_mut(index) {
                *slot = Some(ItemStack {
                    item: self.items.get(item).key.clone(),
                    count,
                    damage: 0,
                });
            }
        }
        true
    }

    /// L'inventaire et la demande de rotation, que le bloc soit neuf ou relu d'une sauvegarde.
    fn prepare(&self, entity: &mut BlockEntity) {
        let slots = self.def.slots();
        let caps = entity.caps_mut();
        let inventory = caps.inventory.get_or_insert_with(|| Inventory::new(slots));
        if inventory.slots.len() < slots {
            inventory.slots.resize(slots, None);
        }
        let kinetic = caps.kinetic.get_or_insert(Kinetic {
            speed: 0.0,
            stress_capacity: 0.0,
            stress_impact: self.impact,
            sides: Sides::ALL,
        });
        // Les chiffres des données font foi, même pour un bloc sauvegardé avec d'anciens.
        kinetic.stress_capacity = 0.0;
        kinetic.stress_impact = self.impact;
    }
}

impl BlockBehavior for Processor {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.grids.write_or_create(at, |e| self.prepare(e));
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
            if ctx.grids.write(at, |e| self.step(e)) == Some(true) {
                ctx.schedule(at, 1);
            }
        }
    }
}

/// Branche les machines à données sur leurs blocs.
pub fn register(
    machines: &mut Machines,
    blocks: &BlockRegistry,
    items: Arc<ItemRegistry>,
    recipes: Arc<MachineRecipes>,
) {
    for (id, block) in blocks.iter() {
        if let (Some(def), Some(kinetic)) = (&block.processor, &block.kinetic) {
            let processor = Processor {
                def: def.clone(),
                impact: kinetic.impact,
                items: items.clone(),
                recipes: recipes.clone(),
            };
            machines.register(id, Rc::new(processor));
        }
    }
}

#[cfg(test)]
mod tests;
