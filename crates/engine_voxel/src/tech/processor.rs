//! La **machine à données** (`behavior: "core:processor"`) : elle transforme le contenu de ses
//! cases d'entrée (et de son réservoir) selon les recettes d'un type (`machine_recipes.ron`),
//! d'autant plus vite que sa rotation est rapide. Un mod n'a rien à scripter : il écrit
//! `processor:` dans `blocks.ron`.
//!
//! Elle existe sous quatre formes :
//! - **autonome** (`processor: (recipes: "...")` et `kinetic:`) : une meule, une presse ;
//! - **assembleur en grille** (`processor: (grid: true, inputs: 9)` et `kinetic:`) : il fait les
//!   recettes d'artisanat du motif posé dans ses cases (`crafter.rs`) ;
//! - **fourneau** (`processor: (recipes: "...", stove: true)`, sans `kinetic:`) : il cuit sans
//!   rotation, à la seule chaleur du bloc du dessous (une marmite) ;
//! - **cuve** (`processor:` sans `recipes`) : elle garde le contenu, et l'**outil** posé au-dessus
//!   (`head: (recipes: "...")` et `kinetic:`) donne le type de recette et la vitesse.
//!
//! Le bloc **sous** la machine ou la cuve peut la chauffer (`heat:`). Un [`burner`] ne chauffe
//! qu'en brûlant un combustible : la machine du dessus le réveille quand elle a froid.
//!
//! La machine dort tant qu'elle n'a rien à faire. Une case modifiée, un transport d'objets ou de
//! fluide, un voisin qui change ou un changement de vitesse la réveillent.

use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

use glam::IVec3;
use serde::Deserialize;

use crate::block::BlockId;
use crate::chunk::BlockEntity;
use crate::grid::{GridId, GridPos};
use crate::items::{ItemId, ItemRegistry};
use crate::registry::{BlockRegistry, InventoryPorts};
use crate::tech::belt::Belt;
use crate::tech::capabilities::{
    Capabilities, FluidTank, Inventory, Io, ItemStack, Kinetic, Sides,
};
use crate::tech::crafting::{MachineRecipe, MachineRecipes, Recipes, Smelting};
use crate::tech::kinetics::def::KineticDef;
use crate::tech::machines::{BlockBehavior, MachineContext, Machines};
use veins::VeinField;

pub(crate) mod blower;
pub mod boiler;
pub mod burner;
pub(crate) mod carrier;
pub mod coil;
mod crafter;
pub mod lore;
mod pourer;
pub mod veins;

/// Le nom du comportement dans `blocks.ron`.
pub const PROCESSOR: &str = "core:processor";
/// Au plus ce nombre de cases d'entrée, et autant de sortie.
const MAX_SIDE: usize = 9;

/// Le réglage d'une machine à données, ou d'une cuve (sans `recipes`).
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ProcessorDef {
    /// Le type de recette (`press` devient `mon_mod:press`). Sans lui, le bloc est une cuve :
    /// l'outil posé au-dessus (`head:`) le donne.
    #[serde(default)]
    pub recipes: Option<String>,
    /// Les cases d'entrée, puis les cases de sortie, dans l'inventaire.
    #[serde(default = "one")]
    pub inputs: usize,
    #[serde(default = "one")]
    pub outputs: usize,
    /// La contenance (mB) du réservoir d'entrée et de celui de sortie (0 : aucun).
    #[serde(default)]
    pub fluid_input: u32,
    #[serde(default)]
    pub fluid_output: u32,
    /// Le nombre de réservoirs de sortie, chacun de la contenance `fluid_output` : une recette
    /// qui donne plusieurs fluides les range chacun dans le sien (1 par défaut).
    #[serde(default = "one")]
    pub output_tanks: usize,
    /// La vitesse (tr/min) à laquelle un tick de jeu avance la recette d'un tick.
    #[serde(default = "reference_speed")]
    pub speed: f32,
    /// Posée sur une courroie ou un établi de pose, la machine travaille leur pile (voir
    /// `processor/carrier.rs`) au lieu de ses cases.
    #[serde(default)]
    pub on_carrier: bool,
    /// Un assembleur en grille : ses neuf cases d'entrée forment une grille d'artisanat (voir
    /// `processor/crafter.rs`).
    #[serde(default)]
    pub grid: bool,
    /// Un fourneau : pas de rotation, un tick de recette par tick de jeu tant qu'il est chauffé.
    #[serde(default)]
    pub stove: bool,
    /// Une machine du savoir, qui récrit les données d'un objet (voir `processor/lore.rs`).
    #[serde(default)]
    pub lore: Option<lore::LoreDef>,
}

