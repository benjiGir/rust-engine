//! Accent visuel de l'inscription, à la fin d'un cycle confirmé.

use engine_render::CubeInstance;
use glam::Vec3;

pub(super) fn inscription(out: &mut Vec<CubeInstance>, at: Vec3, remaining: f32) {
    let age = ((0.29 - remaining) / 0.29).clamp(0.0, 1.0);
    if remaining <= 0.0 || age <= 0.0 {
        return;
    }
    let flash = (age * 13.0).min(1.0) * (1.0 - age).powi(2);
    for i in 0..6 {
        let angle = i as f32 * std::f32::consts::TAU / 6.0 + age * 0.8;
        let (sin, cos) = angle.sin_cos();
        let reach = 0.076 + age * (0.25 + 0.025 * (i % 3) as f32);
        let spot = at + Vec3::new(cos * reach, 0.025 + 0.32 * age, sin * reach);
        let mut spark = CubeInstance::new(
            spot,
            Vec3::splat(0.035 + 0.025 * flash),
            Vec3::new(0.46, 1.0, 0.61),
        )
        .with_soft_particle()
        .with_light(1.0, 0.8);
        spark.opacity = flash;
        out.push(spark);
    }
}
