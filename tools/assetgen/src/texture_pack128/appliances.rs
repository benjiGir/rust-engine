//! Appareils, étagères et petits mécanismes du jeu de base, peints avec la même méthode que
//! `hardware` : éléments réels posés sur une scène à relief, puis éclairés.
use std::f32::consts::{PI, TAU};

use super::{
    Pixel,
    hardware::{
        Chest, Scene, chest_style, copper, from_pixel, hash, iron, mix, noise, oak, planks_scene,
        plates_scene, rivets, smooth, steel_panel,
    },
    material::{Atlas, Surface, rgba},
};

type Rgb = [f32; 3];

fn metal(atlas: &Atlas, base: Rgb) -> impl Fn(usize, usize, f32) -> Rgb + '_ {
    move |x, y, _| iron(atlas, x, y, base)
}

/// Disque creusé : un logement sombre avec ses parois biseautées.
fn socket(scene: &mut Scene, c: [f32; 2], r: f32) {
    scene.shape(
        move |x, y| r - (x - c[0]).hypot(y - c[1]),
        5.0,
        -8.0,
        move |x, y, d| {
            let depth = smooth(d / r);
            let _ = (x, y);
            mix([48.0, 50.0, 54.0], [12.0, 12.0, 14.0], depth)
        },
    );
}

fn piston(atlas: &Atlas, extended: bool, sticky: bool) -> Vec<Pixel> {
    let mut scene = steel_scene(atlas, [104.0, 112.0, 118.0]);
    for y0 in [14.0, 100.0] {
        scene.rect([6.0, y0, 122.0, y0 + 14.0], 3.0, 4.0, |x, y, _| {
            copper(atlas, x, y)
        });
    }
    socket(&mut scene, [64.0, 64.0], 30.0);
    let rod = if extended { 6.0 } else { 0.0 };
    if sticky {
        scene.shape(
            |x, y| 28.0 - (x - 64.0).hypot(y - 64.0),
            6.0,
            2.0 + rod * 0.3,
            |x, y, d| {
                let wet = noise(x as f32, y as f32, 9, 44);
                mix(
                    [84.0, 142.0, 54.0],
                    [140.0, 196.0, 88.0],
                    wet * 0.7 + smooth(d / 6.0) * 0.3,
                )
            },
        );
    }
    scene.shape(
        move |x, y| 22.0 - (x - 64.0).hypot(y - 64.0),
        6.0,
        5.0 + rod,
        metal(atlas, [150.0, 156.0, 160.0]),
    );
    scene.dome([64.0, 64.0], 7.0, 3.0, |x, y, d| {
        iron(atlas, x, y, [90.0, 94.0, 98.0]).map(|c| c * (0.8 + d * 0.05))
    });
    rivets(
        &mut scene,
        atlas,
        &[[11.0, 56.0], [117.0, 56.0], [11.0, 72.0], [117.0, 72.0]],
        3.2,
    );
    scene.render(1.0)
}

/// Flanc du piston : tôle d'acier avec ses deux bandes de cuivre, sans le cadran de la face.
fn piston_side(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = steel_scene(atlas, [104.0, 112.0, 118.0]);
    for y0 in [14.0, 100.0] {
        scene.rect([6.0, y0, 122.0, y0 + 14.0], 3.0, 4.0, |x, y, _| {
            copper(atlas, x, y)
        });
    }
    scene.rect([40.0, 40.0, 88.0, 88.0], 5.0, -2.5, |x, y, _| {
        iron(atlas, x, y, [92.0, 100.0, 106.0])
    });
    rivets(
        &mut scene,
        atlas,
        &[
            [11.0, 56.0],
            [117.0, 56.0],
            [11.0, 72.0],
            [117.0, 72.0],
            [50.0, 50.0],
            [78.0, 50.0],
            [50.0, 78.0],
            [78.0, 78.0],
        ],
        3.0,
    );
    scene.render(1.0)
}

fn steel_scene(atlas: &Atlas, base: Rgb) -> Scene {
    let mut scene = Scene::new(|x, y| iron(atlas, x, y, base));
    scene.rect([3.0, 3.0, 125.0, 125.0], 4.0, 2.0, |x, y, _| {
        iron(atlas, x, y, base.map(|c| c * 1.05))
    });
    scene
}

