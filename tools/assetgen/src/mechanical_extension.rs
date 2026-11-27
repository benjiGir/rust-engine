// Nouveaux organes : mêmes matières que les machines d'origine, outils lisibles par fonction.
fn extension(kind: &str, top: bool, c: &mut Canvas) {
    use Mat::*;
    match kind {
        "drill" => {
            c.frame(Steel);
            if top {
                c.hub();
            } else {
                c.panel([1., 9., 14., 5.], Copper);
                c.polygon(&[(3., 10.), (7., 1.), (9., 1.), (13., 10.)], Iron, 1.2);
                for y in [3., 5.5, 8.] {
                    c.line((5., y + 1.), (11., y - 0.5), 0.8, Steel, 0.65);
                }
                c.panel([4., 10., 8., 2.], Steel);
            }
        }
        "tree_saw" => {
            c.panel([1., 1., 14., 14.], Wood);
            c.frame(Steel);
            if top {
                c.hub();
            } else {
                c.disk(8., 7., 6., Steel, 0.65);
                c.disk(8., 7., 5.4, Iron, 1.2);
                for i in 0..12 {
                    let a = i as f32 * std::f32::consts::TAU / 12.;
                    c.line(
                        (8. + a.cos() * 4.7, 7. + a.sin() * 4.7),
                        (8. + a.cos() * 6.1, 7. + a.sin() * 6.1),
                        0.7,
                        Steel,
                        0.7,
                    );
                }
                c.disk(8., 7., 1.5, Copper, 1.2);
                c.bolt(8., 7.);
            }
        }
        "harvester" => {
            c.frame(Steel);
            c.panel([2., 2., 12., 12.], Wood);
            if top {
                c.hub();
            } else {
                for y in [5., 10.] {
                    c.panel([1., y, 14., 1.5], Copper);
                }
                for x in [3., 6., 9., 12.] {
                    c.line((x, 4.), (x, 13.), 0.8, Iron, 1.3);
                    c.line((x, 12.), (x - 1., 14.), 0.6, Steel, 0.8);
                }
                c.bolt(2., 6.);
                c.bolt(14., 6.);
            }
        }
        "hand" | "arm" => {
            c.panel([1., 1., 14., 14.], Steel);
            if top {
                c.disk(8., 8., 5., Copper, 1.);
                c.hub();
            } else {
                c.panel([6., 0., 4., 16.], Iron);
                c.panel([7., 1., 2., 11.], Copper);
                for y in [4., 11.] {
                    c.panel([4., y, 8., 2.], Steel);
                    c.bolt(8., y + 1.);
                }
                c.line((5., 13.), (3., 16.), 1., Iron, 1.3);
                c.line((11., 13.), (13., 16.), 1., Iron, 1.3);
            }
        }
        "pump" => {
            c.frame(Steel);
            c.panel([2., 2., 12., 12.], Copper);
            if top {
                c.hub();
            } else {
                c.disk(8., 8., 5.5, Steel, 0.8);
                c.disk(8., 8., 4.5, Copper, 1.15);
                for i in 0..4 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_2;
                    c.line(
                        (8., 8.),
                        (8. + a.cos() * 3.5, 8. + a.sin() * 3.5),
                        1.1,
                        Iron,
                        1.15,
                    );
                }
                c.disk(8., 8., 1.3, Steel, 0.9);
                for x in [2., 14.] {
                    c.bolt(x, 8.);
                }
            }
        }
        "steam_engine" => {
            c.frame(Steel);
            if top {
                for x in [3., 10.] {
                    c.panel([x, 2., 3., 12.], Copper);
                    c.bolt(x + 1.5, 4.);
                    c.bolt(x + 1.5, 12.);
                }
            } else {
                c.panel([0., 12., 16., 4.], Steel);
                for x in [3., 10.] {
                    c.panel([x, 5., 3., 8.], Copper);
                    c.rect([x + 1., 1., 1., 6.], Iron, 1.3);
                    c.panel([x - 0.5, 4., 4., 1.5], Steel);
                    c.line((x + 0.7, 6.), (x + 0.7, 11.), 0.3, Copper, 1.6);
                    c.bolt(x + 1.5, 13.5);
                }
            }
        }
        "piston" | "piston_rod" | "piston_head" => {
            if kind == "piston_rod" {
                if top {
                    c.panel([4., 4., 8., 8.], Steel);
                    c.hub();
                } else {
                    c.rect([5., 0., 6., 16.], Iron, 1.3);
                    c.rect([5., 0., 0.8, 16.], Steel, 0.7);
                    c.line((7., 0.), (7., 16.), 0.4, Iron, 1.5);
                    for y in [2., 13.] {
                        c.panel([4., y, 8., 1.], Copper);
                    }
                }
            } else if kind == "piston_head" {
                c.panel([1., 1., 14., 14.], Wood);
                c.frame(Iron);
                for x in [3., 8., 13.] {
                    c.line((x, 2.), (x, 14.), 0.4, Wood, 0.65);
                }
                for x in [2., 14.] {
                    c.bolt(x, 2.);
                    c.bolt(x, 14.);
                }
            } else {
                c.panel([2., 2., 12., 12.], Wood);
                c.frame(Steel);
                if top {
                    c.disk(8., 8., 5., Iron, 1.2);
                    c.hub();
                } else {
                    c.panel([5., 0., 6., 16.], Iron);
                    for y in [2., 7., 12.] {
                        c.panel([4., y, 8., 2.], Copper);
                        c.bolt(8., y + 1.);
                    }
                }
            }
        }
        "bearing" | "windmill" => {
            c.panel([1., 1., 14., 14.], Wood);
            c.frame(Steel);
            c.disk(8., 8., 6., Steel, 0.8);
            c.disk(8., 8., 5., Copper, 1.1);
            if kind == "windmill" {
                c.spokes(Iron, 4);
            } else {
                c.disk(8., 8., 3.8, Iron, 1.2);
            }
            c.hub();
            for i in 0..8 {
                let a = i as f32 * std::f32::consts::FRAC_PI_4;
                c.bolt(8. + a.cos() * 4.6, 8. + a.sin() * 4.6);
            }
        }
        "hinge" | "hinge_open" => {
            c.panel([1., 1., 14., 14.], Steel);
            for x in [1., 10.] {
                c.panel([x, 2., 5., 12.], Iron);
                c.bolt(x + 2., 4.);
                c.bolt(x + 2., 12.);
            }
            c.panel([6., 0., 4., 16.], Copper);
            for y in [1., 6., 11.] {
                c.panel([5.5, y, 5., 3.], Steel);
            }
            if kind == "hinge_open" {
                c.line((2., 8.), (14., 8.), 0.5, Signal, 1.);
            }
        }
        "sail" => {
            c.rect([0., 0., 16., 16.], Linen, 1.);
            for x in [0., 15.] {
                c.rect([x, 0., 1., 16.], Wood, 0.95);
            }
            for y in [0., 15.] {
                c.rect([0., y, 16., 1.], Wood, 0.95);
            }
            c.line((1., 1.), (15., 15.), 0.4, Linen, 0.65);
            for y in [3., 7., 11.] {
                c.line((1., y), (15., y), 0.18, Linen, 0.6);
            }
            for i in 0..14 {
                let t = i as f32 + 1.;
                c.line((t, 1.5), (t, 2.), 0.22, Linen, 0.6);
                c.line((t, 14.), (t, 14.5), 0.22, Linen, 0.6);
            }
        }
        "gantry_beam" => {
            c.panel([4., 0., 8., 16.], Steel);
            if top {
                c.panel([5., 5., 6., 6.], Iron);
                c.hub();
            } else {
                for x in [5., 10.] {
                    c.rect([x, 0., 1., 16.], Iron, 1.3);
                }
                for y in [2., 7., 12.] {
                    c.panel([3., y, 10., 2.], Copper);
                    c.line((4., y), (12., y), 0.3, Iron, 1.3);
                }
            }
        }
        "gantry_carriage" => {
            c.panel([1., 1., 14., 14.], Wood);
            c.frame(Steel);
            for x in [4., 12.] {
                c.panel([x - 1., 1., 2., 14.], Iron);
                c.disk(x, 5., 2., Copper, 1.);
                c.disk(x, 11., 2., Copper, 1.);
            }
            c.panel([6., 4., 4., 8.], Steel);
            c.bolt(8., 6.);
            c.bolt(8., 10.);
        }
        "cart_assembler" => {
            c.rect([0., 0., 16., 16.], Wood, 1.);
            for y in [2., 7., 12.] {
                c.panel([0., y, 16., 2.], Steel);
            }
            for x in [3., 11.] {
                c.panel([x, 0., 2., 16.], Iron);
            }
            c.panel([6., 4., 4., 8.], Copper);
            c.line((7., 6.), (9., 8.), 0.7, Iron, 1.3);
            c.line((9., 8.), (7., 10.), 0.7, Iron, 1.3);
        }
        "applicator" => {
            c.panel([0., 0., 16., 4.], Copper);
            if top {
                c.frame(Steel);
                c.hub();
            } else {
                for x in [1., 12.] {
                    c.panel([x, 3., 3., 10.], Steel);
                    c.bolt(x + 1.5, 4.);
                }
                c.panel([7., 4., 2., 7.], Iron);
                c.panel([5., 10., 6., 2.], Alloy);
                c.panel([6., 12., 4., 2.], Copper);
            }
        }
        "speed_controller" | "programmer" | "programmer_forward" | "programmer_backward" => {
            c.panel([1., 1., 14., 14.], Wood);
            c.frame(Steel);
            c.panel([3., 3., 10., 10.], Copper);
            if top {
                c.hub();
            } else if kind == "speed_controller" {
                c.disk(8., 8., 4., Steel, 0.8);
                c.disk(8., 8., 3.3, Alloy, 1.3);
                for i in 0..7 {
                    let a = std::f32::consts::PI * (0.85 + i as f32 * 0.21);
                    c.line(
                        (8. + a.cos() * 2.5, 8. + a.sin() * 2.5),
                        (8. + a.cos() * 3., 8. + a.sin() * 3.),
                        0.35,
                        Steel,
                        0.7,
                    );
                }
                c.line((8., 8.), (10., 5.7), 0.55, Steel, 0.8);
                c.bolt(8., 8.);
            } else {
                c.panel([4., 4., 8., 8.], Black);
                for y in [5., 8., 11.] {
                    c.rect([5., y, 1., 0.7], Alloy, 1.1);
                }
                let y = if kind == "programmer_forward" {
                    5.
                } else if kind == "programmer_backward" {
                    11.
                } else {
                    8.
                };
                c.rect([7., y, 4., 0.7], Signal, 1.3);
                c.line((8., 6.), (10., 8.), 0.5, Copper, 1.4);
                c.line((10., 8.), (8., 10.), 0.5, Copper, 1.4);
            }
        }
        "assembler" => {
            c.panel([1., 1., 14., 14.], Wood);
            c.frame(Steel);
            if top {
                for x in [3., 7., 11.] {
                    for y in [3., 7., 11.] {
                        c.panel([x, y, 3., 3.], Alloy);
                        c.rect([x + 0.5, y + 0.5, 2., 2.], Wood, 0.8);
                    }
                }
            } else {
                c.panel([4., 4., 8., 8.], Copper);
                c.hub();
                c.panel([1., 12., 14., 2.], Iron);
                c.bolt(2., 13.);
                c.bolt(14., 13.);
            }
        }
        _ => unreachable!("texture mécanique {kind}"),
    }
}
