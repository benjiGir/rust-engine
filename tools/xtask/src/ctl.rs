//! `cargo xtask ctl <commande>...` : envoie des commandes au jeu lancé avec
//! `VOXEL_CONTROL` (voir `games/voxel/src/control.rs`) et affiche ses réponses.
//!
//! Chaque argument est une commande : `cargo xtask ctl "goto 0 80 0" "wait 2" state`.
//! Sans argument, les commandes sont lues sur l'entrée standard, une par ligne.
//! Le port : `VOXEL_CONTROL` s'il est défini, sinon 7878.

use std::io::{BufRead as _, BufReader, Write as _};
use std::net::TcpStream;
use std::time::Duration;

use anyhow::{Context as _, Result, bail};

const DEFAULT_PORT: u16 = 7878;

pub fn run(mut commands: Vec<String>) -> Result<()> {
    // `--port N` : piloter une autre fenêtre (un invité lancé avec `VOXEL_CONTROL=N`).
    let forced = if commands.first().is_some_and(|c| c == "--port") {
        let port = commands
            .get(1)
            .context("--port : un numéro de port")?
            .parse::<u16>()
            .context("--port : un numéro de port")?;
        commands.drain(..2);
        Some(port)
    } else {
        None
    };
    let port = match forced.map(Ok).or_else(|| {
        std::env::var("VOXEL_CONTROL")
            .ok()
            .map(|v| v.trim().parse::<u16>())
    }) {
        Some(Ok(1)) | None => DEFAULT_PORT,
        Some(Ok(port)) => port,
        Some(Err(_)) => bail!("VOXEL_CONTROL doit être un numéro de port"),
    };
    let stream = TcpStream::connect(("127.0.0.1", port)).with_context(|| {
        format!("pas de jeu sur le port {port} : le lancer avec VOXEL_CONTROL={port}")
    })?;
    // Un `wait` dure au plus 120 s : au-delà, le jeu ne répond plus.
    stream.set_read_timeout(Some(Duration::from_secs(150)))?;
    let mut writer = stream.try_clone()?;
    let mut replies = BufReader::new(stream).lines();
    let mut send = |command: &str| -> Result<bool> {
        writeln!(writer, "{command}")?;
        let reply = replies
            .next()
            .context("le jeu a fermé la connexion")?
            .context("pas de réponse du jeu")?;
        println!("{reply}");
        Ok(reply.contains("\"ok\":true"))
    };
    let mut failed = 0;
    if commands.is_empty() {
        for line in std::io::stdin().lock().lines() {
            let line = line?;
            if !line.trim().is_empty() && !send(line.trim())? {
                failed += 1;
            }
        }
    } else {
        for command in &commands {
            if !send(command)? {
                failed += 1;
            }
        }
    }
    if failed > 0 {
        bail!("{failed} commande(s) refusée(s)");
    }
    Ok(())
}

/// Les compteurs d'objets GPU que lit `frame-stable` (voir `crates/engine_render/src/gpu_counters.rs`).
const GPU_KEYS: [&str; 10] = [
    "buffers",
    "textures",
    "texture_views",
    "bind_groups",
    "render_pipelines",
    "samplers",
    "shader_modules",
    "memory_allocations",
    "buffer_bytes",
    "texture_bytes",
];

/// Un nombre du JSON d'une réponse : `"clé":123`.
fn json_number(reply: &str, key: &str) -> Option<i64> {
    let start = reply.find(&format!("\"{key}\":"))? + key.len() + 3;
    let digits: String = reply[start..]
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '-')
        .collect();
    digits.parse().ok()
}

/// `cargo xtask frame-stable [secondes]` : le test « image stable ». Sur le jeu lancé avec
/// `VOXEL_CONTROL`, caméra immobile et monde chargé, lit les objets GPU vivants, attend (20 s par
/// défaut), les relit et échoue si l'un d'eux a augmenté : une fuite ou une création à chaque image.
/// À lancer après le chargement et un premier `wait`, pour que l'échauffement soit passé.
pub fn frame_stable(args: Vec<String>) -> Result<()> {
    let seconds: f32 = args
        .first()
        .map_or(Ok(20.0), |s| s.parse())
        .context("secondes")?;
    if !(1.0..=120.0).contains(&seconds) {
        bail!("frame-stable : de 1 à 120 secondes");
    }
    let port = match std::env::var("VOXEL_CONTROL")
        .ok()
        .map(|v| v.trim().parse::<u16>())
    {
        Some(Ok(1)) | None => DEFAULT_PORT,
        Some(Ok(port)) => port,
        Some(Err(_)) => bail!("VOXEL_CONTROL doit être un numéro de port"),
    };
    let stream = TcpStream::connect(("127.0.0.1", port))
        .with_context(|| format!("pas de jeu sur le port {port}"))?;
    stream.set_read_timeout(Some(Duration::from_secs(150)))?;
    let mut writer = stream.try_clone()?;
    let mut replies = BufReader::new(stream).lines();
    let mut ask = |command: &str| -> Result<String> {
        writeln!(writer, "{command}")?;
        replies
            .next()
            .context("le jeu a fermé la connexion")?
            .context("pas de réponse du jeu")
    };
    let before = ask("gpu")?;
    ask(&format!("wait {seconds}"))?;
    let after = ask("gpu")?;
    let mut grew = Vec::new();
    for key in GPU_KEYS {
        let (Some(a), Some(b)) = (json_number(&before, key), json_number(&after, key)) else {
            bail!("réponse inattendue du jeu : {before}");
        };
        println!("{key:>20} : {a} -> {b}");
        if b > a {
            grew.push(format!("{key} (+{})", b - a));
        }
    }
    if grew.is_empty() {
        println!("image stable : aucun objet GPU en plus après {seconds} s");
        Ok(())
    } else {
        bail!("pas stable : {}", grew.join(", "))
    }
}
