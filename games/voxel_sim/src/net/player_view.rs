//! Ce que la fenêtre sait de **son** joueur, et les retours que le serveur lui adresse.
//!
//! Le serveur tient l'état de chaque joueur (`PlayerState`, la vie dans l'ECS). À la fin de chaque
//! image, il en fait deux vues :
//! - [`VitalsView`] : vie, faim, air, feu, coups reçus, expérience, effets en cours ;
//! - [`InventoryView`] : les cases, l'armure, la grille d'artisanat, la case choisie, la pile
//!   tenue.
//!
//! Chacune n'est envoyée que si elle a changé depuis le dernier envoi à ce joueur. Le client les
//! range dans [`ClientPlayer`] : le HUD (barre d'objets, vie, faim, air, expérience, effets) et la
//! main ne lisent plus que lui.
//!
//! Les **retours** d'une action ([`Feedback`]) suivent le même chemin : un son, un message à
//! l'écran, le bras qui frappe. Le code du serveur les adresse au joueur qui agit
//! (`VoxelGame::sound`, `toast`, `punch`), ou aux joueurs proches d'un point (`sound_near`).
//!
//! Le minage et le repas en cours restent une **prédiction** du client (la barre sous le réticule)
//! : ils sont calculés par la fenêtre elle-même, comme aujourd'hui.

use crate::net::protocol::{FlightGauge, TrainGauge};
use std::collections::HashMap;
use std::time::Instant;

use glam::Vec3;
use serde::{Deserialize, Serialize};

use crate::net::protocol::ServerMsg;
use crate::player::inventory::{Inventory, ItemStack, SLOTS, Slot};
use crate::player::players::{PlayerId, PlayerState};
use crate::player::potions::Effect;
use crate::storage::container_view::ContainerView;
use crate::world::sound_ids::BlockSound;

/// La distance (en blocs) jusqu'à laquelle un joueur entend un son placé dans le monde.
pub const HEARING: f32 = 24.0;

/// Un effet en cours, tel que le HUD l'affiche.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct EffectView {
    pub effect: Effect,
    /// Les secondes restantes, arrondies : la vue ne change qu'une fois par seconde.
    pub seconds: u32,
}

/// Les jauges du joueur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct VitalsView {
    /// Vie actuelle et maximale.
    pub health: [f32; 2],
    pub food: f32,
    /// Secondes d'air restantes.
    pub air: f32,
    pub burning: bool,
    /// Le nombre de coups reçus : quand il change, l'écran rougit un instant.
    pub hits: u32,
    /// Niveau et avancement vers le suivant (0 à 1).
    pub level: u32,
    pub progress: f32,
    /// Les points d'expérience (le prix des lots de la table d'enchantement).
    pub points: u32,
    /// La graine des lots de la table d'enchantement : le client calcule les mêmes lots que le
    /// serveur.
    pub enchant_seed: u32,
    /// La rareté choisie à la table de réforge, et la graine de ses tirages.
    pub forge_rarity: u8,
    pub forge_seed: u64,
    /// L'aventure : le palier choisi, les paliers débloqués et ce qui les débloque.
    pub tiers: crate::adventure::tiers::Progress,
    /// La portée de la main (l'équipement l'allonge).
    pub reach: f32,
    /// Le multiplicateur de vitesse de l'équipement (bottes, attributs).
    pub move_speed: f32,
    /// Assez mangé pour courir.
    pub can_sprint: bool,
    /// Les attributs calculés et leurs sources (la fenêtre « Attributs »).
    pub attributes: crate::player::attributes::Attributes,
    pub effects: Vec<EffectView>,
}

/// L'inventaire du joueur.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct InventoryView {
    pub slots: Vec<Option<ItemStack>>,
    pub armor: [Option<ItemStack>; 4],
    pub craft: [Option<ItemStack>; 9],
    pub selected: u8,
    pub cursor: Option<ItemStack>,
}

impl InventoryView {
    /// La protection de l'armure portée.
    pub fn protection(&self, items: &engine_voxel::ItemRegistry) -> u32 {
        crate::player::inventory::armor_protection(&self.armor, items)
    }