/// Un **outil** de cuve (`head:`) : posé au-dessus d'elle, il y fait les recettes de son type.
#[derive(Debug, Clone, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct HeadDef {
    pub recipes: String,
    #[serde(default = "reference_speed")]
    pub speed: f32,
}

fn one() -> usize {
    1
}

fn reference_speed() -> f32 {
    16.0
}

fn check_speed(speed: f32) -> Result<(), &'static str> {
    if speed.is_finite() && speed > 0.0 {
        Ok(())
    } else {
        Err("`speed` doit être positive")
    }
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
        if self.grid
            && (self.recipes.is_some()
                || self.inputs != 9
                || self.outputs != 1
                || self.fluid_input > 0
                || self.fluid_output > 0)
        {
            return Err(
                "`grid` : neuf cases d'entrée (`inputs: 9`), une de sortie, ni `recipes` ni fluide",
            );
        }
        if let Some(lore) = &self.lore {
            let fits = self.recipes.is_none()
                && !self.grid
                && self.outputs == 1
                && match lore.work {
                    lore::LoreWork::Strip => {
                        !self.on_carrier && self.inputs == 1 && self.fluid_output > 0
                    }
                    lore::LoreWork::Inscribe => {
                        self.on_carrier && self.inputs == 1 && self.fluid_input > 0
                    }
                    lore::LoreWork::Copy => {
                        !self.on_carrier && self.inputs == 2 && self.fluid_input > 0
                    }
                }
                && (self.fluid_input == 0 || self.fluid_output == 0);
            if !fits {
                return Err(
                    "`lore:` : sans `recipes` ; Strip (1 entrée, `fluid_output`), Inscribe \
                     (`on_carrier`, 1 entrée, `fluid_input`), Copy (2 entrées, `fluid_input`)",
                );
            }
        }
        if self.stove
            && (self.recipes.is_none()
                || self.on_carrier
                || self.grid
                || self.lore.is_some()
                || kinetic.is_some())
        {
            return Err("`stove` : des `recipes`, sans `kinetic`, `on_carrier`, `grid` ni `lore`");
        }
        match (self.own_motor() && !self.stove, kinetic) {
            (true, k) if k.is_none_or(|k| k.impact <= 0.0) => {
                return Err("une machine à données demande un `kinetic:` avec un `impact`");
            }
            (false, Some(_)) if !self.stove => {
                return Err("une cuve (`processor:` sans `recipes`) n'a pas de `kinetic:`");
            }
            _ => {}
        }
        if self.on_carrier && self.recipes.is_none() && self.lore.is_none() {
            return Err("`on_carrier` demande des `recipes`");
        }
        if ports {
            return Err("les ports d'une machine à données viennent de `processor:`");
        }
        if !(1..=MAX_SIDE).contains(&self.inputs) || !(1..=MAX_SIDE).contains(&self.outputs) {
            return Err("`processor:` : de 1 à 9 cases d'entrée et de sortie");
        }
        check_speed(self.speed)
    }

    /// La machine tourne-t-elle avec son propre arbre (une cuve prend celui de son outil) ?
    pub fn own_motor(&self) -> bool {
        self.recipes.is_some() || self.grid || self.lore.is_some()
    }

    /// Le nombre de cases de son inventaire.
    pub fn slots(&self) -> usize {
        self.inputs + self.outputs
    }

    /// Ses réservoirs, dans l'ordre : (contenance, rôle dans les réseaux).
    fn tanks(&self) -> impl Iterator<Item = (u32, Io)> {
        let outputs = if self.fluid_output > 0 {
            self.output_tanks
        } else {
            0
        };
        (self.fluid_input > 0)
            .then_some((self.fluid_input, Io::In))
            .into_iter()
            .chain(std::iter::repeat_n((self.fluid_output, Io::Out), outputs))
    }

    /// Le numéro du réservoir d'entrée et de celui de sortie, s'ils existent.
    fn input_tank(&self) -> Option<usize> {
        (self.fluid_input > 0).then_some(0)
    }

    /// Les numéros des réservoirs de sortie.
    fn output_tanks(&self) -> std::ops::Range<usize> {
        let first = usize::from(self.fluid_input > 0);
        let count = if self.fluid_output > 0 {
            self.output_tanks
        } else {
            0
        };
        first..first + count
    }

    /// Le réservoir où va chaque fluide produit : celui qui le contient déjà, sinon un vide
    /// pas encore pris, avec de la place pour la quantité. `None` : la recette ne tient pas.
    fn route_outputs(&self, tanks: &[FluidTank], recipe: &MachineRecipe) -> Option<Vec<usize>> {
        let mut taken: Vec<usize> = Vec::new();
        for (fluid, amount) in &recipe.fluid_outputs {
            let room = |t: &FluidTank| t.capacity.saturating_sub(t.amount) >= *amount;
            let index = self.output_tanks().find(|&i| {
                !taken.contains(&i)
                    && tanks
                        .get(i)
                        .is_some_and(|t| t.fluid.as_deref() == Some(fluid) && room(t))
            });
            let index = index.or_else(|| {
                self.output_tanks().find(|&i| {
                    !taken.contains(&i)
                        && tanks.get(i).is_some_and(|t| t.fluid.is_none() && room(t))
                })
            })?;
            taken.push(index);
        }
        Some(taken)
    }

    /// Ce que les réseaux d'objets voient d'elle : seuls les ingrédients de ses recettes entrent
    /// (une cuve prend tout), et chaque objet n'occupe qu'une case d'entrée, pour laisser les
    /// autres aux autres.
    pub(crate) fn ports(&self) -> InventoryPorts {
        // Le modèle d'une machine du savoir se pose à la main : les tubes n'y touchent pas.
        if let Some(lore) = &self.lore {
            let (inputs, outputs) = match lore.work {
                lore::LoreWork::Strip => (vec![0], vec![1]),
                lore::LoreWork::Inscribe => (Vec::new(), Vec::new()),
                lore::LoreWork::Copy => (vec![1], vec![2]),
            };
            return InventoryPorts {
                inputs,
                outputs,
                ..InventoryPorts::default()
            };
        }
        InventoryPorts {
            inputs: (0..self.inputs).collect(),
            outputs: (self.inputs..self.slots()).collect(),
            accepts: self.recipes.clone(),
            filter: None,
            distinct: self.inputs > 1 && !self.grid,
            pattern: self.grid,
        }
    }
}

