//! Les quatre mods de contenu suivent le même générateur déterministe que le jeu.
use super::{COPPER, INK, IRON, Image, items, machines, scale, workstations::rect};
use std::path::{Path, PathBuf};

pub(super) fn generate(root: &Path) -> Vec<(PathBuf, Image)> {
    let mut out = Vec::new();
    for (kind, color) in [("gate", COPPER), ("return_gate", [0.33, 0.50, 0.67])] {
        let mut image = Image::filled(scale(color, 0.65));
        for y in 0..16 {
            for x in 0..16 {
                let wave = ((x + y * 2) % 7) as f32 / 7.0;
                image.set(x, y, scale(color, 0.72 + wave * 0.3));
            }
        }
        for (x, y) in [(2, 2), (12, 2), (2, 12), (12, 12)] {
            rect(&mut image, [x, y, x + 2, y + 1], IRON);
            image.set(x, y + 1, IRON);
        }
        out.push((
            root.join(format!("mods/fonderie/textures/{kind}.png")),
            image,
        ));
    }
    for kind in ["crypt_brick", "spike_trap", "spawner", "boss_spawner"] {
        let mut image = super::cobblestone();
        if kind == "crypt_brick" {
            for pixel in &mut image.pixels {
                pixel[0] = (pixel[0] as f32 * 0.72) as u8;
                pixel[1] = (pixel[1] as f32 * 0.78) as u8;
                pixel[2] = (pixel[2] as f32 * 0.85) as u8;
            }
        } else {
            image = machines::draw("machine_frame", false);
            if kind == "spike_trap" {
                for x in [3, 10] {
                    for y in [3, 10] {
                        rect(&mut image, [x, y, x + 3, y + 3], IRON);
                        image.set(x + 1, y + 1, scale(IRON, 1.25));
                    }
                }
                rect(&mut image, [1, 14, 15, 16], scale(IRON, 0.6));
            } else {
                let crystal = if kind == "boss_spawner" {
                    [0.68, 0.36, 0.30]
                } else {
                    [0.35, 0.64, 0.53]
                };
                rect(&mut image, [5, 5, 11, 11], crystal);
                rect(&mut image, [6, 6, 8, 9], scale(crystal, 1.3));
                for k in [1, 7, 14] {
                    rect(&mut image, [k, 0, k + 1, 16], scale(COPPER, 0.75));
                }
            }
        }
        out.push((
            root.join(format!("mods/donjons/textures/{kind}.png")),
            image,
        ));
    }
    for kind in ["sorter", "harvester", "drill"] {
        for face in ["top", "side"] {
            let mut image = machines::draw("machine_frame", false);
            if kind == "sorter" {
                rect(&mut image, [4, 4, 12, 12], INK);
                rect(&mut image, [5, 5, 11, 6], COPPER);
                for y in [7, 9] {
                    rect(&mut image, [5, y, 11, y + 1], [0.43, 0.62, 0.61]);
                }
            } else if kind == "harvester" {
                rect(&mut image, [2, 4, 14, 12], [0.37, 0.47, 0.32]);
                rect(&mut image, [2, 11, 14, 13], COPPER);
                for x in [3, 6, 9, 12] {
                    rect(&mut image, [x, 12, x + 1, 16], IRON);
                }
                if face == "top" {
                    for x in [5, 8, 11] {
                        rect(&mut image, [x, 5, x + 1, 10], [0.65, 0.64, 0.38]);
                    }
                }
            } else {
                rect(&mut image, [5, 2, 11, 7], COPPER);
                rect(&mut image, [6, 7, 10, 13], IRON);
                for y in [7, 10, 13] {
                    rect(&mut image, [6, y, 10, y + 1], INK);
                }
            }
            out.push((
                root.join(format!("mods/entrepot/textures/{kind}_{face}.png")),
                image,
            ));
        }
    }
    for name in [
        "wand",
        "mana_crystal",
        "rune_flame",
        "rune_heal",
        "rune_blink",
        "rune_power",
        "rune_reach",
    ] {
        let image = if name == "mana_crystal" {
            items::material("gem", [0.42, 0.64, 0.72])
        } else {
            magic_item(name)
        };
        out.push((root.join(format!("mods/magie/items/{name}.png")), image));
    }
    out.push((
        root.join("mods/donjons/items/warden_sigil.png"),
        magic_item("warden_sigil"),
    ));
    for name in [
        "bronze_ingot",
        "steel_ingot",
        "steel_plate",
        "bronze_hammer",
        "pickaxe_head",
        "axe_head",
        "sword_blade",
        "steel_pickaxe",
        "steel_axe",
        "steel_sword",
        "steel_helmet",
        "steel_chestplate",
        "steel_leggings",
        "steel_boots",
    ] {
        let image = match name {
            "bronze_ingot" => items::material("ingot", COPPER),
            "steel_ingot" => items::material("ingot", IRON),
            "steel_plate" => super::metal_plate(IRON),
            "bronze_hammer" => {
                let mut image = Image::transparent();
                for k in 0..10 {
                    image.plot(2 + k, 13 - k, [0.50, 0.35, 0.23]);
                    image.plot(3 + k, 13 - k, [0.63, 0.45, 0.29]);
                }
                for k in 0..7 {
                    for t in 0..4 {
                        image.plot(
                            4 + k,
                            1 + k + t,
                            scale(COPPER, if t == 0 { 1.25 } else { 0.9 }),
                        );
                    }
                }
                items::outlined(image)
            }
            "pickaxe_head" | "axe_head" | "sword_blade" => forged_part(name),
            _ => {
                let kind = name.strip_prefix("steel_").unwrap();
                if ["helmet", "chestplate", "leggings", "boots"].contains(&kind) {
                    items::armor(kind, IRON)
                } else {
                    items::tool(kind, IRON)
                }
            }
        };
        out.push((root.join(format!("mods/forge/items/{name}.png")), image));
    }
    for kind in [
        "large_gear",
        "gearbox",
        "clutch",
        "clutch_off",
        "reverser",
        "reverser_on",
        "water_wheel",
    ] {
        out.push((
            root.join(format!("mods/mecanique/textures/{kind}.png")),
            transmission(kind),
        ));
    }
    out.push((root.join("mods/mecanique/items/wrench.png"), wrench()));
    for kind in [
        "millstone",
        "saw",
        "basin",
        "mixer",
        "hearth",
        "hearth_lit",
        "tube",
        "funnel",
        "chute",
        "depot",
        "fan",
        "crusher",
    ] {
        out.push((
            root.join(format!("mods/mecanique/textures/{kind}.png")),
            workshop(kind),
        ));
    }
    for (name, color) in [
        ("iron_grit", [0.62, 0.53, 0.48]),
        ("copper_grit", COPPER),
        ("tin_grit", [0.80, 0.83, 0.80]),
    ] {
        out.push((
            root.join(format!("mods/mecanique/items/{name}.png")),
            items::material("dust", color),
        ));
    }
    out.push((
        root.join("mods/mecanique/items/tinplate.png"),
        super::metal_plate([0.84, 0.88, 0.90]),
    ));
    out
}

