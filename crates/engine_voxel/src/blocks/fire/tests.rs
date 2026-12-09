//! Le feu dans un petit monde en plein ciel.

use glam::{IVec3, Vec3};

use super::*;
use crate::streaming::{StreamingConfig, tests::pump_until_idle};
use crate::worldgen::generator::TerrainGenerator;

const ORIGIN: IVec3 = IVec3::new(4, 130, 4);

fn world() -> ChunkStreamer {
    let config = StreamingConfig {
        view_radius: 2,
        ..StreamingConfig::default()
    };
    let mut s = ChunkStreamer::new(TerrainGenerator::new(7), config);
    pump_until_idle(&mut s, Vec3::new(5.0, 120.0, 5.0));
    s
}

fn id(s: &ChunkStreamer, key: &str) -> BlockId {
    s.world().registry().id(key).unwrap()
}

/// Une poutre de `length` blocs de `key`, posée sur de la pierre.
fn beam(s: &mut ChunkStreamer, key: &str, length: i32) {
    let (block, stone) = (id(s, key), id(s, "core:stone"));
    for x in 0..length {
        s.set_block(ORIGIN + IVec3::new(x, -1, 0), stone);
        s.set_block(ORIGIN + IVec3::new(x, 0, 0), block);
    }
}

fn count(s: &ChunkStreamer, key: &str, length: i32) -> usize {
    let block = id(s, key);
    (0..length)
        .filter(|&x| s.world().block(ORIGIN + IVec3::new(x, 0, 0)) == block)
        .count()
}

fn run(fire: &mut FireSim, s: &mut ChunkStreamer, seconds: f32, player: IVec3) {
    for _ in 0..(seconds * 20.0) as u32 {
        fire.step(s, 0.05, &[player], |_, _| false);
    }
}

#[test]
fn wood_and_foliage_burn_but_stone_and_chests_do_not() {
    let registry = crate::BlockRegistry::builtin();
    let burns = |key: &str| registry.def(registry.id(key).unwrap()).flammable;
    for key in [
        "core:oak_log",
        "core:oak_planks",
        "core:oak_leaves",
        "core:tall_grass",
    ] {
        assert!(burns(key), "{key}");
    }
    for key in ["core:stone", "core:dirt", "core:chest", "core:water", FIRE] {
        assert!(!burns(key), "{key}");
    }
}

#[test]
fn fire_runs_along_wooden_planks_and_eats_them() {
    let mut s = world();
    beam(&mut s, "core:oak_planks", 12);
    let mut fire = FireSim::new(s.world().registry(), 3);
    assert!(fire.ignite(&mut s, ORIGIN + IVec3::Y, &mut Vec::new()));
    run(&mut fire, &mut s, 120.0, ORIGIN);
    assert!(count(&s, "core:oak_planks", 12) < 6, "la poutre a brûlé");
    run(&mut fire, &mut s, 200.0, ORIGIN);
    assert!(fire.is_empty(), "puis le feu meurt faute de combustible");
}

#[test]
fn fire_goes_out_when_no_player_is_around() {
    let mut s = world();
    beam(&mut s, "core:oak_planks", 12);
    let mut fire = FireSim::new(s.world().registry(), 3);
    fire.ignite(&mut s, ORIGIN + IVec3::Y, &mut Vec::new());
    run(&mut fire, &mut s, 3.0, ORIGIN + IVec3::new(200, 0, 0));
    assert!(fire.is_empty());
    assert_eq!(count(&s, "core:oak_planks", 12), 12);
    assert!(s.world().block(ORIGIN + IVec3::Y).is_air());
}

#[test]
fn water_and_rain_put_fire_out() {
    let mut s = world();
    beam(&mut s, "core:oak_planks", 4);
    let mut fire = FireSim::new(s.world().registry(), 3);
    let at = ORIGIN + IVec3::Y;
    fire.ignite(&mut s, at, &mut Vec::new());
    let water = id(&s, "core:water");
    s.set_block(at + IVec3::Z, water);
    run(&mut fire, &mut s, 3.0, ORIGIN);
    assert!(fire.is_empty());
    s.set_block(at + IVec3::Z, BlockId::AIR);
    fire.ignite(&mut s, at, &mut Vec::new());
    for _ in 0..200 {
        fire.step(&mut s, 0.05, &[ORIGIN], |_, _| true);
    }
    assert!(fire.is_empty());
}

#[test]
fn lava_sets_nearby_planks_alight() {
    let mut s = world();
    beam(&mut s, "core:oak_planks", 6);
    let (lava, stone) = (id(&s, "core:lava"), id(&s, "core:stone"));
    for x in 0..6 {
        s.set_block(ORIGIN + IVec3::new(x, -1, 1), stone);
        s.set_block(ORIGIN + IVec3::new(x, 0, 1), lava);
    }
    let mut fire = FireSim::new(s.world().registry(), 3);
    let mut lit = false;
    for _ in 0..600 {
        fire.step(&mut s, 0.05, &[ORIGIN], |_, _| false);
        lit |= !fire.is_empty();
    }
    assert!(lit);
}

#[test]
fn without_spreading_a_fire_stays_put() {
    let mut s = world();
    beam(&mut s, "core:oak_planks", 12);
    let mut fire = FireSim::new(s.world().registry(), 3);
    fire.spread = false;
    fire.ignite(&mut s, ORIGIN + IVec3::Y, &mut Vec::new());
    for _ in 0..2000 {
        fire.step(&mut s, 0.05, &[ORIGIN], |_, _| false);
        assert!(fire.len() <= 1);
    }
    assert!(count(&s, "core:oak_planks", 12) >= 11);
}
