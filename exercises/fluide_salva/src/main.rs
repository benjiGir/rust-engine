//! Essai de fluide en particules (`docs/plan-eau.md`, phase E5) : un seau versé dans une cuve où
//! flotte un cube, avec `salva3d` pour l'eau et Rapier pour le cube et les parois.
//!
//! ```text
//! cargo run --release -- mesure          # coût d'un pas selon la finesse
//! cargo run --release -- film DOSSIER    # images PPM à 30 par seconde
//! ```
//!
//! Une unité vaut un bloc.

mod picture;
mod scene;

use std::time::Instant;

use scene::{STEP, Scene};

/// Durée simulée : le temps de verser, puis de se calmer.
const SECONDS: f32 = 6.0;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("mesure") => measure(),
        Some("film") => film(args.get(1).expect("film DOSSIER")),
        _ => eprintln!("usage : mesure | film DOSSIER"),
    }
}

fn measure() {
    println!("rayon | particules | pas moyen | pas le plus long | part d'une image à 60 i/s");
    for radius in [0.1, 0.07, 0.05, 0.035] {
        let mut scene = Scene::new(radius);
        let steps = (SECONDS / STEP) as usize;
        let (mut total, mut worst) = (0.0, 0.0_f64);
        for _ in 0..steps {
            let start = Instant::now();
            scene.step();
            let ms = start.elapsed().as_secs_f64() * 1000.0;
            total += ms;
            worst = worst.max(ms);
        }
        let mean = total / steps as f64;
        println!(
            "{radius} | {} | {mean:.1} ms | {worst:.1} ms | {:.0} %",
            scene.particles().len(),
            mean / (1000.0 / 60.0) * 100.0
        );
        scene.check();
    }
}

fn film(folder: &str) {
    std::fs::create_dir_all(folder).expect("dossier des images");
    let mut scene = Scene::new(0.045);
    let frames = (SECONDS * 30.0) as usize;
    for frame in 0..frames {
        scene.step();
        scene.step();
        picture::save(&scene, &format!("{folder}/f{frame:04}.ppm"));
    }
    scene.check();
}