/// Les pièces de transmission de Mécanique : bois et ferrures pour les roues, carters d'ardoise
/// pour les pièces commandées (un voyant s'allume quand un circuit les alimente).
fn transmission(kind: &str) -> Image {
    let wood = [0.50, 0.36, 0.22];
    match kind {
        "large_gear" | "water_wheel" => {
            let wood = if kind == "large_gear" {
                wood
            } else {
                scale(wood, 0.85)
            };
            let mut image = super::planks(wood, 531);
            for y in 0..16 {
                for x in 0..16 {
                    let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
                    let r = dx.hypot(dy);
                    if r < 2.0 {
                        image.set(x, y, scale(IRON, if x + y < 15 { 1.15 } else { 0.8 }));
                    } else if kind == "large_gear" && (5.4..6.6).contains(&r) {
                        image.set(x, y, scale(COPPER, if x + y < 15 { 1.1 } else { 0.75 }));
                    } else if kind == "water_wheel" && (x == y || x + y == 15) {
                        image.set(x, y, scale(wood, 0.55));
                    }
                }
            }
            if kind == "water_wheel" {
                for y in [2, 13] {
                    rect(&mut image, [0, y, 16, y + 1], scale(IRON, 0.7));
                }
            }
            image
        }
        "gearbox" => {
            let mut image = machines::draw("machine_frame", false);
            for k in 3..13 {
                image.set(k, k, scale(COPPER, 0.8));
                image.set(15 - k, k, scale(COPPER, 0.8));
            }
            rect(&mut image, [5, 5, 11, 11], INK);
            rect(&mut image, [6, 6, 10, 10], IRON);
            rect(&mut image, [7, 7, 9, 9], scale(IRON, 1.25));
            image
        }
        _ => {
            let on = kind.ends_with("_off") || kind.ends_with("_on");
            let mut image = machines::draw("machine_frame", false);
            if kind.starts_with("clutch") {
                // Deux plateaux : serrés quand il transmet, écartés sous tension.
                let rows: [usize; 2] = if on { [4, 10] } else { [6, 8] };
                for y in rows {
                    rect(&mut image, [3, y, 13, y + 2], COPPER);
                }
            } else {
                // Deux flèches opposées.
                for (y, tip, step) in [(5, 12, -1i32), (10, 3, 1)] {
                    rect(&mut image, [3, y, 13, y + 1], COPPER);
                    for k in 1..3 {
                        image.plot(tip + step * k, y as i32 - k, COPPER);
                        image.plot(tip + step * k, y as i32 + k, COPPER);
                    }
                }
            }
            let lamp = if on {
                [0.96, 0.68, 0.29]
            } else {
                scale(IRON, 0.5)
            };
            rect(&mut image, [7, 13, 9, 15], lamp);
            image
        }
    }
}

