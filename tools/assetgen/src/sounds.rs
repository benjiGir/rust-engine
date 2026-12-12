//! Banque sonore : prises enregistrées et niveaux reproductibles, sans téléchargement.
use anyhow::{Context, Result, ensure};
use serde::Deserialize;
use std::{
    collections::HashSet,
    fs,
    path::{Path, PathBuf},
};

mod voices;

#[derive(Debug, Clone, Copy, Deserialize)]
enum Kind {
    Effect,
    Footstep,
    Placement,
    Impact,
    Break,
    Voice,
    Ambient,
    Loop,
    Music,
    Chime,
    Whistle,
    RailCouple,
    RailBuffer,
    RailClank,
    RailRelease,
    RailDerail,
    SteamHiss,
    MailFlag,
    WireTension,
    ProspectPing,
    ElectricArc,
    PotionMist,
}
#[derive(Debug, Deserialize)]
struct Recipe {
    name: String,
    source: String,
    kind: Kind,
    #[serde(default)]
    lowpass: Option<f32>,
    /// Début et durée de la prise, en secondes dans l'enregistrement.
    #[serde(default)]
    cut: Option<(f32, f32)>,
    /// Transposition légère d'une prise de voix pour les réactions en jeu.
    #[serde(default = "natural_speed")]
    speed: f32,
}
fn natural_speed() -> f32 {
    1.0
}
#[derive(Debug, Clone)]
struct Clip {
    rate: u32,
    channels: usize,
    samples: Vec<f32>,
}
fn bank(root: &Path) -> Result<Vec<Recipe>> {
    let dir = root.join("tools/assetgen/audio");
    let read = |file: &str| -> Result<Vec<Recipe>> {
        let path = dir.join(file);
        Ok(ron::from_str(&fs::read_to_string(&path)?).with_context(|| file.to_owned())?)
    };
    let mut recipes = read("bank.ron")?;
    let recorded = read("recordings.ron")?;
    let overrides: HashSet<_> = recorded.iter().map(|recipe| recipe.name.as_str()).collect();
    recipes.retain(|recipe| !overrides.contains(recipe.name.as_str()));
    recipes.extend(recorded);
    // Les voix synthétisées de la faune : une recette par prise, `synth:<voix>:<prise>`.
    let synthetic: Vec<voices::Voice> =
        ron::from_str(&fs::read_to_string(dir.join("synth_voices.ron"))?)
            .context("synth_voices.ron")?;
    for voice in synthetic {
        for take in 0..voice.takes {
            let name = if take == 0 {
                voice.name.clone()
            } else {
                format!("{}_{take}", voice.name)
            };
            recipes.push(Recipe {
                name,
                source: format!("synth:{}:{take}", voice.name),
                kind: Kind::Voice,
                lowpass: None,
                cut: None,
                speed: 1.0,
            });
        }
    }
    let mut names = HashSet::new();
    for recipe in &recipes {
        ensure!(
            names.insert(&recipe.name),
            "prise en double : {}",
            recipe.name
        );
    }
    Ok(recipes)
}

