//! Planches de matières originales et fragments de minerais détourés, ramenés au 128.
use std::path::Path;

use anyhow::Result;

use super::{
    Pixel, SIDE,
    material::{Scan, rgba},
};

pub(super) struct Materials {
    blocks: [Vec<Pixel>; 9],
    ores: [Vec<Pixel>; 16],
}

const BLOCKS: [&str; 9] = [
    "iron_block",
    "copper_block",
    "gold_block",
    "coal_block",
    "sapphire_block",
    "crystal_block",
    "calcite",
    "salt",
    "glowstone",
];
const ORES: [&str; 16] = [
    "coal_ore",
    "iron_ore",
    "copper_ore",
    "gold_ore",
    "tin_ore",
    "lead_ore",
    "silver_ore",
    "nickel_ore",
    "cinnabar_ore",
    "malachite_ore",
    "jade_ore",
    "quartz_ore",
    "sapphire_ore",
    "ruby_ore",
    "emerald_ore",
    "diamond_ore",
];

impl Materials {
    pub(super) fn load(art: &Path) -> Result<Self> {
        let blocks = Scan::read(&art.join("metaux-mineraux-128.png"), 3)?;
        let ores = Scan::read(&art.join("minerais-detoures-128.png"), 4)?;
        Ok(Self {
            blocks: std::array::from_fn(|i| blocks.tile(i)),
            ores: std::array::from_fn(|i| ores.sprite(i)),
        })
    }

    pub(super) fn block(&self, name: &str) -> Option<Vec<Pixel>> {
        BLOCKS
            .iter()
            .position(|key| *key == name)
            .map(|i| self.blocks[i].clone())
    }

    pub(super) fn paint_ore(&self, name: &str, stone: &mut [Pixel]) {
        let index = ORES
            .iter()
            .position(|key| *key == name)
            .expect("minerai du catalogue");
        let deposit = &self.ores[index];
        // La pierre reste identique sur les bords pour raccorder tous les gisements.
        for y in 4..SIDE - 4 {
            for x in 4..SIDE - 4 {
                let i = x + y * SIDE;
                let alpha = f32::from(deposit[i][3]) / 255.0;
                stone[i] = rgba(
                    std::array::from_fn(|c| {
                        f32::from(stone[i][c]) * (1.0 - alpha) + f32::from(deposit[i][c]) * alpha
                    }),
                    255,
                );
            }
        }
    }
}