/// Les machines à transformer (la meule, la scie, la cuve, le malaxeur, le foyer) et le tube.
fn workshop(kind: &str) -> Image {
    match kind {
        "fan" => {
            // Fer blanc riveté, une grille d'aération.
            let tin = [0.66, 0.70, 0.70];
            let mut image = Image::filled(scale(tin, 0.7)).noise(scale(tin, 0.7), 0.08, 545);
            for k in [0, 15] {
                rect(&mut image, [0, k, 16, k + 1], scale(IRON, 0.55));
                rect(&mut image, [k, 0, k + 1, 16], scale(IRON, 0.55));
            }
            for y in [5, 8, 11] {
                rect(&mut image, [3, y, 13, y + 1], scale(IRON, 0.4));
            }
            for (x, y) in [(2, 2), (13, 2), (2, 13), (13, 13)] {
                image.set(x, y, scale(COPPER, 1.0));
            }
            image
        }
        "crusher" => {
            // Des dents de fer sur un bâti sombre.
            let mut image = Image::filled(scale(IRON, 0.45)).noise(scale(IRON, 0.45), 0.12, 546);
            for y in 0..16 {
                for x in 0..16 {
                    if (x + y / 4 * 2) % 4 == 0 && y % 4 < 3 {
                        image.set(x, y, scale(IRON, if y % 4 == 0 { 1.2 } else { 0.9 }));
                    }
                }
            }
            for y in [0, 15] {
                rect(&mut image, [0, y, 16, y + 1], scale(COPPER, 0.8));
            }
            image
        }
        "depot" => {
            // Un plateau de fer à rebord de cuivre.
            let mut image = Image::filled(scale(IRON, 0.55)).noise(scale(IRON, 0.55), 0.1, 544);
            for k in [0, 15] {
                rect(&mut image, [0, k, 16, k + 1], scale(COPPER, 0.8));
                rect(&mut image, [k, 0, k + 1, 16], scale(COPPER, 0.8));
            }
            for k in [3, 12] {
                rect(&mut image, [3, k, 13, k + 1], scale(IRON, 0.8));
                rect(&mut image, [k, 3, k + 1, 13], scale(IRON, 0.8));
            }
            image
        }
        "funnel" => {
            // Cuivre martelé cerclé de fer.
            let mut image = Image::filled(scale(COPPER, 0.72)).noise(scale(COPPER, 0.72), 0.1, 542);
            for y in [0, 7, 15] {
                rect(&mut image, [0, y, 16, y + 1], scale(IRON, 0.6));
            }
            for x in [3, 8, 12] {
                for y in [3, 11] {
                    image.set(x, y, scale(COPPER, 1.15));
                }
            }
            image
        }
        "chute" => {
            // Tôle de fer à chevrons qui montrent la descente.
            let mut image = Image::filled(scale(IRON, 0.72)).noise(scale(IRON, 0.72), 0.08, 543);
            for x in 0..16 {
                let drop = (7 - (2 * x as i32 - 15).abs() / 2).max(0) as usize;
                for top in [2, 9] {
                    image.set(x, (top + drop / 2) % 16, scale(IRON, 0.45));
                }
            }
            image
        }
        "tube" => {
            let glass = [0.58, 0.72, 0.74];
            let mut image = Image::filled(scale(glass, 0.8)).noise(scale(glass, 0.8), 0.08, 541);
            for k in [0, 1, 7, 8, 14, 15] {
                rect(&mut image, [k, 0, k + 1, 16], scale(IRON, 0.65));
            }
            rect(&mut image, [0, 4, 16, 5], scale(glass, 1.15));
            image
        }
        "millstone" => {
            let mut image = super::cobblestone();
            for y in 0..16 {
                for x in 0..16 {
                    let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
                    let r = dx.hypot(dy);
                    if r < 2.0 {
                        image.set(x, y, scale(IRON, if x + y < 15 { 1.1 } else { 0.75 }));
                    } else if (4.6..5.6).contains(&r) {
                        image.set(x, y, scale(INK, 1.8));
                    }
                }
            }
            image
        }
        "saw" => {
            let mut image = machines::draw("machine_frame", false);
            for y in 0..16 {
                for x in 0..16 {
                    let (dx, dy) = (x as f32 - 7.5, y as f32 - 7.5);
                    let r = dx.hypot(dy);
                    let tooth = (dy.atan2(dx) * 8.0).cos() > 0.2;
                    if r < 1.8 {
                        image.set(x, y, scale(COPPER, 0.9));
                    } else if r < 5.0 || (r < 6.6 && tooth) {
                        image.set(x, y, scale(IRON, if x + y < 15 { 1.2 } else { 0.85 }));
                    }
                }
            }
            image
        }
        "basin" => {
            let mut image = Image::filled(scale(IRON, 0.62)).noise(scale(IRON, 0.62), 0.12, 540);
            for y in [0, 15] {
                rect(&mut image, [0, y, 16, y + 1], scale(COPPER, 0.85));
            }
            rect(&mut image, [0, 7, 16, 8], scale(IRON, 0.42));
            for x in [1, 6, 11] {
                for y in [2, 12] {
                    image.set(x, y, scale(IRON, 1.15));
                }
            }
            image
        }
        "mixer" => {
            let mut image = machines::draw("machine_frame", false);
            for k in 3..13 {
                for t in 7..9 {
                    image.set(k, t, scale(COPPER, 1.05));
                    image.set(t, k, scale(COPPER, 0.8));
                }
            }
            rect(&mut image, [6, 6, 10, 10], IRON);
            rect(&mut image, [7, 7, 9, 9], scale(IRON, 1.25));
            image
        }
        _ => {
            // Le foyer : des pierres sombres cerclées de fer ; allumé, la bande de la gueule rougeoie.
            let lit = kind == "hearth_lit";
            let mut image = super::cobblestone();
            for y in 0..16 {
                for x in 0..16 {
                    for channel in &mut image.pixels[y * 16 + x][..3] {
                        *channel = (f32::from(*channel) * 0.7) as u8;
                    }
                    if lit && (6..12).contains(&y) && (x * 5 + y * 3) % 11 < 7 - (11 - y) {
                        let hot = if (x + y) % 3 == 0 {
                            [0.99, 0.78, 0.30]
                        } else {
                            [0.93, 0.42, 0.12]
                        };
                        image.set(x, y, hot);
                    }
                }
            }
            for y in [3, 12] {
                rect(&mut image, [0, y, 16, y + 1], scale(IRON, 0.55));
            }
            image
        }
    }
}

