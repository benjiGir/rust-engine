//! La génération v5 (`docs/plan-biomes-3.md`), lot L0 : le climat de la v4, des familles de biomes
//! dont la variante est tirée par grandes régions. Aucun biome ordinaire n'est un confetti, aucun
//! n'écrase les autres.

use std::collections::HashMap;

use engine_voxel::{BiomeKind, GenerationVersion, TerrainGenerator};

mod support {
    pub mod climate;
}
use support::climate::incoherent_borders;

fn generator(seed: u32) -> TerrainGenerator {
    TerrainGenerator::new(seed)
        .with_version(GenerationVersion::V5)
        .expect("la génération s'initialise")
}

/// La part (en %) de chaque biome dans les terres (tout sauf les océans), sur 49 km d'ouest en est et
/// d'un pôle à l'autre, un point tous les 128 blocs.
fn land_shares(g: &TerrainGenerator) -> HashMap<String, f64> {
    // La grille du terrain lointain est au quart de bloc : 32 points de grille = 128 blocs.
    const STEP: usize = 32;
    let mut counts = HashMap::<String, u32>::new();
    let mut total = 0;
    for gz in (-1536..1536).step_by(STEP) {
        for gx in (-6144..6144).step_by(STEP) {
            let biome = g.biome(g.column_at_grid_point(gx, gz).biome);
            if !matches!(biome.kind, BiomeKind::Ocean | BiomeKind::DeepOcean) {
                *counts.entry(biome.key.clone()).or_default() += 1;
                total += 1;
            }
        }
    }
    counts
        .into_iter()
        .map(|(key, n)| (key, f64::from(n) * 100.0 / f64::from(total)))
        .collect()
}

/// Les biomes que le relief seul place : les cours d'eau, les côtes, les pics et les volcans. Leur part
/// suit la forme du terrain, pas la table des climats.
const SHAPED_BY_RELIEF: [&str; 8] = [
    "core:river",
    "core:beach",
    "core:snowy_beach",
    "core:stony_shore",
    "core:fjord",
    "core:snowy_peaks",
    "core:stony_peaks",
    "core:volcano",
];

/// Les anciennes versions que de meilleurs biomes ont remplacées : absentes de la v5.
const REPLACED: [&str; 2] = ["core:prairie", "core:maple_woods"];

#[test]
fn v5_has_no_confetti_biome_and_no_overwhelming_one() {
    for seed in [7, 42, 99] {
        let g = generator(seed);
        let shares = land_shares(&g);
        let share = |key: &str| shares.get(key).copied().unwrap_or(0.0);
        let mut faults = Vec::new();
        for (_, def) in g.biomes().iter() {
            let key = def.key.as_str();
            if matches!(def.kind, BiomeKind::Ocean | BiomeKind::DeepOcean)
                || def.underground
                || REPLACED.contains(&key)
            {
                continue;
            }
            let (low, high) = match key {
                // Un cône par ci par là : présent, c'est tout.
                "core:volcano" => (0.001, 1.0),
                _ if SHAPED_BY_RELIEF.contains(&key) => (0.1, 12.0),
                _ => (0.3, 8.0),
            };
            if !(low..=high).contains(&share(key)) {
                faults.push(format!("{key} : {:.2} % (de {low} à {high})", share(key)));
            }
        }
        assert!(faults.is_empty(), "graine {seed} : {faults:#?}");
        for key in REPLACED {
            assert_eq!(share(key), 0.0, "graine {seed} : {key}");
        }
    }
}

#[test]
fn v5_land_borders_follow_the_climate_ladder() {
    for seed in [7, 99] {
        let g = generator(seed);
        let (permille, worst) = incoherent_borders(&g, -6000, 6000);
        assert!(
            permille <= 15,
            "graine {seed} : {permille} ‰, pires paires {worst:?}"
        );
    }
}

/// Les variantes sont bien tirées par régions : une même famille donne plusieurs biomes, et le
/// lointain voit les mêmes que le terrain proche.
#[test]
fn v5_far_and_near_terrain_agree_on_the_biomes() {
    let g = generator(42);
    let mut seen = std::collections::HashSet::new();
    let (mut same, mut total) = (0, 0);
    for z in (-3000..3000).step_by(500) {
        for x in (-6000..6000).step_by(500) {
            let near = g.column(x, z).biome;
            let far = g.column_at_grid_point(x / 4, z / 4).biome;
            seen.insert(near.0);
            total += 1;
            same += u32::from(near == far);
        }
    }
    // Près d'une frontière, la grille de 4 blocs du terrain proche peut différer du point exact.
    assert!(same * 100 >= total * 95, "{same} sur {total}");
    assert!(seen.len() >= 20, "{} biomes", seen.len());
}

/// Les biomes qui ont un relief à eux (lot L1).
const LANDFORMS: [&str; 3] = ["core:badlands", "core:sandstone_gorges", "core:dune_sea"];

/// Les mesas et les gorges ont de hauts plateaux et des falaises, les dunes ondulent sans falaise, et
/// aucun de ces reliefs ne dresse un mur à la frontière de son biome.
#[test]
fn v5_landforms_have_their_shape_and_no_wall_at_their_borders() {
    for seed in [7, 42, 99] {
        let g = generator(seed);
        // Par relief : colonnes, colonnes hautes, falaises (8 blocs ou plus en 4 blocs), somme des
        // écarts de hauteur sur 16 blocs.
        let mut inside = [(0_u32, 0_u32, 0_u32, 0_u32); 3];
        let (mut borders, mut walls) = (0, 0);
        for gz in (-1536..1536).step_by(16) {
            for gx in (-1536..1536).step_by(16) {
                let here = g.column_at_grid_point(gx, gz);
                let east = g.column_at_grid_point(gx + 1, gz);
                let step = (here.height - east.height).abs();
                let key = g.biome(here.biome).key.as_str();
                let shaped = LANDFORMS.iter().position(|&k| k == key);
                let east_key = g.biome(east.biome).key.as_str();
                // Les parois d'une gorge qui tombent sur sa rivière sont voulues.
                let river = key == "core:river" || east_key == "core:river";
                let border = shaped.is_some() || LANDFORMS.contains(&east_key);
                if key != east_key && border && !river {
                    borders += 1;
                    walls += u32::from(step >= 12);
                }
                if let Some(i) = shaped {
                    let further = g.column_at_grid_point(gx + 4, gz);
                    let (columns, high, cliffs, relief) = &mut inside[i];
                    *columns += 1;
                    *high += u32::from(here.height >= 95);
                    *cliffs += u32::from(step >= 8);
                    *relief += (further.height - here.height).unsigned_abs();
                }
            }
        }
        let [mesas, gorges, dunes] = inside;
        for (name, (columns, high, cliffs, _)) in [("mesas", mesas), ("gorges", gorges)] {
            assert!(
                high * 100 >= columns * 15 && cliffs * 100 >= columns * 2,
                "graine {seed}, {name} : {high} hautes et {cliffs} falaises sur {columns}"
            );
        }
        let (columns, _, cliffs, relief) = dunes;
        assert!(
            cliffs * 33 <= columns && relief >= columns * 3,
            "graine {seed}, dunes : {cliffs} falaises, relief {relief} sur {columns}"
        );
        // Une paroi isolée peut venir de la montagne voisine.
        assert!(
            walls * 20 <= borders,
            "graine {seed} : {walls} murs sur {borders} frontières"
        );
    }
}
