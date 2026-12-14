//! Terres et matières. Les scans originaux donnent le grain, les dessins et les masques
//! du jeu fixent la forme des matériaux construits, des plantes et des objets.
use crate::texture_pack32::{read, save};
use anyhow::{Context, Result};
use std::{
    collections::BTreeMap,
    fs,
    path::{Path, PathBuf},
};

mod appliances;
mod birch;
mod geology;
mod hardware;
mod material;
mod metal;
mod plants;
mod soils;
mod tree_paint;
mod trees;
use material::Atlas;

pub(super) const SIDE: usize = 128;
const ID: &str = "earth-copper-128";
type Pixel = [u8; 4];

/// Les variantes du ciseau, sur les matières déjà écrites de ce pack.
pub fn generate_chisel(root: &Path) -> Result<Vec<PathBuf>> {
    let pack = root.join("texture_packs").join(ID);
    let mut written = Vec::new();
    for (name, pixels) in crate::chisel_art::pack_textures(root, &pack, SIDE)? {
        let path = pack.join(format!("assets/ciseau/textures/{name}.png"));
        save(&path, SIDE as u32, &pixels)?;
        written.push(path);
    }
    Ok(written)
}

pub fn generate(root: &Path) -> Result<Vec<PathBuf>> {
    let assets = root.join("texture_packs").join(ID);
    let source = root.join("texture_packs/earth-copper-64/assets");
    let art = Path::new(env!("CARGO_MANIFEST_DIR")).join("art");
    let atlas = Atlas::load(&art.join("terres-materials.png"))?;
    let birch = birch::Birch::load(&art.join("bouleau-128.png"))?;
    let trees = trees::Trees::load(&art)?;
    let minerals = metal::Materials::load(&art)?;
    let inputs = inputs(root, Some(&source))?;

    let core = |name: &str| -> Result<Vec<Pixel>> {
        let key = PathBuf::from(format!("core/textures/{name}.png"));
        let (side, pixels) = read(
            inputs
                .get(&key)
                .with_context(|| format!("matière requise : {name}"))?,
        )?;
        Ok(material::draw(
            &atlas, "core", "textures", name, &pixels, side,
        ))
    };
    let stone = core("stone")?;
    let dirt = core("dirt")?;
    let grass = core("grass_top")?;
    let podzol = core("podzol_top")?;
    let mut written = Vec::with_capacity(inputs.len() + 1);
    for (relative, input) in inputs {
        // Les variantes du ciseau sont dessinées à part, après les matières.
        if relative.starts_with(Path::new(crate::chisel_art::NAMESPACE).join("textures")) {
            continue;
        }
        let namespace = relative.components().next().unwrap();
        let namespace = namespace.as_os_str().to_str().unwrap();
        let kind = relative
            .parent()
            .unwrap()
            .file_name()
            .unwrap()
            .to_str()
            .unwrap();
        let name = relative.file_stem().unwrap().to_str().unwrap();
        if let Some(pixels) = crate::reliefs::draw(namespace, kind, name, SIDE)
            .or_else(|| crate::creature_skins::characters::draw(namespace, kind, name, SIDE))
        {
            let path = assets
                .join("assets")
                .join(namespace)
                .join(kind)
                .join(format!("{name}.png"));
            save(&path, SIDE as u32, &pixels)?;
            written.push(path);
            continue;
        }
        let (native, base) = read(&input)?;
        let painted = if namespace == "core" && kind == "textures" {
            minerals.block(name).or_else(|| plants::draw(name))
        } else {
            None
        };
        let authored = painted.is_some();
        let mut pixels = if let Some(pixels) = painted {
            pixels
        } else if namespace == "core" && kind == "textures" {
            match name {
                "stone" => stone.clone(),
                "dirt" => dirt.clone(),
                "grass_top" => grass.clone(),
                "podzol_top" => podzol.clone(),
                "grass_side" | "podzol_side" => {
                    let mut soil = dirt.clone();
                    crate::textures::ground_side(
                        &mut soil,
                        if name == "grass_side" {
                            &grass
                        } else {
                            &podzol
                        },
                        SIDE,
                        name == "podzol_side",
                    );
                    soil
                }
                "grass_side_tint" => {
                    let mut mask = vec![[0; 4]; SIDE * SIDE];
                    crate::textures::grass_side_tint(&mut mask, SIDE);
                    mask
                }
                _ => {
                    if let Some(pixels) = geology::draw(name, &atlas) {
                        pixels
                    } else if let Some(pixels) = birch.draw(name) {
                        pixels
                    } else if let Some(pixels) = trees.draw(name, &base, native) {
                        pixels
                    } else if let Some(ore) =
                        crate::ore_veins::ORES.iter().find(|ore| ore.name == name)
                    {
                        let mut pixels = stone.clone();
                        minerals.paint_ore(ore.name, &mut pixels);
                        pixels
                    } else {
                        material::draw(&atlas, namespace, kind, name, &base, native)
                    }
                }
            }
        } else {
            material::draw(&atlas, namespace, kind, name, &base, native)
        };
        if !authored {
            crate::pack_style::Style::Raw.apply(namespace, kind, name, &mut pixels, SIDE);
        }
        let path = assets.join("assets").join(relative);
        save(&path, SIDE as u32, &pixels)?;
        written.push(path);
    }
    written.extend(generate_chisel(root)?);
    let manifest = assets.join("pack.ron");
    fs::write(
        &manifest,
        "(id: \"earth-copper-128\", name: \"Terres et matières\", resolution: 128, description: \"Pierre poreuse, fibres visibles, acier brossé et cuivre nu. Des matières naturelles aux nuances plus neutres.\")\n",
    )?;
    written.push(manifest);
    Ok(written)
}