/// La clé à molette : un manche en diagonale et une mâchoire ouverte.
fn wrench() -> Image {
    let mut image = Image::transparent();
    for k in 0..8 {
        image.plot(2 + k, 13 - k, scale(COPPER, 0.9));
        image.plot(3 + k, 13 - k, scale(COPPER, 0.7));
    }
    for (x, y) in [
        (9, 3),
        (9, 4),
        (9, 5),
        (10, 2),
        (10, 5),
        (10, 6),
        (11, 2),
        (11, 6),
        (12, 6),
        (13, 4),
        (13, 5),
    ] {
        image.plot(x, y, IRON);
        image.plot(x, y + 1, scale(IRON, 0.8));
    }
    items::outlined(image)
}

fn forged_part(kind: &str) -> Image {
    let mut image = Image::transparent();
    match kind {
        "pickaxe_head" => {
            for x in 2..14 {
                let y = 3 + (x - 7i32).pow(2) / 16;
                image.plot(x, y, IRON);
                image.plot(x, y + 1, scale(IRON, 0.8));
            }
            rect(&mut image, [7, 4, 9, 7], scale(IRON, 0.7));
        }
        "axe_head" => {
            for y in 3..11 {
                for x in 3..11 {
                    if x + y > 8 && x < 10 - y / 4 {
                        image.plot(x, y, IRON);
                    }
                }
            }
            rect(&mut image, [9, 4, 11, 8], scale(IRON, 0.6));
        }
        _ => {
            for k in 0..10 {
                image.plot(3 + k, 12 - k, IRON);
                image.plot(4 + k, 12 - k, scale(IRON, 1.2));
            }
        }
    }
    items::outlined(image)
}

fn magic_item(name: &str) -> Image {
    Image {
        pixels: crate::magic_items::draw(name, 16)
            .unwrap()
            .try_into()
            .unwrap(),
    }
}
