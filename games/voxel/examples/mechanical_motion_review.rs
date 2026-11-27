//! Quatre poses des vrais modèles, hors jeu : mechanical_motion_review <sortie.png>.
#[allow(dead_code)]
mod common;
use anyhow::{Context, Result};
use engine_render::{
    CubeInstance,
    egui::{self, Color32},
};
use engine_voxel::{BlockBox, BlockRegistry, stroke_boxes};
use glam::Vec3;
use std::{collections::HashMap, path::Path};

fn part(
    def: &engine_voxel::BlockDef,
    bounds: BlockBox,
    uv: BlockBox,
    origin: Vec3,
) -> CubeInstance {
    CubeInstance::new(
        origin + (bounds.min + bounds.max) * 0.5,
        bounds.max - bounds.min,
        Vec3::ONE,
    )
    .with_surface(def.face_textures, uv.min, uv.max, def.cutout, def.alpha)
    .with_ends(def.face_texture(2, false), def.face_texture(2, true))
}
fn main() -> Result<()> {
    let output = std::env::args().nth(1).context("chemin de sortie.png")?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let registry = BlockRegistry::load(&root.join("assets"), Some(&root.join("mods")))?;
    let textures: Vec<Vec<u8>> = registry
        .textures()
        .iter()
        .map(|key| -> Result<_> {
            if !key.starts_with("mecanique:") {
                return Ok(Vec::new());
            }
            let name = key.split_once(':').unwrap().1;
            Ok(image::open(root.join(format!(
                "texture_packs/earth-copper-64/assets/mecanique/textures/{name}.png"
            )))?
            .into_rgba8()
            .into_raw())
        })
        .collect::<Result<_>>()?;
    let press = registry.def(registry.id("mecanique:press").unwrap());
    let depot = registry.def(registry.id("mecanique:depot").unwrap());
    let stroke = &press.kinetic.as_ref().unwrap().stroke[0];
    let ctx = egui::Context::default();
    let mut frames = Vec::new();
    for (name, amount) in [
        ("1 · Repos", 0.),
        ("2 · Descente", 0.5),
        ("3 · Contact", 1.),
        ("4 · Remontée", 0.35),
    ] {
        let origin = Vec3::new(-0.5, 0., -0.5);
        let mut parts: Vec<_> = press
            .boxes
            .iter()
            .enumerate()
            .filter(|(i, _)| !stroke.boxes.contains(i) && !stroke.carrier_hide.contains(i))
            .map(|(_, b)| part(press, *b, *b, origin))
            .collect();
        parts.extend(
            depot
                .boxes
                .iter()
                .map(|b| part(depot, *b, *b, origin - Vec3::Y)),
        );
        let surface = depot.boxes.iter().map(|b| b.max.y).fold(0., f32::max) - 1.;
        // Plaque à l'échelle des objets portés : son dessus fixe le contact du marteau.
        let item = BlockBox {
            min: Vec3::new(0.31, surface, 0.31),
            max: Vec3::new(0.69, surface + 0.025, 0.69),
        };
        let mut plate = CubeInstance::new(
            origin + (item.min + item.max) * 0.5,
            item.max - item.min,
            Vec3::new(0.7, 0.38, 0.16),
        );
        plate.light = [1.; 2];
        parts.push(plate);
        let head = press.boxes[5].min.y;
        let travel = Vec3::Y * (surface + 0.025 + 0.012 - head);
        for (bounds, uv) in stroke_boxes(press, stroke, amount, travel, true) {
            parts.push(part(press, bounds, uv, origin));
        }
        let pixels =
            common::scene_image_at(&parts, &textures, Vec3::new(0.6, -0.27, 1.), 1., 83., 256);
        frames.push((
            name,
            ctx.load_texture(
                name,
                egui::ColorImage::from_rgba_unmultiplied([256, 256], &pixels),
                egui::TextureOptions::NEAREST,
            ),
        ));
    }
    let (width, height) = (1200, 420);
    let mut atlas = HashMap::new();
    let mut shapes = vec![];
    for _ in 0..3 {
        let mut out=ctx.run_ui(egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(width as f32,height as f32))),..Default::default()},|ui|{
            let p=ui.painter();p.rect_filled(ui.ctx().content_rect(),0.,Color32::from_rgb(22,29,31));
            p.text(egui::pos2(24.,18.),egui::Align2::LEFT_TOP,"PRESSE · DESCENTE, CONTACT ET RETOUR",egui::FontId::proportional(25.),Color32::from_rgb(227,216,187));
            p.text(egui::pos2(24.,55.),egui::Align2::LEFT_TOP,"Aperçu CPU hors jeu · Géométrie et textures réelles · Course adaptée à la hauteur de l’objet",egui::FontId::proportional(16.),Color32::from_rgb(160,183,178));
            for (i,(name,tex)) in frames.iter().enumerate() {
                let x=20.+i as f32*295.;
                p.text(egui::pos2(x+12.,95.),egui::Align2::LEFT_TOP,name,egui::FontId::proportional(20.),Color32::from_rgb(227,216,187));
                p.image(tex.id(),egui::Rect::from_min_size(egui::pos2(x,130.),egui::vec2(280.,270.)),egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.)),Color32::WHITE);
            }
        });
        for (&id, deltas) in &out.textures_delta.set {
            for delta in deltas {
                let egui::ImageData::Color(im) = &delta.image;
                if let Some([x, y]) = delta.pos {
                    let a: &mut egui::ColorImage = atlas.get_mut(&id).context("atlas")?;
                    for row in 0..im.height() {
                        let start = (y + row) * a.width() + x;
                        a.pixels[start..start + im.width()]
                            .copy_from_slice(&im.pixels[row * im.width()..(row + 1) * im.width()]);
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
        output,
        &pixels,
        width as u32,
        height as u32,
        image::ColorType::Rgba8,
    )?;
    Ok(())
}
