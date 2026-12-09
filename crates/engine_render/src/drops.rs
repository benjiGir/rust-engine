//! Les surfaces ajoutées après celles de `renderer.rs` : les gouttes d'eau (un panneau face à la
//! caméra, étiré dans le sens de la chute) et les taches de lave (voir `shader.wgsl`).

use glam::Vec3;

use crate::renderer::CubeInstance;

/// Après les surfaces de `renderer.rs`.
pub(crate) const SURFACE_WATER_DROP: u32 = 7;
/// Une éclaboussure de lave à plat sur un bloc.
pub(crate) const SURFACE_LAVA_STAIN: u32 = 8;
/// Une roche fraîchement figée, encore fendue de rouge.
pub(crate) const SURFACE_HOT_ROCK: u32 = 10;

impl CubeInstance {
    /// Une roche qui vient de figer : un cube un peu plus grand que le bloc, dont seules les
    /// fentes brillent. `opacity` dit à quel point elle est encore chaude.
    pub fn with_hot_rock(mut self) -> Self {
        self.cutout = SURFACE_HOT_ROCK;
        self
    }

    /// Une tache de lave : une boîte très plate, auto-éclairée, au contour déchiqueté.
    pub fn with_lava_stain(mut self) -> Self {
        self.cutout = SURFACE_LAVA_STAIN;
        self
    }

    /// Une goutte qui file vers `direction` : `size.x` est sa largeur, `size.y` la longueur de la
    /// traînée. Le quaternion d'orientation porte la direction. L'opacité doit rester sous 1.
    pub fn with_water_drop(mut self, direction: Vec3) -> Self {
        self.cutout = SURFACE_WATER_DROP;
        self.orientation = direction.normalize_or(Vec3::Y).extend(0.0).to_array();
        self
    }
}
