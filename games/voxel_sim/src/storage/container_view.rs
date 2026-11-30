//! Le conteneur ouvert, tel que la fenêtre le voit : coffre, four, alambic, sac à dos, wagon.
//!
//! Le serveur sait ce que chaque joueur a ouvert (`PlayerState::open`). À la fin de chaque image,
//! il décrit ce conteneur dans une [`ContainerView`] : ses cases, leur disposition (améliorations,
//! filtres), les améliorations coupées d'un sac, les jauges d'un four ou d'un alambic, la sorte et
//! le feu d'un wagon. Comme les autres vues (`net/player_view.rs`), elle n'est envoyée que si elle
//! a changé (`ServerMsg::Container`), et `None` quand plus rien n'est ouvert.
//!
//! Les écrans dessinent cette vue ; leurs gestes partent en messages : les clics de cases
//! (`SlotClick`, lot 2), les boutons Déposer, Compléter, Tout prendre et Trier (`ContainerOp`), les
//! améliorations d'un sac coupées d'un clic (`ToggleUpgrade`), l'artisanat (`Craft`).
//!
//! Le contrôleur de stockage, qui réunit plusieurs coffres, n'a pas encore de vue : son écran lit
//! le serveur (sous-lot 3d-2).

use engine_voxel::{FurnaceState, ItemStack as StoredStack, Layout};
use glam::IVec3;
use serde::{Deserialize, Serialize};

use crate::player::inventory::ItemStack;
use crate::player::players::OpenContainer;
use crate::storage::ui::Target;
use crate::vehicles::carts::{Cart, CartKind};

/// Ce que la fenêtre montre du conteneur ouvert.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ContainerView {
    /// Toutes les cases, objets par identifiant texte (comme dans l'entité du bloc).
    pub raw: Vec<Option<StoredStack>>,
    pub layout: Layout,
    /// Les améliorations coupées d'un sac (un bit par emplacement).
    pub disabled: u32,
    /// Un conteneur à paliers ou un sac : bandeau d'améliorations et filtres.
    pub tiered: bool,
    /// Un four : le feu restant et la cuisson (0 à 1).
    pub furnace: [f32; 2],
    /// Un alambic : l'avancement (0 à 1).
    pub brewing: f32,
    /// Une machine à données ou une cuve.
    pub processor: ProcessorView,
    /// Un wagon : sa sorte et son feu (une locomotive).
    pub cart: Option<(CartKind, f32)>,
}

/// Ce que la fenêtre montre d'une machine à données, en plus de ses cases.
#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct ProcessorView {
    /// L'avancement de la recette (0 à 1).
    pub progress: f32,
    /// La vitesse qui l'entraîne (tr/min) : la sienne, ou celle de l'outil d'une cuve.
    pub speed: f32,
    /// La chaleur reçue du bloc du dessous.
    pub heat: u8,
    /// Ses réservoirs : (fluide, quantité, contenance).
    pub tanks: Vec<(Option<String>, u32, u32)>,
}

impl ContainerView {
    /// La pile d'une case, en pile du jeu (`None` si vide, ou objet inconnu : mod absent).
    pub fn stack(&self, items: &engine_voxel::ItemRegistry, index: usize) -> Option<ItemStack> {
        let stored = self.raw.get(index)?.as_ref()?;
        Some(ItemStack {
            item: items.id(&stored.item)?,
            count: stored.count,
            damage: stored.damage,
        })
    }
}

