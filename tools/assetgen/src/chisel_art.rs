//! Le mod `ciseau` (voir `docs/plan-ciseau.md`) : ses textures dans les quatre résolutions, son
//! `blocks.ron` et son `chisel.ron`, tirés des mêmes tables. **Pour ajouter une matière ou un motif,
//! ajouter une ligne ici**, puis lancer `cargo run -p assetgen -- --chisel-only`.

use std::fmt::Write as _;
use std::fs;
use std::path::{Path, PathBuf};

use anyhow::{Context as _, Result, ensure};

use crate::texture_pack32::{read, save};
use patterns::{Pattern, Pixel};

mod patterns;

pub const NAMESPACE: &str = "ciseau";

/// La sorte d'une matière : ses motifs, ses sons et ce qu'il faut pour la casser.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Kind {
    Stone,
    Wood,
    Metal,
    Glass,
}

struct Material {
    /// Le nom des textures et des blocs : `<key>_<motif>`.
    key: &'static str,
    /// Le bloc du jeu dont elle est tirée (`core:<source>`, texture du même nom).
    source: &'static str,
    /// Le nom de la famille.
    family: &'static str,
    /// « de pierre », « d'ardoise bleue »...
    of: &'static str,
    kind: Kind,
    hardness: f32,
    /// Les blocs du jeu qui rejoignent la famille.
    others: &'static [&'static str],
}

const fn stone(
    key: &'static str,
    family: &'static str,
    of: &'static str,
    hardness: f32,
    others: &'static [&'static str],
) -> Material {
    Material {
        key,
        source: key,
        family,
        of,
        kind: Kind::Stone,
        hardness,
        others,
    }
}

const fn wood(
    key: &'static str,
    source: &'static str,
    family: &'static str,
    of: &'static str,
) -> Material {
    Material {
        key,
        source,
        family,
        of,
        kind: Kind::Wood,
        hardness: 2.0,
        others: &[],
    }
}

const fn metal(
    key: &'static str,
    source: &'static str,
    family: &'static str,
    of: &'static str,
) -> Material {
    Material {
        key,
        source,
        family,
        of,
        kind: Kind::Metal,
        hardness: 4.0,
        others: &[],
    }
}

const MATERIALS: &[Material] = &[
    stone("stone", "Pierre", "de pierre", 1.5, &[]),
    stone(
        "deepstone",
        "Pierre profonde",
        "de pierre profonde",
        3.0,
        &[],
    ),
    stone("sandstone", "Grès", "de grès", 1.5, &[]),
    stone("chalk", "Craie", "de craie", 1.0, &["chalk_bricks"]),
    stone(
        "limestone",
        "Calcaire blond",
        "de calcaire blond",
        1.5,
        &["limestone_bricks"],
    ),
    stone("basalt", "Basalte", "de basalte", 2.0, &["basalt_bricks"]),
    stone("granite", "Granit", "de granit", 2.0, &["granite_bricks"]),
    stone(
        "pink_sandstone",
        "Grès rose",
        "de grès rose",
        1.2,
        &["pink_sandstone_bricks"],
    ),
    stone(
        "blue_slate",
        "Ardoise bleue",
        "d'ardoise bleue",
        1.8,
        &["blue_slate_tiles"],
    ),
    wood("oak", "oak_planks", "Chêne", "de chêne"),
    wood("birch", "birch_planks", "Bouleau", "de bouleau"),
    wood("spruce", "spruce_planks", "Sapin", "de sapin"),
    wood("acacia", "acacia_planks", "Acacia", "d'acacia"),
    wood(
        "jungle",
        "jungle_planks",
        "Bois tropical",
        "de bois tropical",
    ),
    wood("redwood", "redwood_planks", "Séquoia", "de séquoia"),
    wood("cherry", "cherry_planks", "Cerisier", "de cerisier"),
    wood("larch", "larch_planks", "Mélèze", "de mélèze"),
    wood("pine", "pine_planks", "Pin", "de pin"),
    wood("willow", "willow_planks", "Saule", "de saule"),
    wood("palm", "palm_planks", "Palmier", "de palmier"),
    wood("baobab", "baobab_planks", "Baobab", "de baobab"),
    wood("jacaranda", "jacaranda_planks", "Jacaranda", "de jacaranda"),
    wood("mangrove", "mangrove_planks", "Palétuvier", "de palétuvier"),
    metal("iron", "iron_block", "Fer", "de fer"),
    metal("copper", "copper_block", "Cuivre", "de cuivre"),
    metal("gold", "gold_block", "Or", "d'or"),
    Material {
        key: "glass",
        source: "glass",
        family: "Verre",
        of: "",
        kind: Kind::Glass,
        hardness: 0.3,
        others: &[],
    },
];

