//! Mécanique : dessins natifs et faces dédiées, à partir de matières originales.
//! L'atlas source a été créé pour ce projet ; aucun pixel de Create n'est utilisé.
use std::{io::Cursor, sync::LazyLock};
type Pixel = [u8; 4];

pub const BLOCKS: &[&str] = &[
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
    "drill",
    "tree_saw",
    "harvester",
    "hand",
    "pump",
    "steam_engine",
    "piston",
    "piston_rod",
    "piston_head",
    "bearing",
    "hinge",
    "hinge_open",
    "windmill",
    "sail",
    "gantry_beam",
    "gantry_carriage",
    "cart_assembler",
    "station",
    "semaphore",
    "packer",
    "unpacker",
    "stockkeeper",
    "order_desk",
    "drawing_table",
    "builder",
    "builder_panel",
    "track_tie",
    "track_rail",
    "bogie",
    "bogie_wheel",
    "railyard",
    "train_controls",
    "halt",
    "signal",
    "signal_stop",
    "dock_loader",
    "dock_unloader",
    "whistle",
    "chimney",
    "buffer_stop",
    "buffer",
    "sliding_door",
    "applicator",
    "speed_controller",
    "programmer",
    "programmer_forward",
    "programmer_backward",
    "assembler",
    "arm",
];
pub const FRONTS: &[&str] = &[
    "gearbox",
    "clutch",
    "clutch_off",
    "reverser",
    "reverser_on",
    "press",
    "saw",
    "mixer",
    "hearth",
    "hearth_lit",
    "fan",
    "crusher",
];
pub const ITEMS: &[&str] = &[
    "wrench",
    "iron_plate",
    "copper_plate",
    "tinplate",
    "iron_grit",
    "copper_grit",
    "tin_grit",
    "peg",
    "nickel_silver",
    "nickel_silver_plate",
    "mechanism_blank",
    "mechanism_pressed",
    "mechanism_fitted",
    "precision_mechanism",
    "route",
    "parcel",
    "template",
    "drawbar",
    "timetable",
];
pub fn texture_names() -> Vec<String> {
    BLOCKS
        .iter()
        .flat_map(|n| [n.to_string(), format!("{n}_top")])
        .collect()
}

