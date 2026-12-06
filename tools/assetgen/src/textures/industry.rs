//! Les faces et icônes de l’atelier, dessinées à la définition de chaque pack.
use std::path::{Path, PathBuf};

use crate::mechanical_art::{Canvas, Mat::*};

use super::{Image, SIZE};

mod comfort;
mod cuisine;
mod decor;
mod lore;
mod oil;
mod packs;

/// (mod, nom), les faces des blocs.
const BLOCKS: [(&str, &str); 100] = [
    ("decor", "catwalk"),
    ("decor", "catwalk_edge"),
    ("decor", "railing"),
    ("decor", "railing_cap"),
    ("decor", "caged_lamp"),
    ("decor", "caged_lamp_cap"),
    ("decor", "sheet_corrugated"),
    ("decor", "sheet_riveted"),
    ("decor", "sheet_checker"),
    ("decor", "container_red"),
    ("decor", "container_red_doors"),
    ("decor", "container_blue"),
    ("decor", "container_blue_doors"),
    ("decor", "container_green"),
    ("decor", "container_green_doors"),
    ("decor", "container_top"),
    ("decor", "platform_top"),
    ("decor", "platform_edge_top"),
    ("decor", "platform_edge_front"),
    ("decor", "platform_side"),
    ("decor", "bench"),
    ("decor", "bench_top"),
    ("decor", "chair"),
    ("decor", "chair_top"),
    ("decor", "passenger_seat"),
    ("decor", "passenger_seat_top"),
    ("hydrocarbures", "pumpjack"),
    ("hydrocarbures", "pumpjack_top"),
    ("hydrocarbures", "distiller"),
    ("hydrocarbures", "distiller_front"),
    ("hydrocarbures", "distiller_top"),
    ("hydrocarbures", "tar_vat"),
    ("hydrocarbures", "tar_vat_front"),
    ("hydrocarbures", "tar_vat_top"),
    ("hydrocarbures", "fuel_engine"),
    ("hydrocarbures", "fuel_engine_top"),
    ("hydrocarbures", "asphalt"),
    ("mecanique", "brake"),
    ("mecanique", "brake_top"),
    ("mecanique", "brake_on"),
    ("mecanique", "brake_on_top"),
    ("mecanique", "shear_pin"),
    ("mecanique", "shear_pin_top"),
    ("mecanique", "shear_pin_broken"),
    ("mecanique", "shear_pin_broken_top"),
    ("mecanique", "spring"),
    ("mecanique", "spring_top"),
    ("mecanique", "spring_release"),
    ("mecanique", "spring_release_top"),
    ("mecanique", "radio_transmitter"),
    ("mecanique", "radio_transmitter_top"),
    ("mecanique", "radio_receiver"),
    ("mecanique", "radio_receiver_top"),
    ("mecanique", "radio_receiver_on"),
    ("mecanique", "radio_receiver_on_top"),
    ("mecanique", "restock_gauge"),
    ("mecanique", "restock_gauge_top"),
    ("mecanique", "lying_tank"),
    ("mecanique", "lying_tank_end"),
    ("mecanique", "lying_tank_top"),
    ("mecanique", "lying_chest"),
    ("mecanique", "lying_chest_side"),
    ("mecanique", "lying_chest_top"),
    ("mecanique", "lying_chest_inside"),
    ("cuisine", "kitchen_board"),
    ("cuisine", "kitchen_board_top"),
    ("cuisine", "kitchen_pot"),
    ("cuisine", "kitchen_pot_top"),
    ("cuisine", "kitchen_pot_bottom"),
    ("cuisine", "kitchen_slicer"),
    ("cuisine", "kitchen_slicer_top"),
    ("cuisine", "kitchen_slicer_blade"),
    ("savoir", "lore_siphon"),
    ("savoir", "lore_siphon_top"),
    ("savoir", "lore_grinder"),
    ("savoir", "lore_grinder_top"),
    ("savoir", "lore_grinder_end"),
    ("savoir", "lore_enchanter"),
    ("savoir", "lore_enchanter_top"),
    ("savoir", "lore_enchanter_bottom"),
    ("savoir", "lore_press"),
    ("savoir", "lore_press_top"),
    ("mecanique", "sprinkler"),
    ("mecanique", "sprinkler_bottom"),
    ("mecanique", "derrick"),
    ("mecanique", "derrick_top"),
    ("courant", "dynamo"),
    ("courant", "dynamo_end"),
    ("courant", "dynamo_top"),
    ("courant", "insulator"),
    ("courant", "insulator_top"),
    ("courant", "wire_strand"),
    ("courant", "accumulator"),
    ("courant", "accumulator_top"),
    ("courant", "coil"),
    ("courant", "coil_top"),
    ("courant", "coil_bottom"),
    ("courant", "mill"),
    ("courant", "mill_top"),
    ("courant", "mill_end"),
];
/// (mod, nom), les icônes d'objets.
const ITEMS: [(&str, &str); 32] = [
    ("hydrocarbures", "seal"),
    ("hydrocarbures", "bitumen"),
    ("cuisine", "knife"),
    ("cuisine", "flour"),
    ("cuisine", "shredded_cabbage"),
    ("cuisine", "diced_carrot"),
    ("cuisine", "diced_potato"),
    ("cuisine", "minced_meat"),
    ("cuisine", "fish_fillet"),
    ("cuisine", "sliced_mushroom"),
    ("cuisine", "sliced_fruit"),
    ("cuisine", "vegetable_soup"),
    ("cuisine", "mushroom_soup"),
    ("cuisine", "meat_stew"),
    ("cuisine", "fish_soup"),
    ("cuisine", "nut_porridge"),
    ("cuisine", "barley_pot"),
    ("cuisine", "berry_compote"),
    ("cuisine", "fruit_compote"),
    ("cuisine", "red_broth"),
    ("cuisine", "stuffed_cabbage"),
    ("cuisine", "mash"),
    ("cuisine", "dumplings"),
    ("cuisine", "fish_and_potatoes"),
    ("cuisine", "salad"),
    ("cuisine", "meat_pie"),
    ("cuisine", "fruit_pie"),
    ("mecanique", "probe"),
    ("mecanique", "drill_bit"),
    ("courant", "wire"),
    ("courant", "rod"),
    ("courant", "electric_drill"),
];

