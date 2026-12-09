//! Le terrain lointain dans le jeu : les tuiles construites par `engine_voxel::far` en tâche de
//! fond deviennent des maillages GPU, dessinés avec les chunks détaillés.
//!
//! Les changements arrivent par lots (une région change de niveau d'un coup) : le jeu les envoie
//! avec ce qui reste du budget d'envoi de l'image (voir `client/stream_upload.rs`), un lot entier à
//! la fois, du plus proche au plus lointain. Les maillages sont toujours candidats au dessin : le
//! frustum du renderer écarte ce qui est hors de vue. Le terrain lointain se fait discret pendant
//! un gros chargement de chunks proches : `update_far` règle son allocation d'après leur file
//! d'attente.

use std::collections::HashMap;

use engine_render::{Aabb, MeshId};
use engine_voxel::{ChunkStreamer, FarConfig, FarEvent, FarStreamer, FarTile, TransferBudget};
use glam::Vec3;

use crate::*;

pub struct FarTerrain {
    streamer: FarStreamer,
    meshes: HashMap<FarTile, MeshId>,
    threads: usize,
}

impl FarTerrain {
    /// `far_radius` : jusqu'où on va, en chunks.
    pub fn new(chunks: &ChunkStreamer, far_radius: i32) -> Self {
        // La moitié des cœurs, de 2 à 6. Les tuiles autour du joueur doivent être prêtes avant les
        // chunks détaillés (qui, eux, prennent le temps de la lumière) : mesuré, 6 threads les
        // finissent en 4 s au lieu de 12 s, sans retarder le chargement des chunks.
        let cores = std::thread::available_parallelism().map_or(4, |n| n.get());
        let threads = (cores / 2).clamp(2, 6);
        let streamer = FarStreamer::with_debug(
            chunks.generator_arc(),
            // Le terrain lointain couvre aussi la zone proche : il se voit tant que les chunks
            // détaillés ne sont pas dessinés, puis le shader le retire sous eux (voir `update_far`).
            FarConfig {
                near_radius: 0,
                far_radius,
            },
            threads,
            Some(chunks.edited_surfaces()),
            // `VOXEL_FAR_DEBUG=levels|sources` : teinte les tuiles pour voir niveaux et sources.
            engine_voxel::FarDebug::from_env(),
        );
        Self {
            streamer,
            meshes: HashMap::new(),
            threads,
        }
    }

    /// Les maillages, pour le culling des grottes (qui liste ceux à dessiner).
    pub fn ids(&self) -> impl Iterator<Item = MeshId> + '_ {
        self.meshes.values().copied()
    }

    pub fn stats(&self) -> engine_voxel::FarStats {
        self.streamer.stats()
    }

    pub fn mesh_count(&self) -> usize {
        self.meshes.len()
    }
}

impl FarTerrain {
    /// Le prochain lot de changements qui tient dans le budget (voir `FarStreamer::next_batch`).
    pub fn next_batch(&mut self, budget: &TransferBudget) -> Option<Vec<FarEvent>> {
        self.streamer.next_batch(budget)
    }

    /// Des lots attendent d'être envoyés.
    pub fn has_waiting(&self) -> bool {
        self.streamer.stats().waiting_batches > 0
    }

    /// Envoie un lot au GPU et note chaque envoi dans le budget. Renvoie le nombre de tuiles
    /// ajoutées.
    pub fn apply(
        &mut self,
        renderer: &mut Renderer,
        batch: Vec<FarEvent>,
        budget: &mut TransferBudget,
        largest: &mut usize,
    ) -> usize {
        let mut added = 0;
        for event in batch {
            let started = std::time::Instant::now();
            match event {
                FarEvent::Add(tile, mesh) => {
                    let (lo, hi) = mesh.bounds;
                    let bytes = mesh.byte_size();
                    let id = renderer.add_mesh_scaled(
                        gpu_vertices(&mesh.vertices),
                        &mesh.indices,
                        &mesh.translucent_indices,
                        mesh.origin,
                        mesh.origin,
                        mesh.scale,
                        Aabb::new(lo, hi),
                    );
                    if let Some(id) = id
                        && let Some(old) = self.meshes.insert(tile, id)
                    {
                        renderer.remove_mesh(old);
                    }
                    budget.record_upload(bytes, started.elapsed());
                    *largest = (*largest).max(bytes);
                    added += 1;
                }
                FarEvent::Remove(tile) => {
                    if let Some(id) = self.meshes.remove(&tile) {
                        renderer.remove_mesh(id);
                    }
                    budget.record_unload(started.elapsed());
                }
            }
        }
        added
    }
}

/// Largeur, en chunks, du fondu tramé entre le monde détaillé et le terrain lointain (voir
/// `chunk_shader.wgsl`). 0 redonnerait une coupure nette.
const FADE_BAND_CHUNKS: f32 = 2.0;

impl VoxelGame {
    /// À chaque image : met à jour les tuiles voulues autour de la caméra (tous les threads du
    /// terrain lointain travaillent, voir plus bas) et règle le disque où le shader le retire, celui
    /// des colonnes de chunks déjà dessinées. L'envoi au GPU se fait avec celui des chunks (voir
    /// `client/stream_upload.rs`).
    pub(crate) fn update_far(&mut self, eye: Vec3) {
        let centre = engine_voxel::World::chunk_containing(eye);
        // Le rayon du monde détaillé déjà dessiné : le terrain lointain remplit le reste.
        let displayed = self.client.view.replica_mut().displayed_radius_sq(centre);
        let Some(far) = &mut self.client.far else {
            return;
        };
        // Tous ses threads, même pendant un gros chargement : le terrain lointain remplit la zone
        // proche en attendant les chunks. (`far_allowance` donnait 0 : le monde n'apparaissait
        // qu'à la fin.)
        far.streamer.set_allowance(far.threads);
        far.streamer.refresh(eye);
        // Les colonnes de chunks dessinées (32 blocs) cachent le terrain lointain (voir
        // `chunk_shader.wgsl`) ; le rayon est celui du plus grand disque entièrement prêt.
        self.client.renderer.far_cutout = [
            centre.x as f32,
            centre.z as f32,
            displayed as f32,
            FADE_BAND_CHUNKS,
        ];
    }
}