struct Atlas {
    width: usize,
    height: usize,
    data: Vec<Pixel>,
}
static ATLAS: LazyLock<Atlas> = LazyLock::new(|| {
    let mut decoder = png::Decoder::new(Cursor::new(include_bytes!(
        "../art/mecanique-materials.png"
    )));
    decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
    let mut reader = decoder.read_info().expect("atlas original de Mécanique");
    let mut bytes = vec![0; reader.output_buffer_size().unwrap()];
    let info = reader.next_frame(&mut bytes).unwrap();
    let channels = if info.color_type == png::ColorType::Rgba {
        4
    } else {
        3
    };
    assert!(matches!(
        info.color_type,
        png::ColorType::Rgba | png::ColorType::Rgb
    ));
    let data = bytes[..info.buffer_size()]
        .chunks_exact(channels)
        .map(|p| [p[0], p[1], p[2], 255])
        .collect();
    Atlas {
        width: info.width as usize,
        height: info.height as usize,
        data,
    }
});
#[derive(Clone, Copy)]
enum Mat {
    Iron,
    Steel,
    Copper,
    Wood,
    Belt,
    Stone,
    Black,
    Hot,
    Signal,
    Linen,
    Alloy,
    /// Les deux feux d'un signal.
    Green,
    Red,
}
fn material(mat: Mat, x: f32, y: f32, side: usize, shade: f32) -> Pixel {
    if matches!(
        mat,
        Mat::Black | Mat::Hot | Mat::Signal | Mat::Green | Mat::Red
    ) {
        let c = match mat {
            Mat::Black => [20., 26., 27.],
            Mat::Hot => [255., 127., 27.],
            Mat::Green => [92., 214., 96.],
            Mat::Red => [226., 56., 42.],
            _ => [222., 175., 72.],
        };
        return [
            (c[0] * shade).min(255.) as u8,
            (c[1] * shade).min(255.) as u8,
            (c[2] * shade).min(255.) as u8,
            255,
        ];
    }
    let atlas = &*ATLAS;
    let (col, row) = match mat {
        Mat::Copper => (1, 0),
        Mat::Wood => (0, 1),
        Mat::Belt | Mat::Linen => (1, 1),
        _ => (0, 0),
    };
    let (w, h) = (atlas.width / 2, atlas.height / 2);
    let samples = ((w / side) / 2).clamp(1, 8);
    let mut sum = [0.; 3];
    for sy in 0..samples {
        for sx in 0..samples {
            let u = (x / 16. + (sx as f32 + 0.5) / samples as f32 / side as f32).rem_euclid(1.);
            let v = (y / 16. + (sy as f32 + 0.5) / samples as f32 / side as f32).rem_euclid(1.);
            let p = atlas.data[(col * w + (u * w as f32) as usize).min(atlas.width - 1)
                + (row * h + (v * h as f32) as usize).min(atlas.height - 1) * atlas.width];
            for c in 0..3 {
                sum[c] += p[c] as f32 / (samples * samples) as f32;
            }
        }
    }
    let rgb = match mat {
        Mat::Iron => [sum[0] * 0.8 + 85., sum[1] * 0.75 + 84., sum[2] * 0.7 + 82.],
        Mat::Steel => [sum[0] * 1.05 + 14., sum[1] + 12., sum[2] * 0.95 + 12.],
        Mat::Copper => [sum[0] * 0.95 + 14., sum[1] * 1.12 + 12., sum[2] * 0.9 + 7.],
        Mat::Wood => [sum[0] * 0.82, sum[1] * 0.95 + 6., sum[2] * 1.05 + 7.],
        Mat::Stone => {
            let g = (sum[0] + sum[1] + sum[2]) / 3.;
            [g + 79., g + 76., g + 67.]
        }
        Mat::Belt => sum.map(|v| v * 0.8),
        Mat::Linen => {
            let g = (sum[0] + sum[1] + sum[2]) / 3.;
            [164. + g * 0.6, 151. + g * 0.6, 117. + g * 0.55]
        }
        Mat::Alloy => [
            sum[0] * 0.7 + 117.,
            sum[1] * 0.65 + 103.,
            sum[2] * 0.6 + 71.,
        ],
        _ => unreachable!(),
    };
    let rgb = rgb.map(|v| (v * shade).clamp(0., 255.) as u8);
    [rgb[0], rgb[1], rgb[2], 255]
}
struct Canvas {
    side: usize,
    pixels: Vec<Pixel>,
}
impl Canvas {
    fn new(side: usize, mat: Mat) -> Self {
        let mut c = Self {
            side,
            pixels: vec![[0; 4]; side * side],
        };
        c.rect([0., 0., 16., 16.], mat, 1.);
        c
    }
    fn transparent(side: usize) -> Self {
        Self {
            side,
            pixels: vec![[0; 4]; side * side],
        }
    }
    fn paint(&mut self, mat: Mat, shade: f32, inside: impl Fn(f32, f32) -> bool) {
        for y in 0..self.side {
            for x in 0..self.side {
                let u = (x as f32 + 0.5) * 16. / self.side as f32;
                let v = (y as f32 + 0.5) * 16. / self.side as f32;
                if inside(u, v) {
                    self.pixels[x + y * self.side] = material(mat, u, v, self.side, shade);
                }
            }
        }
    }
    fn rect(&mut self, r: [f32; 4], mat: Mat, s: f32) {
        self.paint(mat, s, |x, y| {
            x >= r[0] && x < r[0] + r[2] && y >= r[1] && y < r[1] + r[3]
        });
    }
    fn disk(&mut self, x: f32, y: f32, r: f32, mat: Mat, s: f32) {
        self.paint(mat, s, |u, v| (u - x).hypot(v - y) <= r);
    }
    fn line(&mut self, a: (f32, f32), b: (f32, f32), width: f32, mat: Mat, s: f32) {
        self.paint(mat, s, |x, y| {
            let dx = b.0 - a.0;
            let dy = b.1 - a.1;
            let t =
                (((x - a.0) * dx + (y - a.1) * dy) / (dx * dx + dy * dy).max(0.001)).clamp(0., 1.);
            (x - a.0 - dx * t).hypot(y - a.1 - dy * t) <= width * 0.5
        });
    }
    fn panel(&mut self, r: [f32; 4], mat: Mat) {
        self.rect(r, Mat::Black, 1.);
        self.rect([r[0] + 0.4, r[1] + 0.4, r[2] - 0.8, r[3] - 0.8], mat, 1.);
        self.rect([r[0] + 0.4, r[1] + 0.4, r[2] - 0.8, 0.35], mat, 1.35);
        self.rect([r[0] + 0.4, r[1] + 0.4, 0.35, r[3] - 0.8], mat, 1.18);
        self.rect([r[0] + 0.4, r[1] + r[3] - 0.7, r[2] - 0.8, 0.3], mat, 0.6);
    }
    fn bolt(&mut self, x: f32, y: f32) {
        self.disk(x, y, 0.55, Mat::Black, 1.);
        self.disk(x - 0.08, y - 0.10, 0.37, Mat::Iron, 1.20);
        if self.side >= 32 {
            self.line(
                (x - 0.18, y + 0.12),
                (x + 0.16, y - 0.16),
                0.14,
                Mat::Steel,
                0.65,
            );
        }
    }
    fn frame(&mut self, mat: Mat) {
        for r in [
            [0., 0., 16., 1.5],
            [0., 14.5, 16., 1.5],
            [0., 1.5, 1.5, 13.],
            [14.5, 1.5, 1.5, 13.],
        ] {
            self.panel(r, mat);
        }
        for (x, y) in [(0.8, 0.8), (15.2, 0.8), (0.8, 15.2), (15.2, 15.2)] {
            self.bolt(x, y);
        }
    }
    fn spokes(&mut self, mat: Mat, count: usize) {
        for i in 0..count {
            let a = i as f32 * std::f32::consts::TAU / count as f32;
            self.line(
                (8. + a.cos() * 2., 8. + a.sin() * 2.),
                (8. + a.cos() * 5.8, 8. + a.sin() * 5.8),
                0.9,
                mat,
                0.85,
            );
        }
    }
    fn hub(&mut self) {
        self.disk(8., 8., 2.15, Mat::Black, 1.);
        self.disk(8., 8., 1.8, Mat::Iron, 1.15);
        self.disk(8., 8., 0.8, Mat::Steel, 0.85);
        self.rect([7.75, 6.5, 0.5, 1.5], Mat::Black, 0.8);
    }
    fn polygon(&mut self, pts: &[(f32, f32)], mat: Mat, s: f32) {
        self.paint(mat, s, |x, y| {
            let mut inside = false;
            let mut j = pts.len() - 1;
            for i in 0..pts.len() {
                let (a, b) = (pts[i], pts[j]);
                if (a.1 > y) != (b.1 > y) && x < (b.0 - a.0) * (y - a.1) / (b.1 - a.1) + a.0 {
                    inside = !inside;
                }
                j = i;
            }
            inside
        });
    }
}
fn surface(kind: &str, face: &str, side: usize) -> Vec<Pixel> {
    use Mat::*;
    let top = face == "top";
    let front = !top && FRONTS.contains(&kind);
    let base = match kind {
        "gear" | "large_gear" | "water_wheel" => Wood,
        "belt" => Belt,
        "millstone" => Stone,
        "basin" | "chute" | "shaft" | "saw" => Iron,
        "funnel" | "tube" => Copper,
        "depot" | "piston_head" | "packer" | "unpacker" | "stockkeeper" | "order_desk"
        | "drawing_table" | "track_tie" => Wood,
        "track_rail" | "bogie_wheel" => Iron,
        "sail" => Linen,
        "piston_rod" | "gantry_beam" => Iron,
        "steam_engine" | "pump" => Copper,
        _ => Steel,
    };
    let mut c = Canvas::new(side, base);
    match kind {
        "shaft" => {
            if top {
                c.rect([5., 5., 6., 6.], Steel, 0.75);
                c.rect([6., 6., 4., 4.], Iron, 1.35);
                c.rect([7.4, 6., 0.6, 4.], Steel, 0.9);
            } else {
                c.rect([6., 0., 4., 16.], Iron, 1.15);
                c.rect([6., 0., 0.5, 16.], Steel, 0.8);
                c.rect([9.2, 0., 0.8, 16.], Steel, 0.6);
                for y in [1.5, 13.5] {
                    c.panel([5., y, 6., 1.], Steel);
                }
                c.line((7., 3.), (7., 11.), 0.2, Iron, 1.5);
            }
        }
        "gear" | "large_gear" => {
            if top {
                c.disk(8., 8., 8.4, Iron, 0.88);
                c.disk(8., 8., 6.95, Copper, 1.22);
                c.disk(8., 8., 6.0, Wood, 1.08);
                if kind == "large_gear" {
                    c.spokes(Iron, 4);
                }
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    let radius = if kind == "large_gear" { 6.15 } else { 3.8 };
                    c.bolt(8. + a.cos() * radius, 8. + a.sin() * radius);
                }
                c.hub();
            } else {
                for y in [6., 9.2] {
                    c.rect([0., y, 16., 0.7], Copper, 0.95);
                }
                c.rect([6., 0., 4., 6.], Iron, 1.1);
                c.rect([6., 10., 4., 6.], Iron, 1.1);
            }
        }
        "water_wheel" => {
            if top {
                c.disk(8., 8., 8.4, Wood, 0.94);
                c.disk(8., 8., 7.2, Iron, 0.88);
                c.disk(8., 8., 6.75, Copper, 1.1);
                c.disk(8., 8., 6.15, Wood, 1.16);
                c.spokes(Wood, 12);
                for i in 0..12 {
                    let a = i as f32 * std::f32::consts::TAU / 12.;
                    c.bolt(8. + a.cos() * 6.65, 8. + a.sin() * 6.65);
                }
                c.hub();
            } else {
                for x in [1., 4., 7., 10., 13.] {
                    c.line((x, 0.), (x, 16.), 0.25, Black, 0.85);
                }
                for y in [3., 11.5] {
                    c.panel([0., y, 16., 1.3], Steel);
                    for x in [2., 7., 13.] {
                        c.bolt(x, y + 0.6);
                    }
                }
            }
        }
        "gearbox" | "clutch" | "clutch_off" | "reverser" | "reverser_on" => {
            c.panel([2., 2., 12., 12.], Wood);
            c.frame(Steel);
            c.panel([4., 4., 8., 8.], Steel);
            if top {
                c.hub();
            } else {
                c.disk(8., 8., 3.1, Black, 1.);
                c.disk(8., 8., 2.7, Copper, 1.);
                c.disk(8., 8., 1.8, Iron, 1.15);
                if front {
                    for (x, y) in [(3., 3.), (13., 3.), (3., 13.), (13., 13.)] {
                        c.bolt(x, y);
                    }
                    if kind.starts_with("clutch") {
                        let gap = if kind.ends_with("off") { 2.0 } else { 0.8 };
                        c.rect([5., 8. - gap - 0.6, 6., 0.9], Copper, 1.25);
                        c.rect([5., 8. + gap - 0.3, 6., 0.9], Copper, 1.25);
                    }
                    if kind.starts_with("reverser") {
                        c.line((5., 6.), (11., 10.), 0.8, Copper, 1.25);
                        c.line((5., 10.), (11., 6.), 0.8, Copper, 1.25);
                    }
                }
                let active = kind.ends_with("_on") || kind.ends_with("_off");
                c.panel([6.5, 12., 3., 1.7], Black);
                c.rect(
                    [7., 12.4, 2., 0.8],
                    if active { Signal } else { Iron },
                    if active { 1.1 } else { 0.6 },
                );
            }
        }
        // La bande tendue (voir `band_shape` dans le moteur) : le dessus est la toile, vue
        // avec l'avant en haut et répétée sur sa longueur ; la paroi porte sa tranche (les deux
        // premières colonnes) et, au milieu, le flanc d'une poulie.
        "belt" => {
            if top {
                c.rect([0., 0., 16., 16.], Belt, 1.25);
                for x in [1., 13.5] {
                    c.rect([x, 0., 1.5, 16.], Belt, 0.7);
                    for y in [0.5, 4.5, 8.5, 12.5] {
                        c.rect([x + 0.5, y, 0.5, 2.], Linen, 0.7);
                    }
                }
                // Des chevrons qui montrent le sens, même à l'arrêt.
                for y in [2., 10.] {
                    for (edge, light) in [(4.5, 1.9), (11.5, 1.9)] {
                        c.line((8., y + 1.2), (edge, y + 4.2), 1., Black, 1.5);
                        c.line((8., y), (edge, y + 3.), 1., Belt, light);
                    }
                }
            } else {
                c.rect([0., 0., 16., 16.], Belt, 1.);
                for y in [4., 12.] {
                    for x in [2.5, 6.5, 10.5, 14.5] {
                        c.rect([x, y - 0.25, 1.5, 0.5], Linen, 0.6);
                    }
                }
                c.rect([0., 0., 1., 16.], Belt, 0.8);
                c.rect([1., 0., 1., 16.], Belt, 1.35);
                for y in [0.5, 4.5, 8.5, 12.5] {
                    c.rect([1., y, 0.5, 2.], Linen, 0.7);
                }
                c.disk(8., 8., 3.4, Black, 1.);
                c.disk(8., 8., 3.0, Iron, 1.15);
                for (x, y) in [(8., 5.6), (10.4, 8.), (8., 10.4), (5.6, 8.)] {
                    c.disk(x, y, 0.65, Copper, 1.35);
                }
                c.disk(8., 8., 1.9, Steel, 1.);
                c.disk(8., 8., 0.8, Iron, 1.3);
            }
        }
        "crank" => {
            c.panel([3., 3., 10., 10.], Steel);
            for (x, y) in [(4., 4.), (12., 4.), (4., 12.), (12., 12.)] {
                c.bolt(x, y);
            }
            c.panel([6., 6., 4., 4.], Copper);
            if top {
                c.rect([6., 2., 4., 5.], Wood, 1.25);
            } else {
                c.rect([7., 1., 2., 7.], Copper, 1.15);
                c.rect([6., 1., 4., 2.], Wood, 1.2);
            }
        }
        "press" => {
            if top {
                c.panel([0., 0., 16., 16.], Steel);
                for x in [2., 13.] {
                    for y in [2., 13.] {
                        c.bolt(x, y);
                    }
                }
            } else {
                c.rect([0., 0., 16., 16.], Steel, 0.85);
                c.panel([0., 0., 16., 2.], Copper);
                c.panel([0., 13., 16., 3.], Steel);
                for x in [1., 12.] {
                    c.panel([x, 2., 3., 11.], Steel);
                    c.line((x + 0.8, 3.), (x + 0.8, 12.), 0.35, Iron, 1.2);
                }
                c.panel([6., 2., 4., 4.], Iron);
                c.panel([4., 6., 8., 2.], Iron);
                c.panel([4., 12., 8., 1.], Copper);
                if !front {
                    c.panel([4., 3., 8., 9.], Wood);
                    c.disk(8., 8., 2.5, Steel, 1.);
                    c.hub();
                }
                for (x, y) in [(2.5, 1.), (13.5, 1.), (2.5, 14.5), (13.5, 14.5)] {
                    c.bolt(x, y);
                }
            }
        }
        "millstone" => {
            if top {
                c.disk(8., 8., 7.5, Stone, 0.7);
                c.disk(8., 8., 6.8, Stone, 1.15);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    c.line(
                        (8. + a.cos() * 2., 8. + a.sin() * 2.),
                        (8. + (a + 0.15).cos() * 6.8, 8. + (a + 0.15).sin() * 6.8),
                        0.45,
                        Stone,
                        0.5,
                    );
                }
                c.disk(8., 8., 1.6, Black, 1.);
            } else {
                c.rect([0., 0., 16., 6.], Stone, 1.);
                c.rect([0., 6., 16., 4.], Wood, 1.);
                c.rect([0., 11., 16., 5.], Steel, 0.9);
                for y in [2., 5.] {
                    c.line((0., y), (16., y), 0.3, Stone, 0.5);
                }
            }
        }
        "saw" => {
            if top {
                c.panel([1., 1., 14., 14.], Wood);
                c.panel([5., 2., 6., 12.], Iron);
                c.rect([7., 2., 2., 12.], Black, 1.);
                for (x, y) in [(3., 3.), (13., 3.), (3., 13.), (13., 13.)] {
                    c.bolt(x, y);
                }
            } else {
                c.panel([1., 6., 14., 10.], Wood);
                c.rect([0., 6., 16., 1.2], Iron, 1.2);
                c.panel([1., 12., 14., 4.], Steel);
                c.disk(8., 8., 2.2, Copper, 1.);
                if front {
                    c.disk(8., 5., 4., Iron, 1.3);
                    for i in 0..10 {
                        let a = i as f32 * std::f32::consts::TAU / 10.;
                        c.line(
                            (8. + a.cos() * 3.4, 5. + a.sin() * 3.4),
                            (8. + a.cos() * 4.3, 5. + a.sin() * 4.3),
                            0.7,
                            Steel,
                            0.9,
                        );
                    }
                    c.disk(8., 5., 0.8, Copper, 1.1);
                }
            }
        }
        "basin" => {
            c.frame(Iron);
            if top {
                c.panel([2., 2., 12., 12.], Iron);
                c.panel([3.5, 3.5, 9., 9.], Steel);
            } else {
                c.rect([0., 2., 16., 11.], Iron, 0.9);
                c.panel([0., 2., 16., 1.4], Iron);
                c.panel([0., 13.5, 16., 2.5], Copper);
                for x in [2., 8., 14.] {
                    c.bolt(x, 4.);
                    c.bolt(x, 12.);
                }
                c.line((3., 7.), (13., 7.), 0.25, Iron, 1.2);
            }
        }
        "mixer" => {
            if top {
                c.disk(8., 8., 6.4, Wood, 1.);
                c.spokes(Copper, 4);
                c.hub();
            } else {
                c.rect([0., 0., 16., 16.], Steel, 0.9);
                c.panel([6., 0., 4., 6.], Iron);
                c.panel([0., 6., 16., 4.], Wood);
                c.panel([6., 6., 4., 4.], Copper);
                c.rect([7., 10., 2., 6.], Iron, 1.25);
                c.panel([4., 14., 8., 2.], Iron);
            }
        }
        "hearth" | "hearth_lit" => {
            c.rect([0., 0., 16., 16.], Stone, 0.6);
            if top {
                for y in [2., 6., 10., 14.] {
                    c.panel([0., y, 16., 1.2], Steel);
                }
                c.frame(Steel);
            } else {
                for x in [0., 13.] {
                    c.panel([x, 0., 3., 16.], Steel);
                }
                c.panel([0., 0., 16., 3.], Steel);
                c.panel([0., 12., 16., 4.], Steel);
                c.rect([3., 4., 10., 8.], Black, 1.);
                if kind == "hearth_lit" {
                    for i in 0..7 {
                        let x = 4. + i as f32;
                        let rise = 2. + ((i * 5 + 3) % 4) as f32;
                        c.line(
                            (x, 11.),
                            (x + 0.4, 11. - rise),
                            0.8,
                            Hot,
                            0.85 + (i % 2) as f32 * 0.3,
                        );
                    }
                }
                for x in [4., 6.5, 9., 11.5] {
                    c.rect([x, 5., 0.6, 7.], Steel, 1.1);
                }
                c.bolt(1.5, 1.5);
                c.bolt(14.5, 1.5);
            }
        }
        "tube" => {
            c.rect([4., 0., 8., 16.], Iron, 0.95);
            for x in [4., 11.] {
                c.rect([x, 0., 1., 16.], Copper, 1.1);
            }
            for y in [0., 6.5, 14.] {
                c.panel([0., y, 16., 1.5], Steel);
            }
            if top {
                c.panel([4., 4., 8., 8.], Copper);
                c.panel([5.5, 5.5, 5., 5.], Black);
            }
        }
        "funnel" => {
            if top {
                c.frame(Copper);
                c.panel([3., 3., 10., 10.], Steel);
            } else {
                c.rect([0., 0., 16., 16.], Copper, 0.95);
                c.panel([2., 0., 12., 2.], Iron);
                c.panel([2., 4., 12., 1.], Copper);
                c.panel([4., 6., 8., 6.], Copper);
                c.panel([6., 12., 4., 4.], Steel);
                for (x, y) in [(3., 1.), (13., 1.), (6., 7.), (10., 7.)] {
                    c.bolt(x, y);
                }
            }
        }
        "chute" => {
            if top {
                c.panel([3., 3., 10., 10.], Iron);
                c.panel([5., 5., 6., 6.], Black);
            } else {
                c.panel([3., 0., 10., 16.], Iron);
                for x in [3., 12.] {
                    c.rect([x, 0., 0.6, 16.], Steel, 0.7);
                }
                for y in [1., 13.5] {
                    c.panel([2., y, 12., 1.5], Copper);
                    c.bolt(4., y + 0.6);
                    c.bolt(12., y + 0.6);
                }
            }
        }
        "station" => {
            if top {
                c.panel([1., 1., 14., 14.], Copper);
                c.disk(8., 8., 4., Black, 1.);
                c.disk(8., 8., 3.2, Signal, 1.);
                c.disk(8., 8., 1.2, Black, 1.);
            } else {
                // Le panneau : un bandeau clair et deux lignes d'écriture.
                c.panel([1., 1., 14., 7.], Linen);
                c.line((3., 3.5), (13., 3.5), 1.1, Black, 1.);
                c.line((4., 5.8), (10., 5.8), 0.8, Black, 1.);
                c.panel([6., 8., 4., 8.], Iron);
                c.bolt(2.2, 2.2);
                c.bolt(13.8, 2.2);
            }
        }
        "semaphore" => {
            if top {
                c.panel([2., 2., 12., 12.], Black);
                c.bolt(4., 4.);
                c.bolt(12., 12.);
            } else {
                // Le boîtier et ses deux feux.
                c.panel([4., 0., 8., 9.], Black);
                c.disk(8., 2.6, 1.9, Hot, 1.);
                c.disk(8., 6.4, 1.9, Signal, 0.45);
                c.panel([6.5, 9., 3., 7.], Iron);
            }
        }
        "packer" | "unpacker" => {
            c.frame(Steel);
            if top {
                c.panel([3., 3., 10., 10.], Linen);
                c.line((8., 3.5), (8., 12.5), 1.2, Copper, 1.1);
                c.line((3.5, 8.), (12.5, 8.), 1.2, Copper, 1.1);
            } else {
                // La trappe et la flèche : vers le colis (emballeuse) ou hors de lui.
                c.panel([3., 3., 10., 10.], Black);
                let (from, tip) = if kind == "packer" {
                    (4.5, 11.5)
                } else {
                    (11.5, 4.5)
                };
                c.line((8., from), (8., tip), 1.4, Copper, 1.25);
                let back = if tip > from { -2.8 } else { 2.8 };
                c.line((8., tip), (5.4, tip + back), 1.2, Copper, 1.25);
                c.line((8., tip), (10.6, tip + back), 1.2, Copper, 1.25);
            }
        }
        "stockkeeper" => {
            c.frame(Copper);
            if top {
                c.disk(8., 8., 3.6, Black, 1.);
                c.disk(8., 8., 2.9, Signal, 0.8);
            } else {
                // Le registre : des lignes tenues.
                c.panel([3., 3., 10., 10.], Linen);
                for y in [5.5, 8., 10.5] {
                    c.line((5., y), (11., y), 0.7, Black, 1.);
                }
            }
        }
        "order_desk" => {
            if top {
                c.panel([1., 1., 14., 14.], Wood);
                c.panel([3., 3., 10., 7.], Linen);
                for y in [4.8, 6.6, 8.4] {
                    c.line((4.5, y), (11.5, y), 0.5, Black, 1.);
                }
                c.disk(11.5, 12.5, 1.4, Copper, 1.2);
            } else {
                c.panel([0., 0., 16., 7.], Copper);
                c.panel([3., 1.5, 10., 4.], Black);
                c.rect([4.5, 2.8, 7., 0.6], Signal, 1.);
                for x in [1.5, 12.5] {
                    c.panel([x, 7., 2., 9.], Wood);
                }
            }
        }
        "drawing_table" => {
            if top {
                // Le plan tendu : un papier bleu et ses traits.
                c.panel([1., 1., 14., 14.], Wood);
                c.panel([2., 2., 12., 12.], Steel);
                c.rect([2.5, 2.5, 11., 11.], Alloy, 0.7);
                for v in [5., 8., 11.] {
                    c.line((v, 3.), (v, 13.), 0.25, Linen, 1.2);
                    c.line((3., v), (13., v), 0.25, Linen, 1.2);
                }
                c.line((4., 12.), (12., 4.), 0.6, Copper, 1.2);
            } else {
                c.panel([0., 0., 16., 5.], Wood);
                c.panel([3., 1.2, 10., 2.4], Linen);
                for x in [1.5, 12.5] {
                    c.panel([x, 5., 2., 11.], Wood);
                }
            }
        }
        // La grande voie : le fil du bois d'une traverse, le métal poli d'un rail. Les deux sont
        // étirés sur des boîtes longues : rien qui doive tomber à une place précise.
        "track_tie" => {
            c.rect([0., 0., 16., 16.], Wood, 0.72);
            for (x, shade) in [
                (1.5, 0.55),
                (5., 0.9),
                (8.5, 0.58),
                (12., 0.85),
                (14.5, 0.5),
            ] {
                c.line((x, 0.), (x + 0.6, 16.), 0.35, Wood, shade);
            }
        }
        "track_rail" => {
            c.rect([0., 0., 16., 16.], Iron, 1.05);
            c.rect([0., 0., 16., 2.5], Steel, 1.5);
            c.rect([0., 2.5, 16., 1.], Iron, 0.7);
            c.rect([0., 12.5, 16., 3.5], Iron, 0.8);
        }
        // Les grands trains. Le bogie : un pivot boulonné vu de dessus, un longeron d'acier sombre
        // de côté et le métal des roues ; ces deux-là sont étirés sur des boîtes variées.
        "bogie" if top => {
            c.frame(Steel);
            c.panel([3., 3., 10., 10.], Iron);
            c.disk(8., 8., 3.2, Black, 1.);
            c.disk(8., 8., 2.4, Copper, 1.1);
            for (x, y) in [(3., 3.), (13., 3.), (3., 13.), (13., 13.)] {
                c.bolt(x, y);
            }
        }
        "bogie" => {
            c.rect([0., 0., 16., 16.], Steel, 0.62);
            c.rect([0., 0., 16., 2.], Steel, 0.9);
            c.rect([0., 13.5, 16., 2.5], Black, 1.2);
            for x in [3., 8., 13.] {
                c.bolt(x, 7.5);
            }
        }
        "bogie_wheel" => {
            c.rect([0., 0., 16., 16.], Iron, 0.55);
            c.rect([0., 0., 16., 2.], Steel, 1.35);
            c.rect([0., 14., 16., 2.], Steel, 1.35);
            c.disk(8., 8., 4.5, Iron, 0.85);
            c.disk(8., 8., 2., Black, 1.);
            c.disk(8., 8., 1.2, Copper, 1.2);
        }
        "railyard" if !top => {
            c.frame(Copper);
            c.panel([3., 3., 10., 10.], Steel);
            // Le portique et la voiture qu'il porte.
            c.line((4.5, 11.5), (4.5, 5.), 0.8, Iron, 1.3);
            c.line((11.5, 11.5), (11.5, 5.), 0.8, Iron, 1.3);
            c.line((4., 5.), (12., 5.), 0.8, Iron, 1.3);
            c.panel([6., 7., 4., 3.], Wood);
            c.disk(6.5, 11., 0.9, Black, 1.);
            c.disk(9.5, 11., 0.9, Black, 1.);
        }
        "railyard" => {
            c.frame(Copper);
            c.panel([2., 2., 12., 12.], Wood);
            for x in [5., 11.] {
                c.line((x, 2.5), (x, 13.5), 0.9, Iron, 1.2);
            }
            c.disk(8., 8., 1.8, Signal, 1.);
        }
        "signal" | "signal_stop" if !top => {
            // Une lanterne cerclée de cuivre sur son mât : verte, ou rouge quand la voie est
            // prise.
            let lens = if kind == "signal" { Green } else { Red };
            c.panel([0., 0., 16., 16.], Black);
            c.frame(Copper);
            c.disk(8., 5., 3.4, Black, 1.);
            c.disk(8., 5., 2.7, lens, 1.35);
            c.disk(7.1, 4.1, 0.8, Linen, 1.5);
        }
        "signal" | "signal_stop" => {
            c.frame(Copper);
            c.panel([3., 3., 10., 10.], Black);
            c.disk(8., 8., 2., Steel, 1.1);
        }
        "whistle" if top => {
            // Le chapeau de laiton et son bouton.
            c.rect([0., 0., 16., 16.], Copper, 0.9);
            c.disk(8., 8., 5.2, Copper, 1.2);
            c.disk(8., 8., 3.6, Copper, 0.75);
            c.disk(8., 8., 1.4, Linen, 1.1);
        }
        "whistle" => {
            // La cloche polie, son reflet, et la fente d'où sort le souffle.
            c.rect([0., 0., 16., 16.], Copper, 1.);
            c.rect([6., 0., 1.5, 16.], Copper, 1.5);
            c.rect([10.5, 0., 2., 16.], Copper, 0.65);
            c.rect([0., 2., 16., 1.], Copper, 0.6);
            c.rect([5.5, 6.5, 5., 1.2], Black, 1.);
            c.rect([0., 13., 16., 3.], Steel, 0.8);
        }
        "chimney" if top => {
            // Le conduit noir de suie dans sa couronne.
            c.rect([0., 0., 16., 16.], Steel, 0.6);
            c.disk(8., 8., 5.6, Iron, 0.9);
            c.disk(8., 8., 4.2, Black, 0.9);
            c.disk(8., 8., 2.2, Black, 0.5);
        }
        "chimney" => {
            // La tôle sombre rivetée, cerclée de cuivre sous la couronne.
            c.rect([0., 0., 16., 16.], Steel, 0.5);
            c.rect([6., 0., 1.5, 16.], Steel, 0.75);
            c.rect([0., 0., 16., 1.5], Black, 1.2);
            c.rect([0., 3.5, 16., 1.5], Copper, 1.1);
            c.rect([0., 13.5, 16., 2.5], Black, 1.4);
            for x in [4.5, 8., 11.5] {
                c.bolt(x, 10.5);
            }
        }
        "buffer_stop" if top => {
            c.rect([0., 0., 16., 16.], Hot, 0.85);
            c.rect([0., 0., 16., 2.], Black, 1.2);
            c.rect([0., 14., 16., 2.], Black, 1.2);
        }
        "buffer_stop" => {
            // La traverse peinte en bandes rouges et blanches, son sabot noir au milieu (un
            // seul, pour ne pas faire un visage), et les montants de fer.
            c.rect([0., 0., 16., 16.], Steel, 0.55);
            c.rect([0., 4., 16., 6.], Linen, 1.05);
            for x in [-1., 5., 11., 17.] {
                c.line((x, 10.), (x + 3., 4.), 1.4, Hot, 1.);
            }
            c.rect([4., 5., 8., 4.], Black, 1.1);
            c.rect([4.5, 6.6, 7., 0.8], Iron, 1.1);
            c.rect([0., 15., 16., 1.], Black, 1.2);
        }
        "buffer" => {
            // La plaque d'attache et les deux plateaux d'acier poli.
            c.rect([0., 0., 16., 16.], Steel, 0.6);
            c.rect([0., 4., 16., 1.], Copper, 1.);
            c.rect([0., 11., 16., 1.], Copper, 0.8);
            for x in [4., 12.] {
                c.disk(x, 8., 3., Iron, 1.25);
                c.disk(x, 8., 1.9, Iron, 0.9);
                c.disk(x, 8., 0.8, Black, 1.);
            }
        }
        "sliding_door" if top => {
            c.rect([0., 0., 16., 16.], Steel, 0.7);
            c.rect([0., 0., 16., 3.], Wood, 0.8);
        }
        "sliding_door" => {
            // Le battant de bois à moulures, sa vitre cerclée de laiton et sa poignée.
            c.rect([0., 0., 16., 16.], Wood, 0.95);
            c.rect([0., 0., 3., 16.], Wood, 0.75);
            c.rect([13., 0., 3., 16.], Wood, 0.75);
            c.rect([2.5, 2.5, 11., 9.], Copper, 1.);
            c.rect([3., 3., 10., 8.], Linen, 0.9);
            c.rect([4.5, 12.5, 7., 2.], Wood, 0.65);
            c.rect([10.5, 11.7, 2., 0.8], Steel, 1.4);
        }
        "dock_loader" | "dock_unloader" if !top => {
            // Une flèche sur une plaque : vers le haut, vers la voiture ; vers le bas, hors d'elle.
            let load = kind == "dock_loader";
            let mat = if load { Green } else { Hot };
            let (tip, tail) = if load { (3.5, 12.5) } else { (12.5, 3.5) };
            let barb = if load { 7.5 } else { 8.5 };
            c.frame(Copper);
            c.panel([2., 2., 12., 12.], Black);
            c.line((8., tail), (8., tip), 1.4, mat, 1.2);
            for x in [4.5, 11.5] {
                c.line((x, barb), (8., tip), 1.2, mat, 1.2);
            }
        }
        "dock_loader" | "dock_unloader" => {
            // La bouche du bras, cerclée de cuivre.
            c.frame(Copper);
            c.disk(8., 8., 5., Steel, 1.);
            c.disk(8., 8., 3.2, Black, 1.);
            let mat = if kind == "dock_loader" { Green } else { Hot };
            c.disk(8., 8., 1.3, mat, 1.2);
        }
        "halt" if !top => {
            // La plaque émaillée : un liseré, le nom en deux traits, un voyant.
            c.frame(Copper);
            c.panel([1.5, 8.5, 13., 6.5], Black);
            c.panel([2.5, 1.5, 11., 6.], Linen);
            c.line((4., 3.5), (12., 3.5), 0.9, Black, 1.);
            c.line((5., 5.7), (11., 5.7), 0.7, Copper, 1.);
            c.disk(8., 11.7, 1.4, Signal, 1.);
        }
        "halt" => {
            c.frame(Copper);
            c.panel([2., 2., 12., 12.], Wood);
            c.disk(8., 8., 2.5, Iron, 1.1);
            c.disk(8., 8., 1., Black, 1.);
        }
        "train_controls" if !top => {
            c.frame(Copper);
            // Le bandeau des cadrans, sur le dosseret : trois petits, pour ne pas faire un visage.
            c.panel([1.5, 1.5, 13., 3.5], Black);
            for (x, lean) in [(4., -0.6), (8., 0.2), (12., 0.7)] {
                c.disk(x, 3.25, 1.2, Linen, 1.1);
                c.line((x, 3.25), (x + lean, 2.4), 0.3, Hot, 1.);
            }
            // Les voyants du pupitre, d'un seul côté, puis la colonne.
            for (x, mat) in [(9.5, Signal), (11.2, Signal), (12.9, Hot)] {
                c.disk(x, 6.5, 0.55, mat, 1.);
            }
            c.line((8., 9.), (8., 13.5), 0.9, Steel, 1.);
        }
        "train_controls" => {
            c.frame(Copper);
            c.panel([2., 2., 12., 12.], Wood);
            // Deux leviers dans leurs glissières, poussés différemment, et un bouton.
            for (x, grip, mat) in [(4.5, 10., Hot), (7.5, 6., Iron)] {
                c.panel([x - 0.4, 4., 0.8, 9.], Black);
                c.rect([x - 1.1, grip, 2.2, 1.4], mat, 1.);
            }
            c.disk(11.5, 9., 1.1, Signal, 1.);
        }
        "builder" | "builder_panel" => {
            c.frame(Copper);
            if top {
                // La tourelle : un anneau et sa buse.
                c.disk(8., 8., 4.8, Black, 1.);
                c.disk(8., 8., 4., Iron, 1.1);
                c.disk(8., 8., 1.6, Hot, 1.);
                for (x, y) in [(3.2, 3.2), (12.8, 3.2), (3.2, 12.8), (12.8, 12.8)] {
                    c.bolt(x, y);
                }
            } else if kind == "builder_panel" {
                // Le pupitre : l'écran quadrillé et ses boutons.
                c.panel([3., 2.5, 10., 7.5], Black);
                for x in [5.5, 8., 10.5] {
                    c.line((x, 3.5), (x, 9.), 0.25, Signal, 1.);
                }
                for y in [5., 7.5] {
                    c.line((4., y), (12., y), 0.25, Signal, 1.);
                }
                c.disk(5.5, 12.5, 1.2, Signal, 1.);
                c.disk(10.5, 12.5, 1.2, Hot, 1.);
            } else {
                // Trois blocs empilés.
                c.panel([3., 9., 4.5, 4.5], Linen);
                c.panel([8.5, 9., 4.5, 4.5], Iron);
                c.panel([5.75, 4., 4.5, 4.5], Wood);
            }
        }
        "depot" => {
            if top {
                c.panel([1., 1., 14., 14.], Copper);
                c.panel([2., 2., 12., 12.], Wood);
                for x in [3., 7., 11.] {
                    c.line((x, 2.), (x, 14.), 0.25, Wood, 0.55);
                }
            }
            for r in [[1., 3., 14., 3.], [6., 6., 4., 8.], [3., 14., 10., 2.]] {
                if !top {
                    c.panel(r, Steel);
                }
            }
            c.bolt(2., 2.);
            c.bolt(14., 14.);
        }
        "fan" => {
            c.frame(Steel);
            if top {
                c.panel([2., 2., 12., 12.], Wood);
            } else {
                c.rect([3., 3., 10., 10.], Black, 1.);
                c.disk(8., 8., 4.8, Iron, 0.8);
                if front {
                    for i in 0..4 {
                        let a = i as f32 * std::f32::consts::FRAC_PI_2;
                        c.line(
                            (8., 8.),
                            (8. + a.cos() * 4., 8. + a.sin() * 4.),
                            1.5,
                            Copper,
                            1.,
                        );
                    }
                    for x in [4., 6., 8., 10., 12.] {
                        c.line((x, 3.), (x, 13.), 0.22, Iron, 1.3);
                    }
                } else {
                    c.panel([3., 3., 10., 10.], Wood);
                }
                c.hub();
            }
        }
        "crusher" => {
            if top {
                c.frame(Steel);
                for x in [3., 8.5] {
                    c.panel([x, 2., 4.5, 12.], Iron);
                    for y in [3., 6., 9., 12.] {
                        c.line((x + 0.5, y), (x + 3.5, y + 0.5), 0.65, Steel, 0.5);
                    }
                }
            } else {
                c.rect([0., 0., 16., 16.], Steel, 0.9);
                c.panel([0., 0., 16., 2.], Copper);
                c.panel([0., 13., 16., 3.], Steel);
                c.panel([2., 5., 12., 6.], Iron);
                for x in [3., 6., 9., 12.] {
                    c.rect([x, 5., 0.5, 6.], Steel, 0.55);
                }
                if !front {
                    c.hub();
                }
                c.bolt(1., 1.);
                c.bolt(15., 1.);
            }
        }
        _ => extension(kind, top, &mut c),
    }
    c.pixels
}
include!("mechanical_extension.rs");

