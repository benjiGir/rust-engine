use super::*;
use crate::worldgen::generation::GenerationVersion;
use crate::worldgen::generator::TerrainGenerator;

fn generator(version: GenerationVersion) -> TerrainGenerator {
    TerrainGenerator::new(42)
        .with_version(version)
        .expect("la génération s'initialise")
}

#[test]
fn every_biome_of_the_file_exists_and_has_one_air() {
    let g = generator(GenerationVersion::V5);
    let text = include_str!("../../../../../assets/core/worldgen/atmosphere_v5.ron");
    let file: AirFile = ron::from_str(text).expect("fichier lisible");
    for key in file.air.iter().flat_map(|a| &a.biomes) {
        assert!(g.biomes().id(key).is_some(), "biome inconnu : {key}");
    }
    Atmosphere::parse(text, g.biomes()).expect("aucun doublon");
}

#[test]
fn older_versions_keep_the_usual_sky() {
    let g = generator(GenerationVersion::V4);
    for k in 0..40 {
        assert_eq!(g.air_at(k as f32 * 517.0, k as f32 * -311.0), Air::CLEAR);
    }
}

/// Une longue marche, bloc par bloc : la teinte et la vue changent, mais jamais d'un coup.
#[test]
fn the_air_changes_smoothly_along_a_walk() {
    let g = generator(GenerationVersion::V5);
    let mut last = g.air_at(-3_000.0, 1_000.0);
    let (mut tinted, mut misty) = (0, 0);
    for x in -2_999..3_000 {
        let air = g.air_at(x as f32, 1_000.0);
        let step = |a: f32, b: f32| (a - b).abs();
        assert!(step(air.fog, last.fog) < 0.02, "vue en x = {x}");
        assert!(
            step(air.haze_amount, last.haze_amount) < 0.03,
            "force en x = {x}"
        );
        // La couleur effective : ce que la teinte ajoute au ciel.
        for c in 0..3 {
            assert!(
                step(
                    air.haze[c] * air.haze_amount,
                    last.haze[c] * last.haze_amount
                ) < 0.03,
                "teinte en x = {x}"
            );
        }
        tinted += u32::from(air.haze_amount > 0.2);
        misty += u32::from(air.fog < 0.9);
        last = air;
    }
    assert!(tinted > 100, "{tinted} blocs teintés sur la marche");
    assert!(misty > 0, "aucune brume sur la marche");
}

#[test]
fn a_clear_neighbour_weakens_a_tint_without_darkening_it() {
    let pink = Air {
        haze: [0.9, 0.5, 0.5],
        haze_amount: 0.8,
        fog: 0.6,
        ..Air::CLEAR
    };
    let half = Air::CLEAR.lerp(pink, 0.5);
    for (got, want) in half.haze.iter().zip(pink.haze) {
        assert!((got - want).abs() < 1e-6, "{:?}", half.haze);
    }
    assert!((half.haze_amount - 0.4).abs() < 1e-6);
    assert!((half.fog - 0.8).abs() < 1e-6);
}