fn ratio(done: f32, total: f32) -> f32 {
    if total > 0.0 {
        (done / total).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

impl crate::server::VoxelServer {
    // (lot 4b) Méthodes du serveur.
    /// Le conteneur ouvert par le joueur courant, décrit pour sa fenêtre.
    pub fn open_container_view(&mut self) -> Option<ContainerView> {
        let mut processor = ProcessorView::default();
        let (target, furnace, brewing, cart) = match self.players.me().open? {
            OpenContainer::Chest(pos) => (Target::Block(pos), [0.0; 2], 0.0, None),
            OpenContainer::Machine(pos) => {
                processor = self.processor_view(pos);
                let (furnace, brewing) = {
                    let streamer = self.streamer();
                    let entity = streamer.block_entity(pos)?;
                    let state = FurnaceState::read(entity);
                    let (done, total) = engine_voxel::brew_progress(entity);
                    (
                        [
                            ratio(state.burn_left as f32, state.burn_total as f32),
                            ratio(state.progress as f32, state.cook_total as f32),
                        ],
                        ratio(f32::from(done), f32::from(total)),
                    )
                };
                (Target::Block(pos), furnace, brewing, None)
            }
            OpenContainer::Cart(entity) => {
                let cart = self.ecs.get::<Cart>(entity).map(|c| (c.kind, c.burn))?;
                (Target::Cart(entity), [0.0; 2], 0.0, Some(cart))
            }
            OpenContainer::Bag(number) => (Target::Bag(number), [0.0; 2], 0.0, None),
            OpenContainer::Car(car, pos) => (Target::Car(car, pos), [0.0; 2], 0.0, None),
            OpenContainer::Controller(_) => return None,
        };
        let shown = self.open_contents(target)?;
        Some(ContainerView {
            raw: shown.0,
            layout: shown.1,
            disabled: shown.2,
            tiered: shown.3,
            furnace,
            brewing,
            processor,
            cart,
        })
    }

    /// La machine à données ou le foyer en `pos` (tout est nul pour une autre machine).
    fn processor_view(&self, pos: IVec3) -> ProcessorView {
        let streamer = self.streamer();
        let world = streamer.world();
        let block = self.registry.def(world.block(pos));
        if block.burner.is_some() {
            // Un foyer : l'avancement est ce qu'il reste de son combustible.
            return ProcessorView {
                progress: streamer
                    .block_entity(pos)
                    .map_or(0.0, engine_voxel::burner_progress),
                heat: block.heat,
                ..ProcessorView::default()
            };
        }
        let Some(def) = block.processor.as_ref() else {
            return ProcessorView::default();
        };
        let Some(entity) = streamer.block_entity(pos) else {
            return ProcessorView::default();
        };
        // Une cuve tourne à la vitesse de l'outil posé au-dessus.
        let motor = if def.own_motor() {
            Some(entity)
        } else {
            let above = pos + IVec3::Y;
            let tooled = self.registry.def(world.block(above)).head.is_some();
            tooled.then(|| streamer.block_entity(above)).flatten()
        };
        let speed = motor
            .and_then(|e| e.caps.as_ref()?.kinetic.as_ref())
            .map_or(0.0, |k| k.speed.abs());
        let tanks = entity.caps.as_ref().map_or_else(Vec::new, |c| {
            c.tanks
                .iter()
                .map(|t| (t.fluid.clone(), t.amount, t.capacity))
                .collect()
        });
        ProcessorView {
            progress: engine_voxel::processor_progress(entity),
            speed,
            heat: self.registry.def(world.block(pos - IVec3::Y)).heat,
            tanks,
        }
    }

    /// `Craft` : fabriquer avec la grille du joueur courant, ou une recette du livre de recettes.
    pub fn craft(&mut self, size: u8, recipe: Option<u32>) {
        // La grille 3 × 3 est celle de l'établi : il faut qu'il soit ouvert (celle de l'inventaire
        // est de 2 × 2).
        let allowed = if self.players.me().screen == Some(crate::server::screens::Screen::Workbench)
        {
            3
        } else {
            2
        };
        let size = usize::from(size).clamp(2, 3);
        if size > allowed {
            log::warn!("artisanat 3 × 3 refusé : pas d'établi ouvert");
            return;
        }
        let items = self.content.items.clone();
        let made = match recipe {
            None => {
                let grid = self.players.me_mut().inventory.craft_grid(size);
                let Some(recipe) = self.content.recipes.find(&grid, size).cloned() else {
                    return;
                };
                self.players
                    .me_mut()
                    .inventory
                    .take_craft_result(&recipe, size, &items)
                    .then(|| recipe.result())
            }
            Some(index) => {
                let Some(recipe) = self.content.recipes.iter().nth(index as usize).cloned() else {
                    log::warn!("recette inconnue ({index}) : ignorée");
                    return;
                };
                if recipe.grid_size() > size {
                    return;
                }
                self.players
                    .me_mut()
                    .inventory
                    .craft_from_book(&recipe, &items)
                    .map(|_| recipe.result())
            }
        };
        if let Some((item, count)) = made {
            self.players.me_mut().quest_book.note_crafted(item, count);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn view(raw: Vec<Option<StoredStack>>) -> ContainerView {
        ContainerView {
            layout: Layout::new(raw.len(), 0, 0),
            raw,
            disabled: 0,
            tiered: false,
            furnace: [0.5, 0.25],
            brewing: 0.0,
            processor: ProcessorView::default(),
            cart: None,
        }
    }

    #[test]
    fn a_container_view_survives_postcard() {
        let view = ContainerView {
            cart: Some((CartKind::Locomotive, 12.5)),
            ..view(vec![
                Some(StoredStack {
                    item: "core:stone".into(),
                    count: 12,
                    damage: 0,
                }),
                None,
            ])
        };
        let bytes = postcard::to_allocvec(&view).unwrap();
        assert_eq!(postcard::from_bytes::<ContainerView>(&bytes).unwrap(), view);
    }

    #[test]
    fn gauges_are_ratios_and_an_empty_total_is_zero() {
        assert_eq!(ratio(5.0, 10.0), 0.5);
        assert_eq!(ratio(5.0, 0.0), 0.0);
        assert_eq!(ratio(20.0, 10.0), 1.0);
    }
}

#[cfg(test)]
mod craft_tests {
    use engine_voxel::Ingredient;

    use crate::server::boot::tests::headless;
    use crate::server::screens::Screen;

    #[test]
    fn the_three_by_three_grid_needs_an_open_workbench() {
        let mut server = headless();
        let items = server.content.items.clone();
        // Une recette du livre qui demande la grille 3 × 3, et de quoi la faire plusieurs fois.
        let (index, recipe) = server
            .content
            .recipes
            .iter()
            .enumerate()
            .find(|(_, r)| r.grid_size() == 3)
            .map(|(i, r)| (i as u32, r.clone()))
            .expect("une recette 3 × 3");
        for ingredient in recipe.ingredients() {
            let item = match ingredient {
                Ingredient::Item(item) => *item,
                Ingredient::Any(choices) => choices[0],
            };
            server.players.me_mut().inventory.add(item, 64, &items);
        }
        let (result, _) = recipe.result();
        let count = |server: &crate::server::VoxelServer| {
            server
                .players
                .me()
                .inventory
                .slots
                .iter()
                .flatten()
                .filter(|s| s.item == result)
                .map(|s| s.count)
                .sum::<u32>()
        };
        let before = count(&server);
        server.craft(3, Some(index));
        assert_eq!(count(&server), before, "sans établi : refusé");
        server.players.me_mut().screen = Some(Screen::Workbench);
        server.craft(3, Some(index));
        assert!(count(&server) > before, "devant l'établi : fabriqué");
    }
}