fn item(name: &str, side: usize) -> Vec<Pixel> {
    use Mat::*;
    let mut c = Canvas::transparent(side);
    match name {
        "wrench" => {
            let outline = [
                (8., 0.),
                (11., 0.),
                (10., 2.8),
                (12.1, 4.1),
                (14.5, 2.5),
                (15., 5.),
                (12., 8.),
                (9.5, 7.5),
                (4., 14.5),
                (1.8, 15.5),
                (0.5, 13.2),
                (7., 5.2),
                (6.5, 2.5),
            ];
            c.polygon(&outline, Steel, 0.65);
            c.line((2.8, 13.), (9., 6.), 2.0, Iron, 1.25);
            c.line((3.2, 12.7), (6., 9.5), 2.3, Copper, 1.05);
            c.polygon(
                &[
                    (8., 1.),
                    (9.7, 0.7),
                    (8.8, 3.1),
                    (12.3, 5.4),
                    (14.4, 4.),
                    (14., 5.4),
                    (11.7, 7.),
                    (8.2, 6.),
                    (7.5, 3.),
                ],
                Iron,
                1.3,
            );
            c.disk(2.8, 13., 0.5, Black, 1.);
        }
        "route" => {
            c.polygon(&[(3., 1.), (13., 1.), (13., 15.), (3., 15.)], Black, 1.);
            c.polygon(
                &[(3.6, 1.6), (12.4, 1.6), (12.4, 14.4), (3.6, 14.4)],
                Linen,
                1.15,
            );
            c.line((6., 4.), (6., 12.), 0.7, Black, 1.);
            for y in [4., 8., 12.] {
                c.disk(6., y, 1.3, Copper, 1.1);
                c.line((8.2, y), (11., y), 0.6, Black, 1.);
            }
        }
        "template" => {
            // Un rouleau de plan bleu, à demi déroulé.
            c.polygon(&[(2., 3.), (13., 3.), (13., 13.), (2., 13.)], Black, 1.);
            c.polygon(
                &[(2.6, 3.6), (12.4, 3.6), (12.4, 12.4), (2.6, 12.4)],
                Alloy,
                0.75,
            );
            c.line((4.5, 10.5), (10.5, 10.5), 0.6, Linen, 1.3);
            c.line((4.5, 10.5), (4.5, 6.5), 0.6, Linen, 1.3);
            c.line((4.5, 6.5), (7.5, 5.), 0.6, Linen, 1.3);
            c.line((7.5, 5.), (10.5, 6.5), 0.6, Linen, 1.3);
            c.line((10.5, 6.5), (10.5, 10.5), 0.6, Linen, 1.3);
            c.line((13.4, 2.4), (13.4, 13.6), 2.6, Copper, 1.15);
        }
        "parcel" => {
            // Une caisse de carton ficelée, avec son étiquette.
            c.polygon(
                &[
                    (1., 5.),
                    (8., 2.),
                    (15., 5.),
                    (15., 12.),
                    (8., 15.),
                    (1., 12.),
                ],
                Black,
                1.,
            );
            c.polygon(&[(2., 5.4), (8., 3.), (14., 5.4), (8., 7.8)], Linen, 1.2);
            c.polygon(&[(2., 5.9), (7.6, 8.4), (7.6, 14.), (2., 11.5)], Wood, 1.25);
            c.polygon(
                &[(8.4, 8.4), (14., 5.9), (14., 11.5), (8.4, 14.)],
                Wood,
                0.95,
            );
            c.line((5., 4.2), (11.2, 6.7), 0.9, Copper, 1.2);
            c.line((4.8, 7.1), (4.8, 12.8), 0.9, Copper, 1.2);
            c.polygon(
                &[(9.6, 9.6), (12.8, 8.2), (12.8, 10.4), (9.6, 11.8)],
                Linen,
                1.3,
            );
        }
        "timetable" => {
            // Un billet plié : des arrêts reliés par un trait, et une pendule.
            c.panel([2., 2., 12., 12.], Linen);
            c.line((5., 5.), (5., 11.5), 0.7, Copper, 1.);
            for y in [5., 8.2, 11.4] {
                c.disk(5., y, 1.1, Black, 1.);
                c.line((7., y), (9., y), 0.5, Black, 1.);
            }
            c.disk(11., 5.6, 2.3, Black, 1.);
            c.disk(11., 5.6, 1.7, Linen, 1.4);
            c.line((11., 5.6), (11., 4.4), 0.4, Black, 1.);
            c.line((11., 5.6), (12.1, 5.9), 0.4, Black, 1.);
        }
        "drawbar" => {
            // Une barre entre deux anneaux.
            c.line((4., 12.), (12., 4.), 3.4, Black, 1.);
            c.line((4., 12.), (12., 4.), 2.2, Iron, 1.2);
            for (x, y) in [(3.8, 12.2), (12.2, 3.8)] {
                c.disk(x, y, 3.2, Black, 1.);
                c.disk(x, y, 2.5, Steel, 1.1);
                c.disk(x, y, 1.1, Black, 1.);
            }
            c.disk(8., 8., 1.2, Copper, 1.2);
        }
        "peg" => {
            c.line((3., 13.), (11., 5.), 4., Steel, 0.7);
            c.line((3., 12.), (11., 4.), 2.4, Copper, 1.1);
            c.polygon(&[(8., 3.), (11., 1.), (15., 5.), (12., 8.)], Wood, 1.2);
            c.line((10., 3.), (13., 6.), 0.6, Iron, 1.4);
        }
        "nickel_silver" => {
            c.polygon(
                &[
                    (1., 6.),
                    (11., 3.),
                    (15., 6.),
                    (15., 10.),
                    (5., 14.),
                    (1., 11.),
                ],
                Steel,
                0.8,
            );
            c.polygon(&[(1., 6.), (11., 3.), (15., 6.), (5., 10.)], Alloy, 1.2);
            c.polygon(&[(5., 10.), (15., 6.), (15., 10.), (5., 14.)], Alloy, 0.8);
            c.line((1., 6.), (5., 10.), 0.6, Iron, 1.4);
            c.line((5., 10.), (14., 6.5), 0.4, Alloy, 1.5);
        }
        "mechanism_blank" | "mechanism_pressed" | "mechanism_fitted" | "precision_mechanism" => {
            c.panel([2., 3., 12., 11.], Steel);
            c.panel([3., 4., 10., 8.], Alloy);
            c.bolt(3.5, 5.);
            c.bolt(12.5, 11.5);
            if name != "mechanism_blank" {
                c.disk(7., 8., 3.7, Steel, 0.7);
                c.disk(7., 8., 3.1, Copper, 1.15);
                c.disk(7., 8., 1.4, Black, 1.);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    c.line(
                        (7. + a.cos() * 2.5, 8. + a.sin() * 2.5),
                        (7. + a.cos() * 3.8, 8. + a.sin() * 3.8),
                        0.7,
                        Alloy,
                        1.1,
                    );
                }
            }
            if matches!(name, "mechanism_fitted" | "precision_mechanism") {
                c.disk(11., 5., 2.2, Steel, 0.8);
                c.disk(11., 5., 1.6, Iron, 1.3);
                c.line((6., 9.), (11., 5.), 0.5, Steel, 0.8);
                c.bolt(7., 8.);
                c.bolt(11., 5.);
            }
            if name == "precision_mechanism" {
                c.panel([3., 11., 10., 2.], Copper);
                c.rect([4., 11.5, 1., 0.6], Signal, 1.3);
                c.line((4., 2.), (12., 2.), 1., Iron, 1.35);
            }
        }
        "iron_plate" | "copper_plate" | "tinplate" | "nickel_silver_plate" => {
            let mat = match name {
                "copper_plate" => Copper,
                "nickel_silver_plate" => Alloy,
                _ => Iron,
            };
            c.polygon(
                &[(1., 4.), (11., 1.), (15., 10.), (5., 15.), (1., 13.)],
                Steel,
                0.7,
            );
            c.polygon(
                &[(1., 4.), (11., 1.), (15., 10.), (5., 13.)],
                mat,
                if name == "tinplate" { 1.45 } else { 1.1 },
            );
            c.line((2., 4.), (10.5, 1.8), 0.6, mat, 1.4);
            c.line((5., 13.), (14.5, 10.5), 0.8, mat, 0.65);
            c.line((5., 5.), (10., 3.5), 0.25, mat, 1.35);
        }
        _ => {
            let mat = match name {
                "copper_grit" => Copper,
                "tin_grit" => Iron,
                _ => Steel,
            };
            for (x, y, r) in [
                (4., 5., 2.6),
                (10., 4., 2.5),
                (12., 10., 2.8),
                (5., 12., 2.8),
                (7.7, 8., 2.2),
            ] {
                c.polygon(
                    &[
                        (x - r, y),
                        (x - r * 0.4, y - r),
                        (x + r * 0.8, y - r * 0.5),
                        (x + r, y + r * 0.7),
                        (x - r * 0.5, y + r),
                    ],
                    Black,
                    1.,
                );
                c.polygon(
                    &[
                        (x - r * 0.7, y - 0.1),
                        (x - r * 0.3, y - r * 0.8),
                        (x + r * 0.7, y - r * 0.4),
                        (x + r * 0.7, y + r * 0.5),
                        (x - r * 0.3, y + r * 0.65),
                    ],
                    mat,
                    if name == "tin_grit" { 1.45 } else { 1.1 },
                );
                c.line(
                    (x - r * 0.3, y - r * 0.5),
                    (x + r * 0.5, y - r * 0.15),
                    0.4,
                    mat,
                    1.45,
                );
            }
        }
    }
    c.pixels
}
pub fn draw(name: &str, side: usize, is_item: bool) -> Option<Vec<Pixel>> {
    if is_item {
        return ITEMS.contains(&name).then(|| item(name, side));
    }
    let (kind, face) = if let Some(n) = name.strip_suffix("_top") {
        (n, "top")
    } else {
        (name, "side")
    };
    BLOCKS.contains(&kind).then(|| surface(kind, face, side))
}