/// Les sources sont importées en PCM une fois ; aucun codec externe à la génération.
fn read_wav(path: &Path) -> Result<Clip> {
    let bytes = fs::read(path).with_context(|| format!("source audio {}", path.display()))?;
    ensure!(
        bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WAVE",
        "WAV invalide : {}",
        path.display()
    );
    let (mut format, mut data, mut cursor) = (None, None, 12usize);
    while cursor + 8 <= bytes.len() {
        let size = u32::from_le_bytes(bytes[cursor + 4..cursor + 8].try_into()?) as usize;
        let start = cursor + 8;
        let end = start.checked_add(size).context("taille WAV excessive")?;
        ensure!(end <= bytes.len(), "chunk WAV tronqué");
        match &bytes[cursor..cursor + 4] {
            b"fmt " => {
                ensure!(size >= 16, "fmt tronqué");
                let u16_at = |i| u16::from_le_bytes([bytes[start + i], bytes[start + i + 1]]);
                let rate = u32::from_le_bytes(bytes[start + 4..start + 8].try_into()?);
                ensure!(
                    u16_at(0) == 1 && u16_at(14) == 16,
                    "source attendue : PCM 16 bits"
                );
                let channels = u16_at(2) as usize;
                ensure!(
                    (1..=2).contains(&channels) && rate == 44_100,
                    "source attendue : mono/stéréo 44,1 kHz"
                );
                format = Some((rate, channels));
            }
            b"data" => data = Some(&bytes[start..end]),
            _ => {}
        }
        cursor = end + size % 2;
    }
    let (rate, channels) = format.context("fmt absent")?;
    let data = data.context("données absentes")?;
    ensure!(
        !data.is_empty() && data.len() % (channels * 2) == 0,
        "PCM incomplet"
    );
    Ok(Clip {
        rate,
        channels,
        samples: data
            .as_chunks::<2>()
            .0
            .iter()
            .map(|b| i16::from_le_bytes([b[0], b[1]]) as f32 / 32768.0)
            .collect(),
    })
}
fn db(value: f32) -> f32 {
    10.0f32.powf(value / 20.0)
}
fn filter(clip: &mut Clip, lowpass: Option<f32>) {
    let alpha = (-std::f32::consts::TAU * 35.0 / clip.rate as f32).exp();
    let low = lowpass.map(|hz| 1.0 - (-std::f32::consts::TAU * hz / clip.rate as f32).exp());
    for channel in 0..clip.channels {
        let (mut x, mut y, mut smooth) = (clip.samples[channel], 0.0, 0.0);
        for sample in clip.samples.iter_mut().skip(channel).step_by(clip.channels) {
            let input = *sample;
            y = alpha * (y + input - x);
            x = input;
            *sample = if let Some(a) = low {
                smooth += a * (y - smooth);
                smooth
            } else {
                y
            };
        }
    }
}
fn trim(clip: &mut Clip) {
    let peak = clip
        .samples
        .iter()
        .copied()
        .fold(0.0f32, |m, s| m.max(s.abs()));
    let frames = clip.samples.len() / clip.channels;
    let active = |i: usize| {
        clip.samples[i * clip.channels..(i + 1) * clip.channels]
            .iter()
            .any(|s| s.abs() > peak * 0.003)
    };
    let start = (0..frames)
        .find(|&i| active(i))
        .unwrap_or(0)
        .saturating_sub((clip.rate / 200) as usize);
    let end = (0..frames)
        .rfind(|&i| active(i))
        .map_or(frames, |i| (i + (clip.rate / 25) as usize).min(frames));
    clip.samples = clip.samples[start * clip.channels..end * clip.channels].to_vec();
}
/// Puissance constante et traitement identique des canaux : pas de trou à la jointure.
fn loop_crossfade(clip: &mut Clip) {
    let frames = clip.samples.len() / clip.channels;
    let fade = (clip.rate as usize * 3 / 4).min(frames / 4);
    if fade < 2 {
        return;
    }
    let body = frames - fade;
    for frame in 0..fade {
        let angle = frame as f32 / (fade - 1) as f32 * std::f32::consts::FRAC_PI_2;
        for channel in 0..clip.channels {
            let head = frame * clip.channels + channel;
            let tail = (body + frame) * clip.channels + channel;
            clip.samples[head] =
                clip.samples[tail] * angle.cos() + clip.samples[head] * angle.sin();
        }
    }
    clip.samples.truncate(body * clip.channels);
}
fn fades(clip: &mut Clip) {
    let frames = clip.samples.len() / clip.channels;
    let attack = (clip.rate as usize / 500).min(frames / 4).max(1);
    let release = (clip.rate as usize / 30).min(frames / 4).max(1);
    for frame in 0..frames {
        let gain = (frame as f32 / attack as f32).min(1.0)
            * ((frames - 1 - frame) as f32 / release as f32).min(1.0);
        for sample in &mut clip.samples[frame * clip.channels..(frame + 1) * clip.channels] {
            *sample *= gain;
        }
    }
}
/// Motif original monté à partir d'une cloche enregistrée, sans oscillateur continu.
fn chime(source: &Clip) -> Clip {
    let mut out = Clip {
        rate: source.rate,
        channels: source.channels,
        samples: vec![0.0; source.rate as usize * source.channels * 3],
    };
    for (voice, semitones) in [0.0f32, 7.0, 4.0, 12.0].into_iter().enumerate() {
        let ratio = 2.0f32.powf(semitones / 12.0);
        let offset = (voice as f32 * 0.19 * source.rate as f32) as usize;
        for frame in offset..out.samples.len() / out.channels {
            let at = (frame - offset) as f32 * ratio;
            let index = at as usize;
            if (index + 1) * source.channels >= source.samples.len() {
                break;
            }
            for channel in 0..out.channels {
                let a = source.samples[index * source.channels + channel];
                let b = source.samples[(index + 1) * source.channels + channel];
                out.samples[frame * out.channels + channel] += (a + (b - a) * at.fract()) * 0.45;
            }
        }
    }
    out
}
/// Sifflet original à trois tuyaux : le souffle d'une prise de pluie enregistrée, passé dans des
/// résonateurs qui montent un peu en hauteur à l'attaque.
fn whistle(source: &Clip) -> Clip {
    const PIPES: [(f32, f32); 6] = [
        (466.0, 1.0),
        (587.0, 0.8),
        (698.0, 0.7),
        (932.0, 0.25),
        (1174.0, 0.16),
        (1397.0, 0.1),
    ];
    const SECONDS: f32 = 1.4;
    const RING: f32 = 0.9988;
    let rate = source.rate as f32;
    let frames = (SECONDS * rate) as usize;
    let noise: Vec<f32> = source
        .samples
        .chunks_exact(source.channels)
        .map(|frame| frame[0])
        .cycle()
        .skip(source.rate as usize / 2)
        .take(frames)
        .collect();
    let mut tones = vec![0.0f32; frames];
    for (pitch, level) in PIPES {
        let (mut y1, mut y2) = (0.0f32, 0.0f32);
        for (frame, (&x, out)) in noise.iter().zip(&mut tones).enumerate() {
            let bend = 1.0 - 0.06 * (-(frame as f32 / rate) / 0.07).exp();
            let w = std::f32::consts::TAU * pitch * bend / rate;
            let y = 2.0 * RING * w.cos() * y1 - RING * RING * y2 + (1.0 - RING) * x;
            (y1, y2) = (y, y1);
            *out += y * level;
        }
    }
    let loudest = |samples: &[f32]| samples.iter().fold(f32::EPSILON, |m, s| m.max(s.abs()));
    let (tone, breath) = (loudest(&tones), loudest(&noise));
    let samples = tones
        .iter()
        .zip(&noise)
        .enumerate()
        .map(|(frame, (&t, &n))| {
            let at = frame as f32 / rate;
            let envelope = (at / 0.08).min(1.0) * ((SECONDS - at) / 0.35).min(1.0);
            (t / tone * 0.5 + n / breath * 0.05) * envelope
        })
        .collect();
    Clip {
        rate: source.rate,
        channels: 1,
        samples,
    }
}
/// Montage de chocs brefs à partir de la banque métallique enregistrée. Chaque frappe
/// change de hauteur et de résonance suivant la pièce qui prend le contact.
fn metal_foley(source: &Clip, kind: Kind) -> Clip {
    // (délai, vitesse de lecture, gain, coupure, amortissement)
    let layers: &[(f32, f32, f32, f32, f32)] = match kind {
        Kind::RailCouple => &[
            (0., 0.62, 0.93, 870., 0.17),
            (0.023, 1.09, 0.71, 4200., 0.10),
            (0.083, 1.44, 0.42, 5000., 0.072),
        ],
        Kind::RailBuffer => &[
            (0., 0.46, 1.06, 600., 0.20),
            (0.021, 0.74, 0.64, 1350., 0.13),
            (0.102, 1.22, 0.24, 2400., 0.11),
        ],
        Kind::RailClank => &[
            (0., 0.88, 0.87, 3200., 0.078),
            (0.035, 1.32, 0.21, 4000., 0.075),
        ],
        Kind::RailRelease => &[
            (0., 1.38, 0.44, 5200., 0.059),
            (0.071, 0.94, 0.72, 3450., 0.083),
            (0.168, 1.46, 0.26, 4200., 0.061),
        ],
        Kind::RailDerail => &[
            (0., 0.40, 0.95, 760., 0.24),
            (0.047, 0.71, 0.68, 2100., 0.15),
            (0.136, 1.15, 0.52, 6900., 0.089),
            (0.227, 0.85, 0.33, 3300., 0.16),
        ],
        Kind::MailFlag => &[
            (0., 1.24, 0.30, 2400., 0.075),
            (0.195, 1.32, 0.74, 5400., 0.065),
        ],
        Kind::WireTension => &[
            (0., 0.72, 0.40, 1700., 0.08),
            (0.052, 1.88, 0.17, 4300., 0.08),
            (0.095, 1.25, 0.60, 5600., 0.062),
        ],
        Kind::ProspectPing => &[
            (0., 0.75, 0.56, 2350., 0.083),
            (0.067, 1.65, 0.63, 5600., 0.12),
        ],
        _ => unreachable!("recette métallique"),
    };
    let rate = source.rate as f32;
    let input: Vec<f32> = source
        .samples
        .chunks_exact(source.channels)
        .map(|frame| frame.iter().sum::<f32>() / source.channels as f32)
        .collect();
    let duration = if matches!(kind, Kind::RailDerail) {
        0.78
    } else {
        0.54
    };
    let mut samples = vec![0.0; (rate * duration) as usize];
    for &(delay, pitch, gain, cutoff, decay) in layers {
        let start = (delay * rate) as usize;
        let alpha = 1.0 - (-std::f32::consts::TAU * cutoff / rate).exp();
        let mut low = 0.0;
        for (frame, sample) in samples[start..].iter_mut().enumerate() {
            let at = frame as f32 * pitch;
            let index = at as usize;
            if index + 1 >= input.len() {
                break;
            }
            let tone = input[index] + (input[index + 1] - input[index]) * at.fract();
            low += alpha * (tone - low);
            let weight = (-(frame as f32) / (rate * decay)).exp();
            *sample += gain * low * weight;
        }
    }
    for (i, sample) in samples.iter_mut().enumerate() {
        let t = i as f32 / rate;
        let (onset, pitch, falloff, level) = match kind {
            Kind::WireTension => (0.095, 310.0 + 420.0 * t, 14.0, 0.052),
            Kind::ProspectPing => (0.066, 1120.0, 12.0, 0.083),
            _ => continue,
        };
        let age = t - onset;
        if age >= 0.0 {
            let wave = std::f32::consts::TAU * pitch * age;
            let envelope = (age / 0.004).min(1.0) * (-age * falloff).exp();
            *sample += (wave.sin() + 0.29 * (wave * 1.93).sin()) * level * envelope;
        }
    }
    Clip {
        rate: source.rate,
        channels: 1,
        samples,
    }
}