    pub fn of(inventory: &Inventory) -> Self {
        Self {
            slots: inventory.slots.to_vec(),
            armor: inventory.armor,
            craft: inventory.craft,
            selected: inventory.selected as u8,
            cursor: inventory.cursor,
        }
    }

    /// Une copie de l'inventaire, pour les lectures de l'interface (ce qu'on peut fabriquer, une
    /// case...). La modifier ne change rien : les gestes partent en messages.
    pub fn as_inventory(&self) -> Inventory {
        let mut inventory = Inventory::default();
        for (to, from) in inventory.slots.iter_mut().zip(&self.slots) {
            *to = *from;
        }
        inventory.armor = self.armor;
        inventory.craft = self.craft;
        inventory.selected = usize::from(self.selected);
        inventory.cursor = self.cursor;
        inventory
    }

    /// La pile d'une case du joueur.
    pub fn slot(&self, slot: Slot) -> Option<ItemStack> {
        match slot {
            Slot::Main(i) => self.slots.get(i).copied().flatten(),
            Slot::Armor(i) => self.armor.get(i).copied().flatten(),
            Slot::Craft(i) => self.craft.get(i).copied().flatten(),
        }
    }

    /// La pile de la case choisie.
    pub fn selected_stack(&self) -> Option<ItemStack> {
        self.slots
            .get(usize::from(self.selected))
            .copied()
            .flatten()
    }
}

impl Default for InventoryView {
    fn default() -> Self {
        Self {
            slots: vec![None; SLOTS],
            armor: [None; 4],
            craft: [None; 9],
            selected: 0,
            cursor: None,
        }
    }
}

/// Jusqu'où se voient un aperçu de chantier et la poussière d'un bâtisseur.
const PREVIEW_REACH: f32 = 96.0;

/// Jusqu'où s'entend un son joué à un bloc par un mod.
const SOUND_REACH: f32 = 24.0;

/// Un son. Les sons de blocs portent le numéro du bloc : le client choisit la matière (bois,
/// pierre...).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Sound {
    Key(String),
    Block { block: u16, kind: BlockSound },
}

impl Sound {
    pub fn key(key: &str) -> Self {
        Self::Key(key.to_string())
    }
}

/// Les mouvements brefs du matériel roulant, adressés dans le repère des voitures.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub enum RailMotion {
    Impact {
        ends: [(engine_voxel::GridId, bool); 2],
        force: u8,
    },
    Release {
        car: engine_voxel::GridId,
        cell: glam::IVec3,
    },
    Derail {
        contacts: [Vec3; 2],
        travel: Vec3,
    },
    Jack {
        base: Vec3,
    },
    FireDoor {
        car: engine_voxel::GridId,
        cell: glam::IVec3,
    },
    SteamJet {
        car: engine_voxel::GridId,
        cell: glam::IVec3,
    },
    FillColumn {
        column: glam::IVec3,
        target: Vec3,
    },
}

/// Un retour du serveur au joueur, après une action ou un événement.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Feedback {
    Sound(Sound),
    /// Un message en bas de l'écran.
    Toast(String),
    /// Le bras du joueur frappe (un geste réussi : poser, utiliser, frapper).
    Punch,
    /// Un jet de poussière d'un bâtisseur vers le bloc qu'il pose.
    Dust {
        from: [i32; 3],
        to: [i32; 3],
    },
    /// Un palier du monde vient d'être débloqué (son nom) : la fenêtre l'annonce avec sa touche.
    TierUnlocked(String),
    /// L'animation d'une pile réellement transférée par un bras de quai.
    DockTransfer {
        arm: glam::IVec3,
        source: Vec3,
        target: Vec3,
        item: String,
    },
    RailMotion(RailMotion),
    Workshop(engine_voxel::WorkshopEffect),
    /// Un son venu d'un point du monde : la fenêtre règle son volume et son côté. `reach` est la
    /// distance où il s'éteint, `pitch` sa hauteur (1 : inchangée).
    SoundAt {
        sound: Sound,
        at: Vec3,
        reach: f32,
        pitch: f32,
    },
}

