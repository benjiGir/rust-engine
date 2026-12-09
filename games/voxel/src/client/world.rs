//! Le monde que voit la fenêtre : une **réplique** des chunks que le serveur envoie.
//!
//! Le serveur (le `ChunkStreamer` partagé avec l'ECS et les mods) charge, génère, éclaire et
//! sauvegarde les chunks, applique les actions des joueurs, mais ne maille rien. Un
//! [`engine_voxel::ChunkSender`] par joueur lit le monde du serveur à chaque image et en fait des
//! messages ([`ServerMsg::Chunk`], [`ServerMsg::ChunkChanged`], [`ServerMsg::Unload`]) : les chunks
//! sont des `Arc`, ils passent sans copie. Le client range ces messages dans sa réplique, un second
//! `ChunkStreamer` qui ne génère, n'éclaire ni ne sauvegarde rien, mais maille. Tout ce que la
//! fenêtre dessine ou vise (rendu, rayon de visée, culling des grottes, pas, couvercles de coffres,
//! eau, vent, lumière du bras) lit cette réplique, jamais le monde du serveur.
//!
//! Une édition du joueur est appliquée par le serveur dans l'image, envoyée à la fin de cette
//! image, et remaillée par la réplique avant l'envoi au GPU : elle se voit tout de suite.
//!
//! Le serveur et le client sont encore dans le même thread, et le lien est la liste `replies` du
//! jeu, vidée à chaque image. `VoxelGame::streamer()` désigne le monde du serveur,
//! `VoxelGame::view_world()` celui que voit la fenêtre.

pub mod belts;
pub mod bogies;
pub mod couplers;
mod gauges;
mod kitchen;
pub mod smoke;
pub mod spinning;
pub mod sway;
pub mod tracks;
mod turntables;
pub mod wires;

use crate::VoxelGame;
use crate::client::entities::ClientEntities;
use engine_voxel::{ChunkStreamer, ChunkUpdate, StreamStats, View, World};
use glam::IVec3;
use voxel_sim::net::entities::NetId;
use voxel_sim::net::player_view::ClientPlayer;
use voxel_sim::net::protocol::ServerMsg;

/// La réplique du client et les expéditeurs du serveur.
pub struct ClientWorld {
    /// Le monde que voit la fenêtre : les chunks reçus, maillés ici.
    replica: ChunkStreamer,
    /// Les messages de chunks reçus, appliqués ensemble (voir [`ClientWorld::apply_received`]).
    incoming: Vec<ChunkUpdate>,
    /// Les entités que voit la fenêtre : créatures, objets, wagons, projectiles, structures, autres
    /// joueurs (voir `client/entities.rs`).
    pub entities: ClientEntities,
    /// Le joueur de la fenêtre, tel que le serveur le décrit (voir `net/player_view.rs`).
    pub me: ClientPlayer,
    /// Les pièces de rotation à dessiner en mouvement.
    pub spinning: spinning::Spinning,
    /// Les piles en route sur les courroies.
    pub belts: belts::Belts,
    /// La grande voie des chunks reçus, et le tronçon choisi pour la tirer.
    pub tracks: tracks::Tracks,
    pub bogies: bogies::Bogies,
    /// Les fils tendus entre isolateurs.
    pub wires: wires::Wires,
    gauges: gauges::Gauges,
    kitchen: kitchen::Kitchen,
    /// Le ballant des voitures.
    pub sway: sway::Sway,
    /// La vitesse (km/h) de la voiture qu'on conduit (`ServerMsg::Driving`).
    pub driving: Option<voxel_sim::net::protocol::TrainGauge>,
    /// Les instruments du poste de pilotage tenu (`ServerMsg::Piloting`).
    pub piloting: Option<voxel_sim::net::protocol::FlightGauge>,
    /// Les attelages des grands trains (`ServerMsg::Couplings`).
    pub couplings: Vec<voxel_sim::net::player_view::NetCoupling>,
    pub ropes: Vec<voxel_sim::net::player_view::NetRope>,
    /// Les aperçus des chantiers proches (`ServerMsg::Previews`).
    pub previews: Vec<voxel_sim::templates::Preview>,
}

impl ClientWorld {
    /// La réplique d'un serveur : même registre, mêmes réglages de maillage, aucun chunk.
    pub fn new(server: &ChunkStreamer) -> Self {
        let mut replica = ChunkStreamer::replica_of(server);
        replica.animate_spinning_pieces();
        Self {
            replica,
            incoming: Vec::new(),
            entities: ClientEntities::new(voxel_sim::server::sends::entity_interval()),
            me: ClientPlayer::default(),
            spinning: spinning::Spinning::default(),
            belts: belts::Belts::default(),
            tracks: tracks::Tracks::default(),
            bogies: bogies::Bogies::default(),
            wires: wires::Wires::default(),
            gauges: gauges::Gauges::default(),
            kitchen: kitchen::Kitchen::default(),
            sway: sway::Sway::default(),
            driving: None,
            piloting: None,
            couplings: Vec::new(),
            ropes: Vec::new(),
            previews: Vec::new(),
        }
    }