pub(crate) fn contains(namespace: &str, kind: &str, name: &str) -> bool {
    let catalog: &[_] = if kind == "items" { &ITEMS } else { &BLOCKS };
    catalog.contains(&(namespace, name))
}

fn block(name: &str, side: usize) -> Option<Canvas> {
    let material = match name {
        "derrick" | "mill" | "mill_end" => GreenEnamel,
        "dynamo" | "dynamo_end" | "accumulator" | "coil_top" => Enamel,
        "sprinkler" | "sprinkler_bottom" | "coil_bottom" => Brass,
        "insulator" | "insulator_top" => Linen,
        "wire_strand" => Uniform,
        _ => CastIron,
    };
    let mut c = Canvas::new(side, material);
    match name {
        "derrick" => {
            for y in [0., 2., 13., 15.] {
                c.rect([0., y, 16., 1.], CastIron, 0.9);
            }
            c.panel([0.8, 2., 2.5, 12.], Iron);
            c.panel([12.7, 2., 2.5, 12.], Iron);
            c.panel([5.6, 2., 4.8, 12.], Steel);
            c.rect([6.7, 2.2, 0.6, 11.6], Steel, 1.2);
            for y in [3., 6., 9., 12.] {
                c.line((6., y + 0.7), (10., y - 0.5), 0.55, CastIron, 0.8);
            }
            for x in [2., 14.] {
                for y in [3.3, 12.8] {
                    c.bolt(x, y);
                }
            }
        }
        "derrick_top" => {
            c.panel([1., 1., 14., 14.], GreenEnamel);
            c.disk(8., 8., 4.1, Iron, 0.85);
            c.disk(8., 8., 3.1, Brass, 1.05);
            c.disk(8., 8., 1.5, Steel, 0.95);
            for (x, y) in [(2.5, 2.5), (13.5, 2.5), (2.5, 13.5), (13.5, 13.5)] {
                c.bolt(x, y);
            }
        }
        "sprinkler" => {
            c.panel([5.5, 0., 5., 5.], Iron);
            for y in [1.1, 2.8, 4.5, 8.7, 10.1] {
                c.rect([1., y, 14., 0.48], Oxide, 0.86);
                c.rect([1., y + 0.45, 14., 0.26], Brass, 1.25);
            }
            c.panel([4., 6., 8., 2.4], Copper);
            for x in [3., 8., 13.] {
                c.bolt(x, 10.);
            }
        }
        "sprinkler_bottom" => {
            c.disk(8., 8., 5., Oxide, 0.85);
            c.disk(8., 8., 4.1, Brass, 1.18);
            c.disk(8., 8., 1.1, Copper, 0.8);
            for angle in 0..8 {
                let (y, x) = (angle as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                c.disk(8. + 2.9 * x, 8. + 2.9 * y, 0.52, Black, 0.8);
            }
        }
        "dynamo" => {
            c.panel([1.5, 2.1, 13., 11.3], CastIron);
            c.panel([4., 4.3, 8., 7.4], Black);
            for i in 0..7 {
                let x = 4.3 + i as f32 * 1.1;
                c.rect([x, 4.6, 0.83, 6.8], Copper, 0.92);
                c.rect([x, 4.9, 0.25, 5.9], Copper, 1.22);
            }
            for x in [3., 13.] {
                c.rect([x - 0.5, 3.5, 1., 9.], Enamel, 1.07);
                c.bolt(x, 3.7);
                c.bolt(x, 12.3);
            }
            c.rect([0., 13.4, 16., 2.6], Iron, 0.85);
        }
        "dynamo_end" => {
            c.panel([2., 2.2, 12., 11.6], CastIron);
            c.disk(8., 8., 5.1, Enamel, 1.16);
            c.disk(8., 8., 4.25, Iron, 0.8);
            c.disk(8., 8., 3.32, Brass, 0.94);
            c.disk(8., 8., 2.65, CastIron, 0.82);
            c.panel([6.05, 6.05, 3.9, 3.9], Steel);
            c.bolt(8., 8.);
            for (x, y) in [(4.3, 4.2), (11.7, 4.2), (4.3, 11.8), (11.7, 11.8)] {
                c.bolt(x, y);
            }
        }
        "dynamo_top" => {
            c.panel([2.1, 2.1, 11.8, 11.8], Enamel);
            for x in [3.5, 5., 11., 12.5] {
                c.line((x, 5.), (x, 11.), 0.56, Black, 0.9);
            }
            c.panel([6., 6., 4., 4.], Brass);
            c.bolt(8., 8.);
        }
        "insulator" => {
            c.rect([0., 7.1, 16., 2.6], CastIron, 0.92);
            c.rect([0., 7.5, 16., 0.7], Brass, 0.92);
            for y in [4.1, 10.8, 13.9] {
                c.rect([0., y, 16., 0.68], Iron, 0.75);
                c.rect([0., y + 0.72, 16., 0.42], Linen, 1.12);
            }
            c.rect([0., 14.5, 16., 1.5], Iron, 0.82);
        }
        "insulator_top" => {
            c.disk(8., 8., 3.5, Iron, 0.88);
            c.disk(8., 8., 2.5, Linen, 1.13);
            c.disk(8., 8., 1.25, Brass, 1.12);
        }
        "wire_strand" => {
            for y in [-16., -12., -8., -4., 0., 4., 8., 12., 16.] {
                c.line((0., y), (16., y + 8.), 1.5, Steel, 0.36);
                c.line((0., y + 0.8), (16., y + 8.8), 0.48, Copper, 0.58);
            }
        }
        "accumulator" => {
            c.panel([0.8, 0.9, 14.4, 14.2], CastIron);
            c.panel([1.8, 2.1, 12.4, 11.8], Enamel);
            c.panel([3.2, 3.2, 9.6, 3.1], Brass);
            c.rect([3.65, 3.75, 8.7, 1.95], Black, 0.84);
            for x in [3., 6.4, 9.8] {
                c.panel([x, 7.6, 3.2, 4.8], GreenEnamel);
                c.rect([x + 0.5, 8.3, 0.54, 2.9], Steel, 0.75);
            }
            c.bolt(2.2, 2.6);
            c.bolt(13.8, 13.4);
        }
        "accumulator_top" => {
            c.panel([1., 1., 14., 14.], Enamel);
            for (x, ring) in [(4.5, Red), (11.5, Black)] {
                c.disk(x, 8., 2.9, Iron, 0.82);
                c.disk(x, 8., 2.25, ring, 0.75);
                c.disk(x, 8., 1.43, Brass, 1.06);
                c.bolt(x, 8.);
            }
            c.line((3.7, 11.7), (5.3, 11.7), 0.48, Linen, 0.9);
            c.line((4.5, 10.9), (4.5, 12.5), 0.48, Linen, 0.9);
            c.line((10.7, 11.7), (12.3, 11.7), 0.48, Linen, 0.9);
        }
        "coil" => {
            c.rect([0., 4., 16., 8.], CastIron, 1.);
            for i in 0..12 {
                let y = 4.1 + i as f32 * 0.61;
                c.line(
                    (0., y + 0.55),
                    (16., y),
                    0.43,
                    Copper,
                    0.92 + (i % 3) as f32 * 0.1,
                );
            }
            c.rect([0., 0., 16., 3.4], Enamel, 0.88);
            c.rect([0., 12.2, 16., 3.8], Brass, 0.86);
            c.rect([0., 13.1, 16., 0.65], Copper, 1.12);
        }
        "coil_top" => {
            c.panel([2., 2., 12., 12.], CastIron);
            c.panel([4., 4., 8., 8.], Enamel);
            for (x, y) in [(3.3, 3.3), (12.7, 3.3), (3.3, 12.7), (12.7, 12.7)] {
                c.bolt(x, y);
            }
        }
        "coil_bottom" => {
            c.disk(8., 8., 4.9, Iron, 0.84);
            c.disk(8., 8., 3.8, Linen, 1.06);
            c.disk(8., 8., 2.48, Copper, 1.12);
            c.disk(8., 8., 1.19, Steel, 1.2);
            for x in [4.5, 11.5] {
                c.bolt(x, 8.);
            }
        }
        "mill" | "mill_top" => {
            c.panel([0., 0., 16., 16.], CastIron);
            c.panel([4., 2., 8., 12.], Steel);
            for y in [2.4, 4.2, 6.3, 8.5, 10.8, 13.] {
                c.line((4., y + 0.3), (12., y), 0.48, Steel, 1.19);
                c.line((4., y + 0.7), (12., y + 0.4), 0.28, Iron, 0.66);
            }
            for x in [1.4, 13.1] {
                c.panel([x, 1., 1.5, 14.], GreenEnamel);
                c.bolt(x + 0.7, 3.);
                c.bolt(x + 0.7, 12.);
            }
        }
        "mill_end" => {
            c.panel([2., 1.5, 12., 13.], GreenEnamel);
            for y in [4.8, 10.2] {
                c.disk(8., y, 2.8, CastIron, 0.84);
                c.disk(8., y, 2.15, Brass, 0.86);
                c.disk(8., y, 1.3, Iron, 1.05);
                c.bolt(8., y);
            }
        }
        _ => return None,
    }
    Some(c)
}

fn item(name: &str, side: usize) -> Option<Canvas> {
    let mut c = Canvas::transparent(side);
    match name {
        "probe" => {
            c.polygon(
                &[(1., 15.), (2.2, 11.8), (8.4, 5.6), (10.4, 7.8), (4.2, 14.)],
                CastIron,
                0.95,
            );
            c.line((2.1, 14.), (8.3, 7.8), 0.95, Steel, 1.13);
            c.line((4.2, 11.8), (7.5, 8.7), 1.85, GreenEnamel, 0.95);
            c.disk(10.6, 5.3, 4.7, CastIron, 0.92);
            c.disk(10.6, 5.3, 3.92, Brass, 1.12);
            c.disk(10.6, 5.3, 3.08, Linen, 1.08);
            for x in [8.9, 10.6, 12.3] {
                c.disk(x, 3.8, 0.41, Iron, 0.71);
            }
            c.line((10.6, 5.7), (12.1, 4.25), 0.63, Red, 0.88);
            c.disk(10.6, 5.7, 0.55, Black, 1.);
        }
        "drill_bit" => {
            c.panel([5.4, 0.8, 5.2, 5.8], Steel);
            c.panel([3.6, 5., 8.8, 3.7], CastIron);
            for (x, y) in [(4.5, 10.5), (11.5, 10.5), (8., 12.1)] {
                c.disk(x, y, 3.35, CastIron, 0.88);
                c.disk(x, y, 2.7, Steel, 0.98);
                for i in 0..6 {
                    let (dy, dx) = (i as f32 * std::f32::consts::TAU / 6.).sin_cos();
                    c.disk(x + 2.15 * dx, y + 2.15 * dy, 0.67, Alloy, 1.16);
                }
                c.disk(x, y, 0.83, Iron, 0.72);
            }
        }
        "wire" => {
            c.line((11.3, 10.3), (15.2, 13.5), 1.75, CastIron, 0.9);
            c.line((14.6, 13.), (15.4, 13.65), 1., Copper, 1.12);
            for (r, shade) in [(6., 0.83), (5.15, 1.13), (4.29, 0.8), (3.4, 1.19)] {
                c.paint(Copper, shade, |x, y| {
                    let d = ((x - 7.5).powi(2) + (y - 7.5).powi(2)).sqrt();
                    (d - r).abs() <= 0.51
                });
            }
            c.line((4.1, 4.4), (5.8, 6.45), 1.28, Brass, 1.);
        }
        "rod" => {
            for (x, y) in [(0.8, 0.1), (3.6, 2.1)] {
                let a = (x + 1.1, y + 12.2);
                let b = (x + 9.7, y + 1.1);
                c.line(a, b, 2.7, CastIron, 0.84);
                c.line((a.0 + 0.44, a.1), (b.0 + 0.39, b.1), 1.13, Steel, 1.12);
                c.disk(b.0, b.1, 1.24, Iron, 1.07);
                c.disk(b.0, b.1, 0.58, Steel, 1.19);
            }
        }
        "electric_drill" => {
            c.polygon(
                &[(3.7, 7.1), (8.9, 8.), (7.3, 13.2), (3., 13.2)],
                CastIron,
                0.96,
            );
            c.panel([2., 12.1, 6.6, 2.5], Enamel);
            c.panel([1., 3.8, 9.7, 5.85], GreenEnamel);
            c.panel([1.7, 4.7, 4.9, 3.7], CastIron);
            for x in [2.6, 3.7, 4.8] {
                c.line((x, 5.15), (x, 7.7), 0.49, Copper, 1.17);
            }
            c.bolt(8.95, 6.5);
            c.panel([10.3, 5.1, 2.8, 3.2], Iron);
            c.polygon(&[(12.6, 5.85), (15.9, 6.67), (12.6, 7.5)], Steel, 1.12);
        }
        _ => return None,
    }
    Some(c)
}

pub(crate) fn draw(name: &str, side: usize, is_item: bool) -> Option<Vec<[u8; 4]>> {
    let canvas = if let Some(c) = cuisine::draw(name, side, is_item) {
        Some(c)
    } else if let Some(c) = (!is_item).then(|| comfort::draw(name, side)).flatten() {
        Some(c)
    } else if let Some(c) = (!is_item).then(|| decor::draw(name, side)).flatten() {
        Some(c)
    } else if let Some(c) = oil::draw(name, side, is_item) {
        Some(c)
    } else if !is_item && name.starts_with("lore_") {
        lore::draw(name, side)
    } else if matches!(side, 32 | 64) {
        packs::draw(name, side, is_item)
    } else if is_item {
        item(name, side)
    } else {
        block(name, side)
    };
    canvas.map(|c| c.pixels)
}

pub(super) fn generate(root: &Path) -> Vec<(PathBuf, Image)> {
    BLOCKS
        .into_iter()
        .map(|(id, name)| (id, name, "textures"))
        .chain(ITEMS.into_iter().map(|(id, name)| (id, name, "items")))
        .map(|(id, name, kind)| {
            let pixels = draw(name, SIZE, kind == "items")
                .expect("face déclarée")
                .try_into()
                .expect("16 × 16");
            (
                root.join(format!("mods/{id}/{kind}/{name}.png")),
                Image { pixels },
            )
        })
        .collect()
}