/// Ce que la fenêtre a reçu de son joueur.
#[derive(Debug, Default)]
pub struct ClientPlayer {
    pub vitals: Option<VitalsView>,
    pub inventory: InventoryView,
    /// Le conteneur ouvert (voir `storage/container_view.rs`).
    pub container: Option<ContainerView>,
    /// Ce que montre l'écran ouvert, quand le serveur seul le sait (voir
    /// `server/screen_actions.rs`).
    pub screen: Option<crate::server::screen_actions::ScreenView>,
    /// La progression des quêtes du joueur (le livre et les quêtes épinglées la lisent).
    pub quests: Option<crate::quests::progress::Progress>,
    /// Les définitions du livre, reçues à son ouverture (`ServerMsg::QuestBook`).
    pub quest_book: Option<std::sync::Arc<crate::quests::Quests>>,
    /// Le moment du dernier coup reçu (quand `hits` a changé).
    hit_at: Option<Instant>,
}

impl ClientPlayer {
    /// La portée du bras (4,5 blocs tant que les jauges ne sont pas arrivées).
    pub fn reach(&self) -> f32 {
        self.vitals.as_ref().map_or(4.5, |v| v.reach)
    }

    /// Range une vue reçue.
    pub fn receive_vitals(&mut self, vitals: VitalsView) {
        if self
            .vitals
            .as_ref()
            .is_some_and(|before| before.hits != vitals.hits)
        {
            self.hit_at = Some(Instant::now());
        }
        self.vitals = Some(vitals);
    }

    /// Les secondes depuis le dernier coup reçu (l'infini s'il n'y en a pas eu).
    pub fn since_hit(&self) -> f32 {
        self.hit_at
            .map_or(f32::INFINITY, |at| at.elapsed().as_secs_f32())
    }
}

/// Ce que le serveur a envoyé en dernier à chaque joueur, pour n'envoyer que ce qui change.
#[derive(Debug, Default)]
pub struct PlayerViews {
    vitals: HashMap<PlayerId, VitalsView>,
    inventories: HashMap<PlayerId, InventoryView>,
    containers: HashMap<PlayerId, Option<ContainerView>>,
    screens: HashMap<PlayerId, Option<crate::server::screen_actions::ScreenView>>,
    quests: HashMap<PlayerId, Option<crate::quests::progress::Progress>>,
    parcels: HashMap<PlayerId, Vec<(u32, crate::logistics::Parcel)>>,
    templates: HashMap<PlayerId, Vec<(u32, crate::templates::TemplateCard)>>,
    previews: HashMap<PlayerId, Vec<crate::templates::Preview>>,
    track_anchors: HashMap<PlayerId, [i32; 3]>,
    driving: HashMap<PlayerId, TrainGauge>,
    piloting: HashMap<PlayerId, FlightGauge>,
    couplings: HashMap<PlayerId, Vec<NetCoupling>>,
    ropes: HashMap<PlayerId, Vec<NetRope>>,
}

/// Les vues d'un joueur à une fin d'image, avant de voir ce qui a changé.
pub struct PlayerUpdate<'a> {
    pub vitals: VitalsView,
    pub inventory: InventoryView,
    pub container: Option<ContainerView>,
    pub screen: Option<crate::server::screen_actions::ScreenView>,
    pub quests: Option<&'a crate::quests::progress::Progress>,
    /// Les chantiers à portée de vue dont l'aperçu est demandé.
    pub previews: Vec<crate::templates::Preview>,
    /// Le tronçon choisi pour tirer une grande voie.
    pub track_anchor: Option<[i32; 3]>,
    /// La vitesse (km/h) de la voiture que le joueur conduit.
    pub driving: Option<TrainGauge>,
    /// Les instruments du poste de pilotage qu'il tient.
    pub piloting: Option<FlightGauge>,
    /// Les attelages de sa dimension.
    pub couplings: Vec<NetCoupling>,
    /// Les cordes de sa dimension.
    pub ropes: Vec<NetRope>,
}

