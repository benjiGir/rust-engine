//! Comparaison hors jeu des vrais modèles et textures de Mécanique.
//! mechanical_review <racine avant> <racine après> <sortie.png> [all|new]
#[allow(dead_code)]
mod common;
use anyhow::{Context, Result};
use engine_render::{
    CubeInstance,
    egui::{self, Color32},
};
use engine_voxel::{BlockBox, BlockRegistry};
use glam::Vec3;
use std::{collections::HashMap, path::Path};

fn model(root: &Path, name: &str) -> Result<Vec<u8>> {
    let registry = BlockRegistry::load(&root.join("assets"), Some(&root.join("mods")))?;
    let id = registry
        .id(&format!("mecanique:{name}"))
        .context("bloc de Mécanique")?;
    let def = registry.def(id);
    let textures: Vec<Vec<u8>> = registry
        .textures()
        .iter()
        .map(|key| {
            let (namespace, name) = key.split_once(':').context("texture qualifiée")?;
            let pack = root.join(format!(
                "texture_packs/earth-copper-64/assets/{namespace}/textures/{name}.png"
            ));
            let original = registry
                .asset_path(key, "textures", "png")
                .context("chemin de texture")?;
            Ok(image::open(if pack.is_file() { pack } else { original })?
                .into_rgba8()
                .into_raw())
        })
        .collect::<Result<_>>()?;
    let boxes = if def.boxes.is_empty() {
        &[BlockBox::FULL][..]
    } else {
        &def.boxes
    };
    let parts: Vec<_> = boxes
        .iter()
        .map(|b| {
            CubeInstance::new(
                (b.min + b.max) * 0.5 - Vec3::splat(0.5),
                b.max - b.min,
                if def.face_textures == [0; 3] {
                    Vec3::from_array(def.color)
                } else {
                    Vec3::ONE
                },
            )
            .with_surface(def.face_textures, b.min, b.max, def.cutout, def.alpha)
            .with_ends(def.face_texture(2, false), def.face_texture(2, true))
        })
        .collect();
    Ok(common::scene_image_at(
        &parts,
        &textures,
        Vec3::new(0.7, -0.50, 1.0),
        1.,
        86.,
        128,
    ))
}
fn main() -> Result<()> {
    let args: Vec<_> = std::env::args().skip(1).collect();
    anyhow::ensure!(
        args.len() >= 3,
        "mechanical_review <avant> <après> <sortie.png> [all|new]"
    );
    let before = Path::new(&args[0]);
    let after = Path::new(&args[1]);
    let original = BlockRegistry::load(&before.join("assets"), Some(&before.join("mods")))?;
    let updated = BlockRegistry::load(&after.join("assets"), Some(&after.join("mods")))?;
    anyhow::ensure!(
        original.iter().count() == updated.iter().count(),
        "nombre de blocs modifié"
    );
    let mut checked = 0;
    for (id, a) in original.iter() {
        anyhow::ensure!(
            updated.id(&a.key) == Some(id),
            "identifiant déplacé : {}",
            a.key
        );
        if a.key.starts_with("mecanique:") {
            let b = updated.def(id);
            anyhow::ensure!(
                a.boxes == b.boxes
                    && a.states == b.states
                    && a.state_values == b.state_values
                    && a.kinetic == b.kinetic
                    && a.behavior == b.behavior
                    && a.hardness == b.hardness
                    && a.light_emission == b.light_emission,
                "propriété non visuelle modifiée : {}",
                a.key
            );
            checked += 1;
        }
    }
    println!(
        "Identifiants inchangés ; {checked} définitions et variantes de Mécanique contrôlées."
    );
    let names = if args.get(3).is_some_and(|a| a == "all") {
        vec![
            "shaft",
            "gear",
            "large_gear",
            "gearbox",
            "clutch",
            "clutch_off",
            "reverser",
            "reverser_on",
            "belt",
            "crank",
            "water_wheel",
            "press",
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
        ]
    } else if args.get(3).is_some_and(|a| a == "new") {
        vec![
            "drill",
            "tree_saw",
            "harvester",
            "hand",
            "pump",
            "steam_engine",
            "piston",
            "sail",
            "gantry_carriage",
            "applicator",
            "assembler",
            "arm",
        ]
    } else {
        vec![
            "gear",
            "large_gear",
            "water_wheel",
            "gearbox",
            "press",
            "millstone",
            "saw",
            "basin",
            "mixer",
            "fan",
            "belt",
            "crusher",
        ]
    };
    let labels = HashMap::from([
        ("drill", "Foreuse"),
        ("tree_saw", "Scie d’abattage"),
        ("harvester", "Moissonneuse"),
        ("hand", "Main mécanique"),
        ("pump", "Pompe"),
        ("steam_engine", "Moteur à vapeur"),
        ("piston", "Piston"),
        ("sail", "Toile de moulin"),
        ("gantry_carriage", "Chariot de portique"),
        ("applicator", "Poseur"),
        ("assembler", "Assembleur"),
        ("arm", "Bras articulé"),
        ("shaft", "Arbre"),
        ("gear", "Roue dentée"),
        ("large_gear", "Grande roue"),
        ("water_wheel", "Roue à aubes"),
        ("gearbox", "Renvoi d’angle"),
        ("press", "Presse"),
        ("millstone", "Meule"),
        ("saw", "Scie"),
        ("basin", "Cuve"),
        ("mixer", "Malaxeur"),
        ("fan", "Soufflerie"),
        ("belt", "Courroie"),
        ("crusher", "Broyeur"),
        ("clutch", "Embrayage"),
        ("clutch_off", "Embrayage débrayé"),
        ("reverser", "Inverseur"),
        ("reverser_on", "Inverseur actif"),
        ("crank", "Manivelle"),
        ("hearth", "Foyer"),
        ("hearth_lit", "Foyer allumé"),
        ("tube", "Tube"),
        ("funnel", "Trémie"),
        ("chute", "Goulotte"),
        ("depot", "Établi de pose"),
    ]);
    let ctx = egui::Context::default();
    let mut rows = Vec::new();
    for name in &names {
        let mut pair = Vec::new();
        for root in [before, after] {
            let pixels = model(root, name)?;
            pair.push(ctx.load_texture(
                format!("{}-{name}", root.display()),
                egui::ColorImage::from_rgba_unmultiplied([128, 128], &pixels),
                egui::TextureOptions::NEAREST,
            ));
        }
        rows.push(pair);
    }
    let mut icons = Vec::new();
    let products = if args.get(3).is_some_and(|a| a == "new") {
        [
            ("peg", "Cheville"),
            ("nickel_silver", "Maillechort"),
            ("nickel_silver_plate", "Plaque"),
            ("mechanism_blank", "Ébauche"),
            ("mechanism_pressed", "Sertie"),
            ("mechanism_fitted", "Montée"),
            ("precision_mechanism", "Précision"),
        ]
    } else {
        [
            ("wrench", "Clé"),
            ("iron_plate", "Fer"),
            ("copper_plate", "Cuivre"),
            ("tinplate", "Fer-blanc"),
            ("iron_grit", "Grenaille fer"),
            ("copper_grit", "Grenaille cuivre"),
            ("tin_grit", "Grenaille étain"),
        ]
    };
    for (name, label) in products {
        let path = after.join(format!(
            "texture_packs/earth-copper-64/assets/mecanique/items/{name}.png"
        ));
        let im = image::open(path)?.into_rgba8();
        icons.push((
            label,
            ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied([64, 64], im.as_raw()),
                egui::TextureOptions::NEAREST,
            ),
        ));
    }
    let width = 1480usize;
    let height = 160 + names.len().div_ceil(4) * 228 + 160;
    let mut atlas = HashMap::new();
    let mut shapes = vec![];
    for _ in 0..3 {
        let mut out=ctx.run_ui(egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(width as f32,height as f32))),..Default::default()},|ui|{
        let p=ui.painter();p.rect_filled(ui.ctx().content_rect(),0,Color32::from_rgb(22,29,31));
        let text=|x,y,s:&str,size,color|p.text(egui::pos2(x,y),egui::Align2::LEFT_TOP,s,egui::FontId::proportional(size),color);
        text(28.,20.,"MÉCANIQUE · MATIÈRES D’ATELIER",28.,Color32::from_rgb(227,216,187));
        text(28.,60.,"Avant à gauche / après à droite · Textures originales · Pack 64 px · Rendu CPU des modèles du jeu",17.,Color32::from_rgb(160,183,178));
        let uv=egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.));
        for(i,(name,pair))in names.iter().zip(&rows).enumerate(){let x=28.+(i%4)as f32*364.;let y=106.+(i/4)as f32*228.;
            p.rect_filled(egui::Rect::from_min_size(egui::pos2(x,y),egui::vec2(344.,208.)),6.,Color32::from_rgb(29,39,41));
            text(x+14.,y+10.,labels.get(name).copied().unwrap_or(name),18.,Color32::from_rgb(222,219,198));
            for(col,tex)in pair.iter().enumerate(){let px=x+12.+col as f32*168.;p.image(tex.id(),egui::Rect::from_min_size(egui::pos2(px,y+42.),egui::vec2(152.,152.)),uv,Color32::WHITE);}
        }
        let y=120.+names.len().div_ceil(4)as f32*228.;
        text(28.,y,"Objets et produits redessinés",19.,Color32::from_rgb(227,216,187));
        for(i,(label,tex))in icons.iter().enumerate(){let x=32.+i as f32*206.;p.image(tex.id(),egui::Rect::from_min_size(egui::pos2(x,y+32.),egui::vec2(78.,78.)),uv,Color32::WHITE);text(x+84.,y+54.,label,15.,Color32::from_rgb(180,200,193));}
        text(28.,height as f32-25.,"Modèles, orientations et comportements conservés. Matières créées pour le projet ; aucun asset de Create incorporé.",14.,Color32::from_rgb(144,163,159));
    });
        for (&id, deltas) in &out.textures_delta.set {
            for d in deltas {
                let egui::ImageData::Color(im) = &d.image;
                if let Some([x, y]) = d.pos {
                    let a: &mut egui::ColorImage = atlas.get_mut(&id).context("atlas")?;
                    for r in 0..im.height() {
                        let start = (y + r) * a.width() + x;
                        a.pixels[start..start + im.width()]
                            .copy_from_slice(&im.pixels[r * im.width()..(r + 1) * im.width()]);
                    }
                } else {
                    atlas.insert(id, im.as_ref().clone());
                }
            }
        }
        out.textures_delta.clear();
        shapes = out.shapes;
    }
    let pixels = common::rasterize(&ctx.tessellate(shapes, 1.), &atlas, width, height);
    image::save_buffer(
        &args[2],
        &pixels,
        width as u32,
        height as u32,
        image::ColorType::Rgba8,
    )?;
    Ok(())
}