/// Le catalogue du jeu et des mods, avec les dessins du 64 comme base lorsqu'ils existent.
fn inputs(root: &Path, source: Option<&Path>) -> Result<BTreeMap<PathBuf, PathBuf>> {
    let mut inputs = BTreeMap::new();
    let mut add = |namespace: &std::ffi::OsStr, folder: &Path| -> Result<()> {
        for kind in ["textures", "items"] {
            let dir = folder.join(kind);
            if !dir.is_dir() {
                continue;
            }
            for entry in fs::read_dir(dir)? {
                let entry = entry?;
                if entry.path().extension().is_some_and(|ext| ext == "png") {
                    inputs.insert(
                        Path::new(namespace).join(kind).join(entry.file_name()),
                        entry.path(),
                    );
                }
            }
        }
        Ok(())
    };
    add("core".as_ref(), &root.join("assets/core"))?;
    for folder in fs::read_dir(root.join("mods"))? {
        let folder = folder?;
        add(&folder.file_name(), &folder.path())?;
    }
    if let Some(source) = source {
        for folder in fs::read_dir(source).context("générer le pack 64 avant le pack 128")? {
            let folder = folder?;
            add(&folder.file_name(), &folder.path())?;
        }
    }
    Ok(inputs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shipped_packs_keep_full_faces_and_cover_every_namespace() -> Result<()> {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        for (relative, original) in inputs(&root, None)? {
            let (size, pixels) = read(&original)?;
            assert_eq!(size, 16, "{}", original.display());
            assert!(pixels.iter().any(|p| p[3] != 0), "{}", original.display());
            let full = relative.parent().is_some_and(|p| p.ends_with("textures"))
                && pixels.iter().all(|p| p[3] == 255);
            for side in [32, 64, 128] {
                let file = root
                    .join(format!("texture_packs/earth-copper-{side}/assets"))
                    .join(&relative);
                let (size, packed) = read(&file).with_context(|| file.display().to_string())?;
                assert_eq!(size, side, "{}", file.display());
                assert!(packed.iter().any(|p| p[3] != 0), "{}", file.display());
                if full {
                    assert!(
                        packed.iter().all(|p| p[3] != 0),
                        "trou dans {}",
                        file.display()
                    );
                }
            }
        }
        Ok(())
    }

    #[test]
    fn hd_ores_draw_new_deposits_with_the_same_host_rock() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../texture_packs");
        let original = root.join("earth-copper-64/assets/core/textures");
        let detailed = root.join(ID).join("assets/core/textures");
        let (_, original_rock) = read(&original.join("stone.png")).unwrap();
        let (_, detailed_rock) = read(&detailed.join("stone.png")).unwrap();
        for ore in &crate::ore_veins::ORES {
            let file = format!("{}.png", ore.name);
            let (_, reference) = read(&original.join(&file)).unwrap();
            let (side, pixels) = read(&detailed.join(&file)).unwrap();
            assert_eq!(side, SIDE);
            let (mut overlap, mut union, mut visibly_changed) = (0, 0, 0);
            for (i, pixel) in pixels.iter().enumerate() {
                let (x, y) = (i % SIDE, i / SIDE);
                let old = x / 2 + y / 2 * 64;
                let old_deposit = reference[old] != original_rock[old];
                let new_deposit = *pixel != detailed_rock[i];
                if x < 4 || y < 4 || x >= SIDE - 4 || y >= SIDE - 4 {
                    assert!(!new_deposit, "raccord de {}", ore.name);
                }
                overlap += usize::from(old_deposit && new_deposit);
                union += usize::from(old_deposit || new_deposit);
                visibly_changed += usize::from(
                    (0..3).any(|channel| pixel[channel].abs_diff(detailed_rock[i][channel]) >= 40),
                );
            }
            assert!(
                visibly_changed >= side * side / 30,
                "{} : le minerai doit rester lisible dans la roche",
                ore.name
            );
            assert!(
                overlap * 100 < union * 72,
                "{} : les filons du 128 doivent avoir une nouvelle disposition",
                ore.name
            );
        }
    }
}