/// Un attelage tel que la fenêtre le dessine : la voiture et le bout (avant : `true`) de chaque
/// côté.
pub type NetCoupling = [(u32, bool); 2];

/// Une corde telle que la fenêtre la dessine : la structure du treuil et le point dans son repère,
/// puis l'autre bout (`None` : un point du monde).
pub type NetRope = ((u32, [f32; 3]), (Option<u32>, [f32; 3]));

#[cfg(test)]
impl PlayerUpdate<'_> {
    /// Les jauges et l'inventaire, rien d'ouvert, pas de quêtes.
    pub fn new(vitals: VitalsView, inventory: InventoryView) -> Self {
        Self {
            vitals,
            inventory,
            container: None,
            screen: None,
            quests: None,
            previews: Vec::new(),
            track_anchor: None,
            driving: None,
            piloting: None,
            couplings: Vec::new(),
            ropes: Vec::new(),
        }
    }
}

impl PlayerViews {
    /// Les messages d'un joueur : seulement ses vues qui ont changé.
    pub fn step(&mut self, id: PlayerId, update: PlayerUpdate<'_>, out: &mut Vec<ServerMsg>) {
        let PlayerUpdate {
            vitals,
            inventory,
            container,
            screen,
            quests,
            previews,
            track_anchor,
            driving,
            piloting,
            couplings,
            ropes,
        } = update;
        if self.ropes.get(&id).map_or(&[][..], Vec::as_slice) != ropes.as_slice() {
            out.push(ServerMsg::Ropes(ropes.clone()));
            self.ropes.insert(id, ropes);
        }
        if self.couplings.get(&id).map_or(&[][..], Vec::as_slice) != couplings.as_slice() {
            out.push(ServerMsg::Couplings(couplings.clone()));
            self.couplings.insert(id, couplings);
        }
        if self.driving.get(&id).copied() != driving {
            match driving {
                Some(gauge) => self.driving.insert(id, gauge),
                None => self.driving.remove(&id),
            };
            out.push(ServerMsg::Driving(driving));
        }
        if self.piloting.get(&id).copied() != piloting {
            match piloting {
                Some(gauge) => self.piloting.insert(id, gauge),
                None => self.piloting.remove(&id),
            };
            out.push(ServerMsg::Piloting(piloting));
        }
        if self.track_anchors.get(&id).copied() != track_anchor {
            match track_anchor {
                Some(cell) => self.track_anchors.insert(id, cell),
                None => self.track_anchors.remove(&id),
            };
            out.push(ServerMsg::TrackAnchor(track_anchor));
        }
        if self.previews.get(&id).map_or(&[][..], Vec::as_slice) != previews.as_slice() {
            self.previews.insert(id, previews.clone());
            out.push(ServerMsg::Previews(previews));
        }
        let known = self.quests.get(&id).and_then(Option::as_ref);
        if known != quests {
            let quests = quests.cloned();
            self.quests.insert(id, quests.clone());
            out.push(ServerMsg::Quests(quests));
        }
        let before = self.screens.get(&id).cloned().flatten();
        if before != screen {
            self.screens.insert(id, screen.clone());
            out.push(ServerMsg::ScreenView(screen));
        }
        // Le contenu des colis que ce joueur voit : avant les cases qui les montrent.
        let parcels = parcels_in(&inventory, container.as_ref());
        if self.parcels.get(&id).map_or(&[][..], Vec::as_slice) != parcels.as_slice() {
            self.parcels.insert(id, parcels.clone());
            out.push(ServerMsg::Parcels(parcels));
        }
        let templates = templates_in(&inventory, container.as_ref());
        if self.templates.get(&id).map_or(&[][..], Vec::as_slice) != templates.as_slice() {
            self.templates.insert(id, templates.clone());
            out.push(ServerMsg::Templates(templates));
        }
        if self.vitals.get(&id) != Some(&vitals) {
            self.vitals.insert(id, vitals.clone());
            out.push(ServerMsg::Vitals(vitals));
        }
        if self.inventories.get(&id) != Some(&inventory) {
            self.inventories.insert(id, inventory.clone());
            out.push(ServerMsg::Inventory(inventory));
        }
        // Rien d'ouvert la première fois : rien à envoyer.
        let before = self.containers.get(&id).cloned().flatten();
        if before != container {
            self.containers.insert(id, container.clone());
            out.push(ServerMsg::Container(container));
        }
    }

