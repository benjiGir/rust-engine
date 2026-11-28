//! La génération v5 (`docs/plan-biomes-3.md`), lot L0 : le climat de la v4, des familles de biomes
//! dont la variante est tirée par grandes régions. Aucun biome ordinaire n'est un confetti, aucun
//! n'écrase les autres.

use std::collections::HashMap;

use engine_voxel::{BiomeKind, BlockId, Chunk, GenerationVersion, SEA_LEVEL, TerrainGenerator};
use glam::IVec3;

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

/// La première colonne d'un biome, au-dessus de la mer, en partant de l'origine : au milieu d'une
/// plaque d'au moins 96 blocs de large, ou de 32 pour la saulaie, qui suit les rivières en bandes.
fn find_biome(g: &TerrainGenerator, key: &str) -> (i32, i32) {
    let margin = match key {
        "core:willow_grove" => 16,
        // Les flaques ne se creusent qu'au cœur d'une plaque, loin de ses bords.
        "core:salt_flats" => 96,
        _ => 48,
    };
    let id = g.biomes().id(key).expect("le biome existe");
    // La surface approchée d'abord (bien moins chère), sur de grands carrés.
    for ring in 0..200_i32 {
        for gz in -ring..=ring {
            for gx in -ring..=ring {
                if i32::max(gx.abs(), gz.abs()) != ring {
                    continue;
                }
                // Un point tous les deux marges, au milieu d'une plaque.
                let (x, z) = (gx * margin * 2, gz * margin * 2);
                let m = margin;
                let inside = [(0, 0), (m, 0), (-m, 0), (0, m), (0, -m)]
                    .iter()
                    .all(|&(dx, dz)| {
                        let c = g.column_at_grid_point((x + dx) / 4, (z + dz) / 4);
                        c.biome == id && c.height >= SEA_LEVEL
                    });
                if inside {
                    return (x, z);
                }
            }
        }
    }
    panic!("{key} introuvable");
}

/// Les chunks de `size` × `size` colonnes autour de (x, z), de la mer au ciel.
fn chunks_around(g: &TerrainGenerator, (x, z): (i32, i32), size: i32) -> HashMap<IVec3, Chunk> {
    let center = IVec3::new(x.div_euclid(32), 0, z.div_euclid(32));
    let half = size / 2;
    let mut chunks = HashMap::new();
    for cz in -half..=half {
        for cx in -half..=half {
            for cy in 1..6 {
                let pos = IVec3::new(center.x + cx, cy, center.z + cz);
                if let Some(chunk) = g.generate(pos) {
                    chunks.insert(pos, chunk);
                }
            }
        }
    }
    chunks
}

fn block_at(chunks: &HashMap<IVec3, Chunk>, p: IVec3) -> BlockId {
    let size = IVec3::splat(32);
    let local = p.rem_euclid(size);
    chunks.get(&p.div_euclid(size)).map_or(BlockId::AIR, |c| {
        c.get(local.x as usize, local.y as usize, local.z as usize)
    })
}

/// Chaque forêt ou champ à formations en montre, et le résultat ne dépend pas de l'ordre de
/// génération des chunks.
#[test]
fn v5_formations_stand_in_their_biome_whatever_the_chunk_order() {
    let cases: [(&str, &[&str]); 3] = [
        ("core:needle_forest", &["core:mossy_cobblestone"]),
        (
            "core:fallen_giants",
            &[
                "core:redwood_x_log",
                "core:redwood_z_log",
                "core:spruce_x_log",
            ],
        ),
        ("core:ice_field", &["core:ice"]),
    ];
    for (key, materials) in cases {
        let g = generator(42);
        let spot = find_biome(&g, key);
        let chunks = chunks_around(&g, spot, 5);
        let wanted: Vec<BlockId> = materials
            .iter()
            .map(|m| g.registry().id(m).expect("le bloc existe"))
            .collect();
        // Des blocs de formation nettement au-dessus du sol.
        let mut standing = 0;
        for (&pos, chunk) in &chunks {
            let origin = pos * 32;
            for y in 0..32 {
                for z in 0..32 {
                    for x in 0..32 {
                        if wanted.contains(&chunk.get(x, y, z)) {
                            let (bx, bz) = (origin.x + x as i32, origin.z + z as i32);
                            let above = origin.y + y as i32 - g.column(bx, bz).height;
                            standing += u32::from(above >= 2);
                        }
                    }
                }
            }
        }
        assert!(standing >= 20, "{key} en {spot:?} : {standing} blocs");
        // Un générateur neuf, qui ne demande qu'un chunk, trouve les mêmes blocs.
        let fresh = generator(42);
        let mut positions: Vec<&IVec3> = chunks.keys().collect();
        positions.sort_by_key(|p| (p.x, p.y, p.z));
        for &&pos in positions.iter().rev().step_by(7) {
            fresh.clear_caches();
            let alone = fresh.generate(pos).expect("le chunk n'est pas vide");
            let same = (0..32 * 32 * 32).all(|i| {
                let (x, y, z) = (i % 32, i / 1024, i / 32 % 32);
                alone.get(x, y, z) == chunks[&pos].get(x, y, z)
            });
            assert!(same, "{key} : le chunk {pos} dépend de l'ordre");
        }
    }
}