    pub fn replica(&self) -> &ChunkStreamer {
        &self.replica
    }

    pub fn replica_mut(&mut self) -> &mut ChunkStreamer {
        &mut self.replica
    }

    /// Les blocs que voit la fenêtre.
    pub fn world(&self) -> &World {
        self.replica.world()
    }

    /// Range un message de chunk du serveur (les autres messages ne sont pas pour la réplique).
    pub fn receive(&mut self, msg: ServerMsg) {
        match msg {
            ServerMsg::Chunk { pos, chunk } => {
                self.incoming.push(ChunkUpdate::Chunk { pos, chunk })
            }
            ServerMsg::ChunkChanged {
                pos,
                chunk,
                edits,
                remesh,
            } => self.incoming.push(ChunkUpdate::Changed {
                pos,
                chunk,
                edits,
                remesh,
            }),
            ServerMsg::Unload(pos) => self.incoming.push(ChunkUpdate::Unload(pos)),
            ServerMsg::ChunkEmpty(pos) => self.incoming.push(ChunkUpdate::Empty(pos)),
            ServerMsg::Vitals(vitals) => self.me.receive_vitals(vitals),
            ServerMsg::Inventory(inventory) => self.me.inventory = inventory,
            ServerMsg::Container(container) => self.me.container = container,
            ServerMsg::ScreenView(screen) => self.me.screen = screen,
            ServerMsg::Quests(quests) => self.me.quests = quests,
            ServerMsg::Parcels(parcels) => voxel_sim::logistics::show_parcels(parcels),
            ServerMsg::Templates(cards) => voxel_sim::templates::show_cards(cards),
            ServerMsg::Previews(previews) => self.previews = previews,
            ServerMsg::TrackAnchor(anchor) => self.tracks.anchor = anchor.map(IVec3::from_array),
            ServerMsg::Driving(speed) => self.driving = speed,
            ServerMsg::Piloting(gauge) => self.piloting = gauge,
            ServerMsg::Couplings(couplings) => self.couplings = couplings,
            ServerMsg::Ropes(ropes) => self.ropes = ropes,
            ServerMsg::QuestBook(book) => self.me.quest_book = Some(book),
            // Les retours (son, message, bras) et `Correct` sont appliqués par le jeu.
            ServerMsg::Correct { .. }
            | ServerMsg::Push { .. }
            | ServerMsg::Sky(_)
            | ServerMsg::Turn(_)
            | ServerMsg::Spatter(_)
            | ServerMsg::Contacts(_)
            | ServerMsg::Feedback(_)
            | ServerMsg::Died { .. }
            | ServerMsg::Respawned
            | ServerMsg::OpenScreen(_)
            | ServerMsg::CloseScreen
            | ServerMsg::Chat(_)
            | ServerMsg::PlayerList(_)
            | ServerMsg::ModOptions { .. }
            | ServerMsg::ModHud { .. } => {}
            ServerMsg::Kinetics(changes) => self.spinning.apply(changes),
            // Les entités : Tick, Spawn, Despawn, Moves, EntityState, GridBlocks.
            entity_msg => self.entities.receive(&entity_msg),
        }
    }

    /// La réplique applique les chunks reçus : ils sont remplacés d'abord, les blocs édités se
    /// remaillent à sa prochaine mise à jour.
    pub fn apply_received(&mut self) {
        if !self.incoming.is_empty() {
            let registry = self.replica.world().registry();
            for update in &self.incoming {
                match update {
                    ChunkUpdate::Chunk { pos, chunk } | ChunkUpdate::Changed { pos, chunk, .. } => {
                        self.belts.read_chunk(*pos, chunk, registry);
                        self.tracks.read_chunk(*pos, chunk, registry);
                        self.bogies.read_chunk(*pos, chunk, registry);
                        self.wires.read_chunk(*pos, chunk, registry);
                        self.gauges.read_chunk(*pos, chunk, registry);
                        self.kitchen.read_chunk(*pos, chunk, registry);
                    }
                    ChunkUpdate::Empty(pos) | ChunkUpdate::Unload(pos) => {
                        self.belts.forget_chunk(*pos);
                        self.tracks.forget_chunk(*pos);
                        self.bogies.forget_chunk(*pos);
                        self.wires.forget_chunk(*pos);
                        self.gauges.forget_chunk(*pos);
                        self.kitchen.forget_chunk(*pos);
                    }
                }
            }
            self.replica
                .apply_updates(std::mem::take(&mut self.incoming));
        }
    }

    /// Plus rien n'est en route de ce côté : tout ce qui est reçu est maillé.
    pub fn idle(&self) -> bool {
        self.incoming.is_empty() && self.replica.is_idle()
    }
}