    pub fn forget(&mut self, id: PlayerId) {
        self.vitals.remove(&id);
        self.inventories.remove(&id);
        self.containers.remove(&id);
        self.screens.remove(&id);
        self.quests.remove(&id);
        self.parcels.remove(&id);
        self.templates.remove(&id);
        self.previews.remove(&id);
        self.track_anchors.remove(&id);
        self.driving.remove(&id);
        self.piloting.remove(&id);
        self.couplings.remove(&id);
        self.ropes.remove(&id);
    }
}

/// Les numéros d'usure ou de fiche des piles de l'inventaire et du conteneur ouvert.
fn damages_in(inventory: &InventoryView, container: Option<&ContainerView>) -> Vec<u32> {
    let held = inventory
        .slots
        .iter()
        .chain(&inventory.craft)
        .chain([&inventory.cursor])
        .flatten()
        .map(|s| s.damage);
    let open = container
        .iter()
        .flat_map(|c| c.raw.iter().flatten())
        .map(|s| s.damage);
    held.chain(open).collect()
}

/// Les colis parmi ces piles, avec leur contenu.
fn parcels_in(
    inventory: &InventoryView,
    container: Option<&ContainerView>,
) -> Vec<(u32, crate::logistics::Parcel)> {
    let mut parcels: Vec<(u32, crate::logistics::Parcel)> = damages_in(inventory, container)
        .into_iter()
        .filter_map(|damage| {
            let parcel = crate::logistics::parcel_of(damage)?;
            Some((crate::player::item_data::number(damage), parcel))
        })
        .collect();
    parcels.sort_by_key(|(number, _)| *number);
    parcels.dedup_by_key(|(number, _)| *number);
    parcels
}

/// Les gabarits parmi ces piles, résumés.
fn templates_in(
    inventory: &InventoryView,
    container: Option<&ContainerView>,
) -> Vec<(u32, crate::templates::TemplateCard)> {
    let mut cards: Vec<(u32, crate::templates::TemplateCard)> = damages_in(inventory, container)
        .into_iter()
        .filter_map(|damage| {
            let card = crate::templates::card_of(damage)?;
            Some((crate::player::item_data::number(damage), card))
        })
        .collect();
    cards.sort_by_key(|(number, _)| *number);
    cards.dedup_by_key(|(number, _)| *number);
    cards
}

/// Les jauges d'un joueur. `health` vient de l'ECS (le composant `Health` de son entité).
pub fn vitals_of(
    state: &PlayerState,
    health: [f32; 2],
    enchant_seed: u32,
    rules: &crate::player::survival::HungerRules,
) -> VitalsView {
    let (level, _) = state.experience.level();
    VitalsView {
        health,
        food: state.hunger.food,
        air: state.vitals.air,
        burning: state.vitals.burning > 0.0,
        hits: state.vitals.hits,
        level,
        progress: state.experience.progress(),
        points: state.experience.points,
        enchant_seed,
        forge_rarity: state.adventure.forge_rarity,
        forge_seed: state.adventure.forge_seed,
        tiers: state.adventure.progress,
        reach: state.gear.reach(),
        move_speed: state.gear.move_speed(),
        can_sprint: state.hunger.can_sprint(rules),
        attributes: state.gear.attrs().clone(),
        effects: state
            .effects
            .list()
            .iter()
            .map(|active| EffectView {
                effect: active.effect,
                seconds: active.left.max(0.0).ceil() as u32,
            })
            .collect(),
    }
}

