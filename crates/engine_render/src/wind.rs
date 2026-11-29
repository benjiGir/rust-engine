//! Le champ de vent : le même que dans les shaders (`wind.wgsl`), pour que les particules du jeu
//! sentent la rafale qui couche l'herbe sous elles.
//!
//! Rien ici ne multiplie « le temps écoulé » par la vitesse du moment : le jeu cumule image après
//! image le chemin parcouru par l'air (`travel`) et le rythme des oscillations (`clock`). La force
//! du vent peut alors changer à tout moment sans faire sauter les phases.

use glam::{IVec2, Vec2};

/// Tous les bruits du vent se répètent à cette distance, en blocs : `travel` boucle dessus.
pub const WIND_PERIOD: f32 = 4096.0;

/// Le vent qui agite le feuillage, couche les plantes, ride l'eau et porte les particules.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Wind {
    /// Vers où il pousse, dans le plan horizontal : un angle (0 vers +x, π/2 vers +z).
    pub direction: f32,
    /// De 0 (calme plat) à 1 (tempête).
    pub strength: f32,
    /// Le chemin parcouru par l'air (x, z), en blocs, modulo [`WIND_PERIOD`].
    pub travel: Vec2,
    /// L'horloge des oscillations : elle avance plus vite quand le vent souffle fort. Elle boucle
    /// sur 200 π : toute fréquence à deux décimales du shader reste continue.
    pub clock: f32,
}

impl Default for Wind {
    /// Une petite brise.
    fn default() -> Self {
        Self {
            direction: 0.0,
            strength: 0.25,
            travel: Vec2::ZERO,
            clock: 0.0,
        }
    }
}

impl Wind {
    /// La rafale au point `at` (x, z du monde), de 0 (accalmie) à 1 (plein souffle).
    pub fn gust(&self, at: Vec2) -> f32 {
        gust(at, self.travel)
    }

    /// La vitesse horizontale (x, z) de l'air au point `at`, en blocs par seconde : ce qui porte
    /// les gouttes, les flocons et les feuilles mortes.
    pub fn velocity(&self, at: Vec2) -> Vec2 {
        let strength = self.strength.clamp(0.0, 1.0);
        Vec2::from_angle(self.direction) * strength * (2.0 + 9.0 * self.gust(at))
    }
}

fn hash(cell: IVec2) -> f32 {
    let (x, y) = (cell.x as u32, cell.y as u32);
    let mut bits = x.wrapping_mul(0x8da6_b343) ^ y.wrapping_mul(0xd816_3841);
    bits = (bits ^ (bits >> 16)).wrapping_mul(0x7feb_352d);
    bits = (bits ^ (bits >> 15)).wrapping_mul(0x846c_a68b);
    ((bits ^ (bits >> 16)) >> 8) as f32 * (1.0 / 16_777_216.0)
}

fn noise(p: Vec2, size: f32) -> f32 {
    let q = p / size;
    let base = q.floor();
    let f = q - base;
    let u = f * f * (Vec2::splat(3.0) - 2.0 * f);
    let mask = IVec2::splat((WIND_PERIOD / size) as i32 - 1);
    let i = base.as_ivec2();
    let corner = |x, y| hash((i + IVec2::new(x, y)) & mask);
    let low = corner(0, 0) + (corner(1, 0) - corner(0, 0)) * u.x;
    let high = corner(0, 1) + (corner(1, 1) - corner(0, 1)) * u.x;
    low + (high - low) * u.y
}

fn gust(at: Vec2, travel: Vec2) -> f32 {
    let front = noise(at - travel, 64.0);
    let eddy = noise(at - travel * 2.0 + Vec2::new(23.0, 51.0), 16.0);
    let t = ((0.65 * front + 0.35 * eddy - 0.28) / (0.76 - 0.28)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[cfg(test)]
mod tests;
