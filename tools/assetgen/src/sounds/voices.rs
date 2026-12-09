//! Les voix des créatures, synthétisées : une « corde vocale » (une onde en dents de scie, un peu
//! instable, mêlée de souffle) traverse trois résonances, comme la bouche d'un animal. Les recettes
//! sont dans `tools/assetgen/audio/voices.ron` : aucune prise, aucune licence à suivre.

use std::f32::consts::TAU;

use serde::Deserialize;

use super::Clip;

const RATE: u32 = 44_100;

/// Une syllabe : un meuglement, un grognement, un gloussement.
#[derive(Debug, Clone, Deserialize)]
pub struct Syllable {
    /// Début et durée, en secondes.
    pub at: f32,
    pub length: f32,
    /// Hauteur au début, au milieu et à la fin, en hertz.
    pub pitch: (f32, f32, f32),
    /// Les résonances : fréquence au début, à la fin, largeur, force.
    pub mouth: Vec<(f32, f32, f32, f32)>,
    /// La hauteur qui ondule : (battements par seconde, part de la hauteur).
    #[serde(default)]
    pub vibrato: (f32, f32),
    /// Le volume qui hache : (battements par seconde, profondeur de 0 à 1).
    #[serde(default)]
    pub flutter: (f32, f32),
    /// L'irrégularité de la voix (raclement), de 0 à 1.
    #[serde(default)]
    pub rough: f32,
    /// La part de souffle, de 0 (voix pure) à 1 (souffle seul).
    #[serde(default)]
    pub breath: f32,
    #[serde(default = "full")]
    pub level: f32,
    /// Montée et descente du volume, en secondes.
    #[serde(default = "short")]
    pub attack: f32,
    #[serde(default = "short")]
    pub release: f32,
}

fn full() -> f32 {
    1.0
}

fn short() -> f32 {
    0.03
}

#[derive(Debug, Deserialize)]
pub struct Voice {
    pub name: String,
    /// Le nombre de prises : `name`, `name_1`, `name_2`...
    pub takes: u32,
    pub syllables: Vec<Syllable>,
}

pub(super) struct Noise(pub(super) u32);

impl Noise {
    /// Entre -1 et 1.
    pub(super) fn next(&mut self) -> f32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 17;
        self.0 ^= self.0 << 5;
        (self.0 >> 8) as f32 / (1u32 << 23) as f32 - 1.0
    }
}

/// Un filtre passe-bande à deux pôles.
#[derive(Default, Clone, Copy)]
pub(super) struct Resonance {
    x1: f32,
    x2: f32,
    y1: f32,
    y2: f32,
}

impl Resonance {
    pub(super) fn run(&mut self, x: f32, frequency: f32, width: f32) -> f32 {
        let w = TAU * frequency.clamp(40.0, 9000.0) / RATE as f32;
        let alpha = w.sin() * width / (2.0 * frequency.max(40.0));
        let y = (alpha * (x - self.x2) + 2.0 * w.cos() * self.y1 - (1.0 - alpha) * self.y2)
            / (1.0 + alpha);
        (self.x2, self.x1) = (self.x1, x);
        (self.y2, self.y1) = (self.y1, y);
        y
    }
}

fn sing(out: &mut [f32], s: &Syllable, tune: f32, stretch: f32, noise: &mut Noise) {
    let start = (s.at * stretch * RATE as f32) as usize;
    let length = s.length * stretch;
    let frames = (length * RATE as f32) as usize;
    let mut mouth = vec![Resonance::default(); s.mouth.len()];
    let (mut phase, mut jitter, mut drift) = (0.0f32, 0.0f32, 0.0f32);
    for (i, sample) in out.iter_mut().skip(start).take(frames).enumerate() {
        let t = i as f32 / RATE as f32;
        let u = t / length;
        // La hauteur passe par ses trois points sans angle.
        let (a, b, c) = s.pitch;
        let control = 2.0 * b - (a + c) / 2.0;
        let base = (1.0 - u) * (1.0 - u) * a + 2.0 * u * (1.0 - u) * control + u * u * c;
        drift += 0.004 * (noise.next() - drift);
        jitter += 0.08 * (noise.next() - jitter);
        let wave = (TAU * s.vibrato.0 * t).sin() * s.vibrato.1;
        let hz = base * tune * (1.0 + wave + drift * 0.15 + jitter * s.rough * 0.9);
        let step = (hz / RATE as f32).clamp(0.0, 0.45);
        phase = (phase + step).fract();
        // La dent de scie, adoucie à sa cassure pour ne pas grésiller.
        let mut saw = 2.0 * phase - 1.0;
        if phase < step {
            let p = phase / step;
            saw -= p + p - p * p - 1.0;
        } else if phase > 1.0 - step {
            let p = (phase - 1.0) / step;
            saw -= p * p + p + p + 1.0;
        }
        let source = saw * (1.0 - s.breath) + noise.next() * s.breath;
        let mut voice = source * 0.04;
        for (filter, &(from, to, width, gain)) in mouth.iter_mut().zip(&s.mouth) {
            voice += filter.run(source, (from + (to - from) * u) * tune.sqrt(), width) * gain;
        }
        let envelope = (t / s.attack).min(1.0) * ((length - t) / s.release).clamp(0.0, 1.0);
        let beat = 0.5 + 0.5 * (TAU * s.flutter.0 * t).cos();
        let chop = 1.0 - s.flutter.1 * beat * (1.0 + jitter * s.rough).clamp(0.0, 1.5);
        *sample += voice * envelope * chop.max(0.0) * s.level;
    }
}

/// La prise numéro `take` : la même recette, un peu plus aiguë ou grave, plus lente ou rapide.
pub fn take(voice: &Voice, take: u32) -> Clip {
    let seed = voice.name.bytes().fold(0x811C_9DC5u32, |h, b| {
        (h ^ u32::from(b)).wrapping_mul(16_777_619)
    });
    let mut noise = Noise((seed ^ (take + 1).wrapping_mul(0x9E37_79B9)).max(1));
    let (tune, stretch) = if take == 0 {
        (1.0, 1.0)
    } else {
        (1.0 + noise.next() * 0.1, 1.0 + noise.next() * 0.14)
    };
    let end = voice
        .syllables
        .iter()
        .map(|s| (s.at + s.length) * stretch)
        .fold(0.0, f32::max);
    let mut samples = vec![0.0f32; (end * RATE as f32) as usize + RATE as usize / 20];
    for syllable in &voice.syllables {
        sing(&mut samples, syllable, tune, stretch, &mut noise);
    }
    // Un peu de saturation : le grain « lo-fi », et des crêtes moins pointues.
    let peak = samples.iter().fold(f32::EPSILON, |m, s| m.max(s.abs()));
    for sample in &mut samples {
        *sample = (*sample / peak * 1.6).tanh() * 0.6;
    }
    Clip {
        rate: RATE,
        channels: 1,
        samples,
    }
}