impl crate::server::VoxelServer {
    // (lot 4b) Méthodes du serveur.
    /// Fin d'image : chaque joueur reçoit ses jauges et son inventaire s'ils ont changé.
    pub fn replicate_player_views(&mut self) {
        let mut out = Vec::new();
        let ids: Vec<PlayerId> = self.players.iter().map(|p| p.id).collect();
        for id in ids {
            // Le conteneur se décrit avec l'état de ce joueur (son `open`).
            let before = self.players.set_acting(Some(id));
            // Une bibliothèque ouverte range ce que les réseaux déposent dans sa case d'entrée.
            if let Some(crate::server::screens::Screen::Library(pos)) = self.players.me().screen {
                self.absorb_library(pos);
            }
            let container = self.open_container_view();
            let screen = self.screen_view();
            self.players.set_acting(before);
            let Some(player) = self.players.get(id) else {
                continue;
            };
            let health = crate::player::health(&self.ecs, player.entity);
            let vitals = vitals_of(
                player,
                [health.current, health.max],
                self.enchant_seed,
                &self.hunger_rules,
            );
            let inventory = InventoryView::of(&player.inventory);
            let previews = self.previews_near(player.entity);
            let update = PlayerUpdate {
                vitals,
                inventory,
                container,
                screen,
                quests: player.quest_book.progress(),
                previews,
                track_anchor: self.track_anchor(id),
                driving: self.train_gauge(id),
                piloting: self.flight_gauge(id),
                couplings: self.net_couplings(),
                ropes: self.net_ropes(),
            };
            self.sends.player_views.step(id, update, &mut out);
            self.replies.extend(out.drain(..).map(|msg| (id, msg)));
        }
    }

    /// Les aperçus des chantiers assez proches du joueur `entity` pour être vus.
    fn previews_near(&self, entity: engine_ecs::Entity) -> Vec<crate::templates::Preview> {
        let Some(builders) = self.ecs.get_resource::<crate::templates::Builders>() else {
            return Vec::new();
        };
        let eye = crate::player::eye(&self.ecs, entity, 1.0);
        builders
            .previews
            .iter()
            .filter(|p| glam::IVec3::from_array(p.builder).as_vec3().distance(eye) <= PREVIEW_REACH)
            .cloned()
            .collect()
    }

