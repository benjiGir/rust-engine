//! Aperçu CPU, hors jeu : textures réelles et traduction des fonctions du shader.
#[allow(dead_code)]
mod common;
#[path = "../../../tools/assetgen/src/lava_material.rs"]
mod lava_material;
use anyhow::{Context, Result};
use engine_render::egui::{self, Color32};
use glam::{Vec2, Vec3};
use image::RgbaImage;
use std::{collections::HashMap, path::Path};

fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0., 1.);
    t * t * (3. - 2. * t)
}
fn fract(v: Vec2) -> Vec2 {
    v - v.floor()
}
fn lava(world: Vec3, eye: Vec3, t: f32) -> Vec3 {
    let material = lava_material::sample([world.x * 1.60, world.z * 1.60], t, 0.009, 0);
    let n = (Vec3::Y + Vec3::new(material.slope[0], 0., material.slope[1])).normalize();
    let half = ((eye - world).normalize() + Vec3::new(-0.3, 0.8, -0.4).normalize()).normalize();
    let spec = n.dot(half).max(0.).powf(18.) * (0.025 + material.crust * 0.055);
    Vec3::from_array(material.color) + Vec3::splat(spec)
}
fn linear(v: u8) -> f32 {
    let c = v as f32 / 255.;
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}
fn srgb(c: f32) -> u8 {
    let s = if c <= 0.0031308 {
        c * 12.92
    } else {
        1.055 * c.powf(1. / 2.4) - 0.055
    };
    (s.clamp(0., 1.) * 255.) as u8
}
struct BoxPart {
    min: Vec3,
    max: Vec3,
    moss: bool,
}
fn hit(eye: Vec3, ray: Vec3, b: &BoxPart) -> Option<(f32, Vec3)> {
    let a = (b.min - eye) / ray;
    let z = (b.max - eye) / ray;
    let lo = a.min(z);
    let hi = a.max(z);
    let d = lo.max_element();
    if d < 0. || d > hi.min_element() {
        return None;
    }
    let axis = if lo.x >= lo.y && lo.x >= lo.z {
        0
    } else if lo.y >= lo.z {
        1
    } else {
        2
    };
    let mut n = Vec3::ZERO;
    n[axis] = -ray[axis].signum();
    Some((d, n))
}
fn scene(moss: &RgbaImage, stone: &RgbaImage, w: usize, h: usize) -> Vec<u8> {
    let eye = Vec3::new(8.8, 7.2, -8.8);
    let forward = (Vec3::new(2.1, 0.0, 2.9) - eye).normalize();
    let right = forward.cross(Vec3::Y).normalize();
    let up = right.cross(forward);
    let mut boxes = vec![];
    for x in -3..=7 {
        for z in -1..=7 {
            if x <= 0 || x == 7 || z == -1 || z == 7 {
                let moss = x <= 0 && (0..7).contains(&z);
                let height = if moss {
                    if (x + z) % 3 == 0 { 1.8 } else { 1.0 }
                } else {
                    0.65
                };
                boxes.push(BoxPart {
                    min: Vec3::new(x as f32, -0.8, z as f32),
                    max: Vec3::new(x as f32 + 1., height, z as f32 + 1.),
                    moss,
                });
            }
        }
    }
    // Positions illustratives ; tailles et couleurs issues de lava_fx.rs.
    let bubbles = [
        (2.2, 1.4, 0.13),
        (4.1, 3.5, 0.10),
        (5.8, 5.1, 0.12),
        (2.7, 5.7, 0.075),
        (5.8, 1.4, 0.095),
    ];
    let drops = [
        (3.1, 1.22, 2.4, 0.03),
        (3.25, 1.41, 2.57, 0.025),
        (3.46, 1.08, 2.35, 0.022),
        (3.05, 0.91, 2.18, 0.028),
        (4.7, 1.21, 4.6, 0.027),
    ];
    let mut out = vec![0; w * h * 4];
    for y in 0..h {
        for x in 0..w {
            let sx = (2. * (x as f32 + 0.5) / w as f32 - 1.) * w as f32 / h as f32 * 0.32;
            let sy = (1. - 2. * (y as f32 + 0.5) / h as f32) * 0.32;
            let ray = (forward + right * sx + up * sy).normalize();
            let mut distance = f32::MAX;
            let mut color = Vec3::new(0.022, 0.035, 0.034);
            if ray.y < 0. {
                let d = (0.48 - eye.y) / ray.y;
                let p = eye + ray * d;
                if p.x > 1. && p.x < 7. && p.z > 0. && p.z < 7. {
                    distance = d;
                    color = lava(p, eye, 7.2);
                }
            }
            for b in &boxes {
                if let Some((d, n)) = hit(eye, ray, b)
                    && d < distance
                {
                    distance = d;
                    let p = eye + ray * d;
                    let uv = if n.y.abs() > 0.5 {
                        Vec2::new(p.x, p.z)
                    } else if n.x.abs() > 0.5 {
                        Vec2::new(p.z, -p.y)
                    } else {
                        Vec2::new(p.x, -p.y)
                    };
                    let tex = if b.moss { moss } else { stone };
                    let f = fract(uv);
                    let c = tex
                        .get_pixel(
                            (f.x * tex.width() as f32) as u32,
                            (f.y * tex.height() as f32) as u32,
                        )
                        .0;
                    let base = Vec3::new(linear(c[0]), linear(c[1]), linear(c[2]));
                    let direct = n.dot(Vec3::new(-0.3, 0.8, -0.4).normalize()).max(0.);
                    let warmth = (1. - ((p.x - 1.).abs() / 3.).clamp(0., 1.)) * 0.22;
                    color = base
                        * (Vec3::splat(0.58 + 0.4 * direct) + Vec3::new(1., 0.31, 0.04) * warmth);
                }
            }
            for (bx, bz, r) in bubbles {
                let center = Vec3::new(bx, 0.48 + r * 0.12, bz);
                let toward = (eye - center).normalize();
                let dr = Vec3::Y.cross(toward).normalize();
                let du = toward.cross(dr);
                let d = (center - eye).dot(toward) / ray.dot(toward);
                let p = eye + ray * d - center;
                let xy = Vec2::new(p.dot(dr) / r, p.dot(du) / (r * 0.75));
                let r2 = xy.length_squared();
                if d > 0. && d < distance && r2 < 1. {
                    distance = d;
                    let z = (1. - r2).sqrt();
                    let nn = Vec3::new(xy.x, xy.y, z);
                    let hi = nn
                        .dot(Vec3::new(-0.4, 0.6, 1.).normalize())
                        .max(0.)
                        .powf(28.);
                    let rim = (1. - smooth(0., 0.48, z)) * (0.45 + 0.55 * (-xy.y).max(0.));
                    color = Vec3::new(0.065, 0.016, 0.008) * (0.65 + 0.7 * z)
                        + Vec3::new(1., 0.24, 0.012) * rim * 0.85
                        + Vec3::new(0.8, 0.24, 0.025) * hi * 0.65;
                }
            }
            for (bx, by, bz, r) in drops {
                let center = Vec3::new(bx, by, bz);
                let v = eye - center;
                let b = v.dot(ray);
                let disc = b * b - v.length_squared() + r * r;
                if disc > 0. {
                    let d = -b - disc.sqrt();
                    if d > 0. && d < distance {
                        distance = d;
                        let n = (eye + ray * d - center) / r;
                        let facing = n.dot(-ray).max(0.);
                        color = Vec3::new(1., 0.38, 0.02) * (0.45 + 0.55 * facing);
                    }
                }
            }
            let i = (x + y * w) * 4;
            out[i..i + 4].copy_from_slice(&[srgb(color.x), srgb(color.y), srgb(color.z), 255]);
        }
    }
    out
}
fn main() -> Result<()> {
    let output = std::env::args().nth(1).context("chemin du PNG")?;
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let load = |pack: &str, name: &str| -> Result<RgbaImage> {
        Ok(image::open(root.join(format!(
            "texture_packs/earth-copper-{pack}/assets/core/textures/{name}.png"
        )))?
        .into_rgba8())
    };
    let moss = load("64", "moss_block")?;
    let stone = load("64", "stone")?;
    let scene = scene(&moss, &stone, 1056, 640);
    let ctx = egui::Context::default();
    let scene_tex = ctx.load_texture(
        "scene",
        egui::ColorImage::from_rgba_unmultiplied([1056, 640], &scene),
        egui::TextureOptions::NEAREST,
    );
    let mut tiles = vec![];
    for name in ["moss_block", "moss_carpet", "lava"] {
        for pack in ["32", "64"] {
            let im = load(pack, name)?;
            tiles.push(ctx.load_texture(
                format!("{name}{pack}"),
                egui::ColorImage::from_rgba_unmultiplied(
                    [im.width() as usize, im.height() as usize],
                    im.as_raw(),
                ),
                egui::TextureOptions::NEAREST,
            ));
        }
    }
    let (width, height) = (1420, 850);
    let mut atlas = HashMap::new();
    let mut shapes = vec![];
    for _ in 0..3 {
        let mut frame=ctx.run_ui(egui::RawInput{screen_rect:Some(egui::Rect::from_min_size(egui::Pos2::ZERO,egui::vec2(width as f32,height as f32))),..Default::default()},|ui|{
        let p=ui.painter();let text=|x,y,s:&str,size,c|p.text(egui::pos2(x,y),egui::Align2::LEFT_TOP,s,egui::FontId::proportional(size),c);
        p.rect_filled(ui.ctx().content_rect(),0,Color32::from_rgb(20,28,28));
        text(28.,22.,"MOUSSE & LAVE",30.,Color32::from_rgb(231,229,204));
        text(28.,64.,"Aperçu hors jeu · textures réelles · reconstitution CPU du shader",17.,Color32::from_rgb(152,169,157));
        text(28.,110.,"32 px",16.,Color32::WHITE);text(168.,110.,"64 px",16.,Color32::WHITE);
        let uv=egui::Rect::from_min_max(egui::Pos2::ZERO,egui::pos2(1.,1.));
        for (row,label) in ["Bloc de mousse","Tapis de mousse","Lave au repos"].iter().enumerate() {let y=146.+row as f32*198.;for col in 0..2 {p.image(tiles[row*2+col].id(),egui::Rect::from_min_size(egui::pos2(28.+col as f32*140.,y),egui::vec2(128.,128.)),uv,Color32::WHITE);}text(28.,y+140.,label,18.,Color32::from_rgb(205,218,185));}
        p.image(scene_tex.id(),egui::Rect::from_min_size(egui::pos2(336.,110.),egui::vec2(1056.,640.)),uv,Color32::WHITE);
        text(350.,771.,"Plis visqueux · roche fondue · croûtes irrégulières · petites bulles",19.,Color32::from_rgb(232,198,147));
        text(28.,816.,"Éclairage reconstitué ; positions des particules illustratives. Ce n’est pas une capture du jeu.",15.,Color32::from_rgb(142,160,151));
    });
        for (&id, deltas) in &frame.textures_delta.set {
            for d in deltas {
                let egui::ImageData::Color(im) = &d.image;
                if let Some([x, y]) = d.pos {
                    let a = atlas.get_mut(&id).context("atlas")?;
                    let a: &mut egui::ColorImage = a;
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
        frame.textures_delta.clear();
        shapes = frame.shapes;
    }
    let rgba = common::rasterize(&ctx.tessellate(shapes, 1.), &atlas, width, height);
    image::save_buffer(
        output,
        &rgba,
        width as u32,
        height as u32,
        image::ColorType::Rgba8,
    )?;
    Ok(())
}
