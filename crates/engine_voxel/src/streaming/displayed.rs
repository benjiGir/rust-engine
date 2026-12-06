//! Jusqu'où le monde détaillé est affiché : le terrain lointain peut se dessiner au-delà.
//!
//! Pendant un chargement, les chunks arrivent du plus proche au plus lointain. Le jeu garde le
//! terrain lointain visible tant qu'une colonne de chunks n'est pas dessinée, puis le retire
//! colonne après colonne (voir `games/voxel/src/render/far_terrain.rs`). Il lui faut donc le rayon
//! du plus grand disque dont **toutes** les colonnes sont prêtes.
//!
//! Une colonne est prête quand tous ses chunks sont maillés et envoyés au GPU (ou volontairement
//! gardés sombres, voir `StreamingConfig::mesh_depth`). Une fois prête, elle le reste tant qu'elle
//! est dans le rayon de vue : un remaillage après une modification ne doit pas faire clignoter le
//! terrain lointain.

use glam::{IVec2, IVec3};

use super::{ChunkStreamer, MeshState, Slot};

impl ChunkStreamer {
    /// Le rayon au carré (en chunks) du plus grand disque, centré sur `centre`, dont toutes les
    /// colonnes sont affichées. Sans maillage (un serveur), le disque de vue entier : rien à
    /// montrer à sa place.
    pub fn displayed_radius_sq(&mut self, centre: IVec3) -> i32 {
        let view = self.config.view_radius;
        let view_sq = view * view;
        if !self.meshing {
            return view_sq;
        }
        let centre = IVec2::new(centre.x, centre.z);
        // Les colonnes sorties du disque oublient qu'elles étaient prêtes : elles seront remaillées
        // si elles reviennent.
        self.displayed.retain(|c| {
            let d = *c - centre;
            d.x * d.x + d.y * d.y <= view_sq
        });
        let mut nearest_missing = view_sq + 1;
        for dz in -view..=view {
            for dx in -view..=view {
                let distance_sq = dx * dx + dz * dz;
                if distance_sq > view_sq || distance_sq >= nearest_missing {
                    continue;
                }
                let column = centre + IVec2::new(dx, dz);
                if self.displayed.contains(&column) {
                    continue;
                }
                if self.column_is_drawn(column, centre) {
                    self.displayed.insert(column);
                } else {
                    nearest_missing = distance_sq;
                }
            }
        }
        // Le disque s'arrête juste avant la première colonne manquante.
        (nearest_missing - 1).clamp(0, view_sq)
    }

    fn column_is_drawn(&self, column: IVec2, centre: IVec2) -> bool {
        let layer = self.centre_layer.unwrap_or(0);
        let reference = IVec3::new(centre.x, layer, centre.y);
        self.world.vertical().all(|y| {
            let pos = IVec3::new(column.x, y, column.y);
            match self.slots.get(&pos) {
                Some(Slot::Generated(MeshState::Done)) => !self.waiting.contains_key(&pos),
                // Un chunk sombre loin sous le joueur n'est pas maillé : il n'y a rien à attendre.
                Some(Slot::Generated(MeshState::Missing)) => {
                    self.dark.contains(&pos) && !self.in_vertical_view(pos, reference)
                }
                _ => false,
            }
        })
    }
}