fn steam_hiss(source: &Clip, mist: bool) -> Clip {
    let rate = source.rate as f32;
    let duration = if mist { 0.54 } else { 0.81 };
    let mut low = 0.0;
    let mut high = 0.0;
    let samples = source
        .samples
        .chunks_exact(source.channels)
        .cycle()
        .skip(source.rate as usize)
        .take((rate * duration) as usize)
        .enumerate()
        .map(|(i, frame)| {
            let t = i as f32 / rate;
            let source = frame.iter().sum::<f32>() / frame.len() as f32;
            low += 0.12 * (source - low);
            high += 0.55 * (source - high);
            let edge = (t / 0.048).min(1.0) * ((duration - t) / 0.27).min(1.0);
            let pulsing = if mist {
                0.62 + 0.38 * (t * 35.0).sin().powi(2)
            } else {
                0.80 + 0.20 * (t * 53.0).sin().powi(2)
            };
            (high - low) * edge * pulsing
        })
        .collect();
    Clip {
        rate: source.rate,
        channels: 1,
        samples,
    }
}

/// Amorçage, crépitement et claquement de l'arc, à partir d'une prise de pluie filtrée.
fn electric_arc(source: &Clip) -> Clip {
    let rate = source.rate as f32;
    let mut slow = 0.0;
    let mut fast = 0.0;
    let samples = source
        .samples
        .chunks_exact(source.channels)
        .cycle()
        .skip(source.rate as usize * 2)
        .take((rate * 0.245) as usize)
        .enumerate()
        .map(|(i, frame)| {
            let t = i as f32 / rate;
            let input = frame.iter().sum::<f32>() / frame.len() as f32;
            slow += 0.09 * (input - slow);
            fast += 0.64 * (input - fast);
            let crack = [0.004, 0.032, 0.068, 0.102]
                .iter()
                .map(|delay| t - delay)
                .filter(|&age| age >= 0.0)
                .map(|age| (age / 0.0015).min(1.0) * (-age * 128.0).exp())
                .sum::<f32>();
            let resonance = (std::f32::consts::TAU * (1550.0 - 3200.0 * t) * t).sin();
            (fast - slow) * (2.8 * crack + 0.32 * (-t * 16.0).exp()) + resonance * 0.034 * crack
        })
        .collect();
    Clip {
        rate: source.rate,
        channels: 1,
        samples,
    }
}