impl HeadDef {
    /// Ce qui va avec `head:` dans la définition d'un bloc.
    pub(crate) fn check(
        &self,
        behavior: Option<&str>,
        kinetic: Option<&KineticDef>,
    ) -> Result<(), &'static str> {
        if behavior.is_some() {
            return Err("un outil de cuve (`head:`) n'a pas de `behavior`");
        }
        if kinetic.is_none_or(|k| k.impact <= 0.0) {
            return Err("un outil de cuve demande un `kinetic:` avec un `impact`");
        }
        check_speed(self.speed)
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

/// Compteur de fabrications terminées : permet de voir aussi une recette finie en un tick.
/// Les anciennes sauvegardes à huit octets commencent naturellement à zéro.
pub fn processor_cycles(entity: &BlockEntity) -> u32 {
    entity
        .data
        .get(8..12)
        .and_then(|b| b.try_into().ok())
        .map_or(0, u32::from_le_bytes)
}

fn write_progress(entity: &mut BlockEntity, done: f32, total: f32) {
    let cycles = processor_cycles(entity);
    entity.data = [done, total]
        .iter()
        .flat_map(|v| v.to_le_bytes())
        .chain(cycles.to_le_bytes())
        .collect();
}

fn complete_progress(entity: &mut BlockEntity) {
    let cycles = processor_cycles(entity).wrapping_add(1);
    write_progress(entity, 0., 0.);
    entity.data[8..12].copy_from_slice(&cycles.to_le_bytes());
}

/// Un nombre de 0 à 1 (exclu) tiré de `seed`, différent pour chaque `index`.
fn roll(seed: u64, index: usize) -> f32 {
    let mut x = seed.wrapping_add((index as u64 + 1).wrapping_mul(0x9E37_79B9_7F4A_7C15));
    x = (x ^ (x >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x = (x ^ (x >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
    x ^= x >> 31;
    (x >> 40) as f32 / (1u64 << 24) as f32
}

/// Ce qui entraîne la machine à cet instant.
struct Drive<'a> {
    recipes: &'a str,
    /// De combien de ticks de recette elle avance par tick de jeu.
    rate: f32,
    heat: u8,
    /// La veine sous la machine, si elle est posée au sol sur l'une d'elles.
    vein: Option<&'a str>,
}

/// La recette à faire et ce qu'elle prendra dans les entrées : (case, nombre).
struct Job<'a> {
    recipe: &'a MachineRecipe,
    takes: Vec<(usize, u32)>,
}

/// Où ranger des produits : (case, objet, nouveau nombre).
type Puts = Vec<(usize, ItemId, u32)>;

struct Processor {
    def: Arc<ProcessorDef>,
    /// La demande de rotation d'une machine autonome (`None` : une cuve).
    impact: Option<f32>,
    blocks: Arc<BlockRegistry>,
    items: Arc<ItemRegistry>,
    recipes: Arc<MachineRecipes>,
    /// Les recettes d'artisanat, pour les assembleurs en grille.
    crafting: Arc<Recipes>,
    workers: Rc<carrier::Workers>,
    veins: Arc<VeinField>,
}

impl Processor {
    /// Les recettes à suivre, la vitesse et la chaleur, d'après le bloc, son outil et le bloc
    /// du dessous. `None` : une cuve sans outil.
    fn drive(&self, ctx: &MachineContext, at: GridPos) -> Option<Drive<'_>> {
        let below = ctx.block(at.offset(IVec3::NEG_Y));
        // Un gisement ne se fore que depuis le sol du monde : ni en l'air, ni sur un véhicule.
        let grounded = at.grid == GridId::WORLD && below != BlockId::AIR;
        let vein = grounded
            .then(|| self.veins.at(at.pos))
            .flatten()
            .map(|v| v.key.as_str());
        let heat = self.blocks.def(below).heat;
        let (recipes, reference, motor) = match &self.def.recipes {
            Some(recipes) => (recipes.as_str(), self.def.speed, at),
            None => {
                let above = at.offset(IVec3::Y);
                let head = self.blocks.def(ctx.block(above)).head.as_deref()?;
                (head.recipes.as_str(), head.speed, above)
            }
        };
        let rpm = ctx
            .grids
            .read(motor, |e| {
                e.caps.as_ref()?.kinetic.as_ref().map(|k| k.speed)
            })
            .flatten()
            .unwrap_or(0.0);
        let rate = if self.def.stove {
            1.0
        } else {
            rpm.abs() / reference
        };
        Some(Drive {
            recipes,
            rate,
            heat,
            vein,
        })
    }

    /// Le contenu des cases d'entrée. Un objet usé ou inconnu ne sert d'ingrédient à rien.
    fn usable(&self, slots: &[Option<ItemStack>]) -> Vec<Option<(ItemId, u32)>> {
        slots
            .iter()
            .take(self.def.inputs)
            .map(|slot| {
                let stack = slot.as_ref().filter(|s| s.damage == 0)?;
                Some((self.items.id(&stack.item)?, stack.count))
            })
            .collect()
    }

    /// La recette à faire : parmi celles que la chaleur, les entrées et le réservoir permettent et
    /// dont les produits tiennent, la plus exigeante (ingrédients, fluide et chaleur comptés), la
    /// première déclarée à égalité.
    fn job<'a>(&'a self, caps: &Capabilities, drive: &Drive) -> Option<Job<'a>> {
        let slots = &caps.inventory.as_ref()?.slots;
        let held = self.usable(slots);
        let demands =
            |r: &MachineRecipe| r.inputs.len() + r.fluid_inputs.len() + usize::from(r.heat > 0);
        let mut best: Option<Job<'a>> = None;
        for recipe in self.recipes.recipes(drive.recipes) {
            let beaten = best
                .as_ref()
                .is_some_and(|b| demands(b.recipe) >= demands(recipe));
            // Les étapes d'assemblage ne se font que sur un support.
            let staged = recipe.stage.is_some();
            let elsewhere = recipe.vein.is_some() && recipe.vein.as_deref() != drive.vein;
            if beaten
                || staged
                || elsewhere
                || recipe.heat > drive.heat
                || !self.has_fluid(&caps.tanks, recipe)
            {
                continue;
            }
            let Some(takes) = recipe.take_from(&held) else {
                continue;
            };
            // Il faut la place pour tout, produits au hasard compris.
            let every = recipe
                .outputs
                .iter()
                .copied()
                .chain(recipe.extras.iter().map(|x| (x.0, x.1)));
            if self.stow(slots, every).is_some() && self.has_room(&caps.tanks, recipe) {
                best = Some(Job { recipe, takes });
            }
        }
        best
    }