/// Les roseaux de la saulaie poussent au ras de l'eau, en pieds de deux blocs.
#[test]
fn v5_reeds_grow_at_the_waterside() {
    let g = generator(42);
    let spot = find_biome(&g, "core:willow_grove");
    let chunks = chunks_around(&g, spot, 7);
    let id = |key: &str| g.registry().id(key).expect("le bloc existe");
    let (reed, top) = (id("core:reed"), id("core:reed_top"));
    let at = |p: IVec3| {
        let c = p.map(|v| v.div_euclid(32));
        let l = p - c * 32;
        chunks
            .get(&c)
            .map(|chunk| chunk.get(l.x as usize, l.y as usize, l.z as usize))
    };
    let mut feet = 0;
    for (&pos, chunk) in &chunks {
        for i in 0..32 * 32 * 32 {
            if chunk.get(i % 32, i / 1024, i / 32 % 32) != reed {
                continue;
            }
            let p = pos * 32 + IVec3::new((i % 32) as i32, (i / 1024) as i32, (i / 32 % 32) as i32);
            feet += 1;
            assert!(p.y <= SEA_LEVEL + 4, "roseau loin de l'eau en {p}");
            // La tête, sauf si des feuilles occupent déjà la place.
            assert!(
                at(p + IVec3::Y).is_none_or(|b| b == top || !b.is_air()),
                "pied nu en {p}"
            );
        }
    }
    assert!(feet >= 20, "{feet} roseaux près de {spot:?}");
}

/// Les biomes de la vague 2 montrent leur essence.
#[test]
fn v5_new_species_grow_in_their_biomes() {
    for (key, log) in [
        ("core:golden_larch", "core:larch_log"),
        ("core:pine_barrens", "core:pine_log"),
        ("core:willow_grove", "core:willow_log"),
        ("core:bamboo_forest", "core:bamboo"),
        ("core:palm_grove", "core:palm_log"),
        ("core:baobab_savanna", "core:baobab_log"),
        ("core:calanques", "core:pine_log"),
        ("core:jacaranda_grove", "core:jacaranda_log"),
        ("core:mangrove", "core:mangrove_log"),
        ("core:lichen_taiga", "core:spruce_log"),
    ] {
        let g = generator(42);
        let spot = find_biome(&g, key);
        let chunks = chunks_around(&g, spot, 3);
        let log = g.registry().id(log).expect("le bloc existe");
        let found = chunks
            .values()
            .map(|c| {
                (0..32 * 32 * 32)
                    .filter(|&i| c.get(i % 32, i / 1024, i / 32 % 32) == log)
                    .count()
            })
            .sum::<usize>();
        assert!(found >= 40, "{key} en {spot:?} : {found} bûches");
    }
}