/// Les motifs d'une sorte de matière : (suffixe, nom, motif). Le nom est suivi de la matière,
/// sauf pour le verre.
fn styles(kind: Kind) -> &'static [(&'static str, &'static str, Pattern)] {
    match kind {
        Kind::Stone => &[
            ("smooth", "Parement lisse", Pattern::Smooth),
            ("flagstones", "Dallage", Pattern::Flagstones),
            ("briquettes", "Briquettes", Pattern::Briquettes),
            ("paving", "Pavés", Pattern::Paving),
            ("fluted", "Cannelures", Pattern::Fluted),
            ("medallion", "Médaillon", Pattern::Medallion),
        ],
        Kind::Wood => &[
            ("strips", "Lames", Pattern::Strips),
            ("basket", "Damier", Pattern::Basket),
            ("herringbone", "Chevrons", Pattern::Herringbone),
            ("coffer", "Caisson", Pattern::WoodCoffer),
        ],
        Kind::Metal => &[
            ("riveted", "Plaques rivetées", Pattern::Riveted),
            ("grooves", "Rainures", Pattern::Grooves),
            ("coffer", "Caisson", Pattern::MetalCoffer),
            ("tread", "Tôle larmée", Pattern::Tread),
        ],
        Kind::Glass => &[
            ("lattice", "Verre à croisillons", Pattern::Lattice),
            ("panes", "Verre à petits carreaux", Pattern::SmallPanes),
            ("framed", "Verre encadré", Pattern::Framed),
        ],
    }
}

/// Toutes les variantes : (nom de texture, matière, nom affiché, motif).
fn variants() -> impl Iterator<Item = (String, &'static Material, String, Pattern)> {
    MATERIALS.iter().flat_map(|material| {
        styles(material.kind)
            .iter()
            .map(move |&(suffix, name, pattern)| {
                let display = if material.of.is_empty() {
                    name.to_string()
                } else {
                    format!("{name} {}", material.of)
                };
                (
                    format!("{}_{suffix}", material.key),
                    material,
                    display,
                    pattern,
                )
            })
    })
}

