//! Les sons des matières (pas, pose, casse), synthétisés : une poignée de grains de bruit qui
//! craquent, un choc sourd, et pour le bois, le métal ou le verre quelques notes qui résonnent.
//! Les recettes sont dans `tools/assetgen/audio/materials.ron`.

use std::f32::consts::TAU;

use serde::Deserialize;

use super::Clip;
use super::voices::{Noise, Resonance};

const RATE: u32 = 44_100;
/// Le nombre de prises par son : `name`, `name_1`...
pub const TAKES: u32 = 4;

#[derive(Debug, Deserialize)]
pub struct Material {
    pub name: String,
    /// La durée du son, en secondes.
    pub length: f32,
    /// Le nombre de grains, et la durée de chacun (secondes).
    pub grains: u32,
    pub grain: f32,
    /// La hauteur des grains, tirée entre ces deux fréquences, et la largeur de leur filtre.
    pub band: (f32, f32),
    pub width: f32,
    /// Le choc sourd : (fréquence, force).
    #[serde(default)]
    pub thump: (f32, f32),
    /// Les notes qui résonnent : (fréquence, force, durée).
    #[serde(default)]
    pub modes: Vec<(f32, f32, f32)>,
    /// La coupure des aigus.
    pub lowpass: f32,
    /// Le niveau moyen visé, en décibels : un pas est plus discret qu'une casse.
    pub loudness: f32,
}

pub fn take(material: &Material, take: u32) -> Clip {
    let seed = material.name.bytes().fold(0x811C_9DC5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16_777_619)
    });
    let mut noise = Noise((seed ^ (take + 1).wrapping_mul(0x9E37_79B9)).max(1));
    // Entre 0 et 1.
    let roll = |noise: &mut Noise| noise.next() * 0.5 + 0.5;
    let tune = 1.0 + noise.next() * 0.08;
    let rate = RATE as f32;
    let mut samples = vec![0.0f32; (material.length * rate) as usize];
    for grain in 0..material.grains {
        // Le premier grain frappe d'emblée, les autres se serrent vers le début.
        let (at, level) = if grain == 0 {
            (0.0, 1.0)
        } else {
            let u = roll(&mut noise).powf(1.4);
            (
                u * material.length * 0.7,
                (1.0 - u * 0.75) * (0.35 + 0.65 * roll(&mut noise)),
            )
        };
        let (low, high) = material.band;
        let hz = low * (high / low).powf(roll(&mut noise)) * tune;
        let decay = material.grain * (0.6 + 0.8 * roll(&mut noise));
        let mut filter = Resonance::default();
        for (i, sample) in samples.iter_mut().skip((at * rate) as usize).enumerate() {
            let t = i as f32 / rate;
            if t > decay * 6.0 {
                break;
            }
            let envelope = (t / 0.0015).min(1.0) * (-t / decay).exp();
            *sample += filter.run(noise.next(), hz, material.width) * envelope * level;
        }
    }
    let crunch = samples.iter().fold(f32::EPSILON, |m, s| m.max(s.abs()));
    for (i, sample) in samples.iter_mut().enumerate() {
        let t = i as f32 / rate;
        let mut tone = 0.0;
        let (hz, force) = material.thump;
        // Le choc : une note grave qui tombe vite.
        tone += (TAU * hz * tune * t * (1.0 - t * 2.0).max(0.5)).sin() * force * (-t / 0.035).exp();
        for &(hz, force, length) in &material.modes {
            tone += (TAU * hz * tune * t).sin() * force * (-t / length).exp();
        }
        *sample = *sample / crunch + tone * (t / 0.001).min(1.0);
    }
    Clip {
        rate: RATE,
        channels: 1,
        samples,
    }
}