/// Les mares des tourbières, les flaques de sel et les oasis ont toutes un bord : aucune eau au-dessus de la mer ne
/// touche le vide.
/// Des palétuviers ont les pieds dans l'eau, et leurs racines descendent jusqu'au fond.
#[test]
fn v5_mangroves_wade_with_their_roots_down_to_the_ground() {
    let g = generator(42);
    let spot = find_biome(&g, "core:mangrove");
    let chunks = chunks_around(&g, spot, 7);
    let id = |key: &str| g.registry().id(key).expect("le bloc existe");
    let (water, roots, log) = (
        id("core:water"),
        id("core:mangrove_roots"),
        id("core:mangrove_log"),
    );
    let mut wading = 0;
    for (&chunk_pos, chunk) in &chunks {
        if chunk_pos.y != SEA_LEVEL.div_euclid(32) {
            continue;
        }
        for i in 0..32 * 32 {
            let local = IVec3::new(i % 32, SEA_LEVEL.rem_euclid(32), i / 32);
            let at = chunk_pos * 32 + local;
            if chunk.get(local.x as usize, local.y as usize, local.z as usize) != roots
                || ![IVec3::X, IVec3::NEG_X, IVec3::Z, IVec3::NEG_Z]
                    .iter()
                    .any(|&side| block_at(&chunks, at + side) == water)
            {
                continue;
            }
            let mut below = at - IVec3::Y;
            while [roots, log].contains(&block_at(&chunks, below)) {
                below -= IVec3::Y;
            }
            // Les arceaux enjambent l'eau ; leurs piliers, eux, touchent le fond.
            let ground = block_at(&chunks, below);
            wading += u32::from(!ground.is_air() && ground != water);
        }
    }
    assert!(wading >= 20, "{wading} racines dans l'eau près de {spot:?}");
}

#[test]
fn v5_bog_pools_hold_their_water() {
    water_holds("core:peat_bog", 50);
}

#[test]
fn v5_salt_puddles_hold_their_water() {
    water_holds("core:salt_flats", 50);
}

#[test]
fn v5_oases_hold_their_water_among_the_palms() {
    water_holds("core:palm_grove", 200);
}

fn water_holds(key: &str, least: u32) {
    let g = generator(42);
    let water = g.registry().id("core:water").expect("l'eau existe");
    let biome = g.biomes().id(key).expect("le biome existe");
    let spot = find_biome(&g, key);
    let chunks = chunks_around(&g, spot, 7);
    let (mut pools, mut leaks) = (0, Vec::new());
    for (&pos, chunk) in &chunks {
        let origin = pos * 32;
        for y in 0..32 {
            for z in 0..32 {
                for x in 0..32 {
                    let p = origin + IVec3::new(x as i32, y as i32, z as i32);
                    if p.y <= SEA_LEVEL
                        || chunk.get(x, y, z) != water
                        || g.column(p.x, p.z).biome != biome
                    {
                        continue;
                    }
                    pools += 1;
                    for step in [IVec3::X, -IVec3::X, IVec3::Z, -IVec3::Z, -IVec3::Y] {
                        let next = p + step;
                        // Le bord de la zone générée ne compte pas.
                        if chunks.contains_key(&next.div_euclid(IVec3::splat(32)))
                            && block_at(&chunks, next).is_air()
                        {
                            leaks.push(next);
                        }
                    }
                }
            }
        }
    }
    assert!(pools >= least, "{key} en {spot:?} : {pools} blocs d'eau");
    assert!(
        leaks.is_empty(),
        "{key}, fuites en {:?}",
        &leaks[..leaks.len().min(8)]
    );
}

/// Les falaises d'albâtre et les calanques tombent droit dans la mer : sur chaque graine, le long de
/// leur rivage, des points d'eau ont à moins de 12 blocs un sol qui les domine de 12 blocs ou plus.
#[test]
fn v5_sea_cliffs_drop_into_the_water() {
    for seed in [7, 42, 99] {
        let g = generator(seed);
        let keys = ["core:chalk_cliffs", "core:calanques"];
        let biomes = keys.map(|key| g.biomes().id(key).expect("le biome existe"));
        let mut cliffs = [0_u32; 2];
        for gz in (-1536..1536).step_by(6) {
            for gx in (-1536..1536).step_by(6) {
                let here = g.column_at_grid_point(gx, gz);
                let Some(i) = biomes.iter().position(|&b| b == here.biome) else {
                    continue;
                };
                if here.height >= SEA_LEVEL {
                    continue;
                }
                let high = [(3, 0), (-3, 0), (0, 3), (0, -3)].iter().any(|&(dx, dz)| {
                    g.column_at_grid_point(gx + dx, gz + dz).height >= SEA_LEVEL + 12
                });
                cliffs[i] += u32::from(high);
            }
        }
        for (key, found) in keys.iter().zip(cliffs) {
            assert!(
                found >= 30,
                "graine {seed}, {key} : {found} points au pied d'une falaise"
            );
        }
    }
}
