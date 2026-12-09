//! L'état du serveur, à part de celui de la fenêtre (lot 4 du multijoueur, voir
//! `docs/plan-multijoueur.md`) : le monde, l'ECS, les mods, les joueurs, et ce qui répond à leurs
//! intentions. Il ne lit jamais la fenêtre (`ClientSide`) : ce qu'elle doit montrer part en
//! messages.

pub mod boot;
pub mod commands;
pub mod console;
pub mod contraptions;
pub mod death;
pub mod ground;
pub mod hot_reload;
pub mod intents;
pub mod interact;
pub mod json_text;
pub mod mechanics;
pub mod screen_actions;
pub mod screens;
pub mod sends;
pub mod stats;
pub mod step;
pub mod stress;
pub mod traps;
pub mod ui;
pub mod world_edit;

use std::cell::RefCell;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Instant;

use engine_ecs::Schedule;
use engine_voxel::ChunkStreamer;
use glam::IVec3;

use crate::{
    DayCycle, EventReaders, mobs::trading, mobs::villagers, modding, net::protocol,
    player::players, player::potions, player::survival, storage::backpacks, world::dimensions,
    world::weather,
};

/// L'état du serveur : le monde et ce qui le fait vivre (lot 4 du multijoueur,
/// `docs/plan-multijoueur.md`). Il ne lit jamais la fenêtre (`ClientSide`).
pub struct VoxelServer {
    /// Les structures entraînées par un actionneur (voir `server/contraptions.rs`).
    pub contraptions: crate::server::contraptions::Contraptions,
    /// Le rail d'assemblage où se trouve chaque wagonnet (voir `server/contraptions/carrier.rs`).
    pub cart_stops: crate::server::contraptions::CartStops,
    /// Le temps depuis le dernier pas des charmes, et le nombre de pas (voir
    /// `adventure/charms.rs`).
    pub charm_clock: f32,
    pub charm_beats: u32,
    /// Ce qui a été envoyé à chaque joueur, et les envois de chaque pas (voir `server/sends.rs`).
    pub sends: crate::server::sends::ServerSends,
    /// Un script de mod peut ouvrir son menu, seulement pendant le clic droit qui le demande.
    pub allow_mod_menu: bool,
    /// Les durées des éditions de l'image (pour les mesures de la fenêtre).
    pub edit_times: Vec<std::time::Duration>,
    /// Un changement de dimension demandé : la fenêtre recharge le monde (voir
    /// `world/dimensions.rs`).
    pub travel: Option<crate::launch::Request>,
    /// Les lignes de console à exécuter par la fenêtre hôte (voir
    /// `server/intents.rs::handle_command`).
    pub pending_commands: Vec<String>,
    /// Les gisements du monde ouvert, placés d'après sa graine.
    pub veins: Arc<engine_voxel::VeinField>,
    /// Les blocs, et le reste du contenu (objets, recettes...) : partagés par `Arc`.
    pub registry: Arc<engine_voxel::BlockRegistry>,
    pub content: crate::content::Content,
    /// Le monde ECS : le joueur, les créatures, et des ressources partagées par les
    /// systèmes (le streamer des chunks, le registre des créatures, les événements).
    pub ecs: engine_ecs::World,
    pub schedule: Schedule,
    /// L'état du hasard du jeu (butin, objets lâchés).
    pub random: u64,
    /// L'eau et la lave qui coulent.
    pub fluids: engine_voxel::FluidSim,
    /// Pas de simulation depuis la dernière étape des fluides (une étape tous les 6 pas :
    /// 10 par seconde).
    pub fluid_steps: u32,
    /// Le bilan de la dernière étape des fluides.
    pub fluid_report: engine_voxel::FluidReport,
    /// Les coffres à déclencheur tenus ouverts, qui émettent leur signal (voir
    /// `server/traps.rs`).
    pub open_triggers: std::collections::HashSet<glam::IVec3>,
    /// Le monde de blocs du **serveur**, partagé avec l'ECS (ressource `SharedStreamer`) et les
    /// mods. Il charge, éclaire et sauvegarde, mais ne maille rien.
    pub world: Rc<RefCell<ChunkStreamer>>,
    /// Les machines et les scripts des mods.
    pub mods: modding::ModSystem,
    /// Les dossiers des mods, dans l'ordre de chargement.
    pub mod_dirs: Vec<(String, PathBuf)>,
    /// Les lecteurs d'événements qui les transmettent aux mods.
    pub mod_readers: EventReaders,
    /// `VOXEL_STRESS=N` : le test de charge.
    pub stress: Option<stress::StressTest>,
    /// Le point d'apparition (et de réapparition) : la surface d'une colonne de terre ferme.
    pub spawn: IVec3,
    /// Les joueurs : l'entité, l'inventaire, la survie... de chacun. Le joueur local est celui de
    /// la fenêtre (voir `player/players.rs`).
    pub players: players::Players,
    /// Le jeu s'abonne lui-même à ses événements (pour les sons) : un lecteur par type.
    pub readers: EventReaders,
    pub day: DayCycle,
    pub weather: weather::Weather,
    /// Ce qui sert au vol dans chaque vaisseau (voir `vehicles/flight.rs`).
    pub flight_plans: crate::vehicles::flight::FlightPlans,
    /// La partie ouverte au réseau local (voir `net/host.rs`).
    pub net: Option<crate::net::host::NetHost>,
    /// Les joueurs du réseau qui peuvent taper des commandes de jeu (voir `server/commands.rs`).
    pub operators: Vec<String>,
    /// Tous les invités peuvent taper des commandes de jeu (case du menu pause de l'hôte).
    pub guests_command: bool,
    /// Quand les réglages des mods ont été écrits pour la dernière fois.
    pub mod_settings_saved: std::time::Instant,
    /// 0 paisible, 1 normale, 2 difficile.
    pub difficulty: u8,
    /// Les trains peuvent quitter la voie (réglage du monde).
    pub derailment: bool,
    /// Les feux en cours (voir `blocks/fire.rs`) ; `spread` est le réglage du monde.
    pub fires: engine_voxel::FireSim,
    /// Les projections de lave en vol.
    pub spatter: engine_voxel::SpatterSim,
    /// Les définitions des potions.
    pub potions: potions::Potions,
    /// Ce que propose la table d'enchantement : change après chaque enchantement.
    pub enchant_seed: u32,
    pub villages: villagers::Villages,
    pub trades: trading::TradeBook,
    /// La sauvegarde (absente en mode démo, vol automatique ou captures, sauf si
    /// `VOXEL_WORLD` est donné : ces modes modifient le monde).
    pub store: Option<Arc<engine_voxel::SaveStore>>,
    /// Les dimensions du monde et celle où l'on est (voir `world/dimensions.rs`).
    pub dims: dimensions::Dimensions,
    /// Le contenu des sacs à dos du monde (voir `storage/backpacks.rs`).
    pub backpacks: backpacks::BackpackStore,
    pub last_autosave: Instant,
    pub save_started: Instant,
    /// Les règles de la survie (`player.ron`) et de la faim ; l'état de chaque joueur est dans
    /// `players`.
    pub survival: survival::SurvivalRules,
    pub hunger_rules: survival::HungerRules,
    /// La visée de l'action en cours de traitement, si `handle` en traite une.
    pub acting: Option<intents::ActingAim>,
    /// Les réponses du simulateur, en attente d'être appliquées par le client.
    pub replies: Vec<(players::PlayerId, protocol::ServerMsg)>,
    /// Ce que le dernier message a produit, pour `ctl`.
    pub outcome: intents::Outcome,
    /// La réponse du dernier message `Command`.
    pub command_reply: Option<intents::CommandReply>,
    /// `VOXEL_CHECK_MOVES=1` : le simulateur contrôle chaque mouvement du joueur local.
    pub check_moves: bool,
    /// Le numéro du pas fixe (pour les messages `Move`).
    pub sim_step: u64,
}