    /// Le réservoir d'entrée contient-il ce que la recette consomme ?
    fn has_fluid(&self, tanks: &[FluidTank], recipe: &MachineRecipe) -> bool {
        recipe.fluid_inputs.iter().all(|(fluid, amount)| {
            self.def
                .input_tank()
                .and_then(|i| tanks.get(i))
                .is_some_and(|t| t.fluid.as_deref() == Some(fluid) && t.amount >= *amount)
        })
    }

    /// Le réservoir de sortie peut-il recevoir ce que la recette produit ?
    fn has_room(&self, tanks: &[FluidTank], recipe: &MachineRecipe) -> bool {
        self.def.route_outputs(tanks, recipe).is_some()
    }

    /// Où ranger ces produits dans les cases de sortie (`None` : ils ne tiennent pas).
    fn stow(
        &self,
        slots: &[Option<ItemStack>],
        outputs: impl Iterator<Item = (ItemId, u32)>,
    ) -> Option<Puts> {
        let mut puts: Puts = Vec::new();
        for (item, count) in outputs {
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
    fn step(&self, entity: &mut BlockEntity, drive: Option<&Drive>, seed: u64) -> bool {
        let job = drive.and_then(|d| Some((self.job(entity.caps.as_deref()?, d)?, d.rate)));
        let Some((job, rate)) = job else {
            write_progress(entity, 0.0, 0.0);
            return false;
        };
        if rate == 0.0 {
            return false;
        }
        let total = job.recipe.ticks as f32;
        let (mut done, before) = read_progress(entity);
        // Une autre recette a pris la place de celle en cours : elle repart du début.
        if before > 0.0 && before != total {
            done = 0.0;
        }
        done += rate;
        if done < total {
            write_progress(entity, done, total);
            return true;
        }
        complete_progress(entity);
        if let Some(caps) = entity.caps.as_deref_mut() {
            self.finish(caps, &job, seed);
        }
        true
    }

    /// La recette est faite : les entrées partent, les produits arrivent.
    fn finish(&self, caps: &mut Capabilities, job: &Job, seed: u64) {
        let recipe = job.recipe;
        for (fluid, amount) in &recipe.fluid_inputs {
            if let Some(tank) = self.def.input_tank().and_then(|i| caps.tanks.get_mut(i))
                && tank.fluid.as_deref() == Some(fluid)
            {
                tank.amount = tank.amount.saturating_sub(*amount);
                if tank.amount == 0 {
                    tank.fluid = None;
                }
            }
        }
        if let Some(routes) = self.def.route_outputs(&caps.tanks, recipe) {
            for ((fluid, amount), index) in recipe.fluid_outputs.iter().zip(routes) {
                let tank = &mut caps.tanks[index];
                tank.fluid = Some(fluid.clone());
                tank.amount += amount;
            }
        }
        let Some(inventory) = caps.inventory.as_mut() else {
            return;
        };
        for &(index, count) in &job.takes {
            if let Some(slot) = inventory.slots.get_mut(index)
                && let Some(stack) = slot
            {
                stack.count = stack.count.saturating_sub(count);
                if stack.count == 0 {
                    *slot = None;
                }
            }
        }
        let lucky = recipe
            .extras
            .iter()
            .enumerate()
            .filter(|(i, x)| roll(seed, *i) < x.2)
            .map(|(_, x)| (x.0, x.1));
        let made = recipe.outputs.iter().copied().chain(lucky);
        // La place a été vérifiée pour tous les produits possibles.
        for (index, item, count) in self.stow(&inventory.slots, made).unwrap_or_default() {
            if let Some(slot) = inventory.slots.get_mut(index) {
                *slot = Some(ItemStack {
                    item: self.items.get(item).key.clone(),
                    count,
                    damage: 0,
                });
            }
        }
    }

    /// L'inventaire, les réservoirs et la demande de rotation, que le bloc soit neuf ou relu
    /// d'une sauvegarde.
    fn prepare(&self, entity: &mut BlockEntity) {
        let slots = self.def.slots();
        let caps = entity.caps_mut();
        let inventory = caps.inventory.get_or_insert_with(|| Inventory::new(slots));
        if inventory.slots.len() < slots {
            inventory.slots.resize(slots, None);
        }
        // Les chiffres des données font foi, même pour un bloc sauvegardé avec d'anciens.
        for (index, (capacity, io)) in self.def.tanks().enumerate() {
            if caps.tanks.len() <= index {
                caps.tanks.push(FluidTank::new(capacity));
            }
            let tank = &mut caps.tanks[index];
            tank.capacity = capacity;
            tank.sides = Sides::ALL.with_io(io);
        }
        if let Some(impact) = self.impact {
            let kinetic = caps.kinetic.get_or_insert(Kinetic {
                speed: 0.0,
                stress_capacity: 0.0,
                stress_impact: impact,
                sides: Sides::ALL,
            });
            kinetic.stress_capacity = 0.0;
            kinetic.stress_impact = impact;
        }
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
            if let Some(lore) = &self.def.lore {
                if let Some(delay) = self.lore_tick(ctx, at, lore) {
                    ctx.schedule(at, delay);
                }
                continue;
            }
            if let Some(below) = self.support(ctx, at) {
                if let Some(delay) = self.work_below(ctx, at, below) {
                    ctx.schedule(at, delay);
                }
                continue;
            }
            if self.def.grid {
                let rate = self.rate_at(ctx, at);
                if ctx.grids.write(at, |e| self.assemble(e, rate)) == Some(true) {
                    ctx.schedule(at, 1);
                }
                continue;
            }
            let seed = ctx.random();
            let drive = self.drive(ctx, at);
            if ctx.grids.write(at, |e| self.step(e, drive.as_ref(), seed)) == Some(true) {
                ctx.schedule(at, 1);
            }
            // Sans chaleur : un foyer posé dessous regarde s'il doit s'allumer.
            let below = at.offset(IVec3::NEG_Y);
            if drive.is_some_and(|d| d.heat == 0)
                && self.blocks.def(ctx.block(below)).burner.is_some()
            {
                ctx.schedule(below, 1);
            }
        }
    }
}

/// Un outil de cuve : il ne fait rien lui-même, mais réveille la cuve du dessous quand sa
/// vitesse ou son voisinage change.
struct Head;

impl Head {
    fn wake(ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.schedule(at.offset(IVec3::NEG_Y), 1);
        }
    }
}