fn piston_head(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = planks_scene(atlas, true, [168.0, 124.0, 76.0], 90);
    scene.rect([0.0, 0.0, 128.0, 128.0], 8.0, 5.0, |x, y, d| {
        if d < 8.0 {
            iron(atlas, x, y, [92.0, 98.0, 104.0])
        } else {
            oak(atlas, x, y, true, [150.0, 108.0, 64.0], 91)
        }
    });
    rivets(
        &mut scene,
        atlas,
        &[[6.0, 6.0], [122.0, 6.0], [6.0, 122.0], [122.0, 122.0]],
        3.0,
    );
    scene.render(1.0)
}

fn tank(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = steel_scene(atlas, [84.0, 92.0, 94.0]);
    for y0 in [8.0, 108.0] {
        scene.rect([4.0, y0, 124.0, y0 + 12.0], 3.0, 4.0, |x, y, _| {
            copper(atlas, x, y)
        });
    }
    // La jauge : vitre creusée, niveau d'eau et bulles.
    scene.rect([30.0, 26.0, 98.0, 100.0], 5.0, -5.0, |x, y, d| {
        let level = 54.0;
        let glass = mix(
            [160.0, 204.0, 204.0],
            [110.0, 160.0, 164.0],
            smooth(d / 12.0),
        );
        if (y as f32) > level {
            let ripple = ((x as f32 * 0.25 + y as f32 * 0.1).sin() * 0.5 + 0.5) * 0.15;
            mix(
                [40.0, 112.0, 150.0],
                [90.0, 168.0, 196.0],
                ripple + 0.2 * (1.0 - (y as f32 - level) / 46.0),
            )
        } else {
            glass
        }
    });
    for k in 0..9 {
        let c = [36.0 + hash(k, 0, 31) * 56.0, 60.0 + hash(k, 1, 31) * 36.0];
        scene.dome(c, 2.0 + hash(k, 2, 31) * 1.5, 1.0, |_, _, d| {
            mix([140.0, 200.0, 230.0], [240.0, 250.0, 255.0], d * 0.4)
        });
    }
    rivets(
        &mut scene,
        atlas,
        &[[12.0, 14.0], [116.0, 14.0], [12.0, 114.0], [116.0, 114.0]],
        3.2,
    );
    scene.render(1.0)
}

/// Tube de cuivre horizontal avec ses brides et un peu de vert-de-gris.
fn pipe(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| iron(atlas, x, y, [66.0, 72.0, 76.0]));
    scene.rect([0.0, 30.0, 128.0, 98.0], 28.0, 14.0, |x, y, d| {
        let c = copper(atlas, x, y);
        let patina = ((noise(x as f32, y as f32, 7, 14) - 0.55) * 3.0).clamp(0.0, 0.7);
        mix(c, [74.0, 150.0, 124.0], patina * (1.0 - smooth(d / 18.0)))
    });
    for x in [18.0, 110.0] {
        scene.rect([x - 6.0, 22.0, x + 6.0, 106.0], 3.0, 6.0, |px, py, _| {
            iron(atlas, px, py, [104.0, 110.0, 114.0])
        });
        rivets(&mut scene, atlas, &[[x, 28.0], [x, 100.0]], 2.6);
    }
    scene.render(1.2)
}

/// Chapeau de lampe : plaque de cuivre rivetée avec un petit évent.
fn lamp_top(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| copper(atlas, x, y));
    scene.rect([6.0, 6.0, 122.0, 122.0], 5.0, 3.0, |x, y, _| {
        copper(atlas, x, y).map(|c| c * 1.06)
    });
    scene.rect([40.0, 40.0, 88.0, 88.0], 5.0, -4.0, |x, y, d| {
        iron(atlas, x, y, [60.0, 64.0, 68.0]).map(|c| c * (0.6 + 0.4 * smooth(d / 8.0)))
    });
    rivets(
        &mut scene,
        atlas,
        &[[14.0, 14.0], [114.0, 14.0], [14.0, 114.0], [114.0, 114.0]],
        4.0,
    );
    scene.render(1.0)
}

/// Chant d'un composant : tôle d'acier avec un filet de cuivre.
fn logic_side(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = steel_scene(atlas, [104.0, 112.0, 118.0]);
    scene.rect([0.0, 22.0, 128.0, 34.0], 2.5, 3.5, |x, y, _| {
        copper(atlas, x, y)
    });
    scene.rect([0.0, 94.0, 128.0, 100.0], 2.0, -2.0, |x, y, _| {
        iron(atlas, x, y, [70.0, 76.0, 80.0])
    });
    scene.render(1.0)
}