fn seed(name: &str) -> u64 {
    name.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

fn linear(c: u8) -> f64 {
    let c = f64::from(c) / 255.0;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn encoded(l: f64) -> u8 {
    let l = l.clamp(0.0, 1.0);
    let c = if l <= 0.003_130_8 {
        l * 12.92
    } else {
        1.055 * l.powf(1.0 / 2.4) - 0.055
    };
    (c * 255.0).round() as u8
}

/// La couleur moyenne, en linéaire (celle du bloc au loin).
fn mean(pixels: &[Pixel]) -> [f64; 3] {
    std::array::from_fn(|c| pixels.iter().map(|p| linear(p[c])).sum::<f64>() / pixels.len() as f64)
}

/// Le champ `sounds` d'un bloc, avec les sons du jeu.
fn sounds(step: &str, broken: &str, place: &str) -> String {
    format!("(step: \"core:{step}\", break: \"core:{broken}\", place: \"core:{place}\")")
}

/// Les textures 16 × 16 du mod, son `blocks.ron`, son `chisel.ron` et l'icône du ciseau. Les
/// textures du jeu doivent déjà être là (elles sont la matière).
pub fn generate(root: &Path) -> Result<Vec<PathBuf>> {
    let core = root.join("assets/core/textures");
    let folder = root.join("mods").join(NAMESPACE);
    let mut written = Vec::new();
    let mut blocks = String::from(
        "// Les variantes du ciseau. Fichier écrit par `tools/assetgen/src/chisel_art.rs` : modifier\n// les tables là-bas, puis `cargo run -p assetgen -- --chisel-only`.\n[\n",
    );
    for (name, material, display, pattern) in variants() {
        let path = core.join(format!("{}.png", material.source));
        let (side, base) = read(&path)?;
        ensure!(side == 16, "matière 16 × 16 attendue : {}", path.display());
        let pixels = patterns::draw(pattern, &base, side, seed(&name));
        let target = folder.join("textures").join(format!("{name}.png"));
        save(&target, 16, &pixels)?;
        written.push(target);

        let [r, g, b] = mean(&pixels);
        let (sounds, tool) = match material.kind {
            Kind::Stone => (
                sounds("step_hard", "break_hard", "place_hard"),
                ", tool: Pickaxe, tier: 1",
            ),
            Kind::Wood => (
                sounds("step_wood", "break_wood", "place_wood"),
                ", tool: Axe",
            ),
            Kind::Metal => (
                sounds("step_metal", "break_metal", "place_metal"),
                ", tool: Pickaxe",
            ),
            Kind::Glass => (sounds("step_hard", "break_glass", "place_hard"), ""),
        };
        let see_through = if material.kind == Kind::Glass {
            " transparent: true, alpha: 0.55,"
        } else {
            ""
        };
        writeln!(
            blocks,
            "    (id: \"{NAMESPACE}:{name}\", name: \"{display}\", color: ({r:.4}, {g:.4}, {b:.4}),{see_through}\n        texture: \"{name}\", sounds: {sounds}, hardness: {:.1}{tool}),",
            material.hardness
        )?;
    }
    blocks.push_str("]\n");

    let mut families = String::from(
        "// Les familles du ciseau : l'ordre est celui du défilement. Fichier écrit par\n// `tools/assetgen/src/chisel_art.rs`.\n(groups: [\n",
    );
    for material in MATERIALS {
        let mut members = vec![format!("\"core:{}\"", material.source)];
        members.extend(
            material
                .others
                .iter()
                .map(|other| format!("\"core:{other}\"")),
        );
        members.extend(
            styles(material.kind)
                .iter()
                .map(|(suffix, ..)| format!("\"{}_{suffix}\"", material.key)),
        );
        writeln!(
            families,
            "    (id: \"{}\", name: \"{}\", blocks: [{}]),",
            material.key,
            material.family,
            members.join(", ")
        )?;
    }
    families.push_str("])\n");

    for (file, content) in [("blocks.ron", blocks), ("chisel.ron", families)] {
        let path = folder.join(file);
        fs::write(&path, content).with_context(|| format!("écriture de {}", path.display()))?;
        written.push(path);
    }
    let icon = folder.join("items/chisel.png");
    save(&icon, 16, &chisel_icon())?;
    written.push(icon);
    Ok(written)
}

/// Les textures d'un pack : le même motif sur la matière du pack (`pack/assets/core/textures`,
/// déjà écrite), à la couleur moyenne de la texture 16 × 16 du mod (`root/mods/ciseau`). L'appelant
/// quantifie et écrit : (nom de texture, pixels).
pub(crate) fn pack_textures(
    root: &Path,
    pack: &Path,
    side: usize,
) -> Result<Vec<(String, Vec<Pixel>)>> {
    let core = pack.join("assets/core/textures");
    let classic = root.join("mods").join(NAMESPACE).join("textures");
    if !classic.is_dir() {
        return Ok(Vec::new());
    }
    variants()
        .map(|(name, material, _, pattern)| {
            let path = core.join(format!("{}.png", material.source));
            let (size, base) =
                read(&path).with_context(|| format!("matière du pack : {}", path.display()))?;
            ensure!(
                size == side,
                "matière {side} × {side} attendue : {}",
                path.display()
            );
            let mut pixels = patterns::draw(pattern, &base, side, seed(&name));
            let (_, reference) = read(&classic.join(format!("{name}.png")))?;
            let (wanted, got) = (mean(&reference), mean(&pixels));
            for pixel in &mut pixels {
                for c in 0..3 {
                    pixel[c] = encoded(linear(pixel[c]) * wanted[c] / got[c].max(1e-6));
                }
            }
            Ok((name, pixels))
        })
        .collect()
}

/// L'icône du ciseau : une lame d'acier en biais, une virole de cuivre et un manche de bois.
fn chisel_icon() -> Vec<Pixel> {
    const ART: [&str; 16] = [
        "................",
        "...........oo...",
        "..........oSSo..",
        ".........oSssSo.",
        "........oSssso..",
        ".......odsssko..",
        "........odsko...",
        ".......oCcko....",
        "......oCcko.....",
        ".....oWwko......",
        "....oWwko.......",
        "...oWwko........",
        "..oWwko.........",
        ".oWwko..........",
        ".okko...........",
        "..oo............",
    ];
    ART.iter()
        .flat_map(|row| row.chars())
        .map(|c| match c {
            'o' => [33, 33, 41, 255],
            'S' => [214, 226, 230, 255],
            's' => [156, 173, 181, 255],
            'd' => [115, 132, 148, 255],
            'k' => [66, 58, 58, 255],
            'C' => [222, 148, 90, 255],
            'c' => [173, 99, 58, 255],
            'W' => [173, 123, 74, 255],
            'w' => [123, 82, 49, 255],
            _ => [0; 4],
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn variant_names_are_unique_and_the_mod_files_are_up_to_date() {
        let mut names: Vec<_> = variants().map(|(name, ..)| name).collect();
        let count = names.len();
        names.sort();
        names.dedup();
        assert_eq!(names.len(), count);

        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let temporary =
            std::env::temp_dir().join(format!("assetgen-chisel-{}", std::process::id()));
        for (_, material, ..) in variants() {
            let relative = format!("assets/core/textures/{}.png", material.source);
            let target = temporary.join(&relative);
            fs::create_dir_all(target.parent().unwrap()).unwrap();
            fs::copy(root.join(&relative), target).unwrap();
        }
        for path in generate(&temporary).unwrap() {
            let relative = path.strip_prefix(&temporary).unwrap();
            assert_eq!(
                fs::read(&path).unwrap(),
                fs::read(root.join(relative)).unwrap(),
                "non régénéré : {}",
                relative.display()
            );
        }
        fs::remove_dir_all(temporary).unwrap();
    }
}