fn rms(clip: &Clip) -> f32 {
    (clip
        .samples
        .iter()
        .map(|s| (*s as f64).powi(2))
        .sum::<f64>()
        / clip.samples.len() as f64)
        .sqrt() as f32
}

/// Retient les pointes isolées pour que la matière reste audible au même volume.
fn round_transients(clip: &mut Clip) {
    let knee = (rms(clip) * 4.0).max(0.002);
    for sample in &mut clip.samples {
        let excess = sample.abs() - knee;
        if excess > 0.0 {
            *sample = sample.signum() * (knee + knee * (excess / knee).tanh());
        }
    }
}

fn normalize(clip: &mut Clip, rms_db: f32, peak_db: f32, name: &str) -> Result<()> {
    let rms = rms(clip);
    let peak = clip
        .samples
        .iter()
        .copied()
        .fold(0.0f32, |m, s| m.max(s.abs()));
    ensure!(
        rms > 0.000001 && peak.is_finite(),
        "source silencieuse : {}",
        name
    );
    // Garder de la marge au mélange, sans amplifier un souffle de plus de 12 dB.
    let gain = (db(rms_db) / rms).min(db(peak_db) / peak).min(4.0);
    for sample in &mut clip.samples {
        *sample *= gain;
    }
    Ok(())
}

