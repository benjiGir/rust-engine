//! D'où vient un son : son volume baisse avec la distance, et il penche à gauche ou à droite selon
//! la direction du regard.

use glam::Vec3;

/// En deçà de cette distance (blocs), le son est à plein volume.
const NEAR: f32 = 4.0;
/// Le plus qu'un son penche d'un côté : jamais une seule oreille.
const WIDTH: f32 = 0.75;

/// Ce qu'on entend d'un son : un volume de 0 à 1, et un côté de -1 (gauche) à 1 (droite).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Heard {
    pub gain: f32,
    pub pan: f32,
}

impl Heard {
    /// Un son sans position : plein volume, au centre.
    pub const HERE: Self = Self {
        gain: 1.0,
        pan: 0.0,
    };
}

/// `offset` va de l'oreille à la source, `right` est la droite du regard, `reach` la distance où le
/// son s'éteint. `None` : trop loin pour être entendu.
pub fn hear(offset: Vec3, right: Vec3, reach: f32) -> Option<Heard> {
    let distance = offset.length();
    let fade = 1.0 - ((distance - NEAR) / (reach - NEAR).max(1.0)).clamp(0.0, 1.0);
    // Au carré : la baisse paraît régulière à l'oreille.
    let gain = fade * fade;
    if gain <= 0.001 {
        return None;
    }
    // Tout près, la direction compte moins : un bloc sous les pieds reste au centre.
    let side = offset.dot(right) / distance.max(1.5);
    Some(Heard {
        gain,
        pan: (side * WIDTH).clamp(-WIDTH, WIDTH),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn farther_is_quieter_and_the_side_follows_the_gaze() {
        let right = Vec3::Z;
        let near = hear(Vec3::X * 2.0, right, 24.0).unwrap();
        let far = hear(Vec3::X * 16.0, right, 24.0).unwrap();
        assert_eq!(near, Heard::HERE);
        assert!(far.gain < 0.3 && far.gain > 0.0);
        assert!(hear(Vec3::Z * 8.0, right, 24.0).unwrap().pan > 0.7);
        assert!(hear(Vec3::Z * -8.0, right, 24.0).unwrap().pan < -0.7);
        assert_eq!(hear(Vec3::X * 24.0, right, 24.0), None);
    }
}