    /// Un jet de poussière du bâtisseur `from` vers le bloc `to`, pour les joueurs proches.
    pub(crate) fn dust(&mut self, from: glam::IVec3, to: glam::IVec3) {
        let near: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|p| {
                crate::player::eye(&self.ecs, p.entity, 1.0).distance(to.as_vec3()) <= PREVIEW_REACH
            })
            .map(|p| p.id)
            .collect();
        for id in near {
            let dust = Feedback::Dust {
                from: from.to_array(),
                to: to.to_array(),
            };
            self.replies.push((id, ServerMsg::Feedback(dust)));
        }
    }

    /// Un son placé en `at`, pour tous les joueurs à portée d'oreille.
    pub fn sound_near(&mut self, sound: Sound, at: Vec3) {
        self.sound_near_pitched(sound, at, 1.0);
    }

    /// Comme [`Self::sound_near`], à une autre hauteur (la voix d'un petit).
    pub fn sound_near_pitched(&mut self, sound: Sound, at: Vec3, pitch: f32) {
        let heard: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|p| {
                crate::player::eye(&self.ecs, p.entity, 1.0).distance_squared(at)
                    <= HEARING * HEARING
            })
            .map(|p| p.id)
            .collect();
        for id in heard {
            let feedback = Feedback::SoundAt {
                sound: sound.clone(),
                at,
                reach: HEARING,
                pitch,
            };
            self.replies.push((id, ServerMsg::Feedback(feedback)));
        }
    }

    /// Le bras du joueur qui agit frappe.
    pub fn punch(&mut self) {
        let id = self.players.current_id();
        self.replies
            .push((id, ServerMsg::Feedback(Feedback::Punch)));
    }

    /// Un message en bas de l'écran du joueur qui agit.
    pub fn toast(&mut self, text: &str) {
        log::info!("{text}");
        let id = self.players.current_id();
        self.replies
            .push((id, ServerMsg::Feedback(Feedback::Toast(text.to_string()))));
    }

    /// Les joueurs proches reçoivent le même effet, y compris l'hôte.
    pub(crate) fn workshop(&mut self, effect: engine_voxel::WorkshopEffect) {
        let origin = effect.origin();
        self.replies.extend(self.players.iter().filter_map(|p| {
            let at = crate::player::body(&self.ecs, p.entity).position;
            (at.distance_squared(origin) <= 64.0 * 64.0)
                .then_some((p.id, ServerMsg::Feedback(Feedback::Workshop(effect))))
        }));
    }

    /// Un son à un endroit du monde, pour les joueurs à moins de [`SOUND_REACH`] blocs.
    pub fn sound_at(&mut self, key: &str, position: glam::Vec3) {
        self.sound_within(key, position, SOUND_REACH);
    }

    /// Un son à un endroit du monde, entendu jusqu'à `reach` blocs.
    pub fn sound_within(&mut self, key: &str, position: glam::Vec3, reach: f32) {
        let near: Vec<_> = self
            .players
            .iter()
            .filter(|p| {
                let body = crate::player::body(&self.ecs, p.entity);
                body.position.distance(position) < reach
            })
            .map(|p| p.id)
            .collect();
        for id in near {
            let feedback = Feedback::SoundAt {
                sound: Sound::key(key),
                at: position,
                reach,
                pitch: 1.0,
            };
            self.replies.push((id, ServerMsg::Feedback(feedback)));
        }
    }

    /// Un son pour le joueur qui agit (celui du message en cours, sinon celui de la fenêtre).
    pub fn sound(&mut self, key: &str) {
        let id = self.players.current_id();
        self.replies
            .push((id, ServerMsg::Feedback(Feedback::Sound(Sound::key(key)))));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn vitals(food: f32, hits: u32) -> VitalsView {
        VitalsView {
            health: [20.0, 20.0],
            food,
            air: 10.0,
            burning: false,
            hits,
            level: 0,
            progress: 0.0,
            points: 0,
            enchant_seed: 0,
            forge_rarity: 0,
            forge_seed: 0,
            tiers: crate::adventure::tiers::Progress::default(),
            reach: 4.5,
            move_speed: 1.0,
            can_sprint: true,
            attributes: crate::player::attributes::Attributes::plain(
                crate::player::attributes::BaseAttributes::default(),
            ),
            effects: Vec::new(),
        }
    }

    #[test]
    fn views_are_sent_only_when_they_change() {
        let mut views = PlayerViews::default();
        let me = PlayerId(0);
        let mut out = Vec::new();
        views.step(
            me,
            PlayerUpdate::new(vitals(20.0, 0), InventoryView::default()),
            &mut out,
        );
        assert_eq!(out.len(), 2, "la première fois : les deux vues");
        out.clear();
        views.step(
            me,
            PlayerUpdate::new(vitals(20.0, 0), InventoryView::default()),
            &mut out,
        );
        assert!(out.is_empty(), "rien n'a changé");
        views.step(
            me,
            PlayerUpdate::new(vitals(19.0, 0), InventoryView::default()),
            &mut out,
        );
        assert!(matches!(out.as_slice(), [ServerMsg::Vitals(v)] if v.food == 19.0));
        out.clear();
        let inventory = InventoryView {
            selected: 3,
            ..InventoryView::default()
        };
        views.step(me, PlayerUpdate::new(vitals(19.0, 0), inventory), &mut out);
        assert!(matches!(out.as_slice(), [ServerMsg::Inventory(i)] if i.selected == 3));
    }

    #[test]
    fn two_players_have_their_own_views() {
        let mut views = PlayerViews::default();
        let mut out = Vec::new();
        views.step(
            PlayerId(0),
            PlayerUpdate::new(vitals(20.0, 0), InventoryView::default()),
            &mut out,
        );
        out.clear();
        views.step(
            PlayerId(1),
            PlayerUpdate::new(vitals(20.0, 0), InventoryView::default()),
            &mut out,
        );
        assert_eq!(
            out.len(),
            2,
            "le second joueur reçoit tout la première fois"
        );
        out.clear();
        views.forget(PlayerId(1));
        views.step(
            PlayerId(1),
            PlayerUpdate::new(vitals(20.0, 0), InventoryView::default()),
            &mut out,
        );
        assert_eq!(out.len(), 2, "un joueur oublié recommence à zéro");
    }

    #[test]
    fn the_open_container_is_sent_when_it_opens_changes_and_closes() {
        use crate::storage::container_view::ContainerView;
        let chest = |count| ContainerView {
            raw: vec![Some(engine_voxel::ItemStack {
                item: "core:stone".into(),
                count,
                damage: 0,
            })],
            layout: engine_voxel::Layout::new(1, 0, 0),
            disabled: 0,
            tiered: false,
            furnace: [0.0; 2],
            brewing: 0.0,
            processor: Default::default(),
            cart: None,
        };
        let mut views = PlayerViews::default();
        let me = PlayerId(0);
        let mut out = Vec::new();
        let mut send = |views: &mut PlayerViews, container| {
            out.clear();
            views.step(
                me,
                PlayerUpdate {
                    container,
                    ..PlayerUpdate::new(vitals(20.0, 0), InventoryView::default())
                },
                &mut out,
            );
            out.iter()
                .filter_map(|m| match m {
                    ServerMsg::Container(c) => Some(c.clone()),
                    _ => None,
                })
                .collect::<Vec<_>>()
        };
        assert!(send(&mut views, None).is_empty(), "rien d'ouvert : rien");
        assert_eq!(send(&mut views, Some(chest(3))), vec![Some(chest(3))]);
        assert!(send(&mut views, Some(chest(3))).is_empty(), "inchangé");
        assert_eq!(send(&mut views, Some(chest(4))), vec![Some(chest(4))]);
        assert_eq!(send(&mut views, None), vec![None], "fermé");
        assert!(send(&mut views, None).is_empty());
    }

    #[test]
    fn a_new_hit_starts_the_red_flash() {
        let mut me = ClientPlayer::default();
        assert_eq!(me.since_hit(), f32::INFINITY);
        me.receive_vitals(vitals(20.0, 0));
        assert_eq!(
            me.since_hit(),
            f32::INFINITY,
            "la première vue n'est pas un coup"
        );
        me.receive_vitals(vitals(20.0, 1));
        assert!(me.since_hit() < 1.0);
    }

    #[test]
    fn the_inventory_view_mirrors_the_inventory() {
        let mut inventory = Inventory::default();
        let stack = ItemStack::new(engine_voxel::ItemId(2), 5);
        inventory.slots[4] = Some(stack);
        inventory.selected = 4;
        let view = InventoryView::of(&inventory);
        assert_eq!(view.slots.len(), SLOTS);
        assert_eq!(view.selected_stack(), Some(stack));
    }

    #[test]
    fn feedback_survives_postcard() {
        for feedback in [
            Feedback::Sound(Sound::key("core:gulp")),
            Feedback::Sound(Sound::Block {
                block: 7,
                kind: BlockSound::Break,
            }),
            Feedback::SoundAt {
                sound: Sound::key("core:cow_idle"),
                at: Vec3::new(1.0, 2.0, 3.0),
                reach: HEARING,
                pitch: 1.4,
            },
            Feedback::Toast("Niveau 3".into()),
            Feedback::RailMotion(RailMotion::Impact {
                ends: [
                    (engine_voxel::GridId(1), true),
                    (engine_voxel::GridId(2), false),
                ],
                force: 128,
            }),
            Feedback::RailMotion(RailMotion::Release {
                car: engine_voxel::GridId(1),
                cell: glam::IVec3::Z,
            }),
            Feedback::Workshop(engine_voxel::WorkshopEffect::Arc {
                from: Vec3::Y,
                to: Vec3::X,
            }),
            Feedback::Punch,
        ] {
            let bytes = postcard::to_allocvec(&feedback).unwrap();
            assert_eq!(postcard::from_bytes::<Feedback>(&bytes).unwrap(), feedback);
        }
        let view = vitals(12.5, 3);
        let bytes = postcard::to_allocvec(&view).unwrap();
        assert_eq!(postcard::from_bytes::<VitalsView>(&bytes).unwrap(), view);
    }
}