/// Câble vu de côté : gaine sombre et brins de cuivre torsadés en biais.
fn cable_side(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| iron(atlas, x, y, [34.0, 42.0, 66.0]));
    for k in -4..12 {
        let c = k as f32 * 16.0;
        scene.shape(
            move |x, y| 5.0 - ((x - y) - c).abs() * 0.5_f32.sqrt() * 1.0,
            4.0,
            4.0,
            move |x, y, d| copper(atlas, x, y).map(|v| v * (0.7 + 0.3 * smooth(d / 4.0))),
        );
    }
    scene.render(1.1)
}

fn cable(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| iron(atlas, x, y, [38.0, 46.0, 72.0]));
    for horizontal in [true, false] {
        let r = if horizontal {
            [0.0, 44.0, 128.0, 84.0]
        } else {
            [44.0, 0.0, 84.0, 128.0]
        };
        scene.rect(r, 20.0, 10.0, move |x, y, d| {
            // Brins torsadés : des rayures obliques sur la gaine de cuivre.
            let twist = ((if horizontal { x as f32 } else { y as f32 }) * 0.5
                + (if horizontal { y as f32 } else { x as f32 }) * 0.35)
                .sin();
            copper(atlas, x, y).map(|c| c * (0.9 + 0.12 * twist) * (0.7 + 0.3 * smooth(d / 14.0)))
        });
    }
    scene.rect([46.0, 46.0, 82.0, 82.0], 4.0, 5.0, |x, y, _| {
        iron(atlas, x, y, [52.0, 60.0, 92.0])
    });
    rivets(
        &mut scene,
        atlas,
        &[[52.0, 52.0], [76.0, 52.0], [52.0, 76.0], [76.0, 76.0]],
        2.8,
    );
    scene.render(1.1)
}

fn rail(atlas: &Atlas, kind: &str) -> Vec<Pixel> {
    let mut scene = Scene::blank();
    for k in 0..4 {
        let y = 6.0 + k as f32 * 32.0;
        scene.rect([4.0, y, 124.0, y + 16.0], 3.0, 4.0, |x, py, _| {
            oak(atlas, x, py, false, [110.0, 76.0, 44.0], 120)
        });
    }
    match kind {
        "booster_rail" => scene.rect([54.0, 0.0, 74.0, 128.0], 3.0, 3.5, |x, y, _| {
            copper(atlas, x, y)
        }),
        "detector_rail" => scene.rect([48.0, 40.0, 80.0, 88.0], 3.0, 3.0, |x, y, _| {
            iron(atlas, x, y, [96.0, 100.0, 104.0])
        }),
        "activator_rail" => {
            for k in 0..4 {
                let y = 14.0 + k as f32 * 32.0;
                scene.dome([64.0, y], 6.0, 3.0, |_, _, d| {
                    mix([140.0, 20.0, 20.0], [240.0, 70.0, 60.0], d / 6.0)
                });
            }
        }
        _ => {}
    }
    for x0 in [16.0, 98.0] {
        scene.rect([x0, 0.0, x0 + 14.0, 128.0], 4.0, 8.0, |x, y, d| {
            iron(atlas, x, y, [150.0, 154.0, 158.0]).map(|c| c * (0.82 + 0.28 * smooth(d / 6.0)))
        });
    }
    scene.render(1.1)
}

fn fan(atlas: &Atlas, spin: f32, motor: bool) -> Vec<Pixel> {
    let mut scene = steel_scene(atlas, [100.0, 108.0, 112.0]);
    socket(&mut scene, [64.0, 64.0], 44.0);
    if motor {
        scene.shape(
            |x, y| 6.0 - ((x - 64.0).hypot(y - 64.0) - 30.0).abs(),
            3.0,
            4.0,
            |x, y, _| {
                let wind = ((x as f32 * 0.9 + y as f32 * 0.4).sin() * 0.5 + 0.5) * 0.18;
                copper(atlas, x, y).map(|c| c * (0.85 + wind))
            },
        );
        scene.dome([64.0, 64.0], 16.0, 6.0, |x, y, d| {
            iron(atlas, x, y, [120.0, 126.0, 130.0]).map(|c| c * (0.7 + d * 0.025))
        });
    } else {
        for k in 0..6 {
            let base = k as f32 * TAU / 6.0 + spin;
            scene.shape(
                move |x, y| {
                    let (dx, dy) = (x - 64.0, y - 64.0);
                    let r = dx.hypot(dy);
                    let mut da = dy.atan2(dx) - base - r * 0.025;
                    da = (da + PI).rem_euclid(TAU) - PI;
                    (r - 7.0).min(40.0 - r).min((0.30 - da.abs()) * r)
                },
                3.0,
                4.0,
                move |x, y, _| iron(atlas, x, y, [154.0, 160.0, 164.0]),
            );
        }
        scene.dome([64.0, 64.0], 9.0, 5.0, |x, y, d| {
            copper(atlas, x, y).map(|c| c * (0.7 + d * 0.04))
        });
    }
    rivets(
        &mut scene,
        atlas,
        &[[10.0, 10.0], [118.0, 10.0], [10.0, 118.0], [118.0, 118.0]],
        3.6,
    );
    scene.render(1.0)
}

