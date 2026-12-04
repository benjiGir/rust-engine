//! Les **assemblages par étapes** (`sequences:` dans `machine_recipes.ron`) : une pièce passe de
//! machine en machine sur son support, dans l'ordre, et reste entre deux étapes un même objet
//! « en cours » qui retient où il en est (son `damage` : le nombre d'étapes faites).
//!
//! Chaque étape devient une recette ordinaire de son type de machine, marquée d'un [`Stage`] :
//! seules les machines qui travaillent sur un support (courroie, établi de pose) la font.

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use super::{Ingredient, MachineRecipe, qualify};
use crate::items::{ItemId, ItemRegistry};

/// La place d'une recette dans un assemblage par étapes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Stage {
    /// Les étapes déjà faites par la pile qu'elle prend (0 : la pièce de départ).
    pub done: u32,
    /// Les étapes de l'assemblage, répétitions comprises.
    pub total: u32,
}

impl Stage {
    /// Le `damage` que porte ce que l'étape donne : les étapes faites, ou 0 pour le produit fini.
    pub fn made(self) -> u32 {
        if self.done + 1 < self.total {
            self.done + 1
        } else {
            0
        }
    }
}

/// Une étape, telle que l'explorateur de recettes la montre.
#[derive(Debug, Clone, PartialEq)]
pub struct SequenceStep {
    /// Le type de recette de la machine (`mecanique:press`).
    pub kind: String,
    /// Les pièces que la machine ajoute, et leur nombre par objet.
    pub parts: Vec<(Ingredient, u32)>,
    pub ticks: u32,
}

/// Un assemblage par étapes.
#[derive(Debug, Clone, PartialEq)]
pub struct Sequence {
    pub input: Ingredient,
    /// L'objet en cours d'assemblage.
    pub partial: ItemId,
    pub output: (ItemId, u32),
    /// Le nombre de passages par la liste des étapes.
    pub loops: u32,
    pub steps: Vec<SequenceStep>,
}

impl Sequence {
    /// Les étapes à faire en tout.
    pub fn total(&self) -> u32 {
        self.loops * self.steps.len() as u32
    }

    /// Les recettes des machines qu'il faut, avec leur type.
    pub(super) fn recipes(&self) -> impl Iterator<Item = (&str, MachineRecipe)> {
        let total = self.total();
        (0..total).map(move |done| {
            let step = &self.steps[done as usize % self.steps.len()];
            let base = match done {
                0 => self.input.clone(),
                _ => Ingredient::Item(self.partial),
            };
            let made = if done + 1 < total {
                (self.partial, 1)
            } else {
                self.output
            };
            let mut inputs = vec![(base, 1)];
            inputs.extend(step.parts.iter().cloned());
            let recipe = MachineRecipe {
                inputs,
                outputs: vec![made],
                ticks: step.ticks,
                energy: 0,
                extras: Vec::new(),
                fluid_inputs: Vec::new(),
                fluid_outputs: Vec::new(),
                heat: 0,
                vein: None,
                sample: None,
                stage: Some(Stage { done, total }),
            };
            (step.kind.as_str(), recipe)
        })
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SequenceEntry {
    input: String,
    partial: String,
    output: (String, u32),
    #[serde(default = "once")]
    loops: u32,
    steps: Vec<StepEntry>,
}

fn once() -> u32 {
    1
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct StepEntry {
    machine: String,
    #[serde(default)]
    add: Vec<(String, u32)>,
    #[serde(default)]
    time: f32,
}

impl SequenceEntry {
    pub(super) fn parse(
        self,
        namespace: &str,
        origin: &str,
        items: &ItemRegistry,
    ) -> Result<Sequence> {
        let item = |name: &str| {
            let key = qualify(name, namespace);
            items
                .id(&key)
                .with_context(|| format!("{origin} : objet inconnu « {key} »"))
        };
        let ingredient = |name: &str| {
            Ingredient::parse(name, namespace, items).with_context(|| origin.to_string())
        };
        let (input, partial) = (ingredient(&self.input)?, item(&self.partial)?);
        if self.steps.len() < 2 || !(1..=64).contains(&self.loops) {
            bail!("{origin} : un assemblage a au moins deux étapes, répétées de 1 à 64 fois");
        }
        if input.matches(partial) {
            bail!("{origin} : l'objet en cours ne peut pas être la pièce de départ");
        }
        let steps = self
            .steps
            .into_iter()
            .map(|step| {
                Ok(SequenceStep {
                    kind: qualify(&step.machine, namespace),
                    parts: step
                        .add
                        .iter()
                        .map(|(name, n)| Ok((ingredient(name)?, *n)))
                        .collect::<Result<_>>()?,
                    ticks: (step.time * 20.0).round().max(0.0) as u32,
                })
            })
            .collect::<Result<_>>()?;
        Ok(Sequence {
            input,
            partial,
            output: (item(&self.output.0)?, self.output.1),
            loops: self.loops,
            steps,
        })
    }
}