/// Les compteurs du monde pour le titre de la fenêtre et les logs : le chargement est celui du
/// serveur, le maillage et les envois au GPU sont ceux de la réplique.
pub fn combined_stats(server: StreamStats, replica: StreamStats) -> StreamStats {
    StreamStats {
        in_flight: server.in_flight + replica.in_flight,
        meshes_waiting: replica.meshes_waiting,
        bytes_waiting: replica.bytes_waiting,
        unloads_waiting: replica.unloads_waiting,
        candidates: server.candidates + replica.candidates,
        jobs_done: server.jobs_done + replica.jobs_done,
        jobs_discarded: server.jobs_discarded + replica.jobs_discarded,
        ..server
    }
}

impl VoxelGame {
    /// Le monde que voit la fenêtre (la réplique), pour tout ce qui se dessine ou se vise.
    pub(crate) fn view_world(&self) -> &World {
        self.client.view.world()
    }

    /// Le streamer de la réplique, pour ce qui lit des blocs actifs (`BlockAccess`) à l'écran.
    pub(crate) fn view_streamer(&self) -> &ChunkStreamer {
        self.client.view.replica()
    }

    /// Les compteurs du chargement (serveur) et du maillage (réplique), ensemble.
    pub(crate) fn stream_stats(&self) -> StreamStats {
        combined_stats(
            self.server.streamer().stats(),
            self.client.view.replica().stats(),
        )
    }

    /// Le serveur et la réplique n'ont plus rien à faire, et tout ce qui est en route est arrivé.
    pub(crate) fn world_idle(&self) -> bool {
        self.server.streamer().is_idle() && self.server.sends.idle() && self.client.view.idle()
    }

    /// Ce que les commandes de `ctl` ont changé après la fin de l'image : envoyé, remaillé et déjà
    /// au GPU.
    pub(crate) fn flush_world_view(&mut self) {
        self.sync_world_view();
        self.apply_stream_events();
    }

    /// Ce que le regard de la fenêtre touche parmi les entités qu'elle voit : la créature la plus
    /// proche, sinon le wagon, avant le bloc visé (ou la portée). `None` : rien à frapper.
    pub(crate) fn window_entity(&self) -> Option<NetId> {
        self.client.view.entities.hit(
            self.client.camera.position,
            self.client.camera.forward(),
            self.aimed_distance(),
        )
    }

    /// Un pas fixe : le serveur dit à chaque joueur ce qui change parmi les entités (voir
    /// `server/sends.rs`), et la fenêtre applique ce qui la concerne.
    pub(crate) fn replicate_entities(&mut self) {
        if self.hosting() {
            self.server.send_entities();
        }
        self.apply_replies();
    }

    /// Fin d'image : le serveur envoie ce qui a changé à chaque joueur, le client applique les
    /// messages reçus et sa réplique remaille (les éditions dans cette image, le reste en tâche de
    /// fond).
    pub(crate) fn sync_world_view(&mut self) {
        // Ce que le serveur a laissé pour la fenêtre : les durées des éditions (mesures), et un
        // changement de dimension à faire (recharger le monde).
        if self.hosting() {
            for time in std::mem::take(&mut self.server.edit_times) {
                self.client.frame_stats.record_edit(time);
            }
            if let Some(request) = self.server.travel.take() {
                self.client.request = Some(request);
            }
            self.server.send_world();
            self.server.replicate_player_views();
        }
        self.apply_replies();
        let eye = self.client.body.eye(1.0);
        let view = View {
            position: eye,
            forward: self.client.camera.forward(),
            mesh: true,
        };
        self.client.view.replica_mut().update_views(&[view]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn combined_stats_take_the_loading_from_the_server_and_the_meshes_from_the_replica() {
        let server = StreamStats {
            loaded: 100,
            lit_columns: 9,
            queued: 4,
            in_flight: 2,
            candidates: 3,
            jobs_done: 10,
            ..StreamStats::default()
        };
        let replica = StreamStats {
            loaded: 60,
            in_flight: 1,
            meshes_waiting: 7,
            bytes_waiting: 4096,
            unloads_waiting: 5,
            candidates: 1,
            jobs_done: 20,
            jobs_discarded: 2,
            ..StreamStats::default()
        };
        let both = combined_stats(server, replica);
        assert_eq!((both.loaded, both.lit_columns, both.queued), (100, 9, 4));
        assert_eq!((both.meshes_waiting, both.bytes_waiting), (7, 4096));
        assert_eq!(both.unloads_waiting, 5);
        assert_eq!((both.in_flight, both.candidates), (3, 4));
        assert_eq!((both.jobs_done, both.jobs_discarded), (30, 2));
        assert_eq!(both.backlog(), 4 + 3 + 7 + 4);
    }
}