fn prepare(root: &Path, recipe: &Recipe) -> Result<Clip> {
    let mut clip = if let Some(rest) = recipe.source.strip_prefix("synth:") {
        synthesize(root, rest)?
    } else {
        read_wav(&root.join("tools/assetgen/audio").join(&recipe.source))?
    };
    if let Some((start, duration)) = recipe.cut {
        let rate = clip.rate as f32;
        let frame = |seconds: f32| (seconds * rate).round() as usize * clip.channels;
        let from = frame(start);
        let to = frame(start + duration).min(clip.samples.len());
        ensure!(
            start.is_finite() && start >= 0.0 && duration.is_finite() && from < to,
            "coupe invalide : {}",
            recipe.name
        );
        clip.samples = clip.samples[from..to].to_vec();
    }
    if recipe.speed != 1.0 {
        ensure!(
            (0.7..=1.3).contains(&recipe.speed),
            "vitesse invalide : {}",
            recipe.name
        );
        let frames = clip.samples.len() / clip.channels;
        let out_frames = (frames as f32 / recipe.speed) as usize;
        let mut shifted = Vec::with_capacity(out_frames * clip.channels);
        for frame in 0..out_frames {
            let at = frame as f32 * recipe.speed;
            let lo = (at as usize).min(frames - 1);
            let hi = (lo + 1).min(frames - 1);
            let mix = at.fract();
            for channel in 0..clip.channels {
                let a = clip.samples[lo * clip.channels + channel];
                let b = clip.samples[hi * clip.channels + channel];
                shifted.push(a + (b - a) * mix);
            }
        }
        clip.samples = shifted;
    }
    filter(&mut clip, recipe.lowpass);
    if matches!(recipe.kind, Kind::Chime) {
        clip = chime(&clip);
    }
    if matches!(recipe.kind, Kind::Whistle) {
        clip = whistle(&clip);
    }
    if matches!(
        recipe.kind,
        Kind::RailCouple
            | Kind::RailBuffer
            | Kind::RailClank
            | Kind::RailRelease
            | Kind::RailDerail
            | Kind::MailFlag
            | Kind::WireTension
            | Kind::ProspectPing
    ) {
        clip = metal_foley(&clip, recipe.kind);
    }
    if matches!(recipe.kind, Kind::SteamHiss | Kind::PotionMist) {
        clip = steam_hiss(&clip, matches!(recipe.kind, Kind::PotionMist));
    }
    if matches!(recipe.kind, Kind::ElectricArc) {
        clip = electric_arc(&clip);
    }
    if matches!(recipe.kind, Kind::Loop) {
        loop_crossfade(&mut clip);
    } else {
        trim(&mut clip);
        fades(&mut clip);
    }
    if matches!(
        recipe.kind,
        Kind::Footstep | Kind::Placement | Kind::Impact | Kind::Break
    ) {
        round_transients(&mut clip);
    }
    let (rms_db, peak_db) = match recipe.kind {
        Kind::Effect => (-23.0, -6.0),
        Kind::Footstep => (-27.0, -9.0),
        Kind::Placement => (-23.0, -7.0),
        Kind::Impact => (-26.0, -9.0),
        Kind::Break => (-22.0, -6.0),
        Kind::Voice => (-25.0, -7.0),
        Kind::Ambient => (-28.0, -10.0),
        Kind::Loop => (-31.0, -12.0),
        Kind::Chime => (-27.0, -9.0),
        Kind::Whistle => (-22.0, -8.0),
        Kind::RailCouple => (-20.0, -6.0),
        Kind::RailBuffer => (-20.0, -6.0),
        Kind::RailClank | Kind::RailRelease => (-24.0, -8.0),
        Kind::RailDerail => (-18.0, -6.0),
        Kind::SteamHiss | Kind::MailFlag => (-24.0, -8.0),
        Kind::WireTension | Kind::ProspectPing => (-24.0, -8.0),
        Kind::ElectricArc => (-21.0, -6.0),
        Kind::PotionMist => (-27.0, -10.0),
        Kind::Music => unreachable!("les morceaux sont des masters OGG versionnés"),
    };
    normalize(&mut clip, rms_db, peak_db, &recipe.name)?;
    Ok(clip)
}