fn control_panel(atlas: &Atlas, glow: bool) -> Vec<Pixel> {
    let mut scene = steel_scene(atlas, [96.0, 106.0, 112.0]);
    scene.rect([16.0, 16.0, 112.0, 62.0], 5.0, -5.0, |x, y, d| {
        let n = noise(x as f32, y as f32, 16, 33);
        let lit = if glow { 1.0 } else { 0.65 };
        mix(
            [20.0, 40.0, 40.0],
            [60.0, 150.0, 130.0],
            (smooth(d / 14.0) * 0.4 + n * 0.5) * lit,
        )
    });
    for k in 0..5 {
        let (x, y) = (26.0 + k as f32 * 16.0, 46.0);
        let on = hash(k, 3, 8) > 0.4;
        scene.dome([x, y], 3.5, 2.0, move |_, _, _| {
            if on {
                [120.0, 255.0, 160.0]
            } else {
                [30.0, 70.0, 50.0]
            }
        });
    }
    for k in 0..4 {
        let y = 74.0 + k as f32 * 11.0;
        scene.rect([20.0, y, 108.0, y + 5.0], 1.5, -3.0, |_, _, _| {
            [18.0, 20.0, 22.0]
        });
    }
    rivets(
        &mut scene,
        atlas,
        &[[9.0, 9.0], [119.0, 9.0], [9.0, 119.0], [119.0, 119.0]],
        3.4,
    );
    scene.render(1.0)
}

fn anvil(atlas: &Atlas, top: bool) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| iron(atlas, x, y, [58.0, 62.0, 66.0]));
    if top {
        scene.rect([10.0, 10.0, 118.0, 118.0], 6.0, 4.0, |x, y, _| {
            iron(atlas, x, y, [74.0, 78.0, 82.0])
        });
        scene.rect([30.0, 40.0, 98.0, 88.0], 4.0, 3.0, |x, y, _| {
            iron(atlas, x, y, [88.0, 92.0, 96.0])
        });
    } else {
        for y0 in [10.0, 52.0, 94.0] {
            scene.rect([0.0, y0, 128.0, y0 + 24.0], 6.0, 5.0, |x, y, d| {
                iron(atlas, x, y, [84.0, 88.0, 92.0]).map(|c| c * (0.85 + 0.15 * smooth(d / 8.0)))
            });
        }
    }
    scene.render(1.0)
}

/// Étagère : cadre de bois, fond sombre et rangées de livres aux dos colorés.
fn shelf(atlas: &Atlas, frame: Rgb, seed: u64) -> Vec<Pixel> {
    const SPINES: [Rgb; 8] = [
        [150.0, 40.0, 38.0],
        [44.0, 84.0, 150.0],
        [58.0, 118.0, 62.0],
        [196.0, 148.0, 54.0],
        [112.0, 60.0, 132.0],
        [190.0, 186.0, 168.0],
        [128.0, 78.0, 44.0],
        [42.0, 110.0, 120.0],
    ];
    let mut scene = Scene::new(|x, y| oak(atlas, x, y, true, [34.0, 24.0, 16.0], seed));
    for (y0, y1) in [(10.0f32, 54.0f32), (62.0, 118.0)] {
        let mut x = 11.0;
        let mut k = 0;
        while x < 116.0 {
            let w = 7.0 + hash(k, y0 as usize, seed) * 8.0;
            let h = (y1 - y0) * (0.72 + 0.28 * hash(k, y0 as usize + 1, seed));
            let tone = SPINES[(hash(k, y0 as usize + 2, seed) * 8.0) as usize % 8];
            let x1 = (x + w).min(117.0);
            scene.rect(
                [x, y1 - h, x1, y1],
                2.0,
                4.0 + hash(k, 5, seed) * 2.0,
                move |px, py, d| {
                    let band = ((py as f32 - (y1 - h)) / h * 7.0).fract();
                    let gilt = if band < 0.12 || (0.78..0.88).contains(&band) {
                        0.35
                    } else {
                        0.0
                    };
                    let grain = hash(px, py, seed + 3) * 0.08;
                    mix(tone, [230.0, 200.0, 110.0], gilt)
                        .map(|c| c * (0.9 + grain) * (0.8 + 0.2 * smooth(d / 3.0)))
                },
            );
            x = x1 + 1.0;
            k += 1;
        }
    }
    // Montants, planches et traverses de chêne par-dessus.
    for r in [
        [0.0, 0.0, 128.0, 10.0],
        [0.0, 118.0, 128.0, 128.0],
        [0.0, 0.0, 10.0, 128.0],
        [118.0, 0.0, 128.0, 128.0],
        [0.0, 54.0, 128.0, 62.0],
    ] {
        let vertical = r[2] - r[0] < 20.0;
        scene.rect(r, 2.5, 4.0, move |x, y, _| {
            oak(atlas, x, y, vertical, frame, seed + 9)
        });
    }
    scene.render(1.0)
}

