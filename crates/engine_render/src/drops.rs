//! Les gouttes d'eau : un panneau face à la caméra, étiré dans le sens de la chute (voir
//! `shader.wgsl`).

use glam::Vec3;

use crate::renderer::CubeInstance;

/// Après les surfaces de `renderer.rs`.
pub(crate) const SURFACE_WATER_DROP: u32 = 7;

impl CubeInstance {
    /// Une goutte qui file vers `direction` : `size.x` est sa largeur, `size.y` la longueur de la
    /// traînée. Le quaternion d'orientation porte la direction. L'opacité doit rester sous 1.
    pub fn with_water_drop(mut self, direction: Vec3) -> Self {
        self.cutout = SURFACE_WATER_DROP;
        self.orientation = direction.normalize_or(Vec3::Y).extend(0.0).to_array();
        self
    }
}