/// Une prise synthétisée : `voix:prise`, cherchée dans `synth_voices.ron`.
fn synthesize(root: &Path, spec: &str) -> Result<Clip> {
    let (name, take) = spec
        .rsplit_once(':')
        .context("source synthétique invalide")?;
    let voices: Vec<voices::Voice> = ron::from_str(&fs::read_to_string(
        root.join("tools/assetgen/audio/synth_voices.ron"),
    )?)?;
    let voice = voices
        .iter()
        .find(|v| v.name == name)
        .with_context(|| format!("voix inconnue : {name}"))?;
    Ok(voices::take(voice, take.parse()?))
}

fn wav_bytes(clip: &Clip) -> Vec<u8> {
    let size = (clip.samples.len() * 2) as u32;
    let channels = clip.channels as u16;
    let mut b = Vec::with_capacity(size as usize + 44);
    b.extend(b"RIFF");
    b.extend((36 + size).to_le_bytes());
    b.extend(b"WAVEfmt ");
    b.extend(16u32.to_le_bytes());
    b.extend(1u16.to_le_bytes());
    b.extend(channels.to_le_bytes());
    b.extend(clip.rate.to_le_bytes());
    b.extend((clip.rate * channels as u32 * 2).to_le_bytes());
    b.extend((channels * 2).to_le_bytes());
    b.extend(16u16.to_le_bytes());
    b.extend(b"data");
    b.extend(size.to_le_bytes());
    for sample in &clip.samples {
        let value = (sample.clamp(-1.0, 1.0) * 32767.0).round() as i16;
        b.extend(value.to_le_bytes());
    }
    b
}
pub fn generate(root: &Path) -> Result<Vec<PathBuf>> {
    let dir = root.join("assets/core/sounds");
    fs::create_dir_all(&dir)?;
    let mut paths = Vec::new();
    for recipe in bank(root)? {
        ensure!(!recipe.name.contains(['/', '\\']), "nom de son invalide");
        let music = matches!(recipe.kind, Kind::Music);
        let path = dir.join(format!(
            "{}.{}",
            recipe.name,
            if music { "ogg" } else { "wav" }
        ));
        if music {
            fs::copy(
                root.join("tools/assetgen/audio").join(&recipe.source),
                &path,
            )?;
        } else {
            fs::write(&path, wav_bytes(&prepare(root, &recipe)?))?;
        }
        paths.push(path);
    }
    let credits = dir.join("CREDITS.md");
    fs::copy(root.join("tools/assetgen/audio/CREDITS.md"), &credits)?;
    paths.push(credits);
    Ok(paths)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn root() -> PathBuf {
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
    }
    #[test]
    fn masters_are_finite_quiet_enough_and_have_no_abrupt_effect_edges() {
        let root = root();
        for recipe in bank(&root).unwrap() {
            if matches!(recipe.kind, Kind::Music) {
                continue;
            }
            let clip = prepare(&root, &recipe).unwrap();
            assert!(
                clip.samples.len() > clip.rate as usize / 25,
                "{}",
                recipe.name
            );
            let peak = clip
                .samples
                .iter()
                .copied()
                .fold(0.0f32, |m, s| m.max(s.abs()));
            assert!(
                peak > 0.001 && peak <= db(-6.0) + 0.00001,
                "{} : pic {peak}",
                recipe.name
            );
            if !matches!(recipe.kind, Kind::Loop) {
                assert_eq!(clip.samples[0], 0.0, "{}", recipe.name);
                assert_eq!(*clip.samples.last().unwrap(), 0.0, "{}", recipe.name);
            }
        }
    }
    #[test]
    fn recorded_takes_have_distinct_cuts_and_fit_their_actions() {
        let root = root();
        let mut takes = std::collections::HashMap::<_, Vec<Vec<f32>>>::new();
        for recipe in bank(&root).unwrap().into_iter().filter(|recipe| {
            matches!(
                recipe.kind,
                Kind::Footstep | Kind::Placement | Kind::Impact | Kind::Break | Kind::Voice
            )
        }) {
            let clip = prepare(&root, &recipe).unwrap();
            let seconds = clip.samples.len() as f32 / clip.rate as f32;
            let limit = if matches!(recipe.kind, Kind::Voice) {
                2.5
            } else {
                0.52
            };
            assert_eq!(clip.channels, 1, "{}", recipe.name);
            assert!(
                (0.04..limit).contains(&seconds),
                "{} : {seconds} s",
                recipe.name
            );
            let family = recipe
                .name
                .trim_end_matches(|c: char| c.is_ascii_digit())
                .trim_end_matches('_');
            let previous = takes.entry(family.to_owned()).or_default();
            assert!(!previous.contains(&clip.samples), "{}", recipe.name);
            previous.push(clip.samples);
        }
        for material in ["soft", "hard", "wood", "sand", "snow", "metal"] {
            for action in ["step", "place", "break"] {
                assert_eq!(takes[&format!("{action}_{material}")].len(), 4);
            }
        }
        assert_eq!(takes["break_glass"].len(), 4);
        for animal in [
            "cow", "sheep", "pig", "chicken", "horse", "alpaca", "villager", "prowler", "spitter",
            "rabbit", "deer", "fox", "capybara", "duck", "goose", "bird", "cat", "dog",
        ] {
            for (event, count) in [("idle", 3), ("hurt", 2), ("death", 1)] {
                assert_eq!(takes[&format!("{animal}_{event}")].len(), count);
            }
        }
        for (name, count) in [("shark_hurt", 2), ("shark_death", 1)] {
            assert_eq!(takes[name].len(), count);
        }
        assert_eq!(takes["fish_hurt"].len(), 2);
        assert_eq!(takes["fish_death"].len(), 1);
    }
    #[test]
    fn loop_joint_is_natural_and_stereo_stays_in_phase() {
        let samples: Vec<f32> = (0..44_100 * 2)
            .flat_map(|i| {
                let s = (i as f32 * std::f32::consts::TAU * 100.0 / 44_100.0).sin() * 0.3;
                [s, s]
            })
            .collect();
        let mut clip = Clip {
            rate: 44_100,
            channels: 2,
            samples,
        };
        loop_crossfade(&mut clip);
        assert!((clip.samples[0] - clip.samples[clip.samples.len() - 2]).abs() < 0.01);
        assert!(clip.samples.as_chunks::<2>().0.iter().all(|f| f[0] == f[1]));
    }
    #[test]
    fn wav_keeps_rate_channels_and_exact_pcm_length() {
        let clip = Clip {
            rate: 44_100,
            channels: 2,
            samples: vec![0.0, 0.5, -0.5, 0.0],
        };
        let b = wav_bytes(&clip);
        assert_eq!(&b[..4], b"RIFF");
        assert_eq!(b.len(), 52);
        assert_eq!(&b[22..24], &2u16.to_le_bytes());
        assert_eq!(&b[24..28], &44_100u32.to_le_bytes());
    }
}