fn shelf_top(atlas: &Atlas, frame: Rgb, seed: u64) -> Vec<Pixel> {
    let mut scene = planks_scene(atlas, true, frame, seed);
    scene.rect([0.0, 0.0, 128.0, 128.0], 6.0, 3.0, move |x, y, d| {
        if d < 6.0 {
            oak(atlas, x, y, false, frame.map(|c| c * 0.8), seed + 1)
        } else {
            oak(atlas, x, y, true, frame, seed + 2)
        }
    });
    scene.render(1.0)
}

fn enchanting_side(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| {
        let n = noise(x as f32, y as f32, 14, 71);
        mix([30.0, 26.0, 42.0], [52.0, 46.0, 70.0], n)
    });
    scene.rect([0.0, 0.0, 128.0, 16.0], 3.0, 4.0, |x, y, _| {
        copper(atlas, x, y).map(|c| c * 1.1)
    });
    scene.rect([0.0, 112.0, 128.0, 128.0], 3.0, 4.0, |x, y, _| {
        copper(atlas, x, y).map(|c| c * 1.1)
    });
    for x in [22.0, 90.0] {
        scene.rect([x, 22.0, x + 16.0, 108.0], 4.0, 5.0, |px, py, _| {
            iron(atlas, px, py, [38.0, 34.0, 52.0])
        });
        for k in 0..4 {
            scene.dome([x + 8.0, 36.0 + k as f32 * 20.0], 3.0, 2.0, |_, _, d| {
                mix([120.0, 60.0, 200.0], [220.0, 160.0, 255.0], d / 3.0)
            });
        }
    }
    scene.render(1.0)
}

fn solar_panel(atlas: &Atlas) -> Vec<Pixel> {
    let mut scene = Scene::new(|x, y| iron(atlas, x, y, [150.0, 156.0, 160.0]));
    for gy in 0..3 {
        for gx in 0..3 {
            let (x0, y0) = (10.0 + gx as f32 * 36.0, 10.0 + gy as f32 * 36.0);
            scene.rect([x0, y0, x0 + 32.0, y0 + 32.0], 3.0, -2.0, move |x, y, d| {
                let sheen = ((x as f32 * 0.3 - y as f32 * 0.2).sin() * 0.5 + 0.5) * 0.25;
                let busbar = ((x as f32 - x0) % 8.0 < 1.0) as u8 as f32 * 0.25;
                mix(
                    [18.0, 38.0, 90.0],
                    [60.0, 98.0, 170.0],
                    sheen + smooth(d / 10.0) * 0.2 + busbar,
                )
            });
        }
    }
    scene.render(1.0)
}