impl BlockBehavior for Head {
    fn placed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.mark_network_dirty(at);
        }
        Self::wake(ctx, positions);
    }

    fn neighbor_changed(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        for &at in positions {
            ctx.mark_network_dirty(at);
        }
        Self::wake(ctx, positions);
    }

    fn scheduled_tick(&self, ctx: &mut MachineContext, positions: &[GridPos]) {
        Self::wake(ctx, positions);
    }
}

/// Branche les machines à données, les cuves, leurs outils et les foyers sur leurs blocs.
pub fn register(
    machines: &mut Machines,
    blocks: &Arc<BlockRegistry>,
    items: Arc<ItemRegistry>,
    recipes: Arc<MachineRecipes>,
    smelting: Arc<Smelting>,
    crafting: Arc<Recipes>,
    veins: Arc<VeinField>,
) {
    machines.set_fuels(smelting.clone());
    let mut processors = HashMap::new();
    let head = Rc::new(Head);
    let workers = Rc::new(carrier::Workers::new(
        blocks,
        items.clone(),
        recipes.clone(),
        smelting.clone(),
    ));
    // Les courroies retiennent les piles qu'une machine posée sur elles sait travailler.
    let belt = Rc::new(Belt::new(blocks).with_workers(workers.clone()));
    let coils = Rc::new(coil::Coil {
        workers: workers.clone(),
    });
    let blowers = Rc::new(blower::Blowers {
        workers: workers.clone(),
    });
    for (id, block) in blocks.iter() {
        if block.blower.is_some() {
            machines.register(id, blowers.clone());
        }
        if block.behavior.as_deref() == Some(lore::SIPHON) {
            machines.register(id, Rc::new(lore::Siphon));
        }
        if block.behavior.as_deref() == Some(coil::COIL) {
            machines.register(id, coils.clone());
        }
        if block.belt.is_some() {
            machines.register(id, belt.clone());
        }
        if block.head.is_some() {
            machines.register(id, head.clone());
        }
        if let Some(def) = &block.processor {
            let processor = Processor {
                def: def.clone(),
                impact: block.kinetic.as_ref().map(|k| k.impact),
                blocks: blocks.clone(),
                items: items.clone(),
                recipes: recipes.clone(),
                crafting: crafting.clone(),
                workers: workers.clone(),
                veins: veins.clone(),
            };
            let processor = Rc::new(processor);
            processors.insert(id, processor.clone());
            machines.register(id, processor);
        }
    }
    let processors = Rc::new(processors);
    for (id, block) in blocks.iter() {
        let Some(def) = &block.burner else {
            continue;
        };
        let Some(other) = def.lit.as_ref().or(def.unlit.as_ref()) else {
            continue;
        };
        // Une variante orientée donne la même variante de l'autre bloc.
        let state = block.key.find('[').map_or("", |at| &block.key[at..]);
        let other = format!("{other}{state}");
        let Some(other) = blocks.id(&other) else {
            log::error!("« {} » : le foyer « {other} » n'existe pas", block.key);
            continue;
        };
        let lit = def.unlit.is_some();
        let burner = burner::Burner {
            lit,
            other,
            heat: blocks.def(if lit { id } else { other }).heat,
            blocks: blocks.clone(),
            items: items.clone(),
            smelting: smelting.clone(),
            processors: processors.clone(),
            workers: workers.clone(),
        };
        machines.register(id, Rc::new(burner));
    }
    for (id, block) in blocks.iter() {
        if block.boiler.is_some() {
            let boiler = boiler::Boiler {
                blocks: blocks.clone(),
            };
            machines.register(id, Rc::new(boiler));
        }
    }
}

#[cfg(test)]
mod tests;