/// Coffres doubles : chaque moitié montre sa part de la serrure, des sangles et des charnières.
fn chest_double(atlas: &Atlas, style: &Chest, left: bool, face: &str) -> Vec<Pixel> {
    let vertical = face != "top";
    let mut scene = if style.wood {
        planks_scene(atlas, vertical, style.body, 60)
    } else {
        plates_scene(atlas, vertical, style.body)
    };
    let strap = style.strap;
    let outer = if left {
        [14.0, 0.0, 30.0, 128.0]
    } else {
        [98.0, 0.0, 114.0, 128.0]
    };
    scene.rect(outer, 2.5, 4.0, move |x, y, _| iron(atlas, x, y, strap));
    if face == "front" {
        scene.rect([0.0, 54.0, 128.0, 72.0], 2.5, 4.0, move |x, y, _| {
            iron(atlas, x, y, strap)
        });
        let lock = style.lock;
        let r = if left {
            [100.0, 44.0, 140.0, 86.0]
        } else {
            [-12.0, 44.0, 28.0, 86.0]
        };
        scene.rect(r, 3.0, 5.0, move |x, y, _| {
            from_pixel(atlas.detail(rgba(lock, 255), Surface::Copper, x, y, 0.3))
        });
        let cx = if left { 128.0 } else { 0.0 };
        scene.dome([cx, 62.0], 5.5, -3.0, |_, _, _| [20.0, 16.0, 14.0]);
    } else if face == "back" {
        let lock = style.lock;
        scene.rect([56.0, 38.0, 72.0, 66.0], 2.5, 4.5, move |x, y, _| {
            from_pixel(atlas.detail(rgba(lock, 255), Surface::Copper, x, y, 0.3))
        });
        scene.dome([64.0, 52.0], 4.5, 3.0, |_, _, d| {
            mix([70.0, 70.0, 72.0], [150.0, 150.0, 154.0], d / 4.5)
        });
    }
    let mut studs = Vec::new();
    for k in 0..5 {
        studs.push([if left { 22.0 } else { 106.0 }, 12.0 + k as f32 * 26.0]);
    }
    rivets(&mut scene, atlas, &studs, 3.0);
    scene.render(1.0)
}

pub(super) fn draw(name: &str, atlas: &Atlas) -> Option<Vec<Pixel>> {
    if let Some((prefix, rest)) = name.split_once("chest_double_") {
        let (side, face) = rest.split_once('_')?;
        if matches!(prefix, "" | "copper_" | "iron_" | "gold_" | "sapphire_")
            && matches!(side, "left" | "right")
        {
            let left = side == "left";
            return match face {
                "front" | "back" | "top" => {
                    Some(chest_double(atlas, &chest_style(prefix), left, face))
                }
                "inside" => super::hardware::draw("chest_inside", atlas),
                _ => None,
            };
        }
        return None;
    }
    Some(match name {
        "piston" => piston(atlas, false, false),
        "piston_on" => piston(atlas, true, false),
        "sticky_piston" => piston(atlas, false, true),
        "sticky_piston_on" => piston(atlas, true, true),
        "piston_head" => piston_head(atlas),
        "piston_side" => piston_side(atlas),
        "tank" => tank(atlas),
        "pipe" => pipe(atlas),
        "cable" => cable(atlas),
        "cable_side" => cable_side(atlas),
        "lamp_top" => lamp_top(atlas),
        "logic_side" => logic_side(atlas),
        "rail" | "booster_rail" | "detector_rail" | "activator_rail" => rail(atlas, name),
        "fan" => fan(atlas, 0.0, false),
        "fan_on" => fan(atlas, 0.5, false),
        "motor" => fan(atlas, 0.0, true),
        "machine_frame" | "storage_controller_side" => {
            control_panel(atlas, name == "storage_controller_side")
        }
        "storage_controller_top" => steel_panel(atlas, [112.0, 122.0, 126.0], false),
        "simple_anvil_side" => anvil(atlas, false),
        "simple_anvil_top" => anvil(atlas, true),
        "enchanting_table_side" => enchanting_side(atlas),
        "solar_panel" => solar_panel(atlas),
        "shelf_oak_side" => shelf(atlas, [150.0, 108.0, 62.0], 11),
        "shelf_amethyst_side" => shelf(atlas, [118.0, 80.0, 146.0], 12),
        "shelf_jade_side" => shelf(atlas, [74.0, 132.0, 100.0], 13),
        "shelf_sapphire_side" => shelf(atlas, [66.0, 96.0, 160.0], 14),
        "shelf_volcanic_side" => shelf(atlas, [84.0, 66.0, 58.0], 15),
        "enchant_library_side" => shelf(atlas, [96.0, 62.0, 110.0], 16),
        "shelf_oak_top" => shelf_top(atlas, [150.0, 108.0, 62.0], 21),
        "shelf_amethyst_top" => shelf_top(atlas, [118.0, 80.0, 146.0], 22),
        "shelf_jade_top" => shelf_top(atlas, [74.0, 132.0, 100.0], 23),
        "shelf_sapphire_top" => shelf_top(atlas, [66.0, 96.0, 160.0], 24),
        "shelf_volcanic_top" => shelf_top(atlas, [84.0, 66.0, 58.0], 25),
        "enchant_library_top" => shelf_top(atlas, [96.0, 62.0, 110.0], 26),
        _ => return None,
    })
}
